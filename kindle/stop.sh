#!/bin/sh
# Stops the display and brings the normal Kindle software back.
DIR="$(cd "$(dirname "$0")" && pwd)"
FRAMEWORK=${FRAMEWORK:-/etc/init.d/framework}
PIDS=${PIDS:-/tmp}
cd /
# -9: the Kindle's old shell keeps background jobs alive after a normal kill.
for p in display updater live; do
  if [ -f "$PIDS/weather-$p.pid" ]; then
    pid=$(cat "$PIDS/weather-$p.pid")
    # The Back button turns display.sh itself into this script.
    [ "$pid" = $$ ] || kill -9 "$pid" 2>/dev/null
  fi
  rm -f "$PIDS/weather-$p.pid"
done
killall -9 display.sh 2>/dev/null # anything left over from an earlier start
killall kindle-screens kindle-screens-fast waitforkey 2>/dev/null
[ "$1" = keep-paused ] && exit 0
killall -CONT volumd 2>/dev/null
lipc-set-prop com.lab126.powerd preventScreenSaver 0
# Without the redirect the Kindle software would keep our log open and block the USB drive.
"$FRAMEWORK" start </dev/null >/dev/null 2>&1
