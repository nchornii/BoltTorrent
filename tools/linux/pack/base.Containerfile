# Where the packages for Linux are compiled: AlmaLinux 8. Its glibc is 2.28 (2018), and a program made with it starts on
# everything newer: Ubuntu 20.04, Debian 10, RHEL 8, and all that came after. It gets security updates until 2029.
#
# The image and rustup are pinned by checksum. A newer image: `podman pull almalinux:8`, `podman image inspect … .Digest`.
FROM docker.io/library/almalinux:8@sha256:768bedc30fe0a536adb0a65d2eddb7caad364e514fbddd0ae9e026975f590342

RUN dnf -y -q install --setopt=install_weak_deps=False --enablerepo=powertools \
        gcc gcc-c++ make cmake perl pkgconf-pkg-config findutils diffutils binutils xz tar gzip \
        libxkbcommon-devel libxkbcommon-x11-devel libxcb-devel wayland-devel fontconfig-devel freetype-devel \
        meson ninja-build bison xkeyboard-config \
    && dnf clean all

# A download that breaks off is tried again; this old curl does it only for some errors.
RUN printf '#!/bin/sh\nfor i in 1 2 3 4 5; do curl -fsSL -o "$1" "$2" && exit 0; sleep 5; done; exit 1\n' > /usr/local/bin/fetch \
    && chmod 755 /usr/local/bin/fetch

# The library for the keyboard that travels with the program. The distribution's own, 0.9.1 of 2019, does not know the names of
# newer keys. On a new system it skips the lines of the table of dead keys that have them (five in 2026, for the Arabic hamza),
# and gives the whole table up after ten.
ARG XKBCOMMON=1.9.2
RUN set -eu; cd /tmp; \
    fetch xkb.tar.gz "https://github.com/xkbcommon/libxkbcommon/archive/refs/tags/xkbcommon-$XKBCOMMON.tar.gz"; \
    echo "8d68a8b45796f34f7cace357b9f89b8c92b158557274fef5889b03648b55fe59  xkb.tar.gz" | sha256sum -c -; \
    mkdir xkb; tar -C xkb --strip-components=1 -xzf xkb.tar.gz; \
    meson setup xkb/build xkb --prefix=/opt/xkbcommon --libdir=lib --buildtype=release \
        -Denable-docs=false -Denable-wayland=false -Denable-xkbregistry=false -Denable-tools=false \
        -Dxkb-config-root=/usr/share/X11/xkb -Dx-locale-root=/usr/share/X11/locale; \
    ninja -C xkb/build install; \
    cp xkb/LICENSE /opt/xkbcommon/; rm -r xkb xkb.tar.gz

ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:/usr/local/bin:/usr/bin:/bin
ARG RUSTUP=1.29.4
ARG RUST=1.100.0
RUN set -eu; arch=$(uname -m); \
    case $arch in \
        x86_64)  sum=dd881cd289f588cae10e098b675fe77e2dc66cba7246a2ef2381f33a0f363c13 ;; \
        aarch64) sum=62688ed6e38d7331725d3d7d6029811188350be85d74f07f6edf22929a8a9125 ;; \
        *) echo "no rustup for $arch" >&2; exit 1 ;; \
    esac; \
    fetch /tmp/rustup-init "https://static.rust-lang.org/rustup/archive/$RUSTUP/$arch-unknown-linux-gnu/rustup-init"; \
    echo "$sum  /tmp/rustup-init" | sha256sum -c -; \
    chmod 755 /tmp/rustup-init; \
    /tmp/rustup-init -y -q --profile minimal --no-modify-path --default-toolchain "$RUST"; \
    rm /tmp/rustup-init; chmod -R a+rX /opt/rustup /opt/cargo
