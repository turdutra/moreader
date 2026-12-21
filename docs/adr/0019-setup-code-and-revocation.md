# 0019: A setup code for the first admin, and ways to revoke access

Status: accepted (2026-12-21)

## Context
`POST /api/v1/setup` was the only unauthenticated write: until an admin existed, whoever reached
the port first could become one, again after every lost or emptied database. And an admin had no
answer to a forgotten password or a lost phone short of deleting the account with its history.
Session rows of devices that never came back stayed for ever.

## Decision
- A server that starts with no users (after `MOREADER_ADMIN_USER` / `_PASSWORD` were applied) makes
  a random code (12 characters from 31, about 59 bits), logs it once and writes it to
  `<config>/setup-code.txt` (mode 0600). `/setup` requires it. It is compared in constant time,
  wrong codes are rate-limited per address, and a successful setup forgets it and deletes the file.
  It lives in memory only: each start makes a new one, and a server without one refuses setup.
- Whoever can read the container's log or the config dataset controls the server anyway, so that is
  the right circle to show it to.
- An admin can set another user's password (all their sessions end) and sign another user out; both
  optionally revoke their app passwords. A user can sign out all their devices. Each is logged.
- App passwords survive password changes, resets and sign-outs unless revocation is asked for:
  they are set up by hand on e-readers, never open the web account (ADR 0011), and are listed and
  revocable one by one.
- Idle session rows are deleted at startup and daily. App passwords expire only if
  `MOREADER_APP_PASSWORD_MAX_IDLE_DAYS` is set: an e-reader left in a drawer for a season should
  not stop working by default.

## Rejected
- A setup token from an environment variable: one more secret to choose and to remember to remove;
  `MOREADER_ADMIN_USER` / `_PASSWORD` already serves those who configure in advance.
- A global limit on wrong setup codes: anyone could then lock the owner out of the setup.
- A forced password change after a reset: needs a session state that every client would have to
  handle. The web client asks the admin to tell the user.

## Consequences
- `SetupRequest` has a required `setup_code`: scripts that call `/setup` must send it.
- An only admin who forgets their password still has no way back in from the outside.
