//! Weather for the clock widget: city search and a multi-day forecast.
//!
//! Two providers are built in, neither needing a key: Met.no (hourly data from
//! which a week of days is summarised) and wttr.in. Met.no is tried first and
//! wttr.in takes over when it cannot be reached, so the widget keeps working
//! when one of them is blocked or down.

use std::{collections::BTreeMap, time::Duration};

use chrono::{DateTime, Timelike, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Date;

/// A place on the map, as picked from the city search.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
}

/// One day of the forecast.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForecastDay {
    pub date: Date,
    pub low_c: f32,
    pub high_c: f32,
    /// In Chinese, e.g. "多云".
    pub condition: String,
    /// Probability of precipitation in percent, when the provider has it.
    pub rain_chance: Option<u8>,
}

/// The weather at a place, as shown by the widget.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Weather {
    pub place: Place,
    pub temperature_c: f32,
    pub condition: String,
    pub feels_like_c: f32,
    /// Relative humidity in percent.
    pub humidity: Option<u8>,
    /// In Chinese, e.g. "西北风 4 级".
    pub wind: Option<String>,
    /// Plain-language hints for rough weather today (heavy rain, gales, heat).
    pub advisories: Vec<String>,
    /// Today first, then the following days.
    pub days: Vec<ForecastDay>,
    pub fetched_at: DateTime<Utc>,
}

#[derive(Debug, thiserror::Error)]
pub enum WeatherError {
    #[error("网络连接失败，请检查网络：{0}")]
    Network(String),
    #[error("没有找到叫“{0}”的地方")]
    NotFound(String),
    #[error("天气服务返回了无法识别的数据")]
    Unreadable,
    #[error("天气服务暂时不可用（HTTP {0}）")]
    Unavailable(u16),
}

/// How the app identifies itself. Met.no asks clients to name themselves.
const USER_AGENT: &str = "todo-app/0.1 (desktop weather widget)";

/// Fetch JSON from `url`.
fn get_json(url: &str) -> Result<Value, WeatherError> {
    let agent = crate::http::agent(Duration::from_secs(12));
    let mut response = agent
        .get(url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/json")
        .call()
        .map_err(|error| match error {
            ureq::Error::StatusCode(status) => WeatherError::Unavailable(status),
            other => WeatherError::Network(other.to_string()),
        })?;
    if response.status().as_u16() >= 400 {
        return Err(WeatherError::Unavailable(response.status().as_u16()));
    }
    response
        .body_mut()
        .read_json()
        .map_err(|error| WeatherError::Network(error.to_string()))
}

/// A number that arrives as either a JSON number or a string holding one.
fn number(value: Option<&Value>) -> Option<f64> {
    value.and_then(|value| {
        value
            .as_f64()
            .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
    })
}

/// Find places by name, in Chinese or pinyin: "厦门" or "xiamen".
pub fn search_places(query: &str) -> Result<Vec<Place>, WeatherError> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let places = search_geocoding(query)?;
    if !places.is_empty() {
        return Ok(places);
    }
    // Cities are indexed under one name only: Xiamen as "厦门市", Hangzhou as
    // "杭州". People type either form, so try once more the other way round.
    let other = match query.strip_suffix('市') {
        Some(stem) => stem.to_string(),
        None => format!("{query}市"),
    };
    let places = search_geocoding(&other)?;
    if places.is_empty() {
        return Err(WeatherError::NotFound(query.to_string()));
    }
    Ok(places)
}

/// Ask the geocoding service for `query`; nothing found is an empty list.
fn search_geocoding(query: &str) -> Result<Vec<Place>, WeatherError> {
    let encoded = percent_encoding::utf8_percent_encode(query, percent_encoding::NON_ALPHANUMERIC);
    let json = get_json(&format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={encoded}&count=8&language=zh&format=json"
    ))?;
    Ok(json
        .pointer("/results")
        .and_then(Value::as_array)
        .map(|results| results.iter().filter_map(place_from_geocoding).collect())
        .unwrap_or_default())
}

