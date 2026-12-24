//! Fetching and understanding the web sources.
use crate::Settings;
use resvg::usvg::roxmltree::{Document, Node};
use serde_json::Value;
use std::{fs, path::Path, thread, time::{Duration, Instant}};

pub type Res<T> = Result<T, Box<dyn std::error::Error>>;

pub const MAP_W: usize = 550;
pub const MAP_H: usize = 512;
/// Light, moderate and heavy rain.
pub const RAIN_SHADES: [u8; 3] = [136, 68, 0];
/// Warning areas listed first, because they are closest.
const NEARBY: [&str; 5] = ["Noord-Holland", "North Holland", "IJmuiden", "Marken", "IJsselmeer"];

pub struct Web {
    agent: ureq::Agent,
    from: Option<String>,
    save: Option<String>,
    start: Instant,
}

impl Web {
    pub fn new(from: Option<String>, save: Option<String>, contact: &str) -> Self {
        #[allow(deprecated)] // only says that it lacks post-quantum algorithms
        let _ = rustls::crypto::ring::default_provider().install_default();
        let agent = if contact.is_empty() { "kindle-screen/1.1".into() } else { format!("kindle-screen/1.1 ({contact})") };
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(40)))
            .user_agent(agent)
            .build()
            .into();
        Web { agent, from, save, start: Instant::now() }
    }

    fn get(&self, name: &str, url: &str) -> Res<Vec<u8>> {
        if let Some(dir) = &self.from {
            return Ok(fs::read(Path::new(dir).join(name))?);
        }
        // Only the forecast is worth a long wait; one slow extra must not hold up a whole place.
        let limit = if name == "weather.json" {
            Duration::from_secs(30)
        } else {
            Duration::from_secs(25).saturating_sub(self.start.elapsed()).clamp(Duration::from_secs(1), Duration::from_secs(12))
        };
        let asked = Instant::now();
        let body = self.agent.get(url).config().timeout_global(Some(limit)).build().call()?.body_mut().read_to_vec()?;
        if asked.elapsed().as_secs() >= 4 {
            println!("slow: {name} took {:.1} s", asked.elapsed().as_secs_f32());
        }
        if let Some(dir) = &self.save {
            fs::write(Path::new(dir).join(name), &body)?;
        }
        Ok(body)
    }

    fn json(&self, name: &str, url: &str) -> Res<Value> {
        Ok(serde_json::from_slice(&self.get(name, url)?)?)
    }
}

/// A local date and time.
#[derive(Clone, Copy, PartialEq)]
pub struct Time {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
}

impl Time {
    /// Reads "2026-12-23", "2026-12-23T23:45" or longer; anything after the minutes is ignored.
    pub fn parse(s: &str) -> Res<Time> {
        let part = |a: usize, b: usize| -> Res<i64> { Ok(s.get(a..b).ok_or("bad date")?.parse()?) };
        let (hour, minute) = if s.len() >= 16 { (part(11, 13)?, part(14, 16)?) } else { (0, 0) };
        Ok(Time { year: part(0, 4)?, month: part(5, 7)?, day: part(8, 10)?, hour, minute })
    }

    /// Days since 1970-01-01.
    pub fn days(&self) -> i64 {
        let y = if self.month <= 2 { self.year - 1 } else { self.year };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * ((self.month + 9) % 12) + 2) / 5 + self.day - 1;
        era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
    }

    pub fn minutes(&self) -> i64 {
        self.days() * 1440 + self.hour * 60 + self.minute
    }

    /// The opposite of `minutes`.
    pub fn from_minutes(m: i64) -> Time {
        let z = m.div_euclid(1440) + 719468;
        let (era, doe) = (z.div_euclid(146097), z.rem_euclid(146097));
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + (month <= 2) as i64;
        Time { year, month, day: doy - (153 * mp + 2) / 5 + 1, hour: m.rem_euclid(1440) / 60, minute: m.rem_euclid(60) }
    }

    pub fn weekday(&self) -> &'static str {
        ["Thursday", "Friday", "Saturday", "Sunday", "Monday", "Tuesday", "Wednesday"][self.days().rem_euclid(7) as usize]
    }

    pub fn month_name(&self) -> &'static str {
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]
            [(self.month as usize - 1).min(11)]
    }

    pub fn hm(&self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }
}

