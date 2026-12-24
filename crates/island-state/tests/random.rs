//! 环境变量 SEEDS=起-止 STEPS=步数 可加量
use std::collections::HashMap;
use std::sync::Arc;

use island_agents::hub::{Count, Phase};
use island_agents::{server::Allow, AgentSession, AgentTool, PlannerCall};
use island_core::settings::{AppSettings, LangPref};
use island_core::*;
use island_state::message::*;
use island_state::model::View;
use island_state::tasks::Month;
use island_state::{alarm::Alarms, clipboard::Clipboard, notices::Notices, tasks::Tasks, *};
use jiff::{civil, tz::TimeZone, Timestamp, ZonedDateTime};
use serde_json::{json, Value};
use std::time::Duration;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn n(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn i(&mut self, a: i64, b: i64) -> i64 {
        a + self.n((b - a) as u64) as i64
    }
    fn yes(&mut self, pct: u64) -> bool {
        self.n(100) < pct
    }
    fn of<T: Clone>(&mut self, l: &[T]) -> T {
        l[self.n(l.len() as u64) as usize].clone()
    }
}

const NASTY: &[&str] = &[
    "",
    " ",
    "👨‍👩‍👧‍👦🏳️‍🌈",
    "é́́́",
    "\u{202e}abc",
    "https://例子.中国/😀",
    "看 https://a.b/c, 好",
    "a@b.co",
    "138-1234-5678",
    "2026-02-30T25:61",
    "2026-12-23",
    "２０２６",
    "T",
    "\0\u{7f}",
    "[图片]",
    "C:\\😀\\报告.PDF",
    "9999-12-31T23:59",
    "-009999-01-01T00:00",
    "0000-00-00",
    "24:00",
    "7:30",
    "\u{3000}１３８",
    "https://",
    "{",
    "[]",
    "\r\n\r\n",
    "0001-01-01T00:00:00Z",
    "2026-03-08T02:30",
    "2026-12-23😀T10:00",
];

fn word(r: &mut Rng) -> String {
    match r.n(10) {
        0..=5 => format!("w{}", r.n(9)),
        6 => "长😀".repeat(r.n(200) as usize),
        _ => r.of(NASTY).to_string(),
    }
}
fn junk(r: &mut Rng) -> Value {
    match r.n(9) {
        0 => Value::Null,
        1 => json!(true),
        2 => json!(r.next() as i64),
        3 => json!(-1.5e300),
        4 => json!([]),
        5 => json!({ "a": 1 }),
        _ => json!(word(r)),
    }
}
fn stamp(r: &mut Rng, now: &ZonedDateTime) -> String {
    let at = now.saturating_add(jiff::SignedDuration::from_secs(r.i(-7200, 7200)));
    match r.n(6) {
        0 => at.timestamp().to_string(),
        1 => at.date().to_string(),
        2 => word(r),
        _ => at.strftime("%Y-%m-%dT%H:%M:00").to_string(),
    }
}

fn weather(r: &mut Rng, now: i64) -> WeatherReply {
    let at = |ms: i64| {
        Timestamp::from_millisecond(ms)
            .unwrap()
            .to_zoned_datetime(TimeZone::get("Asia/Shanghai").unwrap())
            .strftime("%Y-%m-%dT%H:%M:%S%:z")
            .to_string()
    };
    let data = match r.n(5) {
        0 => WeatherData::Failed,
        1 => WeatherData::Basic(
            json!({ "current": { "temperature_2m": 3.5, "weather_code": r.i(-5, 120), "is_day": r.n(2) }, "daily": { "temperature_2m_max": [junk(r)], "temperature_2m_min": [1.2] } }),
        ),
        2 => WeatherData::Msn(json!({ "responses": [{ "weather": [junk(r)] }] })),
        _ => WeatherData::Msn(json!({ "responses": [{ "weather": [{
            "current": { "symbol": r.of(&["d000", "n430", "x", "é00", "d9"]), "temp": 3.4, "cap": word(r), "uv": junk(r), "aqi": junk(r), "vis": junk(r), "windSpd": junk(r) },
            "nowcasting": { "summary": word(r), "shortSummary": word(r), "precipitation": [0, r.n(2), junk(r)], "minutesBetweenHorrizons": 5 },
            "forecast": { "days": (0..r.n(8) as i64).map(|d| json!({
                "hourly": (0..24).map(|h| json!({ "valid": at(now + (d * 24 + h) * 3_600_000), "temp": r.i(-30, 40), "symbol": "d210", "precip": 30 })).collect::<Vec<_>>(),
                "daily": { "valid": if r.yes(10) { word(r) } else { at(now + d * 86_400_000) }, "symbol": "d210", "tempHi": r.i(-30, 40), "tempLo": -3 },
                "almanac": { "sunrise": word(r), "sunset": at(now) }
            })).collect::<Vec<_>>() }
        }] }] })),
    };
    WeatherReply {
        located: word(r),
        city: word(r),
        data,
    }
}

