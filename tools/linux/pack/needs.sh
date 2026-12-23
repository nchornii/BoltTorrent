#!/bin/bash
# What a program asks of the computer it starts on: stops when that is more than every desktop has.
#
#   needs.sh <glibc> <program> [library that travels with it]...
#   needs.sh --server <glibc> <program>      a program without a window: the C library and nothing else
#
# glibc: the oldest one it has to start with. The libraries that may be asked for are those the AppImage project leaves
# out of every AppImage, because each desktop brings them (https://github.com/AppImage/pkg2appimage/blob/master/excludelist),
# as far as we use them; any other travels with the program or is a mistake.
set -euo pipefail
server=; [ "$1" != --server ] || { server=1; shift; }
oldest=$1; shift
everywhere=" libc.so.6 libm.so.6 libdl.so.2 librt.so.1 libpthread.so.0 libgcc_s.so.1 ld-linux-x86-64.so.2 ld-linux-aarch64.so.1 \
libxcb.so.1 libXau.so.6 libX11.so.6 libX11-xcb.so.1 libwayland-client.so.0 "
[ -z "$server" ] || everywhere=" libc.so.6 libm.so.6 libdl.so.2 librt.so.1 libpthread.so.0 libgcc_s.so.1 ld-linux-x86-64.so.2 ld-linux-aarch64.so.1 "
ours=" $(for f in "${@:2}"; do readelf -d "$f" | sed -n 's/.*SONAME.*\[\(.*\)\]/\1/p'; done | tr '\n' ' ')"
bad=0
for f in "$@"; do
    for lib in $(readelf -d "$f" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p'); do
        [[ $everywhere == *" $lib "* || $ours == *" $lib "* ]] || { echo "$(basename "$f") needs $lib, which not every computer has" >&2; bad=1; }
    done
    # Versions of the C library's functions, the newest first.
    newest=$(readelf -VW "$f" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -1)
    newest=${newest#GLIBC_}
    if [ "$(printf '%s\n' "$oldest" "${newest:-0}" | sort -V | tail -1)" != "$oldest" ]; then
        echo "$(basename "$f") needs glibc $newest, and $oldest was promised:" >&2
        readelf -W --dyn-syms "$f" | grep -F "@GLIBC_$newest" | awk '{ print "   " $8 }' >&2
        bad=1
    fi
    echo "$(basename "$f"): glibc ${newest:-none}, $(readelf -d "$f" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | tr '\n' ' ')"
done
# Without it the program would take a library of the same name from the computer.
[ -n "$server" ] || readelf -d "$1" | grep -qF '(RPATH)' || { echo "$(basename "$1") does not look for its own libraries first" >&2; bad=1; }
exit $bad
