# Project Handoff — Active State

## Authority

File ini adalah **satu-satunya status operasional aktif** untuk melanjutkan pekerjaan SIAB2.

- Source dan Git `main` tetap menjadi kebenaran utama implementasi.
- `.pi/EVIDENCE.md` adalah arsip historis; jangan mengambil status aktif langsung dari entri lama tanpa verifikasi ulang.
- `.pi/memory/MEMORY.md` hanya memuat arsitektur stabil dan menunjuk kembali ke file ini untuk status aktif.
- Codebase Memory adalah graf source, bukan penyimpanan keputusan, TODO, atau status produksi.

## Current Local Checkpoint

- Repository: `Absensi` / SIAB2 SchoolHub e-Hadir.
- Branch: `main`.
- **Production runtime (verified 2026-08-08):** api + web + worker images **aligned** on `f87500ae633c16604b9f778a88b2626c9ed9937d` (containers healthy; public live/ready **200**).
- **Release pins synced (2026-08-08):** `ACTIVE_RELEASE_SHA` = `ACTIVE_API_RELEASE_TAG` = `SCHOOLHUB_IMAGE_TAG` = `f87500ae633c16604b9f778a88b2626c9ed9937d` (was drifted: `f60d8b9` / `d6f2256` / `1dfd1f2`).
- **Disk hygiene (2026-08-08):** multi-pass reclaim — image prune + `docker builder prune -af` + backup keep newest **14** dumps → root disk **76% → 29% → 27%** (~42G free). Build cache **0B**. `schoolhub-*` tags slim; backups dir ~**1.4G**.
- **Stabilization status:** `bash scripts/stabilization_status.sh` → **ok**; reports at `/opt/schoolhub/logs/stabilization-status.{json,md}` (readable by `schoolhub`).
- **Systemd:** `schoolhub-stabilization-check` unit replaced (2026-08-08) → `ExecStart=/opt/schoolhub/current/scripts/stabilization_status.sh`, last run **status=0/SUCCESS**, timer **enabled/active**.
- **Ops tooling added:** `scripts/sync_release_pins.sh`, `scripts/prune_schoolhub_images.sh`, `scripts/stabilization_status.sh`; deploy/rollback now rewrite pins after success; `ops_health_alert` prefers `*.dump.enc`.
- Health ready: **200**
- Demo `demo.*`: **14 rows, all active=false** (last soft-clean); login demo **401**
- Business noise (not outage): OPEN recon flags can re-accumulate (`TIDAK_MENGAJAR` from MISSED sessions); gate rejects `GATE_OUT_WITHOUT_GATE_IN` are policy, not crashes.
- XI/XII freeze policy: still active until cards ready.

## Soft-clean wave evidence

| Item | Path |
|------|------|
| Inventory before | `artifacts/ops/dummy-inventory-20260804T200701Z/inventory.json` (+ VPS ops mirror) |
| Pre-clean backup | `/opt/schoolhub/backups/schoolhub-20260804T200758Z.dump.enc` (~72MB) |
| Cleanup apply | `artifacts/ops/soft-clean-20260804T200900Z/cleanup-apply.json` / `/opt/schoolhub/current/artifacts/ops/soft-clean-20260804T200900Z/` |
| Deleted picket UAT | `UAT-DEMO-2026-08-04`, `VERIFY df23352 wallclock`, `UAT wiring 20260804T201010Z` |
| API multi-role | **8/8** — `/opt/schoolhub/current/artifacts/uat/ui-layout-wiring-20260804T201010Z/` |
| BrowserAct clean | **PASS** — `artifacts/uat/browseract-clean-20260805/SUMMARY.json` |
| Reports dashboard API | ADMIN/KEPALA/PIKET **200**; PEGAWAI **403** (expected) |

Deleted picket note IDs (evidence):  
`cmsequxkh001a8ddwa8lbs8wz`, `cmsetgnsm003g1velt58wv1k3`, `cmsf3e92z00474kue9jh2vhtt`.

## BrowserAct clean checks (summary)

| Check | Result |
|-------|--------|
| Jadwal form\|list | form **370** / list **1044**, `g-3=0`, StepGuide collapsible; no VERIFY markers |
| Piket list (admin + piket) | form **370** / list **1044**; empty operasional; no UAT markers |
| Live-monitor | no RESOLVED/ALPA flood |
| IT nav | devices/id-card/live only; no schedule/picket/anomaly/sessions |
| IT deep-link `/admin/schedule` | **AKSES DITOLAK** |
| GURU_MAPEL / KEPALA / PEGAWAI / SISWA | land portal sendiri |
| GURU_PIKET UI login | **Admin/TU tab** (bukan tab Guru) |
| Post: demos off + login reject | active=0, HTTP **401**, creds wiped |

## Production data policy (active)

| Policy | State |
|--------|--------|
| Soft-gate | warn-not-lock (unchanged) |
| XI/XII | frozen until cards; no hard-delete |
| Only grade X | mandatory mapel attendance |
| Demo accounts | soft-deactivate only (rows may remain inactive) |
| OPEN amnesty historical | applied; do not mass re-open |
| Soft-clean | UAT picket markers removed; no fake HADIR |

## Current Source Contracts

- API NestJS di `apps/api`; prefix `/api/v1`.
- Soft-gate: missing gate → audit `missing_gate`, not Forbidden; HADIR/TELAT tetap.
- Grade-freeze: openSession XI/XII blocked; recon skip grade frozen; live-monitor OPEN-only.
- OPERATOR_IT: devices/id-card/live/settings/audit — not schedule/picket/anomaly/sessions.
- Picket note DELETE: `reconciliation.escalate` (not full flag resolve).

## VPS Access

- SSH: `siab2` → `103.93.133.212`, user `schoolhub`.
- App: `/opt/schoolhub/current`; env `/opt/schoolhub/.env` (jangan print).
- Domain: `https://absensi.man1rokanhulu.cloud`.
- Compose project: **`current`**.
- Runbook: `docs/deployment/vps-production-runbook.md`.

## Resume Rules

1. `git status` + `git rev-parse HEAD`.
2. Baca root `AGENTS.md`, file ini, child `AGENTS.md` relevan.
3. Jangan hard-delete siswa XI/XII; re-enable hanya setelah kartu siap + perintah user.
4. Jangan deploy/mutate production tanpa perintah; backup wajib sebelum mutasi data.
5. Working tree boleh berisi artifact privat untracked — jangan wipe.
6. Setelah smoke/BrowserAct: pastikan `demo.%` inactive, hapus sisa picket UAT, wipe `/tmp/demo_creds.json`.

## User Preferences

- Respons ringkas Bahasa Indonesia + bukti.
- Scope SIAB2 only.

## Rollback pin (pre soft-clean deploy wave)

- Image/code rollback pin (pre layout ship): `df23352461c69810d2b01fb6caf72e8007779d61`
- Soft-clean data restore: backup `schoolhub-20260804T200758Z.dump.enc` (only if authorized restore).
