# syntax=docker/dockerfile:1

# Build: the Rust image already has the libpq and OpenSSL headers the build links against.
FROM rust:1-bookworm AS builder
WORKDIR /app
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/app/target \
    cargo build --release --locked \
    && cp target/release/dc_heroes_gen /usr/local/bin/dc_heroes_gen

# Run: only the shared libraries the binary needs, CA certificates for outbound HTTPS
# (SendGrid, Google), and curl for the health check. Migrations, static files and
# translations are compiled into the binary; templates are read at startup.
FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends libpq5 libssl3 ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --user-group --no-create-home app
WORKDIR /app
COPY --from=builder /usr/local/bin/dc_heroes_gen /usr/local/bin/dc_heroes_gen
COPY templates templates
ENV HOST=0.0.0.0 \
    PORT=8080 \
    ENVIRONMENT=production
USER app
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=3s --start-period=20s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${PORT}/health" || exit 1
CMD ["dc_heroes_gen"]
