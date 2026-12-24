use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use island_core::{AppSettings, NotificationItem};
use island_windows::wpn::{self, DbFingerprint, WpnToast};
use island_windows::Result as WinResult;

use crate::event::{self, Event};
use crate::net::{self, MAX_IMAGE_BYTES};
use crate::{media, persist};

/// 同 winbridge 轮询节奏
const POLL_INTERVAL: Duration = Duration::from_millis(1500);
const IMAGE_CACHE_CAP: usize = 200;
/// 沿用 store.json 键 -1 为无原值
const SUPPRESS_KEY: &str = "notifySuppressedApps";

#[derive(Debug, Default)]
struct ServiceState {
    /// 换代作废旧线程
    generation: u64,
    watching: bool,
    suppress: bool,
}

static STATE: Mutex<ServiceState> = Mutex::new(ServiceState {
    generation: 0,
    watching: false,
    suppress: false,
});

fn lock_state() -> MutexGuard<'static, ServiceState> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn sync(settings: &AppSettings) {
    let enabled = settings.notifications.enabled;
    let suppress = enabled && settings.notifications.suppress_banner;
    let (spawn, generation, need_restore) = {
        let mut st = lock_state();
        let mut spawn = false;
        if enabled != st.watching {
            st.watching = enabled;
            st.generation += 1;
            spawn = enabled;
        }
        let need_restore = st.suppress && !suppress;
        st.suppress = suppress;
        (spawn, st.generation, need_restore)
    };
    if need_restore {
        restore_all_banners();
    }
    if spawn {
        let spawned = std::thread::Builder::new()
            .name("notify-watch".into())
            .spawn(move || watch_loop(generation));
        if let Err(e) = spawned {
            eprintln!("[notify] 启动通知监视线程失败: {e}");
            lock_state().watching = false;
        }
    }
}

#[derive(Debug, Default)]
struct Tail {
    fingerprint: Option<DbFingerprint>,
    watermark: Option<i64>,
    failing: bool,
}

impl Tail {
    /// 首次成功只取水位 历史不弹
    fn poll(
        &mut self,
        fingerprint: DbFingerprint,
        newest: impl FnOnce() -> WinResult<i64>,
        since: impl FnOnce(i64) -> WinResult<(Vec<WpnToast>, i64)>,
    ) -> Vec<WpnToast> {
        if self.fingerprint == Some(fingerprint) {
            return Vec::new();
        }
        let read = match self.watermark {
            Some(id) => since(id),
            None => newest().map(|id| (Vec::new(), id)),
        };
        match read {
            Ok((rows, newest)) => {
                self.fingerprint = Some(fingerprint);
                self.watermark = Some(newest);
                self.failing = false;
                rows
            }
            // 会撞上系统写入
            Err(e) => {
                if !std::mem::replace(&mut self.failing, true) {
                    eprintln!("[notify] 读取通知库失败: {e}");
                }
                Vec::new()
            }
        }
    }
}

fn watch_loop(generation: u64) {
    let mut tail = Tail::default();
    island_windows::appid::prewarm();
    loop {
        let rows = tail.poll(
            wpn::source_fingerprint(),
            wpn::query_max_id,
            wpn::toasts_since,
        );
        let items: Vec<NotificationItem> = rows.into_iter().filter_map(row_to_item).collect();
        if !items.is_empty() {
            if lock_state().suppress {
                for item in &items {
                    suppress_banner_for(&item.aumid);
                }
            }
            event::emit(Event::Notifications(items));
        }
        for _ in 0..(POLL_INTERVAL.as_millis() / 100) {
            std::thread::sleep(Duration::from_millis(100));
            let st = lock_state();
            if !st.watching || st.generation != generation {
                return;
            }
        }
    }
}

fn row_to_item(row: WpnToast) -> Option<NotificationItem> {
    let payload = island_core::parse_toast_payload(&row.payload);
    // 空壳 toast 不上岛
    if payload.title.is_empty() && payload.body.is_empty() {
        return None;
    }
    // 库里仅 UWP 带名字 图标留 aumid: 占位按需取
    let app = if !row.display_name.is_empty() {
        row.display_name
    } else {
        island_windows::appid::display_name(&row.aumid).unwrap_or_else(|| row.aumid.clone())
    };
    let icon = if row.icon_uri.is_empty() && !row.aumid.is_empty() {
        format!("aumid:{}", row.aumid)
    } else {
        row.icon_uri
    };
    Some(NotificationItem {
        id: row.id,
        aumid: row.aumid,
        app,
        icon,
        image: payload.image,
        title: payload.title,
        body: payload.body,
        launch: payload.launch,
        atype: payload.atype,
        arrival: row.arrival_ms,
    })
}

