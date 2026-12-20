# moreader server image. Build from the repository root: `just docker` (or CI).
# Stage 1 builds the web client; stage 2 embeds web/build in the Rust binary (crates/webui).

FROM node:24-alpine AS web
WORKDIR /src/web
# Dependencies first, so source changes do not reinstall them.
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

FROM rust:1-slim-bookworm AS build
# The layout matches the repository: server/crates/webui/build.rs looks for ../../../web/build.
WORKDIR /src/server
# Fail the build if web/build is missing, instead of shipping the placeholder page.
ENV MOREADER_REQUIRE_WEB=1
COPY server/ ./
COPY --from=web /src/web/build /src/web/build
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/server/target \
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
