#!/bin/bash
# Builds "little fishy.app" and little-fishy-<version>-arm64.dmg in target/release/bundle/. Needs Rust, Node and the Xcode
# Command Line Tools.
# FISHY_CONFIG is a file with changes to app/tauri.conf.json, and FISHY_APP_ONLY=1 stops before the .dmg.
# FISHY_SIGN is a signing identity. Without one the app is signed "ad hoc": it runs, but macOS sees every
# build as a new app and asks for the Accessibility permission again.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
export PATH="$HOME/.cargo/bin:$PATH"
[ -x vendor/engine/llama-server ] || tools/fetch-engine.sh
python3 tools/notices.py > THIRD-PARTY-NOTICES.md
tools/start-check.sh
# Otherwise the builder's home folder ends up in the program, inside error messages.
export RUSTFLAGS="--remap-path-prefix=$HOME/.cargo=/cargo --remap-path-prefix=$ROOT=/fishy --remap-path-prefix=$HOME=/home"
(cd app && npx --yes @tauri-apps/cli@2.13.1 build --bundles app ${FISHY_CONFIG:+--config "$FISHY_CONFIG"})
DIR="${CARGO_TARGET_DIR:-$ROOT/target}/release/bundle"
APP="$DIR/macos/little fishy.app"
SIGN="${FISHY_SIGN:--}"
for f in "$APP"/Contents/Resources/engine/*.dylib "$APP/Contents/Resources/engine/llama-server" "$APP"; do
  codesign --force --sign "$SIGN" "$f"
done
tools/check-app.sh "$APP"
[ -z "${FISHY_APP_ONLY:-}" ] || exit 0

VERSION="$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$APP/Contents/Info.plist")"
STAGE="$(mktemp -d)"; trap 'rm -rf "$STAGE"' EXIT
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
mkdir -p "$DIR/dmg"
NAME="little-fishy-$VERSION-arm64.dmg"
rm -f "$DIR/dmg/$NAME"
hdiutil create -quiet -volname "little fishy" -srcfolder "$STAGE" -format UDZO "$DIR/dmg/$NAME"
(cd "$DIR/dmg" && shasum -a 256 "$NAME" > "$NAME.sha256" && cat "$NAME.sha256")
echo "$DIR/dmg/$NAME"
