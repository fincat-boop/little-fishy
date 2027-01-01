#!/bin/bash
# Starts the whole app for a few seconds and asks every part of it to answer. Nothing is shown, and the settings of an
# installed app are not touched. Run before every build, and again on the built app:
#   tools/start-check.sh [path to "little fishy.app"] [path to a model, to translate one invented sentence too]
# FISHY_PICTURES is an existing folder for a picture of every window, drawn by the app itself and not taken from the screen.
set -euo pipefail
APP="${1:-}"; MODEL="${2:-}"; PICTURES=(${FISHY_PICTURES:+--pictures "$FISHY_PICTURES"})
cd "$(dirname "$0")/.."
DIR="$(mktemp -d)"; trap 'rm -rf "$DIR"' EXIT
if [ -n "$APP" ]; then
  PROGRAM="$APP/Contents/MacOS/little fishy"
else
  export PATH="$HOME/.cargo/bin:$PATH"
  # Its own folder, so that a build elsewhere does not compile everything twice.
  CARGO_TARGET_DIR="$PWD/target" cargo build -q -p fishy
  PROGRAM=target/debug/fishy
fi
if [ -n "$MODEL" ]; then mkdir "$DIR/models"; ln -s "$MODEL" "$DIR/models/"; fi
SAVED='{ "language": "he", "target": "en", "tone": "casual", "toggle": "Super+Digit1", "words": 2 }'
# The first window: only where nothing was saved, or when it is asked for.
for answer in he en close; do mkdir "$DIR/$answer"; "$PROGRAM" --start-check "$DIR/$answer" --answer "$answer" ${PICTURES[@]+"${PICTURES[@]}"}; done
mkdir "$DIR/again"; echo "$SAVED" > "$DIR/again/settings.json"
"$PROGRAM" --start-check "$DIR/again" --welcome --answer en
# And everything else, as a person with saved settings has it.
echo "$SAVED" > "$DIR/settings.json"
"$PROGRAM" --start-check "$DIR" ${PICTURES[@]+"${PICTURES[@]}"}
