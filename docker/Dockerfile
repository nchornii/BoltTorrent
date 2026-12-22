# syntax=docker/dockerfile:1
# BoltTorrent for a server. From the repository's root:
#   docker build -f docker/Dockerfile -t bolttorrent .
FROM rust:1.100.0-bookworm AS build
RUN apt-get update && apt-get install -y --no-install-recommends clang cmake libssl-dev pkg-config \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY . .
# The two caches stay on the building machine, so a change builds again in a fraction of the time.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target,id=bolttorrent-target-$TARGETARCH \
    cargo build --locked --release -p bolttorrent-server \
    && install -D target/release/bolttorrent-server /out/bolttorrent-server

# The app's window for browsers. It is the same on every machine, so it is built by this one.
FROM --platform=$BUILDPLATFORM rust:1.100.0-bookworm AS window
RUN apt-get update && apt-get install -y --no-install-recommends binaryen brotli \
    && rm -rf /var/lib/apt/lists/* \
    && rustup target add wasm32-unknown-unknown
WORKDIR /src
COPY Cargo.lock ./
# The tool and the library must be of one version.
RUN cargo install --locked wasm-bindgen-cli --version \
    "$(grep -A1 '^name = "wasm-bindgen"$' Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p')"
COPY . .
# Only so that the two large builds go one after the other: together they need twice the memory.
COPY --from=build /out/bolttorrent-server /tmp/
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target,id=bolttorrent-target-window \
    cargo build --locked --profile web -p bolttorrent-desktop --target wasm32-unknown-unknown \
    && docker/window.sh target/wasm32-unknown-unknown/web/bolttorrent.wasm /out/window

FROM debian:bookworm-slim
# python3 runs the search plugins, as in qBittorrent.
RUN apt-get update && apt-get install -y --no-install-recommends \
        ca-certificates libssl3 python3 tini tzdata \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /out/bolttorrent-server /usr/local/bin/
COPY --from=window /out/window /usr/share/bolttorrent/window
COPY --chmod=755 docker/entrypoint.sh /usr/local/bin/
COPY LICENSE LICENSE-APACHE NOTICE THIRD-PARTY-NOTICES.md /usr/share/doc/bolttorrent/
ENV HOME=/config XDG_CONFIG_HOME=/config DOWNLOAD_DIR=/downloads \
    WINDOW_DIR=/usr/share/bolttorrent/window PUID=1000 PGID=1000 UMASK=022
VOLUME ["/config"]
EXPOSE 8080 6881 6881/udp
STOPSIGNAL SIGTERM
HEALTHCHECK --interval=30s --timeout=5s --start-period=60s CMD ["bolttorrent-server", "--health"]
ENTRYPOINT ["tini", "--", "entrypoint.sh"]
