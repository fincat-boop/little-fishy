#!/bin/bash
# Puts the translation engine, llama.cpp's official macOS build, in vendor/engine/. The version and the hash
# are fixed. An archive that is already on the disk can be given instead of downloading it.
set -euo pipefail
cd "$(dirname "$0")/.."
TAG=b12977
NAME="llama-$TAG-bin-macos-arm64.tar.gz"
HASH=3eca6041c3a4e1a42c56136c34b88c55f5dc52028b8947f3e688548de1d7b1c9
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
FILE="${1:-$TMP/$NAME}"
[ -f "$FILE" ] || curl -fsSL --proto '=https' -o "$FILE" "https://github.com/ggml-org/llama.cpp/releases/download/$TAG/$NAME"
echo "$HASH  $FILE" | shasum -a 256 -c -
tar -xzf "$FILE" -C "$TMP"
OUT=vendor/engine
rm -rf "$OUT"; mkdir -p "$OUT"
cp "$TMP/llama-$TAG/llama-server" "$OUT/"
cp "$TMP/llama-$TAG/LICENSE" "$OUT/LICENSE-llama.cpp"
# Only the libraries that the server asks for, each under the name it asks for, without links.
todo=(llama-server)
while [ ${#todo[@]} -gt 0 ]; do
  file="${todo[0]}"; todo=("${todo[@]:1}")
  for lib in $(otool -L "$OUT/$file" | awk '/@rpath/{sub("@rpath/","",$1); print $1}'); do
    [ -f "$OUT/$lib" ] && continue
    cp -L "$TMP/llama-$TAG/$lib" "$OUT/$lib"; todo+=("$lib")
  done
done
ls "$OUT"
