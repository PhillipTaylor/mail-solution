# syntax=docker/dockerfile:1.7

# SPA build stage: compile the React + Vite frontend into web/dist.
FROM node:22-bookworm-slim AS web-builder
WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN --mount=type=cache,target=/root/.npm \
    npm ci
COPY web/ ./
RUN npm run build

# Rust build stage: compile the release binary with cached registry + target dirs.
# `migrations/` is embedded by `sqlx::migrate!` at compile time, so it must be
# present in the build context (it is, via COPY .).
FROM rust:1-bookworm AS rust-builder
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked --bin mail-client && \
    cp target/release/mail-client /usr/local/bin/mail-client

# Runtime stage: minimal image, non-root user, both binary and built SPA assets.
FROM debian:bookworm-slim AS runtime
RUN apt-get update && \
    apt-get install -y --no-install-recommends ca-certificates && \
    rm -rf /var/lib/apt/lists/* && \
    groupadd --system --gid 1000 mail && \
    useradd --system --uid 1000 --gid mail --home-dir /var/lib/mail-client --create-home mail

COPY --from=rust-builder /usr/local/bin/mail-client /usr/local/bin/mail-client
COPY --from=web-builder  /web/dist                  /var/lib/mail-client/web/dist
COPY config.example.toml /etc/mail-client/config.example.toml

USER mail
WORKDIR /var/lib/mail-client
EXPOSE 8080

ENV MAIL_CLIENT_STATIC_DIR=/var/lib/mail-client/web/dist

ENTRYPOINT ["/usr/local/bin/mail-client"]
CMD ["--config", "/etc/mail-client/config.toml"]
