use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, ToSpan, ZonedDateTime};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::{Command, Lang};

pub const KEY: &str = "tasks";
pub const VIEW_KEY: &str = "calendarView";

const HOUR: SignedDuration = SignedDuration::from_hours(1);
/// 小幅校时不算回拨
const DRIFT: SignedDuration = SignedDuration::from_mins(1);
const ALL_DAY_HOUR: i8 = 9;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    #[default]
    User,
    Ai,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub done: bool,
    /// 本地时间 日期按字面取
    #[serde(default)]
    pub due_time: Option<String>,
    /// 本地或 UTC 都有
    #[serde(default)]
    pub end_time: Option<String>,
    #[serde(default)]
    pub all_day: bool,
    #[serde(default)]
    pub source: Source,
    #[serde(default)]
    pub notified: bool,
    #[serde(default)]
    pub created_at: i64,
    #[serde(flatten)]
    pub(crate) rest: Map<String, Value>,
}

impl Task {
    pub fn clock(&self) -> &str {
        let due = self.due_time.as_deref().unwrap_or_default();
        due.get(11..16).unwrap_or_default()
    }

    pub fn when(&self, today: Date, lang: Lang) -> String {
        let Some(day) = self.day().and_then(|d| d.parse::<Date>().ok()) else {
            return String::new();
        };
        let clock = if self.all_day { "" } else { self.clock() };
        let name = match (day.duration_since(today).as_hours() / 24, lang) {
            (0, _) if !clock.is_empty() => return clock.into(),
            (0, Lang::Zh) => "今天".into(),
            (0, Lang::En) => "Today".into(),
            (1, Lang::Zh) => "明天".into(),
            (1, Lang::En) => "Tomorrow".into(),
            (-1, Lang::Zh) => "昨天".into(),
            (-1, Lang::En) => "Yesterday".into(),
            (2..=6, _) => {
                let name = week_names(lang)[day.weekday().to_monday_zero_offset() as usize];
                match lang {
                    Lang::Zh => format!("周{name}"),
                    Lang::En => name.to_string(),
                }
            }
            _ => return format!("{}/{}", day.month(), day.day()),
        };
        format!("{name} {clock}").trim_end().into()
    }

    fn day(&self) -> Option<&str> {
        self.due_time.as_deref()?.get(..10)
    }

    /// 提醒的起止
    fn span(&self, tz: &TimeZone) -> Option<(Timestamp, Timestamp)> {
        let start = instant(self.due_time.as_deref()?, tz)?;
        if self.all_day {
            let day = tz.to_datetime(start).date();
            let at = |t: DateTime| tz.to_zoned_datetime(t).ok().map(|z| z.timestamp());
            return Some((
                at(day.at(ALL_DAY_HOUR, 0, 0, 0))?,
                at(day.tomorrow().ok()?.at(0, 0, 0, 0))?,
            ));
        }
        let end = self.end_time.as_deref().and_then(|s| instant(s, tz));
        Some((start, end.or_else(|| start.checked_add(HOUR).ok())?))
    }
}

pub(crate) fn instant(text: &str, tz: &TimeZone) -> Option<Timestamp> {
    text.parse().ok().or_else(|| {
        let local = text.parse::<DateTime>().ok()?;
        Some(tz.to_zoned_datetime(local).ok()?.timestamp())
    })
}

pub(crate) fn fresh_id(now: &ZonedDateTime, taken: impl Fn(&str) -> bool) -> String {
    let mut n = now.timestamp().as_millisecond();
    loop {
        let id = format!("{n:x}");
        if !taken(&id) {
            return id;
        }
        n += 1;
    }
}

pub(crate) fn entries<T: serde::de::DeserializeOwned>(list: &Value) -> Vec<T> {
    let list = list.as_array().map(Vec::as_slice).unwrap_or_default();
    list.iter().filter_map(|x| T::deserialize(x).ok()).collect()
}

