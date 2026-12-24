#!/bin/sh
# Shows the code of each button you press. Stop with Ctrl+C.
echo "Press each button once: left next, left previous, right next, right previous, middle, Home."
while true; do
  key=$(waitforkey) || { echo "waitforkey does not work on this Kindle"; exit 1; }
  [ "${key##* }" = 1 ] && echo "Button code: ${key%% *}"
done
