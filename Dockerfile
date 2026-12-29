# moreader server image. Build from the repository root: `just docker` (or CI).
# Stage 1 builds the web client; stage 2 embeds web/build in the Rust binary (crates/webui).
# Base images are pinned by digest (ADR 0018); the tag in front of the digest says what it is, and
# Dependabot updates both together.

# node:24-alpine (keep the major in step with .github/workflows/ci.yml)
FROM node:24-alpine@sha256:deb5d6677935319519001805859a80efb24b45a7e9e291f574809f3b938eba6f AS web
WORKDIR /src/web
# Dependencies first, so source changes do not reinstall them.
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

# rust:1.100-slim-trixie: the same Debian release as the runtime image, so the glibc matches.
FROM rust:1.100-slim-trixie@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819 AS build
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
# The runtime image has no shell, so the empty /config is made here and copied with its owner.
RUN mkdir /config-skel

# distroless: glibc + CA certificates, no shell, no package manager; the only thing added is the binary.
# gcr.io/distroless/cc-debian13:nonroot
FROM gcr.io/distroless/cc-debian13:nonroot@sha256:147226966a55b5d45e282d5c504872f2b0abcc2ef2a3a7eba44f8e175f872bdd
COPY --from=build /moreader /usr/local/bin/moreader
COPY --from=build --chown=65532:65532 /config-skel /config
# MALLOC_*: glibc otherwise keeps a memory pool per thread (up to 8 per core) and, once a big buffer
# was freed, keeps the next ones up to 32 MiB instead of handing them back, so the server would stay
# near its peak after a scan, a login or a few covers (ADR 0018). `just rss-check` reads them here.
ENV MOREADER_BIND=0.0.0.0:8080 \
    MOREADER_CONFIG_DIR=/config \
    MALLOC_ARENA_MAX=2 \
    MALLOC_MMAP_THRESHOLD_=1048576 \
    MALLOC_TRIM_THRESHOLD_=1048576 \
    RUST_LOG=info
# Never root. compose.yaml overrides this with `user:` (568:568, the TrueNAS "apps" user); any uid
# works as long as it can write /config and read the libraries.
USER 65532:65532
EXPOSE 8080
# The library folders are mounted (read-only by default) at /books and /audiobooks; state lives in /config.
VOLUME ["/config"]
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD ["/usr/local/bin/moreader", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/moreader"]
