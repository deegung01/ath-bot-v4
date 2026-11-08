# BRIEFING — 2026-11-07T04:18:00Z

## Mission
Survey the original `agent-pack.zip` structure, inspect its MANIFEST.sha256, and compare with current `bot_ban_moi` directory structure.

## 🔒 My Identity
- Archetype: explorer
- Roles: investigator, synthesizer
- Working directory: c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_survey_1
- Original parent: 3abf46e6-81b4-4ec4-a156-4247ea9b1675
- Milestone: survey

## 🔒 Key Constraints
- Read-only investigation — do NOT implement or modify source code
- Do not modify or touch `bot_ban_cu/`
- Output analysis to survey_pack_structure.md and handoff.md

## Current Parent
- Conversation ID: 3abf46e6-81b4-4ec4-a156-4247ea9b1675
- Updated: 2026-11-07T04:18:00Z

## Investigation State
- **Explored paths**:
  - `ORIGINAL_REQUEST.md`
  - `media_1794021040675_a0f15dcf.zip` (original `agent-pack.zip`)
  - `bot_ban_moi/` (entire tree)
  - `bot_ban_cu/` (top-level read-only awareness)
- **Key findings**:
  - Zip has flat root, 250 entries (1 manifest + 249 files), 10,306,402 bytes uncompressed.
  - MANIFEST.sha256 lists 249 files. Verified 249/249 files match 100% in zip.
  - `bot_ban_moi` has completely deviated structure: missing numbered folders `01_` through `07_`, files relocated to `docs/`, `data/`, `tests_and_probes/`, `engine/`, `api/`, `shell/`, `dashboard/`.
  - 4 root files missing (`PROMPT_ARGON.md`, `PROMPT_THEM_4_VAI_tuy_chon.md`, `SWEEP_GRID_1D.json`, `SWEEP_GRID_1H.json`), `Cargo.toml` modified.
  - Extraneous bloat: `argx/` has 17k files with `.git` and `node_modules`, `target/` has 583 files, `build/` has 15 extra files.
  - `verify_from_csv.py` fails because default path `02_so_lieu` does not exist.
- **Unexplored areas**: None for survey scope.

## Key Decisions Made
- Fully documented mapping and created self-contained handoff and survey report for implementer.

## Artifact Index
- `.agents/teamwork/explorer_survey_1/DISPATCH.md` — Initial dispatch message
- `.agents/teamwork/explorer_survey_1/BRIEFING.md` — Agent briefing & state
- `.agents/teamwork/explorer_survey_1/progress.md` — Heartbeat & progress log
- `.agents/teamwork/explorer_survey_1/survey_pack_structure.md` — Detailed survey report
- `.agents/teamwork/explorer_survey_1/handoff.md` — 5-component handoff report
- `.agents/teamwork/explorer_survey_1/verify_zip_manifest.py` — Manifest verification script
- `.agents/teamwork/explorer_survey_1/inspect_zip_tree.py` — Zip structure inspector script
- `.agents/teamwork/explorer_survey_1/diff_cargotoml.py` — Cargo.toml diff script
- `.agents/teamwork/explorer_survey_1/map_zip_to_disk.py` — Zip-to-disk mapping script
- `.agents/teamwork/explorer_survey_1/find_extra_files.py` — Extra disk files scanner
