use island_core::settings::WeatherConfig;
use island_core::WeatherCity;
use jiff::civil::{Date, Weekday};
use jiff::Timestamp;
use serde_json::Value;

use crate::message::{Command, Lang, WeatherData, WeatherReply};

const REFRESH_MS: i64 = 600_000;
const RETRY_MS: i64 = 30_000;
const HOURLY_COUNT: usize = 23;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Clear,
    Partly,
    Cloudy,
    Fog,
    Rain,
    RainHeavy,
    Snow,
    Thunder,
}

impl Kind {
    /// MSN symbol 形如 d210 昼夜 云量 降水强度 降水类型
    pub fn from_msn(symbol: &str) -> Option<Self> {
        let digits = symbol.strip_prefix(['d', 'n'])?.as_bytes();
        let &[cloud @ b'0'..=b'9', intensity @ b'0'..=b'9', form @ b'0'..=b'9'] = digits else {
            return None;
        };
        Some(match (cloud, intensity, form) {
            (_, b'4', _) => Self::Thunder,
            (b'6'.., _, b'3') => Self::Rain,
            (b'6'.., _, _) => Self::Fog,
            (_, b'1'.., b'2') => Self::Snow,
            (_, b'3', _) => Self::RainHeavy,
            (_, b'1'.., _) => Self::Rain,
            (b'0' | b'1', _, _) => Self::Clear,
            (b'2', _, _) => Self::Partly,
            _ => Self::Cloudy,
        })
    }

    pub fn from_wmo(code: i64) -> Self {
        match code {
            ..=1 => Self::Clear,
            2 => Self::Partly,
            45 | 48 => Self::Fog,
            65 | 82 => Self::RainHeavy,
            71..=77 | 85 | 86 => Self::Snow,
            95.. => Self::Thunder,
            51..=81 => Self::Rain,
            _ => Self::Cloudy,
        }
    }
}

