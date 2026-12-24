use std::fmt::Write;

use gpui::{point, px, Bounds, Pixels, Point, TestBackgroundExecutorExt};
use island_agents::hub::Phase;
use island_agents::{AgentTool, PlannerCall};
use island_core::settings::Theme;
use island_core::{AppSettings, LyricLine, LyricsData, MusicState, NotificationItem};
use island_state::message::{Clip, Update};
use island_state::{Command, Event, Mode, Page};
use island_ui::headless::{agents_sample, Desk, Stage};
use island_ui::{set_reduced, Hot, Lang, Look, WINDOW};
use serde_json::json;

const LOOK: Look = Look {
    lang: Lang::Zh,
    light: false,
};
const FAR: Point<Pixels> = point(px(4.0), px(290.0));
const FRAME: u64 = 16;

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % sides
    }

    fn within(&mut self, low: f32, high: f32) -> Pixels {
        px(low + (high - low) * self.roll(1000) as f32 / 1000.0)
    }
}

/// 转告悬停和岛外点击 与 app 的 shell.rs 一致
struct Hand {
    s: Stage,
    dice: Dice,
    at: Point<Pixels>,
    last: (bool, bool),
    held: bool,
    pulled: bool,
    full: bool,
    jumps: bool,
    pill: Bounds<Pixels>,
    id: i64,
    seed: u64,
    log: String,
}

fn stage() -> Stage {
    let settings = Default::default();
    Stage::build(Desk::Plain(0x3366aa), LOOK, 1.0, settings, |_| None).unwrap()
}

fn meets(hot: &Hot, at: Point<Pixels>) -> (bool, bool) {
    let parts = hot.interactive.as_ref();
    let inside = parts.is_none_or(|all| all.iter().any(|part| part.contains(&at)));
    (inside, hot.hover.contains(&at))
}

