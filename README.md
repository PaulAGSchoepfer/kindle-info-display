# Kindle info display

Turns a jailbroken Kindle 4 (2011, the one with buttons) into an e-ink display for weather, rain radar,
cycling advice, news and warnings, live departures and planes nearby. The Kindle fetches and draws
everything itself over Wi-Fi; no other computer is needed. A private, non-commercial hobby project,
written with the help of Claude.

## Install

You need a jailbroken Kindle 4 with KUAL. Try it at your own risk.

1. Build the two Kindle programs on a Mac (needs Rust, see `kindle-app/build.sh`): `sh kindle-app/build.sh`
2. Edit `kindle/config.sh`: places, pages, news, stops. Fill in `CONTACT` if you want departures.
3. Copy `kindle/` to the Kindle as `weather-display/`, and `kindle-menu/` as `extensions/weather-display/`.
4. In KUAL, open "Weather display" and choose "Test" first, then "Start display".

The rain radar and warnings are set up for the Netherlands (`COUNTRY="NL"`) and Austria (`COUNTRY="AT"`).

## Buttons

| Button | What it does |
|---|---|
| Side buttons, left/right arrow | previous or next page |
| Up/down arrow, Keyboard/Menu button | other place |
| Middle | large or detailed |
| Home | first page |
| Back | ends the display and returns to the normal Kindle |

If it hangs, hold the power switch for about 20 seconds. The display never starts by itself.

## Spotify

The page "music" shows what is playing and controls it; the sound still comes from your phone or
speaker. Needs Spotify Premium. Set it up once, and again after 180 days:

1. On https://developer.spotify.com/dashboard create an app with the redirect URI
   `http://127.0.0.1:8888/callback` and "Web API", and copy its client id.
2. Plug in the Kindle and run `python3 tools/spotify_login.py <client id>` (the id is only needed the first time).

The login is only stored on the Kindle, in `weather-display/spotify`: do not share that file or copy it back.

| On this page | What it does |
|---|---|
| Middle | play or pause |
| Up/down arrow | previous or next song |
| Keyboard/Menu | quieter or louder (not every device allows this) |

## Data sources

- Weather and air quality: [Open-Meteo](https://open-meteo.com)
- Rain: [Buienradar](https://www.buienradar.nl), [GeoSphere Austria](https://data.hub.geosphere.at), [RainViewer](https://www.rainviewer.com)
- Warnings: [MeteoAlarm](https://meteoalarm.org)
- Departures: [Transitous](https://transitous.org/sources/), with data from [OpenStreetMap](https://www.openstreetmap.org/copyright).
  Please read their [usage policy](https://transitous.org/api/) and send your own contact, not someone else's.
- Planes: [adsb.lol](https://adsb.lol), routes from [adsbdb](https://www.adsbdb.com)
- Music: [Spotify](https://developer.spotify.com)
- Holidays: [Nager.Date](https://date.nager.at); news: any RSS feed

## Licence

The code is under the MIT licence. The font Arimo in `kindle-app/fonts` has its own licence, `OFL.txt`.
