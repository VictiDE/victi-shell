//! The weather widget's data: Open-Meteo (open-meteo.com: no account, no
//! key), asked only when `[widgets.weather]` says `enabled = true` and a
//! `location` is written (`WeatherConfig::allowed`) **and** a weather
//! widget is on an output that shows it. The place is never found out by
//! itself: a town is looked up through Open-Meteo's own place search, two
//! numbers are taken as latitude and longitude.
//!
//! `curl` does the asking (`--max-time 10`, https only), on a thread of its
//! own; what came back is kept in `$XDG_CACHE_HOME/victi-shell/weather.json`
//! and asked again after [`EVERY`]; a failure is said in the log and tried
//! again after [`RETRY`], the last figures kept meanwhile. The widgets are
//! told `wx.temp`, `wx.sky`, `wx.place` and `wx.more`.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use victi_config::{WeatherConfig, WeatherUnits};

use crate::feed::Feed;
use crate::say;

/// How old the figures may be before they are asked for again.
pub const EVERY: Duration = Duration::from_secs(30 * 60);
/// After a failure.
pub const RETRY: Duration = Duration::from_secs(5 * 60);

/// Where the weather is asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    Coords(f64, f64),
    Name(String),
}

/// A location as it is written: "52.52, 13.41" (or with a space only) is a
/// latitude and a longitude; anything else a place's name.
pub fn place_of(location: &str) -> Option<Place> {
    let t = location.trim();
    if t.is_empty() {
        return None;
    }
    let parts: Vec<&str> = t.split([',', ' ']).filter(|p| !p.is_empty()).collect();
    if let [a, b] = parts.as_slice()
        && let (Ok(lat), Ok(lon)) = (a.parse::<f64>(), b.parse::<f64>())
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
    {
        return Some(Place::Coords(lat, lon));
    }
    Some(Place::Name(t.to_owned()))
}

fn escape(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn geocode_url(name: &str) -> String {
    format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=en&format=json",
        escape(name)
    )
}

pub fn forecast_url(lat: f64, lon: f64, units: WeatherUnits) -> String {
    let mut u = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat:.4}&longitude={lon:.4}\
         &current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m&timezone=auto"
    );
    if units == WeatherUnits::Imperial {
        u.push_str("&temperature_unit=fahrenheit&wind_speed_unit=mph");
    }
    u
}

/// The first place the search found: latitude, longitude, and its name
/// with its country.
pub fn read_geocode(text: &str) -> Option<(f64, f64, String)> {
    let v: Value = serde_json::from_str(text).ok()?;
    let r = v.get("results")?.get(0)?;
    let lat = r.get("latitude")?.as_f64()?;
    let lon = r.get("longitude")?.as_f64()?;
    let name = r.get("name").and_then(Value::as_str).unwrap_or("");
    let country = r.get("country").and_then(Value::as_str).unwrap_or("");
    let label = if country.is_empty() {
        name.to_owned()
    } else {
        format!("{name}, {country}")
    };
    Some((lat, lon, label))
}

/// The sky, from the WMO weather code Open-Meteo gives.
pub fn sky(code: i64) -> &'static str {
    match code {
        0 => "Clear",
        1 => "Mostly clear",
        2 => "Partly cloudy",
        3 => "Overcast",
        45 | 48 => "Fog",
        51 | 53 | 55 => "Drizzle",
        56 | 57 => "Freezing drizzle",
        61 | 63 => "Rain",
        65 => "Heavy rain",
        66 | 67 => "Freezing rain",
        71 | 73 => "Snow",
        75 => "Heavy snow",
        77 => "Snow grains",
        80..=82 => "Showers",
        85 | 86 => "Snow showers",
        95 => "Thunderstorm",
        96 | 99 => "Thunderstorm with hail",
        _ => "",
    }
}

/// What the widgets show, from a forecast's `current`.
#[derive(Debug, Clone, PartialEq)]
pub struct Now {
    pub temp: String,
    pub sky: String,
    pub more: String,
}

