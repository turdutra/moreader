# moreader server image. Build from the repository root: `just docker` (or CI).
# Later phases add a Node stage that builds web/ and embeds it in the binary.

FROM rust:1-slim-bookworm AS build
WORKDIR /src
COPY server/ ./
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p moreader \
    && cp target/release/moreader /moreader

# distroless: glibc + CA certificates, no shell, no package manager.
FROM gcr.io/distroless/cc-debian12
COPY --from=build /moreader /usr/local/bin/moreader
ENV MOREADER_BIND=0.0.0.0:8080 \
    MOREADER_CONFIG_DIR=/config \
    RUST_LOG=info
EXPOSE 8080
# The library folders are mounted read-only at /books and /audiobooks; state lives in /config.
VOLUME ["/config"]
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD ["/usr/local/bin/moreader", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/moreader"]
