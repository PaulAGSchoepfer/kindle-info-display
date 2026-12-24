//! Makes all Kindle screens without any other computer.
//!
//! kindle-screens <output folder>                 fetch from the web and draw
//! kindle-screens <output folder> --from <dir>    draw from saved web replies (for testing)
//! kindle-screens <output folder> --only planes    draw one live page (planes or departures)
//! kindle-screens <output folder> --only music    the same for Spotify; ends with 3 if nothing changed
//!     --press play|next|previous|louder|quieter  first do what this button asks for
//! kindle-screens --keys                          print the code of every key press on a Kindle 4
//! kindle-screens --check                         draw a small test, to see if this build runs here
//! Add --svg to also write the drawing instructions, --save <dir> to keep the web replies.
//! Settings come from environment variables, see `Settings`.
mod data;
mod draw;
mod keys;
mod music;

use resvg::{tiny_skia, usvg};
use std::{env, fs, path::Path, process::exit, time::{Instant, SystemTime}};

pub struct Settings {
    pub place: String,
    pub lat: f64,
    pub lon: f64,
    pub timezone: String,
    pub country: String,
    pub news_name: String,
    pub news_url: String,
    /// Only warnings for areas that start with this; empty for all.
    pub warn_area: String,
    /// All pages in the order on the Kindle.
    pub pages: Vec<String>,
    pub planes_km: f64,
    pub stop: String,
    /// "latitude,longitude"
    pub stop_at: String,
    pub stop_radius: f64,
    pub trains_only: bool,
    /// Sent along with requests; Transitous requires it.
    pub contact: String,
}

impl Settings {
    /// The Dutch rain radar only covers the Netherlands.
    pub fn dutch(&self) -> bool {
        self.country == "NL"
    }
}

fn setting(name: &str, default: &str) -> String {
    env::var(name).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| default.into())
}

fn number(name: &str, default: &str) -> f64 {
    setting(name, default).parse().unwrap_or_else(|_| {
        eprintln!("{name} is not a number");
        exit(2)
    })
}

fn main() {
    let (mut out, mut from, mut save, mut only, mut press, mut svg) = (None, None, None, None, None, false);
    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--from" => from = args.next(),
            "--save" => save = args.next(),
            "--svg" => svg = true,
            "--only" => only = args.next(),
            "--press" => press = args.next(),
            "--keys" => keys::print(),
            "--check" => {
                let ok = render(&draw::check(), None).is_ok_and(|p| p.len() > 500);
                println!("{}", if ok { "works" } else { "does not work" });
                exit(!ok as i32)
            }
            _ => out = Some(a),
        }
    }
    let Some(out) = out else {
        eprintln!("Usage: kindle-screens <output folder>");
        exit(2)
    };
    let settings = Settings {
        place: setting("PLACE", "Amsterdam"),
        lat: number("LAT", "52.37"),
        lon: number("LON", "4.90"),
        timezone: setting("TIMEZONE", "Europe/Amsterdam"),
        country: setting("COUNTRY", "NL"),
        news_name: setting("NEWS_NAME", "NL Times"),
        news_url: setting("NEWS_URL", "https://nltimes.nl/rssfeed2"),
        warn_area: setting("WARN_AREA", ""),
        pages: setting("SCREENS", "weather radar cycling today").split_whitespace().map(String::from).collect(),
        planes_km: number("PLANES_KM", "50"),
        stop: setting("STOP", ""),
        stop_at: setting("STOP_AT", ""),
        stop_radius: number("STOP_RADIUS", "200"),
        trains_only: setting("STOP_KIND", "all") == "trains",
        contact: setting("CONTACT", ""),
    };

    let start = Instant::now();
    let web = data::Web::new(from, save, &settings.contact);
    // The live pages do not load the forecast, so they need the time zone from the last full update.
    let zone = Path::new(&out).join("zone");
    let mut pictures = if only.as_deref() == Some("music") {
        match music::screen(Path::new(&out), press.as_deref(), setting) {
            Ok(Some(m)) => draw::music_page(&m, &settings).map(|p| vec![("music".to_string(), p)]).unwrap_or_else(|e| {
                eprintln!("{e}");
                exit(1)
            }),
            Ok(None) => exit(3),
            Err(e) => {
                eprintln!("music not available: {e}");
                exit(1)
            }
        }
    } else if let Some(page) = only {
        let offset = fs::read_to_string(&zone).ok().and_then(|z| z.trim().parse().ok()).unwrap_or(60);
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64 / 60);
        draw::live(&page, &web, &settings, now, offset, &Path::new(&out).join("routes")).unwrap_or_else(|e| {
            eprintln!("{page} not available: {e}");
            exit(1)
        })
    } else {
        let data = data::Data::load(&web, &settings).unwrap_or_else(|e| {
            eprintln!("weather not available: {e}");
            exit(1)
        });
        let _ = fs::write(&zone, (data.weather["utc_offset_seconds"].as_i64().unwrap_or(3600) / 60).to_string());
        draw::pictures(&data, &settings)
    };
    println!("fetched in {:.1} s", start.elapsed().as_secs_f32());

    let start = Instant::now();
    // The page someone is waiting for comes first, in both versions.
    let first = setting("FIRST", "");
    pictures.sort_by_key(|(name, _)| name.trim_end_matches("-detail") != first);
    for (name, picture) in pictures {
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            if svg {
                fs::write(Path::new(&out).join(format!("{name}.svg")), &picture)?;
            }
            let png = render(&picture, (name == "music").then_some(draw::COVER))?;
            // Replace in one go, so a half-written picture is never shown.
            let (tmp, file) = (Path::new(&out).join(format!("{name}.new")), Path::new(&out).join(format!("{name}.png")));
            fs::write(&tmp, png)?;
            fs::rename(tmp, file)?;
            Ok(())
        })();
        if let Err(e) = result {
            eprintln!("could not make {name}: {e}");
            exit(1)
        }
    }
    println!("drawn in {:.1} s", start.elapsed().as_secs_f32());
}

