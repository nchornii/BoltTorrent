#!/bin/bash
# BoltTorrent for Linux as people get it: an AppImage, an archive with install.sh, a .deb and an .rpm, and the server without
# a window as an archive of its own, in dist/linux. The image for Docker is made of that one (build-image.sh).
#
#   tools/linux/build-packages.sh                       # for this computer's processor (x86-64 or 64-bit ARM)
#   tools/linux/build-packages.sh --local               # quicker to build, larger, for a look (the profile "local")
#   tools/linux/build-packages.sh --no-build            # packs what was compiled last
#   tools/linux/build-packages.sh --only appimage,deb   # some of them: appimage, tar, deb, rpm, server
#   tools/linux/build-packages.sh --out <dir>
#   tools/linux/build-packages.sh --for-checks <key>    # tools/linux/update-test.sh: trusts this public key too, and
#                                                       # BOLTTORRENT_BUILD_VERSION is its version. Never for people
#
# It compiles in a container of an old distribution (pack/base.Containerfile, with podman or docker), so that the
# program starts on others as well, and stops if it asks for more than they have (pack/needs.sh). What comes from
# the network is pinned by checksum. Needs: podman or docker, mksquashfs with zstd, desktop-file-validate, appstreamcli,
# dpkg-deb, rpmbuild (Ubuntu: podman squashfs-tools desktop-file-utils appstream rpm).
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
pack=$root/tools/linux/pack
out=$root/dist/linux
build=1 profile=release only=appimage,tar,deb,rpm,server key=
while [ $# -gt 0 ]; do
    case $1 in
        --local) profile=local ;;
        --no-build) build= ;;
        --only) only=$2; shift ;;
        --out) out=$2; shift ;;
        --for-checks) key=$2; shift ;;
        -h | --help) sed -n '2,19p' "$0"; exit 0 ;;
        *) echo "build-packages.sh: unknown option $1" >&2; exit 2 ;;
    esac
    shift
done
say() { echo "== $*"; }
stop() { echo "build-packages.sh: $*" >&2; exit 1; }
wants() { [[ ,$only, == *,$1,* ]]; }

parts=; for one in appimage tar deb rpm; do ! wants $one || parts=window; done
! wants server || parts="$parts server"

# The AppImage's first part: it mounts the rest and starts it. This one is static and brings its own FUSE, so the
# computer needs no libfuse2. https://github.com/AppImage/type2-runtime/releases/tag/20251108
runtime_tag=20251108
case $(uname -m) in
    x86_64) arch=x86_64 deb_arch=amd64 rpm_arch=x86_64
        runtime=runtime-x86_64 runtime_sum=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d ;;
    aarch64) arch=arm64 deb_arch=arm64 rpm_arch=aarch64
        runtime=runtime-aarch64 runtime_sum=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444 ;;
    *) stop "no packages for $(uname -m)" ;;
esac

version=$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' "$root/crates/bolttorrent_desktop/Cargo.toml" | head -1)
[ -z "$key" ] || version=${BOLTTORRENT_BUILD_VERSION:-$version}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || stop "$version is no version"
# The oldest glibc the update file promises: one number for both.
glibc=$(sed -n 's/.*LINUX_GLIBC: &str = "\([0-9.]*\)";.*/\1/p' "$root/crates/bolttorrent_services/src/update/manifest.rs")
# The packages carry the time of the last commit, not of the build: the same sources give the same files.
stamp=$(git -C "$root" log -1 --format=%ct 2>/dev/null || stat -c %Y "$root/Cargo.lock")
export SOURCE_DATE_EPOCH=$stamp

# Its own folder beside cargo's: another compiler, other libraries.
target=${CARGO_TARGET_DIR:-$root/target}/linux-packages
stage=$target/stage
mkdir -p "$target" "$out"

# ---- compile ---------------------------------------------------------------------------------------
if [ -n "$build" ]; then
    options=(--rm --network=host -v "$root:/src:ro" -w /src)
    if command -v podman >/dev/null; then
        # Without the tools for other users' numbers podman works only as root.
        if command -v newuidmap >/dev/null; then
            engine=(podman) options+=(--userns=keep-id)
        else
            engine=(sudo podman)
        fi
        # Stays among the processes of whoever started it, within their limits for memory.
        options+=(--cgroups=disabled --security-opt label=disable)
    elif command -v docker >/dev/null; then
        engine=(docker)
    else
        stop "needs podman or docker"
    fi
    image=bolttorrent-base:$(sha256sum "$pack/base.Containerfile" | cut -c1-12)
    if ! "${engine[@]}" image inspect "$image" >/dev/null 2>&1; then
        say "the old distribution it is compiled in"
        "${engine[@]}" build -q -t "$image" -f "$pack/base.Containerfile" "$pack"
    fi
    say "BoltTorrent $version for $arch, $profile"
    registry=${CARGO_HOME:-$HOME/.cargo}/registry
    mkdir -p "$registry"
    [ -z "$key" ] || options+=(-e "BOLTTORRENT_BUILD_CHECK_KEY=$key" -e "BOLTTORRENT_BUILD_VERSION=$version")
    "${engine[@]}" run "${options[@]}" --user "$(id -u):$(id -g)" \
        -v "$registry:/cargo/registry" -v "$target:/target" \
        -e HOME=/tmp -e CARGO_HOME=/cargo -e CARGO_TARGET_DIR=/target -e PROFILE="$profile" -e PARTS="$parts" \
        -e CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-$(nproc)}" -e CARGO_TERM_COLOR="${CARGO_TERM_COLOR:-auto}" -e CARGO_INCREMENTAL=0 \
        "$image" tools/linux/pack/build.sh
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
made() { say "$1  $(du -h --apparent-size "$1" | cut -f1)"; }

