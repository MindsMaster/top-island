use island_core::{AppSettings, WeatherCity};
use island_state::message::{WeatherData, WeatherReply};
use island_state::weather::{Detail, Hour, Kind, Weather};
use island_state::{Event, Lang, Page};
use island_ui::headless::{draw, film, Stage, Step};
use serde_json::json;

const STATES: [Step; 26] = [
    ("今天", |s| s.open(Page::Weather)),
    ("降水", |s| tab(s, "weather-tab-1")),
    ("7天", |s| tab(s, "weather-tab-2")),
    ("更多", |s| tab(s, "weather-tab-3")),
    ("晴", |s| fine(s, "d000", ["晴", "Sunny"])),
    ("晴7天", |s| {
        fine(s, "d000", ["晴", "Sunny"]);
        tab(s, "weather-tab-1");
    }),
    ("温度都一样", |s| {
        fine(s, "d000", ["晴", "Sunny"]);
        edit(s, |detail| {
            for d in &mut detail.daily {
                (d.hi, d.lo) = (24, 24);
            }
        });
        tab(s, "weather-tab-1");
    }),
    ("升温", |s| {
        fine(s, "d200", ["少云", "Partly cloudy"]);
        edit(s, |detail| detail.daily[1].hi = 36);
    }),
    ("城市", |s| tab(s, "weather-city")),
    ("城市悬停", |s| {
        tab(s, "weather-city");
        let at = s.center("weather-place-1");
        s.point_to(at);
        s.settle();
    }),
    ("城市很多", |s| {
        s.data(|store, cx| {
            store.act(cx, |model, _, out| {
                let many = |settings: &mut AppSettings| {
                    settings.weather.cities = (0..12).map(city).collect();
                    settings.weather.active = "3".into();
                };
                model.change(many, out);
            });
        });
        tab(s, "weather-city");
        let at = s.center("weather-places");
        s.wheel(at, 4.0);
        s.settle();
        s.away();
        s.settle();
    }),
    ("只有一个地点", |s| {
        s.data(|store, cx| {
            store.act(cx, |model, _, out| {
                model.change(|settings| settings.weather.cities.clear(), out);
            });
        });
        s.open(Page::Weather);
    }),
    ("加载中", |s| {
        blank(s);
        s.open(Page::Weather);
    }),
    ("加载中选城市", |s| {
        blank(s);
        tab(s, "weather-city");
    }),
    ("加载失败", |s| {
        blank(s);
        send(s, WeatherData::Failed);
        s.open(Page::Weather);
    }),
    ("刷新失败", |s| {
        send(s, WeatherData::Failed);
        s.open(Page::Weather);
    }),
    ("备用数据源", |s| {
        send(
            s,
            WeatherData::Basic(json!({
                "current": { "temperature_2m": -6, "weather_code": 71, "is_day": 1 },
                "daily": { "temperature_2m_max": [-4], "temperature_2m_min": [-11] },
            })),
        );
        s.open(Page::Weather);
    }),
    ("没有逐小时", |s| {
        edit(s, |detail| detail.hourly.clear());
        s.open(Page::Weather);
    }),
    ("文字很长", |s| {
        fine(
            s,
            "d440",
            ["强雷暴伴有大冰雹", "Severe thunderstorm with hail"],
        );
        s.data(|store, _| store.model.weather.city = "圣路易斯-奥比斯波县阿罗约格兰德".into());
        edit(s, |detail| {
            detail.wind = "East-northeast 128 km/h".into();
            detail.air = "152 Unhealthy for sensitive groups".into();
        });
        tab(s, "weather-tab-2");
    }),
    ("夜间晴", |s| fine(s, "n000", ["晴", "Clear"])),
    ("夜间少云", |s| {
        fine(s, "n200", ["少云", "Partly cloudy"])
    }),
    ("夜间多云", |s| fine(s, "n300", ["多云", "Cloudy"])),
    ("夜间雾", |s| fine(s, "n600", ["雾", "Fog"])),
    ("夜间雨", |s| fine(s, "n210", ["小雨", "Light rain"])),
    ("夜间大雨", |s| fine(s, "n430", ["大雨", "Heavy rain"])),
    ("夜间雷雨", |s| {
        fine(s, "n240", ["雷阵雨", "Thunderstorm"])
    }),
];

