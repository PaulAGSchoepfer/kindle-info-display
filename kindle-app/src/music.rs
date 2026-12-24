//! What Spotify is playing, and the buttons for it. The sound comes from a phone or speaker,
//! the Kindle is only the remote control.
use crate::data::Res;
use serde_json::Value;
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, SystemTime},
};

/// Spotify ends a login after this many days.
const LOGIN_DAYS: i64 = 180;

#[derive(Default)]
pub struct Song {
    pub title: String,
    pub by: String,
    pub album: String,
    pub playing: bool,
    pub device: String,
    pub volume: Option<i64>,
    pub can_change_volume: bool,
    cover_url: String,
    pub cover: Option<Vec<u8>>,
}

pub enum View {
    Song(Song),
    /// A headline and an explanation.
    Words(&'static str, &'static str),
}

pub struct Screen {
    pub view: View,
    /// Something that went wrong with a button, or a login that ends soon.
    pub note: String,
}

struct Player {
    agent: ureq::Agent,
    api: String,
    accounts: String,
    /// Holds the client id and the login; Spotify may replace the login at any time.
    login: PathBuf,
    /// Holds the key for one hour. Also locked, so that only one program at a time talks to Spotify.
    hour: File,
    key: String,
}

fn seconds() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn entry(file: &str, name: &str) -> Option<String> {
    file.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix('=')).map(|v| v.trim().to_string())
}

/// The saved login with a new refresh token in it.
fn replaced(file: &str, token: &str) -> String {
    file.lines().map(|l| if l.starts_with("refresh=") { format!("refresh={token}\n") } else { format!("{l}\n") }).collect()
}

const LOGIN_ENDED: &str = "login ended";

