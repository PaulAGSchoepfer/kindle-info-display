#!/bin/sh
# Turns the Kindle into a display: pauses the reading software and keeps it awake.
DIR="$(cd "$(dirname "$0")" && pwd)"
KEYPAD=${KEYPAD:-/proc/keypad}
cd /
[ "$(nice)" = 5 ] && renice -n -5 $$ >/dev/null 2>&1 # KUAL starts programs with low priority
"$DIR/stop.sh" keep-paused
sleep 2 # let the menu close first
# Pause, not stop, as KOReader does: ending the Kindle software means a long restart afterwards.
killall -STOP cvm 2>/dev/null
killall -STOP volumd 2>/dev/null # a USB cable must not take our files away
for f in "$KEYPAD" /proc/fiveway; do [ -e "$f" ] && echo unlock >"$f"; done
lipc-set-prop com.lab126.powerd preventScreenSaver 1
lipc-set-prop com.lab126.cmd wirelessEnable 1
lipc-set-prop -i com.lab126.wifid enable 1
"$DIR/display.sh" </dev/null >"$DIR/display.log" 2>&1 &
echo $! >"${PIDS:-/tmp}/weather-display.pid"
