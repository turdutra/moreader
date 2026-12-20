# moreader task runner. `just` lists the recipes.
# The same commands run in CI (.github/workflows/ci.yml).

set shell := ["bash", "-euo", "pipefail", "-c"]

server := "server"

default:
    @just --list

# Run the server locally on :8080 (state in ./dev-config, git-ignored)
dev:
    cd {{server}} && RUST_LOG=${RUST_LOG:-debug} MOREADER_CONFIG_DIR=${MOREADER_CONFIG_DIR:-../dev-config} cargo run -p moreader

# Run all tests
test:
    cd {{server}} && cargo test --workspace --locked

# Check formatting, lints, and that openapi.json is up to date
lint:
    cd {{server}} && cargo fmt --all --check
    cd {{server}} && cargo clippy --workspace --all-targets --locked -- -D warnings
    just openapi-check

# Format the code
fmt:
    cd {{server}} && cargo fmt --all

# Regenerate openapi.json from the server code (commit the result)
openapi:
    cd {{server}} && cargo run -q -p moreader -- openapi > ../openapi.json

# Fail if openapi.json differs from what the code produces
openapi-check:
    cd {{server}} && cargo run -q -p moreader -- openapi | diff -u ../openapi.json - \
        || (echo "openapi.json is out of date: run 'just openapi'" && exit 1)

# Build the Docker image (needs Docker; CI does this on GitHub)
docker tag="moreader:dev":
    docker build -t {{tag}} .

# Download the public domain test books into fixtures/
fixtures:
    python -I fixtures/fetch.py
