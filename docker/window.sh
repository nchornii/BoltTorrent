#!/bin/sh
# Packs the window for browsers: docker/window.sh <bolttorrent.wasm> <folder>
# The folder is what WINDOW_DIR of bolttorrent-server names.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$2"
wasm-bindgen --target web --no-typescript --out-dir "$2" "$1"
if [ -z "${QUICK:-}" ]; then
    wasm-opt -O2 --all-features "$2/bolttorrent_bg.wasm" -o "$2/opt.wasm"
    mv "$2/opt.wasm" "$2/bolttorrent_bg.wasm"
fi
cp "$here"/crates/bolttorrent_desktop/web/* "$2/"
# Packed once here instead of at every visit. Browsers take Brotli over HTTPS (and from
# localhost) only, gzip everywhere: the file as it is would never be asked for.
for f in "$2"/*.wasm "$2"/*.js "$2"/*.css; do
    gzip -k -"${QUICK:-9}" "$f" &
    brotli -k -q "${QUICK:-11}" "$f" &
done
wait
rm "$2"/*.wasm "$2"/*.js "$2"/*.css