fn event(r: &mut Rng, m: &Model, now: &ZonedDateTime) -> Event {
    let ms = now.timestamp().as_millisecond();
    match r.n(17) {
        0..=2 => Event::Music(MusicState {
            track: r.yes(80).then(|| format!("歌{}", r.n(3))),
            is_playing: r.yes(70),
            song_id: r.yes(50).then(|| format!("s{}", r.n(3))),
            position_ms: r.i(-1000, 200_000),
            anchor_epoch_ms: if r.yes(20) {
                0
            } else {
                ms + r.i(-60_000, 2_000)
            },
            rate: r.of(&[1.0, 0.0, 1.3, 0.5, 2.0]),
            duration_ms: r.of(&[None, Some(0), Some(180_000)]),
            lyrics_id: r.yes(60).then(|| format!("l{}", r.n(3))),
            artwork_hash: r.yes(60).then(|| format!("c{}", r.n(3))),
            seek_supported: true,
            ..Default::default()
        }),
        3 => Event::Lyrics(
            format!("l{}", r.n(3)),
            r.yes(80).then(|| LyricsData {
                lines: {
                    let sorted = r.yes(70);
                    let mut v: Vec<_> = (0..r.n(60))
                        .map(|_| LyricLine {
                            time_ms: r.i(-500, 200_000),
                            text: word(r),
                        })
                        .collect();
                    if sorted {
                        v.sort_by_key(|l| l.time_ms)
                    }
                    v
                },
            }),
        ),
        4 => Event::Image(
            r.of(&["c0", "c1", "i1", "i2"]).into(),
            r.yes(70).then(|| Arc::from([1u8])),
        ),
        5 | 6 => Event::Notifications(
            (0..r.n(4))
                .map(|_| NotificationItem {
                    id: r.i(0, 500),
                    app: word(r),
                    title: word(r),
                    body: word(r),
                    image: format!("i{}", r.n(4)),
                    icon: word(r),
                    arrival: ms - r.i(0, 90_000),
                    ..Default::default()
                })
                .collect(),
        ),
        7 => Event::Clipboard(match r.n(5) {
            0 => Clip::Image,
            1 => Clip::Files((0..r.n(5)).map(|_| word(r)).collect()),
            _ => Clip::Text(word(r)),
        }),
        8 | 9 => Event::AgentSessions(
            (0..r.n(4))
                .map(|id| AgentSession {
                    id,
                    source: r.of(&["Codex", "Claude"]).into(),
                    project: word(r),
                    phase: r.of(&[Phase::Idle, Phase::Working, Phase::Working, Phase::Waiting]),
                    detail: word(r),
                    ask: r.of(&["", "plan", "question"]).into(),
                    muted: r.yes(15),
                    stages: (0..r.n(6)).map(|_| word(r)).collect(),
                    step: r.n(9) as usize,
                    count: r.yes(40).then(|| Count {
                        done: r.next() as u32,
                        total: r.next() as u32 % 9,
                        unit: word(r),
                    }),
                    updated_at: ms - r.i(0, 1000),
                    active_at: ms - r.i(0, 40 * 60_000),
                    turn_at: ms - r.i(0, 3),
                    ..Default::default()
                })
                .collect(),
        ),
        10 => Event::AgentTools(
            (0..r.n(3))
                .map(|i| AgentTool {
                    id: format!("t{i}"),
                    name: word(r),
                    online: true,
                })
                .collect(),
        ),
        11..=13 => {
            let id = |r: &mut Rng, ids: Vec<String>| {
                if ids.is_empty() || r.yes(40) {
                    Value::Null
                } else {
                    json!(r.of(&ids))
                }
            };
            let t: Vec<_> = m.tasks.list.iter().map(|t| t.id.clone()).collect();
            let a: Vec<_> = m.alarms.list.iter().map(|t| t.id.clone()).collect();
            let hm = now
                .saturating_add(jiff::SignedDuration::from_secs(r.i(0, 300)))
                .strftime("%H:%M")
                .to_string();
            let mut todo = json!({ "id": id(r, t), "text": word(r), "start": stamp(r, now) });
            if r.yes(20) {
                todo["delete"] = json!(true)
            }
            if r.yes(20) {
                todo["done"] = json!(r.yes(50))
            }
            if r.yes(20) {
                todo["end"] = json!(stamp(r, now))
            }
            if r.yes(10) {
                todo[r.of(&["text", "start", "end", "id"])] = junk(r)
            }
            let mut alarm =
                json!({ "id": id(r, a), "time": hm, "label": word(r), "days": [r.n(9)] });
            if r.yes(20) {
                alarm["delete"] = json!(true)
            }
            if r.yes(50) {
                alarm["days"] = json!([])
            }
            Event::Planner(PlannerCall {
                id: 1,
                source: r.of(&["Codex", "Claude"]).into(),
                name: r
                    .of(&["edit_planner", "edit_planner", "read_planner"])
                    .into(),
                args: match r.n(4) {
                    0 => json!({ "todos": [todo] }),
                    1 => json!({ "alarms": [alarm] }),
                    2 => json!({ "from": stamp(r, now), "to": junk(r), "done": true }),
                    _ => json!({ "todos": [todo], "alarms": [alarm] }),
                },
                allow: Allow {
                    tasks: true,
                    alarms: true,
                },
            })
        }
        14 => Event::Weather(weather(r, ms)),
        15 => Event::Update(r.of(&[
            Update::Idle,
            Update::Checking,
            Update::Ready("1".into()),
            Update::Latest,
        ])),
        _ => Event::Failed(
            Command::Activate {
                aumid: "".into(),
                launch: "".into(),
                kind: "".into(),
            },
            "x".into(),
        ),
    }
}

