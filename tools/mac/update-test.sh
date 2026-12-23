#!/bin/bash
# The app's own update on a Mac, the whole way and out of sight: tools\mac-update-test.ps1 runs it from Windows, where the
# signing key is. It never touches BoltTorrent itself: the app is «BoltTorrent Update Test» with an identifier of its own,
# no Dock icon and nothing it opens, its data lies in /tmp, its window is off screen.
#
#   tools/mac/update-test.sh build <version>        # this version and the same code as <version>, packed, into target/update-test
#   tools/mac/update-test.sh run <version> [folder] # with the signed site beside them; folder: /Applications or ~/Applications
#
#   quit     a downloaded version goes in when BoltTorrent quits; the next start knows it and clears up
#   button   «Restart and update»: it closes, the folders change places, the new one starts with the same config
#   start    a version that waited goes in at the next start, before there is a window
#   forged   an archive other than the signed one is refused
#   image    started from a disk image it moves itself into Applications, starts from there and puts the image away (only
#            with /Applications: that is where it goes)
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$root/target/update-test
name="BoltTorrent Update Test"
to=$2
arch=$(uname -m)

if [ "$1" = build ]; then
    export PATH=$HOME/.cargo/bin:$PATH
    rm -rf "$work"; mkdir -p "$work"
    "$root/tools/mac/build.sh" --local --sign - --for-checks --out "$work/from"
    BOLTTORRENT_BUILD_VERSION=$to "$root/tools/mac/build.sh" --local --sign - --for-checks --pack --out "$work/to"
    # Another version must not stay behind as this one's program.
    rm -f "$root/target/local/bolttorrent"
    exit 0
fi

folder=${3:-$HOME/Applications}
app=$folder/$name.app
exe=$app/Contents/MacOS/bolttorrent
box=/private/tmp/bolttorrent-update-test
data=$box/data
site=$work/site
failed=0
from=$(plutil -extract CFBundleShortVersionString raw "$work/from/$name.app/Contents/Info.plist")

