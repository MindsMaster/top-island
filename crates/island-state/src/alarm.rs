use std::collections::HashMap;

use jiff::civil::{DateTime, Time};
use jiff::{ToSpan, ZonedDateTime};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::message::Sound;
use crate::tasks::{entries, fresh_id, Source};
use crate::{Command, Lang};

pub const KEY: &str = "alarmData";
pub const MAX_MINUTES: u32 = 720;

const MINUTE: i64 = 60_000;
const RING: i64 = MINUTE;
const SNOOZE: i64 = 10 * MINUTE;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alarm {
    pub id: String,
    /// HH:MM
    pub time: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// 0 为周日 空为每天
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub days: Option<Vec<u8>>,
    /// 缺省为用户
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(flatten)]
    pub(crate) rest: Map<String, Value>,
}

impl Alarm {
    pub fn days(&self) -> &[u8] {
        self.days.as_deref().unwrap_or_default()
    }

    pub fn label(&self) -> &str {
        self.label.as_deref().unwrap_or_default()
    }

    fn next(&self, now: &ZonedDateTime, fired: Option<&DateTime>) -> Option<i64> {
        if !self.enabled {
            return None;
        }
        let time = Time::strptime("%H:%M", &self.time).ok()?;
        (0..15)
            .filter_map(|n| Some(now.date().checked_add(n.days()).ok()?.to_datetime(time)))
            .filter(|at| {
                let day = at.weekday().to_sunday_zero_offset() as u8;
                self.days().is_empty() || self.days().contains(&day)
            })
            .filter(|at| Some(at) != fired)
            .flat_map(|at| {
                let slot = now.time_zone().to_ambiguous_zoned_datetime(at);
                let both = [slot.clone().earlier(), slot.later()];
                // 夏令时跳过的时刻不响
                both.into_iter()
                    .flatten()
                    .filter(move |z| z.datetime() == at)
            })
            .map(|z| z.timestamp().as_millisecond())
            .find(|at| at + MINUTE > now.timestamp().as_millisecond())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ringing {
    Alarm {
        id: String,
        label: String,
        time: String,
    },
    Countdown,
}

impl Ringing {
    fn live(&self, list: &[Alarm]) -> bool {
        match self {
            Self::Alarm { id, .. } => list.iter().any(|a| a.id == *id && a.enabled),
            Self::Countdown => true,
        }
    }

    pub fn text(&self, lang: Lang) -> String {
        match (self, lang) {
            (Self::Alarm { label, time, .. }, Lang::Zh) if label.is_empty() => {
                format!("闹钟 {time}")
            }
            (Self::Alarm { label, time, .. }, Lang::En) if label.is_empty() => {
                format!("Alarm {time}")
            }
            (Self::Alarm { label, time, .. }, _) => format!("{label} · {time}"),
            (Self::Countdown, Lang::Zh) => "倒计时已结束".into(),
            (Self::Countdown, Lang::En) => "Timer done".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Countdown {
    total: i64,
    end: i64,
    /// 暂停时剩余的毫秒
    held: Option<i64>,
}

impl Countdown {
    pub fn paused(&self) -> bool {
        self.held.is_some()
    }
}

#[derive(Debug)]
pub struct Alarms {
    pub list: Vec<Alarm>,
    pub sound: Option<Sound>,
    pub countdown: Option<Countdown>,
    pub minutes: u32,
    pub ringing: Option<Ringing>,
    system: Vec<Sound>,
    fired: HashMap<String, DateTime>,
    quiet_at: Option<i64>,
    snoozed: Vec<(i64, Ringing)>,
}

impl Alarms {
    pub fn load(value: Option<&Value>) -> Self {
        let value = value.unwrap_or(&Value::Null);
        let text = |k: &str| Some(value["sound"][k].as_str()?.to_string());
        Self {
            list: entries(&value["alarms"]),
            sound: text("path")
                .zip(text("name"))
                .map(|(path, name)| Sound { path, name }),
            countdown: None,
            minutes: 10,
            ringing: None,
            system: Vec::new(),
            fired: HashMap::new(),
            quiet_at: None,
            snoozed: Vec::new(),
        }
    }

    fn save(&mut self, out: &mut Vec<Command>) {
        self.snoozed.retain(|(_, ringing)| ringing.live(&self.list));
        let sound = self
            .sound
            .as_ref()
            .map(|s| json!({ "path": s.path, "name": s.name }));
        out.push(Command::Store(
            KEY,
            json!({ "alarms": self.list, "sound": sound }),
        ));
    }

    pub fn set_system(&mut self, sounds: Vec<Sound>) {
        self.system = sounds;
        if self.sound.is_none() {
            self.sound = self.system.first().cloned();
        }
    }

    pub fn sounds(&self) -> Vec<&Sound> {
        let known = |s: &&Sound| !self.system.iter().any(|x| x.path == s.path);
        self.system
            .iter()
            .chain(self.sound.as_ref().filter(known))
            .collect()
    }

    pub fn set_sound(&mut self, sound: Sound, out: &mut Vec<Command>) {
        if self.sound.as_ref() != Some(&sound) {
            self.sound = Some(sound);
            self.save(out);
        }
    }

    pub fn preview(&self, out: &mut Vec<Command>) {
        if let Some(sound) = self.sound.as_ref().filter(|_| self.ringing.is_none()) {
            out.push(Command::Preview(sound.path.clone()));
        }
    }

    pub fn put(
        &mut self,
        id: Option<&str>,
        time: Time,
        label: &str,
        mut days: Vec<u8>,
        now: &ZonedDateTime,
        out: &mut Vec<Command>,
    ) {
        days.sort_unstable();
        let mut list = self.list.clone();
        let i = match id {
            Some(id) => list.iter().position(|a| a.id == id),
            None => {
                list.push(Alarm {
                    id: fresh_id(now, |id| list.iter().any(|a| a.id == id)),
                    time: String::new(),
                    enabled: true,
                    label: None,
                    days: None,
                    source: None,
                    rest: Map::new(),
                });
                Some(list.len() - 1)
            }
        };
        let Some(i) = i else {
            return;
        };
        list[i].time = time.strftime("%H:%M").to_string();
        list[i].label = Some(label.trim().into());
        list[i].days = Some(days);
        list.sort_by(|a, b| a.time.cmp(&b.time));
        self.replace(list, out);
    }

    pub fn remove(&mut self, id: &str, out: &mut Vec<Command>) {
        self.list.retain(|a| a.id != id);
        self.save(out);
    }

    pub fn toggle(&mut self, id: &str, out: &mut Vec<Command>) {
        if let Some(alarm) = self.list.iter_mut().find(|a| a.id == id) {
            alarm.enabled = !alarm.enabled;
            self.save(out);
        }
    }

    pub fn replace(&mut self, list: Vec<Alarm>, out: &mut Vec<Command>) {
        if self.list != list {
            self.list = list;
            self.save(out);
        }
    }

    pub fn set_minutes(&mut self, minutes: u32) {
        self.minutes = minutes.clamp(1, MAX_MINUTES);
    }

    pub fn start(&mut self, now: &ZonedDateTime) {
        let total = i64::from(self.minutes) * MINUTE;
        self.countdown = Some(Countdown {
            total,
            end: now.timestamp().as_millisecond() + total,
            held: None,
        });
    }

    pub fn pause(&mut self, now: &ZonedDateTime) {
        let now = now.timestamp().as_millisecond();
        if let Some(c) = &mut self.countdown {
            match c.held.take() {
                Some(left) => c.end = now + left,
                None => c.held = Some((c.end - now).max(0)),
            }
        }
    }

    pub fn cancel(&mut self) {
        self.countdown = None;
    }

    pub fn left(&self, now: &ZonedDateTime) -> i64 {
        match self.countdown {
            None => i64::from(self.minutes) * MINUTE,
            Some(Countdown { held: Some(ms), .. }) => ms,
            Some(c) => (c.end - now.timestamp().as_millisecond()).max(0),
        }
    }

    pub fn progress(&self, now: &ZonedDateTime) -> f32 {
        self.countdown
            .map_or(0.0, |c| 1.0 - self.left(now) as f32 / c.total as f32)
    }

    pub fn digits(&self, now: &ZonedDateTime) -> String {
        let s = (self.left(now) + 999) / 1000;
        let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
        if h > 0 {
            format!("{h}:{m:02}:{s:02}")
        } else {
            format!("{m:02}:{s:02}")
        }
    }

    pub fn snooze(&mut self, now: &ZonedDateTime, out: &mut Vec<Command>) {
        if let Some(ringing) = self.ringing.clone() {
            self.stop(out);
            if ringing.live(&self.list) {
                self.snoozed
                    .push((now.timestamp().as_millisecond() + SNOOZE, ringing));
            }
        }
    }

    pub fn stop(&mut self, out: &mut Vec<Command>) {
        self.quiet_at = None;
        if self.ringing.take().is_some() {
            out.push(Command::Ring(None));
        }
    }

    pub fn next(&self, now: &ZonedDateTime) -> Option<i64> {
        let running = self.countdown.filter(|c| !c.paused());
        let once = [
            self.quiet_at,
            self.snoozed.iter().map(|(at, _)| *at).min(),
            running.map(|c| c.end),
        ];
        let alarms = self
            .list
            .iter()
            .filter_map(|a| a.next(now, self.fired.get(&a.id)));
        once.into_iter().flatten().chain(alarms).min()
    }

    pub fn tick(&mut self, now: &ZonedDateTime, out: &mut Vec<Command>) {
        let ms = now.timestamp().as_millisecond();
        self.quiet_at = self.quiet_at.map(|at| at.min(ms + RING));
        for (at, _) in &mut self.snoozed {
            *at = (*at).min(ms + SNOOZE);
        }
        if let Some(c) = &mut self.countdown {
            c.end = c.end.min(ms + c.total);
        }
        if self.quiet_at.is_some_and(|at| at <= ms) {
            self.stop(out);
        }
        // 同时到点后者覆盖
        let mut ringing = None;
        for (_, late) in self.snoozed.extract_if(.., |(at, _)| *at <= ms) {
            ringing = Some(late);
        }
        if self
            .countdown
            .take_if(|c| !c.paused() && c.end <= ms)
            .is_some()
        {
            ringing = Some(Ringing::Countdown);
        }
        for a in &self.list {
            if a.next(now, self.fired.get(&a.id))
                .is_some_and(|at| at <= ms)
            {
                let minute = now.date().at(now.hour(), now.minute(), 0, 0);
                self.fired.insert(a.id.clone(), minute);
                ringing = Some(Ringing::Alarm {
                    id: a.id.clone(),
                    label: a.label().into(),
                    time: a.time.clone(),
                });
            }
        }
        if ringing.is_some() {
            self.ringing = ringing;
            self.quiet_at = Some(ms + RING);
            if let Some(sound) = &self.sound {
                out.push(Command::Ring(Some(sound.path.clone())));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW_YORK: &str = "America/New_York";

    fn at(text: &str) -> ZonedDateTime {
        zoned(text, "Asia/Shanghai")
    }

    fn zoned(text: &str, tz: &str) -> ZonedDateTime {
        text.parse::<DateTime>().unwrap().in_tz(tz).unwrap()
    }

    fn ms(now: &ZonedDateTime) -> i64 {
        now.timestamp().as_millisecond()
    }

    fn alarms(list: &[(&str, &str, &[u8])]) -> Alarms {
        let list: Vec<_> = list
            .iter()
            .map(
                |(id, time, days)| json!({ "id": id, "time": time, "enabled": true, "days": days }),
            )
            .collect();
        let sound = json!({ "path": "a.wav", "name": "a" });
        Alarms::load(Some(&json!({ "alarms": list, "sound": sound })))
    }

    fn ring() -> Command {
        Command::Ring(Some("a.wav".into()))
    }

    fn label(a: &Alarms) -> Option<String> {
        a.ringing.as_ref().map(|r| r.text(Lang::Zh))
    }

    #[test]
    fn store_round_trips_word_for_word() {
        let raw = json!({
            "alarms": [
                { "id": "a", "time": "07:30", "enabled": true },
                { "id": "b", "time": "08:00", "enabled": false, "label": "起床", "days": [1, 2], "source": "ai", "x": 1 }
            ],
            "sound": { "path": "C:\\Windows\\Media\\Alarm01.wav", "name": "闹钟 01" }
        });
        let mut a = Alarms::load(Some(&raw));
        let mut out = vec![];
        a.toggle("a", &mut out);
        a.toggle("a", &mut out);
        let Some(Command::Store("alarmData", saved)) = out.last() else {
            panic!("{out:?}")
        };
        assert_eq!(saved.to_string(), raw.to_string());
    }

    #[test]
    fn bad_entries_are_skipped_and_the_rest_kept() {
        let raw = json!({ "alarms": [1, { "id": "a" }, { "id": "b", "time": "x", "enabled": true },
            { "id": "c", "time": "07:00", "days": [900] }], "sound": "x" });
        let a = Alarms::load(Some(&raw));
        assert_eq!((a.list.len(), &a.sound), (1, &None));
        assert_eq!(a.next(&at("2026-12-23T07:00")), None);
        assert!(Alarms::load(Some(&json!([]))).list.is_empty());
    }

    #[test]
    fn first_system_sound_is_the_default() {
        let sound = |p: &str| Sound {
            path: p.into(),
            name: p.into(),
        };
        let mut a = Alarms::load(None);
        a.set_system(vec![sound("1"), sound("2")]);
        assert_eq!(a.sound, Some(sound("1")));
        let mut out = vec![];
        a.set_sound(sound("mine"), &mut out);
        assert_eq!(a.sounds().len(), 3);
        assert_eq!(
            out,
            [Command::Store(
                KEY,
                json!({ "alarms": [], "sound": { "path": "mine", "name": "mine" } })
            )]
        );
    }

    #[test]
    fn preview_never_covers_a_ring() {
        let mut a = alarms(&[]);
        let mut out = vec![];
        a.preview(&mut out);
        assert!(matches!(&out[..], [Command::Preview(_)]));
        a.start(&at("2026-12-23T09:00"));
        a.tick(&at("2026-12-23T09:10"), &mut vec![]);
        out.clear();
        a.preview(&mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn rings_once_in_its_minute_then_the_next_day() {
        let mut a = alarms(&[("a", "07:30", &[])]);
        assert_eq!(
            a.next(&at("2026-12-31T08:00")),
            Some(ms(&at("2027-01-01T07:30")))
        );
        let mut out = vec![];
        a.tick(&at("2026-12-31T07:29:59"), &mut out);
        assert!(out.is_empty());
        a.tick(&at("2026-12-31T07:30:20"), &mut out);
        assert_eq!(
            (label(&a).as_deref(), &out[..]),
            (Some("闹钟 07:30"), &[ring()][..])
        );
        a.stop(&mut out);
        a.tick(&at("2026-12-31T07:30:40"), &mut out);
        assert_eq!(out, [ring(), Command::Ring(None)]);
        assert_eq!(
            a.next(&at("2026-12-31T07:30:40")),
            Some(ms(&at("2027-01-01T07:30")))
        );
    }

    #[test]
    fn a_minute_slept_through_is_not_made_up() {
        let mut a = alarms(&[("a", "07:30", &[])]);
        let mut out = vec![];
        a.tick(&at("2026-12-23T07:31"), &mut out);
        assert!(a.ringing.is_none() && out.is_empty());
    }

    #[test]
    fn weekdays_count_from_sunday() {
        // 12-23 为周三
        let a = alarms(&[("a", "07:30", &[0])]);
        assert_eq!(
            a.next(&at("2026-12-23T07:30")),
            Some(ms(&at("2026-12-27T07:30")))
        );
        let mut a = alarms(&[("a", "07:30", &[3])]);
        a.tick(&at("2026-12-23T07:30"), &mut vec![]);
        assert!(a.ringing.is_some());
        assert_eq!(a.next(&at("2026-12-23T07:32")).max(a.quiet_at), a.quiet_at);
        a.stop(&mut vec![]);
        assert_eq!(
            a.next(&at("2026-12-23T07:32")),
            Some(ms(&at("2026-12-30T07:30")))
        );
    }

    #[test]
    fn spring_gap_skips_and_autumn_fold_rings_once() {
        let mut a = alarms(&[("a", "02:30", &[0])]);
        assert_eq!(
            a.next(&zoned("2026-03-08T00:00", NEW_YORK)),
            Some(ms(&zoned("2026-03-15T02:30", NEW_YORK)))
        );
        a = alarms(&[("a", "01:30", &[])]);
        let first = zoned("2026-11-01T01:30", NEW_YORK);
        let second = first.checked_add(1.hour()).unwrap();
        assert_eq!(second.datetime(), first.datetime());
        assert_eq!(
            a.next(&zoned("2026-11-01T00:00", NEW_YORK)),
            Some(ms(&first))
        );
        // 第一次时没开机
        assert_eq!(
            a.next(&first.checked_add(30.minutes()).unwrap()),
            Some(ms(&second))
        );
        a.tick(&first, &mut vec![]);
        a.stop(&mut vec![]);
        a.tick(&second, &mut vec![]);
        assert!(a.ringing.is_none());
        assert_eq!(
            a.next(&second),
            Some(ms(&zoned("2026-11-02T01:30", NEW_YORK)))
        );
    }

    #[test]
    fn several_at_once_ring_as_one() {
        let mut a = alarms(&[("a", "07:30", &[]), ("b", "07:30", &[])]);
        a.list[1].label = Some("起床".into());
        a.minutes = 30;
        a.start(&at("2026-12-23T07:00"));
        let mut out = vec![];
        a.tick(&at("2026-12-23T07:30"), &mut out);
        assert_eq!(
            (label(&a).as_deref(), &out[..]),
            (Some("起床 · 07:30"), &[ring()][..])
        );
        assert!(a.countdown.is_none());
        a.stop(&mut out);
        a.tick(&at("2026-12-23T07:30:30"), &mut out);
        assert!(a.ringing.is_none());
    }

    #[test]
    fn unanswered_ring_stops_after_a_minute() {
        let mut a = alarms(&[("a", "07:30", &[])]);
        let mut out = vec![];
        a.tick(&at("2026-12-23T07:30"), &mut out);
        let quiet = at("2026-12-23T07:31");
        assert_eq!(a.next(&at("2026-12-23T07:30:01")), Some(ms(&quiet)));
        a.tick(&quiet, &mut out);
        assert!(a.ringing.is_none());
        assert_eq!(out, [ring(), Command::Ring(None)]);
    }

    #[test]
    fn snooze_returns_ten_minutes_later_across_midnight() {
        let mut a = alarms(&[("a", "23:55", &[])]);
        a.tick(&at("2026-12-31T23:55"), &mut vec![]);
        let mut out = vec![];
        a.snooze(&at("2026-12-31T23:55:10"), &mut out);
        assert_eq!(
            (a.ringing.is_none(), &out[..]),
            (true, &[Command::Ring(None)][..])
        );
        let back = at("2027-01-01T00:05:10");
        assert_eq!(a.next(&at("2026-12-31T23:56")), Some(ms(&back)));
        a.tick(&back, &mut out);
        assert_eq!(label(&a).as_deref(), Some("闹钟 23:55"));
        a.stop(&mut out);
        assert_eq!(a.next(&back), Some(ms(&at("2027-01-01T23:55"))));
    }

    #[test]
    fn countdown_holds_while_paused() {
        let mut a = alarms(&[]);
        a.set_minutes(0);
        assert_eq!(a.minutes, 1);
        a.set_minutes(900);
        assert_eq!(a.digits(&at("2026-12-23T09:00")), "12:00:00");
        a.set_minutes(10);
        a.start(&at("2026-12-23T23:55"));
        a.pause(&at("2026-12-23T23:59:59"));
        let later = at("2026-12-24T03:00");
        assert_eq!((a.digits(&later).as_str(), a.next(&later)), ("05:01", None));
        assert!(a.countdown.unwrap().paused());
        a.pause(&later);
        assert!((a.progress(&at("2026-12-24T03:00:01")) - 0.5).abs() < 1e-6);
        let mut out = vec![];
        a.tick(&at("2026-12-24T03:05:01"), &mut out);
        assert_eq!(label(&a).as_deref(), Some("倒计时已结束"));
        assert_eq!(a.digits(&later), "10:00");
        assert_eq!(out, [ring()]);
    }

    #[test]
    fn digits_round_up() {
        let mut a = alarms(&[]);
        let now = at("2026-12-23T09:00");
        a.start(&now);
        assert_eq!(
            a.digits(&now.checked_add(1.milliseconds()).unwrap()),
            "10:00"
        );
        assert_eq!(a.digits(&now.checked_add(1.second()).unwrap()), "09:59");
        a.cancel();
        assert_eq!(a.progress(&now), 0.0);
    }

    #[test]
    fn put_adds_edits_and_keeps_time_order() {
        let mut a = alarms(&[("a", "08:00", &[])]);
        let now = at("2026-12-23T09:00");
        let mut out = vec![];
        a.put(
            None,
            jiff::civil::time(7, 5, 0, 0),
            " 早 ",
            vec![5, 1],
            &now,
            &mut out,
        );
        assert_eq!(
            (a.list[0].time.as_str(), a.list[0].label()),
            ("07:05", "早")
        );
        assert_eq!(a.list[0].days(), [1, 5]);
        a.put(
            Some("a"),
            jiff::civil::time(6, 0, 0, 0),
            "",
            vec![],
            &now,
            &mut out,
        );
        assert_eq!((a.list[0].id.as_str(), a.list[0].enabled), ("a", true));
        assert_eq!(out.len(), 2);
        a.remove("a", &mut out);
        assert_eq!(a.list.len(), 1);
    }

    #[test]
    fn every_snoozed_ring_comes_back() {
        let mut a = alarms(&[("a", "07:30", &[]), ("b", "07:35", &[])]);
        for time in ["07:30", "07:35"] {
            let now = at(&format!("2026-12-23T{time}"));
            a.tick(&now, &mut vec![]);
            a.snooze(&now, &mut vec![]);
        }
        for (time, want) in [("07:40", "闹钟 07:30"), ("07:45", "闹钟 07:35")] {
            let now = at(&format!("2026-12-23T{time}"));
            assert_eq!(a.next(&at("2026-12-23T07:36")), Some(ms(&now)));
            a.tick(&now, &mut vec![]);
            assert_eq!(label(&a).as_deref(), Some(want));
            a.stop(&mut vec![]);
        }
        assert!(a.snoozed.is_empty());
    }

    #[test]
    fn a_clock_set_back_never_makes_a_wait_longer() {
        let mut a = alarms(&[("a", "17:00", &[])]);
        let (now, back) = (at("2026-12-23T17:00"), at("2026-12-23T09:00"));
        let after = |minutes: i64| back.checked_add(minutes.minutes()).unwrap();
        a.start(&now);
        a.tick(&now, &mut vec![]);
        a.tick(&back, &mut vec![]);
        assert_eq!(
            (a.digits(&back).as_str(), a.progress(&back)),
            ("10:00", 0.0)
        );
        a.tick(&after(1), &mut vec![]);
        assert!(a.ringing.is_none());
        a.cancel();
        a.ringing = Some(Ringing::Countdown);
        a.snooze(&now, &mut vec![]);
        a.tick(&back, &mut vec![]);
        a.tick(&after(10), &mut vec![]);
        assert_eq!(a.ringing, Some(Ringing::Countdown));
    }

    #[test]
    fn a_snoozed_alarm_turned_off_or_deleted_stays_quiet() {
        for delete in [false, true] {
            let mut a = alarms(&[("a", "07:30", &[]), ("b", "07:35", &[])]);
            for time in ["07:30", "07:35"] {
                let now = at(&format!("2026-12-23T{time}"));
                a.tick(&now, &mut vec![]);
                a.snooze(&now, &mut vec![]);
            }
            if delete {
                a.remove("a", &mut vec![]);
            } else {
                a.toggle("a", &mut vec![]);
                a.toggle("a", &mut vec![]);
            }
            a.tick(&at("2026-12-23T07:40"), &mut vec![]);
            assert!(a.ringing.is_none());
            a.tick(&at("2026-12-23T07:45"), &mut vec![]);
            assert_eq!(label(&a).as_deref(), Some("闹钟 07:35"));
        }
    }

    #[test]
    fn a_ringing_alarm_already_gone_cannot_be_snoozed() {
        for delete in [false, true] {
            let mut a = alarms(&[("a", "07:30", &[])]);
            let now = at("2026-12-23T07:30");
            a.tick(&now, &mut vec![]);
            if delete {
                a.remove("a", &mut vec![]);
            } else {
                a.toggle("a", &mut vec![]);
            }
            let mut out = vec![];
            a.snooze(&now, &mut out);
            assert_eq!(out, [Command::Ring(None)]);
            a.tick(&at("2026-12-23T07:40"), &mut vec![]);
            assert!(a.ringing.is_none());
        }
    }
}