fn act(r: &mut Rng, m: &mut Model, now: &Now, out: &mut Vec<Command>) {
    let (ms, mono) = (now.ms(), now.mono);
    let pick = |r: &mut Rng, n: usize| (n > 0).then(|| r.n(n as u64) as usize);
    match r.n(24) {
        0..=3 => {
            m.view = View {
                mode: r.of(&[Mode::Still, Mode::Quick, Mode::Large]),
                hidden: r.yes(25),
                hovered: r.yes(25),
                page: r.of(&Page::ALL),
            }
        }
        4 => {
            m.alarms.set_minutes(r.n(5) as u32);
            m.alarms.start(mono)
        }
        5 => m.alarms.pause(mono),
        6 => m.alarms.cancel(),
        7 => m.alarms.snooze(mono, out),
        8 => m.alarms.stop(out),
        9 => {
            let t = now
                .wall
                .saturating_add(jiff::SignedDuration::from_secs(r.i(0, 600)));
            let l = word(r);
            m.alarms.put(
                None,
                t.time(),
                &l,
                if r.yes(50) {
                    vec![]
                } else {
                    vec![r.n(7) as u8]
                },
                &now.wall,
                out,
            )
        }
        10 => {
            if let Some(i) = pick(r, m.alarms.list.len()) {
                let id = m.alarms.list[i].id.clone();
                if r.yes(50) {
                    m.alarms.toggle(&id, out)
                } else {
                    m.alarms.remove(&id, out)
                }
            }
        }
        11 | 12 => {
            let due = now
                .wall
                .saturating_add(jiff::SignedDuration::from_secs(r.i(-4000, 900)))
                .datetime();
            let l = word(r);
            let d = r.yes(80).then_some(due);
            m.tasks.add(&l, d, r.yes(20), &now.wall, out)
        }
        13 => {
            if let Some(i) = pick(r, m.tasks.list.len()) {
                let id = m.tasks.list[i].id.clone();
                if r.yes(50) {
                    m.tasks.toggle(&id, out)
                } else {
                    m.tasks.remove(&id, out)
                }
            }
        }
        14 => {
            if let Some(id) = m.tasks.reminder().map(|t| t.id.clone()) {
                m.tasks.toggle(&id, out)
            }
        }
        15 => m.music.toggle(now, out),
        16 => {
            m.music.scrub(r.i(-5, 300_000));
            if r.yes(80) {
                m.music.seek(r.i(-5, 300_000), now, out)
            }
        }
        17 => m.music.drop_scrub(),
        18 => {
            m.view.hovered = r.yes(30);
        }
        19 => m.notices.open_popup(out),
        20 => {
            let Model {
                agents,
                tasks,
                alarms,
                ..
            } = m;
            agents.undo(tasks, alarms, mono, out)
        }
        21 => {
            if let Some(i) = pick(r, m.clipboard.history.len()) {
                let id = m.clipboard.history[i].id.clone();
                match r.n(3) {
                    0 => m.clipboard.toggle_pin(&id, out),
                    1 => m.clipboard.copy(&id, ms, out),
                    _ => m.clipboard.remove(&id, out),
                }
            }
        }
        22 => m.change(
            |s| {
                s.lang = LangPref::EnUs;
                s.notifications.popup = true;
                s.weather.auto = !s.weather.auto
            },
            out,
        ),
        _ => m.dismiss(),
    }
    m.settle(now, out);
}

