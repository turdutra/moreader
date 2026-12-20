# moreader

A self-hosted server for ebooks and audiobooks, with a web client and an Android app.
Runs as one Docker container on TrueNAS SCALE.

**Status:** phase 1 started (database layer in place). See [PLAN.md](PLAN.md) for the scope and plan,
[PROGRESS.md](PROGRESS.md) for the current state, and [docs/adr/](docs/adr/) for decisions.

## Develop

Needs Rust (stable, via rustup), Node.js 22 or later with npm, [`just`](https://github.com/casey/just)
and Python 3. Node is only needed to build the web client; the server binary has no Node at runtime.

```sh
just              # list the commands
just web-install  # install the web client dependencies (npm ci)
just web-build    # build the web client into web/build
just dev          # run the server on http://localhost:8080 (serves the UI built into it)
just web-dev      # web client dev server on http://localhost:5173 with hot reload (proxies /api to :8080)
just web-check    # type-check the web client
just test         # web client and server tests
just lint         # formatting, lints, svelte-check, openapi.json and generated TS types up to date
just openapi      # regenerate openapi.json and web/src/lib/api/schema.d.ts after changing the API
just fixtures     # download the public domain test library (about 10 MB)
```

The server embeds `web/build` when it is compiled (`server/crates/webui`). Without a web build it
still compiles and serves a page that says to run `just web-build`; run it, then rebuild the
server (`just dev` does that).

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
| `server/` | Rust workspace: `crates/domain` (types, no IO), `crates/db` (SQLite, migrations, queries), `crates/api` (HTTP routes), `crates/webui` (serves the embedded web client), `moreader` (the binary) |
| `web/` | Web client: TypeScript + SvelteKit, static build (ADR 0001). `src/lib/api/schema.d.ts` is generated |
| `openapi.json` | The API contract, generated from the server code |
| `fixtures/` | Downloader for the test library |
| `docs/adr/` | Decision records |
