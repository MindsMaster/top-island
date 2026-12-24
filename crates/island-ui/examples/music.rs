use island_core::{LyricLine, LyricsData, MusicState};
use island_state::{Event, Page};
use island_ui::headless::{draw, film, Stage, Step};

const LONG: &str =
    "把旧版本存档迁移到新的分块格式并逐个校验损坏的条目然后重新生成索引文件再清理临时目录";
const NAME: &str = "Symphony No. 9 in D Minor, Op. 125 \"Choral\": IV. Finale";

const STATES: [Step; 21] = [
    ("收起", |_| {}),
    ("收起没有歌词", |s| lyrics(s, &[])),
    ("收起没有封面", |s| {
        song(s, |m| m.artwork_hash = None);
        lyrics(s, &[(0, "它没到站就先化了")]);
    }),
    ("收起歌词很长", |s| lyrics(s, &[(0, LONG)])),
    ("平时", |s| s.open(Page::Music)),
    ("还没唱到第一句", |s| {
        s.open(Page::Music);
        lyrics(
            s,
            &[
                (100_000, "站台的灯一盏一盏往后退"),
                (110_000, "你把耳机分给我一半"),
                (120_000, "窗上的雾画了个小太阳"),
            ],
        );
    }),
    ("只有一句", |s| {
        s.open(Page::Music);
        lyrics(s, &[(0, "纯音乐，请欣赏")]);
    }),
    ("歌词很长", |s| {
        s.open(Page::Music);
        lyrics(
            s,
            &[
                (0, "站台的灯一盏一盏往后退"),
                (1, LONG),
                (900_000, "窗上的雾画了个小太阳"),
            ],
        );
    }),
    ("旁边的句子很长", |s| {
        s.open(Page::Music);
        lyrics(
            s,
            &[
                (
                    0,
                    "It was a long winter and we never spoke of the lights again",
                ),
                (1, "Stay 🌙 awake"),
                (900_000, LONG),
            ],
        );
    }),
    ("没有歌词", |s| {
        s.open(Page::Music);
        lyrics(s, &[]);
    }),
    ("没有歌词歌名很长", |s| {
        s.open(Page::Music);
        song(s, |m| {
            m.track = Some(NAME.into());
            m.artist = Some("Berliner Philharmoniker, Herbert von Karajan".into());
            m.artwork_hash = Some("metro".into());
        });
    }),
    ("歌名和歌手很长", |s| {
        s.open(Page::Music);
        song(s, |m| {
            m.track = Some("Symphony No. 9 in D Minor".into());
            m.artist = Some("Berliner Philharmoniker, Herbert von Karajan".into());
            m.artwork_hash = Some("metro".into());
        });
        lyrics(s, &[(0, "Freude, schöner Götterfunken")]);
    }),
    ("指着很长的歌名", |s| {
        s.open(Page::Music);
        swap(s, |m| {
            m.track = Some("Symphony No. 9 in D Minor".into());
            m.artist = Some("Berliner Philharmoniker, Herbert von Karajan".into());
            m.artwork_hash = Some("metro".into());
        });
        lyrics(s, &[(0, "Freude, schöner Götterfunken")]);
        let at = s.center("track");
        s.point_to(at);
        s.run(2_400);
    }),
    ("歌名超过一行", |s| {
        s.open(Page::Music);
        song(s, |m| {
            m.track = Some(NAME.into());
            m.artwork_hash = Some("metro".into());
        });
        lyrics(s, &[(0, "Freude, schöner Götterfunken")]);
    }),
    ("暂停", |s| {
        s.open(Page::Music);
        press(s, "play");
        s.away();
        s.settle();
    }),
    ("没有封面没有进度", |s| {
        s.open(Page::Music);
        song(s, |m| {
            m.artwork_hash = None;
            m.duration_ms = None;
        });
        lyrics(s, &[(0, "窗上的雾画了个小太阳"), (1, "它没到站就先化了")]);
    }),
    ("没在放歌", |s| {
        s.open(Page::Music);
        send(s, Event::Music(MusicState::default()));
        s.run(4000);
        s.settle();
    }),
    ("不能拖进度", |s| {
        s.open(Page::Music);
        song(s, |m| {
            m.seek_supported = false;
            m.artwork_hash = Some("metro".into());
        });
        let at = s.center("progress");
        s.point_to(at);
        s.settle();
    }),
    ("指着播放", |s| {
        s.open(Page::Music);
        let at = s.center("play");
        s.point_to(at);
        s.settle();
    }),
    ("按住下一首", |s| {
        s.open(Page::Music);
        let at = s.center("next");
        s.hold(at);
        s.run(200);
    }),
    ("拖着进度", |s| {
        s.open(Page::Music);
        let mut at = s.center("progress");
        s.hold(at);
        at.y += gpui::px(80.0);
        at.x += gpui::px(20.0);
        s.drag_to(at);
        s.settle();
    }),
];

