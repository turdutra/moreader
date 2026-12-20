# 0002: Android app in native Kotlin + Jetpack Compose

Status: accepted (2026-12-20)

## Decision
The Android app is native Kotlin with Jetpack Compose, using the Readium Kotlin toolkit (reader,
TTS, search, highlights), Media3 (audio, background playback, downloads), Room (local DB) and
WorkManager (downloads, sync). The API client is generated from `openapi.json`.

## Why
- Readium and Media3 are the most complete ready-made reader and player, and both are native.
- Background audio, lock-screen controls, Android Auto and the long-press dictionary popup are
  much easier natively than in a webview.

## Rejected
- Tauri 2 mobile (Rust): background audio and the reader in a webview are hard.
- Flutter: no reader as good as Readium.
- Capacitor (as Audiobookshelf does): works, but it is the most common complaint about that app.
