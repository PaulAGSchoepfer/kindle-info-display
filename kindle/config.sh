# Settings for the Kindle display.

# Your places, in the order of the up and down arrows. Each one needs an entry below.
PLACES="amsterdam graz wien"

# Pages for every place, in order. Leave one out to skip it. "planes" is fetched live.
# "departures" too; it appears once CONTACT is filled in (see below) and the place has a STOP.
# "music" shows and controls Spotify; it appears after "python3 tools/spotify_login.py" on the Mac.
PAGES="weather radar cycling today departures planes music"
LIVE_PAGES="departures planes music"

use_place() { # sets everything that differs between the places
  PLANES_KM=50 STOP="" STOP_AT="" STOP_RADIUS=200 STOP_KIND=all WARN_AREA=""
  case $1 in
  graz)
    PLACE="Graz" LAT="47.07" LON="15.44" TIMEZONE="Europe/Vienna" COUNTRY="AT"
    NEWS_NAME="ORF Steiermark" NEWS_URL="https://rss.orf.at/steiermark.xml"
    WARN_AREA="Graz" # only warnings for areas whose name starts with this
    PLANES_KM=80
    STOP="Graz Hauptbahnhof" STOP_AT="47.0725,15.4163" STOP_RADIUS=200
    ;;
  wien)
    PLACE="Wien" LAT="48.21" LON="16.37" TIMEZONE="Europe/Vienna" COUNTRY="AT"
    NEWS_NAME="ORF Wien" NEWS_URL="https://rss.orf.at/wien.xml"
    WARN_AREA="Wien"
    ;;
  *)
    PLACE="Amsterdam" LAT="52.37" LON="4.90" TIMEZONE="Europe/Amsterdam" COUNTRY="NL"
    NEWS_NAME="NL Times" NEWS_URL="https://nltimes.nl/rssfeed2"
    STOP="Amsterdam Centraal" STOP_AT="52.3789,4.9003" STOP_RADIUS=250 STOP_KIND=trains
    ;;
  esac
  SCREENS=""
  for page_name in $PAGES; do
    [ "$page_name" = departures ] && { [ -z "$STOP" ] || [ -z "$CONTACT" ]; } && continue
    [ "$page_name" = music ] && [ ! -s "$SPOTIFY" ] && continue
    SCREENS="${SCREENS:+$SCREENS }$page_name"
  done
  export PLACE LAT LON TIMEZONE COUNTRY NEWS_NAME NEWS_URL WARN_AREA SCREENS PLANES_KM
  export STOP STOP_AT STOP_RADIUS STOP_KIND CONTACT SPOTIFY SPOTIFY_KEY
}

# Departures come from transitous.org, run by volunteers. They ask that a program is open source
# and sends a contact with each request: an e-mail or web address. Empty = no departures.
CONTACT=""

# The Spotify login made on the Mac (private!), and where the key for one hour is kept.
SPOTIFY="$DIR/spotify"
SPOTIFY_KEY="${PIDS:-/tmp}/weather-spotify"

# Seconds between updates: the place on the screen, the other places, live pages while they are
# showing, and the pause after a failed update.
INTERVAL=900
OTHER_INTERVAL=3600
LIVE_INTERVAL=60
MUSIC_INTERVAL=10 # only draws when something has changed
RETRY=300

# Button codes of the Kindle 4 (taken from KOReader's key table for this model).
# Several codes can be listed with spaces between them.
KEYS_NEXT="191 104 106"  # side buttons and right arrow
KEYS_PREV="109 193 105"  # side buttons and left arrow
KEYS_PLACE_NEXT="108 139" # down arrow, Menu button
KEYS_PLACE_PREV="103 29"  # up arrow, Keyboard button
KEYS_HOME="102"
KEYS_DETAIL="194"        # middle button: switch between large and detailed
KEYS_EXIT="158"          # Back button: leave the display, return to the normal Kindle

# On the music page these buttons do something else:
KEYS_MUSIC_PLAY="194"     # middle button
KEYS_MUSIC_NEXT="108"     # down arrow
KEYS_MUSIC_PREVIOUS="103" # up arrow
KEYS_MUSIC_LOUDER="139"   # Menu button
KEYS_MUSIC_QUIETER="29"   # Keyboard button
