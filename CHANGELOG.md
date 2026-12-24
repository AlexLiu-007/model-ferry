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
- REQ-004 admin authentication configuration: required redacted `JWT_SECRET` (minimum 32 characters), `JWT_TTL_SECONDS` (default 28800, positive), and all-or-none `ADMIN_SEED_USERNAME`/`ADMIN_SEED_EMAIL`/`ADMIN_SEED_PASSWORD` validation with fail-fast errors naming variables.
- REQ-004 seed administrator on `mf-admin` serve after migrations: only on an empty `admin_users` table with complete seed variables, Argon2id PHC password hash, original-case email, `role=admin`, `status=active`, transactional `admin_seeded` audit; idempotent across restarts, skipped when unconfigured or non-empty, never run by `migrate`.
- REQ-004 admin auth API under `/api/admin/v1/auth`: `POST /login` (username or case-insensitive email, HS256 JWT with `jti`/`iss=model-ferry`, `admin_sessions` row and `login_success` audit in one transaction), `GET /me` (signature/expiry plus live primary session and active-account checks), `POST /logout` (204, revokes only the current session with `logout` audit).
- REQ-004 unified auth errors (`invalid_request` 400, `invalid_credentials` 401, `account_disabled` 403, `unauthorized` 401, `internal_error` 500) with request IDs and no password, JWT secret or token in logs, responses or audit details.
- REQ-005 admin frontend workspace under `frontend/` with npm workspaces, `apps/admin` (React 19 + TypeScript + Vite + Ant Design + React Query + React Router + dayjs), and business-free `packages/shared-http`, `packages/shared-ui`, `packages/shared-utils`; root scripts `dev:admin`, `preview:admin`, `build:admin`, `typecheck`, `lint`, `test:admin`.
- REQ-005 admin login and session loop: `/login` form with backend `error.message` feedback plus error code/request ID, `mf_admin_token` storage, `/auth/me` session restore before protected routes render, redirect guards, login/logout through `AuthContext`, unified 401 handling, and logout that clears token, user and React Query cache even when the request fails.
- REQ-005 admin shell: collapsible Ant Design `AdminLayout`, eight navigation entries with seven “开发中” placeholder routes, user dropdown with logout, Dashboard welcome with four `--` statistic cards and “运营管理端建设中”, zh-CN locale, 404 page, configurable Vite `/api` proxy and `VITE_API_BASE_URL`.
- REQ-005 frontend tooling and docs: ESLint flat config (typescript-eslint, react-hooks, no-console, no-debugger, no-explicit-any), strict `tsc --noEmit`, three Vitest + Testing Library tests mocking `fetch`, `frontend/README.md`, `apps/admin/.env.example`, `.gitignore` exclusions and `package-lock.json`.
- REQ-013 automatic initial super administrator: on `mf-admin serve` after migrations, an empty `admin_users` table creates `admin` with `role=super_admin`, `status=active`, display name `超级管理员`, default email `admin@model-ferry.local`, an Argon2id PHC password hash, and a transactional `admin_seeded` audit (`detail.source=auto_init`); idempotent across restarts and concurrent replicas, skipped for non-empty tables, and never run by `migrate`.
- REQ-013 optional `ADMIN_INITIAL_USERNAME`/`ADMIN_INITIAL_EMAIL`/`ADMIN_INITIAL_PASSWORD` overrides with built-in defaults and fail-fast validation; the previous `ADMIN_SEED_*` variables were removed, the startup log prompts changing the default password without logging it, and the admin API exposes no self-registration routes.
- REQ-014 administrator account management backed by `super_admin` RBAC: `GET/POST /api/admin/v1/admin-users` (paged/keyword listing that always hides built-in `admin`, stable `created_at DESC, id ASC` ordering, Argon2id creation with validation, reserved-name `400 invalid_request`, duplicate username/case-insensitive email `409 conflict`), `PATCH /api/admin/v1/admin-users/{id}` (display name/email/role/status updates, built-in target `404 not_found`, self role/status `400 cannot_modify_self`, explicit `updated_at`), `POST /api/admin/v1/admin-users/{id}/reset-password` (revokes all target sessions), and `POST /api/admin/v1/auth/change-password` for any authenticated administrator (revokes other sessions while keeping the current one); unified `forbidden`(403)/`conflict`(409)/`cannot_modify_self`(400) error codes, transactional `admin_user_created`/`admin_user_updated`/`admin_password_reset`/`admin_password_changed` audits without secrets, no new migration or dependency.

- REQ-015 admin frontend administrator account management and password change: `/admin-users` route and sidebar entry visible only to `super_admin` with a 403 Result for other administrators and no account-list request, server-side paged/keyword list (default `page=1&page_size=20`, page sizes 10/20/50/100), create/edit modals with backend-aligned validation and error message/code/request_id display, enable/disable confirmation, reset-password modal, and a top-bar `修改密码` modal for all authenticated administrators that keeps the current session; admin API/type additions and six Vitest admin tests.

### Fixed

- BUG-001: the shutdown timeout now starts only after Ctrl+C/SIGTERM; a running server no longer exits on its own. Drain timeout is configurable (`SHUTDOWN_TIMEOUT_SECS`, default 25s) and a timed-out drain still exits 0.
- BUG-002: `.dockerignore` excludes `.env` and `.env.*` (keeping `!.env.example`) so local credentials never enter the Docker build context.
- BUG-003: top-level fatal errors render the source chain once with credentials redacted instead of repeating the same message.
- BUG-004: `mf-store` now tracks `backend/migrations` from `build.rs`, so adding, changing or removing a migration triggers recompilation of the crate and its embedded migration set on the next ordinary build. `run_migrations` verifies `_sqlx_migrations` against the embedded versions and fails fast (non-zero `migrate` exit, aborted startup) on missing, failed or binary-unknown versions, logging applied versions on success.
- BUG-005: `.gitattributes` enforces LF for SQL, Rust, TOML, Markdown, YAML, JSON, shell files and Dockerfiles; migration files were renormalized and checked out as LF so sqlx checksums match across Windows and Linux. CI rejects CRLF in `backend/migrations/*.sql`, and README documents the local checksum baseline rebuild.
