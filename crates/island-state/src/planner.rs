use island_agents::PlannerCall;
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, ZonedDateTime};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::alarm::{Alarm, Alarms};
use crate::tasks::{by_due, fresh_id, instant, week_names, Source, Task, Tasks};
use crate::{Command, Lang};

const HOUR: SignedDuration = SignedDuration::from_hours(1);
const MAX_LIST: usize = 100;
const MAX_TEXT: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Task,
    Alarm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Add,
    Edit,
    Done,
    Remove,
}

#[derive(Debug, Clone, PartialEq)]
struct Change<T> {
    before: Option<T>,
    after: Option<T>,
}

impl<T: Entry> Change<T> {
    fn entry(&self) -> Option<&T> {
        self.after.as_ref().or(self.before.as_ref())
    }

    fn action(&self) -> Action {
        match (&self.before, &self.after) {
            (None, _) => Action::Add,
            (_, None) => Action::Remove,
            _ => Action::Edit,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    pub kind: Kind,
    pub action: Action,
    pub items: Vec<String>,
    /// 与 items 一一对应
    pub(crate) ids: Vec<String>,
    tasks: Vec<Change<Task>>,
    alarms: Vec<Change<Alarm>>,
}

trait Entry: Clone + Serialize + DeserializeOwned {
    fn id(&self) -> &str;
}

impl Entry for Task {
    fn id(&self) -> &str {
        &self.id
    }
}

impl Entry for Alarm {
    fn id(&self) -> &str {
        &self.id
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Data {
    tasks: Vec<Task>,
    alarms: Vec<Alarm>,
}

impl Data {
    fn of(tasks: &Tasks, alarms: &Alarms) -> Self {
        Self {
            tasks: tasks.list.clone(),
            alarms: alarms.list.clone(),
        }
    }

    fn commit(self, tasks: &mut Tasks, alarms: &mut Alarms, out: &mut Vec<Command>) {
        tasks.replace(self.tasks, out);
        alarms.replace(self.alarms, out);
    }
}

/// 权限已由后端查过
pub fn answer(
    call: &PlannerCall,
    tasks: &mut Tasks,
    alarms: &mut Alarms,
    now: &ZonedDateTime,
    out: &mut Vec<Command>,
) -> Vec<Edit> {
    let mut data = Data::of(tasks, alarms);
    let mut edits = Vec::new();
    let reply = if call.name == "read_planner" {
        let allow = (call.allow.tasks, call.allow.alarms);
        read(&data, &call.args, allow, now)
    } else {
        edit(&mut data, &call.args, now).map(|(list, text)| {
            edits = list;
            data.commit(tasks, alarms, out);
            text
        })
    };
    let error = reply.is_err();
    out.push(Command::AnswerPlanner {
        id: call.id,
        text: reply.unwrap_or_else(|e| e),
        error,
    });
    edits
}

/// 返回是否还原了哪怕一处
pub fn undo(
    edits: &[Edit],
    tasks: &mut Tasks,
    alarms: &mut Alarms,
    out: &mut Vec<Command>,
) -> bool {
    let mut data = Data::of(tasks, alarms);
    let mut restored = false;
    for edit in edits.iter().rev() {
        restored |= revert(&mut data, edit);
    }
    if restored {
        data.commit(tasks, alarms, out);
    }
    restored
}

fn stamp(t: DateTime) -> String {
    t.strftime("%Y-%m-%dT%H:%M:00").to_string()
}

fn read(
    data: &Data,
    args: &Value,
    (tasks, alarms): (bool, bool),
    now: &ZonedDateTime,
) -> Result<String, String> {
    let mut out = vec![now.strftime("Now: %Y-%m-%d %H:%M %a").to_string()];
    if tasks {
        let bound = |key: &str| match args[key].as_str() {
            None if args[key].is_null() => Ok(None),
            Some("") => Ok(None),
            _ => parse_time(&args[key], key, now.time_zone())
                .map(|(at, _)| Some(at.date().to_string())),
        };
        let (from, to) = (bound("from")?, bound("to")?);
        let mut list: Vec<_> = data
            .tasks
            .iter()
            .filter(|t| args["done"] == true || !t.done)
            .filter(|t| {
                let day = t.due_time.as_deref().and_then(|d| d.get(..10));
                match day {
                    Some(day) => {
                        from.as_deref().is_none_or(|d| day >= d)
                            && to.as_deref().is_none_or(|d| day <= d)
                    }
                    None => from.is_none() && to.is_none(),
                }
            })
            .collect();
        list.sort_by(|a, b| by_due(a, b));
        out.push(heading("To-dos and events", list.is_empty()));
        let shown = list.iter().take(MAX_LIST);
        out.extend(shown.map(|t| task_line(t, now.time_zone())));
        if list.len() > MAX_LIST {
            let more = list.len() - MAX_LIST;
            out.push(format!("{more} more. Narrow it with from and to."));
        }
    }
    if alarms {
        out.push(heading("Alarms", data.alarms.is_empty()));
        out.extend(data.alarms.iter().map(alarm_line));
    }
    Ok(out.join("\n"))
}

fn heading(name: &str, empty: bool) -> String {
    format!("{name}:{}", if empty { " none" } else { "" })
}

fn line(parts: &[&str]) -> String {
    let parts: Vec<_> = parts.iter().copied().filter(|s| !s.is_empty()).collect();
    parts.join(" ")
}

fn task_line(t: &Task, tz: &TimeZone) -> String {
    let tick = if t.done { "[x]" } else { "[ ]" };
    line(&[&t.id, tick, &span(t, tz), &t.text])
}

fn span(t: &Task, tz: &TimeZone) -> String {
    let Some(due) = &t.due_time else {
        return String::new();
    };
    let Some(start) = instant(due, tz) else {
        return due.clone();
    };
    let from = tz.to_datetime(start);
    if t.all_day {
        return format!("{} all day", from.date());
    }
    let head = from.strftime("%Y-%m-%d %H:%M").to_string();
    let end = t.end_time.as_deref().and_then(|s| instant(s, tz));
    let Some(end) = end.filter(|end| end.duration_since(start) != HOUR) else {
        return head;
    };
    let to = tz.to_datetime(end);
    if to.date() == from.date() {
        format!("{head}-{}", to.strftime("%H:%M"))
    } else {
        format!("{head} to {}", to.strftime("%Y-%m-%d %H:%M"))
    }
}

fn alarm_line(a: &Alarm) -> String {
    let names = week_names(Lang::En);
    let days: Vec<_> = a
        .days()
        .iter()
        .map(|d| names[(usize::from(*d) + 6) % 7])
        .collect();
    let days = if days.is_empty() {
        "every day".into()
    } else {
        days.join(",")
    };
    let off = if a.enabled { "" } else { "off" };
    line(&[&a.id, &a.time, &days, off, a.label()])
}

/// 出错时 data 可能改了一半
fn edit(data: &mut Data, args: &Value, now: &ZonedDateTime) -> Result<(Vec<Edit>, String), String> {
    let mut tasks = Vec::new();
    for (i, x) in rows(args, "todos")?.iter().enumerate() {
        let at = format!("todos[{i}]");
        tasks.push(change(&mut data.tasks, x, &at, |old, list| {
            next_task(old, list, x, &at, now)
        })?);
    }
    let mut alarms = Vec::new();
    for (i, x) in rows(args, "alarms")?.iter().enumerate() {
        let at = format!("alarms[{i}]");
        alarms.push(change(&mut data.alarms, x, &at, |old, list| {
            next_alarm(old, list, x, &at, now)
        })?);
    }
    data.alarms.sort_by(|a, b| a.time.cmp(&b.time));

    let actions = tasks.iter().map(Change::action);
    let actions: Vec<_> = actions.chain(alarms.iter().map(Change::action)).collect();
    if actions.is_empty() {
        return Err("Nothing to change: send todos or alarms.".into());
    }
    let counts: Vec<_> = [
        (Action::Add, "added"),
        (Action::Edit, "changed"),
        (Action::Remove, "deleted"),
    ]
    .iter()
    .map(|(action, name)| (actions.iter().filter(|a| *a == action).count(), name))
    .filter(|(n, _)| *n > 0)
    .map(|(n, name)| format!("{n} {name}"))
    .collect();
    let mut text = format!("{}.", counts.join(", "));
    let added: Vec<_> = added(&tasks).chain(added(&alarms)).collect();
    if !added.is_empty() {
        text += &format!(" New ids in order: {}", added.join(" "));
    }
    Ok((group(tasks, alarms), text))
}

fn added<T: Entry>(list: &[Change<T>]) -> impl Iterator<Item = &str> {
    let list = list.iter().filter(|c| c.before.is_none());
    list.filter_map(|c| Some(c.after.as_ref()?.id()))
}

fn group(tasks: Vec<Change<Task>>, alarms: Vec<Change<Alarm>>) -> Vec<Edit> {
    let mut out: Vec<Edit> = Vec::new();
    let mut slot = |kind, action, id: &str, title: String| {
        let i = out
            .iter()
            .position(|e| (e.kind, e.action) == (kind, action))
            .unwrap_or_else(|| {
                out.push(Edit {
                    kind,
                    action,
                    items: Vec::new(),
                    ids: Vec::new(),
                    tasks: Vec::new(),
                    alarms: Vec::new(),
                });
                out.len() - 1
            });
        out[i].items.push(title);
        out[i].ids.push(id.into());
        i
    };
    let mut placed = Vec::new();
    for c in &tasks {
        let done = |t: &Option<Task>| t.as_ref().map(|t| t.done);
        let action = match (done(&c.before), done(&c.after)) {
            (Some(false), Some(true)) => Action::Done,
            _ => c.action(),
        };
        let id = c.entry().map(Entry::id).unwrap_or_default();
        let title = c.entry().map(|t| t.text.clone()).unwrap_or_default();
        placed.push(slot(Kind::Task, action, id, title));
    }
    for c in &alarms {
        let id = c.entry().map(Entry::id).unwrap_or_default();
        let title = c.entry().map(|a| line(&[&a.time, a.label()]));
        placed.push(slot(Kind::Alarm, c.action(), id, title.unwrap_or_default()));
    }
    let mut placed = placed.into_iter();
    for (c, i) in tasks.into_iter().zip(&mut placed) {
        out[i].tasks.push(c);
    }
    for (c, i) in alarms.into_iter().zip(&mut placed) {
        out[i].alarms.push(c);
    }
    out
}

fn rows<'a>(args: &'a Value, name: &str) -> Result<&'a [Value], String> {
    match &args[name] {
        Value::Null => Ok(&[]),
        Value::Array(list) if list.len() > MAX_LIST => {
            Err(format!("{name}: at most {MAX_LIST} entries per call."))
        }
        Value::Array(list) => Ok(list),
        _ => Err(format!("{name} must be an array.")),
    }
}

fn change<T: Entry>(
    list: &mut Vec<T>,
    x: &Value,
    at: &str,
    next: impl FnOnce(Option<&T>, &[T]) -> Result<T, String>,
) -> Result<Change<T>, String> {
    let delete = x["delete"] == true;
    let id = match &x["id"] {
        Value::Null => String::new(),
        Value::String(id) => id.clone(),
        id => id.to_string(),
    };
    if id.is_empty() {
        if delete {
            return Err(format!("{at}: delete needs an id."));
        }
        let after = next(None, list)?;
        list.push(after.clone());
        return Ok(Change {
            before: None,
            after: Some(after),
        });
    }
    let Some(i) = list.iter().position(|o| o.id() == id) else {
        return Err(format!(
            "{at}: no entry with id {id}. Call read_planner again."
        ));
    };
    if delete {
        return Ok(Change {
            before: Some(list.remove(i)),
            after: None,
        });
    }
    let after = next(Some(&list[i]), list)?;
    let before = std::mem::replace(&mut list[i], after.clone());
    Ok(Change {
        before: Some(before),
        after: Some(after),
    })
}

fn next_task(
    old: Option<&Task>,
    list: &[Task],
    x: &Value,
    at: &str,
    now: &ZonedDateTime,
) -> Result<Task, String> {
    let tz = now.time_zone();
    let mut task = old.cloned().unwrap_or_else(|| Task {
        id: fresh_id(now, |id| list.iter().any(|t| t.id == id)),
        text: String::new(),
        done: false,
        due_time: None,
        end_time: None,
        all_day: false,
        source: Source::Ai,
        notified: false,
        created_at: now.timestamp().as_millisecond(),
        rest: Map::new(),
    });
    if x.get("text").is_some() || old.is_none() {
        task.text = title(&x["text"], &format!("{at}: text"))?;
    }
    if let Some(done) = x.get("done") {
        task.done = *done == true;
    }
    if x["start"] == "" {
        task.due_time = None;
        task.end_time = None;
        task.all_day = false;
        task.notified = false;
    } else if let Some(start) = x.get("start") {
        let (start, all_day) = parse_time(start, &format!("{at}: start"), tz)?;
        let time = |s: &Option<String>| instant(s.as_deref()?, tz);
        let length = time(&task.end_time)
            .zip(time(&task.due_time))
            .map(|(end, due)| end.duration_since(due))
            .filter(|length| task.all_day == all_day && !length.is_zero())
            .unwrap_or(HOUR);
        task.all_day = all_day;
        task.due_time = Some(stamp(start.datetime()));
        task.end_time = Some(stamp(start.saturating_add(length).datetime()));
        task.notified = false;
    }
    if !x["end"].is_null() && x["end"] != "" {
        let Some(due) = &task.due_time else {
            return Err(format!("{at}: end needs a start."));
        };
        let (end, all_day) = parse_time(&x["end"], &format!("{at}: end"), tz)?;
        let mut end = end.datetime();
        // 全天的结束日含当天
        if all_day {
            end = end.date().at(23, 59, 0, 0);
        }
        let end = stamp(end);
        if instant(&end, tz) <= instant(due, tz) {
            return Err(format!("{at}: end is not after start."));
        }
        task.end_time = Some(end);
    }
    Ok(task)
}

fn next_alarm(
    old: Option<&Alarm>,
    list: &[Alarm],
    x: &Value,
    at: &str,
    now: &ZonedDateTime,
) -> Result<Alarm, String> {
    let mut alarm = old.cloned().unwrap_or_else(|| Alarm {
        id: fresh_id(now, |id| list.iter().any(|a| a.id == id)),
        time: String::new(),
        enabled: true,
        label: Some(String::new()),
        days: Some(Vec::new()),
        source: Some(Source::Ai),
        rest: Map::new(),
    });
    if x.get("time").is_some() || old.is_none() {
        alarm.time = x["time"]
            .as_str()
            .and_then(clock)
            .map(|(h, m)| format!("{h:02}:{m:02}"))
            .ok_or_else(|| format!("{at}: time must be HH:MM."))?;
    }
    if let Some(days) = x.get("days") {
        let mut days = serde_json::from_value::<Vec<u8>>(days.clone())
            .ok()
            .filter(|days| days.iter().all(|d| *d <= 6))
            .ok_or_else(|| format!("{at}: days must be integers 0 (Sunday) to 6."))?;
        days.sort_unstable();
        days.dedup();
        alarm.days = Some(days);
    }
    if let Some(label) = x.get("label") {
        alarm.label = Some(if label.is_null() || label == "" {
            String::new()
        } else {
            title(label, &format!("{at}: label"))?
        });
    }
    if let Some(enabled) = x.get("enabled") {
        alarm.enabled = *enabled == true;
    }
    Ok(alarm)
}

fn clock(s: &str) -> Option<(i8, i8)> {
    let (h, m) = s.split_once(':')?;
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if !matches!(h.len(), 1 | 2) || m.len() != 2 || !digits(h) || !digits(m) {
        return None;
    }
    let (h, m) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

fn title(raw: &Value, at: &str) -> Result<String, String> {
    let words: Vec<_> = raw
        .as_str()
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    let text = words.join(" ");
    if text.is_empty() {
        return Err(format!("{at} is missing."));
    }
    if text.chars().count() > MAX_TEXT {
        return Err(format!("{at} is over {MAX_TEXT} characters."));
    }
    Ok(text)
}

/// 第二项为是否全天
fn parse_time(raw: &Value, at: &str, tz: &TimeZone) -> Result<(ZonedDateTime, bool), String> {
    let text = raw.as_str().map_or_else(|| raw.to_string(), String::from);
    read_time(&text, tz).ok_or_else(|| {
        let got: String = text.chars().take(40).collect();
        format!("{at} must be YYYY-MM-DDTHH:MM or YYYY-MM-DD, got \"{got}\".")
    })
}

fn read_time(text: &str, tz: &TimeZone) -> Option<(ZonedDateTime, bool)> {
    let (day, rest) = text.split_at_checked(10)?;
    let day: Date = day.parse().ok()?;
    if rest.is_empty() {
        let start = tz.to_zoned_datetime(day.at(0, 0, 0, 0)).ok()?;
        return Some((start, true));
    }
    let rest = rest.strip_prefix(['T', ' '])?;
    let (h, m) = clock(rest.get(..5)?)?;
    // 时区名标注不收
    if rest.contains('[') {
        return None;
    }
    let full = format!("{day}T{rest}");
    if let Ok(at) = full.parse::<jiff::Timestamp>() {
        return Some((at.to_zoned_datetime(tz.clone()), false));
    }
    full.parse::<DateTime>().ok()?;
    let local = tz.to_ambiguous_zoned_datetime(day.at(h, m, 0, 0));
    // 夏令时跳过的时刻不存在
    let start = local.compatible().ok()?;
    (start.datetime() == day.at(h, m, 0, 0)).then_some((start, false))
}

fn revert(data: &mut Data, edit: &Edit) -> bool {
    let mut restored = false;
    for c in &edit.tasks {
        restored |= restore(&mut data.tasks, c);
    }
    for c in &edit.alarms {
        restored |= restore(&mut data.alarms, c);
    }
    data.tasks.sort_by_key(|t| t.created_at);
    data.alarms.sort_by(|a, b| a.time.cmp(&b.time));
    restored
}

fn fields<T: Serialize>(entry: &T) -> Map<String, Value> {
    match serde_json::to_value(entry) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

fn restore<T: Entry>(list: &mut Vec<T>, c: &Change<T>) -> bool {
    let at = |e: &T| list.iter().position(|o| o.id() == e.id());
    match (&c.before, &c.after) {
        (Some(before), None) if at(before).is_none() => {
            list.push(before.clone());
            true
        }
        (None, Some(after)) => {
            let Some(i) = at(after) else {
                return false;
            };
            let (mut now, mut after) = (fields(&list[i]), fields(after));
            now.remove("notified");
            after.remove("notified");
            let same = now == after;
            if same {
                list.remove(i);
            }
            same
        }
        (Some(before), Some(after)) => {
            let Some(i) = at(after) else {
                return false;
            };
            let (before, after) = (fields(before), fields(after));
            let mut now = fields(&list[i]);
            let mut restored = before == after;
            for key in after.keys().filter(|k| before.get(*k) != after.get(*k)) {
                if now.get(key) == after.get(key) {
                    match before.get(key) {
                        Some(v) => now.insert(key.clone(), v.clone()),
                        None => now.remove(key),
                    };
                    restored = true;
                }
            }
            if before.get("due_time") != after.get("due_time")
                && now.get("due_time") == before.get("due_time")
            {
                if let Some(v) = before.get("notified") {
                    now.insert("notified".into(), v.clone());
                }
            }
            if let Ok(entry) = serde_json::from_value(now.into()) {
                list[i] = entry;
            }
            restored
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn zoned(text: &str, tz: &str) -> ZonedDateTime {
        text.parse::<DateTime>().unwrap().in_tz(tz).unwrap()
    }

    fn now() -> ZonedDateTime {
        zoned("2026-12-23T16:40", "Asia/Shanghai")
    }

    fn base() -> Data {
        let task = |id: &str, n: i64, due: Option<&str>, end: Option<&str>, done: bool| {
            json!({ "id": id, "text": id, "done": done, "due_time": due, "end_time": end, "all_day": false,
                    "source": "user", "notified": false, "created_at": n })
        };
        let tasks = json!([
            task(
                "t1",
                1,
                Some("2026-12-24T09:00:00"),
                Some("2026-12-24T02:00:00.000Z"),
                false
            ),
            task("t2", 2, None, None, true),
            task("t3", 3, None, None, false),
        ]);
        let alarms = json!({ "alarms": [
            { "id": "a1", "time": "07:30", "enabled": true, "label": "起床", "days": [1, 2] }
        ] });
        Data::of(
            &Tasks::load(Some(&tasks), None),
            &Alarms::load(Some(&alarms)),
        )
    }

    fn edited(args: Value) -> (Data, Vec<Edit>, String) {
        let mut data = base();
        let (edits, text) = edit(&mut data, &args, &now()).unwrap();
        (data, edits, text)
    }

    fn reads(args: Value, allow: (bool, bool)) -> String {
        read(&base(), &args, allow, &now()).unwrap()
    }

    fn call(name: &str, args: Value) -> PlannerCall {
        PlannerCall {
            id: 7,
            source: "Codex".into(),
            name: name.into(),
            args,
            allow: island_agents::server::Allow {
                tasks: true,
                alarms: true,
            },
        }
    }

    #[test]
    fn read_lists_open_ones_with_the_current_time() {
        let s = reads(json!({}), (true, true));
        assert!(s.starts_with("Now: 2026-12-23 16:40 Wed"));
        assert!(s.contains("t1 [ ] 2026-12-24 09:00 t1"));
        assert!(s.contains("a1 07:30 Mon,Tue 起床"));
        assert!(!s.contains("t2"));
    }

    #[test]
    fn read_leaves_out_what_is_not_open() {
        assert!(!reads(json!({}), (true, false)).contains("07:30"));
        assert!(!reads(json!({}), (false, true)).contains("To-dos"));
    }

    #[test]
    fn read_by_date_skips_the_undated() {
        let s = reads(json!({ "from": "2026-12-25", "done": true }), (true, true));
        assert!(s.contains("events: none"));
        let s = reads(
            json!({ "from": "2026-12-24", "to": "2026-12-24" }),
            (true, true),
        );
        assert!(s.contains("t1") && !s.contains("t3"));
        let bad = json!({ "from": "明天" });
        assert!(read(&base(), &bad, (true, true), &now()).is_err());
    }

    #[test]
    fn read_from_a_moment_keeps_that_day() {
        let s = reads(
            json!({ "from": "2026-12-24T18:00", "to": "2026-12-23T16:30Z" }),
            (true, false),
        );
        assert!(s.contains("t1"), "{s}");
    }

    #[test]
    fn read_shows_spans_and_caps_the_list() {
        let mut data = base();
        data.tasks[0].end_time = Some("2026-12-24T11:30:00".into());
        data.tasks[2].due_time = Some("2026-12-24T22:00:00".into());
        data.tasks[2].end_time = Some("2026-12-25T01:00:00".into());
        let s = read(&data, &json!({}), (true, false), &now()).unwrap();
        assert!(s.contains("t1 [ ] 2026-12-24 09:00-11:30 t1"));
        assert!(s.contains("t3 [ ] 2026-12-24 22:00 to 2026-12-25 01:00 t3"));
        data.tasks = vec![data.tasks[2].clone(); 103];
        let s = read(&data, &json!({}), (true, false), &now()).unwrap();
        assert!(s.ends_with("3 more. Narrow it with from and to."));
    }

    #[test]
    fn adds_several_at_once_in_local_time() {
        let (data, edits, text) = edited(json!({ "todos": [
            { "text": " 交\n电费 ", "start": "2026-12-25T18:00" },
            { "text": "放假", "start": "2027-01-01" }
        ] }));
        let [a, b] = &data.tasks[3..] else {
            panic!("{data:?}")
        };
        assert_eq!((a.text.as_str(), a.source), ("交 电费", Source::Ai));
        assert_eq!(a.due_time.as_deref(), Some("2026-12-25T18:00:00"));
        assert_eq!(a.end_time.as_deref(), Some("2026-12-25T19:00:00"));
        assert!(b.all_day);
        assert_ne!(a.id, b.id);
        assert_eq!(
            text,
            format!("2 added. New ids in order: {} {}", a.id, b.id)
        );
        assert_eq!(edits.len(), 1);
        assert_eq!((edits[0].kind, edits[0].action), (Kind::Task, Action::Add));
        assert_eq!(edits[0].items, ["交 电费", "放假"]);
    }

    #[test]
    fn one_mistake_rejects_the_whole_batch() {
        for args in [
            json!({ "todos": [{ "id": "t3", "delete": true }, { "id": "gone", "done": true }] }),
            json!({ "todos": [{ "text": "x", "start": "明天" }] }),
            json!({ "todos": [{ "text": "x", "start": "2026-02-30" }] }),
            json!({ "todos": [{ "text": "x", "start": "2026-12-25T10:00", "end": "2026-12-25T09:00" }] }),
            json!({ "todos": [{ "delete": true }] }),
            json!({ "alarms": [{ "time": "25:00" }] }),
            json!({}),
            json!({ "todos": {} }),
            json!({ "todos": [{ "text": "x", "end": "2026-12-25" }] }),
            json!({ "todos": [{ "text": "x", "start": null }] }),
            json!({ "todos": [{ "text": "字".repeat(201) }] }),
            json!({ "alarms": [{ "time": "07:00", "days": [7] }] }),
            json!({ "alarms": vec![json!({ "time": "07:00" }); 101] }),
        ] {
            let mut tasks = Tasks::default();
            let mut alarms = Alarms::load(None);
            (tasks.list, alarms.list) = (base().tasks, base().alarms);
            let mut out = vec![];
            let edits = answer(
                &call("edit_planner", args),
                &mut tasks,
                &mut alarms,
                &now(),
                &mut out,
            );
            assert!(edits.is_empty());
            assert_eq!(Data::of(&tasks, &alarms), base());
            let [Command::AnswerPlanner {
                id: 7, error: true, ..
            }] = &out[..]
            else {
                panic!("{out:?}")
            };
        }
    }

    #[test]
    fn moving_the_start_keeps_the_length_and_reminds_again() {
        let mut data = base();
        data.tasks[0].end_time = Some("2026-12-24T11:30:00".into());
        data.tasks[0].notified = true;
        let args = json!({ "todos": [{ "id": "t1", "start": "2026-12-26T08:00" }] });
        edit(&mut data, &args, &now()).unwrap();
        let t = &data.tasks[0];
        assert_eq!(t.end_time.as_deref(), Some("2026-12-26T10:30:00"));
        assert!(!t.notified);
        let args = json!({ "todos": [{ "id": "t1", "start": "" }] });
        edit(&mut data, &args, &now()).unwrap();
        assert_eq!(
            (&data.tasks[0].due_time, &data.tasks[0].end_time),
            (&None, &None)
        );
    }

    #[test]
    fn groups_by_kind_and_action() {
        let (_, edits, text) = edited(json!({
            "todos": [{ "id": "t3", "done": true }, { "id": "t1", "delete": true }],
            "alarms": [{ "id": "a1", "enabled": false }]
        }));
        let got: Vec<_> = edits
            .iter()
            .map(|e| (e.kind, e.action, e.items[0].as_str()))
            .collect();
        assert_eq!(
            got,
            [
                (Kind::Task, Action::Done, "t3"),
                (Kind::Task, Action::Remove, "t1"),
                (Kind::Alarm, Action::Edit, "07:30 起床")
            ]
        );
        assert_eq!(text, "2 changed, 1 deleted.");
    }

    #[test]
    fn alarms_are_cleaned_and_sorted() {
        let (data, ..) =
            edited(json!({ "alarms": [{ "time": "6:05", "days": [3, 1, 3], "label": null }] }));
        let a = &data.alarms[0];
        assert_eq!(
            (a.time.as_str(), a.days(), a.label()),
            ("06:05", &[1, 3][..], "")
        );
    }

    #[test]
    fn times_accept_offsets_and_refuse_the_spring_gap() {
        let shanghai = now().time_zone().clone();
        let local = |s: &str| read_time(s, &shanghai).map(|(t, _)| stamp(t.datetime()));
        assert_eq!(
            local("2026-12-25T18:00Z").as_deref(),
            Some("2026-12-26T02:00:00")
        );
        assert_eq!(
            local("2026-12-25 18:00:30.5+0900").as_deref(),
            Some("2026-12-25T17:00:00")
        );
        assert_eq!(
            local("2026-12-25 18:00:30").as_deref(),
            Some("2026-12-25T18:00:00")
        );
        for bad in [
            "2026-12-25T18",
            "2026-12-25T24:00",
            "20261225T18:00",
            "2026-12-25T18:00[UTC]",
            "2026-12-25T18:00 x",
        ] {
            assert_eq!(local(bad), None, "{bad}");
        }
        let new_york = TimeZone::get("America/New_York").unwrap();
        assert!(read_time("2026-03-08T02:30", &new_york).is_none());
        assert!(read_time("2026-03-08T03:30", &new_york).is_some());
    }

    #[test]
    fn an_hour_across_the_clock_change_stays_an_hour() {
        let now = zoned("2026-03-07T12:00", "America/New_York");
        let mut data = base();
        let args = json!({ "todos": [{ "text": "x", "start": "2026-03-08T01:30" }] });
        edit(&mut data, &args, &now).unwrap();
        assert_eq!(
            data.tasks[3].end_time.as_deref(),
            Some("2026-03-08T03:30:00")
        );
    }

    #[test]
    fn undo_restores_what_was_deleted_changed_and_added() {
        let (mut data, edits, _) = edited(json!({
            "todos": [{ "id": "t1", "delete": true }, { "id": "t3", "done": true, "text": "新名" }, { "text": "加的" }],
            "alarms": [{ "id": "a1", "enabled": false }]
        }));
        for e in edits.iter().rev() {
            revert(&mut data, e);
        }
        assert_eq!(data, base());
    }

    #[test]
    fn undo_leaves_later_changes_alone() {
        let (mut data, edits, _) = edited(
            json!({ "todos": [{ "id": "t3", "done": true, "text": "新名" }, { "text": "加的" }] }),
        );
        for t in data.tasks.iter_mut().filter(|t| t.id != "t2") {
            t.text += "改";
        }
        for e in edits.iter().rev() {
            revert(&mut data, e);
        }
        assert_eq!(data.tasks.len(), 4);
        assert_eq!(
            (data.tasks[2].text.as_str(), data.tasks[2].done),
            ("新名改", false)
        );
    }

    #[test]
    fn undoing_a_move_reminds_at_the_old_time() {
        for notified in [false, true] {
            let mut data = base();
            data.tasks[0].notified = notified;
            let args = json!({ "todos": [{ "id": "t1", "start": "2026-12-23T16:00" }] });
            let (edits, _) = edit(&mut data, &args, &now()).unwrap();
            data.tasks[0].notified = true;
            revert(&mut data, &edits[0]);
            assert_eq!(data.tasks[0].notified, notified);
        }
    }

    #[test]
    fn undo_drops_a_field_that_was_absent() {
        let mut data = base();
        data.alarms[0].label = None;
        let before = data.clone();
        let args = json!({ "alarms": [{ "id": "a1", "label": "早" }] });
        let (edits, _) = edit(&mut data, &args, &now()).unwrap();
        revert(&mut data, &edits[0]);
        assert_eq!(data, before);
    }

    #[test]
    fn undoing_an_edit_that_changed_nothing_succeeds() {
        let mut data = base();
        let args = json!({ "todos": [{ "id": "t2", "done": true }] });
        let (edits, _) = edit(&mut data, &args, &now()).unwrap();
        assert!(revert(&mut data, &edits[0]));
        assert_eq!(data, base());
    }

    #[test]
    fn answer_stores_only_what_changed_and_replies_last() {
        let mut tasks = Tasks::default();
        let mut alarms = Alarms::load(None);
        let mut out = vec![];
        let add = call("edit_planner", json!({ "todos": [{ "text": "a" }] }));
        let edits = answer(&add, &mut tasks, &mut alarms, &now(), &mut out);
        let [Command::Store("tasks", _), Command::AnswerPlanner { error: false, .. }] = &out[..]
        else {
            panic!("{out:?}")
        };
        out.clear();
        answer(
            &call("read_planner", json!({})),
            &mut tasks,
            &mut alarms,
            &now(),
            &mut out,
        );
        assert_eq!(out.len(), 1);
        out.clear();
        undo(&edits, &mut tasks, &mut alarms, &mut out);
        assert_eq!(out, [Command::Store("tasks", json!([]))]);
    }
}
