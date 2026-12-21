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
- A large library may need a higher `mem_limit` while the scanner holds covers in memory.
- The server can still open network connections (metadata providers, mail), the LAN included.
- Still unpinned: the Rust `stable` toolchain in CI, the BuildKit and SBOM scanner images, the GitHub
  runner and Android SDK. No Gradle dependency verification, and images are not signed (cosign).
- A new advisory can turn CI red without any change here. That is the point; an accepted one goes
  into `deny.toml` with its reason.
