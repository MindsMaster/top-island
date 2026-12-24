use gpui::prelude::*;
use gpui::{div, point, px, ScrollDelta, ScrollEvent, ScrollSource, TouchPhase};
use island_ui::widgets::rig::Rig;
use island_ui::widgets::{Fold, Glyph, List, Roll, Scroll, Swap};
use island_ui::{set_reduced, Lang, Look};

const LOOK: Look = Look {
    lang: Lang::Zh,
    light: false,
};

#[derive(Clone, Default)]
struct Bits {
    rows: Vec<u64>,
    key: i32,
    text: String,
    open: bool,
}

fn rig(bits: Bits) -> Rig<Bits> {
    Rig::new(
        LOOK,
        1.0,
        (400.0, 300.0),
        |_, _| bits,
        |bits, _, _| {
            let rows = List::new(
                "rows",
                bits.rows.clone(),
                |id| *id as usize,
                |id, _, _| div().h(px(36.0)).child(format!("第 {id} 条")),
            );
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(
                    Scroll::new("scroll")
                        .row(36.0)
                        .bar()
                        .h(px(120.0))
                        .child(rows),
                )
                .child(div().h(px(40.0)).child(Swap::new(
                    "swap",
                    bits.key,
                    bits.key,
                    |key, _, _| div().child(format!("第 {key} 页")),
                )))
                .child(
                    div()
                        .h(px(24.0))
                        .child(Roll::new("roll", bits.text.clone())),
                )
                .child(
                    Fold::new("fold", bits.open)
                        .children((0..=bits.key).map(|i| div().child(format!("折叠 {i}")))),
                )
                .child(div().child("底"))
        },
    )
    .unwrap()
}

#[test]
fn swap_only_fades_when_motion_is_reduced() {
    set_reduced(true);
    let mut r = Rig::new(
        LOOK,
        1.0,
        (100.0, 100.0),
        |_, _| 0,
        |key, _, _| {
            div()
                .size_full()
                .child(Swap::new("swap", *key, *key, |key, _, _| {
                    let color = if *key == 0 { 0xff0000 } else { 0x00ff00 };
                    div().size_full().bg(gpui::rgb(color))
                }))
        },
    )
    .unwrap();
    let seen = |r: &mut Rig<i32>| {
        let shot = r.shot().unwrap();
        assert_eq!(shot.get_pixel(1, 50), shot.get_pixel(98, 50));
        let [red, green, ..] = shot.get_pixel(1, 50).0;
        (red, green)
    };
    for (key, ends) in [(1, (0, 255)), (0, (255, 0))] {
        r.change(|k, _, _| *k = key);
        r.run(48);
        let (red, green) = seen(&mut r);
        assert!(red > 0 && green > 0, "{red} {green}");
        r.run(80);
        assert_eq!(seen(&mut r), ends);
        assert!(!r.wants_frame());
    }
    set_reduced(false);
}

#[test]
fn small_icons_have_thicker_strokes() {
    let ink = |side: f32| {
        let mut r = Rig::new(
            LOOK,
            4.0,
            (24.0, 24.0),
            |_, _| (),
            move |_, _, _| div().child(Glyph::new("icon", "close", side, gpui::white())),
        )
        .unwrap();
        let shot = r.shot().unwrap();
        let sum: u32 = shot.pixels().map(|p| u32::from(p.0[0])).sum();
        sum as f32 / 255.0 / 16.0 / side
    };
    // 线长与尺寸成正比 剩下的就是线宽
    let (small, full) = (ink(16.0) / 16.0, ink(20.0) / 20.0);
    assert!((1.12..1.2).contains(&(small / full)), "{}", small / full);
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % sides
    }
}

fn play(seed: u64) {
    let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut r = rig(Bits::default());
    let over = point(px(200.0), px(60.0));
    let mut log = Vec::new();
    for round in 0..200 {
        let (what, n) = (dice.roll(9), dice.roll(100));
        log.push((what, n));
        match what {
            0 | 1 => r.change(|b, _, _| {
                let at = n % (b.rows.len() + 1);
                b.rows.insert(at, 1000 + round);
            }),
            2 | 3 => r.change(|b, _, _| {
                if !b.rows.is_empty() {
                    b.rows.remove(n % b.rows.len());
                }
            }),
            4 => r.change(|b, _, _| {
                if !b.rows.is_empty() {
                    let by = n % b.rows.len();
                    b.rows.rotate_left(by);
                }
            }),
            5 => r.change(|b, _, _| b.key = n as i32 % 4),
            6 => r.change(|b, _, _| {
                b.text = match n % 3 {
                    0 => format!("{}:{:02}", n / 7, n % 60),
                    1 => "一句歌词".into(),
                    _ => String::new(),
                };
            }),
            7 => r.change(|b, _, _| b.open = !b.open),
            _ => {
                let lines = [-6.0, -3.0, 3.0, 6.0][n % 4];
                if n % 2 == 0 {
                    r.wheel(over, lines);
                } else {
                    r.cx.simulate_event(ScrollEvent {
                        position: over,
                        delta: ScrollDelta::Pixels(point(px(0.0), px(lines * 7.0))),
                        modifiers: Default::default(),
                        touch_phase: TouchPhase::Moved,
                        source: ScrollSource::Pointer,
                    });
                }
            }
        }
        r.run([0, 16, 16, 48, 96, 160][dice.roll(6)]);
    }
    r.wheel(over, -900.0);
    r.away();
    r.settle();
    let tail = &log[log.len() - 12..];
    let rests = (0..4).any(|_| !r.wants_frame());
    assert!(rests, "种子 {seed} 停不下来 {tail:?}");
    let bits = r.change(|b, _, _| b.clone());
    r.away();
    r.settle();
    let mut fresh = rig(bits);
    fresh.away();
    fresh.settle();
    let (a, b) = (r.shot().unwrap(), fresh.shot().unwrap());
    let off = a.pixels().zip(b.pixels()).filter(|(a, b)| a != b).count();
    if off > 0 {
        a.save(std::env::temp_dir().join("pieces-a.png")).unwrap();
        b.save(std::env::temp_dir().join("pieces-b.png")).unwrap();
    }
    assert_eq!(off, 0, "种子 {seed} 有残留 {tail:?}");
}

#[test]
fn widgets_settle_to_what_the_data_says() {
    let seeds = std::env::var("SEEDS").ok().and_then(|v| v.parse().ok());
    for seed in 1..=seeds.unwrap_or(4) {
        play(seed);
    }
}
