#!/bin/bash
# Starts the BoltTorrent.app that people get and tells whether its window opens (issue #18: an app
# that never leaves _dyld_start). The release job runs it on the signed disk image before anything is
# published; it also checks a published release.
#
#   tools/mac/launch-check.sh --dmg <file.dmg> [--sha256 <hex>]   # the app inside a disk image
#   tools/mac/launch-check.sh --app <BoltTorrent.app>             # an app that is unpacked already
#   tools/mac/launch-check.sh --release v2.4.1                    # downloads that release's disk image
#                                                                 # and checks GitHub's digest of it: the
#                                                                 # one for this processor (or for --arch),
#                                                                 # the universal one where there is none
#   --timeout <s>   how long the window may take, per processor (default 60)
#   --arch <a>      arm64, x86_64 or all (default): every slice this Mac can run (x86_64 needs Rosetta)
#   --out <dir>     where the report goes (default: a new /tmp/bolttorrent-launch-check.XXXXXX)
#   --entry-only    run --help to check dyld and main on hosts without Metal, skipping window creation
#   --log           also include system extensions and recent launch logs on a hang. Review before sharing.
#
# By default we start the demo off screen (`--demo --offscreen --shot`): made-up data, no window on the
# screen, no engine. It runs on a copy in a new folder of /tmp with its own HOME (so it reads and writes
# no one's ~/Library/Application Support/BoltTorrent), under sandbox-exec with the network closed, and
# is stopped by its own PID when the time is up. Nothing else is touched: no sudo, no Gatekeeper
# setting, no quarantine mark is added or removed, no signature is changed; the copy is unregistered
# from LaunchServices and deleted at the end, the disk image is detached.
#
# The window has opened when the program says it took the picture ("saved …"), or, in a release
# build, which has no camera for windows that are never shown, when it says that pictures need a
# build with `--features pictures`: both are said only after the window is made and drawn.
#
# What it cannot show: a downloaded copy is not quarantined here (curl sets no mark), so Gatekeeper's
# first-start check is not part of the run. Exit codes: 0 every start opened its window, 1 a start
# hung, crashed or failed, 2 a wrong argument, 3 nothing could be started (download, digest, image,
# signature).
set -uo pipefail

here=$(cd "$(dirname "$0")" && pwd)
dmg= app= release= sha= timeout=60 want=all out= log= entry=
while [ $# -gt 0 ]; do
    case $1 in
        --dmg|--app|--release|--sha256|--timeout|--arch|--out)
            [ -n "${2-}" ] || { echo "$1 needs a value" >&2; exit 2; } ;;
    esac
    case $1 in
        --dmg) dmg=${2-}; shift ;;
        --app) app=${2-}; app=${app%/}; shift ;;
        --release) release=${2-}; shift ;;
        --sha256) sha=$(echo "${2-}" | tr 'A-F' 'a-f'); shift ;;
        --timeout)
            case ${2-} in "" | 0* | *[!0-9]*) echo "--timeout needs whole seconds" >&2; exit 2 ;; esac
            timeout=$2; shift ;;
        --arch)
            case ${2-} in arm64 | x86_64 | all) want=$2 ;; *) echo "--arch: arm64, x86_64 or all" >&2; exit 2 ;; esac
            shift ;;
        --out) out=${2-}; shift ;;
        --log) log=1 ;;
        --entry-only) entry=1 ;;
        -h | --help) sed -n '2,31p' "$0"; exit 0 ;;
        *) echo "launch-check.sh: what is $1?" >&2; exit 2 ;;
    esac
    shift
done
[ "$(uname)" = Darwin ] || { echo "launch-check.sh runs on a Mac" >&2; exit 1; }
n=0
for x in "$dmg" "$app" "$release"; do [ -n "$x" ] && n=$((n + 1)); done
[ $n -eq 1 ] || { echo "launch-check.sh: one of --dmg, --app or --release" >&2; exit 2; }
if [ -n "$sha" ] && ! [[ $sha =~ ^[0-9a-f]{64}$ ]]; then
    echo "--sha256 needs 64 hexadecimal digits" >&2; exit 2
fi

if [ -z "$out" ]; then
    out=$(mktemp -d /tmp/bolttorrent-launch-check.XXXXXX) || exit 3
else
    mkdir -p "$out" || exit 3
    out=$(cd "$out" && pwd) || exit 3
