# BRIEFING — 2026-11-07T04:37:45Z

## Mission
Restore `bot_ban_moi/` to exact 1:1 match with original `agent-pack.zip` reference archive (249 files, 100% SHA-256 match, 0 missing, 0 extraneous, operational verification passing) while strictly preserving `bot_ban_cu/` untouched.

## 🔒 My Identity
- Archetype: teamwork_worker
- Roles: implementer, qa, specialist
- Working directory: c:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_sync_1\
- Original parent: 3abf46e6-81b4-4ec4-a156-4247ea9b1675
- Milestone: M2 - Cleanup, Restoration & Verification of bot_ban_moi

## 🔒 Key Constraints
- EXCLUSIVE WRITE BOUNDARY: Exclusively own `bot_ban_moi/`.
- STRICT ISOLATION: NEVER touch, delete, copy to, rename, or write to any path inside `bot_ban_cu/`.
- INTEGRITY MANDATE: Genuine implementation, no cheating, no hardcoded results, no dummy facades.
- EXACT 1:1 RESTORATION: Match all 249 files in `MANIFEST.sha256` exactly, purge all extraneous clutter/debris.
- OPERATIONAL TEST: `python -X utf8 verify_from_csv.py` must run and exit 0.
- BOUNDARY AUDIT: Verify `bot_ban_cu/` remains untouched against `bot_ban_cu_baseline.json` (23,764 files, 329,219,903 bytes).

## Current Parent
- Conversation ID: 3abf46e6-81b4-4ec4-a156-4247ea9b1675
- Updated: 2026-11-07T04:27:30Z

## Task Summary
- **What to build**: Full purge of clutter and exact 1:1 restoration of `bot_ban_moi/` from `agent-pack.zip`.
- **Success criteria**: 249 files matching `MANIFEST.sha256`, 0 missing, 0 extraneous, `verify_from_csv.py` pass, `bot_ban_cu/` verified untouched.
- **Interface contracts**: `PROJECT.md`, `ORIGINAL_REQUEST.md`, `MANIFEST.sha256`.
- **Code layout**: Root files, `01_bao_cao/`, `02_so_lieu/`, `03_ma_de_soi/`, `04_du_lieu/`, `05_spec/`, `06_ma_van_hanh/`, `07_dashboard/`, `argx/.env`, `build/p9/fixtures/`.

## Key Decisions Made
- Executed purge of 10 abnormal directories (`docs`, `data`, `tests_and_probes`, `engine`, `api`, `shell`, `dashboard`, `target`, `argx`, `build`) containing >17,800 extraneous files.
- Restored clean 1:1 structure directly from canonical `agent-pack.zip` archive.
- Verified 100% SHA-256 for all 249 declared files, zero missing, zero extra.
- Verified `verify_from_csv.py` operational readiness with exit code 0.
- Verified absolute non-interference of `bot_ban_cu/` against baseline.

## Artifact Index
- `.agents/teamwork/worker_sync_1/DISPATCH.md` — Dispatch prompt and assignments
- `.agents/teamwork/worker_sync_1/BRIEFING.md` — Situational awareness and state
- `.agents/teamwork/worker_sync_1/progress.md` — Heartbeat and activity log
- `.agents/teamwork/worker_sync_1/handoff.md` — 5-component handoff report

## Change Tracker
- **Files modified**: All items in `bot_ban_moi/` restored to canonical 1:1 state (250 items total, 249 in manifest + MANIFEST.sha256).
- **Build status**: All checks PASS (100% SHA-256 match, verify_from_csv.py exit code 0).
- **Pending issues**: None.

## Quality Status
- **Build/test result**: PASS (249/249 files match SHA-256; verify_from_csv.py PASS with 5 CSVs; bot_ban_cu baseline PASS).
- **Lint status**: N/A
- **Tests added/modified**: Verification test suite executed against `MANIFEST.sha256`, `verify_from_csv.py`, and `bot_ban_cu_baseline.json`.

## Loaded Skills
- None specified for load