pub fn read_forecast(text: &str, units: WeatherUnits) -> Option<Now> {
    let v: Value = serde_json::from_str(text).ok()?;
    let c = v.get("current")?;
    let t = c.get("temperature_2m")?.as_f64()?;
    let code = c.get("weather_code").and_then(Value::as_i64).unwrap_or(-1);
    let feels = c.get("apparent_temperature").and_then(Value::as_f64);
    let wind = c.get("wind_speed_10m").and_then(Value::as_f64);
    let wind_unit = if units == WeatherUnits::Imperial { "mph" } else { "km/h" };
    let mut more = Vec::new();
    if let Some(f) = feels {
        more.push(format!("feels {}°", f.round() as i64));
    }
    if let Some(w) = wind {
        more.push(format!("wind {} {wind_unit}", w.round() as i64));
    }
    Some(Now {
        temp: format!("{}°", t.round() as i64),
        sky: sky(code).to_owned(),
        more: more.join(" · "),
    })
}

/// What the widgets are told.
pub fn lines(now: &Now, place: &str) -> Vec<String> {
    vec![
        format!("text wx.temp {}", say::one_line(&now.temp)),
        format!("text wx.sky {}", say::one_line(&now.sky)),
        format!("text wx.place {}", say::one_line(place)),
        format!("text wx.more {}", say::one_line(&now.more)),
    ]
}

/// Asks with curl: https only, 10 s at most, nothing on standard error.
fn fetch(url: &str) -> Result<String, String> {
    let out = Command::new("curl")
        .args(["-sSf", "--proto", "=https", "--max-time", "10", url])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run curl: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "curl: {} {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    String::from_utf8(out.stdout).map_err(|_| "not text".into())
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The kept figures, if they are for this place and these units.
fn cached(path: &Option<PathBuf>, c: &WeatherConfig) -> Option<(u64, Now, String)> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(path.as_ref()?).ok()?).ok()?;
    if v["location"].as_str()? != c.location.trim() || v["imperial"].as_bool()? != (c.units == WeatherUnits::Imperial) {
        return None;
    }
    Some((
        v["at"].as_u64()?,
        Now {
            temp: v["temp"].as_str()?.to_owned(),
            sky: v["sky"].as_str()?.to_owned(),
            more: v["more"].as_str()?.to_owned(),
        },
        v["place"].as_str()?.to_owned(),
    ))
}

fn keep(path: &Option<PathBuf>, c: &WeatherConfig, now: &Now, place: &str) {
    let Some(p) = path else { return };
    let v = json!({
        "location": c.location.trim(), "imperial": c.units == WeatherUnits::Imperial, "at": now_secs(),
        "temp": now.temp, "sky": now.sky, "more": now.more, "place": place,
    });
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = crate::dock::write_atomic(p, &v.to_string());
}

/// Asks for the weather once: the place first if it is a name.
fn ask(c: &WeatherConfig) -> Result<(Now, String), String> {
    let (lat, lon, label) = match place_of(&c.location).ok_or("no location")? {
        Place::Coords(lat, lon) => (lat, lon, c.location.trim().to_owned()),
        Place::Name(n) => read_geocode(&fetch(&geocode_url(&n))?).ok_or_else(|| format!("no place called \"{n}\""))?,
    };
    let now =
        read_forecast(&fetch(&forecast_url(lat, lon, c.units))?, c.units).ok_or("an answer without the weather")?;
    Ok((now, label))
}

/// The thread that asks, told what the settings are and whether a weather
/// widget is shown now.
pub struct Weather {
    tx: Sender<(WeatherConfig, bool)>,
}