/// UTC minutes since 1970 of a time with an offset, such as 2026-12-24T20:40:26+00:00 or ...Z.
fn utc_minutes(s: &str) -> Res<i64> {
    let t = Time::parse(s)?.minutes();
    let zone = s.get(19..).unwrap_or("").trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match zone.as_bytes().first() {
        Some(sign @ (b'+' | b'-')) => {
            let m = zone.get(1..3).ok_or("bad zone")?.parse::<i64>()? * 60 + zone.get(4..6).ok_or("bad zone")?.parse::<i64>()?;
            if *sign == b'-' { -m } else { m }
        }
        _ => 0,
    };
    Ok(t - offset)
}

pub struct RainMap {
    pub time: String,
    /// "latest", "forecast" or "earlier".
    pub what: &'static str,
    /// MAP_W x MAP_H for the Netherlands, TILE x TILE around home elsewhere.
    pub grey: Vec<u8>,
}

/// Side of a RainViewer map. It shows 360/128 degrees of longitude.
pub const TILE: usize = 512;
pub const TILE_DEGREES: f64 = 360.0 / 128.0;

pub struct Data {
    pub weather: Value,
    pub radar: Option<Vec<(String, f64)>>,
    pub maps: Option<Vec<RainMap>>,
    /// Kind of warning and its areas, for warnings that have not expired.
    pub warnings: Option<Vec<(String, Vec<String>)>>,
    pub air: Option<Value>,
    pub news: Option<Vec<String>>,
    pub holidays: Option<Value>,
}

/// Every source except the weather is optional: one that fails is shown as not available.
fn optional<T>(name: &str, r: Res<T>) -> Option<T> {
    r.map_err(|e| eprintln!("{name} not available: {e}")).ok()
}

impl Data {
    pub fn load(web: &Web, s: &Settings) -> Res<Data> {
        let place = format!("latitude={}&longitude={}&timezone={}", s.lat, s.lon, s.timezone.replace('/', "%2F"));
        let query = format!(
            "api.open-meteo.com/v1/forecast?{place}&forecast_days=7&wind_speed_unit=kmh\
             &current=temperature_2m,apparent_temperature,weather_code,is_day,wind_speed_10m,wind_gusts_10m,wind_direction_10m\
             &hourly=temperature_2m,precipitation,wind_speed_10m,wind_gusts_10m,wind_direction_10m\
             &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_sum,wind_gusts_10m_max,sunrise,sunset\
             &minutely_15=precipitation,temperature_2m,wind_speed_10m,wind_gusts_10m,wind_direction_10m&forecast_minutely_15=25"
        );
        // Secure connections need a correct clock. The forecast is public, so when https
        // fails, plain http is still better than no weather.
        let weather = web.json("weather.json", &format!("https://{query}")).or_else(|e| {
            eprintln!("secure connection failed ({e}), trying plain http");
            web.json("weather.json", &format!("http://{query}"))
        })?;
        let local = Time::parse(weather["current"]["time"].as_str().ok_or("no time in forecast")?)?;
        let offset = weather["utc_offset_seconds"].as_i64().ok_or("no time zone in forecast")? / 60;
        let now = local.minutes() - offset;
        // All at once: one slow source then costs little.
        Ok(thread::scope(|t| {
            let radar = t.spawn(|| optional("radar", if s.dutch() { radar(web, s) } else { rain_austria(web, s, now, offset) }));
            let maps = t.spawn(|| optional("maps", if s.dutch() { rain_maps(web, offset) } else { rain_maps_europe(web, s, offset) }));
            let warnings = t.spawn(|| optional("warnings", warnings(web, s, now)));
            let air = t.spawn(|| optional(
                "air",
                web.json(
                    "air.json",
                    &format!(
                        "https://air-quality-api.open-meteo.com/v1/air-quality?{place}&forecast_days=1&current=european_aqi\
                         &hourly=uv_index,alder_pollen,birch_pollen,grass_pollen,mugwort_pollen,ragweed_pollen"
                    ),
                )
                .and_then(|v| if v["current"]["european_aqi"].is_number() { Ok(v) } else { Err("no data".into()) }),
            ));
            let news = t.spawn(|| optional("news", news(web, s)));
            let holidays = t.spawn(|| optional(
                "holidays",
                web.json("holidays.json", &format!("https://date.nager.at/api/v3/NextPublicHolidays/{}", s.country))
                    .and_then(|v| if v[0]["date"].is_string() { Ok(v) } else { Err("no data".into()) }),
            ));
            Data {
                radar: radar.join().ok().flatten(),
                maps: maps.join().ok().flatten(),
                warnings: warnings.join().ok().flatten(),
                air: air.join().ok().flatten(),
                news: news.join().ok().flatten(),
                holidays: holidays.join().ok().flatten(),
                weather,
            }
        }))
    }
}

