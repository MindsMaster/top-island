use std::sync::Mutex;
use std::time::{Duration, Instant};

use island_core::{
    msn_api_key, msn_bundle_url, parse_open_meteo, parse_photon, rank_cities, CityHit, CityRank,
    IpCityInfo, WeatherCity,
};
use island_state::message::{Lang, WeatherData, WeatherReply};
use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::net::agent;
use crate::settings;

const TIMEOUT: Duration = Duration::from_secs(5);
const BUNDLE_TIMEOUT: Duration = Duration::from_secs(20);
/// ipwho.is 免费 HTTPS 免 key
const IP_CITY_URL: &str = "https://ipwho.is/?lang=";
/// IP 定位失败的兜底
const FALLBACK_CITY: &str = "北京";

const MSN_PAGE_URL: &str = "https://www.msn.com/zh-cn/weather/forecast";
const MSN_OVERVIEW_URL: &str = "https://api.msn.cn/weatherfalcon/weather/overview";
const PHOTON_URL: &str = "https://photon.komoot.io/api/";
/// 补 Photon 缺的中文外国地名
const OPEN_METEO_CITY_URL: &str = "https://geocoding-api.open-meteo.com/v1/search";
/// Photon 公共实例会限流
const CITY_SEARCH_GAP: Duration = Duration::from_secs(1);
const CITY_SEARCH_MAX: usize = 8;
const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36 Edg/130.0.0.0";

static MSN_KEY: Mutex<Option<String>> = Mutex::new(None);
static IP_CITY_CACHE: Mutex<Option<(Lang, IpCityInfo)>> = Mutex::new(None);
static LAST_CITY_SEARCH: Mutex<Option<Instant>> = Mutex::new(None);

fn fetch_json(url: &str) -> AppResult<Value> {
    let mut resp = agent(TIMEOUT)
        .get(url)
        .call()
        .map_err(|e| AppError::new(format!("error.network: {e}")))?;
    resp.body_mut()
        .read_json()
        .map_err(|e| AppError::new(format!("error.network: 响应不是 JSON: {e}")))
}

fn fetch_text(url: &str) -> AppResult<String> {
    let mut resp = agent(BUNDLE_TIMEOUT)
        .get(url)
        .header("User-Agent", BROWSER_UA)
        .call()
        .map_err(|e| AppError::new(format!("error.network: {e}")))?;
    resp.body_mut()
        .read_to_string()
        .map_err(|e| AppError::new(format!("error.network: {e}")))
}

/// 取自 MSN 天气网页前端包
fn acquire_msn_key() -> AppResult<String> {
    let page = fetch_text(MSN_PAGE_URL)?;
    let bundle_url = msn_bundle_url(&page)
        .ok_or_else(|| AppError::new("error.network: MSN 页面未找到前端包"))?;
    let bundle = fetch_text(bundle_url)?;
    msn_api_key(&bundle)
        .map(str::to_owned)
        .ok_or_else(|| AppError::new("error.network: MSN 前端包未找到 key"))
}

fn msn_key(refresh: bool) -> AppResult<String> {
    let mut cached = MSN_KEY.lock().unwrap_or_else(|e| e.into_inner());
    if let (false, Some(key)) = (refresh, cached.as_ref()) {
        return Ok(key.clone());
    }
    let key = acquire_msn_key()?;
    *cached = Some(key.clone());
    Ok(key)
}

fn msn_overview(lat: f64, lon: f64, lang: Lang) -> AppResult<Value> {
    let locale = match lang {
        Lang::Zh => "zh-cn",
        Lang::En => "en-us",
    };
    let url = |key: &str| {
        format!(
            "{MSN_OVERVIEW_URL}?apikey={key}&ocid=msftweather&lat={lat}&lon={lon}&units=C&locale={locale}&days=7&wrapodata=false"
        )
    };
    // key 会随发版轮换 失败重取一次
    match fetch_json(&url(&msn_key(false)?)) {
        Ok(data) => Ok(data),
        Err(_) => fetch_json(&url(&msn_key(true)?)),
    }
}

fn code(lang: Lang) -> &'static str {
    match lang {
        Lang::Zh => "zh-CN",
        Lang::En => "en",
    }
}

fn locate(lang: Lang) -> Option<IpCityInfo> {
    let cached = IP_CITY_CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    if let Some((_, info)) = cached.as_ref().filter(|(l, _)| *l == lang) {
        return Some(info.clone());
    }
    match ip_city(lang) {
        Ok(info) => {
            *IP_CITY_CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((lang, info.clone()));
            Some(info)
        }
        Err(e) => {
            eprintln!("[weather] IP 定位失败: {e}");
            cached.map(|(_, info)| info)
        }
    }
}

fn ip_city(lang: Lang) -> AppResult<IpCityInfo> {
    let data = fetch_json(&format!("{IP_CITY_URL}{}", code(lang)))?;
    let text = |key: &str| data[key].as_str().unwrap_or_default().to_owned();
    let info = IpCityInfo {
        city: text("city"),
        lat: data["latitude"].as_f64(),
        lon: data["longitude"].as_f64(),
    };
    if data["success"].as_bool() != Some(true) || info.city.is_empty() {
        return Err(AppError::new("error.network: IP 定位失败"));
    }
    Ok(info)
}

