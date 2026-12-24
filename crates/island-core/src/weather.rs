use serde::{Deserialize, Serialize};

use crate::settings::WeatherCity;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpCityInfo {
    pub city: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
}

const MSN_BUNDLE_PATH: &str = "/bundles/v1/weather/latest/common.";
const MSN_KEY_ANCHOR: &str = "weatherfalcon/\",path:\"";
const MSN_KEY_FIELD: &str = "apiKey:\"";

/// 国内外资源域名不同 只认路径
pub fn msn_bundle_url(page: &str) -> Option<&str> {
    let path = page.find(MSN_BUNDLE_PATH)?;
    let start = page[..path].rfind("https://")?;
    let end = path + page[path..].find(".js")? + 3;
    Some(&page[start..end])
}

/// 取 weatherfalcon 配置块里的 apiKey
pub fn msn_api_key(bundle: &str) -> Option<&str> {
    let anchor = bundle.find(MSN_KEY_ANCHOR)?;
    let rest = &bundle[anchor..];
    let field = rest.find(MSN_KEY_FIELD)? + MSN_KEY_FIELD.len();
    let len = rest[field..].find('"')?;
    let key = &rest[field..field + len];
    (!key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(key)
}

/// 多语言名用斜杠或分号隔开
fn first_variant(s: &str) -> &str {
    s.split([';', '/']).next().unwrap_or(s).trim()
}

/// OSM 本地名后常附民族文字或外文
fn local_name(s: &str) -> &str {
    let s = first_variant(s);
    if s.starts_with(|c| matches!(c, '\u{4e00}'..='\u{9fff}')) {
        s.split_whitespace().next().unwrap_or(s)
    } else {
        s
    }
}

fn admin(name: &str, parts: [&str; 2]) -> String {
    let mut out: Vec<&str> = Vec::new();
    for part in parts {
        if !part.is_empty() && part != name && !out.contains(&part) {
            out.push(part);
        }
    }
    out.join(" ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CityRank {
    City,
    Town,
    Village,
}

pub type CityHit = (CityRank, WeatherCity);

/// Photon 的 GeoJSON 坐标经度在前
pub fn parse_photon(v: &serde_json::Value) -> Vec<CityHit> {
    let mut out = Vec::new();
    for hit in v["features"].as_array().into_iter().flatten() {
        let p = &hit["properties"];
        let text = |k: &str| local_name(p[k].as_str().unwrap_or(""));
        let at = &hit["geometry"]["coordinates"];
        let (Some(lon), Some(lat)) = (at[0].as_f64(), at[1].as_f64()) else {
            continue;
        };
        let name = text("name");
        if name.is_empty() {
            continue;
        }
        let rank = match text("osm_value") {
            "city" | "county" | "state" | "region" | "province" | "district" | "municipality"
            | "borough" => CityRank::City,
            "town" => CityRank::Town,
            _ => CityRank::Village,
        };
        let near = match text("city") {
            "" => text("county"),
            city => city,
        };
        let city = WeatherCity {
            id: format!("{}{}", text("osm_type").to_lowercase(), p["osm_id"]),
            name: name.into(),
            admin: admin(name, [text("state"), near]),
            country: text("country").into(),
            lat,
            lon,
        };
        out.push((rank, city));
    }
    out
}

/// feature_code 为 GeoNames 编码 PPL 开头是居民点
pub fn parse_open_meteo(v: &serde_json::Value) -> Vec<CityHit> {
    let mut out = Vec::new();
    for hit in v["results"].as_array().into_iter().flatten() {
        let text = |k: &str| hit[k].as_str().unwrap_or("");
        let code = text("feature_code");
        let (Some(lat), Some(lon)) = (hit["latitude"].as_f64(), hit["longitude"].as_f64()) else {
            continue;
        };
        if !code.starts_with("PPL") {
            continue;
        }
        let rank = if matches!(code, "PPLC" | "PPLA" | "PPLA2" | "PPLA3") {
            CityRank::City
        } else {
            CityRank::Village
        };
        let name = text("name");
        let city = WeatherCity {
            id: format!("g{}", hit["id"]),
            name: name.into(),
            admin: admin(name, [text("admin1"), text("admin2")]),
            country: text("country").into(),
            lat,
            lon,
        };
        out.push((rank, city));
    }
    out
}

pub fn rank_cities(mut hits: Vec<CityHit>) -> Vec<WeatherCity> {
    hits.sort_by_key(|(rank, _)| *rank);
    let mut out: Vec<WeatherCity> = Vec::new();
    for (_, city) in hits {
        if out
            .iter()
            .all(|c| c.name != city.name || c.admin != city.admin)
        {
            out.push(city);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(id: u64, kind: &str, name: &str, state: &str, near: [&str; 2]) -> serde_json::Value {
        serde_json::json!({
            "properties": {
                "osm_type": "R", "osm_id": id, "osm_value": kind, "name": name,
                "state": state, "city": near[0], "county": near[1], "country": "中国"
            },
            "geometry": { "coordinates": [120.43, 41.57] }
        })
    }

    fn photon(hits: Vec<serde_json::Value>) -> Vec<WeatherCity> {
        rank_cities(parse_photon(&serde_json::json!({ "features": hits })))
    }

    #[test]
    fn photon_orders_admin_from_large_to_small() {
        let c = &photon(vec![hit(
            2769824,
            "county",
            "朝阳县",
            "辽宁省",
            ["朝阳市", "双塔区"],
        )])[0];
        assert_eq!(
            (c.name.as_str(), c.admin.as_str(), c.country.as_str()),
            ("朝阳县", "辽宁省 朝阳市", "中国")
        );
        assert_eq!((c.id.as_str(), c.lat, c.lon), ("r2769824", 41.57, 120.43));
    }

    #[test]
    fn photon_puts_cities_before_towns_and_villages() {
        let r = photon(vec![
            hit(1, "village", "昆山", "四川省", ["成都市", ""]),
            hit(2, "town", "昆山镇", "安徽省", ["", "无为市"]),
            hit(3, "city", "昆山市", "江苏省", ["苏州市", ""]),
        ]);
        let names: Vec<_> = r.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["昆山市", "昆山镇", "昆山"]);
    }

    #[test]
    fn photon_keeps_only_the_chinese_part_of_a_name() {
        let r = photon(vec![
            hit(1, "city", "香港 Hong Kong", "香港 Hong Kong", ["", ""]),
            hit(2, "city", "New York", "New York", ["", ""]),
        ]);
        assert_eq!((r[0].name.as_str(), r[0].admin.as_str()), ("香港", ""));
        assert_eq!(r[1].name, "New York");
    }

    #[test]
    fn same_place_listed_twice_is_merged() {
        let r = photon(vec![
            hit(1, "city", "恩施市", "湖北省", ["", "恩施市"]),
            hit(2, "county", "恩施市", "湖北省", ["", ""]),
        ]);
        assert_eq!(r.len(), 1);
    }

    #[test]
    fn hits_without_coordinates_are_skipped() {
        let v = serde_json::json!({ "features": [{ "properties": { "name": "x" } }] });
        assert!(parse_photon(&v).is_empty());
    }

    #[test]
    fn open_meteo_keeps_settlements_only() {
        let place = |id: u64, code: &str| {
            serde_json::json!({
                "id": id, "name": "巴黎", "feature_code": code, "latitude": 48.85,
                "longitude": 2.35, "admin1": "法兰西岛", "country": "法国"
            })
        };
        let v = serde_json::json!({ "results": [place(1, "AIRP"), place(2, "PPLC")] });
        let r = parse_open_meteo(&v);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].0, r[0].1.id.as_str()), (CityRank::City, "g2"));
        assert!(parse_open_meteo(&serde_json::json!({})).is_empty());
    }

    #[test]
    fn finds_common_bundle_url() {
        let page = r#"<script src="https://assets.msn.com/bundles/v1/weather/latest/vendors.aa.js"></script><script src="https://assets.msn.com/bundles/v1/weather/latest/common.785e.js"></script>"#;
        assert_eq!(
            msn_bundle_url(page),
            Some("https://assets.msn.com/bundles/v1/weather/latest/common.785e.js")
        );
    }

    #[test]
    fn finds_bundle_on_cn_assets_host() {
        let page = r#"<script src="https://assets.msn.cn/bundles/v1/weather/latest/common.9ab.js"></script>"#;
        assert_eq!(
            msn_bundle_url(page),
            Some("https://assets.msn.cn/bundles/v1/weather/latest/common.9ab.js")
        );
    }

    #[test]
    fn extracts_key_from_weatherfalcon_config() {
        let js = r#"x={apiKey:"other"};let C={endPoint:"https://api.msn.com/weatherfalcon/",path:"weather/activitysettings/watchlist",apiKey:"Abc123",appId:"9e21"}"#;
        assert_eq!(msn_api_key(js), Some("Abc123"));
    }

    #[test]
    fn rejects_non_alphanumeric_key() {
        let js = r#"weatherfalcon/",path:"p",apiKey:"a b""#;
        assert_eq!(msn_api_key(js), None);
    }
}
