#!/bin/bash
# The app's own update on Linux, the whole way and out of sight: one AppImage finds a newer one on a server of this
# computer, takes it, puts it in its own place and starts it.
#
#   tools/linux/update-test.sh                 # builds both versions first
#   tools/linux/update-test.sh --no-build      # with those of the last time
#   tools/linux/update-test.sh --no-build start forged     # only these
#
# The key is made here for this test alone, and only these two builds trust it (build-packages.sh --for-checks): the real
# one is never needed. Everything lies in a temp folder, the window is on a screen in memory (Xvfb), nothing is asked of
# the network. A copy of BoltTorrent that is installed is not touched.
#
#   quit     a downloaded version goes in when BoltTorrent quits; the next start knows it and clears up
#   button   «Update and restart»: it closes, the files change places, the new one starts with the same config
#   start    a version that waited goes in at the next start, before there is a window
#   bad      one that starts and ends at once: the old one comes back and says so. One that does not start at all never
#            takes its place
#   forged   a file other than the signed one is refused
#   folder   in a folder that is not ours it only tells
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
target=${CARGO_TARGET_DIR:-$root/target}
work=$target/update-test
to=9.0.0
case $(uname -m) in x86_64) arch=x86_64 ;; aarch64) arch=arm64 ;; esac
file=bolttorrent-linux-$arch.AppImage

mkdir -p "$work"
[ -f "$work/key.pem" ] || openssl genpkey -algorithm ed25519 -out "$work/key.pem"
key=$(openssl pkey -in "$work/key.pem" -pubout -outform DER | tail -c 32 | base64 -w0)
if [ "${1-}" = --no-build ]; then
    shift
else
    BOLTTORRENT_BUILD_VERSION=$to "$root/tools/linux/build-packages.sh" --local --only appimage --for-checks "$key" --out "$work/to"
    "$root/tools/linux/build-packages.sh" --local --only appimage --for-checks "$key" --out "$work/from"
    (cd "$root" && cargo build -q --locked -p bolttorrent-services --bin bolttorrent-sign)
    cp "$target/debug/bolttorrent-sign" "$work/"
fi
what=" ${*:-quit button start bad forged folder} "
wants() { [[ $what == *" $1 "* ]] && echo "== $1: $2"; }
from=$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' "$root/crates/bolttorrent_desktop/Cargo.toml" | head -1)

box=$(mktemp -d /tmp/bolttorrent-update-XXXXXX)
apps=$box/apps data=$box/data site=$box/site
app=$apps/BoltTorrent.AppImage
wait=$apps/.BoltTorrent.AppImage.update
failed=0
export HOME=$box/home XDG_RUNTIME_DIR=$box/run
unset WAYLAND_DISPLAY XDG_DATA_HOME XDG_CONFIG_HOME APPIMAGE APPDIR
mkdir -p "$HOME" "$XDG_RUNTIME_DIR" "$apps" "$data"; chmod 700 "$XDG_RUNTIME_DIR"

