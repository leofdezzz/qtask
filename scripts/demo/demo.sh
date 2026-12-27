#!/bin/sh
# Opens a panel with invented tasks, away from the real ones, for the pictures of the README.
#
# Usage: scripts/demo/demo.sh QTASK NEW_FOLDER [PORT], in a terminal of 170x46.
#
# Then, in other terminals:
#   scripts/demo/feed.py http://127.0.0.1:8123/#demo2345      a PC with invented figures; --leak for a warning
#   scripts/demo/term.py CAPTURE.txt panel.png --plain         tmux capture-pane -e -p, as an image
#   scripts/demo/record.py QTASK FOLDER/qtask.db demo.gif      the animation
#   scripts/demo/sync.py ADDRESS TMUX_SOCKET sync.gif sync.mp4  the page and the panel at once, in 100x34
#   node scripts/demo/shot.mjs ADDRESS SHOTS.json              the page, and devices.html

set -eu

qtask=$(realpath "$1")
folder=$2
port=${3:-8123}
mkdir "$folder" # It has to be new.
mkdir -p "$folder/home/config/qtask" "$folder/home/state/qtask"
cd "$folder"

export HOME="$PWD/home" XDG_CONFIG_HOME="$PWD/home/config" XDG_STATE_HOME="$PWD/home/state"
export QTASK_DB="$PWD/qtask.db"

"$qtask" add - <<'TASKS'
Renew the TLS certificate +0d ! #ops @api
Review pull request #42 today at 16:00 @web
Send the December invoice today ! @studio #money
Reply to Marta about the logo today @studio
Water the plants every monday @home
Demo with the client friday at 10:00 @web
Pay the rent on jan 1 every month @home #money
Write the migration guide @api #docs
Look for a lighter keyboard !low @home
TASKS
"$qtask" edit 1 --due "$(date -d '3 days ago' +%F)"

cat > "$XDG_CONFIG_HOME/qtask/config.toml" <<CONFIG
language = "en"
[panel]
keep_awake = false
[web]
enabled = true
port = $port
key = "demo2345"
[weather]
name = "Tokyo"
latitude = 35.6895
longitude = 139.69171
CONFIG
printf '{"note":"Standup moved to 10:15\\nAsk for access to staging","day":"%s","rounds":3}' \
    "$(date +%F)" > "$XDG_STATE_HOME/qtask/state.json"

# With another name for the machine, because it appears in the pictures.
# shellcheck disable=SC2016 # The inner shell expands it.
exec unshare -Ur --uts sh -c 'hostname laptop; exec "$1" panel' sh "$qtask"
