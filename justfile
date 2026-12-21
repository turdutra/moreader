# moreader task runner. `just` lists the recipes.
# The same commands run in CI (.github/workflows/ci.yml).

set shell := ["bash", "-euo", "pipefail", "-c"]

server := "server"
web := "web"
android := "android"

default:
    @just --list

# Run the server locally on :8080 (state in ./dev-config, git-ignored)
dev:
    cd {{server}} && RUST_LOG=${RUST_LOG:-debug} MOREADER_CONFIG_DIR=${MOREADER_CONFIG_DIR:-../dev-config} cargo run -p moreader

# Run all tests (web client, then server)
test: _web-deps
    cd {{web}} && npm test
    cd {{server}} && cargo test --workspace --locked

# Check formatting, lints and generated files (web client, then server)
lint: _web-deps web-check
    cd {{web}} && npm run lint
    cd {{server}} && cargo fmt --all --check
    cd {{server}} && cargo clippy --workspace --all-targets --locked -- -D warnings
    just openapi-check

# Supply chain checks, as CI runs them (needs network): cargo-deny (deny.toml) and npm audit
audit:
    @command -v cargo-deny >/dev/null || { echo "cargo-deny is missing: cargo install --locked cargo-deny@0.22.3"; exit 1; }
    cargo deny --manifest-path {{server}}/Cargo.toml --config deny.toml --locked check
    # Dev dependencies too: Svelte and SvelteKit are among them and ship to the browser.
    cd {{web}} && npm audit --audit-level=high

# Format the code
fmt: _web-deps
    cd {{server}} && cargo fmt --all
    cd {{web}} && npm run format

# Regenerate openapi.json from the server code and the web client types from it (commit both)
openapi: _web-deps
    cd {{server}} && cargo run -q -p moreader -- openapi > ../openapi.json
    cd {{web}} && npm run gen:api

# Fail if openapi.json or the generated web client types are out of date
openapi-check: _web-deps
    cd {{server}} && cargo run -q -p moreader -- openapi | diff -u ../openapi.json - \
        || (echo "openapi.json is out of date: run 'just openapi'" && exit 1)
    cd {{web}} && npm run gen:api:check

# Install the web client dependencies exactly as in package-lock.json
web-install:
    cd {{web}} && npm ci

# Build the web client into web/build (the server embeds it when it is compiled)
web-build: _web-deps
    cd {{web}} && npm run build

# Run the web client dev server on :5173 (proxies /api to the server from `just dev`)
web-dev: _web-deps
    cd {{web}} && npm run dev

# Type-check the web client (svelte-check)
web-check: _web-deps
    cd {{web}} && npm run check

# Chromium for web-e2e: `--with-deps` on a fresh Linux box; PLAYWRIGHT_BROWSERS_PATH moves the download
# Download Chromium for the browser smoke test (once)
web-e2e-install: _web-deps
    cd {{web}} && npx playwright install chromium

# Starts the server on a free port with a temp config and a temp copy of fixtures/library (`just fixtures` first),
# waits for the startup scan, then drives Chromium: log in, library, search, EPUB and PDF readers (progress
# saved), audio mini player, rating/review/finished, history, stats, inbox, app passwords + /opds, admin, log out.
# (A tiny PDF is generated into the temp library; MOREADER_AUTO_MATCH=0.)
# Browser smoke test (not part of `just test`; needs `just web-e2e-install` once)
web-e2e: web-build
    #!/usr/bin/env bash
    set -euo pipefail
    (cd {{server}} && cargo build -p moreader --locked)
    target=$(cd {{server}} && cargo metadata --no-deps --format-version 1 \
        | node -p "JSON.parse(require('fs').readFileSync(0, 'utf8')).target_directory")
    cd {{web}}
    MOREADER_BIN="$target/debug/moreader" npx playwright test

# The server on the fixtures library (`just fixtures` first) must stay within its peak and idle RSS
# (scripts/rss-check.sh), and serving large comic pages within its budget (ADR 0018). Linux only.
# Memory budget of a release build
rss-check: web-build
    #!/usr/bin/env bash
    set -euo pipefail
    (cd {{server}} && cargo build --release -p moreader --locked)
    target=$(cd {{server}} && cargo metadata --no-deps --format-version 1 \
        | node -p "JSON.parse(require('fs').readFileSync(0, 'utf8')).target_directory")
    bash scripts/rss-check.sh "$target/release/moreader"
    cd {{server}} && MALLOC_ARENA_MAX=2 cargo test --release -p api --test page_memory --locked -- \
        --ignored --nocapture

# npm ci, but only when node_modules is missing or older than package-lock.json
[private]
_web-deps:
    [ {{web}}/node_modules/.package-lock.json -nt {{web}}/package-lock.json ] || (cd {{web}} && npm ci)

# The Android toolchain env script exists on the dev machine only; CI installs the JDK and SDK with actions.
# Gradle runs with --no-daemon: the dev machine is memory-tight (limits are in android/gradle.properties).

# Build the debug APKs (one per ABI): android/app/build/outputs/apk/debug/app-arm64-v8a-debug.apk and armeabi-v7a
android-build:
    #!/usr/bin/env bash
    set -euo pipefail
    env_script="${MOREADER_ANDROID_ENV:-$HOME/projects/.toolchains/android/env.sh}"
    [ ! -f "$env_script" ] || . "$env_script"
    cd {{android}} && ./gradlew --no-daemon assembleDebug

# The release APKs (R8, one per ABI): signed when MOREADER_KEYSTORE & co are set, see android/README.md; else unsigned
android-release:
    #!/usr/bin/env bash
    set -euo pipefail
    env_script="${MOREADER_ANDROID_ENV:-$HOME/projects/.toolchains/android/env.sh}"
    [ ! -f "$env_script" ] || . "$env_script"
    cd {{android}} && ./gradlew --no-daemon assembleRelease lintRelease

# ktlint, Android lint and the unit and Robolectric UI tests (the API contract test reads openapi.json)
android-test:
    #!/usr/bin/env bash
    set -euo pipefail
    env_script="${MOREADER_ANDROID_ENV:-$HOME/projects/.toolchains/android/env.sh}"
    [ ! -f "$env_script" ] || . "$env_script"
    cd {{android}} && ./gradlew --no-daemon ktlintCheck lint test

# Reformat the Android Kotlin code with ktlint
android-fmt:
    #!/usr/bin/env bash
    set -euo pipefail
    env_script="${MOREADER_ANDROID_ENV:-$HOME/projects/.toolchains/android/env.sh}"
    [ ! -f "$env_script" ] || . "$env_script"
    cd {{android}} && ./gradlew --no-daemon ktlintFormat

# Build the Docker image (needs Docker; CI does this on GitHub)
docker tag="moreader:dev":
    docker build -t {{tag}} .

# Download the public domain test books into fixtures/
fixtures:
    python -I fixtures/fetch.py
