#!/bin/sh
# Shows weather, radar, cycling, news and planes on a Kindle 4, without any other computer.
# Side buttons and left/right: pages. Up/down: places. Middle: large or detailed, stays that way.
# Menu and Keyboard also change the place. Home: first page. Back: leave the display.
# On the music page the middle, up/down, Keyboard and Menu control Spotify. Start with start.sh, stop with stop.sh.
#
# The Kindle's old shell does not end background jobs from a trap, so there are no traps or timers
# here: background jobs only read the state file, and stop.sh ends them the hard way.
DIR="$(cd "$(dirname "$0")" && pwd)"
. "$DIR/config.sh"
cd / # so nothing keeps the storage busy
PIDS=${PIDS:-/tmp} # emptied by a restart, so old numbers never hit another program
CACHE="$DIR/cache"
WAITING="$CACHE/waiting"
STATE="$CACHE/state" # "<place> <page> <large|detail>", what should be on the screen now
EIPS=${EIPS:-/usr/sbin/eips}
WAITFORKEY=${WAITFORKEY:-waitforkey}
mkdir -p "$CACHE"
for p in $PLACES; do mkdir -p "$CACHE/$p"; done

PROGRAM="$DIR/kindle-screens"
[ "$("$DIR/kindle-screens-fast" --check 2>/dev/null)" = works ] && PROGRAM="$DIR/kindle-screens-fast"
echo "Program: $PROGRAM"

has() { [ -n "$1" ] && case " $2 " in *" $1 "*) return 0 ;; esac; return 1; }

first() { echo "$1"; }

neighbour() { # neighbour <next|prev> <current> <list...>: wraps around
  way=$1 cur=$2; shift 2
  before="" after="" last="" seen=0 start=$1
  for s in "$@"; do
    [ "$seen" = 1 ] && [ -z "$after" ] && after=$s
    [ "$s" = "$cur" ] && { seen=1; before=$last; }
    last=$s
  done
  if [ "$way" = next ]; then echo "${after:-$start}"; else echo "${before:-$last}"; fi
}

message() { "$EIPS" -c; "$EIPS" 2 18 "$1"; } >/dev/null 2>&1

read_state() { read place page mode <"$STATE"; }

picture() { # sets f to the picture that the state asks for; music has only one version
  f="$CACHE/$place/$page"
  [ "$mode" = detail ] && [ "$page" != music ] && f="$f-detail"
}

show() { # draws what the state asks for
  read_state
  picture
  if [ -f "$f.png" ]; then
    rm -f "$WAITING"
    "$EIPS" -f -g "$f.png" >/dev/null 2>&1
  else
    : >"$WAITING" # live() shows the picture as soon as it is there
    message "Loading $page for $place ..."
  fi
}

save_state() {
  echo "$place $page $mode" >"$STATE.new" && mv -f "$STATE.new" "$STATE"
  show
}

visit() { # visit <place> <page>
  place=$1 page=$2
  use_place "$place"
  has "$page" "$SCREENS" || page=$(first $SCREENS)
  # Old departures or planes would be misleading, so live pages always start empty.
  has "$page" "$LIVE_PAGES" && rm -f "$CACHE/$place/$page.png" "$CACHE/$place/$page-detail.png"
  save_state
}

updater() { # keeps all places up to date, the one on the screen first
  for p in $PLACES; do eval "last_$p=0"; done
  while true; do
    read_state
    now=$(date +%s) due=""
    for p in $place $PLACES; do
      eval "last=\$last_$p"
      every=$OTHER_INTERVAL
      [ "$p" = "$place" ] && every=$INTERVAL
      age=$((now - last))
      if [ $age -lt 0 ] || [ $age -ge $every ]; then due=$p; break; fi
    done
    if [ -z "$due" ]; then sleep 2 >/dev/null 2>&1; continue; fi
    use_place "$due"
    if FIRST="$page" "$PROGRAM" "$CACHE/$due"; then
      eval "last_$due=$(date +%s)"
      echo "$(date) $due updated"
      read_state
      [ "$place" = "$due" ] && ! has "$page" "$LIVE_PAGES" && show
    else
      eval "last_$due=$((now - every + RETRY))"
      echo "$(date) $due failed, keeping the old pictures"
    fi
  done
}