fn place_from_geocoding(item: &Value) -> Option<Place> {
    let name = item.get("name")?.as_str()?;
    let (latitude, longitude) = (
        number(item.get("latitude"))?,
        number(item.get("longitude"))?,
    );
    // Disambiguate same-named places with the region and country.
    let parts: Vec<&str> = [name, text(item, "admin1"), text(item, "country")]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    Some(Place {
        name: parts.join(" · "),
        latitude,
        longitude,
    })
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Get the current weather and forecast at `place`.
pub fn fetch(place: &Place) -> Result<Weather, WeatherError> {
    fetch_from_met_no(place).or_else(|_| fetch_from_wttr(place))
}

// ----- Met.no

fn fetch_from_met_no(place: &Place) -> Result<Weather, WeatherError> {
    let json = get_json(&format!(
        "https://api.met.no/weatherapi/locationforecast/2.0/compact?lat={:.4}&lon={:.4}",
        place.latitude, place.longitude
    ))?;
    from_met_no(&json, place, Utc::now()).ok_or(WeatherError::Unreadable)
}

/// What one day adds up to.
#[derive(Debug, PartialEq)]
struct DayTally {
    low: f32,
    high: f32,
    wind_max: f32,
    rain_chance: Option<u8>,
    /// Weighted number of times each condition was forecast.
    conditions: BTreeMap<String, usize>,
}

impl Default for DayTally {
    /// An empty tally takes any reading as its minimum and maximum, whatever
    /// the sign of the temperature: starting from 0 would freeze a winter low
    /// at 0° and a summer high at 0°.
    fn default() -> Self {
        DayTally {
            low: f32::MAX,
            high: f32::MIN,
            wind_max: 0.0,
            rain_chance: None,
            conditions: BTreeMap::new(),
        }
    }
}

impl DayTally {
    fn add(
        &mut self,
        temperature: f32,
        wind: f32,
        rain_chance: Option<u8>,
        condition: &str,
        weight: usize,
    ) {
        self.low = self.low.min(temperature);
        self.high = self.high.max(temperature);
        self.wind_max = self.wind_max.max(wind);
        self.rain_chance = self.rain_chance.max(rain_chance);
        *self.conditions.entry(condition.to_string()).or_default() += weight;
    }

    /// The condition forecast most often that day; ties go to the rougher weather.
    fn condition(&self) -> String {
        self.conditions
            .iter()
            .max_by_key(|(condition, count)| (*count, severity(condition)))
            .map(|(condition, _)| condition.clone())
            .unwrap_or_default()
    }
}

/// How rough a condition is, from clear skies to thunderstorms.
fn severity(condition: &str) -> u8 {
    if condition.contains("雷") {
        5
    } else if condition.contains("大") || condition.contains("强") || condition.contains("暴") {
        4
    } else if condition.contains("雪") || condition.contains("雨") {
        3
    } else if condition.contains("雾") || condition.contains("霾") || condition.contains("阴") {
        2
    } else if condition.contains("云") {
        1
    } else {
        0
    }
}

/// The reading closest to a given time: temperature, wind, direction, humidity and symbol.
struct Reading {
    temperature: f32,
    wind: f32,
    from: Option<f32>,
    humidity: Option<u8>,
    symbol: Option<String>,
}

fn from_met_no(json: &Value, place: &Place, now: DateTime<Utc>) -> Option<Weather> {
    let series = json.pointer("/properties/timeseries")?.as_array()?;
    let wind_unit = json
        .pointer("/properties/meta/units/wind_speed")
        .and_then(Value::as_str)
        .unwrap_or("m/s");
    let today = now.with_timezone(&chrono::Local).date_naive();
    let mut tallies: BTreeMap<Date, DayTally> = BTreeMap::new();
    // Entries come in UTC, one an hour; the one closest in time to `now`
    // stands for "now" (a tie goes to the later one).
    let mut current: Option<(u64, Reading)> = None;
    for entry in series {
        let time = entry
            .get("time")
            .and_then(Value::as_str)
            .and_then(|time| DateTime::parse_from_rfc3339(time).ok())
            .map(|time| time.with_timezone(&Utc))?;
        let details = &entry["data"]["instant"]["details"];
        let (temperature, wind) = (
            number(details.get("air_temperature"))?,
            number(details.get("wind_speed"))?,
        );
        let (temperature, mut wind) = (temperature as f32, wind as f32);
        if wind_unit != "m/s" {
            wind /= 3.6;
        }
        let symbol = entry
            .pointer("/data/next_6_hours/summary/symbol_code")
            .or_else(|| entry.pointer("/data/next_1_hours/summary/symbol_code"))
            .and_then(Value::as_str);
        let reading = Reading {
            temperature,
            wind,
            from: number(details.get("wind_from_direction")).map(|v| v as f32),
            humidity: number(details.get("relative_humidity")).map(|v| v as u8),
            symbol: symbol.map(str::to_string),
        };
        let local = time.with_timezone(&chrono::Local);
        let day = local.date_naive();
        if day < today || day > today + chrono::Duration::days(6) {
            continue;
        }
        // Weather during the day decides how the day is described.
        let weight = if (8..20).contains(&local.hour()) {
            2
        } else {
            1
        };
        let condition = symbol.map(met_no_condition).unwrap_or_default();
        let rain_chance =
            number(entry.pointer("/data/next_6_hours/details/probability_of_precipitation"))
                .map(|v| v as u8);
        tallies
            .entry(day)
            .or_default()
            .add(temperature, wind, rain_chance, &condition, weight);
        let distance = (time - now).num_milliseconds().unsigned_abs();
        if current.as_ref().is_none_or(|(best, _)| distance <= *best) {
            current = Some((distance, reading));
        }
    }
    let (_, reading) = current?;
    let today_tally = tallies.get(&today);
    let condition = reading
        .symbol
        .as_deref()
        .map(met_no_condition)
        .or_else(|| today_tally.map(DayTally::condition))
        .filter(|condition| !condition.is_empty())
        .unwrap_or_else(|| "未知".to_string());
    Some(Weather {
        place: place.clone(),
        temperature_c: reading.temperature,
        condition: condition.clone(),
        feels_like_c: feels_like(reading.temperature, reading.wind, reading.humidity),
        humidity: reading.humidity,
        wind: reading
            .from
            .map(|from| format!("{}风 {} 级", wind_direction(from), beaufort(reading.wind))),
        advisories: advisories(&condition, today_tally),
        days: tallies
            .into_iter()
            .map(|(date, tally)| ForecastDay {
                date,
                low_c: tally.low,
                high_c: tally.high,
                condition: tally.condition(),
                rain_chance: tally.rain_chance,
            })
            .collect(),
        fetched_at: now,
    })
}

fn met_no_condition(code: &str) -> String {
    let base = code.split('_').next().unwrap_or(code);
    match base {
        "clearsky" => "晴",
        "fair" => "晴间多云",
        "partlycloudy" => "多云",
        "cloudy" => "阴",
        "fog" => "雾",
        "lightrain" => "小雨",
        "rain" => "中雨",
        "heavyrain" => "大雨",
        "lightrainshowers" => "小阵雨",
        "rainshowers" => "阵雨",
        "heavyrainshowers" => "强阵雨",
        "lightsnow" => "小雪",
        "snow" => "中雪",
        "heavysnow" => "大雪",
        "lightsnowshowers" => "小阵雪",
        "snowshowers" => "阵雪",
        "heavysnowshowers" => "强阵雪",
        "lightsleet" => "小雨夹雪",
        "sleet" => "雨夹雪",
        "heavysleet" => "大雨夹雪",
        "lightrainandthunder" => "雷阵雨",
        "rainandthunder" => "雷阵雨",
        "heavyrainandthunder" => "强雷阵雨",
        "thunderstorm" => "雷阵雨",
        "heavythunderstorm" => "强雷阵雨",
        other => other,
    }
    .to_string()
}

/// How warm it feels: wind chill when it is cold and windy, a little warmer
/// than the thermometer when it is hot and humid, otherwise the temperature.
fn feels_like(temperature: f32, wind: f32, humidity: Option<u8>) -> f32 {
    if temperature <= 10.0 && wind >= 1.3 {
        let power = wind.powf(0.16);
        (13.12 + 0.6215 * f64::from(temperature) - 11.37 * f64::from(power)
            + 0.3965 * f64::from(temperature) * f64::from(power)) as f32
    } else if temperature >= 27.0 {
        temperature
            + humidity.map_or(0.0, |humidity| {
                f32::from(humidity.saturating_sub(40)) * 0.06
            })
    } else {
        temperature
    }
}

// ----- wttr.in

fn fetch_from_wttr(place: &Place) -> Result<Weather, WeatherError> {
    let json = get_json(&format!(
        "https://wttr.in/{:.4},{:.4}?format=j1&lang=zh",
        place.latitude, place.longitude
    ))?;
    from_wttr(&json, place, Utc::now()).ok_or(WeatherError::Unreadable)
}

fn from_wttr(json: &Value, place: &Place, now: DateTime<Utc>) -> Option<Weather> {
    let current = json.pointer("/current_condition/0")?;
    let zh = |value: &Value| {
        value
            .pointer("/lang_zh/0/value")
            .and_then(Value::as_str)
            .map(str::to_string)
    };
    let condition = zh(current)
        .filter(|condition| !condition.is_empty())
        .unwrap_or_else(|| "未知".to_string());
    let temperature = number(current.get("temp_C"))? as f32;
    let wind_kmh = number(current.get("windspeedKmph")).unwrap_or(0.0) as f32;
    let today = now.with_timezone(&chrono::Local).date_naive();
    let days: Vec<ForecastDay> = json
        .get("weather")?
        .as_array()?
        .iter()
        .filter_map(|day| {
            let date = Date::parse_from_str(day.get("date")?.as_str()?, "%Y-%m-%d").ok()?;
            let hourly = day.get("hourly")?.as_array()?;
            let mut tally = DayTally::default();
            for (index, hour) in hourly.iter().enumerate() {
                // Eight readings a day, three hours apart; the second to seventh are daytime.
                let weight = if (1..7).contains(&index) { 2 } else { 1 };
                let rain_chance = number(hour.get("chanceofrain")).map(|v| v as u8);
                tally.add(0.0, 0.0, rain_chance, &zh(hour).unwrap_or_default(), weight);
            }
            Some(ForecastDay {
                date,
                low_c: number(day.get("mintempC"))? as f32,
                high_c: number(day.get("maxtempC"))? as f32,
                condition: tally.condition(),
                rain_chance: tally.rain_chance,
            })
        })
        .filter(|day| day.date >= today)
        .take(7)
        .collect();
    let today_tally = days.first().map(|day| DayTally {
        low: day.low_c,
        high: day.high_c,
        wind_max: wind_kmh / 3.6,
        ..DayTally::default()
    });
    Some(Weather {
        place: place.clone(),
        temperature_c: temperature,
        condition: condition.clone(),
        feels_like_c: feels_like(
            temperature,
            wind_kmh / 3.6,
            number(current.get("humidity")).map(|v| v as u8),
        ),
        humidity: number(current.get("humidity")).map(|v| v as u8),
        wind: current
            .get("winddir16Point")
            .and_then(Value::as_str)
            .map(|direction| format!("{}风 {} 级", compass(direction), beaufort(wind_kmh / 3.6))),
        advisories: advisories(&condition, today_tally.as_ref()),
        days,
        fetched_at: now,
    })
}

// ----- shared helpers

/// Eight compass points in Chinese, for the direction the wind blows *from*.
fn wind_direction(degrees: f32) -> &'static str {
    const POINTS: [&str; 8] = ["北", "东北", "东", "东南", "南", "西南", "西", "西北"];
    POINTS[((degrees + 22.5) / 45.0).rem_euclid(8.0) as usize % 8]
}