/// Rain in mm per hour for the next 2 hours, from Buienradar.
fn radar(web: &Web, s: &Settings) -> Res<Vec<(String, f64)>> {
    let url = format!("https://gpsgadget.buienradar.nl/data/raintext?lat={}&lon={}", s.lat, s.lon);
    let mut out = vec![];
    for line in String::from_utf8(web.get("radar.txt", &url)?)?.split_whitespace() {
        let (value, time) = line.split_once('|').ok_or("bad radar line")?;
        let v: f64 = value.parse()?;
        Time::parse(&format!("2000-01-01T{time}"))?;
        out.push((time.to_string(), if v > 0.0 { 10f64.powf((v - 109.0) / 32.0) } else { 0.0 }));
    }
    if out.is_empty() { Err("no radar data".into()) } else { Ok(out) }
}

fn rgba(raw: &[u8], w: usize, h: usize) -> Res<Vec<u8>> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(raw)).read_info()?;
    let i = reader.info();
    if (i.width as usize, i.height as usize, i.color_type, i.bit_depth) != (w, h, png::ColorType::Rgba, png::BitDepth::Eight) {
        return Err("unexpected radar map size".into());
    }
    let mut out = vec![0; w * h * 4];
    reader.next_frame(&mut out)?;
    Ok(out)
}

/// Rain maps about now, +30, +60 and +115 minutes, from Buienradar. Their colours are
/// unreadable in grey, so the map is redrawn: white land, light grey sea, thin borders,
/// and rain in three dark shades.
fn rain_maps(web: &Web, offset: i64) -> Res<Vec<RainMap>> {
    const API: &str = "https://image.buienradar.nl/2.0/";
    let meta = web.json(
        "maps.json",
        &format!(
            "{API}metadata/sprite/RadarMapRainNL?extension=png&width=550&height=512&renderText=False\
             &renderBranding=False&renderBackground=False&history=0&forecast=24&skip=0"
        ),
    )?;
    let frames = meta["times"].as_array().filter(|f| !f.is_empty()).ok_or("no radar maps")?;
    let mut picks = vec![];
    for i in [0, 6, 12, 23] {
        let f = &frames[i.min(frames.len() - 1)];
        let url = f["url"].as_str().filter(|u| u.starts_with(API)).ok_or("unexpected radar address")?;
        let time = utc_minutes(f["timestamp"].as_str().ok_or("no radar time")?)? + offset;
        picks.push((url, format!("{:02}:{:02}", time.rem_euclid(1440) / 60, time.rem_euclid(60))));
    }
    let mut rain = vec![];
    for (i, (url, _)) in picks.iter().enumerate() {
        rain.push(rgba(&web.get(&format!("rain{i}.png"), url)?, MAP_W, MAP_H)?);
    }
    let full = rgba(&web.get("map.png", &picks[0].0.replace("renderBackground=False", "renderBackground=True"))?, MAP_W, MAP_H)?;

    let base: Vec<u8> = rain[0]
        .chunks_exact(4)
        .zip(full.chunks_exact(4))
        .map(|(over, under)| {
            let a = over[3] as f64 / 255.0;
            // Take the see-through rain layer off again to find the map below it.
            let c = |i: usize| if a < 1.0 { (under[i] as f64 - a * over[i] as f64) / (1.0 - a) } else { 0.0 };
            let (red, green, blue) = (c(0), c(1), c(2));
            if blue > 90.0 && green < 60.0 { 212 } else if red > 110.0 && green > 110.0 { 150 } else { 255 }
        })
        .collect();
    Ok(picks
        .into_iter()
        .zip(rain)
        .enumerate()
        .map(|(i, ((_, time), rain))| {
            let grey = rain
                .chunks_exact(4)
                .zip(&base)
                .map(|(p, &below)| {
                    if p[3] <= 40 {
                        return below;
                    }
                    // Lighter colours are lighter rain; reddish is the heaviest.
                    let light = if p[2] >= p[0] { p[0] as u32 + p[1] as u32 } else { 0 };
                    RAIN_SHADES[if light > 400 { 0 } else if light > 220 { 1 } else { 2 }]
                })
                .collect();
            RainMap { time, what: if i == 0 { "latest" } else { "forecast" }, grey }
        })
        .collect())
}

