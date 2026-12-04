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
# TRUSTED_PROXIES keeps its default (127.0.0.1,::1). Never trust `*`: any client could then
# fake X-Forwarded-For and dodge rate limits. Set the address of your real reverse proxy, e.g.
#   docker run -e TRUSTED_PROXIES=172.17.0.1 -e APP_URL=https://example.com ...
# Set ADMIN_EMAIL/ADMIN_PASSWORD (12+ characters) for the first admin, or read the generated
# password from /data/initial-admin-password after the first start.
ENV APP_ENV=production \
    APP_DEBUG=false \
    APP_DATA_DIR=/data \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000 \
    SEED_DEMO=false
VOLUME ["/data"]
EXPOSE 8000
CMD ["/usr/local/bin/site", "serve"]
