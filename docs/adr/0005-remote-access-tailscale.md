# 0005: Remote access through Tailscale

Status: accepted (2026-12-20)

## Decision
Phones and tablets reach the server over Tailscale (already used in the homelab). No port is
opened to the internet. The app stores a server URL (e.g. `http://truenas.tailnet-name.ts.net:8080`
or an HTTPS name from `tailscale serve`).

## Consequences
- Auth must still be solid (accounts, hashed passwords, tokens), but there is no public attack surface.
- Android needs cleartext HTTP allowed for the tailnet host, or use `tailscale serve` for HTTPS
  (preferred, then no cleartext exception is needed).
- A public reverse proxy can be added later without changing the app.
