use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use island_core::settings::patch;
use island_core::{NotificationItem, NotificationsPrivacy};
use jiff::{Timestamp, ZonedDateTime};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::message::Command;

pub const KEY: &str = "notificationHistory";

const MAX_ITEMS: usize = 100;
const MAX_IMAGES: usize = 40;

const POPUP_MS: i64 = 5000;
const POPUP_LINGER_MS: i64 = 2000;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Notice {
    /// 通知库的 Id 随库重建重置 须自算
    pub key: String,
    #[serde(flatten)]
    pub item: NotificationItem,
}

impl Notice {
    fn new(item: NotificationItem) -> Self {
        Self {
            key: format!("{}-{}", item.id, item.arrival),
            item,
        }
    }

    fn read(saved: &Value) -> Option<Self> {
        saved["id"].as_i64()?;
        let notice: Self = patch(saved);
        Some(if notice.key.is_empty() {
            Self::new(notice.item)
        } else {
            notice
        })
    }

    pub fn title(&self) -> &str {
        if self.item.title.is_empty() {
            &self.item.app
        } else {
            &self.item.title
        }
    }

    pub fn letter(&self) -> char {
        self.item.app.chars().next().unwrap_or('?')
    }

    pub fn activate(&self) -> Command {
        Command::Activate {
            aumid: self.item.aumid.clone(),
            launch: self.item.launch.clone(),
            kind: self.item.atype.clone(),
        }
    }

