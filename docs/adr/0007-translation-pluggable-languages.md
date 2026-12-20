# 0007: Translation and dictionaries are pluggable; users download languages

Status: accepted (2026-12-20)

## Decision
- The Android app has `Translator` and `Dictionary` interfaces. Nothing in the UI knows which
  engine is behind them.
- First translator: ML Kit on-device translation (offline, about 30 MB per language, many
  languages including Portuguese). Bergamot (open source, no Google Play services) can be added
  later as a second implementation.
- Dictionaries: built by the server from Wiktionary data (kaikki.org) into one SQLite file per
  language; the app downloads them. The same data gives word-level translations.
- A "Languages" screen lets each user download and delete dictionaries and translation models.
  No language is built in or hard-coded.
- First pair to build and test: English → Portuguese.

## Why
Arthur mostly needs English → Portuguese, but other users (and later needs) differ.

## Consequences
ML Kit does not work on phones without Google Play services; the Bergamot implementation would fix that.
