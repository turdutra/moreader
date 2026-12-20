# moreader

A self-hosted server for ebooks and audiobooks, with a web client and an Android app.
Runs as one Docker container on TrueNAS SCALE.

**Status:** phase 1 started (database layer and accounts in place). See [PLAN.md](PLAN.md) for the scope and plan,
[PROGRESS.md](PROGRESS.md) for the current state, and [docs/adr/](docs/adr/) for decisions.

## Develop

Needs Rust (stable, via rustup), Node.js 24 or later with npm 11, [`just`](https://github.com/casey/just)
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
server (`just dev` does that). Release builds (Docker, CI) set `MOREADER_REQUIRE_WEB=1`, which makes
a missing `web/build` a build error instead of embedding the placeholder.

## Run on TrueNAS

Push to `main` on GitHub: the `image` workflow publishes `ghcr.io/<owner>/moreader:latest`.
Then install [compose.yaml](compose.yaml) as a custom app (change the paths and the owner first).
Reach it from phones over Tailscale (ADR 0005).

## Configuration

| Variable | Default | What |
|----------|---------|------|
| `MOREADER_BIND` | `0.0.0.0:8080` | Address the server listens on |
| `MOREADER_CONFIG_DIR` | `/config` | Writable state folder, created if missing. Holds the SQLite database `moreader.db` (back it up; ZFS snapshots work). `just dev` uses `./dev-config`. |
| `MOREADER_ADMIN_USER`, `MOREADER_ADMIN_PASSWORD` | unset | Create the first admin at startup. Used only while there are no users; ignored (and can be removed) afterwards. Set both or neither. |
| `MOREADER_TRUST_PROXY` | off | Set to `1` when a reverse proxy such as `tailscale serve` is in front: `X-Forwarded-For` is then used as the client address for the login rate limit. Leave it off when clients connect directly. |
| `RUST_LOG` | `info` | Log level |

## Accounts and first start

A new server has no users. Create the first admin in one of two ways:

1. **Environment** (good for compose): set `MOREADER_ADMIN_USER` and `MOREADER_ADMIN_PASSWORD`
   (password of at least 8 characters). The admin is created at startup if the database has no
   users, and the variables are ignored from then on.
2. **`POST /api/v1/setup`** with `{"username": "...", "password": "..."}`. It works only while there
   are no users (`GET /api/v1/info` says `"setup_required": true`) and answers `409` forever
   after. The web client shows a setup page for this.

Admins create the other users (`POST /api/v1/users`); there is no public sign-up. Anyone can change
their own password (`PUT /api/v1/auth/password`, which signs out their other devices).

How clients sign in (details in `openapi.json`):

- `POST /api/v1/auth/login` with `{username, password, device_name?}` returns `{token, user}` and also
  sets the `moreader_session` cookie. Each login is one *device* (session), listed at
  `GET /api/v1/auth/devices` and revoked with `DELETE /api/v1/auth/devices/{id}` or
  `POST /api/v1/auth/logout`.
- **Android / scripts:** send `Authorization: Bearer <token>`.
- **Web:** the browser keeps the HttpOnly, `SameSite=Lax` cookie (`Secure` when the request came over
  HTTPS, as reported by `X-Forwarded-Proto`). Because browsers attach cookies by themselves,
  every cookie-authenticated request other than GET/HEAD/OPTIONS must also send an
  `X-Requested-With` header (any non-empty value, the web client sends `moreader`), otherwise the
  server answers `403 csrf`. GET endpoints never change anything.
- Tokens are 256 random bits; the server stores only their SHA-256. A session unused for 90 days is
  signed out. Passwords are hashed with argon2id.
- After 5 failed logins for the same username from the same address, further attempts get
  `429` with `Retry-After` (30 s, doubling per extra failure, at most 15 min), even with the right
  password. The counters live in memory and reset on restart.
- Errors are always `{"error": "<code>", "message": "<text>"}`.

## Layout

| Path | What |
|------|------|
| `server/` | Rust workspace: `crates/domain` (types, no IO), `crates/db` (SQLite, migrations, queries), `crates/api` (HTTP routes), `crates/webui` (serves the embedded web client), `moreader` (the binary) |
| `web/` | Web client: TypeScript + SvelteKit, static build (ADR 0001). `src/lib/api/schema.d.ts` is generated |
| `openapi.json` | The API contract, generated from the server code |
| `fixtures/` | Downloader for the test library |
| `docs/adr/` | Decision records |
