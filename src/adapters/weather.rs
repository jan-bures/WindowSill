use super::http::{self, Error::Failed, HttpClient, Result};
use serde_json::{Value, json};
#[derive(Clone, Debug)]
pub struct HourForecast {
    pub time: String,
    pub temp: String,
    pub temp_val: f32,
    pub weather_code: u64,
    pub precip_prob: Option<u32>,
    pub is_day: bool,
}
#[derive(Clone, Debug)]
pub struct DayForecast {
    pub label: String,
    pub weather_code: u64,
    pub low: String,
    pub high: String,
    pub low_val: f32,
    pub high_val: f32,
    pub precip_prob: Option<u32>,
}
#[derive(Clone)]
pub struct Forecast {
    pub city: String,
    pub temp: String,
    pub temp_val: f32,
    pub condition: &'static str,
    pub range: String,
    pub model: u64,
    pub weather_code: u64,
    pub is_day: bool,
    pub fahrenheit: bool,
    pub feels_like: Option<String>,
    pub humidity: Option<u32>,
    pub wind: Option<String>,
    pub uv_index: Option<u32>,
    pub sunrise: Option<String>,
    pub sunset: Option<String>,
    pub hours: Vec<(String, String)>,
    pub hourly_detail: Vec<HourForecast>,
    pub days: Vec<DayForecast>,
    pub valid_until: u64,
}
fn coords(city: &Value) -> Result<(f64, f64)> {
    let lat = city["latitude"]
        .as_f64()
        .filter(|n| n.abs() <= 90.)
        .ok_or(Failed)?;
    let lon = city["longitude"]
        .as_f64()
        .filter(|n| n.abs() <= 180.)
        .ok_or(Failed)?;
    Ok((lat, lon))
}
pub fn search(client: &dyn HttpClient, query: &str) -> Result<Vec<Value>> {
    let q = query.trim();
    if q.is_empty() || q.len() > 256 || q.chars().any(char::is_control) {
        return Err(Failed);
    }
    let url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=6&language=en&format=json",
        http::encode(q)
    );
    let raw = http::json(client, &url, None)?;
    let mut cities = vec![];
    for row in raw["results"].as_array().into_iter().flatten().take(6) {
        let Ok((lat, lon)) = coords(row) else {
            continue;
        };
        let text = |key: &str| {
            row[key]
                .as_str()
                .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
        };
        let (Some(name), Some(country), Some(zone)) =
            (text("name"), text("country"), text("timezone"))
        else {
            continue;
        };
        let region = text("admin1").unwrap_or("—");
        cities.push(json!({
            "name":name,"label":format!("{name} · {region} · {country} · {zone}"),
            "latitude":lat,"longitude":lon,"timezone":zone
        }));
    }
    Ok(cities)
}
pub fn destination(g: &Value) -> Result<String> {
    let (lat, lon) = coords(&g["city"])?;
    let unit = if g["fahrenheit"] == true {
        "fahrenheit"
    } else {
        "celsius"
    };
    Ok(format!(
        "https://open-meteo.com/en/docs#latitude={lat}&longitude={lon}&hourly=temperature_2m&daily=temperature_2m_max,temperature_2m_min&timezone=auto&temperature_unit={unit}"
    ))
}
fn condition(code: u64) -> &'static str {
    match code {
        0 => "Clear",
        1 => "Mostly clear",
        2 => "Partly cloudy",
        3 => "Overcast",
        45 | 48 => "Fog",
        51..=57 => "Drizzle",
        61..=67 => "Rain",
        71..=77 => "Snow",
        80..=82 => "Showers",
        85 | 86 => "Snow showers",
        95..=99 => "Thunderstorms",
        _ => "Unknown",
    }
}
fn degrees(v: &Value, f: bool) -> Result<String> {
    let t = temp_number(v, f)?;
    Ok(format!("{:.0}°", t))
}
fn temp_number(v: &Value, f: bool) -> Result<f32> {
    let t = v.as_f64().filter(|n| n.abs() < 150.).ok_or(Failed)?;
    Ok((if f { t * 1.8 + 32. } else { t }) as f32)
}
fn compass(deg: f64) -> &'static str {
    const DIRS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    let idx = (((deg.rem_euclid(360.) + 22.5) / 45.) as usize) % 8;
    DIRS[idx]
}
fn weekday_label(iso_date: &str, index: usize) -> String {
    if index == 0 {
        return "Today".into();
    }
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let mut parts = iso_date.split('-');
    if let (Some(y), Some(m), Some(d)) = (
        parts.next().and_then(|s| s.parse::<i32>().ok()),
        parts.next().and_then(|s| s.parse::<i32>().ok()),
        parts.next().and_then(|s| s.parse::<i32>().ok()),
    ) && (1..=12).contains(&m)
        && (1..=31).contains(&d)
    {
        // Sakamoto's algorithm: 0 = Sunday .. 6 = Saturday.
        const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let y = if m < 3 { y - 1 } else { y };
        let dow = ((y + y / 4 - y / 100 + y / 400 + T[(m - 1) as usize] + d) % 7 + 7) % 7;
        return DAYS[dow as usize].into();
    }
    format!("Day {}", index + 1)
}
pub fn forecast(client: &dyn HttpClient, g: &Value, now: u64) -> Result<Forecast> {
    let city = &g["city"];
    let (lat, lon) = coords(city)?;
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,wind_direction_10m,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,uv_index_max,sunrise,sunset&hourly=temperature_2m,weather_code,precipitation_probability,is_day&timezone=auto&forecast_days=6"
    );
    let raw = http::json(client, &url, None)?;
    let offset = raw["utc_offset_seconds"]
        .as_i64()
        .filter(|n| n.unsigned_abs() <= 50400)
        .ok_or(Failed)?;
    let parse = |v: &Value| http::timestamp(v.as_str()?)?.checked_add_signed(-offset);
    let current = &raw["current"];
    let daily = &raw["daily"];
    let hourly = &raw["hourly"];
    let model = parse(&current["time"]).ok_or(Failed)?;
    let times = hourly["time"].as_array().ok_or(Failed)?;
    let valid_until = (model + 7200).min(parse(times.last().ok_or(Failed)?).ok_or(Failed)? + 3600);
    if model > now + 300 || valid_until <= now || parse(&times[0]).ok_or(Failed)? > now {
        return Err(Failed);
    }
    let f = g["fahrenheit"] == true;
    let current_code = current["weather_code"].as_u64().ok_or(Failed)?;
    let is_day = current["is_day"].as_u64().is_none_or(|v| v != 0);
    let temp_val = temp_number(&current["temperature_2m"], f)?;

    let mut hours = vec![];
    let mut hourly_detail = vec![];
    for (i, t) in times.iter().enumerate() {
        if parse(t).ok_or(Failed)? <= now {
            continue;
        }
        let clock = t
            .as_str()
            .and_then(|s| s.get(11..16))
            .ok_or(Failed)?
            .to_string();
        let tv = temp_number(&hourly["temperature_2m"][i], f)?;
        let temp_str = format!("{:.0}°", tv);
        if hours.len() < 5 {
            hours.push((clock.clone(), temp_str.clone()));
        }
        hourly_detail.push(HourForecast {
            time: clock,
            temp: temp_str,
            temp_val: tv,
            weather_code: hourly["weather_code"][i].as_u64().unwrap_or(current_code),
            precip_prob: hourly["precipitation_probability"][i]
                .as_f64()
                .filter(|v| (0. ..=100.).contains(v))
                .map(|v| v.round() as u32),
            is_day: hourly["is_day"][i].as_u64().is_none_or(|v| v != 0),
        });
        if hourly_detail.len() == 8 {
            break;
        }
    }
    if hours.len() < 4 {
        return Err(Failed);
    }

    let feels_like = degrees(&current["apparent_temperature"], f).ok();
    let humidity = current["relative_humidity_2m"]
        .as_f64()
        .filter(|v| (0. ..=100.).contains(v))
        .map(|v| v.round() as u32);
    let wind = current["wind_speed_10m"]
        .as_f64()
        .filter(|v| v.is_finite() && *v >= 0. && *v < 400.)
        .map(|kmh| {
            let dir = current["wind_direction_10m"]
                .as_f64()
                .filter(|d| d.is_finite())
                .map(|d| format!(" {}", compass(d)))
                .unwrap_or_default();
            if f {
                format!("{:.0} mph{dir}", kmh * 0.621_371)
            } else {
                format!("{:.0} km/h{dir}", kmh)
            }
        });
    let uv_index = daily["uv_index_max"][0]
        .as_f64()
        .filter(|v| v.is_finite() && *v >= 0. && *v <= 20.)
        .map(|v| v.round() as u32);
    let clock_from_iso = |v: &Value| v.as_str().and_then(|s| s.get(11..16)).map(str::to_owned);
    let sunrise = clock_from_iso(&daily["sunrise"][0]);
    let sunset = clock_from_iso(&daily["sunset"][0]);

    let mut days = vec![];
    if let (Some(maxs), Some(mins)) = (
        daily["temperature_2m_max"].as_array(),
        daily["temperature_2m_min"].as_array(),
    ) {
        let dates = daily["time"].as_array();
        let count = maxs.len().min(mins.len()).min(6);
        for i in 0..count {
            let Ok(hi) = temp_number(&maxs[i], f) else {
                continue;
            };
            let Ok(lo) = temp_number(&mins[i], f) else {
                continue;
            };
            let label = dates
                .and_then(|d| d.get(i))
                .and_then(Value::as_str)
                .map(|s| weekday_label(s, i))
                .unwrap_or_else(|| {
                    if i == 0 {
                        "Today".into()
                    } else {
                        format!("Day {}", i + 1)
                    }
                });
            days.push(DayForecast {
                label,
                weather_code: daily["weather_code"][i].as_u64().unwrap_or(current_code),
                low: format!("{:.0}°", lo),
                high: format!("{:.0}°", hi),
                low_val: lo,
                high_val: hi,
                precip_prob: daily["precipitation_probability_max"][i]
                    .as_f64()
                    .filter(|v| (0. ..=100.).contains(v))
                    .map(|v| v.round() as u32),
            });
        }
    }

    Ok(Forecast {
        city: city["name"].as_str().ok_or(Failed)?.into(),
        temp: format!("{:.0}°{}", temp_val, if f { "F" } else { "C" }),
        temp_val,
        condition: condition(current_code),
        range: format!(
            "H {}   L {}",
            degrees(&daily["temperature_2m_max"][0], f)?,
            degrees(&daily["temperature_2m_min"][0], f)?
        ),
        model,
        weather_code: current_code,
        is_day,
        fahrenheit: f,
        feels_like,
        humidity,
        wind,
        uv_index,
        sunrise,
        sunset,
        hours,
        hourly_detail,
        days,
        valid_until,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use http::tests::Fake;
    #[test]
    fn chosen_city_and_units() {
        let rows=json!({"results":[{"name":"City","admin1":"West","country":"A","timezone":"UTC","latitude":1,"longitude":2},{"name":"City","admin1":"East","country":"B","timezone":"Etc/GMT","latitude":3,"longitude":4}]}).to_string();
        let matches = search(&Fake::new(&[(200, &rows)]), "City").unwrap();
        assert_ne!(matches[0]["label"], matches[1]["label"]);
        assert_eq!(degrees(&json!(20), true).unwrap(), "68°");
        assert_eq!(degrees(&json!(20), false).unwrap(), "20°");
        assert_eq!(weekday_label("2026-12-19", 0), "Today");
        assert_eq!(weekday_label("2026-12-20", 1), "Sun");
        assert_eq!(weekday_label("2026-12-21", 2), "Mon");
        assert_eq!(compass(315.), "NW");
        let g = json!({"city":matches[0]});
        assert!(matches!(
            forecast(&Fake::new(&[(429, "")]), &g, 0),
            Err(http::Error::Throttle(Some(47)))
        ));
        assert!(forecast(&Fake::new(&[]), &Value::Null, 0).is_err());
        let raw = json!({
            "utc_offset_seconds": 3600,
            "current": {
                "time": http::utc(7200),
                "weather_code": 1,
                "temperature_2m": 4,
                "apparent_temperature": 1.4,
                "relative_humidity_2m": 78,
                "wind_speed_10m": 12.2,
                "wind_direction_10m": 310,
                "is_day": 1
            },
            "daily": {
                "time": ["2026-12-19", "2026-12-20", "2026-12-21"],
                "weather_code": [1, 61, 3],
                "temperature_2m_max": [6, 5, 3],
                "temperature_2m_min": [2, 1, -1],
                "precipitation_probability_max": [10, 75, 20],
                "uv_index_max": [1.8, 0.9, 1.1],
                "sunrise": ["2026-12-19T07:54"],
                "sunset": ["2026-12-19T16:02"]
            },
            "hourly": {
                "time": (1..12).map(|i| http::utc(i * 3600)).collect::<Vec<_>>(),
                "temperature_2m": [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
                "weather_code": [1, 2, 3, 61, 61, 2, 1, 0, 0, 1, 2],
                "precipitation_probability": [0, 5, 20, 60, 40, 10, 0, 0, 0, 5, 10],
                "is_day": [1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0]
            }
        })
        .to_string();
        let f = Fake::new(&[(200, &raw), (200, &raw)]);
        let v = forecast(&f, &g, 3750).unwrap();
        assert_eq!((v.model, v.valid_until), (3600, 10800));
        assert_eq!(v.hours.len(), 5);
        assert_eq!(v.hourly_detail.len(), 8);
        assert_eq!(v.feels_like.as_deref(), Some("1°"));
        assert_eq!(v.humidity, Some(78));
        assert_eq!(v.wind.as_deref(), Some("12 km/h NW"));
        assert_eq!(v.uv_index, Some(2));
        assert_eq!(v.sunrise.as_deref(), Some("07:54"));
        assert_eq!(v.sunset.as_deref(), Some("16:02"));
        assert_eq!(v.days.len(), 3);
        assert_eq!(v.days[0].label, "Today");
        assert_eq!(v.days[1].label, "Sun");
        assert_eq!(v.days[1].precip_prob, Some(75));
        assert!(forecast(&f, &g, 10800).is_err());
    }
}

unsafe extern "C" {
    fn fm_default_locale_info(country: *mut u16, zone: *mut u16) -> i32;
}
pub fn default_grant() -> Value {
    let mut country = [0; 4];
    let mut zone = [0; 128];
    let fahrenheit =
        unsafe { fm_default_locale_info(country.as_mut_ptr(), zone.as_mut_ptr()) } == 1;
    let string = |s: &[u16]| String::from_utf16_lossy(s.split(|c| *c == 0).next().unwrap());
    default_for(&string(&country), &string(&zone), fahrenheit)
}
fn default_for(country: &str, zone: &str, fahrenheit: bool) -> Value {
    // Country disambiguates Windows zones shared across national borders.
    let key = match (country, zone) {
        ("US" | "" | "XX", "Pacific Standard Time") => "US-P",
        ("US" | "" | "XX", "Mountain Standard Time") => "US-M",
        ("US" | "" | "XX", "Central Standard Time") => "US-C",
        ("US" | "" | "XX", "US Mountain Standard Time") => "US-AZ",
        ("US" | "" | "XX", "Alaskan Standard Time") => "US-AK",
        ("US" | "" | "XX", "Hawaiian Standard Time") => "US-HI",
        ("CA", "Pacific Standard Time") => "CA-P",
        ("AU", "W. Australia Standard Time") => "AU-W",
        (_, _) => country,
    };
    let (name, lat, lon, tz) = match key {
        "CZ" => ("Prague", 50.0755, 14.4378, "Europe/Prague"),
        "SK" => ("Bratislava", 48.1486, 17.1077, "Europe/Bratislava"),
        "DE" => ("Berlin", 52.52, 13.405, "Europe/Berlin"),
        "GB" => ("London", 51.5074, -0.1278, "Europe/London"),
        "FR" => ("Paris", 48.8566, 2.3522, "Europe/Paris"),
        "IE" => ("Dublin", 53.35, -6.26, "Europe/Dublin"),
        "NL" => ("Amsterdam", 52.37, 4.90, "Europe/Amsterdam"),
        "BE" => ("Brussels", 50.85, 4.35, "Europe/Brussels"),
        "LU" => ("Luxembourg", 49.61, 6.13, "Europe/Luxembourg"),
        "AT" => ("Vienna", 48.21, 16.37, "Europe/Vienna"),
        "CH" => ("Bern", 46.95, 7.45, "Europe/Zurich"),
        "PL" => ("Warsaw", 52.23, 21.01, "Europe/Warsaw"),
        "HU" => ("Budapest", 47.50, 19.04, "Europe/Budapest"),
        "RO" => ("Bucharest", 44.43, 26.10, "Europe/Bucharest"),
        "BG" => ("Sofia", 42.70, 23.32, "Europe/Sofia"),
        "HR" => ("Zagreb", 45.81, 15.98, "Europe/Zagreb"),
        "SI" => ("Ljubljana", 46.06, 14.51, "Europe/Ljubljana"),
        "RS" => ("Belgrade", 44.82, 20.46, "Europe/Belgrade"),
        "UA" => ("Kyiv", 50.45, 30.52, "Europe/Kyiv"),
        "LT" => ("Vilnius", 54.69, 25.28, "Europe/Vilnius"),
        "LV" => ("Riga", 56.95, 24.11, "Europe/Riga"),
        "EE" => ("Tallinn", 59.44, 24.75, "Europe/Tallinn"),
        "FI" => ("Helsinki", 60.17, 24.94, "Europe/Helsinki"),
        "SE" => ("Stockholm", 59.33, 18.07, "Europe/Stockholm"),
        "NO" => ("Oslo", 59.91, 10.75, "Europe/Oslo"),
        "DK" => ("Copenhagen", 55.68, 12.57, "Europe/Copenhagen"),
        "IS" => ("Reykjavík", 64.15, -21.94, "Atlantic/Reykjavik"),
        "ES" => ("Madrid", 40.42, -3.70, "Europe/Madrid"),
        "PT" => ("Lisbon", 38.72, -9.14, "Europe/Lisbon"),
        "IT" => ("Rome", 41.90, 12.50, "Europe/Rome"),
        "GR" => ("Athens", 37.98, 23.73, "Europe/Athens"),
        "TR" => ("Istanbul", 41.01, 28.98, "Europe/Istanbul"),
        "RU" => ("Moscow", 55.76, 37.62, "Europe/Moscow"),
        "US" => ("New York", 40.71, -74.01, "America/New_York"),
        "US-C" => ("Chicago", 41.88, -87.63, "America/Chicago"),
        "US-M" => ("Denver", 39.74, -104.99, "America/Denver"),
        "US-P" => ("Los Angeles", 34.05, -118.24, "America/Los_Angeles"),
        "US-AZ" => ("Phoenix", 33.45, -112.07, "America/Phoenix"),
        "US-AK" => ("Anchorage", 61.22, -149.90, "America/Anchorage"),
        "US-HI" => ("Honolulu", 21.31, -157.86, "Pacific/Honolulu"),
        "CA" => ("Toronto", 43.65, -79.38, "America/Toronto"),
        "CA-P" => ("Vancouver", 49.28, -123.12, "America/Vancouver"),
        "MX" => ("Mexico City", 19.43, -99.13, "America/Mexico_City"),
        "BR" => ("São Paulo", -23.55, -46.63, "America/Sao_Paulo"),
        "AR" => (
            "Buenos Aires",
            -34.60,
            -58.38,
            "America/Argentina/Buenos_Aires",
        ),
        "CL" => ("Santiago", -33.45, -70.67, "America/Santiago"),
        "CO" => ("Bogotá", 4.71, -74.07, "America/Bogota"),
        "PE" => ("Lima", -12.05, -77.04, "America/Lima"),
        "JP" => ("Tokyo", 35.68, 139.69, "Asia/Tokyo"),
        "KR" => ("Seoul", 37.57, 126.98, "Asia/Seoul"),
        "CN" => ("Beijing", 39.90, 116.41, "Asia/Shanghai"),
        "TW" => ("Taipei", 25.03, 121.57, "Asia/Taipei"),
        "HK" => ("Hong Kong", 22.32, 114.17, "Asia/Hong_Kong"),
        "SG" => ("Singapore", 1.35, 103.82, "Asia/Singapore"),
        "IN" => ("New Delhi", 28.61, 77.21, "Asia/Kolkata"),
        "TH" => ("Bangkok", 13.76, 100.50, "Asia/Bangkok"),
        "ID" => ("Jakarta", -6.21, 106.85, "Asia/Jakarta"),
        "MY" => ("Kuala Lumpur", 3.14, 101.69, "Asia/Kuala_Lumpur"),
        "PH" => ("Manila", 14.60, 120.98, "Asia/Manila"),
        "VN" => ("Hanoi", 21.03, 105.85, "Asia/Ho_Chi_Minh"),
        "IL" => ("Jerusalem", 31.77, 35.21, "Asia/Jerusalem"),
        "AE" => ("Dubai", 25.20, 55.27, "Asia/Dubai"),
        "SA" => ("Riyadh", 24.71, 46.68, "Asia/Riyadh"),
        "EG" => ("Cairo", 30.04, 31.24, "Africa/Cairo"),
        "ZA" => ("Cape Town", -33.92, 18.42, "Africa/Johannesburg"),
        "KE" => ("Nairobi", -1.29, 36.82, "Africa/Nairobi"),
        "NG" => ("Lagos", 6.52, 3.38, "Africa/Lagos"),
        "MA" => ("Casablanca", 33.57, -7.59, "Africa/Casablanca"),
        "AU" => ("Sydney", -33.87, 151.21, "Australia/Sydney"),
        "AU-W" => ("Perth", -31.95, 115.86, "Australia/Perth"),
        "NZ" => ("Auckland", -36.85, 174.76, "Pacific/Auckland"),
        _ => {
            return default_for(
                match zone {
                    "Central Europe Standard Time" => "CZ",
                    "W. Europe Standard Time" => "DE",
                    "Romance Standard Time" => "FR",
                    "Tokyo Standard Time" => "JP",
                    "Eastern Standard Time"
                    | "Pacific Standard Time"
                    | "Mountain Standard Time"
                    | "Central Standard Time" => "US",
                    "AUS Eastern Standard Time" => "AU",
                    _ => "GB",
                },
                zone,
                fahrenheit,
            );
        }
    };
    json!({"provider":"Weather","fahrenheit":fahrenheit,"city":{"name":name,"label":name,"latitude":lat,"longitude":lon,"timezone":tz}})
}
#[test]
fn regional_defaults() {
    for (country, zone, name) in [
        ("CZ", "", "Prague"),
        ("", "Central Europe Standard Time", "Prague"),
        ("SK", "Central Europe Standard Time", "Bratislava"),
        ("US", "Pacific Standard Time", "Los Angeles"),
        ("US", "Central Standard Time", "Chicago"),
        ("US", "Mountain Standard Time", "Denver"),
        ("US", "Eastern Standard Time", "New York"),
        ("JP", "", "Tokyo"),
        ("ZZ", "", "London"),
    ] {
        let g = default_for(country, zone, country == "US");
        assert_eq!(g["city"]["name"], name);
        assert_eq!(g["fahrenheit"], country == "US");
        assert!(destination(&g).is_ok());
    }
}
