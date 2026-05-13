# syntax=docker/dockerfile:1.7

# Build stage: compile a release binary with cached registry + target dirs.
FROM rust:1-bookworm AS builder
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked --bin mail-reciever && \
    cp target/release/mail-reciever /usr/local/bin/mail-reciever

# Runtime stage: minimal image with ca-certificates for outbound TLS, non-root user.
FROM debian:bookworm-slim AS runtime
RUN apt-get update && \
    apt-get install -y --no-install-recommends ca-certificates && \
    rm -rf /var/lib/apt/lists/* && \
    groupadd --system --gid 1000 mail && \
    useradd --system --uid 1000 --gid mail --home-dir /var/lib/mail-reciever --create-home mail

COPY --from=builder /usr/local/bin/mail-reciever /usr/local/bin/mail-reciever
COPY config.example.toml /etc/mail-reciever/config.example.toml

USER mail
WORKDIR /var/lib/mail-reciever
EXPOSE 25 587

ENTRYPOINT ["/usr/local/bin/mail-reciever"]
CMD ["--config", "/etc/mail-reciever/config.toml"]
