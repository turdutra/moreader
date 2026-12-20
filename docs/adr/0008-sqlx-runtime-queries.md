# 0008: sqlx queries are checked at run time, by tests

Status: accepted (2026-12-20)

## Context
PLAN.md first said "`sqlx` (checked at compile time)". That means the `query!` macros, which need
a live `DATABASE_URL` or a committed offline cache (`.sqlx/`) at build time. Both add friction for
CI, the Docker build and AI maintainers: a forgotten `cargo sqlx prepare` breaks the build in ways
unrelated to the change.

## Decision
- The `db` crate uses `sqlx::query` / `query_as` with `FromRow` (checked when the query runs), never
  the compile-time macros. No `DATABASE_URL`, no `.sqlx/` cache.
- To make up for it, every repository function has a test in `server/crates/db/tests/` that runs
  against a real SQLite database with the real migrations. A query without a test is not done.
- Migrations are embedded with `sqlx::migrate!` and applied by `Db::open`.

## Consequences
- A typo in a column name shows up when the test runs, not when the code compiles. `just test` is
  therefore required before finishing (AGENTS.md already says so).
- The compile-time macros can still be adopted later for hot paths if this proves too loose.

## Rejected
- `query!` macros with an offline cache: the cache must be regenerated after every query or schema
  change, and CI fails far from the cause when it is stale.
- An ORM (SeaORM, Diesel): one more layer to learn for a schema this small.
