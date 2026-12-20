# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Repository Guidance

Read root `AGENTS.md` before changing code, then the nearest child `AGENTS.md` for the area being changed. Child DOX lives under `apps/api/`, `apps/web/`, `apps/worker/`, `apps/android-reader/`, `packages/shared/`, `prisma/`, `DataSekolah/generator-tanda-pengenal/`, and `Data Akun/generator-tanda-pengenal/`. Architecture decisions belong in `docs/adr/`. No Cursor or Copilot rule files are present.

`AGENTS.md` is the detailed contract source; this file is the orientation layer (commands, big-picture architecture, and high-risk boundaries). Prefer Codebase Memory project `SIAB1` (this SIAB2 root) for structural search after indexing.

The working tree may contain unrelated local or production-reconciliation work. Preserve it. Production files under `/opt/schoolhub/current` are deployed-runtime reference, not Git history. Never replace repository state wholesale from that directory.

### Working constraints

- Keep changes small and reviewable; do not alter unrelated user changes.
- Do not delete files unless explicitly requested.
- Do not read, print, commit, or store secrets, tokens, API keys, `.env` contents, private keys, keystores, build artifacts, local reports, or private student data.
- Do not commit, push, force-push, tag, release, or deploy without explicit instruction.
- Production services need configured PostgreSQL/Redis; treat ops/UAT/deploy/backup scripts as manual-only unless authorized.
- ADRs for major decisions go under `docs/adr/`. Stryker is manual-only per `docs/adr/0001-local-quality-gates.md`.

## System Overview

SchoolHub e-Hadir is MAN 1 Rokan Hulu's attendance system. Production flow combines authenticated administration, teacher classroom attendance, smart-card or QR gate and prayer scans, scheduled reconciliation, reporting, audit logging, and Android reader provisioning.

### Runtime and source boundaries

- `apps/api/`: NestJS 11 API. Bootstrap `src/main.ts`; module assembly `src/app.module.ts`.
- `apps/web/`: React 18.3, Vite 8, Tailwind 3. Flow `src/main.tsx` → `src/App.tsx` → shell `src/app/SchoolHubApp.tsx` (`BrowserRouter`). HTTP client hotspot: `src/app/api/apiFetch`.
- `apps/worker/`: Node.js + BullMQ. `src/index.js` schedules Redis-backed repeatable `auto-missed` and `reconciliation` jobs and calls signed internal API endpoints.
- `apps/android-reader/`: Kotlin, Jetpack Compose, CameraX, ML Kit, Retrofit/OkHttp, Room, Android Keystore. Shell: `MainActivity.kt`.
- `packages/shared/` (`@schoolhub/shared`): public `ROLES`, `CAPABILITIES`, `ROLE_CAPABILITIES`, `API_ERROR_CODES`, `hasCapability`. Dual ESM/CJS + `index.d.ts` must stay synchronized with Prisma `Role` and API auth.
- `prisma/`: PostgreSQL schema, migrations, fixtures, TypeScript seed. PostgreSQL is system of record; Redis backs cache and BullMQ.
- `DataSekolah/generator-tanda-pengenal/`: production identity-card generator source. Vite build must be copied into `apps/web/public/id-card-generator/` before web deploy (no root sync script).
- `Data Akun/generator-tanda-pengenal/`: separately maintained account-card generator; not established as production bundle source.
- `ops/` and `scripts/`: Docker, Caddy/Nginx, systemd, deployment, backup, security, migration, UAT, validation.
- `tools/apk-builder/`: Android distribution tooling.
- `docs/`: architecture specifications, runbooks, SOPs, and ADRs (`docs/adr/`).

Root npm workspaces include only `packages/*`. API, web, worker, Android, and both generators are separate build roots.

## Architecture and Data Flow

### Attendance domain

1. Gate smart-card or QR scans create `GateLog` records (business date, direction, reader/device identity, dedup fields, signed-request metadata).
2. Prayer-mode scans create `PrayerAttendanceLog` records.
3. Teachers record class attendance as `StudentAttendance` and `TeacherSessionPresence`. Students do not self-submit classroom attendance.
4. `Session` and `SessionRoster` preserve effective roster snapshots; scheduling moves sessions through `SCHEDULED` → `OPEN` → `CLOSED` or `MISSED`.
5. BullMQ worker jobs call internal API ops that mark missed sessions and reconcile gate/class evidence into `ReconciliationFlag` records.
6. Sensitive mutations create append-only, hash-chained `AuditEntry` records. Transactional `OutboxEvent` supports event delivery. Do not assume the proposed general SSE design in `docs/ADR_SSE_EVENT_STREAM.md` is fully implemented.