impl Player {
    fn open(login: &str, hour: &str, api: String, accounts: String) -> Res<Player> {
        #[allow(deprecated)] // only says that it lacks post-quantum algorithms
        let _ = rustls::crypto::ring::default_provider().install_default();
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(8)))
            .user_agent("kindle-screen/1.2")
            .http_status_as_error(false)
            .build()
            .into();
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut hour = options.open(hour)?;
        hour.lock()?;
        let mut saved = String::new();
        hour.read_to_string(&mut saved)?;
        let left = saved.split_once(' ').and_then(|(end, _)| end.parse::<i64>().ok()).map_or(0, |end| end - seconds());
        let key = if (60..=3600).contains(&left) { saved.split_once(' ').unwrap().1.trim().into() } else { String::new() };
        Ok(Player { agent, api, accounts, login: login.into(), hour, key })
    }

    fn new_key(&mut self) -> Res<()> {
        let file = fs::read_to_string(&self.login)?;
        let refresh = entry(&file, "refresh").ok_or("the login file has no refresh entry")?;
        let client = entry(&file, "client").ok_or("the login file has no client entry")?;
        let form = [("grant_type", "refresh_token"), ("refresh_token", refresh.as_str()), ("client_id", client.as_str())];
        let mut answer = self.agent.post(format!("{}/api/token", self.accounts)).send_form(form)?;
        let status = answer.status().as_u16();
        let body: Value = serde_json::from_slice(&answer.body_mut().read_to_vec()?).unwrap_or_default();
        if status != 200 {
            return Err(if body["error"] == "invalid_grant" { LOGIN_ENDED.into() } else { format!("Spotify login: status {status}").into() });
        }
        if let Some(new) = body["refresh_token"].as_str().filter(|n| *n != refresh) {
            // The old one may be worthless from now on, so this must survive a power cut.
            let tmp = self.login.with_extension("new");
            let mut f = File::create(&tmp)?;
            f.write_all(replaced(&file, new).as_bytes())?;
            f.sync_all()?;
            fs::rename(&tmp, &self.login)?;
        }
        self.key = body["access_token"].as_str().ok_or("Spotify login: no key")?.into();
        self.hour.set_len(0)?;
        self.hour.rewind()?;
        write!(self.hour, "{} {}", seconds() + body["expires_in"].as_i64().unwrap_or(3600).min(3600), self.key)?;
        Ok(())
    }

    fn call(&mut self, method: &str, path: &str) -> Res<(u16, Value)> {
        let mut fresh = false;
        loop {
            if self.key.is_empty() {
                self.new_key()?;
                fresh = true;
            }
            let (url, key) = (format!("{}/v1/me/player{path}", self.api), format!("Bearer {}", self.key));
            let mut answer = match method {
                "GET" => self.agent.get(url).header("Authorization", key).call()?,
                "PUT" => self.agent.put(url).header("Authorization", key).send_empty()?,
                _ => self.agent.post(url).header("Authorization", key).send_empty()?,
            };
            let status = answer.status().as_u16();
            if status == 401 && !fresh {
                self.key.clear();
                continue;
            }
            return Ok((status, serde_json::from_slice(&answer.body_mut().read_to_vec()?).unwrap_or_default()));
        }
    }

    /// None when no device is active.
    fn now(&mut self) -> Res<Option<Song>> {
        match self.call("GET", "?additional_types=track,episode")? {
            (200, v) if v["device"].is_object() => Ok(Some(song(&v))),
            (200 | 204, _) => Ok(None),
            (status, _) => Err(format!("Spotify: status {status}").into()),
        }
    }

    /// Does what a button asks for. Gives a note when Spotify refuses.
    fn press(&mut self, what: &str, now: Option<&Song>) -> Res<String> {
        let volume = |by: i64| now.and_then(|s| s.volume).map(|v| format!("/volume?volume_percent={}", (v + by).clamp(0, 100)));
        let (method, path) = match what {
            "play" => ("PUT", if now.is_some_and(|s| s.playing) { "/pause" } else { "/play" }.to_string()),
            "next" => ("POST", "/next".into()),
            "previous" => ("POST", "/previous".into()),
            "louder" | "quieter" => match volume(if what == "louder" { 10 } else { -10 }) {
                Some(path) if now.is_some_and(|s| s.can_change_volume) => ("PUT", path),
                _ => return Ok("The volume of this device can only be changed there".into()),
            },
            _ => return Err("unknown button".into()),
        };
        let (status, body) = self.call(method, &path)?;
        Ok(match status {
            200..=299 => "",
            403 if body["error"]["reason"] == "PREMIUM_REQUIRED" => "Spotify only allows this with Premium",
            404 => "No device is active: start the music there first",
            429 => "Too many requests, please wait a minute",
            _ => "Spotify does not allow this right now",
        }
        .into())
    }
}

fn song(v: &Value) -> Song {
    let (item, device) = (&v["item"], &v["device"]);
    let word = |v: &Value| v.as_str().unwrap_or("").to_string();
    let episode = item["type"] == "episode";
    let mut images: Vec<(i64, &str)> = (if episode { &item["images"] } else { &item["album"]["images"] })
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| Some((i["width"].as_i64().unwrap_or(0), i["url"].as_str()?)))
        .collect();
    images.sort();
    // The smallest one that still looks sharp, otherwise the largest.
    let cover = images.iter().find(|i| i.0 >= 400).or(images.last()).map_or("", |i| i.1);
    Song {
        title: if item.is_object() { word(&item["name"]) } else if v["currently_playing_type"] == "ad" { "Advertisement".into() } else { "Unknown title".into() },
        by: if episode {
            word(&item["show"]["name"])
        } else {
            item["artists"].as_array().into_iter().flatten().filter_map(|a| a["name"].as_str()).collect::<Vec<_>>().join(", ")
        },
        album: if episode { String::new() } else { word(&item["album"]["name"]) },
        playing: v["is_playing"] == true,
        device: word(&device["name"]),
        volume: device["volume_percent"].as_i64(),
        can_change_volume: device["supports_volume"] != false,
        cover_url: cover.into(),
        cover: None,
    }
}

fn looks(s: Option<&Song>) -> String {
    s.map_or("nothing".into(), |s| format!("{}|{}|{}|{}|{}|{:?}", s.title, s.by, s.album, s.playing, s.device, s.volume))
}