fi
work=$(mktemp -d /tmp/bolttorrent-launch-work.XXXXXX) || exit 3
mnt= pid= copy=
lsregister=/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister
ours() {
    local parent
    parent=$(ps -o ppid= -p "$1" 2>/dev/null | tr -d ' ')
    [ "$parent" = "$$" ]
}
cleanup() {
    if [ -n "$pid" ] && ours "$pid"; then kill -KILL "$pid" 2>/dev/null; fi
    if [ -n "$mnt" ]; then
        hdiutil detach -quiet "$mnt" 2>/dev/null || hdiutil detach -quiet -force "$mnt" 2>/dev/null || return 1
    fi
    if [ -n "$copy" ] && [ -x "$lsregister" ]; then "$lsregister" -u "$copy" >/dev/null 2>&1; fi
    rm -rf "$work"
}
trap cleanup EXIT
trap 'exit 1' INT TERM HUP

say() { echo "$*" | tee -a "$out/report.txt"; }
fail_early() { say "CANNOT CHECK: $*"; exit 3; }
: >"$out/report.txt"
say "launch check of BoltTorrent, $(date -u +%Y-%m-%dT%H:%M:%SZ)"
say "this Mac: macOS $(sw_vers -productVersion) ($(sw_vers -buildVersion)), $(uname -m), Gatekeeper: $(spctl --status 2>&1)"

