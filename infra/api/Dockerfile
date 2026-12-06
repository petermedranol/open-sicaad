# Imagen de la API (Laravel Rust). Targets: dev (cargo con volúmenes de cache) y prod (binario release).
# Laravel Rust exige Rust >= 1.99; versión fija.
FROM rust:1.100.1-bookworm AS dev
ARG APP_UID=1000
ARG APP_GID=1000
RUN apt-get update && apt-get install -y --no-install-recommends curl python3 postgresql-client \
    && rm -rf /var/lib/apt/lists/* \
    && rustup component add clippy rustfmt \
    && groupadd -o -g "${APP_GID}" dev && useradd -o -m -u "${APP_UID}" -g "${APP_GID}" dev \
    && mkdir -p /app/target /usr/local/cargo/registry /usr/local/cargo/git \
    && chown -R dev:dev /app /usr/local/cargo/registry /usr/local/cargo/git
USER dev
WORKDIR /app
CMD ["cargo", "run"]

FROM rust:1.100.1-bookworm AS build
WORKDIR /src
COPY apps/api /src
RUN cargo build --release --locked

FROM debian:bookworm-slim AS prod
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -r -u 10001 open-sicaad
WORKDIR /app
COPY --from=build /src/target/release/open-sicaad-api /usr/local/bin/open-sicaad-api
COPY --from=build /src/database /app/database
USER open-sicaad
EXPOSE 8000
CMD ["open-sicaad-api"]
