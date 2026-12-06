# Imagen Rust del laboratorio. Targets: dev (cargo run con volúmenes de cache) y prod (binario release).
FROM rust:1.100.1-bookworm AS dev
ARG APP_UID=1000
ARG APP_GID=1000
RUN rustup component add clippy rustfmt \
    && groupadd -o -g "${APP_GID}" dev && useradd -o -m -u "${APP_UID}" -g "${APP_GID}" dev \
    && mkdir -p /app/target /usr/local/cargo/registry /usr/local/cargo/git \
    && chown -R dev:dev /app /usr/local/cargo/registry /usr/local/cargo/git
USER dev
WORKDIR /app
CMD ["cargo", "run"]

FROM rust:1.100.1-bookworm AS build
WORKDIR /src
COPY apps/core /src
RUN cargo build --release --locked

FROM debian:bookworm-slim AS prod
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -r -u 10001 open-sicaad
COPY --from=build /src/target/release/open-sicaad-core /usr/local/bin/open-sicaad-core
USER open-sicaad
EXPOSE 8080
CMD ["open-sicaad-core"]
