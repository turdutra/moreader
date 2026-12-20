# 0001: Web UI in TypeScript + SvelteKit (static build)

Status: accepted (2026-12-20)

## Decision
The web client is written in TypeScript with SvelteKit, built with the static adapter, and embedded
in the Rust server binary. No server-side rendering, no Node.js at runtime.

## Why
- The best ebook readers are JavaScript: foliate-js, Readium ts-toolkit, PDF.js.
- AI tools write TypeScript/Svelte UI code far more reliably than Leptos/Dioxus code.
- Static files cost no server RAM; Svelte bundles are small for phone/tablet browsers.

## Rejected
- Leptos/Dioxus (Rust/WASM): same server cost, but readers need JS interop, bigger bundles,
  less help from AI.
- SvelteKit with SSR: needs a Node.js process (50–150 MB) for no benefit in a private app.
