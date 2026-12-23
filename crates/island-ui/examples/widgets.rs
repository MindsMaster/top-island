use std::path::PathBuf;

use gpui::prelude::*;
use gpui::{div, px, Context, Div, Entity, Window};
use island_ui::widgets::rig::Rig;
use island_ui::widgets::*;
use island_ui::{strings as s, Lang, Look};

struct Gallery {
    empty: Entity<TextInput>,
    long: Entity<TextInput>,
    city: Entity<TextInput>,
    on: bool,
    seg: usize,
    tab: usize,
    pick: usize,
    size: i32,
    at: f32,
    minutes: u32,
    time: (u32, u32),
    open: bool,
    count: u32,
    rows: Vec<(u64, &'static str)>,
}

const LONG: &str = "整理照片备份到移动硬盘 顺便把去年的重复照片删掉 再列一份清单";

impl Gallery {
    fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = |text: &str, cx: &mut Context<Self>| {
            let text = text.to_string();
            cx.new(|cx| {
                let mut input = TextInput::new(cx).hint(s::tasks_new_placeholder);
                input.set_text(text, cx);
                input
            })
        };
        Self {
            empty: input("", cx),
            long: input(LONG, cx),
            city: input("吉林 Jilin", cx),
            on: true,
            seg: 1,
            tab: 0,
            pick: 1,
            size: 100,
            at: 72.0,
            minutes: 25,
            time: (7, 30),
            open: true,
            count: 9,
            rows: (1..=9)
                .map(|i| (i, ["把周报发给小何", "续费域名", LONG][i as usize % 3]))
                .collect(),
        }
    }