ok() { if [ "$1" = "$2" ]; then echo "   ok    $3"; else failed=$((failed + 1)); echo "   FAIL  $3: '$1', not '$2'"; fi; }
version() { plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist" 2>/dev/null || echo none; }
whole() { codesign --verify --strict --deep "$app" 2>/dev/null && echo whole || echo broken; }
pid() { ps -axo pid=,comm= | awk -v e="$exe" '{ p = $1; $1 = ""; sub(/^ /, ""); if ($0 == e) print p }'; }
now() { perl -MTime::HiRes=time -e 'printf "%.2f", time'; }
memo() { python3 -I -c 'import json,sys; m=json.load(open(sys.argv[1])); print((m.get("updated") or ["none"])[0], "waits" if m.get("pending") else "settled")' "$data/updates/state.json" 2>/dev/null || echo "no memory"; }
until_() { local t=$1; shift; for _ in $(seq 1 $((t * 10))); do if "$@"; then return 0; fi; sleep 0.1; done; return 1; }
gone() { [ -z "$(pid)" ]; }
one() { [ "$(pid | wc -l | tr -d ' ')" = 1 ]; }
# the new version stands in its place, runs and has read what became of the update
taken() { [ "$(version)" = "$to" ] && [ ! -e "$data/updates/result" ] && [ -n "$(pid)" ]; }
done_() { grep -q "done," "$data/updates/helper.log" 2>/dev/null; }

leave() {
    local p; p=$(pid)
    if [ -n "$p" ]; then
        "$exe" --offscreen --config "$box/config.toml" --do quit >/dev/null 2>&1 || true
        until_ 30 gone || kill $p 2>/dev/null || true
    fi
}
reset() {
    leave
    rm -rf "$app" "$box"; mkdir -p "$folder" "$data"
    ditto "$work/from/$name.app" "$app"
    # The mark a browser's download carries, already allowed by the person.
    xattr -w com.apple.quarantine "01c1;00000000;Safari;" "$app"
    # Air has no adapter to come up on; with a proxy Intake opens no port.
    printf 'interface = "bolttorrent-update-test"\ndata_dir = "%s"\n' "$data" > "$box/config.toml"
    printf '{"seeds":[],"settings":{"intake_proxy":"socks5h://127.0.0.1:9"}}' > "$data/seeds.json"
}
# As from the Dock: macOS starts it, so the rights are the app's own and not those of this shell.
start() { open -g -j "$app" --env "BOLTTORRENT_UPDATE_BASE=http://127.0.0.1:$port" --args --offscreen --config "$box/config.toml" "$@"; }

[ ! -e "$app" ] || { echo "$app is there already" >&2; exit 1; }
port=$(python3 -I -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
python3 -I -m http.server "$port" --bind 127.0.0.1 --directory "$site" >/dev/null 2>&1 &
server=$!
finish() {
    leave
    kill "$server" 2>/dev/null || true
    # Every place macOS has met the test app in: nothing of it stays registered.
    local ls=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister p
    { echo "$app"; $ls -dump 2>/dev/null | awk '/^path:/ { p = $0 } /identifier:.*bolttorrent.updatetest/ { print p }' \
        | sed -E 's/^path: +//; s/ \(0x[0-9a-f]+\)$//' | sort -u; } | while IFS= read -r p; do $ls -u "$p" >/dev/null 2>&1 || true; done
    defaults delete dev.bolttorrent.updatetest >/dev/null 2>&1 || true
    rm -rf "$app"
    mkdir -p "$work/left"; cp -R "$box/." "$work/left/" 2>/dev/null || true
    rm -rf "$box"
}
trap finish EXIT
sleep 1
ready() { [ -d "$data/updates/ready" ] && [ -f "$data/updates/bolttorrent-update.json" ]; }

echo "== quit: the version goes in when BoltTorrent quits ($from to $to, in $folder)"
reset
start
ok "$(until_ 60 ready && echo ready)" ready "it is downloaded, unpacked and checked by itself"
ok "$(version)" "$from" "nothing is changed while it runs"
kill -TERM "$(pid)"; until_ 30 gone || true
ok "$(until_ 5 done_ && echo done)" "" "a stopped program installs nothing"
start --shot "$box/a.png" --shot-delay-ms 1500
ok "$(until_ 60 taken && version)" "$to" "the next start puts it in before there is a window"
ok "$(ls "$box" | grep -c png)" 0 "and only then opens one"
leave
reset
start --shot "$box/b.png" --shot-delay-ms 9000
ok "$(until_ 60 ready && echo ready)" ready "and once more"
ok "$(until_ 60 done_ && echo done)" done "it quit and the helper has finished"
ok "$(version) $(whole)" "$to whole" "the new version is in its place"
ok "$(pid)" "" "nothing was started on the way out"
ok "$(cat "$data/updates/result" 2>/dev/null)" 0 "it went well"
start --shot "$box/c.png" --shot-delay-ms 2500
ok "$(until_ 30 taken && memo)" "$to settled" "the new version knows it has just come"
until_ 30 gone || true
ok "$(ls "$data/updates" | grep -cE 'ready|result|tar|job')" 0 "the old one and the files are cleared away"
ok "$(grep -c intake_proxy "$data/seeds.json")" 1 "the list is untouched"

echo "== button: restart and update"
reset
start --film "$box/film" --film-span 60000-60100 --act "9000 update"
ok "$(until_ 60 ready && echo ready)" ready "downloaded"
old=$(pid)
t0=$(now)
while kill -0 "$old" 2>/dev/null; do t0=$(now); sleep 0.02; done
until_ 60 taken || true
t1=$(now)
ok "$(version) $(whole)" "$to whole" "the new version is in its place"
# The helper is a run of this program too: it goes once the new version has said that it is there.
ok "$(until_ 10 one && echo one)" one "the helper goes and one BoltTorrent stays"
new=$(pid)
ok "$([ -n "$new" ] && [ "$new" != "$old" ] && echo runs)" runs "and runs"
ok "$(ps -o command= -p "$new" | grep -c -- "--shown --config $box/config.toml")" 1 "with the same config"
ok "$(memo)" "$to settled" "it knows where it comes from"
echo "         $(perl -e "printf '%.1f', $t1 - $t0") s from the old one's end to the new one's list"
sed 's/^/         /' "$data/updates/helper.log" 2>/dev/null || true
leave

echo "== forged: another archive in place of the signed one"
reset
file=$(ls "$site/releases/download/v$to/"*"$arch.tar.xz")
cp "$file" "$box/good"
printf 'x' | dd of="$file" bs=1 seek=100000 conv=notrunc 2>/dev/null
start --shot "$box/d.png" --shot-delay-ms 8000
sleep 3; until_ 60 gone || true
cp "$box/good" "$file"
ok "$(version)" "$from" "nothing was installed"
ok "$(ls "$data/updates" | grep -cE 'ready|result|tar|job')" 0 "the file was thrown away"

if [ "$folder" = /Applications ]; then
    echo "== image: into Applications, started from there"
    reset
    leave; rm -rf "$app"
    mkdir -p "$box/image"; ditto "$work/from/$name.app" "$box/image/$name.app"
    hdiutil create -quiet -srcfolder "$box/image" -volname "$name" "$box/x.dmg" 2>/dev/null
    hdiutil attach -quiet -nobrowse -noautoopen -readonly "$box/x.dmg" 2>/dev/null
    volume=/Volumes/$name
    real=$exe; exe=$volume/$name.app/Contents/MacOS/bolttorrent
    open -g -j "$volume/$name.app" --args --offscreen --config "$box/config.toml" --film "$box/film" --film-span 60000-60100 --act "5000 applications"
    ok "$(until_ 20 [ -n "$(until_ 10 pid >/dev/null; pid)" ] && echo runs)" runs "it runs from the image"
    until_ 40 gone || true
    exe=$real
    ok "$(until_ 40 [ -d "$app" ] && version) $(whole)" "$from whole" "it stands in Applications"
    until_ 20 done_ || true
    ok "$([ -n "$(pid)" ] && echo runs)" runs "and runs from there"
    ok "$([ -d "$volume" ] && echo there || echo away)" away "the image is put away"
    ok "$(ls "$data/updates" | grep -cE 'ready|part|job')" 0 "nothing is left on the way"
    sed 's/^/         /' "$data/updates/helper.log" 2>/dev/null || true
    [ ! -d "$volume" ] || hdiutil detach -quiet -force "$volume" || true
    leave
fi

echo
[ $failed = 0 ] && echo "All good." || { echo "$failed checks failed; what is left: $work/left"; exit 1; }
