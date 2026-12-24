#!/bin/sh
# One try-out: fetches everything once, shows the weather, writes test.log. Changes nothing else.
DIR="$(cd "$(dirname "$0")" && pwd)"
. "$DIR/config.sh"
use_place "${PLACES%% *}"
EIPS=${EIPS:-/usr/sbin/eips}
cd /
exec </dev/null >"$DIR/test.log" 2>&1
echo "Started: $(date)"
cat /etc/prettyversion.txt; uname -a
echo "Memory:"; head -4 /proc/meminfo
echo "Wi-Fi: $(lipc-get-prop com.lab126.wifid cmState)"
for p in waitforkey lipc-set-prop killall renice nice; do echo "$p: $(command -v $p)"; done
ls -l "$EIPS" /etc/init.d/framework /etc/init.d/volumd /proc/keypad /proc/fiveway
sleep 3 # let the menu close first
"$EIPS" 2 38 "Fetching the weather, please wait ..."
echo "Fast version: $("$DIR/kindle-screens-fast" --check 2>&1)"
mkdir -p "$DIR/cache/test"
a=$(date +%s)
"$DIR/kindle-screens" "$DIR/cache/test"; result=$?
b=$(date +%s)
echo "Program ended with $result after $((b - a)) seconds"
ls -l "$DIR/cache/test"
if [ -f "$DIR/cache/test/weather.png" ]; then
  "$EIPS" -f -g "$DIR/cache/test/weather.png"; echo "Picture shown, result $?"
else
  "$EIPS" 2 38 "No picture. Connect it to the Mac again."
fi
echo "Finished: $(date)"
sync
