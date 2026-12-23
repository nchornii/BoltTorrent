#!/bin/bash
# Builds and checks BoltTorrent for Linux on a Windows computer, in a WSL distribution of its own.
#
#   tools/linux/wsl.sh 'cargo test -p bolttorrent-core'   # send the sources of this worktree, run a command there
#   tools/linux/wsl.sh --root 'tools/linux/leak-test.sh'  # the same as root (network namespaces)
#   tools/linux/wsl.sh                                    # only send the sources
#   tools/linux/wsl.sh --setup                            # once: the packages and Rust of the distribution
#
# Run it from Git Bash. The distribution: wsl --install -d Ubuntu-24.04 --name bolttorrent-linux --no-launch
# (another name: BT_WSL). The sources go to ~/src/<name of the worktree>, a copy: never edit there. The build stays in
# ~/target/<name>. Cargo gets BT_JOBS threads (8): the computer is somebody's desktop.
#
# No window of it ever shows on the Windows desktop: WSLg's display is taken away, and a window is looked at in a
# desktop that draws into memory (tools/linux/desktop.sh).
set -euo pipefail
export MSYS_NO_PATHCONV=1

distro=${BT_WSL:-bolttorrent-linux}
root=$(cd "$(dirname "$0")/../.." && pwd -W)   # C:/…: git is a Windows program
name=$(basename "$root")
user=bolt
setup=
while [ $# -gt 0 ]; do
    case $1 in
        --root) user=root ;;
        --setup) setup=1 ;;
        --) shift; break ;;
        -*) echo "wsl.sh: unknown option $1" >&2; exit 2 ;;
        *) break ;;
    esac
    shift
done

# `-e`: without it wsl.exe hands the line to a shell first, which fills in every $ of it. wsl.exe warns about the Windows proxy on every start, in UTF-16.
inside() { wsl.exe -d "$distro" -u "$1" -e bash -c "$2" 2> >(tr -d '\0' | grep -v 'localhost proxy' >&2); }
seen=/mnt/$(sed -E 's|^([A-Za-z]):|\L\1|' <<< "$root")

if [ -n "$setup" ]; then
    inside root "bash '$seen/tools/linux/setup.sh'"
    exit
fi

# What git knows or would take, as it is in the folder now; what is gone here goes there too. Only files with another
# date or size than last time are sent, in one tar: reading the tree from inside WSL takes half a minute.
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
last=${LOCALAPPDATA//\\//}/Temp/bolttorrent-wsl-$name.list
(cd "$root" && git -c core.quotepath=off ls-files -co --exclude-standard |
    grep -vE '^(docs/(internal|screenshots)|dist|site)/' | tr '\n' '\0' |
    xargs -0 stat -c '%n|%s|%Y' 2>/dev/null | LC_ALL=C sort -u) > "$work/now" || true
[ "$(wc -l < "$work/now")" -gt 100 ] || { echo "wsl.sh: git ls-files failed" >&2; exit 1; }
[ -f "$last" ] || : > "$last"
# The copy there says which list it was made from: a lost or half-made one is sent whole.
[ "$(inside bolt "cat ~/src/$name/.sent 2>/dev/null" | tr -d '\r\n')" = "$(md5sum < "$last" | cut -c1-32)" ] || : > "$last"
LC_ALL=C comm -13 "$last" "$work/now" | cut -d'|' -f1 > "$work/send"
LC_ALL=C comm -13 <(cut -d'|' -f1 "$work/now" | LC_ALL=C sort) <(cut -d'|' -f1 "$last" | LC_ALL=C sort) > "$work/gone"
if [ -s "$work/send" ] || [ -s "$work/gone" ]; then
    cp "$work/gone" "$work/.gone"
    tar -C "$root" -cf - -T "$work/send" -C "$work" .gone |
        inside bolt "set -e; mkdir -p ~/src/$name ~/target; cd ~/src/$name; rm -f .sent
            tar -xf - --no-same-owner --no-same-permissions; tr '\n' '\0' < .gone | xargs -0r rm -f --; rm .gone
            find tools -name '*.sh' -exec chmod 755 {} +
            echo $(md5sum < "$work/now" | cut -c1-32) > .sent"
    cp "$work/now" "$last"
    echo "== sent $(wc -l < "$work/send") files, removed $(wc -l < "$work/gone")" >&2
fi

[ $# -gt 0 ] || exit 0
heavy=
case $* in *cargo*|*tests.sh*|*build-*) heavy=1 ;; esac
inside "$user" "unset DISPLAY WAYLAND_DISPLAY PULSE_SERVER
    . /home/bolt/.cargo/env
    export CARGO_TARGET_DIR=/home/bolt/target/$name CARGO_BUILD_JOBS=${BT_JOBS:-8} CARGO_TERM_COLOR=never
    cd /home/bolt/src/$name
    # Everything started here together gets at most 13 GB, the cache of files with it: WSL takes half of the
    # computer's memory otherwise and gives none of the cache back.
    sudo sh -c 'g=/sys/fs/cgroup/bolt; mkdir -p \$g; echo 9G > \$g/memory.high; echo 13G > \$g/memory.max; echo \$0 > \$g/cgroup.procs' \$\$
    # Two builds at a time, whoever starts them: the window's crate alone takes some 5 GB.
    if [ -n '$heavy' ]; then
        exec 8<>/home/bolt/.places/1 9<>/home/bolt/.places/2
        until flock -n 8 || flock -n 9; do sleep 1; done
    fi
    $*"