/// Rain in mm per hour for the next 2 hours in quarter hours, from GeoSphere Austria.
fn rain_austria(web: &Web, s: &Settings, now: i64, offset: i64) -> Res<Vec<(String, f64)>> {
    let url = format!(
        "https://dataset.api.hub.geosphere.at/v1/timeseries/forecast/nowcast-v1-15min-1km?parameters=rr&lat_lon={},{}&output_format=geojson",
        s.lat, s.lon
    );
    let v = web.json("radar.json", &url)?;
    let sums = v["features"][0]["properties"]["parameters"]["rr"]["data"].as_array().ok_or("no rain data")?;
    let mut out = vec![];
    for (end, mm) in v["timestamps"].as_array().ok_or("no rain times")?.iter().zip(sums) {
        // Each value is the sum of the quarter hour that ends at this time.
        let end = utc_minutes(end.as_str().ok_or("bad rain time")?)?;
        if end > now && out.len() < 8 {
            out.push((clock(end - 15 + offset), mm.as_f64().ok_or("bad rain value")?.max(0.0) * 4.0));
        }
    }
    if out.len() < 4 { Err("rain data is out of date".into()) } else { Ok(out) }
}

/// Local minutes to "13:45".
pub fn clock(minutes: i64) -> String {
    format!("{:02}:{:02}", minutes.rem_euclid(1440) / 60, minutes.rem_euclid(60))
}

/// Rain maps of the last 90 minutes around home, from RainViewer.
fn rain_maps_europe(web: &Web, s: &Settings, offset: i64) -> Res<Vec<RainMap>> {
    let meta = web.json("maps.json", "https://api.rainviewer.com/public/weather-maps.json")?;
    let past = meta["radar"]["past"].as_array().filter(|p| p.len() >= 10).ok_or("no radar maps")?;
    let mut out = vec![];
    for back in [9, 6, 3, 0] {
        let f = &past[past.len() - 1 - back];
        let path = f["path"].as_str().filter(|p| p.starts_with("/v2/radar/")).ok_or("unexpected radar address")?;
        let time = f["time"].as_i64().ok_or("no radar time")?;
        let url = format!("https://tilecache.rainviewer.com{path}/{TILE}/7/{}/{}/2/1_0.png", s.lat, s.lon);
        let grey = rgba(&web.get(&format!("rain{back}.png"), &url)?, TILE, TILE)?
            .chunks_exact(4)
            .map(|p| match p {
                // Beige and see-through: too weak to reach the ground as rain.
                [r, _, b, a] if *a < 200 || (*r > 100 && *b > 100 && *b < 220) => 255,
                [r, _, b, _] if r > b => RAIN_SHADES[2],
                [_, _, b, _] if *b < 180 => RAIN_SHADES[1],
                _ => RAIN_SHADES[0],
            })
            .collect();
        out.push(RainMap { time: clock(time / 60 + offset), what: if back == 0 { "latest" } else { "earlier" }, grey });
    }
    Ok(out)
}

/// Distance in km and direction in degrees from home, good enough for a few hundred km.
pub fn from_home(s: &Settings, lat: f64, lon: f64) -> (f64, f64) {
    let (north, east) = ((lat - s.lat) * 111.2, (lon - s.lon) * 111.32 * s.lat.to_radians().cos());
    (north.hypot(east), east.atan2(north).to_degrees().rem_euclid(360.0))
}