impl Hand {
    fn new(seed: u64, reduced: bool) -> Self {
        set_reduced(reduced);
        let mut s = stage();
        let pill = s.bounds("pill");
        Self {
            s,
            dice: Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1),
            at: FAR,
            last: (false, false),
            held: false,
            pulled: false,
            full: false,
            jumps: reduced,
            pill,
            id: 0,
            seed,
            log: String::new(),
        }
    }

    fn fail(&self, what: &str) -> ! {
        let log: Vec<_> = self.log.lines().collect();
        let tail = log[log.len().saturating_sub(40)..].join("\n");
        panic!("种子 {}：{what}\n{tail}", self.seed);
    }

    fn check(&self, ok: bool, what: impl FnOnce() -> String) {
        if !ok {
            self.fail(&what());
        }
    }

    fn shell(&mut self) {
        for _ in 0..6 {
            let hot = self.s.hot();
            let now = meets(&hot, self.at);
            if now == self.last {
                return;
            }
            self.last = now;
            let (inside, hover) = now;
            self.s
                .change(|i, window, cx| i.set_hovered(hover, window, cx));
            if !inside {
                self.s.point_to(point(px(-1.0), px(-1.0)));
            }
        }
        self.fail("悬停来回跳");
    }

    fn go(&mut self, at: Point<Pixels>) {
        let _ = writeln!(self.log, "移到 {at:?}");
        self.at = at;
        self.shell();
        if self.held {
            self.pulled = true;
            self.s.drag_to(at);
        } else if self.last.0 {
            self.s.point_to(at);
        }
        self.shell();
    }

    fn press(&mut self) {
        let _ = writeln!(self.log, "按下");
        let hot = self.s.hot();
        if self.held {
            return;
        }
        if meets(&hot, self.at).0 {
            self.held = true;
            self.s.hold(self.at);
        } else if hot.open {
            self.s.change(|i, window, cx| i.outside(window, cx));
        }
        self.shell();
    }

    fn release(&mut self) {
        if self.held {
            let _ = writeln!(self.log, "松开");
            self.held = false;
            self.pulled = true;
            self.s.release(self.at);
            self.shell();
        }
    }

    fn run(&mut self, ms: u64) {
        let _ = writeln!(self.log, "等 {ms}");
        for _ in 0..ms.div_ceil(FRAME) {
            self.s.run(FRAME);
            self.shell();
            let last = self.pill;
            let now = self.s.bounds("pill");
            self.pill = now;
            let pulled = std::mem::take(&mut self.pulled) || self.held;
            let gap = |a: Pixels, b: Pixels| f32::from(a - b).abs();
            let wide = gap(now.size.width, last.size.width);
            let tall = gap(now.size.height, last.size.height);
            let high = gap(now.top(), last.top());
            let pulled = pulled || self.jumps;
            self.check(wide < 80.0 || self.jumps, || format!("一帧宽变了 {wide}"));
            self.check(tall < 45.0 || self.jumps, || format!("一帧高变了 {tall}"));
            self.check(high < 16.0 || pulled, || format!("一帧挪了 {high}"));
            let middle = f32::from(now.center().x) - WINDOW.width / 2.0;
            self.check(middle.abs() < 1.0, || format!("偏离中线 {middle}"));
            let inside = now.left() >= px(0.0) && now.right() <= px(WINDOW.width);
            self.check(inside, || format!("超出窗口 {now:?}"));
        }
    }

    fn give(&mut self, event: Event) {
        let name = format!("{event:?}");
        let short: String = name.chars().take(60).collect();
        let _ = writeln!(self.log, "事件 {short}");
        self.s.data(|store, cx| store.receive(event, cx));
        self.shell();
    }

    fn set(&mut self, edit: impl FnOnce(&mut AppSettings)) {
        self.s.data(|store, cx| {
            store.act(cx, |model, _, out| model.change(edit, out));
        });
        self.shell();
    }

    fn song(&mut self, playing: bool) {
        let now = self.s.data(|store, cx| store.ms(cx));
        self.id += 1;
        let id = format!("s:{}", self.id);
        let named = playing || self.dice.roll(2) == 0;
        self.give(Event::Music(MusicState {
            provider: "netease".into(),
            is_playing: playing,
            track: named.then(|| format!("第 {} 首歌", self.id)),
            song_id: Some(id.clone()),
            anchor_epoch_ms: now,
            rate: 1.0,
            duration_ms: Some(200_000),
            lyrics_id: Some(id.clone()),
            ..Default::default()
        }));
        let lines = (0..40).map(|i| LyricLine {
            time_ms: i * 900,
            text: "长短不一的歌词"
                .chars()
                .cycle()
                .take(i as usize * 5 % 17 + 1)
                .collect(),
        });
        let data = LyricsData {
            lines: lines.collect(),
            duration_ms: 200_000,
        };
        self.give(Event::Lyrics(id, Some(data)));
    }

    fn agents(&mut self) {
        let now = self.s.data(|store, cx| store.ms(cx));
        let phases = [Phase::Working, Phase::Waiting, Phase::Idle];
        let mut list = vec![agents_sample::work()];
        list.extend(agents_sample::more());
        list.truncate(self.dice.roll(4));
        for one in &mut list {
            one.phase = phases[self.dice.roll(3)];
            one.step = 1 + self.dice.roll(one.stages.len());
            one.updated_at = now;
            one.active_at = now;
        }
        self.give(Event::AgentSessions(list));
    }

    fn remind(&mut self) {
        self.id += 1;
        let id = format!("t{}", self.id);
        let _ = writeln!(self.log, "待办到点");
        self.s.data(|store, cx| {
            store.act(cx, |model, now, out| {
                let mut list = model.tasks.list.clone();
                let due = now.strftime("%Y-%m-%dT%H:%M:00").to_string();
                let task = json!({ "id": id, "text": "到点的待办", "due_time": due });
                list.push(serde_json::from_value(task).unwrap());
                model.tasks.replace(list, out);
                model.tick(now, out);
            });
        });
        self.shell();
    }

    fn ring(&mut self) {
        let _ = writeln!(self.log, "响铃");
        self.s.data(|store, cx| {
            store.act(cx, |model, now, out| {
                model.alarms.set_minutes(1);
                let start = now.saturating_sub(jiff::SignedDuration::from_secs(61));
                model.alarms.start(&start);
                model.tick(now, out);
            });
        });
        self.shell();
    }

    fn event(&mut self) {
        self.id += 1;
        let id = self.id;
        match self.dice.roll(16) {
            0 => self.song(true),
            1 => self.song(false),
            2 | 3 => self.agents(),
            4 => self.remind(),
            5 => self.ring(),
            6 => self.give(Event::Clipboard(Clip::Text(format!("https://a.com/{id}")))),
            7 => {
                self.give(Event::Update(Update::Idle));
                self.give(Event::Update(Update::Ready("0.1.0".into())));
            }
            8 | 9 => self.give(Event::Notifications(vec![NotificationItem {
                id,
                arrival: id,
                app: "微信".into(),
                title: "林然".into(),
                body: "晚上还打球吗 场地订到九点"
                    .chars()
                    .take(id as usize % 14)
                    .collect(),
                ..Default::default()
            }])),
            10 => {
                let failed = Command::Activate {
                    aumid: String::new(),
                    launch: String::new(),
                    kind: String::new(),
                };
                self.give(Event::Failed(failed, String::new()));
            }
            11 => {
                self.give(Event::AgentTools(vec![]));
                self.give(Event::AgentTools(vec![AgentTool {
                    id: "codex".into(),
                    name: "Codex".into(),
                    online: true,
                }]));
            }
            12 => {
                let _ = writeln!(self.log, "倒计时");
                self.s.data(|store, cx| {
                    store.act(cx, |model, now, _| {
                        if model.alarms.countdown.is_some() {
                            model.alarms.cancel();
                        } else {
                            model.alarms.set_minutes(3);
                            model.alarms.start(now);
                        }
                    });
                });
                self.shell();
            }
            13 => {
                let peek = 2.0 + self.dice.roll(5) as f64;
                let theme = [Theme::Auto, Theme::Light, Theme::Dark][self.dice.roll(3)];
                let _ = writeln!(self.log, "设置 {peek} {theme:?}");
                self.set(|settings| {
                    settings.island.hidden_peek = peek;
                    settings.theme = theme;
                });
            }
            14 => self.give(Event::Planner(PlannerCall {
                id: id as u64,
                source: "Codex".into(),
                name: "edit_planner".into(),
                args: json!({ "todos": [{ "text": "买牛奶" }] }),
                allow: island_agents::server::Allow {
                    tasks: true,
                    alarms: true,
                },
            })),
            _ => {
                let _ = writeln!(self.log, "停铃");
                self.s.data(|store, cx| {
                    store.act(cx, |model, _, out| model.alarms.stop(out));
                });
                self.shell();
            }
        }
    }

    fn step(&mut self) {
        match self.dice.roll(28) {
            0..=3 => {
                let at = self.s.center("pill");
                self.go(at);
            }
            4 => {
                let (x, y) = (
                    self.dice.within(0.0, WINDOW.width),
                    self.dice.within(0.0, 308.0),
                );
                self.go(point(x, y));
            }
            5 => self.go(FAR),
            6 => {
                let middle = WINDOW.width / 2.0;
                let x = self.dice.within(middle - 25.0, middle + 25.0);
                self.go(point(x, px(1.0)));
            }
            7 => {
                let middle = WINDOW.width / 2.0;
                let x = self.dice.within(middle - 180.0, middle + 180.0);
                self.go(point(x, px(30.0)));
            }
            8..=10 => {
                self.press();
                if self.dice.roll(4) > 0 {
                    self.release();
                }
            }
            11 => {
                let by = point(
                    self.dice.within(-220.0, 220.0),
                    self.dice.within(-60.0, 60.0),
                );
                self.press();
                self.go(self.at + by);
            }
            12 => {
                let at = self.s.center("pill");
                self.go(at);
                self.press();
                self.go(at + point(px(3.0), px(-34.0)));
                self.release();
            }
            13 => self.release(),
            14 | 15 if self.last.0 && !self.held => {
                let by = [-9.0, -3.0, -1.0, 1.0, 3.0, 9.0][self.dice.roll(6)];
                let _ = writeln!(self.log, "滚 {by}");
                self.s.wheel(self.at, by);
                self.shell();
            }
            16 => {
                let open = self.s.hot().open;
                if open {
                    let key = ["escape", "left", "right", "tab", "enter"][self.dice.roll(5)];
                    let _ = writeln!(self.log, "按键 {key}");
                    self.s.keys(key);
                    self.shell();
                }
            }
            17 => {
                let on = self.dice.roll(2) == 0;
                let _ = writeln!(self.log, "全屏 {on}");
                self.full = on;
                self.s
                    .change(|i, window, cx| i.set_fullscreen(on, window, cx));
                self.shell();
            }
            18 if self.dice.roll(3) == 0 => {
                let _ = writeln!(self.log, "叫出");
                self.s.change(|i, window, cx| i.reveal(window, cx));
                self.shell();
            }
            19 | 20 => {
                let at = self.s.center("pill");
                self.go(at);
                let wait = self.dice.roll(25) as u64 * FRAME;
                self.run(wait);
                self.press();
                self.release();
            }
            _ => self.event(),
        }
        let wait = [0, 0, 16, 32, 64, 96, 128, 192, 320, 640][self.dice.roll(10)];
        self.run(wait);
    }

    fn rest(&mut self) {
        self.release();
        self.run(2000);
        // 可能刚好有一条到时收走
        for _ in 0..200 {
            if self.s.island(|i| i.moving()) {
                self.run(FRAME);
            }
        }
        let (mode, hidden, moving) = self.s.island(|i| (i.mode(), i.hidden(), i.moving()));
        let playing = self.s.data(|store, _| store.model.music.playing);
        self.check(!moving || playing, || "还在动".into());
        if moving {
            // 歌词刚好换句
            return;
        }
        let hot = self.s.hot();
        let pill = self.s.bounds("pill");
        let ringing = self.s.data(|store, _| store.model.alarms.ringing.is_some());
        self.check(hot.open == (mode == Mode::Large), || {
            "展开与热区不符".into()
        });
        if hidden {
            self.check(pill.bottom() <= px(0.0), || {
                format!("藏起后还露着 {pill:?}")
            });
            self.check(hot.interactive == Some(vec![]), || "藏起后仍可点".into());
        } else if ringing {
            self.check(hot.interactive.is_none(), || "响铃时应整窗可点".into());
            self.check(pill.top() == px(10.0), || format!("响铃没露出 {pill:?}"));
        } else {
            let mut want = vec![pill];
            if mode == Mode::Large {
                want.insert(0, self.s.bounds("dock"));
            }
            let got = hot.interactive.clone().unwrap_or_default();
            let near = got.len() == want.len()
                && got.iter().zip(&want).all(|(a, b)| {
                    let gap = [
                        a.left() - b.left(),
                        a.right() - b.right(),
                        a.top() - b.top(),
                    ];
                    gap.iter().all(|v| f32::from(*v).abs() <= 1.0)
                });
            self.check(near, || format!("热区 {got:?} 外形 {want:?}"));
        }
        let quick = mode == Mode::Quick;
        self.check(!quick || self.last.1, || "鼠标不在却停在悬停".into());
        if self.full && mode == Mode::Still && !self.last.1 && !ringing {
            self.check(hidden, || "全屏时没有藏回去".into());
        }
        // 歌词和流光本来就在动
        let busy = self.s.data(|store, _| {
            let working = |s: &island_agents::AgentSession| s.phase == Phase::Working;
            store.model.music.playing || store.model.agents.sessions.iter().any(working)
        });
        if !busy && !quick {
            // 扫光一圈 1.5 秒 可能刚开始
            let rests = (0..3).any(|_| {
                self.run(640);
                !self.restless()
            });
            self.check(rests, || format!("停稳后还在要帧 {mode:?}"));
        }
    }

    fn restless(&mut self) -> bool {
        (0..5).all(|_| {
            let more = self.s.wants_frame();
            self.shell();
            more
        })
    }

    fn clean(&mut self) {
        let _ = writeln!(self.log, "收拾");
        self.release();
        self.go(FAR);
        self.s.change(|i, window, cx| i.outside(window, cx));
        self.s
            .change(|i, window, cx| i.set_fullscreen(false, window, cx));
        self.s.change(|i, window, cx| i.reveal(window, cx));
        self.give(Event::AgentSessions(vec![]));
        self.give(Event::Music(MusicState::default()));
        self.give(Event::Update(Update::Idle));
        self.set(|settings| *settings = AppSettings::default());
        self.s.data(|store, cx| {
            store.act(cx, |model, _, out| {
                model.alarms.stop(out);
                model.alarms.cancel();
                model.tasks.replace(vec![], out);
                model.notices.close_popup();
                model.notices.clear(out);
                model.notices.unseen = false;
                model.dismiss();
            });
        });
        self.run(70_000);
        let restless = self.restless();
        self.check(!restless, || "收拾干净后还在要帧".into());

        // 比的途中不能跨分钟
        let now = self.s.data(|store, cx| store.ms(cx));
        let pass = 61_000 - now.rem_euclid(60_000) as u64;
        let skip = |s: &mut Stage, ms: u64| {
            let ms = std::time::Duration::from_millis(ms);
            s.cx.background_executor().advance_clock(ms);
            s.run(64);
        };
        skip(&mut self.s, pass);
        let mut fresh = stage();
        let now = self.s.data(|store, cx| store.ms(cx));
        let start = fresh.data(|store, cx| store.ms(cx));
        skip(&mut fresh, (now - start) as u64 - 64);
        for (name, step) in [
            ("收起", None),
            ("悬停", Some(point(px(WINDOW.width / 2.0), px(30.0)))),
            ("移开", Some(FAR)),
        ] {
            if let Some(at) = step {
                self.go(at);
                self.run(1200);
                fresh.point_to(at);
                fresh.settle();
            }
            self.same(&mut fresh, name);
        }
        for page in [Page::Weather, Page::Music, Page::Agents, Page::Calendar] {
            self.s.open(page);
            fresh.open(page);
            self.same(&mut fresh, "展开");
        }
    }

    fn same(&mut self, fresh: &mut Stage, name: &str) {
        let (a, b) = (self.s.shot().unwrap(), fresh.shot().unwrap());
        let off = a.pixels().zip(b.pixels()).filter(|(a, b)| a != b).count();
        if off > 0 {
            let dir = std::env::temp_dir();
            let _ = a.save(dir.join(format!("stress-{}-{name}-a.png", self.seed)));
            let _ = b.save(dir.join(format!("stress-{}-{name}-b.png", self.seed)));
        }
        self.check(off == 0, || format!("{name}时与新开的差 {off} 个像素"));
    }
}

fn play(seed: u64, steps: usize, reduced: bool) {
    let mut hand = Hand::new(seed, reduced);
    for i in 1..=steps {
        hand.step();
        if i % 12 == 0 {
            hand.rest();
        }
    }
    hand.clean();
}

fn env(name: &str, or: u64) -> u64 {
    let value = std::env::var(name).ok();
    value.and_then(|v| v.parse().ok()).unwrap_or(or)
}

/// SEEDS 与 STEPS 可加大
#[test]
fn any_order_of_things_leaves_no_trace() {
    let from = env("SEED", 1);
    for seed in from..from + env("SEEDS", 2) {
        play(seed, env("STEPS", 150) as usize, false);
    }
}

#[test]
fn same_without_animation() {
    let from = env("SEED", 1);
    for seed in from..from + env("SEEDS", 2) {
        play(seed, env("STEPS", 150) as usize, true);
    }
}
