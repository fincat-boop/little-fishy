#!/bin/bash
# Fails if the app needs anything from outside itself and macOS, or carries paths of the computer that built it.
set -euo pipefail
APP="$1"; bad=0
codesign --verify --deep --strict "$APP"
while read -r f; do
  file -b "$f" | grep -q Mach-O || continue
  outside="$(otool -L "$f" | tail -n +2 | awk '{print $1}' | grep -vE '^(/usr/lib/|/System/Library/|@rpath/)' || true)"
  [ -z "$outside" ] || { echo "$f needs: $outside"; bad=1; }
  for lib in $(otool -L "$f" | awk '/@rpath/{sub("@rpath/","",$1); print $1}'); do
    [ -f "$(dirname "$f")/$lib" ] || { echo "$f needs $lib, which is missing"; bad=1; }
  done
  # /Users/runner is where llama.cpp's own builds are made.
  if strings -a "$f" | grep -E '/Users/' | grep -qv '/Users/runner/'; then echo "$f holds a home path"; bad=1; fi
done < <(find "$APP" -type f)
[ $bad = 0 ] && echo "ok: $APP"
exit $bad