pub struct Plane {
    pub call: String,
    pub kind: String,
    pub airline: String,
    pub route: Option<(String, String)>,
    /// Metres, km/h, km, degrees.
    pub height: f64,
    pub speed: f64,
    pub away: f64,
    pub direction: f64,
    pub heading: f64,
}

/// Aircraft in the air around home, nearest first, from adsb.lol.
pub fn planes(web: &Web, s: &Settings, notes: &Path) -> Res<Vec<Plane>> {
    let url = format!("https://api.adsb.lol/v2/point/{}/{}/{:.0}", s.lat, s.lon, s.planes_km / 1.852);
    let v = web.json("planes.json", &url)?;
    let mut out: Vec<Plane> = vec![];
    for a in v["ac"].as_array().ok_or("no aircraft data")? {
        let n = |k: &str| a[k].as_f64();
        let word = |k: &str| a[k].as_str().unwrap_or("").trim().trim_matches('@').to_string();
        // On the ground the height is a word. Category C are vehicles.
        let (Some(feet), Some(knots), Some(lat), Some(lon)) = (n("alt_baro"), n("gs"), n("lat"), n("lon")) else { continue };
        if knots < 40.0 || word("category").starts_with('C') {
            continue;
        }
        let (away, direction) = from_home(s, lat, lon);
        let call = [word("flight"), word("r"), "Unknown".into()].into_iter().find(|c| !c.is_empty()).unwrap_or_default();
        out.push(Plane {
            call,
            kind: word("t"),
            airline: String::new(),
            route: None,
            height: (feet * 0.3048).max(0.0),
            speed: knots * 1.852,
            away,
            direction,
            heading: n("track").or(n("true_heading")).unwrap_or(0.0),
        });
    }
    out.retain(|p| p.away <= s.planes_km);
    out.sort_by(|a, b| a.away.total_cmp(&b.away));
    routes(web, &mut out, notes);
    Ok(out)
}

/// Airline and route of the nearest flights, from adsbdb.com. Answers are kept in a small file,
/// because the same flights are around for many minutes.
fn routes(web: &Web, planes: &mut [Plane], notes: &Path) {
    let old = fs::read_to_string(notes).unwrap_or_default();
    let mut known: Vec<String> = old.lines().map(String::from).collect();
    let mut asked = 0;
    for p in planes.iter_mut().take(8) {
        // Airline flights are three letters and a number; others have no public route.
        let airline = p.call.len() > 3 && p.call.is_ascii() && p.call.bytes().take(3).all(|c| c.is_ascii_uppercase()) && p.call.as_bytes()[3].is_ascii_digit();
        if !airline {
            continue;
        }
        let start = format!("{}\t", p.call);
        if !known.iter().any(|l| l.starts_with(&start)) {
            if asked == 5 {
                continue;
            }
            asked += 1;
            let line = match web.json(&format!("route-{}.json", p.call), &format!("https://api.adsbdb.com/v0/callsign/{}", p.call)) {
                Ok(v) => {
                    let f = &v["response"]["flightroute"];
                    let w = |v: &Value| v.as_str().unwrap_or("").replace(['\t', '\n'], " ");
                    format!("{start}{}\t{}\t{}", w(&f["airline"]["name"]), w(&f["origin"]["municipality"]), w(&f["destination"]["municipality"]))
                }
                Err(_) => format!("{start}\t\t"), // unknown flight
            };
            known.push(line);
        }
        if let Some(l) = known.iter().find(|l| l.starts_with(&start)) {
            let f: Vec<&str> = l.split('\t').collect();
            if let [_, airline, from, to] = f[..] {
                p.airline = airline.into();
                p.route = (!from.is_empty() && !to.is_empty()).then(|| (from.into(), to.into()));
            }
        }
    }
    if asked > 0 && web.from.is_none() {
        let first = known.len().saturating_sub(150);
        let _ = fs::write(notes, known[first..].join("\n"));
    }
}

pub struct Departure {
    /// Planned local time, delay in minutes.
    pub time: String,
    pub late: i64,
    pub line: String,
    pub to: String,
    pub track: String,
    pub cancelled: bool,
}

