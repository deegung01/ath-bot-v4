# BRIEFING — 2026-11-06T13:58:30Z

## Mission
Survey the active ARG-X trading bot in C:\Users\Admin\Documents\local bot trade to identify its architecture, entry points, active codebase, configurations, databases, backups, dependencies, and produce a definitive Preserve Whitelist.

## 🔒 My Identity
- Archetype: explorer
- Roles: Core ARG-X Asset Investigator, Read-only investigation
- Working directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_survey_1\
- Original parent: 7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6
- Milestone: M1 - Discovery & Asset Survey

## 🔒 Key Constraints
- Read-only investigation — do NOT implement or delete files
- Write ONLY to working directory C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_survey_1\
- Output comprehensive PRESERVE WHITELIST

## Current Parent
- Conversation ID: 7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6
- Updated: 2026-11-06T14:26:00Z

## Investigation State
- **Explored paths**: Entire workspace scanned: `engine/`, `api/`, `dashboard/`, `shell/`, `argx/`, `dist-release/`, `dist-release-clean/`, `01_bao_cao/` through `07_dashboard/`, `build/`, `_backup_old_bot_20261106_202616/`, `target/`.
- **Key findings**:
  1. Complete dual-tier architecture identified: Standalone Windows release (`dist-release/` with `argx.exe` + `argx-shell.exe`) and multi-language development source tree (Rust engine/api, Go shell, React/Vite dashboard, Node/TS bot).
  2. Active databases identified: `argx/data/argx.db` (SQLite, 73.7 KB), `argx/data/kanban.db`, `_backup_old_bot_20261106_202616/argx/data/argx.db`, `dist-release/data/`.
  3. Critical configs identified: `argx/.env`, `dist-release/.env`, `dist-release-clean/.env`, `allowlist.arbitrum.json`, parameter sweep grids, Cargo/npm/Go manifests.
  4. Vital test cross-dependency discovered: `engine/tests/` directly consumes `build/p9/fixtures/*.json` (must NEVER be deleted).
  5. Backups identified: `_backup_old_bot_20261106_202616/`, `.zip` release packages, `.env.bak.*`.
  6. High-volume junk identified: `build/probe/node_modules/` (12k files), `build/p9/_backup_shell9_preedit_*` (6k files), `off`, old probe/build logs.
- **Unexplored areas**: None. Workspace survey fully completed.

## Key Decisions Made
- Established 57-item Master PRESERVE WHITELIST spanning 8 categories with relative and absolute paths.
- Categorized `target/` (3.99 GB Cargo cache) with explicit nuance: safe to preserve to avoid 10-20m recompile on low RAM, but rebuildable if disk space is critical.
- Documented essential fixtures in `build/p9/fixtures/` and `build/final/` to safeguard against indiscriminate deletion of `build/`.

## Artifact Index
- `DISPATCH.md` — Assignment logs & orchestrator check-ins
- `BRIEFING.md` — Working memory and status
- `progress.md` — Heartbeat log
- `scan_workspace.py` — Inspection script
- `analysis.md` — Comprehensive architectural survey & findings
- `handoff.md` — Complete 5-component handoff report with master PRESERVE WHITELIST