fn reload(out: &[Command]) {
    for c in out {
        match c {
            Command::Store(key, v) => {
                let v: Value = serde_json::from_str(&v.to_string()).unwrap();
                let mut again = vec![];
                match *key {
                    "tasks" => {
                        let mut t = Tasks::load(Some(&v), None);
                        t.remove("无", &mut again)
                    }
                    "alarmData" => Alarms::load(Some(&v)).remove("无", &mut again),
                    "notificationHistory" => Notices::load(Some(&v)).remove("无", &mut again),
                    "clipboardHistory" => {
                        assert!(v.as_array().unwrap().len() <= 100);
                        let mut c = Clipboard::load(Some(&v), None);
                        c.remove("无", &mut again);
                        if v == json!([]) {
                            continue;
                        }
                    }
                    _ => continue,
                }
                let Command::Store(_, w) = &again[0] else {
                    panic!()
                };
                assert_eq!(&v, w, "{key} 读回不一致");
            }
            Command::SaveSettings(s) => assert_eq!(
                **s,
                AppSettings::from_value(serde_json::to_value(s).unwrap())
            ),
            _ => {}
        }
    }
}

/// 顺带碰一遍全部只读接口
fn seen(m: &Model, at: &Now) -> String {
    let (now, ms, mono) = (&at.wall, at.ms(), at.mono);
    let owner = m.owner(ms);
    for p in Page::ALL {
        m.running(p, ms);
        m.page_tone(p, ms, now.hour());
    }
    m.companions(owner, ms);
    m.tone(ms, now.hour());
    m.nudge(ms);
    m.weather.hint();
    m.weather.desc();
    for t in &m.tasks.list {
        t.when(now.date(), Lang::Zh);
        t.clock();
    }
    let mut month = Month::new(now.date());
    month.shift(-1, ms % 2 == 0, now.date());
    month.cells(&m.tasks.list, now.date());
    month.days(&m.tasks, now.date());
    for c in m.clipboard.listed() {
        c.open();
        c.openable();
    }
    for s in m.agents.ordered() {
        agents::progress(s);
        agents::focus(s, Lang::Zh);
        m.agents.asking(s, Lang::En);
        agents::counter(s);
        agents::amount(s);
        m.agents.spent(s, at.awake);
    }
    for n in &m.notices.items {
        notices::ago(n.item.arrival, now);
        n.letter();
    }
    let capsule = match m.agents.capsule(false, ms) {
        Some(agents::Capsule::Session(s)) => format!("s{}", s.id),
        Some(agents::Capsule::Edit(c)) => format!("e{:?}", c.items),
        Some(agents::Capsule::Linked(n)) => n.into(),
        None => String::new(),
    };
    format!("{owner:?} {:?} ring={:?} cd={} due={:?} popup={:?} agent={capsule} play={} loaded={} line={:?} due={}",
        m.alert(), m.alarms.ringing, m.alarms.digits(mono), m.tasks.reminder().map(|t| &t.id), m.notices.popup.as_ref().map(|n| &n.key), m.music.playing, m.music.loaded, m.music.line(ms), m.weather.next() - mono)
}

fn zone(ms: i64, tz: &TimeZone) -> Now {
    let at = Timestamp::from_millisecond(ms).unwrap();
    Now {
        wall: at.to_zoned_datetime(tz.clone()),
        mono: Mono(ms),
        awake: Duration::from_millis(ms as u64),
    }
}

