#!/bin/sh
# Turns the Kindle into a display: pauses the reading software and keeps it awake.
DIR="$(cd "$(dirname "$0")" && pwd)"
FRAMEWORK=${FRAMEWORK:-/etc/init.d/framework}
cd /
[ "$(nice)" = 5 ] && renice -n -5 $$ >/dev/null 2>&1 # KUAL starts programs with low priority
"$DIR/stop.sh" keep-paused
"$FRAMEWORK" stop </dev/null >/dev/null 2>&1
killall -STOP volumd 2>/dev/null # as KOReader does: a USB cable must not take our files away
for f in /proc/keypad /proc/fiveway; do [ -e "$f" ] && echo unlock >"$f"; done
lipc-set-prop com.lab126.powerd preventScreenSaver 1
lipc-set-prop com.lab126.cmd wirelessEnable 1
lipc-set-prop -i com.lab126.wifid enable 1
"$DIR/display.sh" </dev/null >"$DIR/display.log" 2>&1 &
echo $! >"${PIDS:-/tmp}/weather-display.pid"
