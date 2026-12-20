# AGENTS.md: rules for AI agents working on moreader

Read `PLAN.md` (scope and architecture) and `PROGRESS.md` (current state) before changing anything.
Decisions and their reasons are in `docs/adr/`. Do not reverse a decision there without asking;
propose a new ADR instead.

## Layout (planned)
- `server/`: Rust Cargo workspace (axum, sqlx + SQLite, utoipa). Crates: `domain`, `db`, `scanner`,
  `metadata`, `api`, `opds`, and the `moreader` binary.
- `web/`: web client (TypeScript + SvelteKit, ADR 0001). Its API client is generated from `openapi.json`.
- `android/`: Kotlin + Compose app (Readium, Media3, Room, WorkManager). Its API client is generated.
- `fixtures/`: public domain test books and audiobooks. Never add copyrighted files.
- `docs/adr/`: decision records, `NNNN-title.md`.

## Rules
- The API contract is `openapi.json`, generated from the server code. Change the server, run
  `just openapi`, regenerate the clients. Never edit generated clients by hand.
- Database changes go only through new files in `server/crates/db/migrations/`. Never edit a
  migration that has already been merged.
- `domain` does no IO. Providers, the filesystem and the DB stay behind traits or in their own crates.
- Library folders are mounted read-only. The server never writes to, moves or deletes book files.
- Every feature or bug fix comes with a test. Integration tests use the `fixtures/` library.
- Before saying work is finished: `just lint` and `just test` pass. Report failures as they are.
- Update `PROGRESS.md` as you go (done / next / problems).
- Git: stage files by name, never `git add .`/`-A`. Check `git diff --cached --stat` before committing.
- Do not put secrets (API keys for metadata providers, tokens) in the repo. They come from env vars.