### QR credential and card flow

The API is authority for official QR credentials. It creates opaque `schoolhub:qr:v1:` payloads, stores hash + encrypted ciphertext, revokes replaced credentials, and audits generation/rotation. The production generator fetches canonical official card DTOs from API export endpoints and must refuse production output containing fallback QR data. Browser-generated identities or claims are untrusted.

Nginx protects `/id-card-generator/` and `/admin/master-data/id-card-generator/` via `auth_request /api/v1/internal/access/id-card-generator`; API allows only `ADMIN_TU`, `DEVELOPER`, and `OPERATOR_IT`. Coordinate generator source, copied bundle, web deployment, Nginx, and API access checks when this boundary changes.

Student cards show NISN and NKD as separate values and preserve the opaque active QR payload. Private batch output belongs only in ignored `Data Akun/simpanakun/<class>/` (directory mode `700`, PNG mode `600`).

### Android reader trust boundary

Production Android scans use `POST /api/v1/attendance/qr-reader-scan`. `POST /api/v1/attendance/qr-scan` is legacy authenticated manual flow and must not receive Android reader traffic.

Server-pinned production targets: `READER_IDENTITY_01`, `READER_GATE_PRAYER_01`, `READER_GATE_PRAYER_02` (live `GATE_IN` / `GATE_OUT` / `MUSHOLA`; `CHECK_ONLY` is read-only uji coba). Reader identity and allowed modes remain server-controlled; never offer local override. Provisioning uses one short-lived, one-time activation code per target. Home UI shows separate gate-in, gate-out, mushola, and check-only buttons when allowed; legacy combined `GERBANG` is never selectable.

Each request includes device ID, timestamp, nonce, body hash, and HMAC-SHA256 signature. API verifies activation, replay window, body integrity, app policy, credential state, user state, and scan mode. Android stores the reader secret in Keystore-backed encrypted preferences and encrypts the offline queue with AES/GCM. Network/retryable failures stay queued; terminal business rejections are sanitized and removed. Never expose secret, raw QR, nonce, or signature in UI, logs, history, fixtures, or tests.

### API, auth, and edge contracts

- Global API prefix: `/api/v1`.
- Health: `/api/v1/health/live`, `/api/v1/health/ready`. Metrics: `/metrics` and `/api/v1/metrics`.
- Bootstrap: Helmet, CSRF, CORS, request IDs, and `ValidationPipe` with `whitelist`, `transform`, `forbidNonWhitelisted`. DTOs must tolerate that pipe.
- Nginx is HTTP edge, protected static-route gate, security headers, and rate limiter (login `10r/m`, general API `20r/s`, scan paths `5r/s`).
- Worker auth is separate from browser/reader auth. Worker posts under `API_BASE_URL` (default `http://api:3000/api/v1`) with `x-worker-token`, timestamp, nonce, HMAC signature, and `x-worker-job`. Production requires `WORKER_TOKEN` ≥ 32 chars and `REDIS_URL`. API and worker canonical signing must change together.
- Login lockout inspect/clear: `/api/v1/auth/admin/login-lockout` (web: `/admin/account-security`). Only `ADMIN_TU` and `DEVELOPER`; clear requires audit reason; recovery resets limiter state only — never password bypass.
- Student `nkd`: unique, immutable, non-reusable four-digit SISWA identifier via `StudentNkdRegistry`. Not username, NIS, NISN, QR short code, or card UID.
- Academic student import (`/academic/students/import/...`): exact active academic-year code, exactly one active finite semester; ignore source passwords; generate temporary passwords server-side; set `mustChangePassword`; create finite semester enrollment; reject period changes between preview and commit. Web uses file preview/commit paths and must not fall back to staff/identity import.
- Optional WorkOS SSO on web only when `VITE_SSO_ENABLED === 'true'` and `VITE_WORKOS_CLIENT_ID` exists.

### Deployment topology

`docker-compose.production.yml`: PostgreSQL 16, Redis 7 AOF, one-shot migrations, API, worker, web static Nginx, reverse proxy. `docker-compose.vps.yml` supports host-managed TLS; `docker-compose.supabase.yml` uses managed PostgreSQL and a different frontend topology. Confirm topology before operational work.

## Setup and Development Commands

Use lockfiles for reproducible setup:

```bash
npm ci
npm ci --prefix apps/api
npm ci --prefix apps/web
npm ci --prefix apps/worker
npm run prisma:generate
```

Generators (separate lockfiles):

```bash
npm ci --prefix 'DataSekolah/generator-tanda-pengenal'
npm ci --prefix 'Data Akun/generator-tanda-pengenal'
```

Database commands require an approved, correctly targeted `DATABASE_URL` (never print `.env`):

```bash
npm run prisma:migrate
npm run prisma:seed
```

Dev servers:

```bash
npm run start:dev --prefix apps/api
npm run dev --prefix apps/web
npm run start --prefix apps/worker
```

## Build, Lint, and Typecheck

```bash
npm run build:all
npm run lint:all
npm run typecheck:all
npm run build --prefix apps/api
npm run build --prefix apps/web
npm run lint --prefix apps/api
npm run lint --prefix apps/web
npm run lint --prefix apps/worker
npm run typecheck --prefix apps/api
npm run typecheck --prefix apps/web
```

Production generator after source changes:

```bash
npm run lint --prefix 'DataSekolah/generator-tanda-pengenal'
npm run test --prefix 'DataSekolah/generator-tanda-pengenal'
npm run build --prefix 'DataSekolah/generator-tanda-pengenal'
# then sync Vite output into apps/web/public/id-card-generator/ and re-check web/proxy access
```

Android (SDK + JDK 17 or 21), from `apps/android-reader/`:

```bash
source ./env-jdk17.sh
./test-jdk17.sh
./build-debug-jdk17.sh
./gradlew testDebugUnitTest
./gradlew assembleDebug
```

Release builds need local signing material and explicit release authorization. Release networking requires HTTPS; debug may allow HTTP.

## Tests

Root suites:

```bash
npm run test:unit
npm run test:api
npm run test:web
npm run test --prefix apps/worker
npm run test:e2e
npm run test:backend-contract
npm run test:integration
npm run test:concurrency
npm run test:outbox-sse
npm run test:e2e:full-stack
npm run test:a11y
npm run test:visual
```

Single tests:

```bash
# API (Jest)
npm run test --prefix apps/api -- src/modules/example/example.spec.ts
npm run test --prefix apps/api -- --testPathPattern=example

# Web unit (Vitest)
npm run test --prefix apps/web -- src/path/example.test.ts

# Web e2e (Playwright)
npm run test:e2e --prefix apps/web -- e2e/example.spec.ts

# Worker (node:test)
npm run test --prefix apps/worker -- test/example.test.js

# Android unit (from apps/android-reader)
./gradlew :app:testDebugUnitTest --tests 'id.sch.man1rokanhulu.absensi.ExampleTest'
```

Full-stack tests need PostgreSQL and Redis. A11y/visual/full-stack wrappers select dedicated Playwright configs and ports. CI `web-quality-gates` owns visual baselines — do not refresh snapshots from an arbitrary local renderer.

### Verification by change scope

| Change area | Minimum verification |
| --- | --- |
| API | Closest Jest test; `typecheck`/`lint` under `apps/api` |
| Web | Closest Vitest/Playwright; `typecheck`/`lint` under `apps/web` |
| Worker | `npm run test --prefix apps/worker`; lint when syntax/tests change |
| Android | `./test-jdk17.sh` or `./gradlew testDebugUnitTest` when env permits |
| Prisma | Review migration (never edit applied migrations); `npm run prisma:generate`; targeted API checks; apply migrate only with env approval |
| DataSekolah generator | lint + test + build under that prefix; sync bundle; web/proxy access checks |
| Cross-service | Root contract/integration/full-stack/UAT/security command matching scope |

## Security and Release Validation

Select checks matching scope:

```bash
npm run security:audit
npm run security:secrets
npm run security:android
npm run audit:preflight-chain
npm run audit:verify-chain
npm run preflight:production
npm run verify:post-migration
npm run validate:final
npm run uat:smoke
```

Pre-commit is for lightweight commit-time checks; run Gitleaks before a requested commit/push. Use Semgrep, OSV-Scanner, Knip, and Playwright when scope needs them.

Operational, migration, backup/restore, UAT, deployment, and post-deploy commands may touch real infrastructure — verify target first. Do not run deploy/release without explicit user instruction.

Production compose reference only:

```bash
docker compose -f docker-compose.production.yml --env-file .env up -d --build
docker compose -f docker-compose.production.yml logs -f api
```
