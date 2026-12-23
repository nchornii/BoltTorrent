#!/bin/bash
# Builds the tests once and runs their programs several at a time; says at the end what failed.
#
#   tools/linux/tests.sh                              # everything that exists on Linux
#   tools/linux/tests.sh -p bolttorrent-core          # one crate; more -p for more
#   tools/linux/tests.sh -p bolttorrent-core -- adapter   # only tests with this in their name
#   tools/linux/tests.sh --bin bolttorrent -- input_tests::fit::   # one program of all, built as with the others
#   AT_ONCE=2 tools/linux/tests.sh                    # programs at a time (one for every eight processors)
#   LIMIT=3600 tools/linux/tests.sh                   # seconds a program may take (1800)
#   STEP=fit tools/linux/tests.sh …                   # keeps what it said in test-logs/fit, beside that of other steps
#
# From Windows: tools/linux/wsl.sh 'tools/linux/tests.sh -p bolttorrent-core'. Each program's output stays in
# $CARGO_TARGET_DIR/test-logs. Runs on the network of the computer it is started on: the tests use loopback only.
set -euo pipefail
cd "$(dirname "$0")/../.."
which=()
while [ $# -gt 0 ] && [ "$1" != -- ]; do which+=("$1"); shift; done
[ $# -eq 0 ] || shift
# What only Windows has: the first window, the installer, the registry.
case " ${which[*]-} " in
    *" -p "* | *" --package "* | *" --workspace "*) ;;
    *) which=(--workspace --exclude bolttorrent --exclude bolttorrent-setup --exclude bolttorrent-winint "${which[@]}") ;;
esac

logs=${CARGO_TARGET_DIR:-target}/test-logs${STEP:+/$STEP}
rm -rf "$logs"; mkdir -p "$logs"
cargo test --locked --no-run --message-format=json-render-diagnostics "${which[@]}" > "$logs/build.json" 2> >(grep -vE '^ *(Compiling|Downloaded|Downloading|Executable) ' >&2)
# The build has written gigabytes. Until they are on the disk every flush of a test waits for them, over half a minute at times.
sync
jq -r 'select(.reason == "compiler-artifact" and .executable != null and .profile.test)
    | [.executable, (.manifest_path | sub("/Cargo.toml$"; "")), .target.name] | @tsv' "$logs/build.json" > "$logs/programs"

run() {
    IFS=$'\t' read -r exe dir name <<< "$1"
    out=$logs/$(basename "$dir")-$name.txt
    (cd "$dir" && CARGO_MANIFEST_DIR=$dir timeout "$limit" "$exe" "${@:2}") > "$out" 2>&1 && ok=ok || { [ $? != 124 ] || echo "stopped: longer than $limit s" >> "$out"; ok=FAILED; }
    said=$(grep -E '^test result' "$out" | sed 's/; 0 measured.*in /; /')
    echo "$ok  $(basename "$dir") $name: ${said:-$(tail -1 "$out")}"
}
# Each program takes all processors by itself. On four of them (GitHub's) several at a time are too much for the tests that
# wait ten seconds for something, and `cargo test` starts one after the other too.
at_once=${AT_ONCE:-$((($(nproc) + 7) / 8))}
# The tests of a macro are linked with the compiler's own libraries; `cargo test` says where they are.
export LD_LIBRARY_PATH="$(rustc --print target-libdir)${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export -f run; export logs limit=${LIMIT:-1800}
start=$SECONDS
tr '\n' '\0' < "$logs/programs" | xargs -0 -P "$at_once" -I{} bash -c 'run "$@"' _ {} "$@" | sort | tee "$logs/summary"
echo "== $(wc -l < "$logs/programs") programs in $((SECONDS - start)) s"
grep -hE '^test .* \.\.\. FAILED$' "$logs"/*.txt | sort -u || true
! grep -q ^FAILED "$logs/summary"
