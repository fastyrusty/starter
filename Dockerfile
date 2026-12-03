# Optional container image. The release binaries from GitHub Actions need no container.
FROM rust:1.100.1-bookworm AS build
WORKDIR /src
COPY . .
RUN cargo build --locked --release && strip target/release/site

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates sqlite3 \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --home /data --create-home --shell /usr/sbin/nologin site
COPY --from=build /src/target/release/site /usr/local/bin/site
USER site
WORKDIR /data
ENV APP_ENV=production \
    APP_DEBUG=false \
    APP_DATA_DIR=/data \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000 \
    TRUSTED_PROXIES=* \
    SEED_DEMO=false
VOLUME ["/data"]
EXPOSE 8000
CMD ["/usr/local/bin/site", "serve"]
