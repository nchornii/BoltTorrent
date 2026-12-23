# BoltTorrent for home servers: the server without a window, in an image with the C library, certificates and time
# zones and nothing else. No shell, no package manager, nothing to update inside.
#
# Nothing is compiled here. The program comes from the archive that people download too
# (bolttorrent-server-linux-….tar.gz), and tools/linux/build-image.sh lays it out in the folder this file is built
# with: root-amd64.tar and root-arm64.tar. So one computer makes the image for both processors.
#
# The base is pinned by checksum: Debian 13, libc and libgcc (https://github.com/GoogleContainerTools/distroless).
# A newer one: `podman pull gcr.io/distroless/cc-debian13`, `podman image inspect … --format '{{.Digest}}'`.
FROM gcr.io/distroless/cc-debian13@sha256:d3060f1f46d2e4b2e11b5dfc1244df4402ec9f3e3cc2ecca5eae6bd1ee76890a

ARG TARGETARCH
# /usr/bin/bolttorrent-server and the two folders below, which any user may write: `user:` can be any number.
ADD root-${TARGETARCH}.tar /

# BOLTTORRENT_CONTAINER: Air takes a VPN's tunnel only, never this container's own network.
# The Web UI listens on every address of the container. Who reaches it is decided by what is published.
ENV BOLTTORRENT_CONTAINER=1 \
    BOLTTORRENT_DATA_DIR=/config \
    BOLTTORRENT_DOWNLOAD_DIR=/downloads \
    BOLTTORRENT_WEBUI_ADDRESS=* \
    BOLTTORRENT_WEBUI_PORT=8080 \
    BOLTTORRENT_PEER_PORT=51413

VOLUME ["/config", "/downloads"]
EXPOSE 8080/tcp 51413/tcp 51413/udp

# The first user of most Linux computers, so that a folder of yours is writable from the start.
USER 1000:1000

HEALTHCHECK --interval=30s --timeout=5s --start-period=60s --retries=3 CMD ["/usr/bin/bolttorrent-server", "--health"]

ENTRYPOINT ["/usr/bin/bolttorrent-server"]

ARG VERSION=0.0.0
ARG REVISION=
ARG CREATED=
LABEL org.opencontainers.image.title="BoltTorrent" \
      org.opencontainers.image.description="A BitTorrent client for home servers with a Web UI and qBittorrent's WebAPI" \
      org.opencontainers.image.url="https://github.com/Piwqust/BoltTorrent" \
      org.opencontainers.image.source="https://github.com/Piwqust/BoltTorrent" \
      org.opencontainers.image.documentation="https://github.com/Piwqust/BoltTorrent/blob/main/docs/SERVER.md" \
      org.opencontainers.image.licenses="GPL-3.0-or-later" \
      org.opencontainers.image.version="$VERSION" \
      org.opencontainers.image.revision="$REVISION" \
      org.opencontainers.image.created="$CREATED"
