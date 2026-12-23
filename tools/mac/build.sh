#!/bin/bash
# Builds BoltTorrent.app on a Mac, and with --dmg the disk image people download.
#
#   tools/mac/build.sh                 # dist/mac/BoltTorrent.app for this Mac's processor
#   tools/mac/build.sh --arch arm64    # Apple silicon, or --arch x86_64 for Intel
#   tools/mac/build.sh --universal     # for Apple silicon and Intel in one app
#   tools/mac/build.sh --dmg           # and dist/mac/bolttorrent-<version>-macos-<arch>.dmg
#   tools/mac/build.sh --dmg --lang ru # with Russian words in its window (tools/mac/dmg)
#   tools/mac/build.sh --pack          # and dist/mac/bolttorrent-update-macos-<arch>.tar.xz: what the app itself downloads to
#                                      # update (its two names stand in update/manifest.rs)
#   tools/mac/build.sh --no-build      # packs the program that is already built
#   tools/mac/build.sh --sign <name>   # a certificate of the keychain; "-" signs ad hoc
#   tools/mac/build.sh --local         # the profile local of Cargo.toml (tools\mac-deploy.ps1): faster to
#                                      # build again after a change; releases are built with release
#   tools/mac/build.sh --for-checks    # another app to macOS («BoltTorrent Update Test», no Dock icon, opens no links and
#                                      # files), so that a check never gets in the way of the real one
#
# BOLTTORRENT_BUILD_VERSION=99.0.0 in front of it makes the same code call itself that version (checks of updates).
#
# Needs Xcode 26 or later (the icon) and Rust. Without --sign it takes this Mac's own certificate
# if there is one (tools/mac/identity.sh makes it), else it signs ad hoc.
#
# macOS remembers what a person has allowed an app (folders, the local network) by the signature's «designated
# requirement». One made ad hoc would be the checksum of this very build, and macOS would ask for everything again after
# each update; so such a build says that it is known by its identifier. With a certificate codesign writes the identifier
# and the certificate, which no other program can claim.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
here=$root/tools/mac
out=$root/dist/mac
arch= dmg= pack= build=1 sign= lang=en profile=release name=BoltTorrent id=dev.bolttorrent.app
while [ $# -gt 0 ]; do
    case $1 in
        --universal|--arch)
            [ -z "$arch" ] || { echo "build.sh: choose --universal or one --arch" >&2; exit 2; }
            if [ "$1" = --universal ]; then
                arch=universal
            else
                case ${2:-} in
                    arm64|x86_64) arch=$2; shift ;;
                    *) echo "build.sh: --arch expects arm64 or x86_64" >&2; exit 2 ;;
                esac
            fi
            ;;
        --local) profile=local ;;
        --dmg) dmg=1 ;;
        --pack) pack=1 ;;
        --for-checks) name="BoltTorrent Update Test" id=dev.bolttorrent.updatetest ;;
        --no-build) build= ;;
        --sign) sign=$2; shift ;;
        --lang) lang=$2; shift ;;
        --out) out=$2; shift ;;
        *) echo "build.sh: what is $1?" >&2; exit 2 ;;
    esac
    shift
done

say() { echo "== $*"; }
[ "$(uname)" = Darwin ] || { echo "build.sh runs on a Mac" >&2; exit 1; }
command -v cargo >/dev/null || PATH=$HOME/.cargo/bin:$PATH
command -v cargo >/dev/null || { echo "Rust is not installed: https://rustup.rs" >&2; exit 1; }

# SMAppService («Open at login») is of macOS 13.
export MACOSX_DEPLOYMENT_TARGET=13.0
target=${CARGO_TARGET_DIR:-$root/target}
version=${BOLTTORRENT_BUILD_VERSION:-$(sed -n 's/^version *= *"\([^"]*\)".*/\1/p' "$root/crates/bolttorrent_desktop/Cargo.toml" | head -1)}
commit=$(cat "$root/.commit" 2>/dev/null || git -C "$root" rev-parse --short HEAD 2>/dev/null || true)

# ---- the program ---------------------------------------------------------------------------------
case $arch in
    arm64) triples=aarch64-apple-darwin ;;
    x86_64) triples=x86_64-apple-darwin ;;
    universal) triples="aarch64-apple-darwin x86_64-apple-darwin" ;;
    '') arch=$(uname -m); triples= ;;
esac
if [ -n "$build" ]; then
    say "bolttorrent $version ($arch, $profile)"
    cd "$root"
    if [ -n "$triples" ]; then
        for t in $triples; do
            if command -v rustup >/dev/null; then rustup target add "$t" >/dev/null 2>&1 || true; fi
            cargo build --locked --profile "$profile" --target "$t" -p bolttorrent-desktop
        done
    else
        cargo build --locked --profile "$profile" -p bolttorrent-desktop
    fi
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app=$work/$name.app
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
if [ "$arch" = universal ]; then
    set --
    for t in $triples; do set -- "$@" "$target/$t/$profile/bolttorrent"; done
    lipo -create "$@" -output "$app/Contents/MacOS/bolttorrent"
else
    program=$target/$profile/bolttorrent
    if [ -n "$triples" ]; then program=$target/$triples/$profile/bolttorrent; fi
    cp "$program" "$app/Contents/MacOS/bolttorrent"
    actual=$(lipo -archs "$app/Contents/MacOS/bolttorrent")
    if [ "$actual" != "$arch" ]; then
        echo "build.sh: expected $arch, got $actual" >&2
        exit 1
    fi
fi