# ---- the server without a window ------------------------------------------------------------------------
if wants server; then
    [ -x "$stage/bolttorrent-server" ] || stop "the server is not compiled yet ($stage)"
    "$pack/needs.sh" --server "$glibc" "$stage/bolttorrent-server"
    dir=$work/server/bolttorrent-server-$version
    install -Dm755 -t "$dir" "$stage/bolttorrent-server"
    install -Dm644 -t "$dir" "$pack/bolttorrent-server.service" "$root/docs/SERVER.md" "$root"/{LICENSE,NOTICE,THIRD-PARTY-NOTICES.md}
    to=$out/bolttorrent-server-linux-$arch.tar.gz
    tar -C "$work/server" --sort=name --mtime="@$stamp" --owner=0 --group=0 --numeric-owner -cf - "bolttorrent-server-$version" | gzip -n9 > "$to"
    made "$to"
fi
[[ $parts == *window* ]] || exit 0

# ---- what every package of the window holds ---------------------------------------------------------------
[ -x "$stage/bolttorrent" ] || stop "nothing is compiled yet ($stage)"
# The program itself says whether it was built for a check (bolttorrent_services::update::FOR_CHECKS): what lies there may be of
# another run. The words are looked for in both cases, so that they cannot be renamed on one side only.
if grep -qaF 'This BoltTorrent was built for a check' "$stage/bolttorrent"; then
    [ -n "$key" ] || stop "what is compiled trusts a key made for a check (update-test.sh leaves it so). Build it again, without --no-build"
elif [ -n "$key" ]; then
    stop "what is compiled is not a build for checks"
