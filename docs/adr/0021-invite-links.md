# 0021: One-time invite links

Status: accepted (2026-12-21)

## Context
Only an admin can make accounts (`POST /api/v1/users`), so the admin has to choose the new person's
password and send it to them. There is no public sign-up, and there should not be one. The server is
reachable only over the owner's tailnet (ADR 0005), so a link is useful to people who are already
on it.

## Decision
- An admin makes an **invite**: it lasts 1, 7 or 30 days and may carry library access and an age
  limit, in the shape of `PATCH /api/v1/users/{id}` (ADR 0014). Whoever has its link can create
  **one** account, always with the `user` role, with those limits from its first request.
- The **code** is 32 random bytes, base64url (like a session token). Only its SHA-256 is stored
  (`invites.token_hash`, migration `0013`), so it is shown once and a copy of the database is no
  way in. Looking a code up by its hash needs no constant-time comparison: the attacker cannot
  choose the hash.
- The link is `<server>/invite/<code>`. The server answers with the path only; the client puts its
  own address in front, which is the one the admin knows the server by.
- Public API: `POST /api/v1/invite/check {code}` and `POST /api/v1/invite/redeem {code, username,
  password, device_name?}`. The code is in the **body**, so API logs do not have it. Redeem signs in
  exactly like login (token in the body, `moreader_session` cookie). Like login it needs no CSRF
  header; it takes JSON only, which another site cannot send without a preflight.
- Unknown, used, expired and revoked codes get the **same 404**, on both routes, before the name or
  password is looked at. So nothing tells a used invite from one that never existed.
- **One account**: redeem claims the invite with one `UPDATE ... WHERE used_at IS NULL AND
  expires_at > now`, in the transaction that inserts the user. Of two at once, one wins. A taken
  username rolls the claim back and leaves the invite usable.
- **Rate limit** by client address, like the address key of the login limiter: 20 failures (dead
  codes and taken names), then a growing lockout. A success does not clear it, or whoever holds one
  good code could reset it between tries.
- **Admin routes** (`GET/POST /api/v1/invites`, `DELETE /api/v1/invites/{id}`) answer **404** to
  others, unlike the older admin routes (403). A used invite cannot be revoked (`409 invite_used`):
  the admin should learn that the account exists.
- Open invites go with their maker: deleting the admin deletes them (`ON DELETE CASCADE`), and so
  does demoting them.
- Used and expired invites are deleted 30 days later by the daily clean-up.
- **Android**: "I have an invite link" takes a pasted web link, and the web page offers
  `moreader://invite?server=<url>&code=<code>`. The app accepts only http/https servers, shows the
  server it is about to use, asks before plain http, and sends nothing until a button is pressed.

## Rejected
- **Open sign-up with a toggle**: anyone on the tailnet, at any time, and nothing limits what they
  see.
- **Short codes to type** (like the setup code): an invite is valid for days and reachable by
  anyone on the network, and it travels as a link anyway.
- **The code in the URL of the API** (`GET /invite/{code}`): it would end up in proxy logs.
- **HTTPS App Links** for Android: a self-hosted host cannot be verified at build time.
- **Reusable or multi-use invites**: one link per person says who used what.
- **Choosing the role**: an admin account is made by an admin, by hand.

## Security notes
- **The link is the secret.** Whoever reads it first gets the account: send it over a channel the
  person reads. The admin's list shows which name used it.
- The web link has the code in its **path**, so the browser's history and a reverse proxy's access
  log record it when the page is opened. The code is dead after its one use; the server sends
  `Referrer-Policy: same-origin` and the page asks for `no-referrer`.
- A `moreader://` link can be claimed by another app on the phone that registers the same scheme,
  which would then see the code. Pasting the web link avoids that.
- A malicious `moreader://` link can name any server. The app sends nothing on its own, shows the
  address before the account form, and never sends another server's token there. It can still get a
  user to type a new password into someone else's server: use a new password, as the form asks.
- A reset password or "sign out all devices" of an admin does not revoke their invites. After a
  compromised admin account, check the list on the Admin page.
- The username check of redeem tells a holder of a valid invite whether a name exists. Admins can
  already list names; for others it costs a password hash per try and counts towards the rate limit.
