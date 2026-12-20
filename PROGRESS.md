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

## Next
- In progress (agents): 1b-core scanner crate; 1d library API (libraries, works, covers, file
  streaming with Range); web review fixes (security headers/CSP, ADR 0009); metadata providers
  crate (phase 3 early); Opus review of 1c.
- Then: wire scanner into db + ScanTrigger, web library pages + login, phase 1 deploy test.
- Arthur: set the real dataset paths in `compose.yaml`. The GHCR package is private, so TrueNAS
  needs a registry login for ghcr.io (token with `read:packages`) to pull it.

## Problems / notes
- Long command output goes to `logs/` (git-ignored).
- Agents share one CARGO_TARGET_DIR (low RAM). Stale-build symptom: impossible unresolved
  imports of workspace crates; fix with `touch server/crates/*/src/lib.rs`.