fi
"$pack/needs.sh" "$glibc" "$stage/bolttorrent" "$stage"/lib/*
desktop-file-validate "$pack/bolttorrent.desktop"
day=$(sed -n "s/^## ${version//./\\.} — \([0-9-]*\)$/\1/p" "$root/CHANGELOG.md" | head -1)
sed "s/@VERSION@/$version/; s/@DATE@/${day:-$(date -u -d "@$stamp" +%F)}/" "$pack/metainfo.xml" > "$work/metainfo.xml"
sed -i "s/@VERSION@/$version/" "$work/metainfo.xml"
appstreamcli validate --no-net "$work/metainfo.xml"

# tree <folder> <kind> [libraries]: bin, lib and share, as they stand in /usr. The kind tells BoltTorrent what to say of
# a new version (bolttorrent_services::update::linux).
tree() {
    local to=$1 kind=$2 size
    install -Dm755 "$stage/bolttorrent" "$to/bin/bolttorrent"
    if [ -n "${3-}" ]; then
        install -Dm755 -t "$to/lib/bolttorrent" "$stage"/lib/*
        install -Dm644 -t "$to/share/doc/bolttorrent" "$stage"/licenses/*
    fi
    install -Dm644 "$pack/bolttorrent.desktop" "$to/share/applications/bolttorrent.desktop"
    install -Dm644 "$pack/bolttorrent.xml" "$to/share/mime/packages/bolttorrent.xml"
    install -Dm644 "$work/metainfo.xml" "$to/share/metainfo/io.github.piwqust.BoltTorrent.metainfo.xml"
    install -Dm644 "$pack/icons/bolttorrent.svg" "$to/share/icons/hicolor/scalable/apps/bolttorrent.svg"
    for size in 16 24 32 48 64 128 256; do
        install -Dm644 "$pack/icons/$size/bolttorrent.png" "$to/share/icons/hicolor/${size}x$size/apps/bolttorrent.png"
        install -Dm644 "$pack/icons/$size/bolttorrent-file.png" "$to/share/icons/hicolor/${size}x$size/mimetypes/bolttorrent-file.png"
    done
    install -Dm644 -t "$to/share/doc/bolttorrent" "$root"/{LICENSE,NOTICE,THIRD-PARTY-NOTICES.md} \
        "$root/crates/bolttorrent_setup/assets/LICENSE-with-icons.txt"
    echo "$kind" > "$work/kind"
    install -Dm644 "$work/kind" "$to/lib/bolttorrent/package"
}

# ---- the AppImage ---------------------------------------------------------------------------------------
if wants appimage; then
    file=$target/$runtime-$runtime_tag
    if ! echo "$runtime_sum  $file" | sha256sum -c --status 2>/dev/null; then
        curl -fsSL --retry 5 --retry-all-errors -o "$file" "https://github.com/AppImage/type2-runtime/releases/download/$runtime_tag/$runtime"
        echo "$runtime_sum  $file" | sha256sum -c --quiet || { rm -f "$file"; stop "the AppImage's runtime is not the one that was looked at"; }
    fi
    dir=$work/AppDir
    tree "$dir/usr" appimage with-libraries
    # No script of ours in between: the program itself is what starts.
    ln -s usr/bin/bolttorrent "$dir/AppRun"
    cp "$pack/bolttorrent.desktop" "$dir/"
    echo "X-AppImage-Version=$version" >> "$dir/bolttorrent.desktop"
    cp "$pack/icons/256/bolttorrent.png" "$dir/bolttorrent.png"
    ln -s bolttorrent.png "$dir/.DirIcon"
    # The time comes from SOURCE_DATE_EPOCH.
    mksquashfs "$dir" "$work/image.squashfs" -root-owned -noappend -no-progress -quiet -comp zstd -Xcompression-level 22 -b 1M
    to=$out/bolttorrent-linux-$arch.AppImage
    cat "$file" "$work/image.squashfs" > "$to.new"
    chmod 755 "$to.new"
    mv "$to.new" "$to"
    made "$to"
fi

# ---- the archive -------------------------------------------------------------------------------------------
if wants tar; then
    dir=$work/tar/bolttorrent-$version
    tree "$dir" tar with-libraries
    install -m755 "$pack/install.sh" "$dir/install.sh"
    to=$out/bolttorrent-linux-$arch.tar.gz
    tar -C "$work/tar" --sort=name --mtime="@$stamp" --owner=0 --group=0 --numeric-owner -cf - "bolttorrent-$version" | gzip -n9 > "$to"
    made "$to"
fi

# ---- for package managers ------------------------------------------------------------------------------------
# These take the three libraries from the distribution, which everyone has. Menus, icons and the kinds of files are brought
# up to date by the distribution itself, so neither runs a script of ours.
if wants deb; then
    dir=$work/deb
    tree "$dir/usr" deb
    mv "$dir/usr/share/doc/bolttorrent/LICENSE" "$dir/usr/share/doc/bolttorrent/copyright"
    mkdir "$dir/DEBIAN"
    cat > "$dir/DEBIAN/control" <<C
Package: bolttorrent
Version: $version
Architecture: $deb_arch
Maintainer: BoltTorrent <noreply@github.com>
Installed-Size: $(du -sk "$dir/usr" | cut -f1)
Depends: libc6 (>= $glibc), libgcc-s1 | libgcc1, libxcb1, libxcb-xkb1, libxkbcommon0, libxkbcommon-x11-0
Recommends: libvulkan1, mesa-vulkan-drivers | vulkan-icd, libwayland-client0, xdg-utils, hicolor-icon-theme, shared-mime-info
Section: net
Priority: optional
Homepage: https://github.com/Piwqust/BoltTorrent
Description: Download and seed torrents
 A fast BitTorrent client in a window of its own: .torrent files, magnet links,
 search over many sites, RSS, limits and schedules, and seeding through a VPN
 adapter and nothing past it.
C
    chmod -R u=rwX,go=rX "$dir"
    to=$out/bolttorrent-linux-$arch.deb
    dpkg-deb --root-owner-group -Zxz -z9 -b "$dir" "$to" >/dev/null
    made "$to"
fi

if wants rpm; then
    dir=$work/rpm
    tree "$dir/files/usr" rpm
    cat > "$work/bolttorrent.spec" <<C
Name: bolttorrent
Version: $version
Release: 1
Summary: Download and seed torrents
License: GPL-3.0-or-later
URL: https://github.com/Piwqust/BoltTorrent
Requires: hicolor-icon-theme
Recommends: vulkan-loader, mesa-vulkan-drivers, xdg-utils, shared-mime-info
%description
A fast BitTorrent client in a window of its own: .torrent files, magnet links,
search over many sites, RSS, limits and schedules, and seeding through a VPN
adapter and nothing past it.
%install
cp -a "$dir/files/." "%{buildroot}/"
%files
/usr/bin/bolttorrent
/usr/share/applications/bolttorrent.desktop
/usr/lib/bolttorrent
/usr/share/icons/hicolor/*/*/bolttorrent*
/usr/share/metainfo/io.github.piwqust.BoltTorrent.metainfo.xml
/usr/share/mime/packages/bolttorrent.xml
%doc /usr/share/doc/bolttorrent
C
    rpmbuild -bb --quiet --target "$rpm_arch" --define "_topdir $dir/top" --define "debug_package %{nil}" \
        --define "_build_id_links none" --define "__strip /bin/true" --define "_binary_payload w9.xzdio" \
        --define "_buildhost localhost" --define "use_source_date_epoch_as_buildtime 1" \
        --define "clamp_mtime_to_source_date_epoch 1" "$work/bolttorrent.spec"
    to=$out/bolttorrent-linux-$arch.rpm
    mv "$dir/top/RPMS/$rpm_arch/"*.rpm "$to"
    made "$to"
fi