fn suppressed_map() -> HashMap<String, i32> {
    let Some(value) = persist::get(SUPPRESS_KEY) else {
        return HashMap::new();
    };
    match serde_json::from_value(value) {
        Ok(map) => map,
        Err(e) => {
            eprintln!("[notify] 横幅原值记录损坏，按空表处理: {e}");
            HashMap::new()
        }
    }
}

fn suppress_banner_for(aumid: &str) {
    if aumid.is_empty() {
        return;
    }
    let mut map = suppressed_map();
    if map.contains_key(aumid) {
        return;
    }
    let prior = match island_windows::banner::get_banner(aumid) {
        Ok(v) => v.unwrap_or(-1),
        Err(e) => {
            // 无原值不改 否则还原不了
            eprintln!("[notify] 读取横幅原值失败({aumid}): {e}");
            return;
        }
    };
    if let Err(e) = island_windows::banner::set_banner(aumid, Some(0)) {
        eprintln!("[notify] 关闭横幅失败({aumid}): {e}");
        return;
    }
    map.insert(aumid.to_string(), prior);
    if let Err(e) = persist::set(SUPPRESS_KEY, serde_json::json!(map)) {
        eprintln!("[notify] 记录横幅原值失败: {e}");
    }
}

/// 不再压横幅 直到下次 sync
pub(crate) fn release_banners() -> HashMap<String, i32> {
    lock_state().suppress = false;
    restore_all_banners()
}

/// 须先于 sync 监视线程也写记录
pub(crate) fn suppress_again(map: &HashMap<String, i32>) {
    if map.is_empty() {
        return;
    }
    if let Err(e) = persist::set(SUPPRESS_KEY, serde_json::json!(map)) {
        eprintln!("[notify] 记录横幅原值失败: {e}");
    }
    for aumid in map.keys() {
        if let Err(e) = island_windows::banner::set_banner(aumid, Some(0)) {
            eprintln!("[notify] 关闭横幅失败({aumid}): {e}");
        }
    }
}

fn restore_all_banners() -> HashMap<String, i32> {
    let map = suppressed_map();
    for (aumid, prior) in &map {
        let value = if *prior >= 0 { Some(*prior) } else { None };
        if let Err(e) = island_windows::banner::set_banner(aumid, value) {
            eprintln!("[notify] 还原横幅失败({aumid}): {e}");
        }
    }
    if !map.is_empty() {
        if let Err(e) = persist::set(SUPPRESS_KEY, serde_json::json!({})) {
            eprintln!("[notify] 清空横幅记录失败: {e}");
        }
    }
    map
}

#[derive(Debug)]
struct ImageLru<V> {
    map: HashMap<String, Option<V>>,
    /// 队首最久未用
    order: VecDeque<String>,
}

/// 免 V: Default 约束
impl<V> Default for ImageLru<V> {
    fn default() -> Self {
        Self {
            map: HashMap::new(),
            order: VecDeque::new(),
        }
    }
}

impl<V: Clone> ImageLru<V> {
    fn get(&mut self, key: &str) -> Option<Option<V>> {
        if !self.map.contains_key(key) {
            return None;
        }
        if let Some(pos) = self.order.iter().position(|k| k == key) {
            if let Some(k) = self.order.remove(pos) {
                self.order.push_back(k);
            }
        }
        self.map.get(key).cloned()
    }

    fn insert(&mut self, key: String, value: Option<V>) {
        if self.map.contains_key(&key) {
            self.map.insert(key.clone(), value);
            if let Some(pos) = self.order.iter().position(|k| *k == key) {
                if let Some(k) = self.order.remove(pos) {
                    self.order.push_back(k);
                }
            }
            return;
        }
        if self.map.len() >= IMAGE_CACHE_CAP {
            if let Some(oldest) = self.order.pop_front() {
                self.map.remove(&oldest);
            }
        }
        self.order.push_back(key.clone());
        self.map.insert(key, value);
    }
}