fn geocode(city: &str) -> AppResult<(f64, f64)> {
    let data = fetch_json(&format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=zh",
        urlencoded(city),
    ))?;
    let hit = &data["results"][0];
    hit["latitude"]
        .as_f64()
        .zip(hit["longitude"].as_f64())
        .ok_or_else(|| AppError::new(format!("error.network: 查不到 {city}")))
}

/// city 为空走自动定位
pub fn report(city: Option<&WeatherCity>, lang: Lang) -> WeatherReply {
    let Some(city) = city else {
        let info = locate(lang);
        let located = info.as_ref().map_or(String::new(), |i| i.city.clone());
        let known = info.and_then(|i| i.lat.zip(i.lon));
        let (at, city) = match known {
            Some(at) => (Ok(at), located.clone()),
            None => (geocode(FALLBACK_CITY), FALLBACK_CITY.into()),
        };
        return WeatherReply {
            located,
            city,
            data: at.map_or_else(failed, |(lat, lon)| fetch(lat, lon, lang)),
        };
    };
    std::thread::scope(|s| {
        let located = settings::load()
            .weather
            .auto
            .then(|| s.spawn(|| locate(lang)));
        let data = fetch(city.lat, city.lon, lang);
        WeatherReply {
            located: located
                .and_then(|t| t.join().ok().flatten())
                .map_or(String::new(), |i| i.city),
            city: city.name.clone(),
            data,
        }
    })
}

fn fetch(lat: f64, lon: f64, lang: Lang) -> WeatherData {
    match msn_overview(lat, lon, lang) {
        Ok(data) if is_overview(&data) => return WeatherData::Msn(data),
        Ok(_) => eprintln!("[weather] MSN 响应缺当前天气 回退 Open-Meteo"),
        Err(e) => eprintln!("[weather] MSN 拉取失败 回退 Open-Meteo: {e}"),
    }
    query(lat, lon).map_or_else(failed, WeatherData::Basic)
}

/// 须与 island-state 的 read_msn 必需字段一致
fn is_overview(data: &Value) -> bool {
    let current = &data["responses"][0]["weather"][0]["current"];
    current["symbol"].is_string() && current["temp"].is_number()
}

fn failed(e: AppError) -> WeatherData {
    eprintln!("[weather] 拉取失败: {e}");
    WeatherData::Failed
}

pub fn search_city(query: &str, lang: Lang) -> AppResult<Vec<WeatherCity>> {
    {
        let mut last = LAST_CITY_SEARCH.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(wait) = last.and_then(|t| CITY_SEARCH_GAP.checked_sub(t.elapsed())) {
            std::thread::sleep(wait);
        }
        *last = Some(Instant::now());
    }
    let name = urlencoded(query);
    // Photon 无 zh 传了报 400
    let (photon_lang, meteo_lang) = match lang {
        Lang::Zh => ("default", "zh"),
        Lang::En => ("en", "en"),
    };
    let mut found = fetch_json(&format!(
        "{PHOTON_URL}?q={name}&limit=40&layer=city&layer=district&layer=county&layer=state&lang={photon_lang}"
    ))
    .map(|v| parse_photon(&v));
    let enough = |hits: &Vec<CityHit>| hits.iter().any(|(rank, _)| *rank == CityRank::City);
    if !found.as_ref().is_ok_and(enough) {
        let more = fetch_json(&format!(
            "{OPEN_METEO_CITY_URL}?name={name}&count=10&language={meteo_lang}"
        ))
        .map(|v| parse_open_meteo(&v));
        match (&mut found, more) {
            (Ok(hits), Ok(more)) => hits.extend(more),
            (Err(_), Ok(more)) => found = Ok(more),
            (_, Err(_)) => {}
        }
    }
    let mut cities = rank_cities(found?);
    cities.truncate(CITY_SEARCH_MAX);
    Ok(cities)
}

fn query(lat: f64, lon: f64) -> AppResult<Value> {
    fetch_json(&format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current=temperature_2m,weather_code,is_day&timezone=auto&daily=temperature_2m_max,temperature_2m_min&forecast_days=1"
    ))
}

fn urlencoded(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b',') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn urlencoded_keeps_query_friendly_chars() {
        assert_eq!(urlencoded("New-York_1.a~b"), "New-York_1.a~b");
    }

    #[test]
    fn urlencoded_escapes_non_ascii() {
        assert_eq!(urlencoded("北京"), "%E5%8C%97%E4%BA%AC");
    }

    #[test]
    fn overview_needs_current_weather() {
        let with =
            |current: Value| json!({ "responses": [{ "weather": [{ "current": current }] }] });
        assert!(is_overview(&with(json!({ "symbol": "d000", "temp": 3.5 }))));
        assert!(!is_overview(&with(json!({ "symbol": "d000" }))));
        assert!(!is_overview(&json!({ "responses": [] })));
        assert!(!is_overview(&Value::Null));
    }
}
