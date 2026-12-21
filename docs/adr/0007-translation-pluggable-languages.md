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

## Amendment (2026-12-21): phrases, not just words
A single word often means nothing inside an expression ("kicked the bucket", "figure it out").
Decided with Arthur:
- **The reader selects the phrase.** A long-press selects the word and shows the selection
  handles at once; dragging them over several words updates the popup live. The popup looks up
  and translates exactly the selection.
- For a selection the popup shows: the dictionary entry when the selection (or its lemma form,
  e.g. "kicked the bucket" -> "kick the bucket") is an entry of its own (Wiktionary has idioms,
  phrasal verbs and set phrases as entries), otherwise the entries of its words; and a machine
  translation of the selection.
- **No "whole sentence" translation line** (Arthur chose not to include it).
- No automatic guessing of expressions around a single tapped word; no language model.
- Web: dictionary lookups go through the server (the same SQLite dictionaries the app
  downloads). Machine translation on the web is optional, through a self-hosted LibreTranslate
  container the server proxies (`MOREADER_LIBRETRANSLATE_URL`); without it the web shows the
  dictionary only. Android keeps on-device ML Kit (offline). See ADR 0020.

## Amendment (2026-12-21): translation stays on the device
Arthur prefers translation on the phone or tablet itself over running LibreTranslate on the NAS.
The Android app keeps ML Kit as its only translator; the app does not use the server's
LibreTranslate proxy. LibreTranslate stays an optional extra for the web reader only. A failed ML
Kit model download now shows ML Kit's own reason on the Languages screen, so a blocked host or a
Play services problem can be told apart (the first failure on Arthur's Pixel gave no reason).
