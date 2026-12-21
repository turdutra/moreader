# 0018: Deployment and supply chain defaults

Status: accepted (2026-12-21)

## Threat model
moreader runs on a home NAS, reached over Tailscale (ADR 0005), for a few family users. The books it
reads come from the internet. In order of likelihood, what goes wrong is:

1. a hostile or corrupt file in a library makes a parser misbehave;
2. an ordinary mistake in deployment (port open on the LAN, running as root, an unwanted update);
3. a compromised dependency or CI action;
4. a malicious family member or tailnet device (handled by authentication and `db::access`).

Not covered: a compromised NAS, TrueNAS or Tailscale account, and physical access.

## Decision
**Container** (Dockerfile, compose.yaml):
- distroless (Debian 13), only the server binary added, no shell; unprivileged user in the image
  (65532), `568:568` in compose for the TrueNAS datasets;
- read-only root filesystem, `/config` writable, a small tmpfs `/tmp` (SQLite temporary files), the
  libraries mounted read-only;
- all capabilities dropped, `no-new-privileges`, memory and process limits;
- the port on loopback behind `tailscale serve` (or on the Tailscale address), never on every
  interface; the image pinned to a release tag, updated by hand.

**Build and CI:**
- GitHub Actions pinned to commit SHAs, base images pinned by digest, the `just` and `cargo-deny`
  versions fixed; Dependabot moves the pins weekly, a week after a release at the earliest (the two
  tool versions in `ci.yml` and `just audit` are raised by hand);
- the workflow token only reads; only the image publishing job may write packages;
- release APKs are signed by a job of their own that runs on pushes to `main` only and executes
  nothing from the repository; the key lives in the `android-signing` environment;
- `cargo deny` (advisories, licences, bans, sources; `deny.toml`) and `npm audit` run in CI and as
  `just audit`;
- published images carry a provenance attestation and an SBOM;
- CI starts the built image with compose.yaml's hardening and waits for it to be healthy.

## Why
A parser bug should cost the container, not the NAS, and should find nothing to write to or run.
A moved tag or a bad dependency should not be able to take the signing key or replace the image
without a change that shows up in this repository.

## Rejected
- Publishing on `0.0.0.0` for a LAN without TLS: passwords and tokens would cross it in clear.
- `latest` in compose.yaml: an update then happens by accident and cannot be undone.
- A shell or debug tools in the image.

## Consequences and what is left open
- A first install needs a `v*` tag, and either `tailscale serve` or an edit of `ports`.
- The server can still open network connections (metadata providers, mail), the LAN included.
- Still unpinned: the Rust `stable` toolchain in CI, the BuildKit and SBOM scanner images, the GitHub
  runner and Android SDK. No Gradle dependency verification, and images are not signed (cosign).
- A new advisory can turn CI red without any change here. That is the point; an accepted one goes
  into `deny.toml` with its reason.

## Memory (amendment, 2026-12-21)

The target is under 100 MB idle, with scans and page serving bounded.

**Decisions**
- `MALLOC_ARENA_MAX=2` in the image. glibc otherwise keeps a pool per thread and rarely gives memory
  back. No other allocator: the variable does the job without a dependency full of `unsafe`.
- The runtime has at most 4 worker threads and 32 blocking threads (tokio's default is 512).
- SQLite: at most 5 connections with 2000 KiB of page cache each, no memory mapping.
- A page is at most 32 MiB. At most 4 are held in memory to be sent or scaled and 2 are decoded at
  once; cached pages are streamed from disk. A decode may need 88 MiB (compressed bytes + decoded
  image + the decoder's own copy + the scaled image), worked out from the header; a page that needs
  more is sent unscaled. Scaling is an area average written here, because `image::imageops::resize`
  keeps an intermediate of source width × target height at 16 bytes a pixel.
- One solid archive is extracted at a time, never writing more than the page cache may hold.
- `mem_limit` stays 1 GiB: normal use is far below it, and the decoder dictionary of a 7z or RAR
  comic (at most 256 MiB, in a scan and in one extraction) is the big item left.

**Measured** (x86-64, glibc; release build)

| | before | after |
|---|---|---|
| One 6000 × 9000 page at `width=1200`, peak growth | 321 MB | under 1 MB (sent unscaled) |
| One 4000 × 6000 JPEG at `width=1200` | 178 MB | 68 to 74 MB |
| Eight such requests at once (the worst of three pages) | 827 MB | 140 to 190 MB |
| RSS after 96 page resizes, server with 300 books and 4 large comics | 604 MB (91 with 2 arenas) | 62 MB |
| Peak during those | 934 MB (553 with 2 arenas) | 247 MB |
| Idle after the startup scan of the fixtures | 14 MB | 14 MB |

**The gate** (`just rss-check`, CI job `memory`; scripts/rss-check.sh):
- the server on the fixtures: `VmHWM` when the startup scan has finished under **80 MB** (measured
  29), `VmRSS` after signing in, listing and fetching every cover under **100 MB** (measured 34 to
  43, the target itself);
- the page benchmark (`server/crates/api/tests/page_memory.rs`): one large page under 100 MB, eight at
  once under 300 MB, under 100 MB kept afterwards.

The fixtures library is small, so the first gate catches a changed baseline (threads, allocator,
something loaded whole at startup), not growth with the size of a library; the scanner's own
memory tests (`ingest/tests/memory.rs`, `scanner/tests/*_memory.rs`) cover that.

## App updates (amendment, 2026-12-21)

The Android app is side-loaded, so it updates itself from this repository's GitHub releases.

**Decisions**
- The app asks `api.github.com` for the latest release, at most once a day when it starts and when the user asks,
  and downloads the APK from GitHub. No account, no identifier: GitHub sees the phone's IP address and
  `User-Agent: moreader-android/<version>`. This adds nothing else to what leaves the device (ML Kit's own traffic,
  ADR 0007, is as before).
- An APK is installed only if it matches the SHA-256 that GitHub lists for the asset, is `app.moreader`, is signed
  with the certificate of the installed app and has a higher `versionCode`; Android then checks the signature again
  and asks the user. The digest guards the transfer; the signature guards against a tampered release, since the key
  is only in the `android-signing` environment.
- `versionName` and `versionCode` come from the release tag.

**A rotated signing key** (APK signature scheme v3 lineage) is refused: the app compares the certificates the two
APKs are signed with now, not their history. Changing the key means users install that release by hand.

**Downloads** come only over https from `github.com` and `*.githubusercontent.com`, redirects included, and a release
is published only once its APKs are attached.

**Not covered:** whoever holds the signing key (or can push a `v*` tag and get it signed) can ship an update that
users are offered; as before, that is what protecting the repository and the environment is for.