/// The two built-in fonts: regular and bold.
struct Fonts;

impl usvg::FontResolver for Fonts {
    fn select_font(&self, font: &usvg::Font) -> Option<usvg::FontKey> {
        Some(usvg::FontKey((font.weight() >= 600) as u64))
    }

    fn select_fallback(&self, _: char, _: &usvg::Font, _: &[usvg::FontKey]) -> Option<usvg::FontKey> {
        None
    }

    fn load(&self, key: usvg::FontKey) -> Option<usvg::FontData> {
        let file: &'static [u8] =
            if key.0 == 1 { include_bytes!("../fonts/Arimo-Bold.ttf") } else { include_bytes!("../fonts/Arimo-Regular.ttf") };
        Some(usvg::FontData::new(file, 0))
    }
}

/// SVG to an 8-bit greyscale PNG with the 16 greys e-ink can show. In the `photo` area (left, top,
/// width, height) the rounding is spread over neighbouring pixels, so soft shades show no bands.
fn render(svg: &str, photo: Option<[u32; 4]>) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &usvg::Resolvers { font: &Fonts, ..Default::default() })?;
    let mut pixels = tiny_skia::Pixmap::new(draw::W, draw::H).ok_or("no memory for the picture")?;
    pixels.fill(tiny_skia::Color::WHITE);
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut pixels.as_mut());
    let mut light: Vec<f32> = pixels.data().chunks_exact(4).map(|p| (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) / 17.0).collect();
    if let Some([left, top, w, h]) = photo {
        let row = draw::W as usize;
        for y in top as usize..(top + h) as usize {
            for x in left as usize..(left + w) as usize {
                let i = y * row + x;
                let shade = light[i].round().clamp(0.0, 15.0);
                let rest = light[i] - shade;
                light[i] = shade;
                let (last_x, last_y) = (x + 1 == (left + w) as usize, y + 1 == (top + h) as usize);
                if !last_x {
                    light[i + 1] += rest * 7.0 / 16.0;
                }
                if !last_y {
                    light[i + row] += rest * 5.0 / 16.0;
                    if x > left as usize {
                        light[i + row - 1] += rest * 3.0 / 16.0;
                    }
                    if !last_x {
                        light[i + row + 1] += rest / 16.0;
                    }
                }
            }
        }
    }
    let grey: Vec<u8> = light.iter().map(|l| l.round() as u8 * 17).collect();
    data::grey_png(draw::W, draw::H, &grey)
}
