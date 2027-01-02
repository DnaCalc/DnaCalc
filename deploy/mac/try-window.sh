#!/usr/bin/env bash
# Tries the window of "DNA Calc.app" as a person does, with mouse and keys, and takes pictures. For a Mac nobody works at:
# it takes the mouse, and the programs it starts may use System Events (GitHub's machines let them).
#
#   deploy/mac/try-window.sh "DNA Calc.app" WORKBOOK OUT_DIR
#
# Prints a line for each thing that was seen, and ends with 1 when one of them was not as it should be.
set -uo pipefail
app=$1 book=$2 out=$3
here=$(cd "$(dirname "$0")" && pwd)
bad=0
mouse=$(mktemp -d)/mouse
swiftc -O -o "$mouse" "$here/mouse.swift" || exit 1

say() { echo "MAC WINDOW $1: $2"; [ "$1" = ok ] || bad=1; }
is() { if [ "$2" = "$3" ]; then say ok "$1"; else say WRONG "$1: $2, and not $3"; fi; }
picture() { sleep "${2:-2}"; screencapture -x "$out/$1.png"; }
ours() { osascript -e "tell application \"System Events\" to tell (first process whose bundle identifier is \"com.dnakode.dnacalc\") to $1" 2>&1; }
frame() { echo "$(ours 'get position of window 1'), $(ours 'get size of window 1')"; }
edited() { ours 'get value of attribute "AXEdited" of (first button of window 1 whose subrole is "AXCloseButton")'; }
start() {
  open "$app" --args --app --open "$book"
  for _ in $(seq 60); do sleep 2; case $(ours 'get name of window 1') in "$(basename "$book")"*) break;; esac; done
  sleep 15
}

defaults delete com.dnakode.dnacalc >/dev/null 2>&1
start
ours 'set frontmost to true' >/dev/null
is "the window has the workbook's name" "$(ours 'get name of window 1')" "$(basename "$book")"
picture 1-window
echo "MAC WINDOW menus: $(ours 'get name of every menu bar item of menu bar 1')"
for menu in "DNA Calc" File Edit View Window Help; do
  ours "click menu bar item \"$menu\" of menu bar 1" >/dev/null
  picture "2-menu-${menu// /-}" 1
  echo "MAC WINDOW menu $menu: $(ours "get name of every menu item of menu 1 of menu bar item \"$menu\" of menu bar 1")"
  "$mouse" key 53
  sleep 1
done

# The page's bar: it takes the window along, a double click makes the window larger and smaller, and its buttons answer.
ours 'set position of window 1 to {40, 60}' >/dev/null
ours 'set size of window 1 to {1000, 640}' >/dev/null
sleep 2
"$mouse" drag 560 80 620 120
sleep 2
is "the bar takes the window along" "$(frame)" "100, 100, 1000, 640"
"$mouse" double 620 120
sleep 3
[ "$(frame)" != "100, 100, 1000, 640" ] && say ok "a double click makes the window larger" || say WRONG "a double click did nothing"
picture 3-zoomed 1
read -r x y < <(ours 'get position of window 1' | tr -d ,)
"$mouse" double $((x + 620)) $((y + 20))
sleep 3
is "another one gives it its size back" "$(frame)" "100, 100, 1000, 640"
"$mouse" click 560 400
"$mouse" key 53
picture 4-before-click 1
# File is the first button after the program's name.
"$mouse" click 300 120
picture 5-file-button 2
"$mouse" key 53
sleep 1

# A change puts a dot in the red button, and closing asks on the window itself.
"$mouse" click 560 420
is "no dot before a change" "$(edited)" false
"$mouse" type 42
"$mouse" key 36
sleep 3
is "a dot after a change" "$(edited)" true
picture 6-changed 1
"$mouse" key 13 cmd
sleep 3
is "the question hangs on its window" "$(ours 'get count of sheets of window 1')" 1
picture 7-question 1
"$mouse" key 53
sleep 2
is "Escape keeps the workbook open" "$(ours 'get count of sheets of window 1'), $(ours 'get count of windows')" "0, 1"

"$mouse" key 3 cmd,ctrl
picture 8-full-screen 5
"$mouse" key 3 cmd,ctrl
sleep 5
is "the size is the same after full screen" "$(frame)" "100, 100, 1000, 640"
osascript -e 'tell application "System Events" to tell appearance preferences to set dark mode to true'
picture 9-dark 4
osascript -e 'tell application "System Events" to tell appearance preferences to set dark mode to false'

# Quit, Don't Save, and the next start has the window where it was.
"$mouse" key 12 cmd
sleep 3
ours 'click button 3 of sheet 1 of window 1' >/dev/null
sleep 5
if pgrep -f "$app/Contents/MacOS" >/dev/null; then
  say WRONG "Quit and Don't Save ended the program"
  picture 10-not-ended 1
  pkill -f "$app/Contents/MacOS"
  sleep 3
else
  say ok "Quit and Don't Save end the program"
fi
start
is "the next start has the same place and size" "$(frame)" "100, 100, 1000, 640"
ours 'set frontmost to true' >/dev/null
picture 11-second-start 1
ours 'click menu item "Open Recent" of menu 1 of menu bar item "File" of menu bar 1' >/dev/null
echo "MAC WINDOW recent: $(ours 'get name of every menu item of menu 1 of menu item "Open Recent" of menu 1 of menu bar item "File" of menu bar 1')"
"$mouse" key 53; "$mouse" key 53
"$mouse" key 12 cmd
sleep 3
pgrep -f "$app/Contents/MacOS" >/dev/null && pkill -f "$app/Contents/MacOS"
[ $bad = 0 ] && echo "MAC WINDOW RESULT passed" || echo "MAC WINDOW RESULT FAILED"
exit $bad
