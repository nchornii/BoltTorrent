#!/bin/bash
# The image of the server for Docker (docker/Dockerfile), made of the server's archives.
#
#   tools/linux/build-image.sh                          # for this processor, of dist/linux, as localhost/bolttorrent:local
#   tools/linux/build-image.sh --dir <archives> --tag <name:tag>
#   tools/linux/build-image.sh --layout <folder>        # only the folder docker/Dockerfile is built with, for every
#                                                       # processor whose archive is there (.github/workflows/image.yml)
#
# The archives come from tools/linux/build-packages.sh --only server. Needs podman or docker, but not for --layout.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
dir=$root/dist/linux tag=localhost/bolttorrent:local layout=
while [ $# -gt 0 ]; do
    case $1 in
        --dir) dir=$2; shift ;;
        --tag) tag=$2; shift ;;
        --layout) layout=$2; shift ;;
        -h | --help) sed -n '2,10p' "$0"; exit 0 ;;
        *) echo "build-image.sh: unknown option $1" >&2; exit 2 ;;
    esac
    shift
done
case $(uname -m) in x86_64) here=amd64 ;; aarch64) here=arm64 ;; *) here= ;; esac

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
to=${layout:-$work/image}
mkdir -p "$to"
to=$(cd "$to" && pwd)
found=
for pair in x86_64:amd64 arm64:arm64; do
    file=$dir/bolttorrent-server-linux-${pair%:*}.tar.gz arch=${pair#*:}
    [ -f "$file" ] || continue
    [ -n "$layout" ] || [ "$arch" = "$here" ] || continue
    rm -rf "$work/in" "$work/tree"
    mkdir -p "$work/in" "$work/tree"/{config,downloads}
    tar -C "$work/in" --strip-components=1 -xzf "$file"
    install -Dm755 -t "$work/tree/usr/bin" "$work/in/bolttorrent-server"
    install -Dm644 -t "$work/tree/usr/share/doc/bolttorrent" "$work/in"/{LICENSE,NOTICE,THIRD-PARTY-NOTICES.md}
    # Any user may write the two folders: a new volume takes their rights over.
    chmod -R u=rwX,go=rX "$work/tree"
    chmod 777 "$work/tree/config" "$work/tree/downloads"
    # The folders above them are the base's own: they are not named, or they would get our rights.
    (cd "$work/tree" && find config downloads usr/bin/bolttorrent-server usr/share/doc/bolttorrent -print0 | LC_ALL=C sort -z |
        tar --null --no-recursion -T - --mtime="@$(stat -c %Y "$work/in/bolttorrent-server")" --owner=0 --group=0 --numeric-owner -cf "$to/root-$arch.tar")
    found="$found $arch"
done
[ -n "$found" ] || { echo "build-image.sh: no bolttorrent-server-linux-….tar.gz for this in $dir" >&2; exit 1; }
cp "$root/docker/Dockerfile" "$to/Dockerfile"
echo "== the image's folder:$found"
[ -z "$layout" ] || exit 0

version=$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' "$root/crates/bolttorrent_services/Cargo.toml" | head -1)
if command -v podman >/dev/null; then
    engine=(podman); [ "$(id -u)" = 0 ] || engine=(sudo podman)
    # Its own format has no place for a health check.
    format=(--format docker)
elif command -v docker >/dev/null; then
    engine=(docker) format=()
else
    echo "build-image.sh: needs podman or docker" >&2; exit 1
fi
# Named, or a base of the other processor that was fetched last is taken for this one.
"${engine[@]}" build -q "${format[@]}" --platform "linux/$here" --build-arg TARGETARCH="$here" --build-arg VERSION="$version" -t "$tag" "$to"
echo "== $tag  $("${engine[@]}" image inspect "$tag" --format '{{.Size}}' | awk '{ printf "%.1f MB", $1 / 1e6 }')"