static IMAGE_CACHE: LazyLock<Mutex<ImageLru<Arc<[u8]>>>> =
    LazyLock::new(|| Mutex::new(ImageLru::default()));

fn lock_cache() -> MutexGuard<'static, ImageLru<Arc<[u8]>>> {
    IMAGE_CACHE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn notify_image(src: &str) -> Option<Arc<[u8]>> {
    let src = src.trim();
    if src.is_empty() {
        return None;
    }
    if let Some(hit) = lock_cache().get(src) {
        return hit;
    }
    let out = load_image(src);
    // 断网不算没有图
    if out.is_some() || !net::is_web(src) {
        lock_cache().insert(src.to_string(), out.clone());
    }
    out
}

fn load_image(src: &str) -> Option<Arc<[u8]>> {
    if let Some(aumid) = src.strip_prefix("aumid:") {
        return island_windows::appid::icon_bytes(aumid)
            .filter(|b| media::is_image(b))
            .map(Into::into);
    }
    if net::is_web(src) {
        return net::image(src);
    }
    read_local(&strip_file_scheme(src))
}

fn read_local(path_text: &str) -> Option<Arc<[u8]>> {
    // 包资源 URI 静默回退
    let lower = path_text.to_ascii_lowercase();
    if lower.starts_with("ms-appx:")
        || lower.starts_with("ms-appdata:")
        || lower.starts_with("ms-resource:")
    {
        return None;
    }
    let path = Path::new(path_text);
    match std::fs::metadata(path) {
        Ok(meta) if meta.len() as usize > MAX_IMAGE_BYTES => {
            eprintln!("[notify] 拒绝通知图片（超过 2MB）");
            return None;
        }
        // 瞬态文件不刷日志
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return None;
        }
        Err(e) => {
            eprintln!("[notify] 通知图片不可读: {e}");
            return None;
        }
        _ => {}
    }
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return None;
        }
        Err(e) => {
            eprintln!("[notify] 读取通知图片失败: {e}");
            return None;
        }
    };
    if !media::is_image(&bytes) {
        eprintln!("[notify] 拒绝通知图片（内容不是受支持的图片）");
        return None;
    }
    Some(bytes.into())
}

