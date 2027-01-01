# syntax=docker/dockerfile:1
ARG WINE_BASE=ghcr.io/astroneer-cluster/astro-wine@sha256:b635b47688d3245e83154538ae4b8452bd5ee26d400a03e82fe67b46d4616caf

FROM rust:1.96.0-trixie@sha256:58fe97504a0e4cbba5d85599619a589923d3e779472a6fb0840d58d1c4ba99d7 AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY src/ src/
RUN cargo build --release --locked --bin astro-game-launcher

FROM scratch AS depot-amd64
ADD --checksum=sha256:a999dec66b4850fc961bd50366696d23c2d0fad7b18790e6a5647b2f19097a53 https://github.com/SteamRE/DepotDownloader/releases/download/DepotDownloader_3.4.0/DepotDownloader-linux-x64.zip /depot.zip

FROM scratch AS depot-arm64
ADD --checksum=sha256:d9fb612ccebc1db8eeea3b4045d2221ec70431381393ce908fb72f01d4f9c812 https://github.com/SteamRE/DepotDownloader/releases/download/DepotDownloader_3.4.0/DepotDownloader-linux-arm64.zip /depot.zip

FROM depot-${TARGETARCH} AS depot

FROM ${WINE_BASE}
ARG SOURCE_REVISION=unknown
LABEL org.opencontainers.image.title="Astroneer Game Server" \
      org.opencontainers.image.source="https://github.com/astroneer-cluster/astro-game-server" \
      org.opencontainers.image.revision="${SOURCE_REVISION}" \
      org.opencontainers.image.licenses="GPL-3.0-only"

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates gnutls-bin libicu76 libssl3t64 unzip \
    && rm -rf /var/lib/apt/lists/* \
    && ln -sf /opt/wine/bin/wineserver /usr/local/bin/wineserver

WORKDIR /astrotux
RUN --mount=type=bind,from=depot,source=/depot.zip,target=/tmp/depot.zip \
    mkdir -p libs \
    && unzip -q /tmp/depot.zip -d libs/depotdownloader-dist \
    && chmod 0755 libs/depotdownloader-dist/DepotDownloader \
    && ln -s depotdownloader-dist/DepotDownloader libs/depotdownloader
COPY LICENSE ./
COPY --from=build /build/target/release/astro-game-launcher /usr/local/bin/astro-game-launcher
EXPOSE 8777/udp
STOPSIGNAL SIGTERM
ENTRYPOINT ["/usr/local/bin/astro-game-launcher"]
CMD ["serve"]
