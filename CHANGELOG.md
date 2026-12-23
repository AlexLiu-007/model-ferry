# Changelog

## Unreleased

### Added

- Rust workspace with `gateway`, `backend` (`mf-admin`), `mf-config`, `mf-store`, `mf-obs`.
- Env configuration with required `DB_PRIMARY_URL`, optional replica, migration toggle and pool sizing.
- PostgreSQL read/write pools via `DbPools` with replica fallback warning.
- Embedded sqlx migrations serialized by a PostgreSQL advisory lock, plus `mf-admin migrate`.
- `GET /livez` and `GET /readyz` health endpoints with database readiness checks.
- Unified error envelope, request ID middleware and 404/405 fallbacks.
- Graceful shutdown on Ctrl+C and SIGTERM.
- Initial `admin_users`, `admin_sessions` and `audit_logs` migration.
- `.env.example`, README, Dockerfile and CI workflow.
