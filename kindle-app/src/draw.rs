//! Draws every screen as SVG. Each screen has a large version, readable from a few metres,
//! and a detailed one.
use crate::data::{capital, clock, departures, from_home, grey_png, map_xy, planes, Data, Departure, Plane, RainMap, Res, Time, Web, MAP_H, MAP_W, RAIN_SHADES, TILE, TILE_DEGREES};
use crate::{music, Settings};
use serde_json::Value;
use std::{fmt::Write, path::Path};

pub const W: u32 = 600;
pub const H: u32 = 800;
const HOURS: usize = 24;
/// Quarter hours on the cycling screen (6 hours).
const SLOTS: usize = 24;
const INK: &str = "#000";
const MID: &str = "#444";
const SOFT: &str = "#999";
const GRID: &str = "#ccc";
const WIND_NAMES: [&str; 8] = ["north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west"];

/// Position of a page and the number of pages, for the dots at the bottom.
#[derive(Clone, Copy)]
struct Page {
    index: usize,
    count: usize,
}

type Screen = fn(&Data, &Settings, Page) -> String;
/// Name, large version, detailed version. The order on the Kindle comes from the settings.
const SCREENS: [(&str, Screen, Screen); 4] = [
    ("weather", wall_weather, weather),
    ("radar", wall_radar, radar_detail),
    ("cycling", wall_cycling, cycling),
    ("today", wall_today, today),
];

/// Every picture: <name> is the large version, <name>-detail the detailed one.
pub fn pictures(d: &Data, s: &Settings) -> Vec<(String, String)> {
    let mut out = vec![];
    for (name, large, detail) in &SCREENS {
        let Some(page) = position(name, s) else { continue };
        out.push((name.to_string(), sheet(large(d, s, page))));
        out.push((format!("{name}-detail"), sheet(detail(d, s, page))));
    }
    out
}

fn position(name: &str, s: &Settings) -> Option<Page> {
    s.pages.iter().position(|p| p == name).map(|index| Page { index, count: s.pages.len() })
}

fn sheet(body: String) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}" font-family="Arimo" style="font-kerning:none"><rect width="{W}" height="{H}" fill="#fff"/>{body}</svg>"##
    )
}