const MOTIONS: [Step; 7] = [
    ("展开", |s| {
        let at = s.center("pill");
        s.click(at);
    }),
    ("切到降水", |s| {
        s.open(Page::Weather);
        press(s, "weather-tab-1");
    }),
    ("切到7天", |s| {
        s.open(Page::Weather);
        press(s, "weather-tab-2");
    }),
    ("往回切", |s| {
        tab(s, "weather-tab-3");
        press(s, "weather-tab-1");
    }),
    ("中途反悔", |s| {
        tab(s, "weather-tab-1");
        press(s, "weather-tab-2");
        s.run(96);
        press(s, "weather-tab-1");
    }),
    ("选城市", |s| {
        s.open(Page::Weather);
        press(s, "weather-city");
    }),
    ("选定城市", |s| {
        tab(s, "weather-city");
        press(s, "weather-place-1");
    }),
];

fn press(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.click(at);
}

fn tab(s: &mut Stage, name: &'static str) {
    s.open(Page::Weather);
    press(s, name);
    s.away();
    s.settle();
}

fn city(i: usize) -> WeatherCity {
    WeatherCity {
        id: i.to_string(),
        name: ["上海", "旧金山", "圣路易斯-奥比斯波"][i % 3].into(),
        admin: [
            "上海市",
            "加利福尼亚州",
            "加利福尼亚州圣路易斯奥比斯波县阿罗约格兰德",
        ][i % 3]
            .into(),
        country: "中国".into(),
        lat: 0.0,
        lon: 0.0,
    }
}

fn send(s: &mut Stage, data: WeatherData) {
    s.data(|store, cx| {
        let reply = WeatherReply {
            located: String::new(),
            city: "北京".into(),
            data,
        };
        store.receive(Event::Weather(reply), cx);
    });
}

fn blank(s: &mut Stage) {
    s.data(|store, cx| {
        let config = &store.model.settings.weather;
        let weather = Weather::new(config, store.lang(), store.now(cx).mono, &mut Vec::new());
        store.model.weather = weather;
        cx.notify();
    });
}

fn edit(s: &mut Stage, then: fn(&mut Detail)) {
    s.data(|store, cx| {
        then(&mut store.model.weather.detail);
        cx.notify();
    });
}

fn fine(s: &mut Stage, symbol: &str, cap: [&str; 2]) {
    let lang = s.data(|store, _| store.lang());
    let cap = cap[usize::from(lang == Lang::En)];
    let old = s.data(|store, _| store.model.weather.detail.clone());
    send(
        s,
        WeatherData::Msn(json!({ "responses": [{ "weather": [{
            "current": { "temp": 24, "cap": cap, "symbol": symbol }
        }] }] })),
    );
    s.data(|store, cx| {
        let weather = &mut store.model.weather;
        (weather.hi, weather.lo) = (Some(27), Some(15));
        let mut detail = Detail {
            nowcast: None,
            ..old
        };
        let steps = [1, 2, 3, 3, 2, 1, 0, -2, -3, -4, -5, -6];
        for (i, h) in detail.hourly.iter_mut().enumerate() {
            let kind = Some(if i % 5 == 0 {
                Kind::Partly
            } else {
                Kind::Clear
            });
            *h = Hour {
                temp: 24 + steps[i / 2 % 12],
                kind,
                night: h.hour < 6 || h.hour > 18,
                pop: 0,
                ..*h
            };
        }
        let days = [
            (27, 15),
            (29, 17),
            (31, 19),
            (26, 18),
            (22, 14),
            (24, 12),
            (28, 16),
        ];
        for (i, (d, range)) in detail.daily.iter_mut().zip(days).enumerate() {
            (d.hi, d.lo) = range;
            d.kind = Some(if i % 3 == 0 {
                Kind::Partly
            } else {
                Kind::Clear
            });
            d.pop = 0;
            d.cap_day = ["晴", "Sunny"][usize::from(lang == Lang::En)].into();
        }
        weather.detail = detail;
        cx.notify();
    });
    s.open(Page::Weather);
}

fn main() -> gpui::Result<()> {
    draw("weather", &STATES)?;
    film("weather", &MOTIONS)
}
