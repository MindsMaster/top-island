use gpui::{px, Modifiers};
use island_core::WeatherCity;
use island_state::message::{Section, WeatherData, WeatherReply};
use island_state::weather::View;
use island_state::{Command, Event, Page};
use island_ui::headless::Stage;
use island_ui::{Lang, Look, WINDOW};
use serde_json::{json, Value};

const DARK: Look = Look {
    lang: Lang::Zh,
    light: false,
};

fn stage() -> Stage {
    let mut s = Stage::full(DARK, 1.0).unwrap();
    s.open(Page::Weather);
    s.sent();
    s
}

fn press(s: &mut Stage, name: &'static str) {
    let at = s.center(name);
    s.click(at);
}

fn view(s: &mut Stage) -> View {
    s.data(|store, _| store.model.weather.view)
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

fn msn(weather: Value) -> WeatherData {
    WeatherData::Msn(json!({ "responses": [{ "weather": [weather] }] }))
}

fn cities(s: &mut Stage, count: usize) {
    s.data(|store, cx| {
        let cities = (0..count).map(|i| WeatherCity {
            id: i.to_string(),
            name: format!("城市 {i}"),
            admin: String::new(),
            country: String::new(),
            lat: 0.0,
            lon: 0.0,
        });
        store.act(cx, |model, _, out| {
            model.change(|s| s.weather.cities = cities.collect(), out);
        });
    });
    s.settle();
}

#[test]
fn tabs_switch_the_view_and_come_to_rest() {
    let mut s = stage();
    for (tab, want) in [
        ("weather-tab-1", View::Rain),
        ("weather-tab-2", View::Week),
        ("weather-tab-3", View::More),
        ("weather-tab-0", View::Today),
    ] {
        press(&mut s, tab);
        assert_eq!(view(&mut s), want);
        s.run(32);
        assert!(s.wants_frame(), "{tab}");
        s.settle();
        assert!(!s.wants_frame(), "{tab}");
    }
    assert!(s.sent().is_empty());
}

#[test]
fn fast_clicks_end_on_the_last_tab() {
    let mut s = stage();
    for tab in ["weather-tab-2", "weather-tab-1", "weather-tab-3"].repeat(3) {
        press(&mut s, tab);
        s.run(32);
    }
    assert_eq!(view(&mut s), View::More);
    s.settle();
    assert!(!s.wants_frame());
}

#[test]
fn arrow_keys_move_between_tabs() {
    let mut s = stage();
    press(&mut s, "weather-tab-1");
    s.keys("right");
    assert_eq!(view(&mut s), View::Week);
    s.keys("left left left");
    assert_eq!(view(&mut s), View::More);
}

#[test]
fn rain_hint_opens_the_rain_and_its_tab_leaves_with_it() {
    let mut s = stage();
    press(&mut s, "weather-hint");
    assert_eq!(view(&mut s), View::Rain);
    s.settle();
    assert!(s.find("weather-tab-3").is_some());

    let current = json!({ "temp": 20, "cap": "晴", "symbol": "d000" });
    let day = json!({ "daily": {
        "valid": "2026-12-23T00:00:00+08:00", "symbol": "d000", "tempHi": 20, "tempLo": 20
    } });
    send(
        &mut s,
        msn(json!({ "current": current, "forecast": { "days": [day] } })),
    );
    assert_eq!(view(&mut s), View::Today);
    s.settle();
    assert!(s.find("weather-tab-2").is_some());
    assert!(s.find("weather-tab-3").is_none());
    assert!(s.find("weather-hint").is_none());
    press(&mut s, "weather-tab-1");
    s.settle();
    assert_eq!(view(&mut s), View::Week);
    assert!(!s.wants_frame());
}

#[test]
fn picking_a_city_saves_it_and_fetches() {
    let mut s = stage();
    press(&mut s, "weather-city");
    s.settle();
    press(&mut s, "weather-place-1");
    let sent = s.sent();
    assert!(matches!(&sent[0], Command::SaveSettings(to) if to.weather.active == "r1"));
    assert!(matches!(&sent[1], Command::Weather(Some(city), _) if city.id == "r1"));
    assert_eq!(sent.len(), 2);
    s.settle();
    assert!(s.find("weather-place-1").is_none());
    assert!(!s.wants_frame());

    press(&mut s, "weather-city");
    s.settle();
    press(&mut s, "weather-place-1");
    assert!(s.sent().is_empty());
}

#[test]
fn managing_cities_opens_the_settings() {
    let mut s = stage();
    press(&mut s, "weather-city");
    s.settle();
    press(&mut s, "weather-manage");
    assert_eq!(s.sent(), [Command::OpenSettings(Some(Section::Weather))]);
}

#[test]
fn leaving_the_page_closes_the_city_list() {
    let mut s = stage();
    press(&mut s, "weather-city");
    s.settle();
    assert!(s.find("weather-place-0").is_some());
    s.open(Page::Tasks);
    s.open(Page::Weather);
    assert!(s.find("weather-place-0").is_none());
}

#[test]
fn a_single_place_cannot_be_switched() {
    let mut s = stage();
    cities(&mut s, 0);
    press(&mut s, "weather-city");
    s.settle();
    assert!(s.find("weather-place-0").is_none());
    assert!(s.find("weather-tab-0").is_some());
}

#[test]
fn many_cities_scroll_to_the_end() {
    let mut s = stage();
    cities(&mut s, 20);
    press(&mut s, "weather-city");
    s.settle();
    let at = s.center("weather-places");
    let bottom = s.bounds("weather-places").bottom();
    assert!(s.bounds("weather-manage").top() > bottom);
    s.wheel(at, 60.0);
    s.settle();
    assert_eq!(s.bounds("weather-manage").bottom(), bottom);
    assert_eq!(s.island(|i| i.page()), Page::Weather);
    s.away();
    s.settle();
    assert!(!s.wants_frame());
}

#[test]
fn current_reading_alone_has_no_tabs() {
    let mut s = stage();
    press(&mut s, "weather-tab-2");
    let basic = json!({ "current": { "temperature_2m": -6, "weather_code": 71, "is_day": 0 } });
    send(&mut s, WeatherData::Basic(basic));
    s.settle();
    assert!(s.find("weather-tab-0").is_none());
    assert!(s.find("weather-temp").is_some());
}

#[test]
fn broken_forecasts_still_draw() {
    let mut s = stage();
    for view in [View::Today, View::Rain, View::Week, View::More] {
        for forecast in [
            json!(null),
            json!({ "days": [] }),
            json!({ "days": [{ "hourly": [
                { "valid": "2026-12-30T00:00:00+08:00", "temp": -40, "symbol": "x" }
            ] }] }),
            json!({ "days": [{ "daily": {
                "valid": "2026-12-23T00:00:00+08:00", "symbol": "", "tempHi": 60, "tempLo": -60
            } }] }),
        ] {
            s.data(|store, _| store.model.weather.view = view);
            send(
                &mut s,
                msn(json!({
                    "current": { "temp": -40, "cap": "", "symbol": "" },
                    "forecast": forecast,
                    "nowcasting": {
                        "summary": "雪", "precipitation": [0.1], "minutesBetweenHorrizons": 1
                    },
                })),
            );
            s.settle();
            assert!(!s.wants_frame());
        }
    }
}

#[test]
fn nothing_yet_still_offers_the_cities() {
    let mut s = Stage::new(DARK, 1.0).unwrap();
    cities(&mut s, 2);
    s.open(Page::Weather);
    assert!(s.find("weather-temp").is_none());
    assert!(!s.wants_frame());
    press(&mut s, "weather-city");
    s.settle();
    let list = s.bounds("weather-places");
    assert!(list.left() >= s.bounds("weather-city").right());
    send(&mut s, WeatherData::Failed);
    press(&mut s, "weather-place-2");
    assert_eq!(
        s.sent()
            .iter()
            .filter(|c| matches!(c, Command::Weather(Some(_), _)))
            .count(),
        1
    );
}

#[test]
fn everything_stays_inside_the_panel() {
    for lang in [Lang::Zh, Lang::En] {
        let mut s = Stage::full(Look { lang, ..DARK }, 1.0).unwrap();
        s.open(Page::Weather);
        let middle = px(WINDOW.width / 2.0);
        let tab = s.bounds("weather-tab-3");
        let city = s.bounds("weather-city");
        assert!((tab.center().y - city.center().y).abs() < px(1.0));
        assert!((tab.right() - middle - px(240.0 - 24.0 + 8.0)).abs() < px(1.0));
        assert_eq!(city.left(), middle - px(240.0 - 24.0));
        assert!(s.bounds("weather-hint").bottom() < px(58.0 + 208.0 - 12.0));
    }
}

#[test]
fn a_click_beside_the_controls_changes_nothing() {
    let mut s = stage();
    let at = s.center("weather-temp");
    s.cx.simulate_click(at, Modifiers::default());
    s.settle();
    assert_eq!(view(&mut s), View::Today);
    assert_eq!(s.island(|i| i.page()), Page::Weather);
    assert!(s.find("weather-temp").is_some());
}

#[test]
fn every_view_ends_at_the_same_line() {
    let mut s = stage();
    let low = s.bounds("pill").bottom() - px(12.0 + 8.0);
    for wet in [true, false] {
        s.data(|store, cx| {
            let detail = &mut store.model.weather.detail;
            for hour in &mut detail.hourly {
                hour.pop = if wet { 60 } else { 0 };
            }
            cx.notify();
        });
        for tab in ["weather-tab-0", "weather-tab-1", "weather-tab-2"] {
            press(&mut s, tab);
            s.settle();
            assert_eq!(s.bounds("weather-body").bottom(), low, "{tab}");
        }
    }
}

#[test]
fn tomorrow_takes_one_line() {
    for (lang, cap) in [
        (Lang::En, "Partly cloudy"),
        (Lang::Zh, "多云"),
        (Lang::Zh, "强雷暴伴冰雹"),
    ] {
        let mut s = Stage::full(Look { lang, ..DARK }, 1.0).unwrap();
        s.data(|store, cx| {
            let detail = &mut store.model.weather.detail;
            detail.nowcast = None;
            (detail.daily[0].hi, detail.daily[1].hi) = (-4, -4);
            detail.daily[1].cap_day = cap.into();
            cx.notify();
        });
        s.open(Page::Weather);
        let line = s.bounds("weather-line");
        assert!(line.size.height < px(20.0), "{cap} {line:?}");
    }
}

#[test]
fn failure_is_told_in_full() {
    for lang in [Lang::En, Lang::Zh] {
        let mut s = Stage::full(Look { lang, ..DARK }, 1.0).unwrap();
        s.open(Page::Weather);
        send(&mut s, WeatherData::Failed);
        s.settle();
        let text = s.bounds("weather-text");
        // 写满一列即被截断
        assert!(text.size.width < px(147.0), "{text:?}");
        assert!(text.size.width != px(136.0), "{text:?}");
        assert!(s.bounds("weather-line").bottom() < px(58.0 + 208.0 - 12.0));
    }
}

#[test]
fn a_lone_reading_sits_in_the_middle() {
    let mut s = stage();
    let current = json!({ "temperature_2m": -6, "weather_code": 71, "is_day": 0 });
    send(&mut s, WeatherData::Basic(json!({ "current": current })));
    s.settle();
    let middle = px(WINDOW.width / 2.0);
    assert_eq!(s.bounds("weather-city").left(), middle - px(68.0));
    press(&mut s, "weather-city");
    s.settle();
    assert!(s.bounds("weather-city").right() < s.bounds("weather-places").left());
    assert!(!s.wants_frame());
}

#[test]
fn second_half_of_a_double_click_on_a_city_is_ignored() {
    for wait in [0, 64, 400] {
        let mut s = stage();
        let tab = s.center("weather-tab-3");
        press(&mut s, "weather-city");
        s.settle();
        let row = s.bounds("weather-place-0");
        assert!(row.contains(&tab));
        s.click(tab);
        s.run(wait);
        s.click_again(tab, 2);
        s.settle();
        assert_eq!(view(&mut s), View::Today, "{wait}");
        assert!(s.find("weather-place-0").is_none());
    }
}