/// What to draw, or None when the picture on the screen is still right.
pub fn screen(out: &Path, press: Option<&str>, setting: impl Fn(&str, &str) -> String) -> Res<Option<Screen>> {
    let login = setting("SPOTIFY", "spotify");
    let mut player = Player::open(&login, &setting("SPOTIFY_KEY", "/tmp/weather-spotify"), setting("SPOTIFY_API", "https://api.spotify.com"), setting("SPOTIFY_ACCOUNTS", "https://accounts.spotify.com"))?;
    let seen = out.join("music.seen");
    if press.is_some() {
        // After a button there is a short message on the screen, so always draw again.
        let _ = fs::write(&seen, "");
    }
    let mut note = String::new();
    let result = (|| -> Res<Option<Song>> {
        let mut now = player.now()?;
        if let Some(what) = press {
            note = player.press(what, now.as_ref())?;
            let before = looks(now.as_ref());
            // Spotify needs a moment before it tells about the change.
            for _ in 0..if note.is_empty() { 5 } else { 0 } {
                sleep(Duration::from_millis(300));
                now = player.now()?;
                if looks(now.as_ref()) != before {
                    break;
                }
            }
        }
        Ok(now)
    })();
    let mut view = match result {
        Ok(Some(s)) => View::Song(s),
        Ok(None) => View::Words("Nothing is playing", "Start some music on your phone or speaker. After that you can control it from here."),
        Err(e) if e.to_string() == LOGIN_ENDED => View::Words("Please log in again", "Spotify ends every login after 180 days. Connect the Kindle to the Mac and run spotify_login.py."),
        Err(e) => return Err(e),
    };
    if note.is_empty() {
        let since = fs::read_to_string(&login).ok().and_then(|f| entry(&f, "since")?.parse::<i64>().ok());
        let left = since.map_or(LOGIN_DAYS, |d| d + LOGIN_DAYS - seconds() / 86400);
        if (0..=14).contains(&left) {
            note = format!("The Spotify login ends in {left} days: run spotify_login.py");
        }
    }
    let new = match &view {
        View::Song(s) => looks(Some(s)),
        View::Words(title, _) => title.to_string(),
    } + "\n" + &note;
    if out.join("music.png").exists() && fs::read_to_string(&seen).is_ok_and(|old| old == new) {
        return Ok(None);
    }
    if let View::Song(s) = &mut view {
        s.cover = (|| Some(player.agent.get(&s.cover_url).call().ok().filter(|a| a.status() == 200)?.body_mut().read_to_vec().ok()?))();
        if s.cover.is_none() && !s.cover_url.is_empty() {
            eprintln!("no cover");
        }
    }
    fs::write(&seen, new)?;
    Ok(Some(Screen { view, note }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_login_keeps_the_rest() {
        let file = "client=abc\nrefresh=old\nsince=20000\n";
        let new = replaced(file, "new");
        assert_eq!(new, "client=abc\nrefresh=new\nsince=20000\n");
        assert_eq!(entry(&new, "refresh").as_deref(), Some("new"));
        assert_eq!(entry(&new, "ref"), None);
    }

    #[test]
    fn picks_a_sharp_but_small_cover() {
        let v = serde_json::json!({"is_playing": true, "device": {"name": "Kitchen", "volume_percent": 40}, "item": {"type": "track", "name": "Song",
            "artists": [{"name": "A"}, {"name": "B"}], "album": {"name": "Record", "images": [{"url": "big", "width": 640}, {"url": "mid", "width": 300}, {"url": "tiny", "width": 64}]}}});
        let s = song(&v);
        assert_eq!((s.title.as_str(), s.by.as_str(), s.cover_url.as_str(), s.volume), ("Song", "A, B", "big", Some(40)));
        assert!(s.can_change_volume);
        assert_eq!(song(&serde_json::json!({"device": {}, "item": null, "currently_playing_type": "ad"})).title, "Advertisement");
    }
}