/// A small picture that uses text, shapes and an image, to try out a build.
pub fn check() -> String {
    let image = grey_png(2, 2, &[0, 90, 180, 255]).map(|p| base64(&p)).unwrap_or_default();
    sheet(bold(28.0, 134.0, "Check", 76) + &icon("partly", 24.0, 166.0, 190.0, false) + &format!(r#"<image href="data:image/png;base64,{image}" width="99" height="99"/>"#))
}

/// Pages that are fetched while someone looks at them. `now` is in UTC minutes.
pub fn live(name: &str, web: &Web, s: &Settings, now: i64, offset: i64, notes: &Path) -> Res<Vec<(String, String)>> {
    let page = position(name, s).ok_or("this page is not in SCREENS")?;
    let t = Time::from_minutes(now + offset);
    let (large, detail) = match name {
        "planes" => {
            let p = planes(web, s, notes)?;
            (wall_planes(&p, &t, s, page), planes_detail(&p, &t, s, page))
        }
        "departures" => {
            let d = departures(web, s, now, offset)?;
            (wall_departures(&d, &t, s, page), departures_detail(&d, &t, s, page))
        }
        _ => return Err("not a live page".into()),
    };
    Ok(vec![(name.into(), sheet(large)), (format!("{name}-detail"), sheet(detail))])
}

// ---- Small helpers ----

/// Numbers of a list in the forecast; missing values count as 0.
fn list(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect()).unwrap_or_default()
}

fn words(v: &Value) -> Vec<&str> {
    v.as_array().map(|a| a.iter().map(|x| x.as_str().unwrap_or("")).collect()).unwrap_or_default()
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

/// Item i, or 0 when the forecast is shorter than expected.
fn at(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(0.0)
}

/// Whole number, never "-0".
fn whole(x: f64) -> i64 {
    x.round_ties_even() as i64
}

fn most(v: &[f64]) -> f64 {
    v.iter().copied().fold(f64::MIN, f64::max)
}

fn time(s: &str) -> Time {
    Time::parse(s).unwrap_or(Time { year: 2000, month: 1, day: 1, hour: 0, minute: 0 })
}

fn now(d: &Data) -> Time {
    time(d.weather["current"]["time"].as_str().unwrap_or(""))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#x27;")
}

/// `s` must already be escaped when it comes from the web.
fn styled(x: f64, y: f64, s: &str, size: impl std::fmt::Display, weight: u32, anchor: &str, fill: &str) -> String {
    format!(r#"<text x="{x:.1}" y="{y:.1}" font-size="{size}" font-weight="{weight}" text-anchor="{anchor}" fill="{fill}">{s}</text>"#)
}

fn text(x: f64, y: f64, s: &str, size: u32) -> String {
    styled(x, y, s, size, 400, "start", INK)
}

fn bold(x: f64, y: f64, s: &str, size: u32) -> String {
    styled(x, y, s, size, 700, "start", INK)
}

fn right(x: f64, y: f64, s: &str, size: u32) -> String {
    styled(x, y, s, size, 400, "end", INK)
}

fn line(x1: f64, y1: f64, x2: f64, y2: f64, colour: &str, width: u32) -> String {
    format!(r#"<line x1="{x1:.1}" y1="{y1:.1}" x2="{x2:.1}" y2="{y2:.1}" stroke="{colour}" stroke-width="{width}"/>"#)
}

fn block(x: f64, y: f64, w: f64, h: f64, fill: &str) -> String {
    format!(r#"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" fill="{fill}"/>"#)
}

fn frame(x: f64, y: f64, w: f64, h: f64, fill: &str, colour: &str, width: u32) -> String {
    format!(r#"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" fill="{fill}" stroke="{colour}" stroke-width="{width}"/>"#)
}

fn ring(x: f64, y: f64, r: f64, fill: &str, colour: &str, width: f64) -> String {
    format!(r#"<circle cx="{x:.1}" cy="{y:.1}" r="{r}" fill="{fill}" stroke="{colour}" stroke-width="{width:.1}"/>"#)
}

/// Text that shrinks when it is too long (estimated from Helvetica's average width).
fn fit(x: f64, y: f64, s: &str, size: u32, width: f64, weight: u32, anchor: &str, fill: &str) -> String {
    let n = s.chars().count().max(1) as f64;
    styled(x, y, &escape(s), size.min((width / (0.57 * n)) as u32), weight, anchor, fill)
}

/// Splits text into at most `max` lines of `width` characters, breaking at spaces and hyphens.
pub fn wrap(s: &str, width: usize, max: usize) -> Vec<String> {
    let mut parts: Vec<String> = vec![];
    for (i, word) in s.split_whitespace().enumerate() {
        if i > 0 {
            parts.push(" ".into());
        }
        let c: Vec<char> = word.chars().collect();
        let mut start = 0;
        for j in 2..c.len().saturating_sub(2) {
            let letters = |a: char, b: char| a.is_alphanumeric() && b.is_alphabetic();
            if c[j] == '-' && j - start >= 2 && letters(c[j - 2], c[j - 1]) && letters(c[j + 1], c[j + 2]) {
                parts.push(c[start..=j].iter().collect());
                start = j + 1;
            }
        }
        let mut rest = &c[start..];
        while rest.len() > width {
            parts.push(rest[..width].iter().collect());
            rest = &rest[width..];
        }
        parts.push(rest.iter().collect());
    }
    let len = |v: &[String]| v.iter().map(|p| p.chars().count()).sum::<usize>();
    let mut lines = vec![];
    let mut i = 0;
    while i < parts.len() {
        if parts[i] == " " && !lines.is_empty() {
            i += 1;
        }
        let start = i;
        while i < parts.len() && len(&parts[start..=i]) <= width {
            i += 1;
        }
        let mut end = i;
        while end > start && parts[end - 1] == " " {
            end -= 1;
        }
        let more = parts[i..].iter().any(|p| p != " ");
        if more && lines.len() + 1 == max {
            while end > start && (parts[end - 1] == " " || len(&parts[start..end]) + 4 > width) {
                end -= 1;
            }
            // One word that fills the whole line: show its beginning.
            let kept = if end > start { parts[start..end].concat() } else { parts[start].chars().take(width - 4).collect() };
            lines.push(kept + " ...");
            return lines;
        }
        lines.push(parts[start..end].concat());
    }
    lines
}

// ---- Shared pieces ----

/// Weather code to icon and words.
fn describe(code: &Value) -> (&'static str, &'static str) {
    match code.as_i64().unwrap_or(-1) {
        0 => ("sun", "Clear"),
        1 => ("partly", "Mostly clear"),
        2 => ("partly", "Partly cloudy"),
        3 => ("cloud", "Overcast"),
        45 | 48 => ("fog", "Fog"),
        51 | 53 | 55 => ("drizzle", "Drizzle"),
        56 | 57 | 66 | 67 => ("rain", "Freezing rain"),
        61 => ("rain", "Light rain"),
        63 => ("rain", "Rain"),
        65 => ("rain", "Heavy rain"),
        71 | 73 | 75 | 77 | 85 | 86 => ("snow", "Snow"),
        80..=82 => ("rain", "Showers"),
        95 | 96 | 99 => ("storm", "Thunderstorm"),
        _ => ("cloud", "Unknown"),
    }
}

/// Icon on a 64x64 grid, scaled to size, with its top left at x, y.
fn icon(name: &str, x: f64, y: f64, size: f64, night: bool) -> String {
    const ST: &str = r##"fill="none" stroke="#000" stroke-width="4" stroke-linecap="round" stroke-linejoin="round""##;
    const CLOUD: &str = "M18 46a11 11 0 0 1 0-22a16 16 0 0 1 30-3a12.5 12.5 0 0 1 0 25z";
    let sun = |cx: f64, cy: f64, r: f64| {
        let mut s = format!(r#"<circle cx="{cx}" cy="{cy}" r="{r}" {ST}/>"#);
        for i in 0..8 {
            let (sin, cos) = (i as f64 * std::f64::consts::FRAC_PI_4).sin_cos();
            let _ = write!(
                s,
                r#"<line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" {ST}/>"#,
                cx + (r + 5.0) * cos,
                cy + (r + 5.0) * sin,
                cx + (r + 11.0) * cos,
                cy + (r + 11.0) * sin
            );
        }
        s
    };
    let moon = |dx: f64, dy: f64, s: f64| {
        format!(r#"<path transform="translate({dx} {dy}) scale({s})" d="M42 38a20 20 0 1 1-18-28a16 16 0 0 0 18 28z" {ST}/>"#)
    };
    let filled = |dx: f64, dy: f64| {
        format!(r##"<path d="{CLOUD}" transform="translate({dx} {dy})" fill="#fff" stroke="#000" stroke-width="4" stroke-linejoin="round"/>"##)
    };
    let drops = |xs: &[f64], len: f64| {
        xs.iter().map(|a| format!(r#"<line x1="{a}" y1="46" x2="{:.1}" y2="{}" {ST}/>"#, a - len / 3.0, 46.0 + len)).collect::<String>()
    };
    let up = filled(0.0, -8.0);
    let body = match name {
        "sun" if night => moon(6.0, 6.0, 1.0),
        "sun" => sun(32.0, 32.0, 12.0),
        "partly" => (if night { moon(24.0, -4.0, 0.8) } else { sun(42.0, 20.0, 9.0) }) + &filled(-4.0, 8.0),
        "fog" => up + &format!(r#"<path d="M12 48h40M18 57h28" {ST}/>"#),
        "drizzle" => up + &drops(&[24.0, 42.0], 6.0),
        "rain" => up + &drops(&[20.0, 34.0, 48.0], 12.0),
        "snow" => up + r##"<circle cx="20" cy="48" r="3" fill="#000"/><circle cx="33" cy="55" r="3" fill="#000"/><circle cx="46" cy="48" r="3" fill="#000"/>"##,
        "storm" => up + &format!(r#"<path d="M35 40l-8 11h10l-7 10" {ST}/>"#),
        _ => format!(r#"<path d="{CLOUD}" {ST}/>"#),
    };
    format!(r#"<g transform="translate({x:.3} {y}) scale({:.5})">{body}</g>"#, size / 64.0)
}

/// Wind arrow pointing where the wind blows to.
fn arrow(x: f64, y: f64, from: f64, size: f64) -> String {
    format!(
        r#"<g transform="translate({x:.1} {y}) rotate({})"><path d="M0 {}L{:.2} {:.2}L0 {:.2}L{:.2} {:.2}Z" fill="{INK}"/></g>"#,
        (from + 180.0) % 360.0,
        -size,
        size * 0.65,
        size * 0.8,
        size * 0.35,
        -size * 0.65,
        size * 0.8
    )
}

/// Cell colour and text colour for a gust in km/h: darker is stronger.
fn shading(gust: f64) -> (&'static str, &'static str) {
    if gust < 30.0 {
        ("#fff", INK)
    } else if gust < 50.0 {
        ("#ddd", INK)
    } else if gust < 75.0 {
        ("#999", INK)
    } else {
        ("#222", "#fff")
    }
}

/// Number of the wind direction: 0 is north, 2 is east.
fn eighth(deg: f64) -> usize {
    (deg / 45.0).round_ties_even() as usize % 8
}

fn compass(deg: f64) -> &'static str {
    ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][eighth(deg)]
}

fn long_date(t: &Time) -> String {
    format!("{} {} {}", t.weekday(), t.day, t.month_name())
}

fn header(t: &Time, s: &Settings) -> String {
    fit(28.0, 40.0, &s.place, 24, 240.0, 700, "start", INK) + &right(572.0, 40.0, &long_date(t), 20) + &line(28.0, 54.0, 572.0, 54.0, INK, 2)
}

fn wall_header(t: &Time, s: &Settings) -> String {
    fit(28.0, 44.0, &s.place, 34, 240.0, 700, "start", INK) + &right(572.0, 44.0, &format!("{} {} {}", &t.weekday()[..3], t.day, t.month_name()), 34) + &rule(60.0)
}

fn rule(y: f64) -> String {
    line(28.0, y, 572.0, y, INK, 3)
}

const OPEN_METEO: &str = "Weather data by Open-Meteo.com";

fn footer(t: &Time, page: Page, source: &str, size: u32) -> String {
    bold(28.0, 788.0, &format!("Updated {}", t.hm()), size) + &dots(page) + &fit(572.0, 788.0, source, 14, 376.0 - 17.0 * page.count as f64, 400, "end", MID)
}

fn dots(page: Page) -> String {
    let mut o = String::new();
    for i in 0..page.count {
        o += &ring(186.0 + 17.0 * i as f64, 783.0, 5.0, if i == page.index { INK } else { "#fff" }, INK, 1.5);
    }
    o
}

/// Verdict in two short lines, and the best time to leave.
fn ride_advice(times: &[Time], rain: &[f64], gust: &[f64]) -> (String, String, String) {
    let wet: Vec<bool> = rain.iter().map(|v| *v >= 0.1).collect();
    let (a, b) = match wet.iter().position(|w| *w) {
        None => ("Dry for the".into(), "next 6 hours".into()),
        Some(0) => match (0..SLOTS - 1).find(|&i| !wet[i] && !wet[i + 1]) {
            Some(i) => ("Rain now, dry".into(), format!("from {}", times[i].hm())),
            None => ("Rain for the".into(), "next 6 hours".into()),
        },
        Some(i) => ("Dry until".into(), times[i].hm()),
    };
    // Best half hour to leave: least rain first, then weakest gusts, then soonest.
    let score = |i: usize| (((rain[i] + rain[i + 1]) * 10.0).round() as i64, whole(most(&gust[i..i + 2]) / 5.0), i);
    let best = (0..SLOTS - 1).min_by_key(|&i| score(i)).unwrap_or(0);
    (a, b, if best == 0 { "now".into() } else { times[best].hm() })
}

struct Ride {
    times: Vec<Time>,
    /// Rain per quarter hour.
    rain: Vec<f64>,
    gust: Vec<f64>,
    wind: Vec<f64>,
    temp: Vec<f64>,
    from: f64,
}

/// The next 6 hours, or nothing when the forecast is incomplete.
fn ride(d: &Data) -> Option<Ride> {
    let q = &d.weather["minutely_15"];
    // Each rain value is the sum of the PRECEDING quarter hour, so shift by one.
    let r = Ride {
        times: words(&q["time"]).into_iter().take(SLOTS).map(time).collect(),
        rain: list(&q["precipitation"]).into_iter().skip(1).take(SLOTS).collect(),
        gust: list(&q["wind_gusts_10m"]),
        wind: list(&q["wind_speed_10m"]),
        temp: list(&q["temperature_2m"]),
        from: at(&list(&q["wind_direction_10m"]), 0),
    };
    let complete = [r.times.len(), r.rain.len(), r.gust.len(), r.wind.len(), r.temp.len()].iter().all(|n| *n >= SLOTS);
    complete.then_some(r)
}

struct Air {
    level: &'static str,
    index: f64,
    uv: f64,
    pollen: String,
    peak: f64,
}

fn air_facts(air: &Value) -> Air {
    let index = num(&air["current"]["european_aqi"]);
    let level = [(20.0, "Good"), (40.0, "Fair"), (60.0, "Moderate"), (80.0, "Poor"), (100.0, "Very poor")]
        .iter()
        .find(|(limit, _)| index <= *limit)
        .map_or("Extreme", |(_, w)| w);
    let (mut pollen, mut peak) = ("None".to_string(), 0.0);
    for kind in ["alder", "birch", "grass", "mugwort", "ragweed"] {
        let p = most(&list(&air["hourly"][format!("{kind}_pollen")]));
        if p > peak {
            peak = p;
            if p >= 1.0 {
                pollen = capital(kind);
            }
        }
    }
    Air { level, index, uv: most(&list(&air["hourly"]["uv_index"])).max(0.0), pollen, peak }
}

fn days_until(date: &Time, today: &Time) -> String {
    match date.days() - today.days() {
        i64::MIN..=0 => "today".into(),
        1 => "tomorrow".into(),
        n => format!("in {n} days"),
    }
}

fn radar_words(radar: &[(String, f64)]) -> String {
    let dry = |i: usize| radar[i].1 < 0.1;
    match (0..radar.len()).find(|&i| !dry(i)) {
        None => "Dry for the next 2 hours".into(),
        Some(0) => match (1..radar.len()).find(|&i| (i..radar.len().min(i + 3)).all(dry)) {
            Some(i) => format!("Rain now, dry from {}", radar[i].0),
            None => "Rain for the next 2 hours".into(),
        },
        Some(i) => format!("Rain from {}", radar[i].0),
    }
}

fn base64(raw: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(raw.len() * 4 / 3 + 4);
    for c in raw.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { ABC[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// Towns for orientation on maps outside the Netherlands.
const TOWNS: [(&str, f64, f64); 16] = [
    ("Graz", 47.07, 15.44), ("Wien", 48.21, 16.37), ("Linz", 48.31, 14.29), ("Salzburg", 47.80, 13.04),
    ("Klagenfurt", 46.62, 14.31), ("St. Pölten", 48.20, 15.63), ("Leoben", 47.38, 15.09), ("Maribor", 46.56, 15.65),
    ("Ljubljana", 46.05, 14.51), ("Zagreb", 45.81, 15.98), ("Bratislava", 48.15, 17.11), ("Brno", 49.20, 16.61),
    ("Győr", 47.69, 17.63), ("Szombathely", 47.23, 16.62), ("Liezen", 47.57, 14.24), ("Znojmo", 48.86, 16.05),
];

/// Rain map centred on home, with towns and a 50 km circle.
fn home_map(map: &RainMap, s: &Settings, [x, y, w, h]: [f64; 4], size: u32) -> String {
    let side = w.max(h);
    let png = grey_png(TILE as u32, TILE as u32, &map.grey).map(|p| base64(&p)).unwrap_or_default();
    let mercator = |lat: f64| (45.0 + lat / 2.0).to_radians().tan().ln().to_degrees();
    let (scale, cx, cy) = (side / TILE_DEGREES, w / 2.0, h / 2.0);
    let mut o = format!(
        r#"<svg x="{x}" y="{y}" width="{w}" height="{h}"><image href="data:image/png;base64,{png}" x="{:.1}" y="{:.1}" width="{side}" height="{side}"/>"#,
        cx - side / 2.0,
        cy - side / 2.0
    );
    let km = scale / (111.32 * s.lat.to_radians().cos());
    for (r, dash) in [(50.0 * km, "8 6")] {
        let _ = write!(o, r##"<circle cx="{cx}" cy="{cy}" r="{r:.1}" fill="none" stroke="#fff" stroke-width="5"/><circle cx="{cx}" cy="{cy}" r="{r:.1}" fill="none" stroke="#000" stroke-width="1.5" stroke-dasharray="{dash}"/>"##);
    }
    for (name, lat, lon) in TOWNS {
        let (tx, ty) = (cx + (lon - s.lon) * scale, cy - (mercator(lat) - mercator(s.lat)) * scale);
        if from_home(s, lat, lon).0 < 12.0 || !(8.0..w - 8.0).contains(&tx) || !(size as f64..h - 8.0).contains(&ty) {
            continue;
        }
        let (dx, anchor) = if tx > w * 0.72 { (-7.0, "end") } else { (7.0, "start") };
        o += &ring(tx, ty, 3.5, INK, "#fff", 1.5);
        for halo in [r##" stroke="#fff" stroke-width="5" stroke-linejoin="round""##, ""] {
            let _ = write!(o, r#"<text x="{:.1}" y="{:.1}" font-size="{size}" text-anchor="{anchor}" fill="{INK}"{halo}>{name}</text>"#, tx + dx, ty + size as f64 * 0.35);
        }
    }
    let mark = size as f64 * 0.45;
    o + &ring(cx, cy, mark, "none", "#fff", mark) + &ring(cx, cy, mark, "none", INK, mark * 0.45) + "</svg>" + &frame(x, y, w, h, "none", INK, 2)
}

/// Part of the rain map in a box, from map position `left`, `top`, with a circle around home.
fn radar_map(map: &RainMap, s: &Settings, [x, y, w, h]: [f64; 4], (left, top): (f64, f64), scale: f64, mark: f64) -> String {
    // The map is stretched, so the height is corrected.
    let sy = scale * 54.9616 / 59.4757;
    let png = grey_png(MAP_W as u32, MAP_H as u32, &map.grey).map(|p| base64(&p)).unwrap_or_default();
    let (px, py) = map_xy(s.lat, s.lon);
    let (px, py) = ((px - left) * scale, (py - top) * sy);
    format!(
        r#"<svg x="{x}" y="{y}" width="{w}" height="{h}"><image href="data:image/png;base64,{png}" x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" preserveAspectRatio="none"/>"#,
        -left * scale,
        -top * sy,
        MAP_W as f64 * scale,
        MAP_H as f64 * sy
    ) + &ring(px, py, mark, "none", "#fff", mark)
        + &ring(px, py, mark, "none", INK, mark * 0.45)
        + "</svg>"
        + &frame(x, y, w, h, "none", INK, 2)
}

fn rain_legend(y: f64, size: u32, xs: [f64; 3]) -> String {
    let z = size as f64;
    (0..3)
        .map(|i| {
            let g = RAIN_SHADES[i];
            block(xs[i], y - (z * 0.75).round(), z, (z * 0.8).round(), &format!("rgb({g},{g},{g})"))
                + &text(xs[i] + z * 1.35, y, ["light", "moderate", "heavy"][i], size)
        })
        .collect()
}

/// Rain bars with a scale, for the detailed screens.
fn rain_chart(values: &[f64], top: f64, bottom: f64, least: f64, label: impl Fn(usize) -> Option<String>, extra: bool) -> String {
    let (x0, x1) = (58.0, 566.0);
    let step = (x1 - x0) / values.len() as f64;
    let max = most(values).ceil().max(least);
    let mut o = String::new();
    for (v, colour) in [(0.0, SOFT), (max, GRID)] {
        let y = bottom - v / max * (bottom - top);
        o += &line(x0, y, x1, y, colour, 1);
        o += &styled(x0 - 8.0, y + 5.0, &format!("{v}"), 15, 400, "end", MID);
    }
    for (i, v) in values.iter().enumerate() {
        if *v > 0.0 {
            let h = (v / max * (bottom - top)).max(2.0);
            o += &block(x0 + i as f64 * step + 2.0, bottom - h, step - 4.0, h, MID);
        }
    }
    for i in 0..values.len() + extra as usize {
        if let Some(l) = label(i) {
            let x = x0 + i as f64 * step;
            o += &line(x, bottom, x, bottom + 5.0, SOFT, 1);
            o += &styled(x, bottom + if extra { 21.0 } else { 22.0 }, &l, 15, 400, "middle", MID);
        }
    }
    o
}

/// Bars with an axis line, for the large screens.
fn bars(values: &[f64], label: impl Fn(usize) -> Option<String>, top: f64, bottom: f64, max: f64) -> String {
    let (x0, x1, size) = (28.0, 572.0, 26.0);
    let step = (x1 - x0) / values.len() as f64;
    let mut o = line(x0, bottom, x1, bottom, INK, 2);
    for (i, v) in values.iter().enumerate() {
        if *v > 0.0 {
            let h = ((v / max).min(1.0) * (bottom - top)).max(4.0);
            o += &block(x0 + i as f64 * step + 2.0, bottom - h, step - 4.0, h, INK);
        }
    }
    for i in 0..values.len() {
        if let Some(l) = label(i) {
            let x = x0 + i as f64 * step;
            o += &line(x, bottom, x, bottom + 8.0, INK, 2);
            o += &styled(x.clamp(x0 + size * 1.3, x1 - size * 1.3), bottom + 8.0 + size, &l, 26, 400, "middle", INK);
        }
    }
    o
}

/// Position of the current hour in the hourly forecast, and rain for the next 24 hours.
fn day_ahead(d: &Data) -> (usize, Vec<f64>) {
    let hour = format!("{}:00", d.weather["current"]["time"].as_str().and_then(|t| t.get(..13)).unwrap_or(""));
    let first = words(&d.weather["hourly"]["time"]).iter().position(|t| *t == hour).unwrap_or(0);
    let rain = list(&d.weather["hourly"]["precipitation"]);
    // Rain is the sum of the PRECEDING hour, so take the next one.
    (first, (first..first + HOURS).map(|i| at(&rain, i + 1)).collect())
}

fn half_hours(radar: &[(String, f64)]) -> impl Fn(usize) -> Option<String> + '_ {
    |i| Some(radar[i].0.clone()).filter(|t| t.ends_with(":00") || t.ends_with(":30"))
}

// ---- Large versions ----

fn wall_weather(d: &Data, s: &Settings, page: Page) -> String {
    let (cur, day, t) = (&d.weather["current"], &d.weather["daily"], now(d));
    let (first, rain) = day_ahead(d);
    let rain_line = match rain.iter().position(|v| *v >= 0.1) {
        None => "Dry for 24 hours".into(),
        Some(0) => "Rain this hour".into(),
        Some(i) => format!("Rain from {}", time(words(&d.weather["hourly"]["time"]).get(first + i).unwrap_or(&"")).hm()),
    };
    let (name, sky) = describe(&cur["weather_code"]);
    let temp = format!("{}°", whole(num(&cur["temperature_2m"])));
    let wind = format!(
        "Wind {} {}, gusts {} km/h",
        compass(num(&cur["wind_direction_10m"])),
        whole(num(&cur["wind_speed_10m"])),
        whole(num(&cur["wind_gusts_10m"]))
    );
    let mut o = wall_header(&t, s)
        + &icon(name, 24.0, 66.0, 190.0, num(&cur["is_day"]) == 0.0)
        + &styled(576.0, 238.0, &temp, if temp.chars().count() < 4 { 200 } else { 158 }, 700, "end", INK)
        + &fit(28.0, 310.0, sky, 46, 340.0, 700, "start", INK)
        + &right(572.0, 310.0, &format!("Feels {}°", whole(num(&cur["apparent_temperature"]))), 38)
        + &text(28.0, 364.0, &rain_line, 42)
        + &text(28.0, 416.0, &wind, 38)
        + &rule(440.0);
    let dates = words(&day["time"]);
    let (high, low, wet) = (list(&day["temperature_2m_max"]), list(&day["temperature_2m_min"]), list(&day["precipitation_sum"]));
    let w = 544.0 / 3.0;
    for c in 0..3 {
        let (k, x) = (c + 1, 28.0 + w * (c as f64 + 0.5));
        let mm = at(&wet, k);
        o += &styled(x, 484.0, &time(dates.get(k).unwrap_or(&"")).weekday()[..3], 38, 700, "middle", INK);
        o += &icon(describe(&day["weather_code"][k]).0, x - 50.0, 490.0, 100.0, false);
        o += &styled(x + 6.0, 648.0, &format!("{}°", whole(at(&high, k))), 60, 700, "middle", INK);
        o += &styled(x, 690.0, &format!("low {}°", whole(at(&low, k))), 30, 400, "middle", INK);
        o += &styled(x, 730.0, &if mm >= 0.5 { format!("{mm:.0} mm rain") } else { "dry".into() }, 30, 400, "middle", INK);
    }
    o + &footer(&t, page, OPEN_METEO, 20)
}

fn radar_source(s: &Settings) -> &'static str {
    if s.dutch() { "Radar by Buienradar" } else { "Map: RainViewer. Rain: GeoSphere Austria" }
}

fn rain_source(s: &Settings) -> &'static str {
    if s.dutch() { "Buienradar" } else { "GeoSphere" }
}

fn wall_radar(d: &Data, s: &Settings, page: Page) -> String {
    let t = now(d);
    let head = d.radar.as_deref().map_or("Rain radar".into(), radar_words);
    let mut o = wall_header(&t, s) + &fit(28.0, 110.0, &head, 46, 544.0, 700, "start", INK);
    if let Some(map) = d.maps.iter().flatten().find(|m| m.what == "latest") {
        let area = [28.0, 126.0, 544.0, 588.0];
        o += &if s.dutch() { radar_map(map, s, area, (178.0, 128.0), 2.386, 13.0) } else { home_map(map, s, area, 24) };
        o += &block(28.0, 126.0, 132.0, 54.0, INK);
        o += &styled(94.0, 167.0, &map.time, 40, 700, "middle", "#fff");
        o += &rain_legend(750.0, 28, [28.0, 172.0, 380.0]);
    } else {
        o += &text(28.0, 200.0, "Radar map not available", 38);
    }
    o + &footer(&t, page, radar_source(s), 20)
}

fn wall_cycling(d: &Data, s: &Settings, page: Page) -> String {
    let t = now(d);
    let Some(r) = ride(d) else {
        return wall_header(&t, s) + &text(28.0, 134.0, "Forecast not available", 38) + &footer(&t, page, OPEN_METEO, 20);
    };
    let (a, b, best) = ride_advice(&r.times, &r.rain, &r.gust);
    let total: f64 = r.rain.iter().sum();
    let label = |i: usize| (r.times[i].minute == 0 && r.times[i].hour % 2 == 0).then(|| r.times[i].hm());
    wall_header(&t, s)
        + &bold(28.0, 134.0, &a, 76)
        + &bold(28.0, 210.0, &b, 76)
        + &text(28.0, 268.0, &format!("Best time to leave: {best}"), 38)
        + &rule(286.0)
        + &ring(98.0, 366.0, 66.0, "none", MID, 3.0)
        + &arrow(98.0, 366.0, r.from, 44.0)
        + &bold(190.0, 356.0, &format!("{} km/h", whole(r.wind[0])), 48)
        + &right(572.0, 356.0, &format!("gusts {}", whole(r.gust[0])), 40)
        + &text(190.0, 412.0, &format!("from the {}", WIND_NAMES[eighth(r.from)]), 34)
        + &rule(446.0)
        + &bold(28.0, 490.0, "Rain, next 6 hours", 34)
        + &right(572.0, 490.0, &if total >= 0.05 { format!("{total:.1} mm") } else { "none".into() }, 34)
        + &bars(&r.rain, label, 508.0, 718.0, most(&r.rain).max(1.0))
        + &footer(&t, page, OPEN_METEO, 20)
}

fn wall_today(d: &Data, s: &Settings, page: Page) -> String {
    let t = now(d);
    let mut o = wall_header(&t, s);
    match &d.warnings {
        Some(w) if !w.is_empty() => {
            let (kind, areas) = &w[0];
            let more = if w.len() > 1 { format!(" +{}", w.len() - 1) } else { String::new() };
            let mut place = areas.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
            if areas.len() > 3 {
                place += &format!(" +{}", areas.len() - 3);
            }
            o += &block(28.0, 74.0, 544.0, 100.0, INK);
            o += &fit(42.0, 118.0, &(kind.clone() + &more), 44, 516.0, 700, "start", "#fff");
            o += &fit(42.0, 157.0, &place, 28, 516.0, 400, "start", "#fff");
        }
        w => o += &bold(28.0, 138.0, if w.is_some() { "No weather warnings" } else { "Warnings not available" }, 44),
    }

    if let Some(r) = &d.radar {
        let v: Vec<f64> = r.iter().map(|x| x.1).collect();
        o += &fit(28.0, 226.0, &radar_words(r), 44, 544.0, 700, "start", INK);
        o += &bars(&v, half_hours(r), 242.0, 352.0, most(&v).max(2.0));
    } else {
        o += &bold(28.0, 226.0, "Rain radar not available", 40);
    }
    o += &rule(402.0);

    let facts = match &d.air {
        Some(a) => {
            let a = air_facts(a);
            [a.level.to_string(), whole(a.uv).to_string(), a.pollen]
        }
        None => ["-".to_string(), "-".to_string(), "-".to_string()],
    };
    for (i, fact) in facts.iter().enumerate() {
        let x = 28.0 + 544.0 / 3.0 * (i as f64 + 0.5);
        o += &styled(x, 436.0, ["Air", "UV", "Pollen"][i], 28, 400, "middle", INK);
        o += &fit(x, 480.0, fact, 42, 172.0, 700, "middle", INK);
    }
    o += &rule(500.0);

    if let Some((name, date)) = holiday(d) {
        o += &fit(28.0, 544.0, &format!("{name} {}", days_until(&date, &t)), 36, 544.0, 700, "start", INK);
    } else {
        o += &text(28.0, 544.0, "Next holiday not available", 32);
    }
    o += &rule(564.0);

    let mut y = 604.0;
    let none = vec!["News not available".to_string()];
    for title in d.news.as_ref().unwrap_or(&none).iter().take(4) {
        let lines = wrap(title, 35, 3);
        if y + 35.0 * (lines.len() as f64 - 1.0) > 758.0 {
            break;
        }
        o += &block(28.0, y - 16.0, 10.0, 10.0, INK);
        for l in lines {
            o += &text(50.0, y, &escape(&l), 30);
            y += 35.0;
        }
        y += 10.0;
    }
    o + &footer(&t, page, &format!("{}, MeteoAlarm, {}, Open-Meteo", rain_source(s), s.news_name), 20)
}

fn holiday(d: &Data) -> Option<(&str, Time)> {
    let next = &d.holidays.as_ref()?[0];
    Some((next["name"].as_str()?, Time::parse(next["date"].as_str()?).ok()?))
}

// ---- Detailed versions ----

fn weather(d: &Data, s: &Settings, page: Page) -> String {
    let (cur, hr, day, t) = (&d.weather["current"], &d.weather["hourly"], &d.weather["daily"], now(d));
    let (first, rain) = day_ahead(d);
    let hours: Vec<Time> = words(&hr["time"]).into_iter().map(time).collect();
    let hour = |i: usize| hours.get(first + i).copied().unwrap_or(t);
    let all_temps = list(&hr["temperature_2m"]);
    let temps: Vec<f64> = (0..=HOURS).map(|i| at(&all_temps, first + i)).collect();
    let (name, sky) = describe(&cur["weather_code"]);
    let clock = |k: &str| time(day[k][0].as_str().unwrap_or("")).hm();

    let mut o = header(&t, s)
        + &icon(name, 26.0, 66.0, 116.0, num(&cur["is_day"]) == 0.0)
        + &bold(160.0, 156.0, &format!("{}°", whole(num(&cur["temperature_2m"]))), 100)
        + &bold(330.0, 92.0, sky, 26)
        + &text(330.0, 121.0, &format!("Feels like {}°", whole(num(&cur["apparent_temperature"]))), 20)
        + &text(
            330.0,
            148.0,
            &format!(
                "Wind {} {}, gusts {} km/h",
                compass(num(&cur["wind_direction_10m"])),
                whole(num(&cur["wind_speed_10m"])),
                whole(num(&cur["wind_gusts_10m"]))
            ),
            20,
        )
        + &text(330.0, 175.0, &format!("Sun {} to {}", clock("sunrise"), clock("sunset")), 20);

    // Next 24 hours: temperature and rain as two panels on one time axis
    let (x0, x1, top, bottom) = (58.0, 566.0, 240.0, 308.0);
    o += &bold(28.0, 222.0, "Temperature, next 24 hours (°C)", 18);
    let lo = temps.iter().copied().fold(f64::MAX, f64::min).floor() as i64 - 1;
    let hi = most(&temps).ceil() as i64 + 1;
    let tick = if hi - lo <= 4 { 1 } else if hi - lo <= 9 { 2 } else { 5 };
    let ty = |v: f64| bottom - (v - lo as f64) / (hi - lo) as f64 * (bottom - top);
    for v in (lo..=hi).filter(|v| v.rem_euclid(tick) == 0) {
        let y = ty(v as f64);
        o += &line(x0, y, x1, y, GRID, 1);
        o += &styled(x0 - 8.0, y + 5.0, &v.to_string(), 15, 400, "end", MID);
    }
    let step = (x1 - x0) / HOURS as f64;
    let points: Vec<String> = temps.iter().enumerate().map(|(i, v)| format!("{:.1},{:.1}", x0 + i as f64 * step, ty(*v))).collect();
    let _ = write!(o, r#"<polyline points="{}" fill="none" stroke="{INK}" stroke-width="3.5" stroke-linejoin="round"/>"#, points.join(" "));

    let total: f64 = rain.iter().sum();
    o += &bold(28.0, 340.0, "Rain (mm per hour)", 18);
    o += &right(566.0, 340.0, &if total >= 0.05 { format!("{total:.1} mm in total") } else { "Dry".into() }, 18);
    o += &rain_chart(&rain, 354.0, 432.0, 1.0, |i| (hour(i).hour % 3 == 0).then(|| format!("{:02}", hour(i).hour)), true);

    // Wind: every 3 hours. Cell shade = gust strength.
    o += &bold(28.0, 486.0, "Wind and gusts (km/h)", 18);
    let (wind, gust, from) = (list(&hr["wind_speed_10m"]), list(&hr["wind_gusts_10m"]), list(&hr["wind_direction_10m"]));
    let w = (572.0 - 82.0) / 8.0;
    for c in 0..8 {
        let (i, left) = (first + c * 3, 82.0 + w * c as f64);
        let x = left + w / 2.0;
        let (shade, ink) = shading(at(&gust, i));
        o += &styled(x, 508.0, &format!("{:02}", hour(c * 3).hour), 15, 400, "middle", MID);
        o += &arrow(x, 526.0, at(&from, i), 11.0);
        o += &styled(x, 561.0, &whole(at(&wind, i)).to_string(), 20, 400, "middle", INK);
        o += &frame(left + 1.0, 570.0, w - 2.0, 28.0, shade, SOFT, 1);
        o += &styled(x, 591.0, &whole(at(&gust, i)).to_string(), 20, 700, "middle", ink);
    }
    o += &styled(28.0, 508.0, "Hour", 15, 400, "start", MID);
    o += &text(28.0, 561.0, "Wind", 16);
    o += &text(28.0, 590.0, "Gusts", 16);

    // Coming days
    o += &line(28.0, 616.0, 572.0, 616.0, INK, 2);
    let dates = words(&day["time"]);
    let (high, low) = (list(&day["temperature_2m_max"]), list(&day["temperature_2m_min"]));
    let (wet, gusts) = (list(&day["precipitation_sum"]), list(&day["wind_gusts_10m_max"]));
    let w = 544.0 / 6.0;
    for c in 0..6 {
        let (k, x) = (c + 1, 28.0 + w * (c as f64 + 0.5));
        let temps = format!(
            r#"{}° <tspan font-weight="400" fill="{MID}">{}°</tspan>"#,
            whole(at(&high, k)),
            whole(at(&low, k))
        );
        o += &styled(x, 642.0, &time(dates.get(k).unwrap_or(&"")).weekday()[..3], 19, 700, "middle", INK);
        o += &icon(describe(&day["weather_code"][k]).0, x - 25.0, 645.0, 50.0, false);
        o += &styled(x, 718.0, &temps, 20, 700, "middle", INK);
        o += &styled(x, 741.0, &format!("{:.1} mm", at(&wet, k)), 16, 400, "middle", INK);
        o += &styled(x, 762.0, &format!("gust {}", whole(at(&gusts, k))), 16, 400, "middle", INK);
    }
    o + &footer(&t, page, OPEN_METEO, 14)
}

/// Four small maps: now and the next 2 hours.
fn radar_detail(d: &Data, s: &Settings, page: Page) -> String {
    let t = now(d);
    let head = d.radar.as_deref().map_or("Rain radar".into(), radar_words);
    let mut o = header(&t, s) + &bold(28.0, 84.0, &head, 24);
    if let Some(maps) = &d.maps {
        for (i, map) in maps.iter().enumerate() {
            let (x, y) = (28.0 + 278.0 * (i % 2) as f64, 122.0 + 316.0 * (i / 2) as f64);
            o += &bold(x, y - 8.0, &if map.what == "latest" { format!("{} (latest)", map.time) } else { format!("{} {}", map.time, map.what) }, 18);
            let area = [x, y, 266.0, 282.0];
            o += &if s.dutch() { radar_map(map, s, area, (178.0, 130.0), 1.198, 6.0) } else { home_map(map, s, area, 13) };
        }
        o += &bold(28.0, 756.0, "Rain", 18);
        o += &rain_legend(756.0, 18, [92.0, 180.0, 306.0]);
        o += &right(572.0, 756.0, &escape(&if s.dutch() { format!("Circle: {}", s.place) } else { "Dashed: 50 km".into() }), 18);
    } else {
        o += &text(28.0, 130.0, "Radar maps not available right now", 20);
    }
    o + &footer(&t, page, radar_source(s), 14)
}

fn cycling(d: &Data, s: &Settings, page: Page) -> String {
    let t = now(d);
    let Some(r) = ride(d) else {
        return header(&t, s) + &text(28.0, 104.0, "Forecast not available", 24) + &footer(&t, page, OPEN_METEO, 14);
    };
    let (a, b, best) = ride_advice(&r.times, &r.rain, &r.gust);
    let top = most(&r.gust[..4]);
    let feel = if top < 30.0 { "light wind" } else if top < 50.0 { "breezy" } else if top < 75.0 { "strong wind" } else { "dangerous gusts" };
    let total: f64 = r.rain.iter().sum();
    let from = eighth(r.from);
    let mut o = header(&t, s)
        + &bold(28.0, 104.0, &format!("{a} {b}"), 38)
        + &text(28.0, 138.0, &format!("Next hour: {feel}, gusts up to {} km/h", whole(top)), 22)
        + &bold(28.0, 168.0, &format!("Best time to leave: {best}"), 22)
        + &bold(28.0, 218.0, "Rain (mm per 15 minutes)", 18)
        + &right(566.0, 218.0, &if total >= 0.05 { format!("{total:.1} mm in total") } else { "None expected".into() }, 18)
        + &rain_chart(&r.rain, 236.0, 356.0, 1.0, |i| (r.times[i].minute == 0).then(|| r.times[i].hm()), false);

    let (cx, cy, rad) = (130.0, 486.0, 58.0);
    o += &bold(28.0, 408.0, "Wind now", 18);
    o += &ring(cx, cy, rad, "none", SOFT, 2.0);
    for (n, dx, dy) in [("N", 0.0, -rad + 18.0), ("E", rad - 11.0, 6.0), ("S", 0.0, rad - 7.0), ("W", -rad + 12.0, 6.0)] {
        o += &styled(cx + dx, cy + dy, n, 15, 400, "middle", MID);
    }
    o += &arrow(cx, cy, r.from, 28.0);
    o += &bold(240.0, 450.0, &format!("{} km/h from the {}", whole(r.wind[0]), WIND_NAMES[from]), 25);
    o += &text(240.0, 480.0, &format!("Gusts {} km/h", whole(r.gust[0])), 21);
    o += &text(240.0, 514.0, &format!("Easiest riding {}", WIND_NAMES[(from + 4) % 8]), 21);
    o += &text(240.0, 542.0, &format!("Hardest riding {}", WIND_NAMES[from]), 21);

    // Hour by hour
    o += &line(28.0, 566.0, 572.0, 566.0, INK, 2);
    o += &bold(28.0, 594.0, "Leave at", 16);
    for (y, label) in [(630.0, "Temp °C"), (664.0, "Rain mm"), (698.0, "Wind"), (735.0, "Gusts")] {
        o += &text(28.0, y, label, 16);
    }
    let w = (572.0 - 104.0) / (SLOTS / 4) as f64;
    for c in 0..SLOTS / 4 {
        let (j, left) = (c * 4, 104.0 + w * c as f64);
        let (x, gust) = (left + w / 2.0, most(&r.gust[j..j + 4]));
        let (shade, ink) = shading(gust);
        o += &styled(x, 594.0, &r.times[j].hm(), 18, 700, "middle", INK);
        o += &styled(x, 630.0, &format!("{}°", whole(r.temp[j])), 20, 400, "middle", INK);
        o += &styled(x, 664.0, &format!("{:.1}", r.rain[j..j + 4].iter().sum::<f64>()), 20, 400, "middle", INK);
        o += &styled(x, 698.0, &whole(r.wind[j]).to_string(), 20, 400, "middle", INK);
        o += &frame(left + 1.0, 714.0, w - 2.0, 28.0, shade, SOFT, 1);
        o += &styled(x, 735.0, &whole(gust).to_string(), 20, 700, "middle", ink);
    }
    o + &footer(&t, page, OPEN_METEO, 14)
}

fn today(d: &Data, s: &Settings, page: Page) -> String {
    const MISSING: &str = "Not available right now";
    let t = now(d);
    let mut o = header(&t, s);

    // Official warnings: black bar when there is one
    match &d.warnings {
        Some(w) if !w.is_empty() => {
            let (kind, areas) = &w[0];
            let more = if w.len() > 1 { format!(" (+{} more)", w.len() - 1) } else { String::new() };
            o += &block(28.0, 68.0, 544.0, 74.0, INK);
            o += &styled(40.0, 95.0, &(escape(kind) + &more), 22, 700, "start", "#fff");
            for (i, l) in wrap(&areas.join(", "), 62, 2).iter().enumerate() {
                o += &styled(40.0, 115.0 + 19.0 * i as f64, &escape(l), 16, 400, "start", "#fff");
            }
        }
        w => {
            let words = if w.is_some() { "No weather warnings" } else { "Warnings: not available right now" };
            o += &frame(29.0, 69.0, 542.0, 72.0, "none", SOFT, 2);
            o += &styled(300.0, 112.0, words, 20, 400, "middle", INK);
        }
    }

    // Rain radar, next 2 hours
    o += &bold(28.0, 174.0, "Rain radar, next 2 hours (mm per hour)", 18);
    if let Some(r) = &d.radar {
        let words = match r.iter().position(|x| x.1 >= 0.1) {
            None => "Dry".into(),
            Some(0) => "Rain now".into(),
            Some(i) => format!("Rain from {}", r[i].0),
        };
        let v: Vec<f64> = r.iter().map(|x| x.1).collect();
        o += &right(566.0, 174.0, &words, 18);
        o += &rain_chart(&v, 190.0, 286.0, 2.0, half_hours(r), false);
    } else {
        o += &styled(28.0, 240.0, MISSING, 18, 400, "start", MID);
    }

    // Four small facts
    let none = || ("-".to_string(), String::new());
    let mut facts = match &d.air {
        Some(a) => {
            let a = air_facts(a);
            vec![
                (a.level.to_string(), format!("index {}", whole(a.index))),
                (whole(a.uv).to_string(), if a.uv >= 3.0 { "protect skin".into() } else { "low".into() }),
                (a.pollen, if a.peak >= 1.0 { format!("peak {}/m³", whole(a.peak)) } else { String::new() }),
            ]
        }
        None => vec![none(), none(), none()],
    };
    let sun = |k: &str| time(d.weather["daily"][k][0].as_str().unwrap_or(""));
    let light = sun("sunset").minutes() - sun("sunrise").minutes();
    facts.push((format!("{}h {:02}", light / 60, light % 60), format!("until {}", sun("sunset").hm())));
    o += &line(28.0, 330.0, 572.0, 330.0, INK, 2);
    for (i, (big, small)) in facts.iter().enumerate() {
        let x = 28.0 + 136.0 * (i as f64 + 0.5);
        o += &styled(x, 354.0, ["Air", "UV today", "Pollen", "Daylight"][i], 16, 400, "middle", MID);
        o += &styled(x, 383.0, big, 25, 700, "middle", INK);
        o += &styled(x, 405.0, small, 16, 400, "middle", MID);
    }
    o += &line(28.0, 422.0, 572.0, 422.0, INK, 2);

    // Next public holiday
    let next = holiday(d).map_or(MISSING.into(), |(name, date)| format!("{}, {} ({})", escape(name), long_date(&date), days_until(&date, &t)));
    o += &bold(28.0, 452.0, "Next holiday", 18);
    o += &text(28.0, 477.0, &next, 19);

    // Headlines
    o += &bold(28.0, 518.0, &escape(&format!("News from {}", s.news_name)), 18);
    let mut y = 548.0;
    if d.news.is_none() {
        o += &styled(28.0, y, MISSING, 18, 400, "start", MID);
    }
    for title in d.news.iter().flatten() {
        let lines = wrap(title, 52, 2);
        if y + 23.0 * (lines.len() as f64 - 1.0) > 758.0 {
            break;
        }
        o += &block(28.0, y - 10.0, 6.0, 6.0, INK);
        for l in lines {
            o += &text(46.0, y, &escape(&l), 19);
            y += 23.0;
        }
        y += 9.0;
    }
    o + &footer(&t, page, &format!("{}, MeteoAlarm, Open-Meteo", rain_source(s)), 14)
}

// ---- Live pages ----

/// Common aircraft; others show their code.
fn aircraft(code: &str) -> String {
    let name = match code {
        "A319" | "A320" | "A321" => return format!("Airbus {code}"),
        "A19N" => "Airbus A319neo",
        "A20N" => "Airbus A320neo",
        "A21N" => "Airbus A321neo",
        "A332" | "A333" => "Airbus A330",
        "A338" | "A339" => "Airbus A330neo",
        "A359" | "A35K" => "Airbus A350",
        "A388" => "Airbus A380",
        "BCS1" | "BCS3" => "Airbus A220",
        "B737" => "Boeing 737-700",
        "B738" => "Boeing 737-800",
        "B739" => "Boeing 737-900",
        "B38M" | "B39M" => "Boeing 737 MAX",
        "B744" | "B748" => "Boeing 747",
        "B752" | "B753" => "Boeing 757",
        "B762" | "B763" | "B764" => "Boeing 767",
        "B772" | "B77L" | "B77W" => "Boeing 777",
        "B788" | "B789" | "B78X" => "Boeing 787",
        "E170" | "E75L" | "E75S" => "Embraer 175",
        "E190" | "E195" | "E290" | "E295" => "Embraer 190/195",
        "AT72" | "AT75" | "AT76" => "ATR 72",
        "DH8D" => "Dash 8",
        "EC35" | "EC45" | "H145" | "H135" => "Helicopter",
        "" => "Unknown type",
        _ => code,
    };
    name.into()
}

/// 3200 becomes "3,200".
fn thousands(v: f64) -> String {
    let n = whole(v / 10.0) * 10;
    if n >= 1000 { format!("{},{:03}", n / 1000, n % 1000) } else { n.to_string() }
}

/// Planes around home seen from above, north at the top. The nearest `names` have a label.
fn scope(list: &[Plane], s: &Settings, cx: f64, cy: f64, r: f64, names: usize, size: u32) -> String {
    let mut o = ring(cx, cy, r, "none", INK, 2.0) + &ring(cx, cy, r / 2.0, "none", SOFT, 1.5);
    let z = size as f64;
    o += &line(cx - 7.0, cy, cx + 7.0, cy, INK, 3);
    o += &line(cx, cy - 7.0, cx, cy + 7.0, INK, 3);
    o += &block(cx - z * 0.6, cy - r - z * 0.6, z * 1.2, z * 1.2, "#fff");
    o += &styled(cx, cy - r + z * 0.36, "N", size, 700, "middle", INK);
    for (d, label) in [(r / 2.0, s.planes_km / 2.0), (r, s.planes_km)] {
        o += &block(cx - z * 1.7, cy + d - z * 0.55, z * 3.4, z * 1.1, "#fff");
        o += &styled(cx, cy + d + z * 0.3, &format!("{label:.0} km"), size, 400, "middle", MID);
    }
    let spot = |p: &Plane| {
        let (sin, cos) = p.direction.to_radians().sin_cos();
        let d = p.away / s.planes_km * r;
        (cx + d * sin, cy - d * cos)
    };
    let mut labels: Vec<(f64, f64, f64)> = vec![];
    for (i, p) in list.iter().enumerate().take(names) {
        let (x, y) = spot(p);
        let (w, left) = (p.call.chars().count() as f64 * z * 0.66, x > cx);
        // Keep labels inside the picture and off each other.
        let (x0, ly) = (if left { x - z - w } else { x + z }, y + z * 0.35);
        if x0 < 20.0 || x0 + w > 580.0 || labels.iter().any(|(a, b, c)| (ly - b).abs() < z && x0 < a + c && *a < x0 + w) {
            continue;
        }
        labels.push((x0, ly, w));
        for halo in [r##" stroke="#fff" stroke-width="6" stroke-linejoin="round""##, ""] {
            let _ = write!(o, r#"<text x="{x0:.1}" y="{ly:.1}" font-size="{size}" font-weight="{}" fill="{INK}"{halo}>{}</text>"#, if i == 0 { 700 } else { 400 }, escape(&p.call));
        }
    }
    for (i, p) in list.iter().enumerate() {
        let (x, y) = spot(p);
        // A small aeroplane, nose up, turned to its heading.
        let _ = write!(
            o,
            r##"<path transform="translate({x:.1} {y:.1}) rotate({:.0}) scale({:.2})" d="M0 -12L2 -8V-3L12 4V7L2 4V9L5 12V14L0 12L-5 14V12L-2 9V4L-12 7V4L-2 -3V-8Z" fill="{INK}" stroke="#fff" stroke-width="1.5"/>"##,
            p.heading,
            z / if i == 0 { 14.0 } else { 20.0 }
        );
    }
    o
}

fn route_words(p: &Plane) -> String {
    p.route.as_ref().map_or("Route unknown".into(), |(a, b)| format!("{a} to {b}"))
}

const PLANES_BY: &str = "Planes: adsb.lol. Routes: adsbdb.com";

fn wall_planes(list: &[Plane], t: &Time, s: &Settings, page: Page) -> String {
    let mut o = wall_header(t, s);
    if let Some(p) = list.first() {
        let who = if p.airline.is_empty() { p.call.clone() } else { format!("{} {}", p.airline, p.call) };
        o += &fit(28.0, 106.0, &who, 42, 544.0, 700, "start", INK);
        o += &fit(28.0, 148.0, &route_words(p), 34, 544.0, 400, "start", INK);
        o += &fit(28.0, 188.0, &format!("{}, {:.0} km {}", aircraft(&p.kind), p.away, WIND_NAMES[eighth(p.direction)]), 30, 544.0, 400, "start", INK);
        o += &fit(28.0, 226.0, &format!("{} m high, {} km/h", thousands(p.height), whole(p.speed / 10.0) * 10), 30, 544.0, 400, "start", INK);
    } else {
        o += &fit(28.0, 134.0, &format!("No planes within {:.0} km", s.planes_km), 44, 544.0, 700, "start", INK);
    }
    o + &rule(244.0) + &scope(list, s, 300.0, 506.0, 238.0, 5, 24) + &footer(t, page, PLANES_BY, 20)
}

fn planes_detail(list: &[Plane], t: &Time, s: &Settings, page: Page) -> String {
    let mut o = header(t, s) + &bold(28.0, 84.0, &format!("{} planes in the air within {:.0} km", list.len(), s.planes_km), 20);
    o += &scope(list, s, 300.0, 266.0, 158.0, 8, 15);
    o += &line(28.0, 446.0, 572.0, 446.0, INK, 2);
    for (i, p) in list.iter().take(7).enumerate() {
        let y = 470.0 + 43.0 * i as f64;
        o += &fit(28.0, y, &p.call, 20, 110.0, 700, "start", INK);
        o += &fit(142.0, y, &route_words(p), 20, 340.0, 400, "start", INK);
        o += &right(572.0, y, &format!("{:.0} km {}", p.away, compass(p.direction)), 20);
        let who = if p.airline.is_empty() { aircraft(&p.kind) } else { format!("{}, {}", p.airline, aircraft(&p.kind)) };
        o += &fit(142.0, y + 18.0, &who, 15, 295.0, 400, "start", MID);
        o += &styled(572.0, y + 18.0, &format!("{} m, {} km/h", thousands(p.height), whole(p.speed / 10.0) * 10), 15, 400, "end", MID);
    }
    o + &footer(t, page, PLANES_BY, 14)
}

const DEPARTURES_BY: &str = "transitous.org/sources, OpenStreetMap";

/// Rows of departures: time, line, destination, platform or delay.
fn departure_rows(list: &[Departure], first: f64, step: f64, size: u32) -> String {
    let z = size as f64;
    let mut o = String::new();
    for (i, d) in list.iter().enumerate() {
        let y = first + step * i as f64;
        let late = if d.cancelled { "cancelled".into() } else if d.late > 0 { format!("+{}", d.late) } else { String::new() };
        let end = if d.track.is_empty() || d.cancelled { late.clone() } else if late.is_empty() { format!("pl. {}", d.track) } else { format!("{late}  pl. {}", d.track) };
        let room = 544.0 - z * 5.4 - if end.is_empty() { 0.0 } else { end.chars().count() as f64 * z * 0.5 + 12.0 };
        o += &bold(28.0, y, &d.time, size);
        o += &frame(28.0 + z * 2.8, y - z * 0.88, z * 2.2, z * 1.14, INK, INK, 1);
        o += &fit(28.0 + z * 3.9, y - z * 0.06, &d.line, (z * 0.8) as u32, z * 2.0, 700, "middle", "#fff");
        o += &fit(28.0 + z * 5.4, y, &d.to, size, room, 400, "start", INK);
        o += &styled(572.0, y, &escape(&end), (z * 0.85) as u32, if late.is_empty() { 400 } else { 700 }, "end", INK);
        o += &line(28.0, y + step * 0.3, 572.0, y + step * 0.3, GRID, 1);
    }
    if list.is_empty() {
        o += &text(28.0, first, "No departures found", 32);
    }
    o
}

fn wall_departures(list: &[Departure], t: &Time, s: &Settings, page: Page) -> String {
    wall_header(t, s)
        + &fit(28.0, 110.0, &s.stop, 42, 544.0, 700, "start", INK)
        + &departure_rows(&list[..list.len().min(9)], 172.0, 70.0, 32)
        + &footer(t, page, DEPARTURES_BY, 20)
}

fn departures_detail(list: &[Departure], t: &Time, s: &Settings, page: Page) -> String {
    header(t, s)
        + &fit(28.0, 88.0, &s.stop, 26, 420.0, 700, "start", INK)
        + &right(572.0, 88.0, &format!("at {}", clock(t.minutes())), 20)
        + &departure_rows(&list[..list.len().min(17)], 126.0, 38.0, 21)
        + &footer(t, page, DEPARTURES_BY, 14)
}

/// Place of the cover: left, top, width, height.
pub const COVER: [u32; 4] = [50, 20, 500, 500];

pub fn music_page(m: &music::Screen, s: &Settings) -> Res<String> {
    let page = position("music", s).ok_or("music is not in SCREENS")?;
    let [x, y, w, h] = COVER.map(f64::from);
    let mut o = String::new();
    match &m.view {
        music::View::Words(title, more) => {
            o += &fit(28.0, 330.0, title, 48, 544.0, 700, "start", INK);
            for (i, l) in wrap(more, 36, 4).iter().enumerate() {
                o += &text(28.0, 390.0 + 38.0 * i as f64, &escape(l), 28);
            }
        }
        music::View::Song(m) => {
            o += &match &m.cover {
                // Spotify asks to show covers whole, without anything on top.
                Some(raw) => {
                    let kind = if raw.starts_with(b"\x89PNG") { "png" } else { "jpeg" };
                    format!(r#"<image href="data:image/{kind};base64,{}" x="{x}" y="{y}" width="{w}" height="{h}"/>"#, base64(raw))
                }
                None => frame(x, y, w, h, "#fff", GRID, 3),
            };
            let long = m.title.chars().count() > 26;
            let lines = if long { wrap(&m.title, 32, 2) } else { vec![m.title.clone()] };
            let size = if long { 30 } else { 40 };
            for (i, l) in lines.iter().enumerate() {
                o += &fit(28.0, 566.0 + 34.0 * i as f64, l, size, 544.0, 700, "start", INK);
            }
            let y = if lines.len() > 1 { 636.0 } else { 608.0 };
            o += &fit(28.0, y, &m.by, 28, 544.0, 400, "start", INK);
            if lines.len() < 2 {
                o += &fit(28.0, y + 32.0, &m.album, 20, 544.0, 400, "start", MID);
            }
            o += &rule(656.0);
            o += &if m.playing {
                format!(r#"<path d="M30 672 L54 686 L30 700 Z" fill="{INK}"/>"#)
            } else {
                block(30.0, 672.0, 8.0, 28.0, INK) + &block(45.0, 672.0, 8.0, 28.0, INK)
            };
            o += &fit(68.0, 695.0, &format!("{} on {}", if m.playing { "Playing" } else { "Paused" }, m.device), 26, 340.0, 700, "start", INK);
            if let Some(v) = m.volume {
                o += &right(572.0, 695.0, &format!("Volume {v} %"), 26);
            }
        }
    }
    if m.note.is_empty() {
        o += &fit(28.0, 734.0, "Middle: play or pause.  Up/down: previous or next song.", 18, 544.0, 400, "start", MID);
        o += &fit(28.0, 757.0, "Keyboard/Menu: quieter or louder.", 18, 544.0, 400, "start", MID);
    } else {
        o += &fit(28.0, 742.0, &m.note, 22, 544.0, 700, "start", INK);
    }
    Ok(sheet(o + &dots(page) + &fit(572.0, 788.0, "Music and covers: Spotify", 16, 210.0, 400, "end", MID)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_keeps_lines_short_and_loses_nothing_unmarked() {
        let long = "a".repeat(53);
        for s in ["", "one", "two words", &long, &format!("x {long} y"), &format!("{long}-{long} {long}"), "well-known co-operation of the Schiphol-Oost area"] {
            for (width, max) in [(12, 2), (35, 3), (52, 2)] {
                let lines = wrap(s, width, max);
                assert!(lines.len() <= max && lines.iter().all(|l| l.chars().count() <= width && !l.trim_start().starts_with("...")), "{lines:?}");
                let bare = |t: &str| t.replace(' ', "");
                if !lines.last().is_some_and(|l| l.ends_with(" ...")) {
                    assert_eq!(bare(&lines.concat()), bare(s));
                }
            }
        }
    }

    #[test]
    fn dates() {
        let t = |s| Time::parse(s).unwrap();
        assert_eq!((t("2026-12-24").weekday(), t("2028-02-29").weekday(), t("2027-01-01").weekday()), ("Thursday", "Tuesday", "Friday"));
        assert_eq!(t("2027-01-01").days() - t("2026-12-24").days(), 8);
        for s in ["2026-12-31T23:59", "2028-02-29T00:00", "2027-03-01T12:30", "2000-01-01T00:00"] {
            assert!(Time::from_minutes(t(s).minutes()) == t(s), "{s}");
        }
        assert_eq!(t("2028-03-01").days() - t("2028-02-28").days(), 2);
    }
}
