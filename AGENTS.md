# AGENTS.md: rules for AI agents working on moreader

Read `PLAN.md` (scope and architecture) and `PROGRESS.md` (current state) before changing anything.
Decisions and their reasons are in `docs/adr/`. Do not reverse a decision there without asking;
propose a new ADR instead.

## Layout (planned)
- `server/`: Rust Cargo workspace (axum, sqlx + SQLite, utoipa). Crates: `domain`, `db`, `scanner`,
  `metadata`, `api`, `opds`, `webui` (serves `web/build`, embedded in the binary), and the
  `moreader` binary.
- `web/`: web client (TypeScript + SvelteKit, static build, ADR 0001). Its API types are generated
  from `openapi.json` into `web/src/lib/api/schema.d.ts` (`just openapi`). No `$lib` alias: SvelteKit 3
  removed it, use relative imports.
- `android/`: Kotlin + Compose app (Readium, Media3, Room, WorkManager). Its API client is hand-written
  and checked against `openapi.json` by `ApiContractTest` (`just android-test`, `just android-build`).
- `fixtures/`: public domain test books and audiobooks. Never add copyrighted files.
- `docs/adr/`: decision records, `NNNN-title.md`.

## Rules
- The API contract is `openapi.json`, generated from the server code. Change the server, run
  `just openapi` (it also regenerates the web client types), then `just android-test`: the Android
  client (`android/app/src/main/kotlin/app/moreader/data/api`) is hand-written, and `ApiContractTest`
  fails with what to change when it no longer matches `openapi.json`. Never edit the generated web
  client types by hand.
- Who may see what is decided in one place, `db::access` (ADR 0014). Every route that returns or
  takes a work, item, file, cover, page, position, review, statistic or feed entry builds its query
  with `Access::work_cond/item_cond` and checks ids with `access::require_*` (404, never 403).
  A new route needs an entry in `PROBES` in `server/crates/api/tests/access.rs`: that test fails
  until it has one.
- Database changes go only through new files in `server/crates/db/migrations/`. Never edit a
  migration that has already been merged.
- User-visible text lives in `i18n/en.json` and `i18n/pt-BR.json` (run `just i18n`); every change
  ships both languages; see `i18n/README.md` for the syntax and the glossary.
- Lists of works read the index `works_browse`, never whole works (ADR 0031): a new filter or sort needs its
  column there (a new migration) or a subquery that does not depend on the work. The plan tests in
  `db/src/works.rs` fail otherwise: add the new filter to them. Whoever writes a title writes `sort_title`.
- `domain` does no IO. Providers, the filesystem and the DB stay behind traits or in their own crates.
- Library folders are read-only by default. The server never writes to, moves or deletes book files, with one
  exception: `ingest::trash` (ADR 0030, a library with `allow_delete`). No other code may change a library folder.
- Every feature or bug fix comes with a test. Integration tests use the `fixtures/` library.
- Before saying work is finished: `just lint` and `just test` pass (they include the web client
  checks; `just web-build` first so the server embeds the real UI). Report failures as they are.
- Update `PROGRESS.md` as you go (done / next / problems).
- This checkout has `core.fileMode=false` (ZFS dataset): git does not record the execute bit.
  For a new executable script (e.g. a Gradle wrapper) run `git update-index --chmod=+x <file>`.
- Git: stage files by name, never `git add .`/`-A`. Check `git diff --cached --stat` before committing.
- Before changing dependencies, containers, CI or secrets, read "Dependency security", "CI" and "App safety" in
  `~/projects/apps/AGENTS.md`.
- Do not put secrets (API keys for metadata providers, tokens) in the repo. They come from env vars.
