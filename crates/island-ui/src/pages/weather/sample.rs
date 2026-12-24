use gpui::Context;
use island_core::WeatherCity;
use island_state::message::{WeatherData, WeatherReply};
use island_state::{Event, Lang};
use jiff::civil::Time;
use jiff::{ToSpan, ZonedDateTime};
use serde_json::{json, Value};

use crate::Store;

const TEMPS: [i32; 24] = [
    -9, -9, -10, -10, -11, -11, -10, -9, -8, -7, -6, -5, -4, -4, -4, -5, -6, -6, -7, -7, -8, -8,
    -9, -9,
];

/// 依次为高 低 降水概率 天气
type Day = (i32, i32, i32, &'static str);

const SNOW: [Day; 7] = [
    (-4, -11, 70, "212"),
    (1, -8, 10, "200"),
    (3, -6, 0, "000"),
    (2, -7, 0, "000"),
    (-1, -9, 45, "210"),
    (-3, -12, 20, "300"),
    (0, -9, 10, "200"),
];

fn day(date: &ZonedDateTime, (hi, lo, pop, symbol): Day, wet: bool, cap: &str) -> Value {
    let at = |hour: i8, minute: i8| {
        let time = Time::constant(hour, minute, 0, 0);
        let at = date.datetime().date().to_datetime(time);
        date.time_zone()
            .to_zoned_datetime(at)
            .unwrap()
            .strftime("%Y-%m-%dT%H:%M:%S%:z")
            .to_string()
    };
    let hourly = (0..24).map(|hour| {
        let half = if (7..17).contains(&hour) { 'd' } else { 'n' };
        let symbol = if wet && hour < 2 { "212" } else { symbol };
        let rise = (TEMPS[hour as usize] + 11) * (hi - lo) / 7;
        json!({
            "valid": at(hour, 0),
            "temp": lo + rise,
            "symbol": format!("{half}{symbol}"),
            "precip": if wet && hour < 2 { 46 } else { 5 },
        })
    });
    json!({
        "hourly": hourly.collect::<Vec<_>>(),
        "daily": {
            "valid": at(0, 0), "symbol": format!("d{symbol}"),
            "tempHi": hi, "tempLo": lo, "precip": pop,
            "day": { "cap": cap }, "night": { "cap": cap },
        },
        "almanac": { "sunrise": at(7, 33), "sunset": at(16, 54) },
    })
}

fn days(now: &ZonedDateTime, cap: &str) -> Vec<Value> {
    let days = SNOW.into_iter().zip(0i64..);
    days.map(|(day_of, i)| day(&(now + i.days()), day_of, i == 1, cap))
        .collect()
}

fn snow(store: &Store, now: &ZonedDateTime) -> Value {
    let zh = store.lang() == Lang::Zh;
    let pick = |zh_text, en_text| if zh { zh_text } else { en_text };
    let mut fall = vec![3, 4, 5, 5, 6, 5, 4, 4, 3, 2, 1];
    fall.resize(24, 0);
    json!({ "responses": [{ "weather": [{
        "current": {
            "temp": -8, "cap": pick("小雪", "Light snow"), "symbol": "n212",
            "feels": -13, "rh": 71, "uv": 1, "uvDesc": pick("弱", "Low"), "vis": 6,
            "windSpd": 14, "pvdrWindDir": pick("东北风", "NE"),
            "pvdrWindSpd": pick("3 级", "14 km/h"), "aqi": 48,
            "aqiSeverity": pick("优", "Good"),
        },
        "forecast": { "days": days(now, pick("多云", "Cloudy")) },
        "nowcasting": {
            "summary": pick("小雪约 50 分钟后停", "Light snow stopping in 50 min"),
            "shortSummary": pick("50 分钟后雪停", "Snow ends in 50 min"),
            "precipitation": fall, "minutesBetweenHorrizons": 5,
        },
    }] }] })
}

fn city(id: &str, name: &str, admin: &str, country: &str) -> WeatherCity {
    WeatherCity {
        id: id.into(),
        name: name.into(),
        admin: admin.into(),
        country: country.into(),
        lat: 31.2,
        lon: 121.4,
    }
}

pub fn fill(store: &mut Store, cx: &mut Context<Store>) {
    let cities = vec![
        city("r1", "上海", "上海市", "中国"),
        city("r2", "旧金山", "加利福尼亚州", "美国"),
    ];
    store.act(cx, |model, _, out| {
        model.change(|settings| settings.weather.cities = cities, out);
    });
    let now = store.now(cx).wall;
    let reply = WeatherReply {
        located: "北京".into(),
        city: "北京".into(),
        data: WeatherData::Msn(snow(store, &now)),
    };
    store.receive(Event::Weather(reply), cx);
}