ok() { if [ "$1" = "$2" ]; then echo "   ok    $3"; else failed=$((failed + 1)); echo "   FAIL  $3: '$1', not '$2'"; fi; }
until_() { local t=$1; shift; for _ in $(seq 1 $((t * 10))); do if "$@"; then return 0; fi; sleep 0.1; done; return 1; }
sum() { sha256sum "$1" 2>/dev/null | cut -d' ' -f1; }
old_sum=$(sum "$work/from/$file") new_sum=$(sum "$work/to/$file")
is() { case $(sum "$1") in "$old_sum") echo old ;; "$new_sum") echo new ;; "") echo none ;; *) echo other ;; esac; }
# The program itself. An AppImage has a second process, which holds what is mounted; the helper is a third.
pid() {
    local p
    for p in $(pgrep -f -- "--config $box/config.toml" || true); do
        case $(readlink "/proc/$p/exe" 2>/dev/null) in */usr/bin/bolttorrent) echo "$p" ;; esac
    done
}
gone() { [ -z "$(pid)" ]; }
memo() { python3 -I -c 'import json,sys; m=json.load(open(sys.argv[1])); print((m.get("updated") or ["none"])[0], "waits" if m.get("pending") else "settled")' "$data/updates/state.json" 2>/dev/null || echo "no memory"; }
ready() { [ -f "$wait" ] && [ -f "$data/updates/bolttorrent-update.json" ]; }
done_() { grep -q "done," "$data/updates/helper.log" 2>/dev/null; }
# The new version stands in its place, runs and has read what became of the update.
taken() { [ "$(is "$app")" = new ] && [ ! -e "$data/updates/result" ] && ! gone && [[ $(memo) == *settled ]]; }
# The old one runs again and has read that it did not work out.
back() { [ ! -e "$data/updates/result" ] && ! gone && [ "$(memo)" = "none settled" ]; }
start() { BOLTTORRENT_UPDATE_BASE=http://127.0.0.1:$port setsid "$app" --config "$box/config.toml" "$@" >> "$box/said.txt" 2>&1 < /dev/null & }
quit() { "$app" --config "$box/config.toml" --do quit >> "$box/said.txt" 2>&1 || true; until_ 30 gone || true; }
leave() { local p; quit; p=$(pid); [ -z "$p" ] || kill $p 2>/dev/null || true; }
log() { sed 's/^/         /' "$data/updates/helper.log" 2>/dev/null || true; }
reset() {
    leave
    chmod 755 "$apps"; rm -rf "$apps" "$data"; mkdir -p "$apps" "$data"
    cp "$work/from/$file" "$app"
    # Air has no adapter to come up on; with a proxy Intake opens no port.
    printf 'interface = "bolttorrent-update-test"\ndata_dir = "%s"\n' "$data" > "$box/config.toml"
    printf '{"seeds":[],"settings":{"intake_proxy":"socks5h://127.0.0.1:9"}}' > "$data/seeds.json"
}

# release <AppImage>: the site as GitHub has it, with this file. Signed as the step «Sign» of release.yml does it.
release() {
    rm -rf "$site"; mkdir -p "$site/releases/latest/download" "$site/releases/download/v$to" "$box/files"
    cp "$1" "$site/releases/download/v$to/$file"
    cp "$1" "$box/files/bolttorrent-linux-x86_64.AppImage"; cp "$1" "$box/files/bolttorrent-linux-arm64.AppImage"
    echo "MZ" > "$box/setup.exe"
    "$work/bolttorrent-sign" prepare --setup "$box/setup.exe" --linux "$box/files" --version "$to" --out "$box/manifest.json" >/dev/null
    { printf 'bolttorrent-update-v1\n'; cat "$box/manifest.json"; } > "$box/message"
    openssl pkeyutl -sign -inkey "$work/key.pem" -rawin -in "$box/message" -out "$box/signature"
    jq -n --rawfile manifest "$box/manifest.json" --arg signature "$(base64 -w0 "$box/signature")" \
        '{manifest: $manifest, signature: $signature}' > "$site/releases/latest/download/bolttorrent-update.json"
}

port=$(python3 -I -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
mkdir -p "$site"
# A number of our own: in WSL the folder for the sockets cannot be written, and Xvfb looks for a free one for ever.
display=90
while [ -e "/tmp/.X$display-lock" ]; do display=$((display + 1)); done
Xvfb ":$display" -screen 0 1280x860x24 >/dev/null 2>&1 &
screen=$!
export DISPLAY=:$display
(cd "$box" && exec python3 -I -m http.server "$port" --bind 127.0.0.1 --directory "$site") >/dev/null 2>&1 &
server=$!
finish() {
    leave
    kill "$server" "$screen" 2>/dev/null || true
    chmod 755 "$apps" 2>/dev/null || true
    rm -rf "$work/left"; mkdir -p "$work/left"
    cp -r "$data/updates" "$box/said.txt" "$work/left/" 2>/dev/null || true
    rm -rf "$box"
}
trap finish EXIT
until_ 10 grep -q "X11-unix/X$display\$" /proc/net/unix || { echo "Xvfb does not start" >&2; exit 1; }

if wants quit "the version goes in when BoltTorrent quits ($from to $to)"; then
release "$work/to/$file"
reset
# A film nobody can take here ends the program the way the menu does. `--do quit` is the installer's word: it leaves a
# downloaded version alone.
start --film "$box/film" --film-span 20000-20100
ok "$(until_ 15 ready && echo ready)" ready "it is downloaded and checked by itself, beside the old one"
ok "$(is "$app")" old "nothing is changed while it runs"
until_ 40 gone || true
ok "$(until_ 90 done_ && echo done)" done "it quit and the helper has finished"
ok "$(is "$app") $(is "$wait")" "new old" "the new version is in its place, the old one waits beside it"
ok "$(pid)" "" "nothing was started on the way out"
ok "$(cat "$data/updates/result" 2>/dev/null)" 0 "it went well"
log
start
ok "$(until_ 60 taken && memo)" "$to settled" "the new version knows it has just come"
ok "$(until_ 10 test ! -e "$wait" && echo away)" away "the old one is cleared away"
ok "$(ls "$data/updates" | grep -cE 'result|job')" 0 "and so are the files on the way"
ok "$(grep -c intake_proxy "$data/seeds.json")" 1 "the list is untouched"
fi

if wants button "update and restart"; then
release "$work/to/$file"
reset
start --film "$box/film" --film-span 100000-100100 --act "15000 update"
ok "$(until_ 60 ready && echo ready)" ready "downloaded"
before=$(pid)
until_ 60 test ! -d "/proc/$before" || true
t0=$(date +%s.%N)
ok "$(until_ 90 taken && echo new)" new "the new version is in its place and runs"
t1=$(date +%s.%N)
now=$(pid)
ok "$(tr '\0' ' ' < "/proc/${now:-self}/cmdline" | grep -c -- "--shown --config $box/config.toml")" 1 "with the same config"
ok "$(memo)" "$to settled" "it knows where it comes from"
ok "$(tr '\0' '\n' < "/proc/${now:-self}/environ" | sed -n 's/^APPIMAGE=//p')" "$app" "and where it stands"
ok "$(until_ 10 done_ && pid | wc -l)" 1 "the helper goes and one BoltTorrent stays"
echo "         $(echo "$t1 $t0" | awk '{ printf "%.1f", $1 - $2 }') s from the old one's end to the new one's list"
log
fi

if wants start "a version that waited"; then
release "$work/to/$file"
reset
start
ok "$(until_ 60 ready && echo ready)" ready "downloaded"
kill -KILL $(pid) || true; until_ 10 gone || true
ok "$(is "$app")" old "a stopped program installs nothing"
# By somebody who never asks how it ended, as some menus do: the helper must not wait for what is left of it.
BOLTTORRENT_UPDATE_BASE=http://127.0.0.1:$port python3 -I -c 'import subprocess, sys, time
subprocess.Popen(sys.argv[1:], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
time.sleep(100)' "$app" --config "$box/config.toml" &
careless=$!
ok "$(until_ 90 taken && memo)" "$to settled" "the next start puts it in and starts it"
kill $careless
fi

if wants bad "a version that does not start"; then
printf '#!/bin/sh\n[ "$1" = --help ] && exit 0\nexit 1\n' > "$box/ends"
printf '#!/bin/sh\nexit 1\n' > "$box/broken"
for bad in ends broken; do
    release "$box/$bad"
    reset
    start --film "$box/film" --film-span 100000-100100 --act "15000 update"
    ok "$(until_ 60 ready && echo ready)" ready "$bad: downloaded"
    before=$(pid)
    until_ 60 test ! -d "/proc/$before" || true
    ok "$(until_ 60 done_ && is "$app")" old "$bad: the old one is in its place"
    ok "$(until_ 60 back && memo)" "none settled" "$bad: it runs again and knows that it did not work out"
    grep -q "helper\|does not start" "$data/updates/helper.log" || failed=$((failed + 1))
    log
done
fi

if wants forged "another file in place of the signed one"; then
release "$work/to/$file"
printf 'x' | dd of="$site/releases/download/v$to/$file" bs=1 seek=2000000 conv=notrunc 2>/dev/null
reset
start
until_ 60 test -s "$data/updates/state.json" || true
sleep 8
ok "$(is "$app") $(is "$wait") $(ls -A "$apps" | wc -l)" "old none 1" "it was thrown away"
fi

if wants folder "one that is not ours"; then
release "$work/to/$file"
reset
chmod 555 "$apps"
start
until_ 60 test -s "$data/updates/state.json" || true
sleep 5
ok "$(is "$app") $(ls -A "$apps" | wc -l)" "old 1" "nothing is downloaded there"
leave
chmod 755 "$apps"
fi

echo
[ $failed = 0 ] && echo "All good." || { echo "$failed checks failed; what is left: $work/left"; exit 1; }
