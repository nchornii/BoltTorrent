#!/bin/bash
# Starts the packages of dist/linux where people will: in containers of other distributions, with no network. In each the
# program has to say its --help, open its window and draw it, on a desktop that only draws into memory.
#
#   tools/linux/check-packages.sh                                  # this computer and every distribution below
#   tools/linux/check-packages.sh debian-12                        # only that one
#   tools/linux/check-packages.sh --dir <packages> --out <dir>     # what is looked at; where the pictures go
#
# The AppImage and the archive are tried everywhere, the .deb and .rpm where they belong. That an AppImage mounts itself is
# tried on this computer: a container would need the right to mount. Needs podman or docker, Xvfb, xwininfo and fuse3.
#
# What runs in the containers is somebody else's: it may read the packages and has no way to change them (each container
# tries, and one that manages stops the check). A release checks a copy, in a job that nothing is taken from.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
dir=$root/dist/linux out=
where=()
while [ $# -gt 0 ]; do
    case $1 in
        --dir) dir=$2; shift ;;
        --out) out=$2; shift ;;
        -h | --help) sed -n '2,9p' "$0"; exit 0 ;;
        -*) echo "check-packages.sh: unknown option $1" >&2; exit 2 ;;
        *) where+=("$1") ;;
    esac
    shift