# ---- the bundle ----------------------------------------------------------------------------------
say "$name.app"
# macOS wants numbers: the commit's date tells two builds of one version apart
number=$(date -u +%Y%m%d.%H%M)
sed -e "s/@VERSION@/$version/" -e "s/@BUILD@/$number/" -e "s/@COMMIT@/${commit:-unknown}/" \
    "$here/Info.plist" > "$app/Contents/Info.plist"
# The languages of languages/ beside the two of the code: macOS says its own parts of the app (the file
# panels, the lines it adds to the menus) in a language only when the app has it in this list.
for po in "$here"/../../languages/*.po; do
    [ -e "$po" ] || continue
    plutil -insert CFBundleLocalizations.0 -string "$(basename "$po" .po)" "$app/Contents/Info.plist"
done
printf 'APPL????' > "$app/Contents/PkgInfo"
for l in en ru; do
    mkdir -p "$app/Contents/Resources/$l.lproj"
    plutil -convert binary1 -o "$app/Contents/Resources/$l.lproj/InfoPlist.strings" "$here/$l.lproj/InfoPlist.strings"
done
cp "$root/LICENSE" "$root/NOTICE" "$root/THIRD-PARTY-NOTICES.md" \
    "$root/crates/bolttorrent_setup/assets/LICENSE-with-icons.txt" "$app/Contents/Resources/"
cp "$here/TorrentFile.icns" "$app/Contents/Resources/"  # the icon of .torrent files
# Assets.car for macOS 26 and later (light, dark, tinted), AppIcon.icns for those before
xcrun actool "$here/AppIcon.icon" --compile "$app/Contents/Resources" --app-icon AppIcon \
    --platform macosx --minimum-deployment-target "$MACOSX_DEPLOYMENT_TARGET" \
    --output-partial-info-plist "$work/icon.plist" --errors --warnings > "$work/actool.txt" \
    || { cat "$work/actool.txt" >&2; exit 1; }
[ -f "$app/Contents/Resources/AppIcon.icns" ] && [ -f "$app/Contents/Resources/Assets.car" ] \
    || { cat "$work/actool.txt" >&2; echo "actool made no icon (Xcode 26 or later is needed)" >&2; exit 1; }
if [ "$name" != BoltTorrent ]; then
    plist=$app/Contents/Info.plist
    plutil -replace CFBundleIdentifier -string "$id" "$plist"
    for k in CFBundleName CFBundleDisplayName; do plutil -replace $k -string "$name" "$plist"; done
    for k in CFBundleURLTypes CFBundleDocumentTypes UTImportedTypeDeclarations; do plutil -remove $k "$plist"; done
    plutil -insert LSUIElement -bool true "$plist"
fi
plutil -lint -s "$app/Contents/Info.plist"

# ---- the signature -------------------------------------------------------------------------------
set -- --force
own=$HOME/.bolttorrent-sign/identity
if [ -z "$sign" ] && [ -f "$own" ]; then
    sign=$(cat "$own")
    keychain=$HOME/Library/Keychains/bolttorrent-sign.keychain-db
    security unlock-keychain -p "$(cat "$HOME/.bolttorrent-sign/password")" "$keychain"
    set -- "$@" --keychain "$keychain"
fi
sign=${sign:--}
case $sign in
    -) set -- "$@" -r="designated => identifier \"$id\"" ;;
    "Developer ID"*) set -- "$@" --options runtime --timestamp --entitlements "$here/BoltTorrent.entitlements" ;;
esac
say "signing ($([ "$sign" = - ] && echo "ad hoc" || echo "certificate $sign"))"
codesign "$@" --sign "$sign" "$app"
codesign --verify --strict --deep "$app"

mkdir -p "$out"
rm -rf "$out/$name.app"
ditto "$app" "$out/$name.app"
say "$out/$name.app  $(du -sh "$out/$name.app" | cut -f1)"

# ---- what the app downloads to update itself ------------------------------------------------------
if [ -n "$pack" ]; then
    file=$out/bolttorrent-update-macos-$arch.tar.xz
    # The signature stands in the program and in _CodeSignature: no extended attributes are needed.
    COPYFILE_DISABLE=1 tar --no-xattrs --no-mac-metadata -C "$work" -cJf "$file" "$name.app"
    mkdir "$work/back"
    tar -xf "$file" -C "$work/back"
    codesign --verify --strict --deep "$work/back/$name.app"
    say "$file  $(du -h "$file" | cut -f1)"
fi

# ---- the disk image ------------------------------------------------------------------------------
if [ -n "$dmg" ]; then
    image=$out/bolttorrent-$version-macos-$arch.dmg
    tools=$target/dmg-tools
    # A cache of target/ (GitHub's) keeps the links of this folder and loses its files: python is there,
    # but it is the system's, which takes no packages. Such a folder is made anew.
    "$tools/bin/python" -c 'import sys; sys.exit(sys.prefix == sys.base_prefix)' 2>/dev/null \
        || { rm -rf "$tools"; python3 -m venv "$tools"; }
    "$tools/bin/python" -m pip install --quiet --disable-pip-version-check --only-binary :all: --require-hashes \
        -r "$here/dmg/requirements.txt"
    "$tools/bin/python" "$here/dmg/make.py" "$app" "$image" --lang "$lang"
    if [ "$sign" != - ]; then codesign "$@" --sign "$sign" "$image" 2>/dev/null || true; fi
    hdiutil verify -quiet "$image"
    # the file gets the volume's icon too (only here: a download does not carry it)
    osascript -l JavaScript -e 'function run(a) { ObjC.import("AppKit"); $.NSWorkspace.sharedWorkspace.setIconForFileOptions(
        $.NSImage.alloc.initWithContentsOfFile(a[0]), a[1], 0) }' "$here/dmg/volume.png" "$image" >/dev/null 2>&1 || true
    say "$image  $(du -h "$image" | cut -f1)"
fi