live() { # fetches departures or planes while they are on the screen, and ends "Loading ..."
  shown="" next=0
  while true; do
    read_state
    if has "$page" "$LIVE_PAGES"; then
      now=$(date +%s) want="$place $page" every=$LIVE_INTERVAL
      [ "$page" = music ] && every=$MUSIC_INTERVAL
      # A missing picture means that someone has just come to this page.
      if [ "$want" != "$shown" ] || [ "$now" -ge "$next" ] || [ $((next - now)) -gt 60 ] ||
        { [ ! -f "$CACHE/$place/$page.png" ] && [ "$ok" = 1 ]; }; then
        shown=$want next=$((now + every)) ok=0
        use_place "$place"
        "$PROGRAM" "$CACHE/$place" --only "$page" >"$DIR/live.log" 2>&1
        result=$? # 3: nothing has changed
        [ $result = 0 ] || [ $result = 3 ] && ok=1
        [ $ok = 0 ] && next=$((now + 60)) # be gentle when something is wrong
        read_state
        if [ "$place $page" = "$want" ]; then
          if [ $result = 0 ]; then show
          elif [ $ok = 0 ] && { [ "$page" != music ] || [ ! -f "$CACHE/$place/$page.png" ]; }; then
            message "No $page right now, trying again soon"
          fi
        fi
      fi
    else
      shown=""
      if [ -f "$WAITING" ]; then
        picture
        [ -f "$f.png" ] && show
      fi
    fi
    sleep 1 >/dev/null 2>&1
  done
}

place="" page="" mode=""
[ -f "$STATE" ] && read_state
has "$place" "$PLACES" || place=$(first $PLACES)
[ "$mode" = detail ] || mode=large
visit "$place" "$page"

updater &
echo $! >"$PIDS/weather-updater.pid"
live &
echo $! >"$PIDS/weather-live.pid"

keys() { # prints the code of every key press
  "$PROGRAM" --keys &
  echo $! >"$PIDS/weather-keys.pid" # it must not outlive the display: it reserves the buttons
  wait $!
  kill -0 $$ 2>/dev/null || return # the display itself has ended
  echo "$(date) reading the buttons with waitforkey instead" >&2
  while kill -0 $$ 2>/dev/null; do
    # prints "<code> <1 pressed | 0 released>"
    key=$("$WAITFORKEY" 2>/dev/null)
    [ -z "$key" ] && { sleep 1; continue; }
    [ "${key##* }" = 1 ] && echo "${key%% *}"
  done
}

spotify() { # spotify <button> <words>: answers at once, then draws the result
  "$EIPS" 2 38 "$2 ...                  " >/dev/null 2>&1
  if "$PROGRAM" "$CACHE/$place" --only music --press "$1" >"$DIR/music.log" 2>&1; then show
  else "$EIPS" 2 38 "That did not work. Is the Wi-Fi on?" >/dev/null 2>&1; fi
}

music_key() { # false if this button does the same as on the other pages
  [ "$page" = music ] || return 1
  if has "$1" "$KEYS_MUSIC_PLAY"; then spotify play "Play or pause"
  elif has "$1" "$KEYS_MUSIC_NEXT"; then spotify next "Next song"
  elif has "$1" "$KEYS_MUSIC_PREVIOUS"; then spotify previous "Previous song"
  elif has "$1" "$KEYS_MUSIC_LOUDER"; then spotify louder "Louder"
  elif has "$1" "$KEYS_MUSIC_QUIETER"; then spotify quieter "Quieter"
  else return 1; fi
}

keys | while read code; do
  if has "$code" "$KEYS_EXIT"; then exec "$DIR/stop.sh"
  elif music_key "$code"; then :
  elif has "$code" "$KEYS_NEXT"; then visit "$place" "$(neighbour next "$page" $SCREENS)"
  elif has "$code" "$KEYS_PREV"; then visit "$place" "$(neighbour prev "$page" $SCREENS)"
  elif has "$code" "$KEYS_PLACE_NEXT"; then visit "$(neighbour next "$place" $PLACES)" "$page"
  elif has "$code" "$KEYS_PLACE_PREV"; then visit "$(neighbour prev "$place" $PLACES)" "$page"
  elif has "$code" "$KEYS_HOME"; then visit "$place" "$(first $SCREENS)"
  elif has "$code" "$KEYS_DETAIL"; then
    if [ "$mode" = detail ]; then mode=large; else mode=detail; fi
    save_state
  fi
  echo "$(date) key $code: $place $page $mode"
done
