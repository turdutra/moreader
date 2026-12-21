# 0022: Identify for everyone

Status: accepted (2026-12-21). Amends [ADR 0014](0014-personal-organisation-and-access.md), which
left all metadata editing to the admin.

## Context
"Identify" (search the metadata providers, pick the right book, apply it) was for admins only and
only in the web client. Arthur wants every reader to be able to fix a book that was identified
wrongly or not at all, from the web and from the Android app. The library is shared, so this lets
one user change what everyone sees.

## Decision

### A permission, on by default
- `users.can_identify` (migration `0014`), on for every user, the existing ones included. An admin
  turns it off in Admin → Users, next to the access settings (`PATCH /users/{id} {can_identify}`).
  Admins always may, whatever the column says.
- It is a permission to change, not a rule about what is seen. **Which** books it applies to is
  decided as everywhere else (`db::access`, ADR 0014).
- `db::access::Access::may_identify()` is the one test; `IdentifyUser` is the route guard.

### What it covers
| | who |
| --- | --- |
| `GET /works/{id}/match` (stored candidates), `GET /works/{id}/candidates`, `GET /candidates/cover`, `POST /works/{id}/apply`, `POST /works/{id}/no-match` | may identify, and can see the work |
| the "needs review" badge, `WorkSummary.needs_review`, the `match_state` filter | may identify |
| editing single fields, uploading a cover, merge, split, `POST /works/{id}/match` (match again), set-aside files | admin only |

- Without the permission, or for a work the user cannot see, the routes above answer **404**, with
  the same message as for a work that does not exist.
- Applying a candidate works as it did for the admin: fields a person edited (locked) stay.
- "Match again" stays with the admin: it applies a candidate that no person picked.
- In `GET /works/{id}/match` a user sees only the items of their libraries, file names without
  folders, and no set-aside files.
- `GET /works/{id}/candidates` takes an `isbn` too, looked up before the title and author search.

### Who did it
The last candidate a person applied is recorded on the work (`works.last_identified_by`,
`last_identified_at`) and logged. Admins get `identified_by` and `identified_at` in the work
detail and see "Identified by <user> · <date>". A deleted account leaves the date. There is no
history of earlier identifications and no undo: an admin corrects a bad one by identifying or
editing again. "No match" is logged but not recorded on the work, since nothing was identified,
and "match again" records nobody, since no person picked the candidate.

The record is written in the same transaction as the changed fields and the match state, and the
cover is downloaded after it, in a task of its own: a dropped connection can neither leave a change
without its record nor keep the cover from arriving.

### Provider quotas
The providers have quotas that the whole server shares. So in any 5 minutes each user, admins
included, can make at most 30 candidate searches, apply 20 candidates and have 300 candidate
covers fetched that are not cached (`429 rate_limited` with `Retry-After`; three separate
budgets). The existing provider cooldown is unchanged.

A provider's error can quote the start of its answer. Only admins see that; everyone else gets
"<provider>: unavailable", and the detail is in the server log.

### Clients
- Web and Android show "Identify…" in the book's one gear menu, in the part everyone has.
- Android: online only, nothing is queued; offline the entry is disabled and says why. Covers keep
  their address when they change, so the app drops the old image after applying. Other devices
  keep showing their cached cover until their image cache lets it go, as for any cover change.

## Consequences
- One user's mistake shows for everyone. Turning the permission off stops further changes; it does
  not undo earlier ones.
- A shared smart folder with a `match_state` filter now shows its books to users who may identify.