impl Weather {
    pub fn start(feed: Arc<Feed>, cache: Option<PathBuf>) -> Weather {
        let (tx, rx) = mpsc::channel::<(WeatherConfig, bool)>();
        std::thread::Builder::new()
            .name("weather".into())
            .spawn(move || {
                let mut config = WeatherConfig::default();
                let mut wanted = false;
                let mut next: Option<SystemTime> = None;
                loop {
                    let wait = match (config.allowed() && wanted, next) {
                        (false, _) => None,
                        (true, None) => Some(Duration::ZERO),
                        (true, Some(t)) => Some(t.duration_since(SystemTime::now()).unwrap_or(Duration::ZERO)),
                    };
                    let heard = match wait {
                        None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                        Some(d) => rx.recv_timeout(d),
                    };
                    match heard {
                        Ok((c, w)) => {
                            if c != config {
                                next = None;
                                if !c.allowed() {
                                    feed.set(Vec::new());
                                }
                            }
                            config = c;
                            wanted = w;
                            continue;
                        }
                        Err(RecvTimeoutError::Disconnected) => return,
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                    if !(config.allowed() && wanted) {
                        continue;
                    }
                    if let Some((at, now, place)) = cached(&cache, &config) {
                        let age = now_secs().saturating_sub(at);
                        feed.set(lines(&now, &place));
                        if age < EVERY.as_secs() {
                            next = Some(SystemTime::now() + EVERY - Duration::from_secs(age));
                            continue;
                        }
                    }
                    match ask(&config) {
                        Ok((now, place)) => {
                            feed.set(lines(&now, &place));
                            keep(&cache, &config, &now, &place);
                            next = Some(SystemTime::now() + EVERY);
                        }
                        Err(e) => {
                            eprintln!("victi-shell: weather: {e}; asked again in 5 minutes");
                            next = Some(SystemTime::now() + RETRY);
                        }
                    }
                }
            })
            .expect("the weather's thread");
        Weather { tx }
    }

    /// The settings now, and whether a weather widget is shown somewhere.
    pub fn set(&self, config: WeatherConfig, wanted: bool) {
        let _ = self.tx.send((config, wanted));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_location_is_two_numbers_or_a_name() {
        assert_eq!(place_of("52.52, 13.41"), Some(Place::Coords(52.52, 13.41)));
        assert_eq!(place_of(" -33.9 151.2 "), Some(Place::Coords(-33.9, 151.2)));
        assert_eq!(place_of("Berlin"), Some(Place::Name("Berlin".into())));
        assert_eq!(place_of("95, 10"), Some(Place::Name("95, 10".into())));
        assert_eq!(place_of("  "), None);
    }

    #[test]
    fn the_questions_are_https_and_say_only_the_place() {
        assert_eq!(
            geocode_url("São Paulo"),
            "https://geocoding-api.open-meteo.com/v1/search?name=S%C3%A3o%20Paulo&count=1&language=en&format=json"
        );
        let u = forecast_url(52.52, 13.41, WeatherUnits::Metric);
        assert!(u.starts_with("https://api.open-meteo.com/v1/forecast?latitude=52.5200&longitude=13.4100&current="));
        assert!(!u.contains("fahrenheit"));
        assert!(
            forecast_url(1.0, 2.0, WeatherUnits::Imperial)
                .ends_with("&temperature_unit=fahrenheit&wind_speed_unit=mph")
        );
    }

    #[test]
    fn answers_are_read() {
        let g = r#"{"results":[{"name":"Berlin","latitude":52.52437,"longitude":13.41053,"country":"Germany"}]}"#;
        assert_eq!(read_geocode(g), Some((52.52437, 13.41053, "Berlin, Germany".into())));
        assert_eq!(read_geocode(r#"{"generationtime_ms":0.1}"#), None);
        let f = r#"{"current":{"time":"2026-12-01T12:00","temperature_2m":3.6,"apparent_temperature":-0.4,
                    "relative_humidity_2m":80,"weather_code":3,"wind_speed_10m":14.2}}"#;
        let now = read_forecast(f, WeatherUnits::Metric).unwrap();
        assert_eq!(
            now,
            Now {
                temp: "4°".into(),
                sky: "Overcast".into(),
                more: "feels 0° · wind 14 km/h".into()
            }
        );
        assert!(read_forecast("not json", WeatherUnits::Metric).is_none());
        assert_eq!(sky(95), "Thunderstorm");
        let l = lines(&now, "Berlin, Germany");
        assert_eq!(l[0], "text wx.temp 4°");
        assert_eq!(l[2], "text wx.place Berlin, Germany");
    }

    #[test]
    fn kept_figures_are_only_for_the_same_place_and_units() {
        let dir = tempfile::tempdir().unwrap();
        let path = Some(dir.path().join("weather.json"));
        let c = WeatherConfig {
            enabled: true,
            location: "Berlin".into(),
            units: WeatherUnits::Metric,
        };
        let now = Now {
            temp: "4°".into(),
            sky: "Overcast".into(),
            more: String::new(),
        };
        keep(&path, &c, &now, "Berlin, Germany");
        let (_, back, place) = cached(&path, &c).unwrap();
        assert_eq!((back, place.as_str()), (now, "Berlin, Germany"));
        let other = WeatherConfig {
            location: "Paris".into(),
            ..c.clone()
        };
        assert!(cached(&path, &other).is_none());
        let f = WeatherConfig {
            units: WeatherUnits::Imperial,
            ..c
        };
        assert!(cached(&path, &f).is_none());
    }
}
