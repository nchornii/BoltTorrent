# syntax=docker/dockerfile:1
# BoltTorrent for a server, with Python for search plugins and jellyfin-sort.py. From this folder:
#   docker build -t bolttorrent .
#
# Nothing is compiled here: the server is the program of the original project's release, checked by its
# checksum. A newer version: change VERSION and both checksums (SHA256SUMS.txt of the release has them).
FROM debian:bookworm-slim AS base

FROM base AS server
ARG VERSION=2.8.0
ARG TARGETARCH
ARG SHA256_amd64=a22bbf290994b98daddbfd5ea3fe6c3341b4dc964510fe18e1c0f80b391f24fa
ARG SHA256_arm64=875135208e86bd527af388d4169bbaccd4739118b6b0d686ce2875f51b6ecb29
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
RUN set -eu; \
    case "$TARGETARCH" in \
        amd64) arch=x86_64 sum=$SHA256_amd64 ;; \
        arm64) arch=arm64 sum=$SHA256_arm64 ;; \
        *) echo "no server for $TARGETARCH" >&2; exit 1 ;; \
    esac; \
    curl -fsSL -o /tmp/server.tar.gz \
        "https://github.com/Piwqust/BoltTorrent/releases/download/v$VERSION/bolttorrent-server-linux-$arch.tar.gz"; \
    echo "$sum  /tmp/server.tar.gz" | sha256sum -c -; \
    mkdir /out; tar xzf /tmp/server.tar.gz -C /out --strip-components=1 --no-same-owner

FROM base
RUN apt-get update && apt-get install -y --no-install-recommends \
        ca-certificates python3 tini tzdata \
    && rm -rf /var/lib/apt/lists/*
COPY --from=server /out/bolttorrent-server /usr/local/bin/
COPY --from=server /out/LICENSE /out/NOTICE /out/THIRD-PARTY-NOTICES.md /usr/share/doc/bolttorrent/
COPY --chmod=755 entrypoint.sh jellyfin-sort.py /usr/local/bin/
# BOLTTORRENT_CONTAINER: Air takes a VPN's tunnel only, never this container's own network.
ENV BOLTTORRENT_CONTAINER=1 HOME=/config XDG_CONFIG_HOME=/config \
    BOLTTORRENT_DATA_DIR=/config/bolttorrent BOLTTORRENT_WEBUI_ADDRESS=* \
    DOWNLOAD_DIR=/downloads PUID=1000 PGID=1000 UMASK=022
VOLUME ["/config"]
EXPOSE 8080 6881 6881/udp
STOPSIGNAL SIGTERM
HEALTHCHECK --interval=30s --timeout=5s --start-period=60s CMD ["bolttorrent-server", "--health"]
ENTRYPOINT ["tini", "--", "entrypoint.sh"]