fn run(seed: u64, steps: usize) {
    let mut r = Rng(seed);
    let tz = TimeZone::get(r.of(&[
        "Asia/Shanghai",
        "America/New_York",
        "Australia/Lord_Howe",
        "America/Sao_Paulo",
    ]))
    .unwrap();
    // 跨年 夏令时前后 闹钟前
    let start: civil::DateTime = r
        .of(&[
            "2026-12-31T23:50:00",
            "2026-03-08T01:50:00",
            "2026-11-01T01:30:00",
            "2026-12-23T08:55:30",
            "2026-04-05T01:40:00",
        ])
        .parse()
        .unwrap();
    let mut now = tz
        .to_zoned_datetime(start)
        .unwrap()
        .timestamp()
        .as_millisecond();
    let raw = |r: &mut Rng| if r.yes(30) { junk(r) } else { Value::Null };
    let mut saved: HashMap<&str, Value> = HashMap::new();
    for k in [
        "tasks",
        "alarmData",
        "notificationHistory",
        "clipboardHistory",
        "clipboardPinned",
    ] {
        saved.insert(k, raw(&mut r));
    }
    if r.yes(50) {
        saved.insert("tasks", json!((0..r.n(9)).map(|i| json!({ "id": format!("t{i}"), "text": word(&mut r), "due_time": stamp(&mut r, &zone(now, &tz).wall), "end_time": if r.yes(50) { json!(stamp(&mut r, &zone(now, &tz).wall)) } else { Value::Null }, "all_day": r.yes(20), "notified": r.yes(20) })).collect::<Vec<_>>()));
        saved.insert("alarmData", json!({ "alarms": (0..5).map(|i| json!({ "id": format!("a{i}"), "time": word(&mut r), "enabled": true, "days": junk(&mut r) })).collect::<Vec<_>>(), "sound": junk(&mut r) }));
    }
    let load = || {
        let mut out = vec![];
        Model::load(
            AppSettings::default(),
            |k| saved.get(k).cloned(),
            Lang::Zh,
            Mono(now),
            &mut out,
        )
    };
    let (mut a, mut b) = (load(), load());
    let mut out = vec![];
    a.tick(&zone(now, &tz), &mut out);
    b.tick(&zone(now, &tz), &mut out);
    let (mut ticks, began) = (0u64, now);
    for step in 0..steps {
        let gap = match r.n(20) {
            0 => r.i(60_000, 4_000_000),
            1..=6 => r.i(1_000, 20_000),
            _ => r.i(2, 1_500),
        };
        let end = now + gap;
        // b 密集走 a 只按 next 醒
        let mut wake = now + a.wait(&zone(now, &tz));
        let mut rapid = 0;
        while wake <= end {
            assert!(wake > now, "seed {seed} step {step} next 不往前");
            rapid = if wake - now <= 1 { rapid + 1 } else { 0 };
            assert!(
                rapid < 20,
                "seed {seed} step {step} 忙循环 {}",
                seen(&a, &zone(now, &tz))
            );
            now = wake;
            let z = zone(now, &tz);
            out.clear();
            a.tick(&z, &mut out);
            reload(&out);
            b.tick(&z, &mut vec![]);
            ticks += 1;
            wake = now + a.wait(&z);
            let before = zone((wake - 1).min(end), &tz);
            let mid = zone(now + (wake - 1 - now).min(end - now) / 2, &tz);
            b.tick(&mid, &mut vec![]);
            b.tick(&before, &mut vec![]);
            assert_eq!(
                seen(&a, &before),
                seen(&b, &before),
                "seed {seed} step {step} 漏醒 {now} -> {wake}"
            );
        }
        now = end;
        let z = zone(now, &tz);
        b.tick(&z, &mut vec![]);
        out.clear();
        let s = r.next();
        let mut outb = vec![];
        if r.yes(55) {
            let e = event(&mut Rng(s), &a, &z.wall);
            a.receive(e.clone(), &z, &mut out);
            b.receive(e, &z, &mut outb);
        } else {
            act(&mut Rng(s), &mut a, &z, &mut out);
            act(&mut Rng(s), &mut b, &z, &mut outb);
        }
        reload(&out);
        assert_eq!(seen(&a, &z), seen(&b, &z), "seed {seed} step {step}");
        assert!(a.wait(&z) > 0);
        assert!(a.notices.items.len() <= 100 && a.clipboard.history.len() <= 100);
    }
    let secs = (now - began) as f64 / 1000.0;
    assert!(
        (ticks as f64) < secs * 6.0 + 100.0,
        "seed {seed} 醒得太勤 {ticks} 次 {secs} 秒"
    );
}

#[test]
fn random_events_and_time() {
    let get = |k: &str, d: &str| std::env::var(k).unwrap_or(d.into());
    let seeds = get("SEEDS", "0-8");
    let (from, to) = seeds.split_once('-').unwrap();
    let steps = get("STEPS", "400").parse().unwrap();
    for seed in from.parse::<u64>().unwrap()..to.parse().unwrap() {
        run(seed, steps);
    }
}