pub(crate) fn strip_file_scheme(src: &str) -> String {
    if !src.to_ascii_lowercase().starts_with("file://") {
        return src.to_string();
    }
    let rest = &src[7..];
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    percent_encoding::percent_decode_str(&rest.replace('/', "\\"))
        .decode_utf8_lossy()
        .into_owned()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use island_windows::WinError;

    /// 不起监视线程
    pub(crate) fn pretend_watching() {
        lock_state().watching = true;
    }

    pub(crate) fn suppressing() -> bool {
        lock_state().suppress
    }

    fn toast(id: i64) -> WpnToast {
        WpnToast {
            id,
            arrival_ms: 0,
            aumid: String::new(),
            display_name: String::new(),
            icon_uri: String::new(),
            payload: String::new(),
        }
    }

    fn busy<T>() -> WinResult<T> {
        Err(WinError::api("test", "busy"))
    }

    #[test]
    fn failed_baseline_does_not_replay_history() {
        let mut tail = Tail::default();
        let fingerprint = wpn::source_fingerprint();
        let all = |_| Ok((vec![toast(1)], 1));
        assert!(tail.poll(fingerprint, busy, all).is_empty());
        assert!(tail.poll(fingerprint, || Ok(1), all).is_empty());
        assert_eq!(tail.watermark, Some(1));
    }

    #[test]
    fn toasts_missed_by_a_failed_read_arrive_on_the_next() {
        let fingerprint = wpn::source_fingerprint();
        let mut tail = Tail {
            watermark: Some(1),
            ..Default::default()
        };
        assert!(tail.poll(fingerprint, busy, |_| busy()).is_empty());
        let rows = tail.poll(fingerprint, busy, |id| Ok((vec![toast(id + 1)], id + 1)));
        assert_eq!(rows.len(), 1);
        assert_eq!(tail.watermark, Some(2));
    }

    #[test]
    fn failed_download_is_tried_again() {
        let (web, local) = ("http://127.0.0.1:1/a.png", r"C:\top-island-no-such.png");
        assert_eq!(notify_image(web), None);
        assert_eq!(notify_image(local), None);
        assert_eq!(lock_cache().get(web), None);
        assert_eq!(lock_cache().get(local), Some(None));
    }

    #[test]
    fn image_lru_evicts_oldest_when_full() {
        let mut lru = ImageLru::<String>::default();
        for i in 0..IMAGE_CACHE_CAP {
            lru.insert(format!("k{i}"), Some(format!("v{i}")));
        }
        lru.insert("overflow".into(), Some("x".into()));
        assert_eq!(lru.get("k0"), None);
        assert_eq!(lru.get("overflow"), Some(Some("x".to_string())));
        assert_eq!(lru.map.len(), IMAGE_CACHE_CAP);
    }

    #[test]
    fn image_lru_get_refreshes_recency() {
        let mut lru = ImageLru::<String>::default();
        for i in 0..IMAGE_CACHE_CAP {
            lru.insert(format!("k{i}"), Some(format!("v{i}")));
        }
        // 摸 k0 刷新热度
        let _ = lru.get("k0");
        lru.insert("overflow".into(), Some("x".into()));
        assert_eq!(lru.get("k0"), Some(Some("v0".to_string())));
        assert_eq!(lru.get("k1"), None);
    }

    #[test]
    fn image_lru_caches_negative_results() {
        let mut lru = ImageLru::<String>::default();
        lru.insert("bad".into(), None);
        assert_eq!(lru.get("bad"), Some(None));
        assert_eq!(lru.get("missing"), None);
    }

    #[test]
    fn strip_file_scheme_handles_plain_and_file_urls() {
        assert_eq!(strip_file_scheme(r"C:\Temp\a.png"), r"C:\Temp\a.png");
        assert_eq!(strip_file_scheme("file:///C:/Temp/a.png"), r"C:\Temp\a.png");
        assert_eq!(
            strip_file_scheme("file:///C:/Temp/a%20b.png"),
            r"C:\Temp\a b.png"
        );
    }

    #[test]
    fn read_local_rejects_non_image_content() {
        assert_eq!(read_local(r"C:\Windows\System32\kernel32.dll"), None);
    }

    #[test]
    fn read_local_silently_skips_package_resource_uris() {
        assert_eq!(
            read_local("ms-appdata:///local/ToastCollectionIcons/x.png"),
            None
        );
        assert_eq!(read_local("ms-appx:///Assets/icon.png"), None);
        assert_eq!(read_local("ms-resource:app/Resources/icon"), None);
    }

    #[test]
    fn read_local_accepts_extensionless_and_tmp_images() {
        // QQ 头像无扩展名 Edge 用 .tmp
        let dir = std::env::temp_dir().join("top-island-test-noext");
        std::fs::create_dir_all(&dir).unwrap();
        let avatar = dir.join("s_b643435b134d5c1cc2495e6076174f59");
        std::fs::write(&avatar, [0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3]).unwrap();
        let out = read_local(&avatar.to_string_lossy());
        assert!(out.is_some());
        let tmp = dir.join("e8143a85.tmp");
        std::fs::write(&tmp, b"\x89PNG\r\n\x1a\n....").unwrap();
        let out = read_local(&tmp.to_string_lossy());
        assert!(out.is_some());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn read_local_accepts_image_outside_system_dirs() {
        // 缓存目录应用自定
        let exe = std::env::current_exe().unwrap();
        let file = exe.with_file_name("top-island-test-anywhere.png");
        std::fs::write(&file, b"\x89PNG\r\n\x1a\n....").unwrap();
        let out = read_local(&file.to_string_lossy());
        assert!(out.is_some());
        std::fs::remove_file(&file).ok();
    }

    #[test]
    fn read_local_accepts_image_under_temp() {
        let dir = std::env::temp_dir().join("top-island-test-inside");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("avatar.png");
        let png: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        std::fs::write(&file, png).unwrap();
        let out = read_local(&file.to_string_lossy());
        assert!(out.is_some());
        std::fs::remove_dir_all(&dir).ok();
    }
}