done
dir=$(cd "$dir" && pwd)
out=${out:-$dir/check}
mkdir -p "$out"; out=$(cd "$out" && pwd)
# The oldest that are still in use, and the newest of two others. AlmaLinux 9 is RHEL 9. By digest: a tag can be moved. The
# packages in them come signed, by the distributions' own means. A newer image, now and then and when a mirror no longer has
# what an old one asks for: podman pull docker.io/library/fedora:45; podman image inspect --format '{{.RepoDigests}}' fedora:45
declare -A images=(
    [ubuntu-22.04]=ubuntu@sha256:f8094bc50f643efc04935a4bc01e4050c7e117cfaefc6653c8215aa876f7762f
    [debian-12]=debian@sha256:b67460dbc208490b4a9bc304fbf64bdbba683ac535343686e2fe5639eeffd9e6
    [almalinux-9]=almalinux@sha256:02df05719ef287ebd0df0a1eedb9172a00bd70703aed7b25660e426b8e0d6047
    [fedora-45]=fedora@sha256:a7d72ba2745b100a3351087472e5ee7b2450af7cf331e7673007e3817612839c
    [archlinux-base]=archlinux@sha256:ff915a70e9b20e35d4bd0b596df4d5955ad252c3df03b9fcc8f71890ea5ae334
)
if [ ${#where[@]} -eq 0 ]; then
    where=(here ubuntu-22.04 debian-12 almalinux-9 fedora-45)
    # Arch has no image for ARM.
    [ "$(uname -m)" != x86_64 ] || where+=(archlinux-base)
fi
# Without AppArmor's own rules for containers: together with no-new-privileges they let nothing in there end a program it
# started itself (Ubuntu 24.04, GitHub's computers), and what keeps the packages safe does not rest on them.
own=(--security-opt apparmor=unconfined)
if command -v podman >/dev/null; then
    engine=(sudo podman) own+=(--cgroups=disabled --security-opt label=disable)
elif command -v docker >/dev/null; then
    engine=(docker)
else
    echo "check-packages.sh needs podman or docker" >&2; exit 1
fi

# The containers write their pictures as another user.
chmod 777 "$out"
sums=$(cd "$dir" && sha256sum bolttorrent-linux-*)
untouched() { (cd "$dir" && sha256sum --status -c <<< "$sums") || { echo "THE PACKAGES HAVE CHANGED WHILE THEY WERE CHECKED: $1" >&2; exit 1; }; }

# A container that never answers is a failure, not two hours of waiting: within <seconds> <its name> run …
within() {
    local seconds=$1 called=$2 s=0
    shift 2
    # behind sudo: a signal that comes from outside of it is not always passed on
    "${engine[@]::${#engine[@]}-1}" timeout -k 20 "$seconds" "${engine[-1]}" run --name "$called" "$@" || s=$?
    [ "$s" != 124 ] && [ "$s" != 137 ] || { echo "   FAIL  no answer in $seconds seconds"; "${engine[@]}" rm -f "$called" >/dev/null 2>&1 || true; }
    return "$s"
}

failed=()
for name in "${where[@]}"; do
    echo "== $name"
    if [ "$name" = here ]; then
        PACKAGES=$dir bash "$root/tools/linux/pack/check-inside.sh" appimage "$out/here-appimage" || failed+=("here appimage")
        continue
    fi
    [ -n "${images[$name]-}" ] || { echo "check-packages.sh does not know $name: ${!images[*]}" >&2; exit 2; }
    image=docker.io/library/${images[$name]}
    # What a desktop has, both ways to draw among it, and one that draws into memory with a processor for a graphics card.
    # Kept for the next time. BoltTorrent takes the way a person would get: in the two oldest the Vulkan for computers without a
    # graphics card leaves a window black on X11, and it has to see that by itself (sys/linux/start.rs). Debian has no font at all.
    # AlmaLinux has no such Vulkan for ARM: OpenGL has to do there.
    vulkan=mesa-vulkan-drivers; [ "$name $(uname -m)" != "almalinux-9 aarch64" ] || vulkan=
    case $name in
        ubuntu* | debian*) font=fonts-dejavu-core; [ "$name" != debian-12 ] || font=
            get='apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends xvfb x11-utils '"$font"' libegl1 libgl1-mesa-dri libvulkan1 mesa-vulkan-drivers desktop-file-utils shared-mime-info hicolor-icon-theme >/dev/null' ;;
        almalinux* | fedora*) get='dnf -y -q install --setopt=install_weak_deps=False xorg-x11-server-Xvfb /usr/bin/xwininfo mesa-libEGL mesa-dri-drivers vulkan-loader '"$vulkan"' dejavu-sans-fonts desktop-file-utils shared-mime-info hicolor-icon-theme findutils >/dev/null' ;;
        archlinux*) get='pacman -Sy --noconfirm --needed archlinux-keyring && pacman -Su --noconfirm --needed xorg-server-xvfb xorg-xwininfo mesa vulkan-icd-loader vulkan-swrast ttf-dejavu desktop-file-utils shared-mime-info hicolor-icon-theme >/dev/null' ;;
    esac
    # Named after what it is made of, and with the package in it after this run: two checks at a time do not get each other's.
    recipe=$(printf 'FROM %s\nRUN %s' "$image" "$get")
    base=bolttorrent-check:$name-$(sha256sum <<< "$recipe" | cut -c1-10) box=bolttorrent-check-$$
    "${engine[@]}" image inspect "$base" >/dev/null 2>&1 || "${engine[@]}" build -q -t "$base" - <<< "$recipe" >/dev/null
    # The package's own dependencies come from the network, before the start without one.
    case $name in
        ubuntu* | debian*) file=$(find "$dir" -maxdepth 1 -name '*.deb') install='apt-get update -qq && apt-get install -y -qq --no-install-recommends /p/*.deb' ;;
        fedora* | almalinux*) file=$(find "$dir" -maxdepth 1 -name '*.rpm') install='dnf -y -q install --setopt=install_weak_deps=False /p/*.rpm' ;;
        *) file= install= ;;
    esac
    kinds=(unpacked tar)
    if [ -n "$file" ]; then
        kinds+=(package)
        if within 600 "$box" "${own[@]}" --security-opt no-new-privileges -v "$dir:/p:ro" "$base" sh -c "$install" > "$out/$name-install.txt" 2>&1; then
            "${engine[@]}" commit -q "$box" "$box" >/dev/null
        else
            echo "   FAIL  the package does not install:"; tail -5 "$out/$name-install.txt" | sed 's/^/         /'
            failed+=("$name package"); kinds=(unpacked tar)
        fi
        "${engine[@]}" rm -f "$box" >/dev/null
        untouched "$name, installing"
    fi
    for kind in "${kinds[@]}"; do
        tag=$base; [ "$kind" != package ] || tag=$box
        # "unpacked" is the AppImage where it may not mount itself.
        if within 300 "$box-in" --rm "${own[@]}" --cap-drop=all --security-opt no-new-privileges --network=none -v "$dir:/p:ro" -v "$root/tools/linux/pack:/t:ro" -v "$out:/out" \
            "$tag" bash /t/check-inside.sh "$kind" "/out/$name-$kind"; then :; else failed+=("$name $kind"); fi
        untouched "$name, $kind"
    done
    [[ " ${kinds[*]} " != *" package "* ]] || "${engine[@]}" rmi -f "$box" >/dev/null
done
echo
[ ${#failed[@]} -eq 0 ] || { printf 'FAILED: %s\n' "${failed[@]}"; echo "what they said: $out"; exit 1; }
echo "All start. The pictures: $out"