    fn draw(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Div {
        let look = *cx.global::<Look>();
        let (lang, c) = (look.lang, look.palette());
        let line = || div().flex().items_center().gap(px(12.0)).min_h(px(40.0));
        let left = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(540.0))
            .child(
                line()
                    .child(
                        Button::new("plain", s::alarm_cancel(lang))
                            .on_click(cx.listener(|this, _, _, _| this.count += 1)),
                    )
                    .child(
                        Button::new("solid", s::alarm_save(lang))
                            .solid()
                            .on_click(|_, _, _| {}),
                    )
                    .child(
                        Button::new("off", s::alarm_save(lang))
                            .solid()
                            .disabled(true),
                    )
                    .child(
                        Button::new("small", s::diag_log_reveal(lang))
                            .small()
                            .on_click(|_, _, _| {}),
                    )
                    .child(
                        Button::new("small-danger", s::settings_reset_btn(lang))
                            .small()
                            .danger()
                            .on_click(|_, _, _| {}),
                    )
                    .child(
                        Button::new("small-solid", s::update_restart(lang))
                            .small()
                            .solid()
                            .on_click(|_, _, _| {}),
                    )
                    .child(
                        Button::new("small-off", s::settings_check_update(lang))
                            .small()
                            .disabled(true),
                    ),
            )
            .child(
                line()
                    .child(
                        IconButton::new("close", "close", s::clipboard_delete(lang))
                            .size(32.0, 16.0)
                            .danger()
                            .on_click(|_, _, _| {}),
                    )
                    .child(
                        IconButton::new("search", "search", s::clipboard_search(lang))
                            .on_click(|_, _, _| {}),
                    )
                    .child(
                        IconButton::new(
                            "play",
                            if self.on { "play-on" } else { "pause-on" },
                            s::music_play(lang),
                        )
                        .round(cx)
                        .fill(c.ink_1, c.ink_1)
                        .ink(c.surface)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.on = !this.on;
                            cx.notify();
                        })),
                    )
                    .child(
                        IconButton::new("stop", "close", s::alarm_cancel(lang))
                            .round(cx)
                            .on_click(|_, _, _| {}),
                    )
                    .child(
                        IconButton::new("icon-off", "plus", s::alarm_add(lang))
                            .round(cx)
                            .disabled(true),
                    )
                    .child(
                        TextButton::new("more", s::weather_more(lang))
                            .open(self.open)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open = !this.open;
                                cx.notify();
                            })),
                    )
                    .child(
                        Tick::new("tick", s::task_complete(lang), self.on).on_change(cx.listener(
                            |this, on, _, cx| {
                                this.on = *on;
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        Tick::new("tick-off", s::task_complete(lang), !self.on)
                            .on_change(|_, _, _| {}),
                    )
                    .child(div().flex().gap(px(2.0)).children((0..7).map(|i| {
                        Chip::new(("day", i as u32), s::weekdays(lang)[i], (1..6).contains(&i))
                            .on_change(|_, _, _| {})
                    }))),
            )
            .child(
                line()
                    .child(
                        Switch::new("switch", s::settings_auto_launch(lang), self.on).on_change(
                            cx.listener(|this, on, _, cx| {
                                this.on = *on;
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        Switch::new("switch-2", s::settings_auto_launch(lang), !self.on)
                            .on_change(|_, _, _| {}),
                    )
                    .child(
                        Switch::new("switch-off", s::settings_auto_launch(lang), true)
                            .disabled(true),
                    )
                    .child(
                        Segmented::new(
                            "seg",
                            [
                                s::access_off(lang),
                                s::access_read(lang),
                                s::access_write(lang),
                            ],
                            self.seg,
                        )
                        .on_change(cx.listener(|this, at, _, cx| {
                            this.seg = *at;
                            cx.notify();
                        })),
                    )
                    .child(
                        Tabs::new(
                            "tabs",
                            [s::calendar_week(lang), s::calendar_month(lang)],
                            self.tab,
                        )
                        .on_change(cx.listener(|this, at, _, cx| {
                            this.tab = *at;
                            cx.notify();
                        })),
                    ),
            )
            .child(
                line()
                    .child(
                        Stepper::new("size", self.size, 50..=150)
                            .step(5)
                            .unit("%")
                            .on_change(cx.listener(|this, size, _, cx| {
                                this.size = *size;
                                cx.notify();
                            })),
                    )
                    .child(
                        Stepper::new("size-max", 150, 50..=150)
                            .unit("%")
                            .on_change(|_, _, _| {}),
                    )
                    .child(
                        Select::new(
                            "select",
                            [
                                s::settings_auto(lang),
                                s::settings_theme_dark(lang),
                                s::settings_theme_light(lang),
                                "DELL U2723QE 显示器 2560 × 1440",
                                "a",
                                "b",
                                "c",
                                "d",
                                "e",
                            ],
                            self.pick,
                        )
                        .on_change(cx.listener(|this, at, _, cx| {
                            this.pick = *at;
                            cx.notify();
                        })),
                    ),
            )
            .child(
                line()
                    .child(
                        Slider::new("scrub", self.at, 0.0..=225.0).on_change(cx.listener(
                            |this, at, _, cx| {
                                this.at = *at;
                                cx.notify();
                            },
                        )),
                    )
                    .child(Slider::new("scrub-read", 0.4, 0.0..=1.0)),
            )
            .child(
                div()
                    .w(px(192.0))
                    .child(
                        Ruler::new("ruler", self.minutes, 720).on_change(cx.listener(
                            |this, minutes, _, cx| {
                                this.minutes = *minutes;
                                cx.notify();
                            },
                        )),
                    ),
            )
            .child(
                line()
                    .h(px(64.0))
                    .child(
                        div()
                            .text_size(px(48.0))
                            .line_height(px(48.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(TimeInput::new("time", self.time.0, self.time.1).on_change(
                                cx.listener(|this, time, _, cx| {
                                    this.time = *time;
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(48.0))
                            .line_height(px(48.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(Roll::new(
                                "roll",
                                format!("{}:{:02}", self.count, self.count * 7 % 60),
                            )),
                    ),
            )
            .child(
                line()
                    .child(badge(false, 16.0, c.ink_1, c.surface))
                    .child(badge(true, 16.0, look.palette().warn, c.surface))
                    .child(
                        div()
                            .w(px(180.0))
                            .debug_selector(|| "reads".into())
                            .child(LongText::new("long", LONG)),
                    )
                    .child(div().w(px(180.0)).child(LongText::new("short", "续费域名"))),
            );
        let right = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(456.0))
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(field("plus", 18.0, &self.empty, cx))
                    .child(field("plus", 18.0, &self.long, cx).bg(c.surface_2))
                    .child(field("search", 16.0, &self.city, cx).bg(c.surface_2)),
            )
            .child(
                Scroll::new("scroll").h(px(148.0)).my(px(8.0)).child(
                    List::new(
                        "list",
                        self.rows.clone(),
                        |row| row.0,
                        move |(id, text), _, cx| {
                            let text = *text;
                            let id = *id;
                            row(("task", id), cx)
                                .child(
                                    Tick::new(("done", id), s::task_complete(lang), false)
                                        .on_change(|_, _, _| {}),
                                )
                                .draw(move |touch| {
                                    div().relative().flex_1().min_w_0().child(
                                        LongText::new(("text", id), text).play(touch.hovered),
                                    )
                                })
                                .draw(move |touch| {
                                    div().mr(px(-8.0)).when(touch.hovered, |el| {
                                        el.child(
                                            IconButton::new(
                                                ("remove", id),
                                                "close",
                                                s::clipboard_delete(lang),
                                            )
                                            .size(32.0, 16.0)
                                            .on_click(|_, _, _| {}),
                                        )
                                    })
                                })
                                .on_click(|_, _, _| {})
                        },
                    )
                    .columns(2),
                ),
            )
            .child(
                SwitchRow::new("row", s::notify_popup(lang), self.on).on_change(cx.listener(
                    |this, on, _, cx| {
                        this.on = *on;
                        cx.notify();
                    },
                )),
            )
            .child(
                Fold::new("fold", self.open)
                    .child(
                        div()
                            .py(px(4.0))
                            .text_color(c.ink_2)
                            .child(s::settings_reset_hint(lang)),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .items_center()
                            .gap(px(8.0))
                            .h(px(40.0))
                            .child(
                                Button::new("back", s::settings_reset_cancel(lang))
                                    .small()
                                    .on_click(|_, _, _| {}),
                            )
                            .child(
                                Button::new("reset", s::settings_reset_confirm(lang))
                                    .small()
                                    .danger()
                                    .on_click(|_, _, _| {}),
                            ),
                    ),
            );
        div()
            .flex()
            .gap(px(40.0))
            .p(px(24.0))
            .child(left)
            .child(right)
    }
}

type Step = (&'static str, fn(&mut Rig<Gallery>));

const STATES: [Step; 5] = [
    ("1-静止", |_| {}),
    ("2-菜单", |r| {
        let at = r.center("select");
        r.click(at);
        r.settle();
    }),
    ("3-输入", |r| {
        let long = r.change(|g, _, _| g.long.clone());
        r.change(|_, window, cx| long.update(cx, |long, cx| long.edit(window, cx)));
        r.keys("end shift-ctrl-left");
        r.run(64);
        let at = r.center("scroll");
        r.wheel(at, 1.0);
        r.settle();
    }),
    ("4-拼写", |r| {
        let empty = r.change(|g, _, _| g.empty.clone());
        r.change(|_, window, cx| {
            empty.update(cx, |empty, cx| {
                use gpui::EntityInputHandler as _;
                empty.edit(window, cx);
                empty.replace_text_in_range(None, "订回家", window, cx);
                empty.replace_and_mark_text_in_range(None, "de'che", None, window, cx);
            })
        });
        r.run(64);
    }),
    ("5-时间聚焦", |r| {
        let at = r.center("minute");
        r.click(at);
        r.settle();
    }),
];

const PARTS: [&str; 18] = [
    "plain",
    "solid",
    "small",
    "small-danger",
    "small-solid",
    "close",
    "play",
    "stop",
    "more",
    "tick",
    "tick-off",
    "day-1",
    "day-0",
    "switch",
    "switch-2",
    "seg-0",
    "size-plus",
    "task-1",
];

fn main() -> gpui::Result<()> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().unwrap_or("target/widgets".into()));
    let only = args.next().unwrap_or_default();
    std::fs::create_dir_all(&out)?;
    let looks = [
        ("深色", Lang::Zh, false),
        ("浅色", Lang::Zh, true),
        ("英文", Lang::En, false),
    ];
    for (name, lang, light) in looks {
        let open = || {
            Rig::new(
                Look { lang, light },
                2.0,
                (1080.0, 500.0),
                Gallery::new,
                Gallery::draw,
            )
        };
        for (state, step) in STATES {
            let name = format!("{name}-{state}");
            if name.contains(&only) {
                let mut rig = open()?;
                step(&mut rig);
                rig.save(out.join(format!("{name}.png")))?;
            }
        }
        let name_keys = format!("{name}-键盘");
        if name_keys.contains(&only) {
            let mut rig = open()?;
            let mut sheet = rig.shot()?;
            let base = sheet.clone();
            for _ in 0..34 {
                rig.keys("tab");
                rig.settle();
                for (x, y, pixel) in rig.shot()?.enumerate_pixels() {
                    if pixel != base.get_pixel(x, y) {
                        sheet.put_pixel(x, y, *pixel);
                    }
                }
            }
            sheet.save(out.join(format!("{name_keys}.png")))?;
        }
        for (state, held) in [("悬停", false), ("按下", true)] {
            let name = format!("{name}-{state}");
            if !name.contains(&only) {
                continue;
            }
            let mut rig = open()?;
            let mut sheet = rig.shot()?;
            for part in PARTS {
                let bounds = rig.bounds(part);
                if held {
                    rig.hold(bounds.center());
                } else {
                    rig.point_to(bounds.center());
                }
                rig.run(240);
                paste(&mut sheet, &rig.shot()?, bounds);
                rig.away();
                let gone = gpui::point(px(2.0), px(2.0));
                rig.release(gone);
                rig.settle();
            }
            sheet.save(out.join(format!("{name}.png")))?;
        }
    }
    let look = Look {
        lang: Lang::Zh,
        light: false,
    };
    let motions: [Step; 5] = [
        ("开关", |r| {
            let at = r.center("switch");
            r.click(at);
        }),
        ("折叠", |r| {
            let at = r.center("more");
            r.click(at);
        }),
        ("增删", |r| {
            r.change(|g, _, _| {
                g.rows.remove(0);
                g.rows.remove(3);
                g.rows.insert(2, (20, "新加的一条"));
            });
        }),
        ("滚字", |r| {
            r.change(|g, _, _| g.count = 10);
        }),
        ("长字", |r| {
            let at = r.center("reads");
            r.point_to(at);
        }),
    ];
    for (motion, step) in motions {
        let name = format!("动画-{motion}");
        if !name.contains(&only) {
            continue;
        }
        let mut rig = Rig::new(look, 2.0, (1080.0, 500.0), Gallery::new, Gallery::draw)?;
        step(&mut rig);
        let gap = if motion == "长字" { 400 } else { 48 };
        for i in 0..8 {
            rig.save(out.join(format!("{name}-{:04}ms.png", i * gap)))?;
            rig.run(gap);
        }
    }
    Ok(())
}

fn paste(
    sheet: &mut image::RgbaImage,
    from: &image::RgbaImage,
    bounds: gpui::Bounds<gpui::Pixels>,
) {
    let at = |v: gpui::Pixels| (f32::from(v) * 2.0) as u32;
    for x in at(bounds.left() - px(2.0))..at(bounds.right() + px(2.0)) {
        for y in at(bounds.top() - px(2.0))..at(bounds.bottom() + px(2.0)) {
            sheet.put_pixel(x, y, *from.get_pixel(x, y));
        }
    }
}
