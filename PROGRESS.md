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

## Next
- Arthur: set the real dataset paths in `compose.yaml`. The GHCR package is private, so TrueNAS
  needs a registry login for ghcr.io (token with `read:packages`) to pull it.
- Phase 1: `db` crate (sqlx + SQLite, migrations), `scanner` crate (fingerprints, EPUB/audio
  metadata, grouping), login, web list of books with covers.

## Problems / notes
- Long command output goes to `logs/` (git-ignored).