const MOTIONS: [Step; 12] = [
    ("展开", |s| press(s, "pill")),
    ("收回", |s| {
        s.open(Page::Music);
        s.keys("escape");
    }),
    ("歌词很长时展开", |s| {
        lyrics(s, &[(0, LONG)]);
        press(s, "pill");
    }),
    ("歌词很长时收回", |s| {
        lyrics(s, &[(0, LONG)]);
        s.open(Page::Music);
        s.keys("escape");
    }),
    ("展开一半反悔", |s| {
        press(s, "pill");
        s.run(112);
        s.keys("escape");
    }),
    ("换句", |s| {
        s.open(Page::Music);
        turn(s);
    }),
    ("换句中又换", |s| {
        s.open(Page::Music);
        turn(s);
        s.run(160);
        let at = s.center("progress");
        s.click(at);
    }),
    ("胶囊换句", turn),
    ("换歌", |s| {
        s.open(Page::Music);
        swap(s, |m| m.artwork_hash = None);
    }),
    ("停播", |s| {
        s.open(Page::Music);
        send(s, Event::Music(Default::default()));
        s.run(3984);
    }),
    ("换页进来", |s| {
        s.open(Page::Weather);
        press(s, "dock-music");
    }),
    ("换页出去", |s| {
        s.open(Page::Music);
        press(s, "dock-agent");
    }),
];

fn press(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.click(at);
}

fn send(s: &mut Stage, event: Event) {
    s.data(|store, cx| store.receive(event, cx));
}

fn turn(s: &mut Stage) {
    while s.data(|store, cx| store.model.music.position(store.ms(cx))) < 30_800 {
        s.run(16);
    }
}

fn lyrics(s: &mut Stage, lines: &[(i64, &str)]) {
    let lines = lines.iter().map(|(time_ms, text)| LyricLine {
        time_ms: *time_ms,
        text: (*text).into(),
    });
    let data = LyricsData {
        lines: lines.collect(),
        duration_ms: 0,
    };
    send(s, Event::Lyrics("demo:1".into(), Some(data)));
    s.settle();
}

fn song(s: &mut Stage, change: fn(&mut MusicState)) {
    swap(s, change);
    s.settle();
}

fn swap(s: &mut Stage, change: fn(&mut MusicState)) {
    s.data(|store, cx| {
        let mut state = MusicState {
            is_playing: true,
            track: Some("末班车窗".into()),
            artist: Some("南湖站台".into()),
            song_id: Some("demo:2".into()),
            position_ms: 27_000,
            anchor_epoch_ms: store.ms(cx),
            rate: 1.0,
            duration_ms: Some(214_000),
            seek_supported: true,
            lyrics_id: Some("demo:1".into()),
            ..MusicState::default()
        };
        change(&mut state);
        store.receive(Event::Music(state), cx);
    });
}

fn main() -> gpui::Result<()> {
    draw("music", &STATES)?;
    film("music", &MOTIONS)
}
