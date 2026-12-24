use island_core::settings::patch;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::message::{Clip, Command, Lang};

pub const KEY: &str = "clipboardHistory";
pub const PINNED_KEY: &str = "clipboardPinned";

const MAX_ITEMS: usize = 100;
/// 复制图片时代替正文
const PICTURE: [&str; 2] = ["[图片]", "[Image]"];

impl Clip {
    /// 重启重读时会再记下这一条
    pub fn holds(&self, text: &str) -> bool {
        match self {
            Self::Text(whole) => whole == text,
            Self::Files(paths) => paths.iter().any(|path| path == text),
            Self::Image => PICTURE.contains(&text),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Url,
    Email,
    Phone,
    Image,
    Audio,
    Video,
    File,
    Json,
    #[default]
    Text,
}

impl Kind {
    pub fn of(text: &str) -> Self {
        let t = text.trim();
        if PICTURE.contains(&t) {
            return Self::Image;
        }
        let web = web_prefix(t) > 0;
        let ext = t
            .rsplit_once('.')
            .map(|(_, ext)| ext.to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "mp3" | "wav" | "ogg" | "flac" | "aac" | "m4a" | "wma" => return Self::Audio,
            "mp4" | "webm" | "mov" | "avi" | "mkv" | "wmv" | "flv" => return Self::Video,
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" | "tiff" => {
                return Self::Image
            }
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" if !web => return Self::File,
            _ => {}
        }
        if web && t.len() > web_prefix(t) && !t.contains(char::is_whitespace) {
            Self::Url
        } else if is_email(t) {
            Self::Email
        } else if is_phone(t, &[(3, 4), (3, 4), (4, 6)]) {
            Self::Phone
        } else if t.starts_with(['[', '{']) && t.ends_with([']', '}']) {
            Self::Json
        } else {
            Self::Text
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Url => "link",
            Self::Email => "mail",
            Self::Phone => "phone",
            Self::Image => "image",
            Self::Audio => "audio",
            Self::Video => "video",
            Self::File => "file",
            Self::Json => "json",
            Self::Text => "text",
        }
    }
}

fn web_prefix(t: &str) -> usize {
    ["https://", "http://"]
        .into_iter()
        .find(|p| starts_with(t, p))
        .map_or(0, str::len)
}

fn starts_with(t: &str, prefix: &str) -> bool {
    t.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

fn is_email(t: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let all = |s: &str, ok: &dyn Fn(char) -> bool| !s.is_empty() && s.chars().all(ok);
    let loose = |c: char| word(c) || c == '.' || c == '-';
    t.split_once('@').is_some_and(|(name, host)| {
        all(name, &loose)
            && host
                .rsplit_once('.')
                .is_some_and(|(host, top)| all(host, &loose) && all(top, &word))
    })
}

fn is_phone(t: &str, groups: &[(usize, usize)]) -> bool {
    let Some((&(min, max), groups)) = groups.split_first() else {
        return t.is_empty();
    };
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    (min..=max.min(digits)).any(|n| {
        let rest = &t[n..];
        let gap = |c: char| matches!(c, '-' | '.') || c.is_whitespace();
        is_phone(rest, groups)
            || !groups.is_empty() && rest.strip_prefix(gap).is_some_and(|r| is_phone(r, groups))
    })
}

fn first_url(text: &str) -> Option<&str> {
    text.char_indices().find_map(|(at, _)| {
        let rest = &text[at..];
        let prefix = web_prefix(rest);
        if prefix == 0 {
            return None;
        }
        let stop = |c: char| c.is_whitespace() || "<>\"'`".contains(c);
        let end = rest.find(stop).unwrap_or(rest.len());
        // 去尾部误粘标点
        (end > prefix).then(|| rest[..end].trim_end_matches(|c| ".,;:!?)]}'\"".contains(c)))
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    System,
    Manual,
    Ai,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub text: String,
    pub time: i64,
    /// 早期记录没有
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(rename = "type")]
    pub kind: Kind,
}

impl Item {
    fn read(saved: &Value) -> Option<Self> {
        saved["id"].as_str()?;
        let text = saved["text"].as_str()?;
        let kind = Kind::deserialize(&saved["type"]).unwrap_or_else(|_| Kind::of(text));
        Some(Self {
            kind,
            ..patch(saved)
        })
    }

    /// 图片没存下来 只有占位的字
    pub fn copyable(&self) -> bool {
        !PICTURE.contains(&self.text.as_str())
    }

    pub fn openable(&self) -> bool {
        let t = self.text.trim();
        let drive = matches!(t.as_bytes(), [d, b':', b'\\' | b'/', ..] if d.is_ascii_alphabetic());
        matches!(self.kind, Kind::Url | Kind::Email)
            || drive
            || ["http://", "https://", "file://", "/"]
                .iter()
                .any(|p| t.starts_with(p))
    }

    pub fn open(&self) -> Command {
        let text = self.text.trim();
        Command::OpenUrl(if self.kind == Kind::Email {
            format!("mailto:{text}")
        } else if self.kind == Kind::Url || starts_with(text, "file://") {
            text.into()
        } else if web_prefix(text) > 0 {
            first_url(text).unwrap_or(text).into()
        } else {
            format!(
                "file://{}{text}",
                if text.starts_with('/') { "" } else { "/" }
            )
        })
    }

    fn offer(&self) -> Option<Offer> {
        let url = match self.kind {
            Kind::Url => Some(self.text.trim()),
            _ => first_url(&self.text),
        };
        match url {
            Some(url) => Some(Offer::Web(url.into())),
            None => (self.kind == Kind::Email).then(|| Offer::Mail(self.text.trim().into())),
        }
    }
}

pub const OFFER_MS: i64 = 6000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Offer {
    Web(String),
    Mail(String),
}

impl Offer {
    pub fn text(&self) -> &str {
        match self {
            Self::Web(url) => {
                let bare = ["https://", "http://"]
                    .into_iter()
                    .find_map(|p| url.strip_prefix(p));
                bare.map_or(url, |s| s.strip_prefix("www.").unwrap_or(s))
            }
            Self::Mail(address) => address,
        }
    }

    pub fn open(&self) -> Command {
        Command::OpenUrl(match self {
            Self::Web(url) => url.clone(),
            Self::Mail(address) => format!("mailto:{address}"),
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct Clipboard {
    pub history: Vec<Item>,
    pub pinned: Vec<String>,
    pub search: String,
}

impl Clipboard {
    pub fn load(history: Option<&Value>, pinned: Option<&Value>) -> Self {
        let list = |v: Option<&Value>| v.and_then(Value::as_array).cloned().unwrap_or_default();
        Self {
            history: list(history).iter().filter_map(Item::read).collect(),
            pinned: list(pinned)
                .iter()
                .filter_map(|id| id.as_str().map(Into::into))
                .collect(),
            search: String::new(),
        }
    }

    fn save(&self, out: &mut Vec<Command>) {
        out.push(Command::Store(KEY, json!(self.history)));
    }

    fn save_pinned(&self, out: &mut Vec<Command>) {
        out.push(Command::Store(PINNED_KEY, json!(self.pinned)));
    }

    pub fn take(
        &mut self,
        clip: Clip,
        lang: Lang,
        now: i64,
        out: &mut Vec<Command>,
    ) -> Option<Offer> {
        let texts = match clip {
            Clip::Text(text) => vec![text],
            Clip::Files(mut paths) => paths.split_off(paths.len().saturating_sub(MAX_ITEMS)),
            Clip::Image => vec![PICTURE[(lang == Lang::En) as usize].into()],
        };
        let (mut offer, mut saves) = (None, Vec::new());
        for text in texts {
            if self.add(text, Source::System, now, &mut saves) {
                offer = self.history[0].offer().or(offer);
            }
        }
        out.extend(saves.pop());
        offer
    }

    fn add(&mut self, text: String, source: Source, now: i64, out: &mut Vec<Command>) -> bool {
        if text.is_empty() {
            return false;
        }
        let known = self.history.iter().position(|h| h.text == text);
        if known == Some(0) {
            if self.history[0].source.is_none() {
                self.history[0].source = Some(source);
                self.save(out);
            }
            return false;
        }
        let id = match known {
            Some(at) => self.history.remove(at).id,
            None => self.fresh_id(now),
        };
        let item = Item {
            id,
            kind: Kind::of(&text),
            text,
            time: now,
            source: Some(source),
        };
        self.history.insert(0, item);
        if self.history.len() > MAX_ITEMS {
            let loose = |h: &Item| !self.is_pinned(&h.id);
            let last = self.history.iter().skip(1).rposition(loose);
            self.history.remove(last.map_or(MAX_ITEMS, |at| at + 1));
        }
        self.save(out);
        true
    }

    fn fresh_id(&self, now: i64) -> String {
        let mut id = format!("{now:x}");
        while self.history.iter().any(|h| h.id == id) {
            id.push('0');
        }
        id
    }

    pub fn copy(&mut self, id: &str, now: i64, out: &mut Vec<Command>) {
        if let Some(item) = self.history.iter().find(|h| h.id == id) {
            let text = item.text.clone();
            out.push(Command::Copy(text.clone()));
            self.add(text, Source::Manual, now, out);
        }
    }

    pub fn is_pinned(&self, id: &str) -> bool {
        self.pinned.iter().any(|p| p == id)
    }

    pub fn toggle_pin(&mut self, id: &str, out: &mut Vec<Command>) {
        if self.is_pinned(id) {
            self.pinned.retain(|p| p != id);
        } else {
            self.pinned.insert(0, id.into());
        }
        self.save_pinned(out);
    }

    pub fn remove(&mut self, id: &str, out: &mut Vec<Command>) {
        let gone = self.history.iter().find(|h| h.id == id);
        let gone = gone.map(|h| Command::Uncopy(h.text.clone()));
        self.history.retain(|h| h.id != id);
        self.pinned.retain(|p| p != id);
        self.save(out);
        self.save_pinned(out);
        out.extend(gone);
    }

    pub fn clear(&mut self, out: &mut Vec<Command>) {
        *self = Self::default();
        self.save(out);
        self.save_pinned(out);
        out.push(Command::Copy(String::new()));
    }

    pub fn listed(&self) -> Vec<&Item> {
        let q = self.search.to_lowercase();
        let pinned = self
            .pinned
            .iter()
            .filter_map(|id| self.history.iter().find(|h| h.id == *id));
        let rest = self.history.iter().filter(|h| !self.is_pinned(&h.id));
        pinned
            .chain(rest)
            .filter(|h| q.is_empty() || h.text.to_lowercase().contains(&q))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_790_000_000_000;

    #[test]
    fn detects_what_was_copied() {
        for (text, kind) in [
            ("https://example.com/a?b=1", Kind::Url),
            ("HTTP://EXAMPLE.COM", Kind::Url),
            ("https://", Kind::Text),
            ("看 https://a.b", Kind::Text),
            ("https://a.b/x y", Kind::Text),
            ("https://a.b/c.png", Kind::Image),
            ("https://a.b/c.pdf", Kind::Url),
            (r"C:\文件\报告.PDF", Kind::File),
            ("song.flac", Kind::Audio),
            ("clip.mkv", Kind::Video),
            (" me.x-y@mail.example.com ", Kind::Email),
            ("me@localhost", Kind::Text),
            ("me@a.b-c", Kind::Text),
            ("138-1234-5678", Kind::Phone),
            ("13812345678", Kind::Phone),
            ("0431 8888 6666", Kind::Phone),
            ("138--1234-5678", Kind::Text),
            ("138-1234-5678-", Kind::Text),
            ("123456789", Kind::Text),
            ("123456789012345", Kind::Text),
            (r#"{"a":1}"#, Kind::Json),
            ("[1, 2]", Kind::Json),
            ("[图片]", Kind::Image),
            ("[", Kind::Text),
            ("", Kind::Text),
            ("你好", Kind::Text),
        ] {
            assert_eq!(Kind::of(text), kind, "{text}");
        }
    }

    #[test]
    fn finds_the_first_link_in_a_text() {
        for (text, url) in [
            ("见 https://a.b/c, 谢谢", Some("https://a.b/c")),
            ("(HTTP://a.b/c).", Some("HTTP://a.b/c")),
            ("https:// http://b.c", Some("http://b.c")),
            ("<a href=\"https://a.b\">https://c.d", Some("https://a.b")),
            ("没有", None),
        ] {
            assert_eq!(first_url(text), url, "{text}");
        }
    }

    #[test]
    fn long_text_and_many_files_are_quick() {
        let begin = std::time::Instant::now();
        let mut c = Clipboard::default();
        system(&mut c, &"QUJD".repeat(64 << 10), NOW);
        let files = (0..20_000).map(|i| format!(r"C:\{i}.jpg")).collect();
        c.take(Clip::Files(files), Lang::Zh, NOW, &mut Vec::new());
        assert_eq!(c.history[0].text, r"C:\19999.jpg");
        assert!(begin.elapsed().as_secs() < 2);
    }

    fn saved() -> Value {
        json!([
            { "id": "mfx1abcq2", "text": "https://a.b", "time": NOW - 5, "source": "system", "type": "url" },
            { "id": "mfx1abcq3", "text": "hi", "time": NOW - 9, "source": "manual", "type": "text" },
            { "id": "mfx1abcq4", "text": "[图片]", "time": NOW - 9, "source": "ai", "type": "json" }
        ])
    }

    fn stored<'a>(key: &str, out: &'a [Command]) -> Option<&'a Value> {
        out.iter().rev().find_map(|c| match c {
            Command::Store(k, v) if *k == key => Some(v),
            _ => None,
        })
    }

    fn loaded() -> Clipboard {
        Clipboard::load(Some(&saved()), Some(&json!(["mfx1abcq3", "gone"])))
    }

    fn texts(c: &Clipboard) -> Vec<&str> {
        c.history.iter().map(|h| h.text.as_str()).collect()
    }

    fn system(c: &mut Clipboard, text: &str, now: i64) -> Option<Offer> {
        c.take(Clip::Text(text.into()), Lang::Zh, now, &mut Vec::new())
    }

    #[test]
    fn history_and_pins_round_trip() {
        let mut c = loaded();
        let mut out = Vec::new();
        c.remove("none", &mut out);
        assert_eq!(stored(KEY, &out), Some(&saved()));
        assert_eq!(
            stored(PINNED_KEY, &out),
            Some(&json!(["mfx1abcq3", "gone"]))
        );
    }

    #[test]
    fn early_records_keep_their_shape() {
        let early = json!([{ "id": "a", "text": "me@a.b", "time": 5 }]);
        let mut c = Clipboard::load(Some(&early), None);
        let mut out = Vec::new();
        assert_eq!(c.history[0].kind, Kind::Email);
        c.remove("none", &mut out);
        let want = json!([{ "id": "a", "text": "me@a.b", "time": 5, "type": "email" }]);
        assert_eq!(stored(KEY, &out), Some(&want));
        assert_eq!(system(&mut c, "me@a.b", NOW), None);
        assert_eq!(c.history[0].source, Some(Source::System));
        assert_eq!(c.history[0].time, 5);
    }

    #[test]
    fn broken_history_keeps_the_rest() {
        let mut raw = saved();
        let list = raw.as_array_mut().unwrap();
        list[1]["type"] = json!("zip");
        list[1]["source"] = json!(9);
        list[1]["time"] = json!("昨天");
        list.insert(0, json!(null));
        list.insert(1, json!({ "id": "x", "text": 5 }));
        list.push(json!({ "text": "没有 id" }));
        let c = Clipboard::load(Some(&raw), Some(&json!([1, "mfx1abcq2"])));
        assert_eq!(texts(&c), ["https://a.b", "hi", "[图片]"]);
        let hi = &c.history[1];
        assert_eq!((hi.kind, hi.source, hi.time), (Kind::Text, None, 0));
        assert_eq!(c.pinned, ["mfx1abcq2"]);
        for bad in [json!({}), json!("x"), json!(null)] {
            let c = Clipboard::load(Some(&bad), Some(&bad));
            assert!(c.history.is_empty() && c.pinned.is_empty());
        }
    }

    #[test]
    fn repeats_move_to_the_top_with_their_id() {
        let mut c = loaded();
        let mut out = Vec::new();
        c.take(Clip::Text("hi".into()), Lang::Zh, NOW, &mut out);
        assert_eq!(texts(&c), ["hi", "https://a.b", "[图片]"]);
        let top = &c.history[0];
        assert_eq!((top.id.as_str(), top.time), ("mfx1abcq3", NOW));
        assert_eq!(top.source, Some(Source::System));
        out.clear();
        c.take(Clip::Text("hi".into()), Lang::Zh, NOW + 1, &mut out);
        c.take(Clip::Text(String::new()), Lang::Zh, NOW + 1, &mut out);
        assert!(out.is_empty());
        assert_eq!(c.history[0].time, NOW);
    }

    #[test]
    fn keeps_a_hundred_with_unique_ids() {
        let mut c = Clipboard::default();
        let files = (0..120).map(|i| format!(r"C:\{i}.txt")).collect();
        let mut out = Vec::new();
        c.take(Clip::Files(files), Lang::Zh, NOW, &mut out);
        assert_eq!(out, [Command::Store(KEY, json!(c.history))]);
        assert_eq!(c.history.len(), 100);
        assert_eq!(c.history[0].text, r"C:\119.txt");
        let ids: std::collections::HashSet<_> = c.history.iter().map(|h| &h.id).collect();
        assert_eq!(ids.len(), 100);
    }

    #[test]
    fn pinned_items_outlive_the_limit() {
        let mut c = loaded();
        for i in 0..200 {
            system(&mut c, &format!("第 {i} 条"), NOW + i);
        }
        assert_eq!(c.history.len(), 100);
        assert_eq!(c.listed()[0].text, "hi");
        c.pinned = c.history.iter().map(|h| h.id.clone()).collect();
        system(&mut c, "新的", NOW + 200);
        assert_eq!(
            (c.history.len(), c.listed()[99].text.as_str()),
            (100, "新的")
        );
    }

    #[test]
    fn image_leaves_a_placeholder() {
        let mut c = Clipboard::default();
        let mut out = Vec::new();
        assert_eq!(c.take(Clip::Image, Lang::Zh, NOW, &mut out), None);
        assert_eq!(c.take(Clip::Image, Lang::En, NOW, &mut out), None);
        assert_eq!(texts(&c), ["[Image]", "[图片]"]);
    }

    #[test]
    fn copied_links_are_offered_once() {
        let mut c = Clipboard::default();
        let offer = system(&mut c, " https://www.a.b/c?d ", NOW).unwrap();
        assert_eq!(offer.text(), "a.b/c?d");
        assert_eq!(offer.open(), Command::OpenUrl("https://www.a.b/c?d".into()));
        assert_eq!(system(&mut c, " https://www.a.b/c?d ", NOW), None);
        let offer = system(&mut c, "两个 http://x.y http://z.w", NOW).unwrap();
        assert_eq!(offer.text(), "x.y");
        let offer = system(&mut c, "me@a.b", NOW).unwrap();
        assert_eq!(offer.text(), "me@a.b");
        assert_eq!(offer.open(), Command::OpenUrl("mailto:me@a.b".into()));
        assert_eq!(system(&mut c, "普通文字", NOW), None);
    }

    #[test]
    fn copying_from_the_list_offers_nothing() {
        let mut c = loaded();
        let mut out = Vec::new();
        c.copy("mfx1abcq3", NOW, &mut out);
        assert_eq!(out[0], Command::Copy("hi".into()));
        assert_eq!(c.history[0].source, Some(Source::Manual));
        c.copy("none", NOW, &mut out);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn pins_lead_the_list() {
        let mut c = loaded();
        let ids = |c: &Clipboard| c.listed().iter().map(|h| h.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&c), ["mfx1abcq3", "mfx1abcq2", "mfx1abcq4"]);
        let mut out = Vec::new();
        c.toggle_pin("mfx1abcq4", &mut out);
        assert_eq!(ids(&c), ["mfx1abcq4", "mfx1abcq3", "mfx1abcq2"]);
        c.toggle_pin("mfx1abcq3", &mut out);
        assert_eq!(
            out.last(),
            Some(&Command::Store(PINNED_KEY, json!(["mfx1abcq4", "gone"])))
        );
        c.search = "HTTPS".into();
        assert_eq!(ids(&c), ["mfx1abcq2"]);
    }

    #[test]
    fn a_clip_holds_what_reading_it_would_record() {
        let files = Clip::Files(vec![r"C:\a".into(), r"C:\b".into()]);
        assert!(files.holds(r"C:\b") && !files.holds(r"C:\c"));
        assert!(Clip::Text("a".into()).holds("a") && !Clip::Text("a ".into()).holds("a"));
        for lang in [Lang::Zh, Lang::En] {
            let mut c = Clipboard::default();
            c.take(Clip::Image, lang, NOW, &mut Vec::new());
            assert!(Clip::Image.holds(&c.history[0].text));
        }
        assert!(!Clip::Image.holds("a"));
    }

    #[test]
    fn deleting_one_takes_it_off_the_clipboard() {
        let mut c = loaded();
        let mut out = Vec::new();
        c.remove("mfx1abcq3", &mut out);
        assert_eq!(c.pinned, ["gone"]);
        assert_eq!(out.last(), Some(&Command::Uncopy("hi".into())));
        for id in ["mfx1abcq2", "mfx1abcq4"] {
            c.remove(id, &mut out);
        }
        assert!(c.history.is_empty());
        assert!(!out.contains(&Command::Copy(String::new())));
    }

    #[test]
    fn emptying_the_history_empties_the_clipboard() {
        let mut c = loaded();
        c.search = "h".into();
        let mut out = Vec::new();
        c.clear(&mut out);
        assert!(c.listed().is_empty() && c.search.is_empty());
        assert_eq!(
            out,
            [
                Command::Store(KEY, json!([])),
                Command::Store(PINNED_KEY, json!([])),
                Command::Copy(String::new())
            ]
        );
    }

    #[test]
    fn opens_links_mail_and_paths() {
        let item = |text: &str| Item {
            text: text.into(),
            kind: Kind::of(text),
            ..Item::default()
        };
        for (text, openable, url) in [
            ("https://a.b", true, "https://a.b"),
            ("me@a.b", true, "mailto:me@a.b"),
            (r"C:\a.txt", true, r"file:///C:\a.txt"),
            ("/a.txt", true, "file:///a.txt"),
            (" https://a.b/c_(d) ", true, "https://a.b/c_(d)"),
            ("me@a.b\n", true, "mailto:me@a.b"),
            ("https://a.b/c, 周三看", true, "https://a.b/c"),
            ("C:/mailto:/a", true, "file:///C:/mailto:/a"),
            ("你好", false, "file:///你好"),
        ] {
            assert_eq!(item(text).openable(), openable, "{text}");
            assert_eq!(item(text).open(), Command::OpenUrl(url.into()));
        }
    }

    #[test]
    fn a_mail_offer_drops_the_line_break() {
        let mut c = Clipboard::default();
        let clip = Clip::Text("a@b.com\r\n".into());
        let offer = c.take(clip, Lang::Zh, 0, &mut vec![]).unwrap();
        assert_eq!(offer.text(), "a@b.com");
        assert_eq!(offer.open(), Command::OpenUrl("mailto:a@b.com".into()));
    }
}