/// 与天气图标的文件名一致
pub fn art(kind: Option<Kind>, night: bool) -> &'static str {
    match (kind.unwrap_or(Kind::Cloudy), night) {
        (Kind::Clear, false) => "clear-day",
        (Kind::Clear, true) => "clear-night",
        (Kind::Partly, false) => "partly-day",
        (Kind::Partly, true) => "partly-night",
        (Kind::Cloudy, _) => "cloudy",
        (Kind::Fog, _) => "fog",
        (Kind::Rain, _) => "rain",
        (Kind::RainHeavy, _) => "rain-heavy",
        (Kind::Snow, _) => "snow",
        (Kind::Thunder, _) => "thunder",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hour {
    pub time: i64,
    /// 当地钟点
    pub hour: u8,
    pub temp: i32,
    pub kind: Option<Kind>,
    pub night: bool,
    pub pop: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    /// 当地星期
    pub weekday: Weekday,
    pub hi: i32,
    pub lo: i32,
    pub kind: Option<Kind>,
    pub pop: i32,
    pub cap_day: String,
    pub rain: f64,
    /// 当地钟点
    pub sunrise: String,
    pub sunset: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Nowcast {
    pub summary: String,
    pub short: String,
    pub values: Vec<f64>,
    pub step_min: f64,
}

fn round(v: f64) -> i32 {
    // 半数向上 负数亦然
    (v + 0.5).floor() as i32
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().into()
}

fn number(v: &Value) -> Option<i32> {
    v.as_f64().map(round)
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn epoch(v: &Value) -> Option<i64> {
    let at: Timestamp = v.as_str()?.parse().ok()?;
    Some(at.as_millisecond())
}

/// 取当地钟点 不经本机时区换算
fn local_hm(v: &Value) -> String {
    let iso = v.as_str().unwrap_or_default();
    iso.get(11..16).unwrap_or_default().into()
}

fn local_date(v: &Value) -> Option<Date> {
    v.as_str()?.get(..10)?.parse().ok()
}

pub fn hours_after(days: &Value, now: i64, count: usize) -> Vec<Hour> {
    let point = |h: &Value| {
        let symbol = h["symbol"].as_str()?;
        Some(Hour {
            time: epoch(&h["valid"])?,
            hour: h["valid"].as_str()?.get(11..13)?.parse().ok()?,
            temp: number(&h["temp"])?,
            kind: Kind::from_msn(symbol),
            night: symbol.starts_with('n'),
            pop: number(&h["precip"]).unwrap_or(0),
        })
    };
    list(days)
        .flat_map(|d| list(&d["hourly"]))
        .filter_map(point)
        .filter(|h| h.time > now)
        .take(count)
        .collect()
}

pub fn daily_points(days: &Value) -> Vec<Day> {
    let point = |d: &Value| {
        let (daily, almanac) = (&d["daily"], &d["almanac"]);
        Some(Day {
            weekday: local_date(&daily["valid"])?.weekday(),
            hi: number(&daily["tempHi"])?,
            lo: number(&daily["tempLo"])?,
            kind: Kind::from_msn(daily["symbol"].as_str()?),
            pop: number(&daily["precip"]).unwrap_or(0),
            cap_day: text(&daily["day"]["cap"]),
            rain: daily["rainAmount"].as_f64().unwrap_or(0.0),
            sunrise: local_hm(&almanac["sunrise"]),
            sunset: local_hm(&almanac["sunset"]),
        })
    };
    list(days).filter_map(point).collect()
}

pub fn nowcast_of(n: &Value) -> Option<Nowcast> {
    let summary = n["summary"].as_str().filter(|s| !s.is_empty())?;
    Some(Nowcast {
        summary: summary.strip_suffix(['。', '.']).unwrap_or(summary).into(),
        short: text(&n["shortSummary"]),
        values: list(&n["precipitation"])
            .filter_map(Value::as_f64)
            .collect(),
        step_min: n["minutesBetweenHorrizons"].as_f64()?,
    })
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Today,
    Rain,
    Week,
    More,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Desc<'a> {
    Loading,
    Failed,
    /// MSN 已按语言本地化的天气描述
    Cap(&'a str),
    /// WMO 天气代码
    Code(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hint<'a> {
    Rain(&'a str),
    Warmer(i32),
    Cooler(i32),
    Tomorrow { cap: &'a str, lo: i32, hi: i32 },
}

pub fn active_city(config: &WeatherConfig) -> Option<&WeatherCity> {
    let picked = config.cities.iter().find(|c| c.id == config.active);
    picked.or_else(|| config.cities.first().filter(|_| !config.auto))
}

/// 仅 MSN 有
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Detail {
    pub feels: Option<i32>,
    pub humidity: Option<i32>,
    pub wind: String,
    pub uv: String,
    /// km
    pub visibility: Option<f64>,
    pub air: String,
    pub hourly: Vec<Hour>,
    pub daily: Vec<Day>,
    pub nowcast: Option<Nowcast>,
}

#[derive(Debug, Clone)]
pub struct Weather {
    pub city: String,
    /// IP 定位到的城市
    pub located: String,
    pub temp: Option<i32>,
    pub hi: Option<i32>,
    pub lo: Option<i32>,
    pub kind: Option<Kind>,
    pub detail: Detail,
    pub view: View,
    cap: Option<String>,
    code: Option<i64>,
    night: Option<bool>,
    failed: bool,
    failures: u32,
    loading: bool,
    refetch: bool,
    target: Option<WeatherCity>,
    /// 正在拉取的城市 自动定位为 None
    asked: Option<String>,
    /// 现有数据所属的城市
    owner: Option<String>,
    lang: Lang,
    due: i64,
}

impl Weather {
    pub fn new(config: &WeatherConfig, lang: Lang, now: i64, out: &mut Vec<Command>) -> Self {
        let mut weather = Self {
            city: String::new(),
            located: String::new(),
            temp: None,
            hi: None,
            lo: None,
            kind: None,
            detail: Detail::default(),
            view: View::Today,
            cap: None,
            code: None,
            night: None,
            failed: false,
            failures: 0,
            loading: false,
            refetch: false,
            target: active_city(config).cloned(),
            asked: None,
            owner: None,
            lang,
            due: now + REFRESH_MS,
        };
        weather.fetch(out);
        weather
    }

    /// 换语言不重取 下次刷新生效
    pub fn configure(&mut self, config: &WeatherConfig, lang: Lang, out: &mut Vec<Command>) {
        self.lang = lang;
        let old = self.target_id();
        self.target = active_city(config).cloned();
        if self.target_id() != old {
            self.failures = 0;
            self.fetch(out);
        }
    }

    fn target_id(&self) -> Option<String> {
        self.target.as_ref().map(|c| c.id.clone())
    }

    pub fn next(&self) -> i64 {
        self.due
    }

    pub fn tick(&mut self, now: i64, out: &mut Vec<Command>) {
        if !(self.due - REFRESH_MS..self.due).contains(&now) {
            self.due = now + REFRESH_MS;
            self.fetch(out);
        }
    }

    fn fetch(&mut self, out: &mut Vec<Command>) {
        // 拉取中切了城市 结束后再拉一次
        if self.loading {
            self.refetch = true;
            return;
        }
        self.loading = true;
        self.failed = false;
        self.asked = self.target_id();
        out.push(Command::Weather(
            self.target.clone().map(Box::new),
            self.lang,
        ));
    }

    pub fn take(&mut self, reply: WeatherReply, now: i64, out: &mut Vec<Command>) {
        self.loading = false;
        if !reply.located.is_empty() {
            self.located = reply.located;
        }
        self.failed = match &reply.data {
            WeatherData::Msn(data) => self.read_msn(data, now).is_none(),
            WeatherData::Basic(data) => {
                self.read_basic(data);
                false
            }
            WeatherData::Failed => true,
        };
        if self.failed {
            self.due = now + (RETRY_MS << self.failures.min(5)).min(REFRESH_MS);
            self.failures += 1;
        } else {
            self.due = now + REFRESH_MS;
            self.failures = 0;
            self.owner = self.asked.take();
            self.city = reply.city;
        }
        if self.view == View::Rain && self.rain().is_none() {
            self.view = View::Today;
        }
        if std::mem::take(&mut self.refetch) {
            self.failures = 0;
            self.fetch(out);
        }
    }

    fn read_msn(&mut self, data: &Value, now: i64) -> Option<()> {
        let weather = &data["responses"][0]["weather"][0];
        let current = &weather["current"];
        let symbol = current["symbol"].as_str()?;
        let temp = number(&current["temp"])?;
        let join = |a: String, b: &Value| format!("{a} {}", text(b)).trim().to_string();
        let wind = match (text(&current["pvdrWindDir"]), text(&current["pvdrWindSpd"])) {
            (dir, speed) if !dir.is_empty() && !speed.is_empty() => format!("{dir} {speed}"),
            _ => number(&current["windSpd"]).map_or(String::new(), |v| format!("{v} km/h")),
        };
        let with_note = |value, note| {
            number(&current[value]).map_or(String::new(), |v| join(v.to_string(), &current[note]))
        };
        let days = &weather["forecast"]["days"];
        let detail = Detail {
            feels: number(&current["feels"]),
            humidity: number(&current["rh"]),
            wind,
            uv: with_note("uv", "uvDesc"),
            visibility: current["vis"].as_f64(),
            air: with_note("aqi", "aqiSeverity"),
            hourly: hours_after(days, now, HOURLY_COUNT),
            daily: daily_points(days),
            nowcast: nowcast_of(&weather["nowcasting"]),
        };
        self.temp = Some(temp);
        self.code = None;
        self.cap = Some(text(&current["cap"]));
        self.kind = Kind::from_msn(symbol);
        self.night = Some(symbol.starts_with('n'));
        self.hi = detail.daily.first().map(|d| d.hi);
        self.lo = detail.daily.first().map(|d| d.lo);
        self.detail = detail;
        Some(())
    }

    fn read_basic(&mut self, data: &Value) {
        self.detail = Detail::default();
        let current = &data["current"];
        if let (Some(temp), Some(code)) = (
            number(&current["temperature_2m"]),
            current["weather_code"].as_i64(),
        ) {
            self.temp = Some(temp);
            self.code = Some(code);
            self.cap = None;
            self.kind = Some(Kind::from_wmo(code));
            self.night = Some(current["is_day"].as_i64() == Some(0));
        }
        let daily = &data["daily"];
        if let Some(hi) = number(&daily["temperature_2m_max"][0]) {
            self.hi = Some(hi);
            self.lo = number(&daily["temperature_2m_min"][0]);
        }
    }

    pub fn desc(&self) -> Desc<'_> {
        match (&self.cap, self.code) {
            (None, None) if self.failed || self.failures > 0 => Desc::Failed,
            _ if (self.failed || self.failures > 0) && self.owner != self.target_id() => {
                Desc::Failed
            }
            (Some(cap), _) => Desc::Cap(cap),
            (None, Some(code)) => Desc::Code(code),
            (None, None) => Desc::Loading,
        }
    }

    pub fn is_night(&self, hour: i8) -> bool {
        self.night.unwrap_or(!(6..18).contains(&hour))
    }

    /// 未来两小时有降水才有值
    pub fn rain(&self) -> Option<&Nowcast> {
        let nowcast = self.detail.nowcast.as_ref()?;
        nowcast.values.iter().any(|v| *v > 0.0).then_some(nowcast)
    }

    pub fn hint(&self) -> Option<Hint<'_>> {
        if let Some(rain) = self.rain() {
            let short = Some(&rain.short).filter(|s| !s.is_empty());
            return Some(Hint::Rain(short.unwrap_or(&rain.summary)));
        }
        let [today, tomorrow, ..] = &self.detail.daily[..] else {
            return None;
        };
        Some(match tomorrow.hi - today.hi {
            up @ 5.. => Hint::Warmer(up),
            down @ ..=-5 => Hint::Cooler(-down),
            _ => Hint::Tomorrow {
                cap: &tomorrow.cap_day,
                lo: tomorrow.lo,
                hi: tomorrow.hi,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn kind_from_msn_symbol() {
        for (symbol, kind) in [
            ("d000", Kind::Clear),
            ("n100", Kind::Clear),
            ("d200", Kind::Partly),
            ("n300", Kind::Cloudy),
            ("d400", Kind::Cloudy),
            ("d500", Kind::Cloudy),
            ("d210", Kind::Rain),
            ("n410", Kind::Rain),
            ("d211", Kind::Rain),
            ("d430", Kind::RainHeavy),
            ("d212", Kind::Snow),
            ("d432", Kind::Snow),
            ("d240", Kind::Thunder),
            ("d440", Kind::Thunder),
            ("d600", Kind::Fog),
            ("d905", Kind::Fog),
            ("d603", Kind::Rain),
        ] {
            assert_eq!(Kind::from_msn(symbol), Some(kind), "{symbol}");
        }
    }

    #[test]
    fn unknown_msn_symbol_has_no_kind() {
        for symbol in ["", "x200", "d20", "d2000", "d2a0", "天"] {
            assert_eq!(Kind::from_msn(symbol), None, "{symbol}");
        }
    }

    #[test]
    fn kind_from_wmo_code() {
        for (code, kind) in [
            (0, Kind::Clear),
            (2, Kind::Partly),
            (3, Kind::Cloudy),
            (48, Kind::Fog),
            (56, Kind::Rain),
            (67, Kind::Rain),
            (80, Kind::Rain),
            (82, Kind::RainHeavy),
            (77, Kind::Snow),
            (86, Kind::Snow),
            (99, Kind::Thunder),
        ] {
            assert_eq!(Kind::from_wmo(code), kind, "{code}");
        }
    }

    fn hour(valid: &str, temp: f64, symbol: &str, precip: i64) -> Value {
        json!({ "valid": valid, "temp": temp, "cap": "", "symbol": symbol, "precip": precip })
    }

    fn day(date: &str, hourly: Value) -> Value {
        json!({
            "hourly": hourly,
            "daily": {
                "valid": format!("{date}T00:00:00+08:00"),
                "symbol": "d210",
                "tempHi": 25.6,
                "tempLo": 9.2,
                "precip": 49,
                "rainAmount": 2.51,
                "day": { "cap": "小阵雨" }
            },
            "almanac": {
                "sunrise": format!("{date}T05:22:00+08:00"),
                "sunset": format!("{date}T17:31:00+08:00")
            }
        })
    }

    fn days() -> Value {
        json!([
            day(
                "2026-09-23",
                json!([
                    hour("2026-09-23T15:00:00+08:00", 25.4, "d200", 0),
                    hour("2026-09-23T16:00:00+08:00", 24.6, "d210", 35),
                    hour("2026-09-23T23:00:00+08:00", 14.0, "n300", 0),
                ])
            ),
            day(
                "2026-09-24",
                json!([hour("2026-09-24T00:00:00+08:00", 13.0, "d200", 0)])
            ),
        ])
    }

    fn now() -> i64 {
        epoch(&json!("2026-09-23T15:30:00+08:00")).unwrap()
    }

    #[test]
    fn hours_skip_the_past_and_cross_midnight() {
        let hours = hours_after(&days(), now(), 5);
        assert_eq!(
            hours.iter().map(|h| h.hour).collect::<Vec<_>>(),
            [16, 23, 0]
        );
    }

    #[test]
    fn hours_stop_at_count() {
        let hours = hours_after(&days(), now(), 1);
        assert_eq!(hours.len(), 1);
        let h = &hours[0];
        assert_eq!(
            (h.temp, h.kind, h.night, h.pop),
            (25, Some(Kind::Rain), false, 35)
        );
    }

    #[test]
    fn night_symbol_marks_the_hour() {
        assert!(hours_after(&days(), now(), 2)[1].night);
    }

    #[test]
    fn daily_rounds_and_keeps_local_sun_times() {
        let d = &daily_points(&days())[0];
        assert_eq!((d.hi, d.lo, d.pop, d.rain), (26, 9, 49, 2.51));
        assert_eq!(d.kind, Some(Kind::Rain));
        assert_eq!(d.weekday, Weekday::Wednesday);
        assert_eq!(d.cap_day, "小阵雨");
        assert_eq!((d.sunrise.as_str(), d.sunset.as_str()), ("05:22", "17:31"));
    }

    #[test]
    fn weekday_is_the_citys_own() {
        let mut raw = days();
        for zone in ["+14:00", "-11:00"] {
            raw[0]["daily"]["valid"] = json!(format!("2026-09-23T00:00:00{zone}"));
            assert_eq!(daily_points(&raw)[0].weekday, Weekday::Wednesday);
        }
    }

    #[test]
    fn nowcast_needs_a_summary() {
        assert_eq!(nowcast_of(&Value::Null), None);
        assert_eq!(nowcast_of(&json!({ "summary": "" })), None);
    }

    #[test]
    fn nowcast_drops_the_final_stop() {
        let n = nowcast_of(&json!({
            "summary": "大约 2 小时后开始降雨。",
            "shortSummary": "大约 2 小时后开始降雨",
            "precipitation": [0, 7.1],
            "minutesBetweenHorrizons": 4
        }))
        .unwrap();
        assert_eq!(n.summary, "大约 2 小时后开始降雨");
        assert_eq!((n.values, n.step_min), (vec![0.0, 7.1], 4.0));
    }

    #[test]
    fn halves_round_up_below_zero_too() {
        assert_eq!([2.5, -2.5, -2.6, -0.4].map(round), [3, -2, -3, 0]);
    }

    fn city(id: &str) -> WeatherCity {
        WeatherCity {
            id: id.into(),
            name: id.into(),
            admin: String::new(),
            country: String::new(),
            lat: 1.0,
            lon: 2.0,
        }
    }

    fn config(auto: bool, active: &str) -> WeatherConfig {
        WeatherConfig {
            auto,
            cities: vec![city("a"), city("b")],
            active: active.into(),
        }
    }

    fn msn() -> Value {
        json!({ "responses": [{ "weather": [{
            "current": {
                "temp": 24.5, "cap": "多云", "symbol": "n300", "feels": 26.4, "rh": 71.6,
                "uv": 3, "uvDesc": "低", "vis": 16.1, "windSpd": 11.6,
                "pvdrWindDir": "东北风", "pvdrWindSpd": "3级", "aqi": 52, "aqiSeverity": "良"
            },
            "forecast": { "days": days() }
        }] }] })
    }

    fn reply(data: WeatherData) -> WeatherReply {
        WeatherReply {
            located: String::new(),
            city: "杭州".into(),
            data,
        }
    }

    fn start(config: &WeatherConfig) -> Weather {
        let mut out = Vec::new();
        let weather = Weather::new(config, Lang::Zh, now(), &mut out);
        let target = active_city(config).cloned().map(Box::new);
        assert_eq!(out, [Command::Weather(target, Lang::Zh)]);
        weather
    }

    #[test]
    fn active_city_falls_back_to_auto_or_the_first() {
        let id = |c: &WeatherConfig| active_city(c).map(|c| c.id.clone());
        assert_eq!(id(&config(true, "b")).as_deref(), Some("b"));
        assert_eq!(id(&config(true, "auto")), None);
        assert_eq!(id(&config(true, "gone")), None);
        assert_eq!(id(&config(false, "auto")).as_deref(), Some("a"));
        assert_eq!(id(&WeatherConfig::default()), None);
    }

    #[test]
    fn msn_reply_fills_everything() {
        let mut w = start(&config(true, "auto"));
        assert_eq!(w.desc(), Desc::Loading);
        assert!(w.is_night(5) && !w.is_night(6) && !w.is_night(17) && w.is_night(18));
        let mut full = reply(WeatherData::Msn(msn()));
        full.located = "萧山".into();
        w.take(full, now(), &mut Vec::new());
        assert_eq!((w.city.as_str(), w.located.as_str()), ("杭州", "萧山"));
        assert_eq!((w.temp, w.hi, w.lo), (Some(25), Some(26), Some(9)));
        assert_eq!(w.desc(), Desc::Cap("多云"));
        assert_eq!(art(w.kind, w.is_night(12)), "cloudy");
        assert!(w.is_night(12));
        let d = &w.detail;
        assert_eq!((d.feels, d.humidity), (Some(26), Some(72)));
        assert_eq!((d.wind.as_str(), d.uv.as_str()), ("东北风 3级", "3 低"));
        assert_eq!((d.visibility, d.air.as_str()), (Some(16.1), "52 良"));
        assert_eq!((d.hourly.len(), d.daily.len()), (3, 2));
        assert_eq!(
            w.hint(),
            Some(Hint::Tomorrow {
                cap: "小阵雨",
                lo: 9,
                hi: 26
            })
        );
    }

    #[test]
    fn missing_msn_fields_leave_blanks() {
        let mut w = start(&config(true, "auto"));
        let bare = json!({ "responses": [{ "weather": [{ "current": {
            "temp": 3, "cap": "Clear", "symbol": "d000", "windSpd": 11.6, "uv": 1
        } }] }] });
        w.take(reply(WeatherData::Msn(bare)), now(), &mut Vec::new());
        assert_eq!((w.temp, w.hi), (Some(3), None));
        assert_eq!(
            (w.detail.wind.as_str(), w.detail.uv.as_str()),
            ("12 km/h", "1")
        );
        assert_eq!((w.detail.feels, w.detail.air.as_str()), (None, ""));
        assert_eq!(w.hint(), None);
    }

    #[test]
    fn broken_days_are_skipped() {
        let mut raw = days();
        raw[0]["daily"] = json!("?");
        raw[0]["hourly"][1]["valid"] = json!("soon");
        assert_eq!(daily_points(&raw).len(), 1);
        assert_eq!(hours_after(&raw, now(), 9).len(), 2);
        assert!(daily_points(&json!({})).is_empty());
    }

    #[test]
    fn basic_reply_clears_the_detail() {
        let mut w = start(&config(true, "auto"));
        w.take(reply(WeatherData::Msn(msn())), now(), &mut Vec::new());
        let basic = json!({
            "current": { "temperature_2m": -2.5, "weather_code": 71, "is_day": 1 },
            "daily": { "temperature_2m_max": [1.2], "temperature_2m_min": [-7.7] }
        });
        w.take(reply(WeatherData::Basic(basic)), now(), &mut Vec::new());
        assert_eq!((w.temp, w.hi, w.lo), (Some(-2), Some(1), Some(-8)));
        assert_eq!((w.desc(), w.kind), (Desc::Code(71), Some(Kind::Snow)));
        assert!(!w.is_night(23));
        assert_eq!(w.detail, Detail::default());
    }

    #[test]
    fn failure_keeps_the_last_reading() {
        let mut w = start(&config(true, "auto"));
        w.take(reply(WeatherData::Msn(msn())), now(), &mut Vec::new());
        let mut out = Vec::new();
        w.tick(w.next() - 1, &mut out);
        assert!(out.is_empty());
        let due = w.next();
        w.tick(due, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(w.next(), due + REFRESH_MS);
        w.take(reply(WeatherData::Failed), due, &mut out);
        assert_eq!((w.desc(), w.temp), (Desc::Cap("多云"), Some(25)));
        w.take(reply(WeatherData::Msn(json!([]))), due, &mut out);
        assert_eq!(w.desc(), Desc::Cap("多云"));
    }

    #[test]
    fn failures_are_retried_soon_then_less_often() {
        let mut w = start(&config(true, "auto"));
        let mut at = now();
        let mut fail = |w: &mut Weather| {
            w.take(reply(WeatherData::Failed), at, &mut Vec::new());
            let due = w.next();
            let mut out = Vec::new();
            w.tick(due - 1, &mut out);
            assert!(out.is_empty());
            w.tick(due, &mut out);
            assert_eq!(out.len(), 1);
            (due - std::mem::replace(&mut at, due)) / 1000
        };
        assert_eq!(w.desc(), Desc::Loading);
        let waits = [(); 7].map(|()| fail(&mut w));
        assert_eq!(waits, [30, 60, 120, 240, 480, 600, 600]);
        w.take(reply(WeatherData::Msn(msn())), now(), &mut Vec::new());
        assert_eq!(w.next(), now() + REFRESH_MS);
        w.take(reply(WeatherData::Failed), now(), &mut Vec::new());
        assert_eq!(w.next(), now() + RETRY_MS);
    }

    #[test]
    fn failure_with_nothing_to_show_is_told() {
        let mut w = start(&config(true, "auto"));
        let mut out = Vec::new();
        assert_eq!(w.desc(), Desc::Loading);
        w.take(reply(WeatherData::Failed), now(), &mut out);
        assert_eq!(w.desc(), Desc::Failed);
        w.tick(w.next(), &mut out);
        assert!(w.loading);
        assert_eq!(w.desc(), Desc::Failed);
        w.take(reply(WeatherData::Msn(msn())), now(), &mut out);
        assert_eq!(w.desc(), Desc::Cap("多云"));
    }

    #[test]
    fn failure_after_switching_city_is_told() {
        let mut w = start(&config(true, "a"));
        let mut out = Vec::new();
        w.take(reply(WeatherData::Msn(msn())), now(), &mut out);
        for _ in 0..3 {
            w.fetch(&mut out);
            w.take(reply(WeatherData::Failed), now(), &mut out);
        }
        assert_eq!(w.desc(), Desc::Cap("多云"));
        w.configure(&config(true, "b"), Lang::Zh, &mut out);
        w.take(reply(WeatherData::Failed), now(), &mut out);
        assert_eq!((w.desc(), w.next()), (Desc::Failed, now() + RETRY_MS));
        w.tick(w.next(), &mut out);
        assert!(w.loading);
        assert_eq!(w.desc(), Desc::Failed);
        w.take(reply(WeatherData::Failed), now(), &mut out);
        w.configure(&config(true, "a"), Lang::Zh, &mut out);
        w.take(reply(WeatherData::Failed), now(), &mut out);
        assert_eq!(w.desc(), Desc::Cap("多云"));
    }

    #[test]
    fn failure_of_the_old_city_does_not_count_for_the_new_one() {
        let mut w = start(&config(true, "a"));
        let mut out = Vec::new();
        w.take(reply(WeatherData::Msn(msn())), now(), &mut out);
        w.tick(w.next(), &mut out);
        w.configure(&config(true, "b"), Lang::Zh, &mut out);
        w.take(reply(WeatherData::Failed), now(), &mut out);
        assert!(w.loading);
        assert_eq!(w.desc(), Desc::Cap("多云"));
        w.take(reply(WeatherData::Failed), now(), &mut out);
        assert_eq!((w.desc(), w.next()), (Desc::Failed, now() + RETRY_MS));
    }

    #[test]
    fn a_late_answer_does_not_stand_in_for_the_new_city() {
        let mut w = start(&config(true, "a"));
        let mut out = Vec::new();
        w.configure(&config(true, "b"), Lang::Zh, &mut out);
        w.take(reply(WeatherData::Msn(msn())), now(), &mut out);
        w.take(reply(WeatherData::Failed), now(), &mut out);
        assert_eq!(w.desc(), Desc::Failed);
    }

    #[test]
    fn switching_city_mid_fetch_fetches_again() {
        let mut w = start(&config(true, "a"));
        let mut out = Vec::new();
        w.configure(&config(true, "b"), Lang::En, &mut out);
        assert!(out.is_empty());
        w.take(reply(WeatherData::Msn(msn())), now(), &mut out);
        assert_eq!(out, [Command::Weather(Some(Box::new(city("b"))), Lang::En)]);
        out.clear();
        w.take(reply(WeatherData::Msn(msn())), now(), &mut out);
        w.configure(&config(true, "b"), Lang::En, &mut out);
        assert!(out.is_empty());
        w.configure(&config(true, "auto"), Lang::En, &mut out);
        assert_eq!(out, [Command::Weather(None, Lang::En)]);
    }

    fn with_rain(values: Value) -> Weather {
        let mut w = start(&config(true, "auto"));
        let mut data = msn();
        data["responses"][0]["weather"][0]["nowcasting"] = json!({
            "summary": "即将下雨。", "shortSummary": "", "precipitation": values,
            "minutesBetweenHorrizons": 4
        });
        w.view = View::Rain;
        w.take(reply(WeatherData::Msn(data)), now(), &mut Vec::new());
        w
    }

    #[test]
    fn rain_view_leaves_with_the_rain() {
        let wet = with_rain(json!([0, 1.5]));
        assert_eq!(wet.hint(), Some(Hint::Rain("即将下雨")));
        assert_eq!(wet.view, View::Rain);
        let dry = with_rain(json!([0, 0]));
        assert!(dry.rain().is_none());
        assert_eq!(dry.view, View::Today);
    }

    #[test]
    fn hint_warns_of_a_sharp_change() {
        let mut w = with_rain(json!([]));
        w.detail.daily[1].hi = 31;
        assert_eq!(w.hint(), Some(Hint::Warmer(5)));
        w.detail.daily[1].hi = 20;
        assert_eq!(w.hint(), Some(Hint::Cooler(6)));
    }

    #[test]
    fn a_clock_set_back_refreshes_at_once() {
        let mut w = start(&config(true, "auto"));
        w.take(reply(WeatherData::Failed), now(), &mut Vec::new());
        let mut out = Vec::new();
        let back = now() - 8 * 3_600_000;
        w.tick(back, &mut out);
        assert_eq!((out.len(), w.next()), (1, back + REFRESH_MS));
    }
}
