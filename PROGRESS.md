# Progress

## Done
- 2026-12-20: Wrote the scope and plan (`PLAN.md`) and the agent rules (`AGENTS.md`). No code yet.
- 2026-12-20: ADRs 0001–0007 accepted (SvelteKit, Kotlin, GitHub, content-first scanner,
  Tailscale, ratings per work, pluggable translation with downloadable languages).
- 2026-12-20: Toolchain: Rust 1.100.1 + `just` 1.60 in `~/.cargo`/`~/.rustup` (ZFS dataset
  `POOL_main/jupyter/rust`). No Docker in the dev container: images are built by GitHub Actions.
- 2026-12-20: Phase 0 so far: git repo (no commits yet), Cargo workspace (`domain`, `api`,
  `moreader`), `/healthz` + `/api/v1/info`, `openapi.json`, `justfile` (dev/test/lint/openapi/
  fixtures), fixture downloader. `just lint` and `just test` pass.
- 2026-12-20: Phase 0 done locally: `moreader healthcheck` subcommand, Dockerfile (distroless,
  HEALTHCHECK), `compose.yaml` for TrueNAS, CI (`ci.yml`: lint, test, docker build;
  `image.yml`: publish to GHCR), README. The Docker build and CI have not run yet (no Docker
  here, nothing pushed).
- 2026-12-20: Licence: MIT (`LICENSE`).
- 2026-12-20: Pushed to the private repo github.com/turdutra/moreader. First CI run green
  (lint, tests, Docker build) and `ghcr.io/turdutra/moreader:latest` published (private package).
- 2026-12-20: Phase 1, slice 1a: `db` crate (sqlx + SQLite, runtime-checked queries, ADR 0008).
  `Db::open` (WAL, foreign keys, embedded migrations) and `Db::open_in_memory`; migration
  `0001_initial.sql` (users, devices, series, works, authors, work_authors, items, item_files,
  chapters, covers); repositories for users, devices, works/authors and items/files, all tested.
  `moreader` opens `$MOREADER_CONFIG_DIR/moreader.db` (default `/config`) at startup;
  `openapi`/`healthcheck` do not. HTTP API unchanged.
- 2026-12-20: Orchestration: work is split into slices built by delegated agents (Sonnet high)
  in worktrees, reviewed by Opus low; the orchestrator merges to main, runs lint/test, pushes.
- 2026-12-20: Slice 1a review fixes: migration `0002` (libraries table + relative paths, partial
  unique index so missing files free their path, items.work_id RESTRICT, author/series name_key
  with Unicode normalisation, updated_at everywhere, redacted Debug for secrets).
- 2026-12-20: Slice 1e-base: SvelteKit 3 static web client embedded in the binary (`webui`
  crate, SPA fallback, cache headers), TS API types generated from openapi.json.
- 2026-12-20: Slice 1c: accounts (argon2id, opaque device tokens via bearer or HttpOnly cookie,
  CSRF header for cookie writes, first admin via env or /setup, admin user routes, login rate
  limit).
- 2026-12-20: CI fix: web built with Node 24 (npm 10 on Node 22 rejected the peer ranges).
- 2026-12-20: Slice 1b: `scanner` crate (EPUB/audio/PDF metadata, fingerprints v2 that survive
  MP3 re-tagging, multi-disc grouping, panic isolation, memory caps) and `ingest` crate (scan
  report into the DB: moves/renames by fingerprint, missing/reappeared, idempotent).
- 2026-12-20: Slice 1d: library API (libraries admin, works list/search/detail, covers +
  thumbnails, file streaming with Range, path confinement), `MOREADER_LIBRARIES`.
- 2026-12-20: Login limiter hardening from the 1c review (atomic reservation, no lock flush,
  per-IP limit, bounded hashing queue, redacted Debug).
- 2026-12-20: Web security: headers on every response, SvelteKit CSP in hash mode (ADR 0009),
  build fails if the embedded UI is missing.
- 2026-12-20: Metadata providers crate (Open Library, Google Books, Hardcover, Audnexus; scoring)
  ahead of phase 3. Google Books and Hardcover not verified live (no key/token).
- 2026-12-20: Phase 1 complete: scan worker (startup scan, MOREADER_RESCAN_MINUTES, daily purge
  of items missing > 30 days, scan status endpoint), end-to-end test, web pages (setup, login,
  library grid, work page with audio, settings, admin). CI green.


## Next
- In progress (agents, migrations reserved): phase 2 web reader + audio player + progress (0003);
  phase 3 metadata matching + inbox + editing (0004); phase 4 ratings/reviews/reads/stats (0005);
  phase 5 OPDS + KOReader sync with app passwords (0006); phase 1 polish (file-serving TOCTOU,
  canonical roots, thumbnail race, library filter, Playwright browser smoke test).
- After merging: link phase 4 stats to listening_sessions (phase 2), merge endpoint must move
  reviews/reads (phase 3 + 4), link KOReader progress to web progress (phase 2 + 5).
- Then: Android app (phases 6-7; needs JDK + Android SDK in the dev container, ask Arthur).
- Deploy test on TrueNAS deferred to the end (Arthur's choice): needs real dataset paths in
  `compose.yaml` and ghcr.io access (registry login or public package).

## Problems / notes
- Long command output goes to `logs/` (git-ignored).
- Agents share one CARGO_TARGET_DIR (low RAM). Stale-build symptom: impossible unresolved
  imports of workspace crates; fix with `touch server/crates/*/src/lib.rs`.