/// Next departures near the stop, from Transitous.
pub fn departures(web: &Web, s: &Settings, now: i64, offset: i64) -> Res<Vec<Departure>> {
    if s.contact.is_empty() {
        return Err("Transitous asks every program for a contact address, see CONTACT in config.sh".into());
    }
    let url = format!("https://api.transitous.org/api/v5/stoptimes?center={}&radius={}&n=40", s.stop_at, s.stop_radius);
    let v = web.json("departures.json", &url)?;
    let mut out = vec![];
    for d in v["stopTimes"].as_array().ok_or("no departures")? {
        let word = |v: &Value| v.as_str().unwrap_or("").to_string();
        let mode = word(&d["mode"]);
        let place = &d["place"];
        let (Some(real), Some(plan)) = (place["departure"].as_str(), place["scheduledDeparture"].as_str()) else { continue };
        let (real, plan) = (utc_minutes(real)?, utc_minutes(plan)?);
        if real < now || (s.trains_only && !mode.contains("RAIL") && mode != "LONG_DISTANCE") {
            continue;
        }
        out.push(Departure {
            time: clock(plan + offset),
            late: real - plan,
            line: word(&d["routeShortName"]),
            to: word(&d["headsign"]),
            track: word(&place["track"]),
            cancelled: d["cancelled"] == true || place["cancelled"] == true,
        });
    }
    Ok(out)
}

/// Position on Buienradar's map. Fitted to 20 cities, within about 2 km.
pub fn map_xy(lat: f64, lon: f64) -> (f64, f64) {
    (54.9616 * lon + 0.32, 3905.09 - 59.4757 * (45.0 + lat / 2.0).to_radians().tan().ln().to_degrees())
}

fn child<'a>(n: &Node<'a, '_>, name: &str) -> Res<&'a str> {
    n.children().find(|c| c.tag_name().name() == name).and_then(|c| c.text()).ok_or_else(|| format!("no {name}").into())
}

fn warnings(web: &Web, s: &Settings, now: i64) -> Res<Vec<(String, Vec<String>)>> {
    let raw = String::from_utf8(web.get("warnings.xml", &format!("https://feeds.meteoalarm.org/feeds/meteoalarm-legacy-atom-{}", if s.dutch() { "netherlands" } else { "austria" }))?)?;
    let doc = Document::parse(&raw)?;
    if now - utc_minutes(child(&doc.root_element(), "updated")?)? > 2 * 1440 {
        return Err("warnings feed is out of date".into());
    }
    let mut found: Vec<(String, Vec<String>)> = vec![];
    for e in doc.root_element().children().filter(|n| n.tag_name().name() == "entry") {
        if utc_minutes(child(&e, "expires")?)? < now {
            continue;
        }
        let title = child(&e, "title")?.split(" issued").next().unwrap_or("").to_lowercase();
        let kind = capital(&title);
        let area = child(&e, "areaDesc")?.to_string();
        if !area.starts_with(&s.warn_area) {
            continue; // an empty setting keeps every area
        }
        match found.iter_mut().find(|(k, _)| *k == kind) {
            Some((_, areas)) if areas.contains(&area) => {}
            Some((_, areas)) => areas.push(area),
            None => found.push((kind, vec![area])),
        }
    }
    for (_, areas) in &mut found {
        areas.sort_by_key(|a| (NEARBY.iter().position(|n| n == a).unwrap_or(99), a.clone()));
    }
    Ok(found)
}

pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn news(web: &Web, s: &Settings) -> Res<Vec<String>> {
    let raw = String::from_utf8(web.get("news.xml", &s.news_url)?)?;
    let doc = Document::parse(&raw)?;
    let titles: Vec<String> = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "item")
        .filter_map(|i| child(&i, "title").ok().map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")))
        .filter(|t| !t.is_empty())
        .collect();
    if titles.is_empty() { Err("no headlines".into()) } else { Ok(titles) }
}

pub fn grey_png(w: u32, h: u32, pixels: &[u8]) -> Res<Vec<u8>> {
    let mut out = vec![];
    let mut e = png::Encoder::new(&mut out, w, h);
    e.set_color(png::ColorType::Grayscale);
    e.set_depth(png::BitDepth::Eight);
    e.write_header()?.write_image_data(pixels)?;
    Ok(out)
}