    fn sources(&self) -> impl Iterator<Item = &String> {
        [&self.item.image, &self.item.icon]
            .into_iter()
            .filter(|src| !src.is_empty())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mask<'a> {
    pub blur_avatar: bool,
    pub blur_name: bool,
    /// None 显示内置文案
    pub body: Option<&'a str>,
}

impl<'a> Mask<'a> {
    pub fn new(notice: &'a Notice, privacy: &'a NotificationsPrivacy) -> Self {
        let on = privacy.enabled;
        Self {
            blur_avatar: on && privacy.blur_avatar,
            blur_name: on && privacy.blur_name,
            body: if on && privacy.replace_body {
                Some(privacy.body_text.as_str()).filter(|s| !s.is_empty())
            } else {
                Some(&notice.item.body)
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ago {
    Now,
    Minutes(i64),
    Hours(i64),
    Date {
        month: i8,
        day: i8,
        hour: i8,
        minute: i8,
    },
}

pub fn ago(at: i64, now: &ZonedDateTime) -> Ago {
    let minutes = (now.timestamp().as_millisecond() - at).div_euclid(60_000);
    match minutes {
        ..=0 => Ago::Now,
        1..60 => Ago::Minutes(minutes),
        60..1440 => Ago::Hours(minutes / 60),
        _ => {
            let at = Timestamp::from_millisecond(at)
                .unwrap_or_default()
                .to_zoned_datetime(now.time_zone().clone());
            Ago::Date {
                month: at.month(),
                day: at.day(),
                hour: at.hour(),
                minute: at.minute(),
            }
        }
    }
}

#[derive(Debug, Clone)]
enum Image {
    Waiting,
    Ready(Arc<[u8]>),
    Gone,
}

#[derive(Debug, Clone, Default)]
pub struct Notices {
    pub items: Vec<Notice>,
    /// 新来的直接顶替
    pub popup: Option<Notice>,
    pub unseen: bool,
    images: HashMap<String, Image>,
    viewing: bool,
    shown: bool,
    hovered: bool,
    dismiss_at: i64,
}

impl Notices {
    pub fn load(saved: Option<&Value>) -> Self {
        let items = saved
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Notice::read)
            .collect();
        Self {
            items,
            ..Self::default()
        }
    }

    fn save(&mut self, out: &mut Vec<Command>) {
        let kept: HashSet<&String> = self
            .items
            .iter()
            .chain(&self.popup)
            .flat_map(Notice::sources)
            .collect();
        self.images.retain(|src, _| kept.contains(src));
        out.push(Command::Store(KEY, json!(self.items)));
    }

    pub fn take(
        &mut self,
        batch: Vec<NotificationItem>,
        popup: bool,
        now: i64,
        out: &mut Vec<Command>,
    ) {
        let mut known: HashSet<String> = self.items.iter().map(|n| n.key.clone()).collect();
        let mut fresh: Vec<Notice> = batch.into_iter().map(Notice::new).collect();
        fresh.retain(|n| known.insert(n.key.clone()));
        fresh.sort_by_key(|n| std::cmp::Reverse(n.item.arrival));
        let Some(first) = fresh.first().cloned() else {
            return;
        };
        self.items.splice(0..0, fresh);
        self.items
            .sort_by_key(|n| std::cmp::Reverse(n.item.arrival));
        self.items.truncate(MAX_ITEMS);
        self.unseen = !self.viewing;
        if popup && !self.viewing {
            request(&mut self.images, &first, out);
            self.popup = Some(first);
            self.dismiss_at = now + POPUP_MS;
        }
        self.save(out);
        self.request_listed(out);
    }

    fn request_listed(&mut self, out: &mut Vec<Command>) {
        if !self.viewing {
            return;
        }
        for notice in self.items.iter().take(MAX_IMAGES) {
            request(&mut self.images, notice, out);
        }
    }

    pub fn image(&self, notice: &Notice) -> Option<&Arc<[u8]>> {
        notice.sources().find_map(|src| match self.images.get(src) {
            Some(Image::Ready(bytes)) => Some(bytes),
            _ => None,
        })
    }

    /// 图还在路上 含解码中
    pub fn pending(&self, notice: &Notice) -> bool {
        let mut images = notice.sources().filter_map(|src| self.images.get(src));
        images.any(|image| !matches!(image, Image::Gone))
    }

    pub fn uses(&self, src: &str) -> bool {
        self.images.contains_key(src)
    }

    /// 解码失败也按 None 报
    pub fn set_image(&mut self, src: &str, bytes: Option<Arc<[u8]>>, out: &mut Vec<Command>) {
        let Some(image) = self.images.get_mut(src) else {
            return;
        };
        *image = bytes.map_or(Image::Gone, Image::Ready);
        for notice in self.items.iter().chain(&self.popup) {
            if notice.sources().any(|s| s == src) {
                request(&mut self.images, notice, out);
            }
        }
    }

    pub fn view(&mut self, on: bool, out: &mut Vec<Command>) {
        if on == self.viewing {
            return;
        }
        self.viewing = on;
        if on {
            self.close_popup();
            self.unseen = false;
            self.request_listed(out);
        }
    }

    pub fn show_popup(&mut self, on: bool, now: i64) {
        if on && !self.shown {
            self.dismiss_at = now + POPUP_MS;
        }
        self.shown = on;
    }

    pub fn hover_popup(&mut self, on: bool, now: i64) {
        self.hovered = on;
        if !on {
            self.dismiss_at = self.dismiss_at.max(now + POPUP_LINGER_MS);
        }
    }

    pub fn open_popup(&mut self, out: &mut Vec<Command>) {
        if let Some(notice) = &self.popup {
            out.push(notice.activate());
        }
        self.close_popup();
    }

    pub fn close_popup(&mut self) {
        self.popup = None;
    }

    pub fn next(&self) -> Option<i64> {
        (self.popup.is_some() && self.shown && !self.hovered).then_some(self.dismiss_at)
    }

    pub fn tick(&mut self, now: i64) {
        self.dismiss_at = self.dismiss_at.min(now + POPUP_MS);
        if self.next().is_some_and(|at| now >= at) {
            self.close_popup();
        }
    }

    pub fn remove(&mut self, key: &str, out: &mut Vec<Command>) {
        self.items.retain(|n| n.key != key);
        self.save(out);
    }

    pub fn clear(&mut self, out: &mut Vec<Command>) {
        self.items.clear();
        self.save(out);
    }
}

fn request(images: &mut HashMap<String, Image>, notice: &Notice, out: &mut Vec<Command>) {
    for src in notice.sources() {
        match images.get(src) {
            Some(Image::Gone) => {}
            Some(_) => return,
            None => {
                images.insert(src.clone(), Image::Waiting);
                out.push(Command::NotifyImage(src.clone()));
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_790_000_000_000;

    fn item(id: i64, arrival: i64) -> NotificationItem {
        NotificationItem {
            id,
            aumid: "Tencent.WeChat".into(),
            app: "微信".into(),
            icon: format!("icon{id}"),
            image: format!("image{id}"),
            title: format!("张三{id}"),
            body: "晚上一起吃饭".into(),
            launch: "weixin://chat".into(),
            atype: "protocol".into(),
            arrival,
        }
    }

    fn keys(n: &Notices) -> Vec<&str> {
        n.items.iter().map(|n| n.key.as_str()).collect()
    }

    fn saved() -> Value {
        json!([{
            "id": 812, "aumid": "Tencent.WeChat", "app": "微信", "icon": "", "image": "C:\\a.png",
            "title": "张三", "body": "在吗", "launch": "x", "atype": "foreground",
            "arrival": 1_789_999_000_000i64, "key": "812-1789999000000"
        }, {
            "id": 3, "aumid": "wechat", "app": "微信", "icon": "", "image": "",
            "title": "", "body": "", "launch": "", "atype": "",
            "arrival": 1_789_990_000_000i64, "key": "3-1789990000000"
        }])
    }

    fn stored(out: &[Command]) -> Vec<&Value> {
        out.iter()
            .filter_map(|c| match c {
                Command::Store(KEY, v) => Some(v),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn history_round_trips() {
        let mut n = Notices::load(Some(&saved()));
        let mut out = Vec::new();
        n.remove("none", &mut out);
        assert_eq!(stored(&out), [&saved()]);
        n.take(vec![item(9, NOW)], false, NOW, &mut out);
        let again = Notices::load(stored(&out).last().copied());
        assert_eq!(keys(&again), keys(&n));
        assert_eq!(again.items[0].item.body, "晚上一起吃饭");
    }

    #[test]
    fn broken_history_keeps_the_rest() {
        let mut raw = saved();
        let list = raw.as_array_mut().unwrap();
        list.insert(0, json!(null));
        list.insert(1, json!({ "id": "7", "title": "x" }));
        list.push(json!({ "id": 5, "title": "旧", "body": 3, "arrival": 10 }));
        let n = Notices::load(Some(&raw));
        assert_eq!(keys(&n), ["812-1789999000000", "3-1789990000000", "5-10"]);
        assert_eq!(n.items[2].title(), "旧");
        assert_eq!(n.items[2].item.body, "");
        for bad in [json!({}), json!("x"), json!(null)] {
            assert!(Notices::load(Some(&bad)).items.is_empty());
        }
        assert!(Notices::load(None).items.is_empty());
    }

    #[test]
    fn newest_first_without_repeats() {
        let mut n = Notices::default();
        let mut out = Vec::new();
        n.take(
            vec![item(1, 10), item(2, 30), item(1, 10)],
            true,
            NOW,
            &mut out,
        );
        assert_eq!(keys(&n), ["2-30", "1-10"]);
        assert_eq!(n.popup.as_ref().unwrap().key, "2-30");
        n.take(vec![item(3, 20)], true, NOW, &mut out);
        assert_eq!(keys(&n), ["2-30", "3-20", "1-10"]);
        assert_eq!(n.popup.as_ref().unwrap().key, "3-20");
        out.clear();
        n.take(vec![item(1, 10)], true, NOW, &mut out);
        assert!(out.is_empty());
        n.take(
            (10..200).map(|i| item(i, i + 100)).collect(),
            true,
            NOW,
            &mut out,
        );
        assert_eq!(n.items.len(), 100);
        assert_eq!(n.items[0].key, "199-299");
    }

    #[test]
    fn unseen_until_the_page_opens() {
        let mut n = Notices::default();
        let mut out = Vec::new();
        n.take(vec![item(1, 10)], true, NOW, &mut out);
        assert!(n.unseen);
        n.view(true, &mut out);
        assert!(!n.unseen && n.popup.is_none());
        n.take(vec![item(2, 20)], false, NOW, &mut out);
        assert!(!n.unseen && n.popup.is_none());
        n.view(false, &mut out);
        n.take(vec![item(3, 30)], false, NOW, &mut out);
        assert!(n.unseen);
    }

    fn popped() -> Notices {
        let mut n = Notices::default();
        n.take(vec![item(1, 10)], true, NOW, &mut Vec::new());
        n
    }

    #[test]
    fn popup_counts_only_while_shown() {
        let mut n = popped();
        assert_eq!(n.next(), None);
        n.tick(NOW + 60_000);
        assert!(n.popup.is_some());
        n.show_popup(true, NOW + 60_000);
        assert_eq!(n.next(), Some(NOW + 65_000));
        n.show_popup(true, NOW + 62_000);
        n.tick(NOW + 64_999);
        assert!(n.popup.is_some());
        n.tick(NOW + 65_000);
        assert!(n.popup.is_none());
        assert_eq!(n.next(), None);
    }

    #[test]
    fn popup_waits_under_the_pointer() {
        let mut n = popped();
        n.show_popup(true, NOW);
        n.hover_popup(true, NOW + 1000);
        assert_eq!(n.next(), None);
        n.tick(NOW + 9000);
        assert!(n.popup.is_some());
        n.hover_popup(false, NOW + 9000);
        assert_eq!(n.next(), Some(NOW + 11_000));
        n.hover_popup(true, NOW + 9100);
        n.close_popup();
        n.take(vec![item(2, 20)], true, NOW + 9200, &mut Vec::new());
        assert_eq!(n.next(), None);
        n.hover_popup(false, NOW + 9300);
        assert_eq!(n.next(), Some(NOW + 14_200));
    }

    #[test]
    fn popup_leaves_even_if_the_clock_is_set_back() {
        let mut n = popped();
        n.show_popup(true, NOW);
        let back = NOW - 3_600_000;
        n.tick(back);
        n.tick(back + POPUP_MS);
        assert!(n.popup.is_none());
    }

    #[test]
    fn opening_the_popup_activates_its_app() {
        let mut n = popped();
        let mut out = Vec::new();
        n.open_popup(&mut out);
        assert_eq!(
            out,
            [Command::Activate {
                aumid: "Tencent.WeChat".into(),
                launch: "weixin://chat".into(),
                kind: "protocol".into(),
            }]
        );
        assert!(n.popup.is_none());
        n.open_popup(&mut out);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn avatar_falls_back_to_the_app_icon() {
        let mut n = popped();
        let mut out = Vec::new();
        let ask = |src: &str| Command::NotifyImage(src.into());
        n.view(true, &mut out);
        assert!(out.is_empty());
        assert!(n.pending(&n.items[0]));
        n.set_image("image1", None, &mut out);
        assert_eq!(out, [ask("icon1")]);
        assert!(n.pending(&n.items[0]));
        let png: Arc<[u8]> = Arc::from([1u8, 2]);
        n.set_image("icon1", Some(png.clone()), &mut out);
        assert_eq!(n.image(&n.items[0]), Some(&png));
        n.set_image("icon1", None, &mut out);
        assert_eq!(n.image(&n.items[0]), None);
        assert!(!n.pending(&n.items[0]));
        n.set_image("cover", Some(png), &mut out);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn images_load_with_the_page_and_go_with_the_items() {
        let list: Vec<Value> = (0..60).map(|i| json!(Notice::new(item(i, i)))).collect();
        let mut n = Notices::load(Some(&json!(list)));
        let mut out = Vec::new();
        n.view(true, &mut out);
        assert_eq!(out.len(), 40);
        n.view(true, &mut out);
        assert_eq!(out.len(), 40);
        n.set_image("image0", Some(Arc::from([1u8])), &mut out);
        n.clear(&mut out);
        assert!(n.images.is_empty());
        assert_eq!(out.last(), Some(&Command::Store(KEY, json!([]))));
    }

    #[test]
    fn privacy_masks_only_what_is_asked() {
        let notice = Notice::new(item(1, 10));
        let mut p = NotificationsPrivacy::default();
        let plain = Mask {
            blur_avatar: false,
            blur_name: false,
            body: Some("晚上一起吃饭"),
        };
        assert_eq!(Mask::new(&notice, &p), plain);
        p.enabled = true;
        let mask = Mask::new(&notice, &p);
        assert!(mask.blur_avatar && mask.blur_name);
        assert_eq!(mask.body, None);
        p.body_text = "有新消息".into();
        assert_eq!(Mask::new(&notice, &p).body, Some("有新消息"));
        p.replace_body = false;
        p.blur_name = false;
        let mask = Mask::new(&notice, &p);
        assert_eq!((mask.blur_name, mask.body), (false, plain.body));
    }

    #[test]
    fn nameless_notice_uses_its_app() {
        let mut one = Notice::new(item(1, 10));
        one.item.title.clear();
        assert_eq!((one.title(), one.letter()), ("微信", '微'));
        one.item.app.clear();
        assert_eq!(one.letter(), '?');
    }

    #[test]
    fn ages_read_from_minutes_to_dates() {
        let now: ZonedDateTime = "2026-12-23T15:04:00+08:00[Asia/Shanghai]".parse().unwrap();
        let before = |ms: i64| ago(now.timestamp().as_millisecond() - ms, &now);
        assert_eq!(before(-5000), Ago::Now);
        assert_eq!(before(59_999), Ago::Now);
        assert_eq!(before(60_000), Ago::Minutes(1));
        assert_eq!(before(3_599_999), Ago::Minutes(59));
        assert_eq!(before(3_600_000), Ago::Hours(1));
        assert_eq!(before(86_399_999), Ago::Hours(23));
        assert_eq!(
            before(86_400_000),
            Ago::Date {
                month: 12,
                day: 22,
                hour: 15,
                minute: 4
            }
        );
        ago(i64::MIN / 2, &now);
    }
}
