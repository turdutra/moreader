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
    just i18n-check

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

# Write the web messages module and the Android strings.xml files from i18n/*.json (i18n/README.md)
i18n:
    node scripts/i18n.mjs

# Fail if those files are stale, a language misses a message, or either client has text outside the catalog
i18n-check: _web-deps
    #!/usr/bin/env bash
    # Both checks run even when the first fails: every string to migrate is named at once.
    status=0
    node scripts/i18n.mjs --check || status=1
    node web/scripts/i18n-hardcoded.mjs || status=1
    exit $status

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
# saved), audio mini player, rating/review/finished, the Journal, clippings, the Library views, inbox, app passwords + /opds, admin, log out.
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
    # The allocator settings of the image, as rss-check.sh uses them.
    read -ra memory_env <<<"$(grep -oE '\bMALLOC_[A-Z_]+=[0-9]+' Dockerfile | xargs)"
    cd {{server}} && env "${memory_env[@]}" cargo test --release -p api --test page_memory --locked -- \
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

# `just build-dict lang=en targets=pt` downloads the language's Wiktionary extract from kaikki.org
# (gigabytes for English) into a cache outside the repository ($MOREADER_DICT_CACHE, by default
# ~/.cache/moreader/kaikki) and builds <config>/dictionaries/<lang>.sqlite from it (ADR 0020).
# <config> is $MOREADER_CONFIG_DIR, by default ./dev-config. `source=raw` takes the dump of all
# languages (3 GB) instead of the per-language file; `name=Swedish` names a language not listed here.
# Build an offline dictionary from Wiktionary
build-dict *args:
    #!/usr/bin/env bash
    set -euo pipefail
    lang=en targets=pt source=language name=""
    for arg in {{args}}; do
        case "$arg" in
            lang=*) lang="${arg#lang=}" ;;
            targets=*) targets="${arg#targets=}" ;;
            source=*) source="${arg#source=}" ;;
            name=*) name="${arg#name=}" ;;
            *) echo "unknown argument $arg (lang=, targets=, source=, name=)"; exit 1 ;;
        esac
    done
    if [ -z "$name" ]; then
        case "$lang" in
            ca) name=Catalan ;; da) name=Danish ;; de) name=German ;; el) name=Greek ;;
            en) name=English ;; es) name=Spanish ;; fr) name=French ;; it) name=Italian ;;
            ja) name=Japanese ;; la) name=Latin ;; nl) name=Dutch ;; pl) name=Polish ;;
            pt) name=Portuguese ;; ru) name=Russian ;; sv) name=Swedish ;; zh) name=Chinese ;;
            *) source=raw ;;
        esac
    fi
    cache="${MOREADER_DICT_CACHE:-${XDG_CACHE_HOME:-$HOME/.cache}/moreader/kaikki}"
    config="$(realpath -m "${MOREADER_CONFIG_DIR:-dev-config}")"
    mkdir -p "$cache"
    cache="$(realpath "$cache")"
    if [ "$source" = raw ]; then
        file="$cache/raw-wiktextract-data.jsonl.gz"
        url="https://kaikki.org/dictionary/raw-wiktextract-data.jsonl.gz"
    else
        file="$cache/kaikki.org-dictionary-$name.jsonl"
        url="https://kaikki.org/dictionary/$name/kaikki.org-dictionary-$name.jsonl"
    fi
    if [ -f "$file" ]; then
        echo "using $file (delete it to download a newer one)"
    else
        echo "downloading $url"
        curl --fail --location --continue-at - --user-agent moreader-dict-build -o "$file.part" "$url" || {
            echo "download failed. kaikki.org is retiring the per-language files: try source=raw"
            exit 1
        }
        mv "$file.part" "$file"
    fi
    run=(cargo run --release --locked -p moreader --)
    [ -z "${MOREADER_BIN:-}" ] || run=("$(realpath "$MOREADER_BIN")")
    cd {{server}}
    "${run[@]}" dict build --lang "$lang" --input "$file" --targets "$targets" --config-dir "$config"

# Download the public domain test books into fixtures/
fixtures:
    python -I fixtures/fetch.py
