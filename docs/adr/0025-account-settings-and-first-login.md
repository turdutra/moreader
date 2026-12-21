# 0025: Account settings and the first-login setup

Status: accepted (2026-12-21)

## Context
The language, the light or dark theme, the language to translate into and the dictionaries were
chosen on each device. Arthur wants them stored with the account: a new phone or another browser
uses them at once, and a new account is asked for them once.

## Decision
- **Stored per account** (`user_settings`, migration 0017): `ui_language` (`system`, `en`,
  `pt-BR`), `appearance` (`system`, `light`, `dark`), `translation_target` (a language code),
  `dictionaries` (the codes wanted on the account's devices) and `setup_done`.
- **"Never chosen" is `null`**, not `system`: a device then keeps what it does on its own. An
  upgrade therefore changes nothing for anyone until they choose.
- **Existing accounts count as set up** (the migration marks them); accounts made later are not,
  including the first admin of a new server.
- **Routes:** `GET` and `PATCH /api/v1/me/settings`, your own only (no route takes a user id). The
  same object is in every answer of `GET /api/v1/me/changes`, whole, so the app learns of changes
  with its normal sync.
- **First-login setup:** one screen on web (`/welcome`) and Android, shown while `setup_done` is
  false. Language and appearance apply while they are picked. "Continue" saves everything, and on
  Android starts the downloads of the ticked dictionaries; "Skip" puts the preview back and only
  sets `setup_done`.
- **Applying:** at sign-in and at start (web), or at sign-in and with every sync (Android). The app
  applies a value only when the account's differs from what it last saw, so a choice made in the
  phone's own language settings stays until the account changes. localStorage (web) and the device
  preferences (Android) remain what is used before signing in and offline.
- **Offline:** a change is applied at once and sent later (the Android outbox; on the web, at the
  next start).
- **Dictionaries** are a wish list, not a mirror: devices do not download or delete by themselves.
  Downloading or deleting one on the Android Languages screen adds it to or takes it off the list,
  and another device marks the listed ones it does not have. Translation models are not in the list
  (they are per device, on the Languages screen).

## Consequences
- The settings are small and last-write-wins per field. Two devices changing the same field while
  offline: the one sent later wins.
- A browser shared by two accounts that never chose keeps the previous user's local theme and
  language.
- On Android the in-app appearance is applied by the app's theme; the system's splash screen still
  follows the phone.
