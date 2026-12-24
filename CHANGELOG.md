# Changelog

## Unreleased

### Added

- Rust workspace with `gateway`, `backend` (`mf-admin`), `mf-config`, `mf-store`, `mf-obs`.
- Env configuration with required `DB_PRIMARY_URL`, optional replica, migration toggle, pool sizing and `SHUTDOWN_TIMEOUT_SECS`.
- PostgreSQL read/write pools via `DbPools` with replica fallback warning.
- Embedded sqlx migrations serialized by a PostgreSQL advisory lock, plus `mf-admin migrate`.
- `GET /livez` and `GET /readyz` health endpoints with database readiness checks.
- Unified error envelope, request ID middleware and 404/405 fallbacks.
- Graceful shutdown on Ctrl+C and SIGTERM.
- Initial `admin_users`, `admin_sessions` and `audit_logs` migration.
- `.env.example`, README, Dockerfile and CI workflow.
- Modular `backend/src` layout (`main`/`lib`/`state`/`bootstrap`/`api`/`modules`) and `backend/README.md`.
- Separate `admin`, `portal` and `gateway` API surfaces with independent routers mounted at `/api/admin/v1`, `/api/portal/v1` and `/internal/gateway/v1`; `/livez` and `/readyz` stay at the root.
- `shutdown_timeout_starts_only_after_signal` regression test for the server lifecycle.
- Schema comments for `admin_users`, `admin_sessions` and `audit_logs` (3 table comments and 23 column comments) via the new `0002_schema_comments.sql` migration; the applied `0001_admin_foundation.sql` is unchanged.
- Schema comment convention in `backend/README.md`: new tables/columns must ship `COMMENT ON` Chinese descriptions in the same migration, applied migrations are immutable, and missing comments are defects (ADR-001 §11.4).
- `admin_users.email` via `0003_admin_users_email.sql`: `text NOT NULL`, original casing preserved on storage, case-insensitive uniqueness through a `lower(email)` unique index, `^\S+@\S+$` shape CHECK rejecting whitespace/missing `@`, and a Chinese column comment (24/24 column comments); `0001`/`0002` are unchanged.

### Fixed

- BUG-001: the shutdown timeout now starts only after Ctrl+C/SIGTERM; a running server no longer exits on its own. Drain timeout is configurable (`SHUTDOWN_TIMEOUT_SECS`, default 25s) and a timed-out drain still exits 0.
- BUG-002: `.dockerignore` excludes `.env` and `.env.*` (keeping `!.env.example`) so local credentials never enter the Docker build context.
- BUG-003: top-level fatal errors render the source chain once with credentials redacted instead of repeating the same message.
- BUG-004: `mf-store` now tracks `backend/migrations` from `build.rs`, so adding, changing or removing a migration triggers recompilation of the crate and its embedded migration set on the next ordinary build. `run_migrations` verifies `_sqlx_migrations` against the embedded versions and fails fast (non-zero `migrate` exit, aborted startup) on missing, failed or binary-unknown versions, logging applied versions on success.
- BUG-005: `.gitattributes` enforces LF for SQL, Rust, TOML, Markdown, YAML, JSON, shell files and Dockerfiles; migration files were renormalized and checked out as LF so sqlx checksums match across Windows and Linux. CI rejects CRLF in `backend/migrations/*.sql`, and README documents the local checksum baseline rebuild.
