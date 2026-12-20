# 0003: Code on GitHub, images on GHCR

Status: accepted (2026-12-20)

## Decision
The repository is on GitHub (private is fine). GitHub Actions runs CI (fmt, clippy, tests,
OpenAPI check, Android build) and publishes Docker images to `ghcr.io`. TrueNAS pulls the image
from there.

## Why
Free CI and image hosting with no extra service to run in the homelab.

## Rejected
Self-hosted Forgejo: possible later, but it needs its own runners and registry.
