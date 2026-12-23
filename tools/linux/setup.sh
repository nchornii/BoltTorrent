#!/bin/bash
# What tools/linux/wsl.sh needs in its distribution, once: systemd, the user bolt, the libraries, a desktop that draws
# into memory, WireGuard for the leak test, Rust. Run as root by tools/linux/wsl.sh --setup.
set -eu
export DEBIAN_FRONTEND=noninteractive
cat > /etc/wsl.conf <<'E'
[boot]
systemd=true
[user]
default=bolt
[interop]
appendWindowsPath=false
[network]
hostname=bolt-linux
E
id bolt >/dev/null 2>&1 || useradd -m -s /bin/bash bolt
echo 'bolt ALL=(ALL) NOPASSWD:ALL' > /etc/sudoers.d/bolt
apt-get update -qq
apt-get install -y -qq --no-install-recommends \
  build-essential pkg-config cmake clang lld mold nasm git curl ca-certificates rsync file unzip xz-utils zstd python3 jq \
  libssl-dev libfontconfig1-dev libfreetype-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libxcb1-dev libxcb-shape0-dev libxcb-xfixes0-dev libx11-xcb-dev libvulkan-dev libasound2-dev libdbus-1-dev \
  mesa-vulkan-drivers vulkan-tools sway swaybg labwc wlr-randr wlrctl xvfb openbox grim wtype xdotool wl-clipboard x11-utils imagemagick \
  dbus-user-session dbus-x11 dunst libnotify-bin xdg-utils xdg-desktop-portal shared-mime-info desktop-file-utils appstream \
  wireguard-tools iproute2 iputils-ping tcpdump nftables dnsmasq-base dnsutils network-manager systemd-resolved \
  fonts-dejavu-core fonts-noto-cjk squashfs-tools patchelf podman strace gdb procps bsdmainutils >/tmp/apt.log 2>&1 || { tail -20 /tmp/apt.log; exit 1; }
systemctl disable NetworkManager >/dev/null 2>&1 || true
su - bolt -c 'curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal -c clippy --default-toolchain 1.100.0' 2>&1 | tail -3
# Without the debug data of other people's crates a build folder is a third of the size.
cat > /home/bolt/.cargo/config.toml <<'E'
[profile.dev]
debug = "line-tables-only"
[profile.dev.package."*"]
debug = false
E
chown bolt:bolt /home/bolt/.cargo/config.toml
su - bolt -c '. ~/.cargo/env; rustc --version; cargo --version; mkdir -p ~/.places; touch ~/.places/1 ~/.places/2; chmod 666 ~/.places/*'
echo "== ready"
