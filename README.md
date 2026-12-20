# moreader

A self-hosted server for ebooks and audiobooks, with a web client and an Android app.
Runs as one Docker container on TrueNAS SCALE.

**Status:** phase 1 started (database layer in place). See [PLAN.md](PLAN.md) for the scope and plan,
[PROGRESS.md](PROGRESS.md) for the current state, and [docs/adr/](docs/adr/) for decisions.

## Develop

Needs Rust (stable, via rustup), [`just`](https://github.com/casey/just) and Python 3.

```sh
just            # list the commands
just dev        # run the server on http://localhost:8080
just test       # run the tests
just lint       # formatting, clippy, openapi.json check
just openapi    # regenerate openapi.json after changing the API
just fixtures   # download the public domain test library (about 10 MB)
```

## Run on TrueNAS

Push to `main` on GitHub: the `image` workflow publishes `ghcr.io/<owner>/moreader:latest`.
Then install [compose.yaml](compose.yaml) as a custom app (change the paths and the owner first).
Reach it from phones over Tailscale (ADR 0005).

## Configuration

| Variable | Default | What |
|----------|---------|------|
| `MOREADER_BIND` | `0.0.0.0:8080` | Address the server listens on |
| `MOREADER_CONFIG_DIR` | `/config` | Writable state folder, created if missing. Holds the SQLite database `moreader.db` (back it up; ZFS snapshots work). `just dev` uses `./dev-config`. |
| `RUST_LOG` | `info` | Log level |

## Layout

| Path | What |
|------|------|
| `server/` | Rust workspace: `crates/domain` (types, no IO), `crates/db` (SQLite, migrations, queries), `crates/api` (HTTP routes), `moreader` (the binary) |
| `openapi.json` | The API contract, generated from the server code |
| `fixtures/` | Downloader for the test library |
| `docs/adr/` | Decision records |
