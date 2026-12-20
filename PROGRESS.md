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

## Next
- Arthur: review, then first commit; create the GitHub repo and push (the image workflow then
  publishes `ghcr.io/<owner>/moreader`); set the owner and dataset paths in `compose.yaml`.
- Decide the licence (MIT is set as a placeholder in `server/Cargo.toml`).
- Phase 1: `db` crate (sqlx + SQLite, migrations), `scanner` crate (fingerprints, EPUB/audio
  metadata, grouping), login, web list of books with covers.

## Problems / notes
- Long command output goes to `logs/` (git-ignored).