# ---- the disk image -------------------------------------------------------------------------------
if [ -n "$release" ]; then
    [[ $release =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "--release needs a tag like v2.4.1" >&2; exit 2; }
    api=https://api.github.com/repos/Piwqust/BoltTorrent/releases/tags/$release
    curl -fsSL --retry 2 -H 'Accept: application/vnd.github+json' -o "$work/release.json" "$api" \
        || fail_early "could not read $api"
    # Since #38 a release has one image per processor; up to 2.5 it had only the universal one.
    case $want in arm64 | x86_64) mine=$want ;; *) mine=$(uname -m) ;; esac
    url= digest= name=
    for wanted in "bolttorrent-macos-$mine.dmg" "bolttorrent-${release#v}-macos-universal.dmg" bolttorrent-macos-universal.dmg; do
        i=0
        while asset=$(plutil -extract "assets.$i.name" raw -o - "$work/release.json" 2>/dev/null); do
            if [ "$asset" = "$wanted" ]; then
                name=$asset
                url=$(plutil -extract "assets.$i.browser_download_url" raw -o - "$work/release.json")
                digest=$(plutil -extract "assets.$i.digest" raw -o - "$work/release.json" 2>/dev/null)
                break 2
            fi
            i=$((i + 1))
        done
    done
    [ -n "$url" ] || fail_early "$release has no disk image for $mine"
    case $url in https://github.com/Piwqust/BoltTorrent/releases/download/*) ;; *) fail_early "unexpected address $url" ;; esac
    case $digest in sha256:*) ;; *) fail_early "GitHub gives no sha256 digest for $name" ;; esac
    [ -z "$sha" ] || [ "$sha" = "${digest#sha256:}" ] || fail_early "--sha256 is not GitHub's digest ${digest#sha256:}"
    sha=${digest#sha256:}
    say "download: $url"
    curl -fsSL --retry 2 -o "$work/$name" "$url" || fail_early "could not download $url"
    dmg=$work/$name
fi
if [ -n "$dmg" ]; then
    [ -f "$dmg" ] || fail_early "no file $dmg"
    have=$(shasum -a 256 "$dmg" | cut -d' ' -f1)
    say "disk image: $(basename "$dmg"), $(stat -f %z "$dmg") bytes, sha256 $have"
    if [ -n "$sha" ]; then
        [ "$have" = "$sha" ] || fail_early "sha256 differs from the expected $sha"
        say "  the digest is the expected one"
    fi
    hdiutil verify -quiet "$dmg" 2>"$work/verify.txt" \
        || { cat "$work/verify.txt" >>"$out/report.txt"; fail_early "hdiutil verify failed"; }
    mkdir "$work/mnt"
    hdiutil attach -readonly -nobrowse -noautoopen -mountpoint "$work/mnt" "$dmg" >/dev/null 2>"$work/attach.txt" \
        || { cat "$work/attach.txt" >>"$out/report.txt"; fail_early "the disk image does not attach"; }
    mnt=$work/mnt
    [ -d "$mnt/BoltTorrent.app" ] || fail_early "no BoltTorrent.app in the disk image"
    app=$mnt/BoltTorrent.app
else
    [ -n "$sha" ] && fail_early "--sha256 is for --dmg and --release"
fi

# ---- the copy that is started ---------------------------------------------------------------------
[ -f "$app/Contents/Info.plist" ] || fail_early "no Info.plist in $app"
copy=$work/app/BoltTorrent.app
mkdir -p "$work/app"
ditto "$app" "$copy" || fail_early "could not copy $app"
if [ -n "$mnt" ]; then
    hdiutil detach -quiet "$mnt" 2>/dev/null || hdiutil detach -quiet -force "$mnt" 2>/dev/null \
        || fail_early "could not detach the test image"
    mnt=
fi
key() { plutil -extract "$1" raw -o - "$copy/Contents/Info.plist" 2>/dev/null || echo "?"; }
exe=$copy/Contents/MacOS/$(key CFBundleExecutable)
[ -x "$exe" ] || fail_early "no executable $exe"
say "app: $(key CFBundleIdentifier) $(key CFBundleShortVersionString), build $(key CFBundleVersion), commit $(key BoltTorrentCommit), needs macOS $(key LSMinimumSystemVersion)"
slices=$(lipo -archs "$exe" 2>/dev/null || file -b "$exe" | grep -o -E 'arm64e?|x86_64' | sort -u | tr '\n' ' ')
say "slices: $slices"
{
    echo "== codesign -dvvv"
    for a in $slices; do
        echo "[$a]"
        codesign -dvvv --arch "$a" "$copy" 2>&1 | grep -E '^(Identifier|Format|CodeDirectory|CDHash|Authority|TeamIdentifier|Runtime Version|Signature)'
    done
    echo "== spctl --assess (what Gatekeeper would say to a quarantined copy; not part of the verdict)"
    spctl --assess -vv --type execute "$copy" 2>&1
    echo "== extended attributes of the executable"
    xattr "$exe" 2>&1
} >"$out/signature.txt"
for a in $slices; do say "  [$a] $(grep -A20 "^\[$a\]" "$out/signature.txt" | grep -m1 '^CDHash=')"; done
if codesign --verify --strict --deep -vv "$copy" >"$work/verify.txt" 2>&1; then
    say "signature: valid (codesign --verify --strict --deep)"
else
    cat "$work/verify.txt" >>"$out/report.txt"
    fail_early "the signature does not verify; macOS would refuse to start it"
fi

# ---- no network for the app -----------------------------------------------------------------------
profile='(version 1) (allow default) (deny network-outbound (remote ip)) (deny network-inbound (local ip)) (deny network-bind (local ip))'
command -v sandbox-exec >/dev/null || fail_early "sandbox-exec is missing: the app would run with the network"
if sandbox-exec -p "$profile" /usr/bin/curl -s -m 5 -o /dev/null https://github.com 2>/dev/null; then
    fail_early "sandbox-exec did not close the network"
fi

# ---- the starts -----------------------------------------------------------------------------------
can_run() {
    case $1 in
        arm64) [ "$(uname -m)" = arm64 ] ;;
        x86_64) [ "$(uname -m)" = x86_64 ] || arch -x86_64 /usr/bin/true 2>/dev/null ;;
    esac
}
failed=0 ran=0
start() {
    local a=$1 d=$out/$1 home=$work/home-$1 code= state= t0 elapsed
    mkdir -p "$d" "$home" "$work/tmp-$a" || fail_early "could not prepare the test folders"
    set -- --demo --offscreen --lang en --size 1007x640 --layout default --config "$home/config.toml" \
        --shot "$d/window.png" --shot-delay-ms 1500
    if [ -n "$entry" ]; then set -- --help; fi
    touch "$work/t0-$a"
    t0=$(date +%s)
    # exec all the way (env, sandbox-exec, arch): $! is the app itself
    env -i HOME="$home" CFFIXED_USER_HOME="$home" TMPDIR="$work/tmp-$a/" USER="${USER-}" LOGNAME="${USER-}" \
        PATH=/usr/bin:/bin:/usr/sbin:/sbin LANG=en_US.UTF-8 \
        sandbox-exec -p "$profile" /usr/bin/arch "-$a" "$exe" "$@" \
        >"$d/stdout.txt" 2>"$d/stderr.txt" </dev/null &
    pid=$!
    local ticks=$((timeout * 4))
    while [ $ticks -gt 0 ] && kill -0 "$pid" 2>/dev/null; do
        sleep 0.25
        ticks=$((ticks - 1))
    done
    elapsed=$(($(date +%s) - t0))
    local p=$pid
    if kill -0 "$pid" 2>/dev/null; then
        state=hung
        {
            echo "== ps (STAT T = stopped, U = waiting in the kernel)"
            ps -o pid=,ppid=,stat=,etime=,comm= -p "$pid"
            echo "threads: $(ps -M -p "$pid" 2>/dev/null | tail -n +2 | wc -l | tr -d ' ')"
        } >"$d/process.txt" 2>&1
        sample "$pid" 1 -mayDie -file "$d/sample.txt" >/dev/null 2>&1 || echo "sample could not attach" >"$d/sample.txt"
        set -- --app "$copy" --pid "$pid"
        [ -n "$log" ] && set -- "$@" --log --extensions
        bash "$here/diagnose-launch.sh" "$@" >"$d/diagnose.txt" 2>&1
        if ours "$pid"; then
            kill -TERM "$pid" 2>/dev/null
            sleep 2
            ours "$pid" && kill -KILL "$pid" 2>/dev/null
        fi
        # A suspended exec may still be waiting on a system policy decision. Never block
        # indefinitely in wait after the timeout, even if SIGKILL has not taken effect yet.
        if ! kill -0 "$pid" 2>/dev/null; then wait "$pid" 2>/dev/null; fi
    else
        wait "$pid"
        code=$?
        if [ -n "$entry" ] && [ "$code" -eq 0 ] && grep -q -- '--offscreen' "$d/stdout.txt"; then
            state=started
        elif [ -z "$entry" ] && [ "$code" -eq 0 ] && grep -q '^saved ' "$d/stdout.txt" && [ -s "$d/window.png" ]; then
            state=opened
        elif [ -z "$entry" ] && [ "$code" -eq 1 ] && grep -q 'pictures need a build with `--features pictures`' "$d/stderr.txt"; then
            state=opened
        elif [ "$code" -gt 128 ]; then
            state="killed by signal $((code - 128))"
        else
            state="exited with $code"
        fi
    fi
    pid=
    ran=$((ran + 1))
    if [ "$state" = started ]; then
        say "[$a] main reached (${elapsed} s), window check skipped"
        return
    fi
    if [ "$state" = opened ]; then
        say "[$a] the window opened (${elapsed} s)"
        return
    fi
    failed=1
    say "[$a] FAILED: $state after ${elapsed} s; stderr:"
    head -c 2000 "$d/stderr.txt" | sed 's/^/    /' | tee -a "$out/report.txt"
    # the crash report of this very process, if ReportCrash wrote one
    local reports=$HOME/Library/Logs/DiagnosticReports f=
    case $state in "killed by signal"*)
        for _ in 1 2 3 4 5 6 7 8 9 10; do
            f=$(find "$reports" -maxdepth 1 -newer "$work/t0-$a" -iname 'bolttorrent*' 2>/dev/null \
                | while IFS= read -r r; do grep -qE "\"pid\" *: *$p[^0-9]" "$r" && echo "$r"; done | head -1)
            [ -n "$f" ] && break
            sleep 1
        done ;;
    esac
    [ -n "$f" ] && cp "$f" "$d/" && say "    crash report: $d/$(basename "$f")"
}

for a in arm64 x86_64; do
    [ "$want" = all ] || [ "$want" = "$a" ] || continue
    case " $slices " in *" $a "*) ;; *)
        if [ "$want" = "$a" ]; then say "[$a] FAILED: the app has no $a slice"; failed=1; fi
        continue ;;
    esac
    if ! can_run "$a"; then
        say "[$a] skipped: this Mac cannot run $a$([ "$a" = x86_64 ] && echo " (no Rosetta)")"
        [ "$want" = "$a" ] && failed=1
        continue
    fi
    start "$a"
done
[ $ran -gt 0 ] || { say "nothing was started"; failed=1; }
say "report: $out"
exit $failed