/// Hints for rough weather today, judged from the forecast alone. These are
/// not official warnings; they say when the day needs extra care.
fn advisories(condition: &str, today: Option<&DayTally>) -> Vec<String> {
    let mut advisories = Vec::new();
    if condition.contains("大雨") || condition.contains("强阵雨") {
        advisories.push("强降雨：出门带伞，远离积水路段".to_string());
    }
    if condition.contains("大雪") || condition.contains("强阵雪") {
        advisories.push("强降雪：路面湿滑，注意出行安全".to_string());
    }
    if condition.contains("雷") {
        advisories.push("雷雨天气：避免在空旷处停留".to_string());
    }
    if let Some(tally) = today {
        if tally.wind_max >= 13.9 {
            advisories.push("大风：风力可达 7 级以上，注意防风".to_string());
        }
        if tally.high >= 35.0 {
            advisories.push("高温：最高气温可达 35℃ 以上，注意防暑".to_string());
        }
        if tally.low <= -10.0 {
            advisories.push("严寒：最低气温低于 -10℃，注意保暖".to_string());
        }
    }
    advisories
}

/// The Beaufort number of a wind speed in m/s.
fn beaufort(speed: f32) -> u8 {
    const LIMITS: [f32; 13] = [
        0.3,
        1.6,
        3.4,
        5.5,
        8.0,
        10.8,
        13.9,
        17.2,
        20.8,
        24.5,
        28.5,
        32.7,
        f32::MAX,
    ];
    LIMITS.iter().position(|limit| speed < *limit).unwrap_or(12) as u8
}

