# syntax=docker/dockerfile:1
ARG WINE_BASE=ghcr.io/birdhimself/base-wine@sha256:bdd3f62a2d6ccf013dec77f431e6bcca22452d4b8121a85fe2817417b2e29725

FROM scratch AS depot-amd64
ADD --checksum=sha256:a999dec66b4850fc961bd50366696d23c2d0fad7b18790e6a5647b2f19097a53 https://github.com/SteamRE/DepotDownloader/releases/download/DepotDownloader_3.4.0/DepotDownloader-linux-x64.zip /depot.zip

FROM scratch AS depot-arm64
ADD --checksum=sha256:d9fb612ccebc1db8eeea3b4045d2221ec70431381393ce908fb72f01d4f9c812 https://github.com/SteamRE/DepotDownloader/releases/download/DepotDownloader_3.4.0/DepotDownloader-linux-arm64.zip /depot.zip

FROM depot-${TARGETARCH} AS depot

FROM ${WINE_BASE}
ARG SOURCE_REVISION=unknown
LABEL org.opencontainers.image.title="Astro Game Server" \
      org.opencontainers.image.source="https://github.com/astroneer-cluster/astro-game-server" \
      org.opencontainers.image.revision="${SOURCE_REVISION}" \
      org.opencontainers.image.licenses="GPL-3.0-only"

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates gnutls-bin libicu76 libssl3t64 python3-venv \
    && rm -rf /var/lib/apt/lists/* \
    && ln -sf /opt/wine/bin/wineserver /usr/local/bin/wineserver

WORKDIR /astrotux
COPY requirements.lock ./
RUN python3 -m venv venv \
    && ./venv/bin/pip install --no-cache-dir --require-hashes -r requirements.lock
RUN --mount=type=bind,from=depot,source=/depot.zip,target=/tmp/depot.zip \
    python3 -m zipfile -e /tmp/depot.zip libs/depotdownloader-dist \
    && chmod 0755 libs/depotdownloader-dist/DepotDownloader \
    && ln -s depotdownloader-dist/DepotDownloader libs/depotdownloader

COPY LICENSE AstroTuxLauncher.py ./
COPY src/astro_game_server/ ./src/astro_game_server/
COPY --chmod=0755 docker/entrypoint.sh /entrypoint.sh
EXPOSE 8777/udp
ENTRYPOINT ["/entrypoint.sh"]
