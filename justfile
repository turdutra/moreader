# moreader task runner. `just` lists the recipes.
# The same commands run in CI (.github/workflows/ci.yml).

set shell := ["bash", "-euo", "pipefail", "-c"]

server := "server"
web := "web"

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

# npm ci, but only when node_modules is missing or older than package-lock.json
[private]
_web-deps:
    [ {{web}}/node_modules/.package-lock.json -nt {{web}}/package-lock.json ] || (cd {{web}} && npm ci)

# Build the Docker image (needs Docker; CI does this on GitHub)
docker tag="moreader:dev":
    docker build -t {{tag}} .

# Download the public domain test books into fixtures/
fixtures:
    python -I fixtures/fetch.py