/// 周一为首
pub fn week_names(lang: Lang) -> [&'static str; 7] {
    match lang {
        Lang::Zh => ["一", "二", "三", "四", "五", "六", "日"],
        Lang::En => ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
    }
}

pub fn by_due(a: &Task, b: &Task) -> std::cmp::Ordering {
    let due = |t: &Task| t.due_time.clone().unwrap_or_else(|| "9".into());
    due(a).cmp(&due(b)).then(a.created_at.cmp(&b.created_at))
}

#[derive(Debug, Default)]
pub struct Tasks {
    pub list: Vec<Task>,
    pub week: bool,
    /// 没提交的新待办 收起再展开还在
    pub draft: String,
    /// 先到点的先显示
    due: Vec<String>,
    checked: Timestamp,
}

impl Tasks {
    pub fn load(tasks: Option<&Value>, view: Option<&Value>) -> Self {
        Self {
            list: tasks.map(entries).unwrap_or_default(),
            week: view.is_some_and(|v| v == "week"),
            draft: String::new(),
            due: Vec::new(),
            checked: Timestamp::default(),
        }
    }

    pub fn open(&self) -> Vec<&Task> {
        let mut list: Vec<_> = self.list.iter().filter(|t| !t.done).collect();
        list.sort_by(|a, b| by_due(a, b));
        list
    }

    pub fn done(&self) -> Vec<&Task> {
        self.list.iter().filter(|t| t.done).collect()
    }

    pub fn on(&self, date: Date) -> Vec<&Task> {
        let date = date.to_string();
        let mut list: Vec<_> = self
            .list
            .iter()
            .filter(|t| t.day() == Some(&date))
            .collect();
        list.sort_by(|a, b| {
            b.all_day
                .cmp(&a.all_day)
                .then_with(|| a.due_time.cmp(&b.due_time))
        });
        list
    }

    pub fn reminder(&self) -> Option<&Task> {
        let id = self.due.first()?;
        self.list.iter().find(|t| t.id == *id)
    }

    pub fn set_week(&mut self, on: bool, out: &mut Vec<Command>) {
        self.week = on;
        out.push(Command::Store(
            VIEW_KEY,
            if on { "week" } else { "month" }.into(),
        ));
    }