/// wttr.in's sixteen compass points, narrowed to the eight used here.
fn compass(direction: &str) -> &'static str {
    match direction {
        "N" | "NNE" | "NNW" => "北",
        "NE" | "ENE" => "东北",
        "E" | "ESE" => "东",
        "SE" | "SSE" => "东南",
        "S" | "SSW" => "南",
        "SW" | "WSW" => "西南",
        "W" | "WNW" => "西",
        _ => "西北",
    }
}

/// An emoji for a Chinese weather description.
pub fn glyph(condition: &str) -> &'static str {
    if condition.contains("雷") {
        "⛈️"
    } else if condition.contains("雪") {
        "❄️"
    } else if condition.contains("雨") {
        "🌧️"
    } else if condition.contains("雾") || condition.contains("霾") {
        "🌫️"
    } else if condition.contains("阴") {
        "☁️"
    } else if condition.contains("云") {
        "⛅"
    } else if condition.contains("晴") {
        "☀️"
    } else {
        "🌤️"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn place() -> Place {
        Place {
            name: "北京".into(),
            latitude: 39.9,
            longitude: 116.4,
        }
    }

    #[test]
    fn conditions_and_glyphs() {
        assert_eq!(met_no_condition("heavyrainshowers_day"), "强阵雨");
        assert_eq!(met_no_condition("clearsky_night"), "晴");
        assert_eq!(met_no_condition("somethingnew"), "somethingnew");
        assert_eq!(glyph("雷阵雨"), "⛈️");
        assert_eq!(glyph("晴间多云"), "⛅");
        assert_eq!(glyph("阴"), "☁️");
        assert_eq!(glyph("中雪"), "❄️");
    }

    #[test]
    fn wind_and_feels_like() {
        assert_eq!(wind_direction(0.0), "北");
        assert_eq!(wind_direction(90.0), "东");
        assert_eq!(wind_direction(225.0), "西南");
        assert_eq!(wind_direction(359.0), "北");
        assert_eq!(beaufort(0.1), 0);
        assert_eq!(beaufort(5.0), 3);
        assert_eq!(beaufort(40.0), 12);
        assert_eq!(compass("WNW"), "西");
        assert_eq!(compass("SE"), "东南");
        assert_eq!(
            feels_like(20.0, 5.0, None),
            20.0,
            "mild weather feels like itself"
        );
        assert!(feels_like(-5.0, 8.0, None) < -5.0, "cold wind chills");
        assert!(
            feels_like(32.0, 1.0, Some(80)) > 32.0,
            "humid heat feels hotter"
        );
    }

    #[test]
    fn advisories_for_rough_weather() {
        let hot_and_windy = DayTally {
            low: 36.0,
            high: 38.0,
            wind_max: 15.0,
            ..DayTally::default()
        };
        let hints = advisories("大雨", Some(&hot_and_windy));
        assert!(hints.iter().any(|h| h.contains("强降雨")));
        assert!(hints.iter().any(|h| h.contains("高温")));
        assert!(hints.iter().any(|h| h.contains("大风")));
        let freezing = DayTally {
            low: -12.0,
            high: -5.0,
            wind_max: 2.0,
            ..DayTally::default()
        };
        assert!(advisories("晴", Some(&freezing))
            .iter()
            .any(|h| h.contains("严寒")));
        assert!(advisories("多云", None).is_empty());
    }

    #[test]
    fn parses_a_wttr_reply() {
        let json: Value = serde_json::from_str(
            r#"{"current_condition":[{"temp_C":"4","FeelsLikeC":"1","humidity":"31","windspeedKmph":"14",
                "winddir16Point":"NW","lang_zh":[{"value":"多云"}]}],
               "weather":[{"date":"2026-12-01","maxtempC":"10","mintempC":"2",
                 "hourly":[{"chanceofrain":"10","lang_zh":[{"value":"多云"}]},{"chanceofrain":"80","lang_zh":[{"value":"小雨"}]},
                           {"chanceofrain":"10","lang_zh":[{"value":"多云"}]}]},
                {"date":"2026-12-02","maxtempC":"8","mintempC":"0",
                 "hourly":[{"chanceofrain":"10","lang_zh":[{"value":"多云"}]}]}]}"#,
        )
        .unwrap();
        let now = Utc.with_ymd_and_hms(2026, 12, 1, 4, 0, 0).unwrap();
        let weather = from_wttr(&json, &place(), now).unwrap();
        assert_eq!(weather.temperature_c, 4.0);
        assert_eq!(weather.humidity, Some(31));
        assert!(weather.wind.as_deref().unwrap().contains("西北风 3 级"));
        let day = &weather.days[0];
        assert_eq!((day.high_c, day.low_c), (10.0, 2.0));
        assert_eq!(day.rain_chance, Some(80));
        assert_eq!(day.condition, "多云");
    }

    #[test]
    fn parses_a_met_no_reply() {
        // Built like a real reply: hourly UTC entries with instant details and six-hour summaries.
        // Local noon, so that every entry within a few hours falls on the same local day
        // wherever the test runs.
        let now = chrono::Local
            .from_local_datetime(
                &chrono::Local::now()
                    .date_naive()
                    .and_hms_opt(12, 0, 0)
                    .unwrap(),
            )
            .unwrap()
            .with_timezone(&Utc);
        let entry = |hours_from_now: i64, temperature: f64, wind: f64, code: &str, rain: u8| {
            serde_json::json!({
                "time": (now + chrono::Duration::hours(hours_from_now)).to_rfc3339(),
                "data": {
                    "instant": { "details": {
                        "air_temperature": temperature, "wind_speed": wind,
                        "wind_from_direction": 315, "relative_humidity": 40 } },
                    "next_6_hours": {
                        "summary": { "symbol_code": code },
                        "details": { "probability_of_precipitation": rain } }
                }
            })
        };
        let readings: [(i64, f64, f64, &str, u8); 7] = [
            (-2, -1.0, 1.0, "clearsky_night", 0),
            (-1, 0.0, 2.0, "clearsky_night", 0),
            // The first entry at or after "now" stands for now.
            (1, 3.0, 5.0, "cloudy_day", 10),
            (2, 6.0, 2.0, "rain", 60),
            (3, 9.0, 2.0, "rain", 70),
            (20, 4.0, 1.0, "fair_day", 0),
            (44, 12.0, 1.0, "fair_day", 0),
        ];
        let series: Vec<Value> = readings
            .iter()
            .map(|(h, t, w, c, r)| entry(*h, *t, *w, c, *r))
            .collect();
        let json = serde_json::json!({
            "properties": { "meta": { "units": { "wind_speed": "m/s" } }, "timeseries": series }
        });
        let weather = from_met_no(&json, &place(), now).unwrap();
        let today = now.with_timezone(&chrono::Local).date_naive();
        assert_eq!(
            weather.temperature_c, 3.0,
            "the first entry at or after now"
        );
        assert_eq!(weather.condition, "阴");
        assert_eq!(weather.humidity, Some(40));
        assert!(weather.wind.as_deref().unwrap().contains("西北风"));
        assert_eq!(weather.days[0].date, today);
        // Each day shows the coldest and warmest of its own readings, even when
        // they are all above zero.
        let expected: BTreeMap<Date, (f32, f32)> = readings
            .iter()
            .map(|(hours, temperature, ..)| {
                (
                    (now + chrono::Duration::hours(*hours))
                        .with_timezone(&chrono::Local)
                        .date_naive(),
                    *temperature as f32,
                )
            })
            .filter(|(day, _)| *day >= today)
            .fold(BTreeMap::new(), |mut days, (day, temperature)| {
                let (low, high) = days.entry(day).or_insert((f32::MAX, f32::MIN));
                *low = low.min(temperature);
                *high = high.max(temperature);
                days
            });
        assert_eq!(weather.days.len(), expected.len());
        for day in &weather.days {
            assert_eq!((day.low_c, day.high_c), expected[&day.date]);
        }
        assert_eq!(weather.days[0].rain_chance, Some(70));
        // Two clear hours and two rainy hours tie: the rougher weather names the day.
        assert_eq!(weather.days[0].condition, "中雨");
        assert_eq!(
            weather.days.len(),
            3,
            "today and the two later days with readings"
        );
        assert_eq!(weather.days[1].condition, "晴间多云");
    }

    #[test]
    fn a_reply_without_usable_entries_is_none() {
        let json: Value = serde_json::from_str(r#"{"properties":{"timeseries":[]}}"#).unwrap();
        assert!(from_met_no(&json, &place(), Utc::now()).is_none());
        let results: Vec<Value> = serde_json::from_str(
            r#"[{"name":"北京","latitude":39.9,"longitude":116.4,"admin1":"北京市","country":"中国"},
                {"name":"Nowhere","latitude":1.0,"longitude":2.0}]"#,
        )
        .unwrap();
        let places: Vec<Place> = results.iter().filter_map(place_from_geocoding).collect();
        assert_eq!(places[0].name, "北京 · 北京市 · 中国");
        assert_eq!(places[1].name, "Nowhere");
    }

    /// Talks to the real services; run with `cargo test -p todo-core -- --ignored live`.
    #[test]
    #[ignore = "needs network access"]
    fn live_search_and_fetch() {
        // "厦门" is indexed as "厦门市": the search has to try the full name.
        let xiamen = search_places("厦门").expect("city search");
        assert!(xiamen.iter().any(|place| place.name.starts_with("厦门")));
        let places = search_places("杭州").expect("city search");
        assert!(!places.is_empty());
        let place = places
            .into_iter()
            .find(|place| place.name.starts_with("杭州"))
            .expect("Hangzhou in the results");
        let weather = fetch(&place).expect("weather");
        eprintln!(
            "{}：{}℃ {}，{:?}，{} 天预报",
            weather.place.name,
            weather.temperature_c,
            weather.condition,
            weather.wind,
            weather.days.len()
        );
        for day in &weather.days {
            eprintln!(
                "  {} {} {:?} {}℃ ~ {}℃",
                day.date, day.condition, day.rain_chance, day.low_c, day.high_c
            );
        }
        assert!(!weather.days.is_empty());
        assert!(!weather.condition.is_empty());
        assert!((-60.0..=60.0).contains(&weather.temperature_c));
    }
}