    pub fn add(
        &mut self,
        text: &str,
        due: Option<DateTime>,
        all_day: bool,
        now: &ZonedDateTime,
        out: &mut Vec<Command>,
    ) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let end = due.and_then(|due| {
            let start = now.time_zone().to_zoned_datetime(due).ok()?.timestamp();
            start.checked_add(HOUR).ok()
        });
        self.list.push(Task {
            id: fresh_id(now, |id| self.list.iter().any(|t| t.id == id)),
            text: text.into(),
            done: false,
            due_time: due.map(|d| d.strftime("%Y-%m-%dT%H:%M:%S").to_string()),
            end_time: end.map(|t| format!("{t:.3}")),
            all_day,
            source: Source::User,
            notified: false,
            created_at: now.timestamp().as_millisecond(),
            rest: Map::new(),
        });
        self.save(out);
    }

    pub fn toggle(&mut self, id: &str, out: &mut Vec<Command>) {
        if let Some(done) = self.list.iter().find(|t| t.id == id).map(|t| t.done) {
            self.mark(id, !done, out);
        }
    }

    /// 界面延后提交 其间数据可能已变
    pub fn mark(&mut self, id: &str, done: bool, out: &mut Vec<Command>) {
        let task = self.list.iter_mut().find(|t| t.id == id);
        if let Some(task) = task.filter(|t| t.done != done) {
            task.done = done;
            self.save(out);
        }
    }

    pub fn remove(&mut self, id: &str, out: &mut Vec<Command>) {
        self.list.retain(|t| t.id != id);
        self.save(out);
    }

    pub fn replace(&mut self, list: Vec<Task>, out: &mut Vec<Command>) {
        if self.list != list {
            let when = |list: &[Task], id: &str| {
                let task = list.iter().find(|t| t.id == id)?;
                Some((task.due_time.clone(), task.notified))
            };
            let old = std::mem::replace(&mut self.list, list);
            self.due.retain(|id| when(&old, id) == when(&self.list, id));
            self.save(out);
        }
    }

    fn save(&mut self, out: &mut Vec<Command>) {
        let open = |id: &String| self.list.iter().any(|t| t.id == *id && !t.done);
        self.due.retain(open);
        out.push(Command::Store(KEY, json!(self.list)));
    }

    pub fn next(&self, now: &ZonedDateTime) -> Option<i64> {
        let tz = now.time_zone();
        self.list
            .iter()
            .filter(|t| !t.done)
            .filter_map(|t| {
                let (start, end) = t.span(tz)?;
                let at = if t.notified {
                    self.due.contains(&t.id).then_some(end)?
                } else {
                    start
                };
                Some(at.as_millisecond())
            })
            .min()
    }

    pub fn tick(&mut self, now: &ZonedDateTime, out: &mut Vec<Command>) {
        let (tz, now) = (now.time_zone(), now.timestamp());
        let last = std::mem::replace(&mut self.checked, now);
        let mut rearmed = false;
        if last.duration_since(now) > DRIFT {
            for task in self.list.iter_mut().filter(|t| t.notified) {
                if task.span(tz).is_some_and(|(start, _)| now < start) {
                    task.notified = false;
                    rearmed = true;
                }
            }
        }
        let list = &self.list;
        self.due.retain(|id| {
            let task = list.iter().find(|t| t.id == *id);
            task.is_some_and(|t| t.notified && t.span(tz).is_some_and(|(_, end)| now < end))
        });
        let mut fresh = Vec::new();
        for task in self.list.iter_mut().filter(|t| !t.done && !t.notified) {
            let Some((start, end)) = task.span(tz).filter(|(start, _)| now >= *start) else {
                continue;
            };
            task.notified = true;
            if now < end {
                fresh.push((start, task.id.clone()));
            }
        }
        // 触发才落盘 过期不写
        if rearmed || !fresh.is_empty() {
            fresh.sort_by_key(|(start, _)| *start);
            self.due.extend(fresh.into_iter().map(|(_, id)| id));
            self.save(out);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub date: Date,
    pub other: bool,
    pub today: bool,
    pub busy: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Day<'a> {
    pub date: Date,
    pub today: bool,
    pub first: Option<&'a Task>,
    pub more: usize,
}

/// 周一为首列
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Month {
    pub selected: Date,
    /// 当月一号
    pub first: Date,
}

impl Month {
    pub fn new(today: Date) -> Self {
        Self {
            selected: today,
            first: today.first_of_month(),
        }
    }

    pub fn pick(&mut self, date: Date) {
        *self = Self::new(date);
    }

    pub fn shift(&mut self, by: i32, week: bool, today: Date) {
        if week {
            self.pick(self.selected.saturating_add(by.weeks()));
            return;
        }
        let first = self.first.saturating_add(by.months());
        self.pick(if first == today.first_of_month() {
            today
        } else {
            first
        });
    }

    /// 年份仅非今年才有
    pub fn label(&self, today: Date, lang: Lang) -> (String, Option<i16>) {
        let month = match lang {
            Lang::Zh => format!("{}月", self.first.month()),
            Lang::En => self.first.strftime("%b").to_string(),
        };
        let year = self.first.year();
        (month, (year != today.year()).then_some(year))
    }

    pub fn cells(&self, tasks: &[Task], today: Date) -> Vec<Cell> {
        let lead = i32::from(self.first.weekday().to_monday_zero_offset());
        let total = (lead + i32::from(self.first.days_in_month()) + 6) / 7 * 7;
        (0..total)
            .map(|i| {
                let date = self.first.saturating_add((i - lead).days());
                let day = date.to_string();
                Cell {
                    date,
                    other: date.month() != self.first.month(),
                    today: date == today,
                    busy: tasks.iter().any(|t| !t.done && t.day() == Some(&day)),
                }
            })
            .collect()
    }

    pub fn days<'a>(&self, tasks: &'a Tasks, today: Date) -> [Day<'a>; 7] {
        let lead = i32::from(self.selected.weekday().to_monday_zero_offset());
        [0, 1, 2, 3, 4, 5, 6].map(|i| {
            let date = self.selected.saturating_add((i - lead).days());
            let open: Vec<_> = tasks.on(date).into_iter().filter(|t| !t.done).collect();
            Day {
                date,
                today: date == today,
                first: open.first().copied(),
                more: open.len().saturating_sub(1),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    fn at(text: &str) -> ZonedDateTime {
        zoned(text, "Asia/Shanghai")
    }

    fn zoned(text: &str, tz: &str) -> ZonedDateTime {
        text.parse::<DateTime>().unwrap().in_tz(tz).unwrap()
    }

    fn due(tasks: &mut Tasks, text: &str, when: &str, now: &ZonedDateTime) {
        tasks.add(text, Some(when.parse().unwrap()), false, now, &mut vec![]);
    }

    fn texts(list: &[&Task]) -> Vec<String> {
        list.iter().map(|t| t.text.clone()).collect()
    }

    fn finish(tasks: &mut Tasks, out: &mut Vec<Command>) {
        let id = tasks.reminder().unwrap().id.clone();
        tasks.toggle(&id, out);
    }

    fn reminded(tasks: &Tasks) -> Option<&str> {
        tasks.reminder().map(|t| t.text.as_str())
    }

    #[test]
    fn store_round_trips_word_for_word() {
        let raw = json!([
            { "id": "mjabc12x9k2", "text": "交电费", "done": false, "due_time": "2026-12-24T09:00:00",
              "end_time": "2026-12-24T02:00:00.000Z", "all_day": false, "source": "user",
              "notified": true, "created_at": 1766480000000_i64 },
            { "id": "b", "text": "放假", "done": true, "due_time": null, "end_time": null, "all_day": true,
              "source": "ai", "notified": false, "created_at": 5, "color": "red" }
        ]);
        let mut tasks = Tasks::load(Some(&raw), Some(&json!("week")));
        assert!(tasks.week);
        let mut out = vec![];
        tasks.toggle("b", &mut out);
        out.clear();
        tasks.toggle("b", &mut out);
        let [Command::Store("tasks", saved)] = &out[..] else {
            panic!("{out:?}")
        };
        assert_eq!(saved.to_string(), raw.to_string());
    }

    #[test]
    fn bad_entries_are_skipped_and_the_rest_kept() {
        let raw = json!([null, { "id": 3 }, "x", { "id": "a", "text": "a" }]);
        let tasks = Tasks::load(Some(&raw), Some(&json!(1)));
        assert_eq!((tasks.list.len(), tasks.week), (1, false));
        assert!(Tasks::load(Some(&json!({ "a": 1 })), None).list.is_empty());
    }

    #[test]
    fn view_is_stored_by_name() {
        let mut out = vec![];
        let mut tasks = Tasks::default();
        tasks.set_week(true, &mut out);
        tasks.set_week(false, &mut out);
        assert_eq!(
            out,
            [
                Command::Store("calendarView", json!("week")),
                Command::Store("calendarView", json!("month"))
            ]
        );
    }

    #[test]
    fn added_event_lasts_an_hour_in_the_old_format() {
        let mut tasks = Tasks::default();
        let now = at("2026-12-23T12:00");
        due(&mut tasks, " 开会 ", "2026-12-24T23:30", &now);
        let t = &tasks.list[0];
        assert_eq!(t.text, "开会");
        assert_eq!(t.due_time.as_deref(), Some("2026-12-24T23:30:00"));
        assert_eq!(t.end_time.as_deref(), Some("2026-12-24T16:30:00.000Z"));
        assert_eq!(t.clock(), "23:30");
        tasks.add("  ", None, false, &now, &mut vec![]);
        tasks.add("同一毫秒", None, false, &now, &mut vec![]);
        assert_eq!(tasks.list.len(), 2);
        assert_ne!(tasks.list[0].id, tasks.list[1].id);
    }

    #[test]
    fn reminder_fires_once_at_the_start() {
        let mut tasks = Tasks::default();
        due(
            &mut tasks,
            "开会",
            "2026-12-24T00:10",
            &at("2026-12-23T23:00"),
        );
        let next = at("2026-12-24T00:10").timestamp().as_millisecond();
        assert_eq!(tasks.next(&at("2026-12-23T23:00")), Some(next));
        let mut out = vec![];
        tasks.tick(&at("2026-12-24T00:09:59"), &mut out);
        assert!(tasks.reminder().is_none() && out.is_empty());
        tasks.tick(&at("2026-12-24T00:10"), &mut out);
        assert_eq!(reminded(&tasks), Some("开会"));
        assert_eq!(out.len(), 1);
        let end = at("2026-12-24T01:10").timestamp().as_millisecond();
        assert_eq!(tasks.next(&at("2026-12-24T00:10")), Some(end));
        tasks.tick(&at("2026-12-24T01:09"), &mut out);
        assert_eq!((reminded(&tasks), out.len()), (Some("开会"), 1));
        finish(&mut tasks, &mut out);
        assert!(tasks.reminder().is_none() && tasks.list[0].done);
    }

    #[test]
    fn reminder_leaves_when_the_event_ends() {
        let mut tasks = Tasks::default();
        let start = at("2026-12-23T09:00");
        due(&mut tasks, "开会", "2026-12-23T09:00", &start);
        tasks.tick(&start, &mut vec![]);
        let mut out = vec![];
        tasks.tick(&at("2026-12-23T10:00"), &mut out);
        assert!(tasks.reminder().is_none() && out.is_empty() && !tasks.list[0].done);
    }

    #[test]
    fn events_already_over_are_marked_silently() {
        let mut tasks = Tasks::default();
        due(
            &mut tasks,
            "昨天的",
            "2026-12-22T09:00",
            &at("2026-12-22T08:00"),
        );
        let mut out = vec![];
        tasks.tick(&at("2026-12-23T09:00"), &mut out);
        assert!(tasks.reminder().is_none() && out.is_empty() && tasks.list[0].notified);
    }

    #[test]
    fn several_due_together_take_turns() {
        let mut tasks = Tasks::default();
        let now = at("2026-12-23T08:00");
        for (text, start) in [("b", "09:00"), ("a", "08:59"), ("c", "09:00")] {
            due(&mut tasks, text, &format!("2026-12-23T{start}"), &now);
        }
        let mut out = vec![];
        tasks.tick(&at("2026-12-23T09:00"), &mut out);
        assert_eq!(out.len(), 1);
        for text in ["a", "b", "c"] {
            assert_eq!(reminded(&tasks), Some(text));
            finish(&mut tasks, &mut out);
            tasks.tick(&at("2026-12-23T09:01"), &mut out);
        }
        assert!(tasks.reminder().is_none());
    }

    #[test]
    fn finishing_or_deleting_clears_the_reminder() {
        for delete in [false, true] {
            let mut tasks = Tasks::default();
            let now = at("2026-12-23T09:00");
            due(&mut tasks, "a", "2026-12-23T09:00", &now);
            tasks.tick(&now, &mut vec![]);
            let id = tasks.reminder().unwrap().id.clone();
            if delete {
                tasks.remove(&id, &mut vec![]);
            } else {
                tasks.toggle(&id, &mut vec![]);
                tasks.toggle(&id, &mut vec![]);
            }
            assert!(tasks.reminder().is_none());
        }
    }

    #[test]
    fn marking_twice_saves_once() {
        let mut tasks = Tasks::default();
        tasks.add("a", None, false, &at("2026-12-23T09:00"), &mut vec![]);
        let id = tasks.list[0].id.clone();
        let mut out = vec![];
        tasks.mark(&id, true, &mut out);
        tasks.mark(&id, true, &mut out);
        tasks.mark("没有", true, &mut out);
        assert!(tasks.list[0].done);
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn all_day_reminds_at_nine_even_when_clocks_change() {
        for day in ["2026-03-08", "2026-11-01", "2026-12-24"] {
            let tz = "America/New_York";
            let mut tasks = Tasks::default();
            let start = zoned(&format!("{day}T00:00"), tz);
            tasks.add("a", Some(start.datetime()), true, &start, &mut vec![]);
            let nine = zoned(&format!("{day}T09:00"), tz);
            assert_eq!(tasks.next(&start), Some(nine.timestamp().as_millisecond()));
            tasks.tick(&zoned(&format!("{day}T23:59"), tz), &mut vec![]);
            assert!(tasks.reminder().is_some());
        }
    }

    #[test]
    fn a_start_inside_the_spring_gap_still_reminds() {
        let mut tasks = Tasks::default();
        let now = zoned("2026-03-08T01:00", "America/New_York");
        due(&mut tasks, "a", "2026-03-08T02:30", &now);
        let next = zoned("2026-03-08T03:30", "America/New_York");
        assert_eq!(tasks.next(&now), Some(next.timestamp().as_millisecond()));
    }

    #[test]
    fn due_text_follows_the_distance() {
        let today = date(2026, 12, 23);
        let when = |due: &str, all_day: bool, lang| {
            let raw = json!([{ "id": "a", "text": "a", "due_time": due, "all_day": all_day }]);
            Tasks::load(Some(&raw), None).list[0].when(today, lang)
        };
        assert_eq!(when("2026-12-23T09:05:00", false, Lang::Zh), "09:05");
        assert_eq!(when("2026-12-23T00:00:00", true, Lang::Zh), "今天");
        assert_eq!(when("2026-12-24T09:05:00", false, Lang::Zh), "明天 09:05");
        assert_eq!(when("2026-12-22T00:00:00", true, Lang::En), "Yesterday");
        assert_eq!(when("2026-12-27T08:00:00", false, Lang::Zh), "周日 08:00");
        assert_eq!(when("2026-12-29T00:00:00", true, Lang::En), "Tue");
        assert_eq!(when("2026-12-30T08:00:00", false, Lang::Zh), "12/30");
        assert_eq!(when("2027-01-02T08:00:00", false, Lang::En), "1/2");
        assert_eq!(when("乱七八糟的时间啊", false, Lang::En), "");
    }

    #[test]
    fn open_tasks_sort_by_due_then_age() {
        let mut tasks = Tasks::default();
        tasks.add("无1", None, false, &at("2026-12-23T08:00"), &mut vec![]);
        tasks.add("无2", None, false, &at("2026-12-23T08:01"), &mut vec![]);
        due(
            &mut tasks,
            "晚",
            "2026-12-25T09:00",
            &at("2026-12-23T08:02"),
        );
        due(
            &mut tasks,
            "早",
            "2026-12-24T09:00",
            &at("2026-12-23T08:03"),
        );
        assert_eq!(texts(&tasks.open()), ["早", "晚", "无1", "无2"]);
    }

    #[test]
    fn month_grid_starts_on_monday_and_fills_whole_weeks() {
        let mut tasks = Tasks::default();
        due(&mut tasks, "a", "2026-12-31T09:00", &at("2026-12-23T08:00"));
        let today = date(2026, 12, 23);
        let cells = Month::new(today).cells(&tasks.list, today);
        assert_eq!(cells.len(), 35);
        assert_eq!(cells[0].date, date(2026, 11, 30));
        assert!(cells[0].other && !cells[1].other);
        let marked = |f: fn(&Cell) -> bool| cells.iter().find(|c| f(c)).map(|c| c.date.day());
        assert_eq!(
            (marked(|c| c.busy), marked(|c| c.today)),
            (Some(31), Some(23))
        );
        let feb = Month::new(date(2027, 2, 1)).cells(&[], today);
        assert_eq!((feb.len(), feb[0].date), (28, date(2027, 2, 1)));
    }

    #[test]
    fn week_shows_the_first_open_event_of_each_day() {
        let mut tasks = Tasks::default();
        let now = at("2026-12-23T08:00");
        due(&mut tasks, "晚", "2027-01-01T20:00", &now);
        due(&mut tasks, "早", "2027-01-01T08:00", &now);
        let all_day = Some(date(2027, 1, 1).at(0, 0, 0, 0));
        tasks.add("元旦", all_day, true, &now, &mut vec![]);
        assert_eq!(texts(&tasks.on(date(2027, 1, 1))), ["元旦", "早", "晚"]);
        let id = tasks.list[2].id.clone();
        tasks.toggle(&id, &mut vec![]);
        let days = Month::new(date(2027, 1, 3)).days(&tasks, date(2027, 1, 1));
        assert_eq!(days[0].date, date(2026, 12, 28));
        let friday = days[4];
        assert!(friday.today);
        assert_eq!(
            (friday.first.unwrap().text.as_str(), friday.more),
            ("早", 1)
        );
        assert_eq!((days[5].first, days[5].more), (None, 0));
    }

    #[test]
    fn paging_lands_on_today_or_the_first() {
        let today = date(2026, 12, 23);
        let mut month = Month::new(today);
        month.shift(1, false, today);
        assert_eq!(month.selected, date(2027, 1, 1));
        assert_eq!(month.label(today, Lang::Zh), ("1月".into(), Some(2027)));
        month.shift(-1, false, today);
        assert_eq!(month, Month::new(today));
        assert_eq!(month.label(today, Lang::En), ("Dec".into(), None));
        month.shift(2, true, today);
        assert_eq!(month.selected, date(2027, 1, 6));
        assert_eq!(month.first, date(2027, 1, 1));
    }

    #[test]
    fn a_task_moved_elsewhere_stops_reminding() {
        let mut tasks = Tasks::default();
        let now = at("2026-12-23T09:00");
        due(&mut tasks, "a", "2026-12-23T09:00", &now);
        tasks.tick(&now, &mut vec![]);
        let mut list = tasks.list.clone();
        list[0].text = "b".into();
        tasks.replace(list.clone(), &mut vec![]);
        assert_eq!(reminded(&tasks), Some("b"));
        list[0].due_time = Some("2026-12-24T09:00:00".into());
        list[0].notified = false;
        tasks.replace(list, &mut vec![]);
        assert_eq!(reminded(&tasks), None);
    }

    #[test]
    fn a_clock_that_jumped_ahead_and_back_reminds_again() {
        let mut tasks = Tasks::default();
        let now = at("2026-12-23T08:00");
        due(&mut tasks, "今天", "2026-12-23T09:00", &now);
        due(&mut tasks, "明天", "2026-12-24T08:30", &now);
        tasks.tick(&now, &mut vec![]);
        tasks.tick(&at("2026-12-24T09:00"), &mut vec![]);
        assert_eq!(reminded(&tasks), Some("明天"));
        let mut out = vec![];
        tasks.tick(&at("2026-12-23T08:01"), &mut out);
        assert_eq!((reminded(&tasks), out.len()), (None, 1));
        tasks.tick(&at("2026-12-23T09:00"), &mut out);
        assert_eq!(reminded(&tasks), Some("今天"));
        tasks.tick(&at("2026-12-24T08:30"), &mut out);
        assert_eq!(reminded(&tasks), Some("明天"));
    }

    #[test]
    fn a_small_correction_or_a_new_time_zone_does_not_repeat_the_reminder() {
        let mut tasks = Tasks::default();
        let now = at("2026-12-23T09:00");
        due(&mut tasks, "a", "2026-12-23T09:00", &now);
        tasks.tick(&now, &mut vec![]);
        let mut out = vec![];
        tasks.tick(&at("2026-12-23T08:59:58"), &mut out);
        tasks.tick(&zoned("2026-12-22T20:05", "America/New_York"), &mut out);
        assert!(out.is_empty() && tasks.list[0].notified);
    }
}
