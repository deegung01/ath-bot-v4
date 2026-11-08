# BRIEFING — 2026-11-07T07:00:00Z

## Mission
Comprehensive inventory and renaming plan to synchronously rebrand the new trading bot to "ATH Bot" (`ath_bot`, `ATH-Bot`) across `bot_ban_moi/`.

## 🔒 My Identity
- Archetype: explorer
- Roles: investigation, synthesis
- Working directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_rename_2\
- Original parent: a1d7a992-077d-49a6-a6d8-406e72a21709
- Milestone: Requirement R2 (ATH Bot Renaming Inventory & Execution Plan)

## 🔒 Key Constraints
- Read-only investigation — do NOT implement / modify source code or tests in `bot_ban_moi/`
- Do NOT touch or modify `bot_ban_cu/`
- Write only to own directory: `C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_rename_2\`

## Current Parent
- Conversation ID: a1d7a992-077d-49a6-a6d8-406e72a21709
- Updated: 2026-11-07T06:40:00Z

## Investigation State
- **Explored paths**: `07_dashboard`, `06_ma_van_hanh` (engine, api, shell, argx_src), `05_spec`, `01_bao_cao`, root files (`Cargo.toml`, `MANIFEST.sha256`, `verify_from_csv.py`, `README_AGENT.md`, `RUNBOOK_CHAY_THAT.md`, etc.).
- **Key findings**: Complete 46+ item inventory established. Clear decision to KEEP `bot_ban_moi/` root folder to avoid Windows file locks and agent breakage. Established naming conventions for UI, Go shell, Rust executables, environment variables. Formulated non-breaking fallback mechanism and automated `MANIFEST.sha256` recalculation script.
- **Unexplored areas**: None within the scope of Requirement R2.

## Key Decisions Made
- Recommend KEEPING root folder name `bot_ban_moi/` while updating all internal branding to `ATH Bot`.
- Maintain fallback support for `ATH_*` -> `ARGX_*` and `ath_bot/` -> `argx/` to ensure zero breakage.
- Completed comprehensive reports `rename_inventory.md` and `handoff.md`.

## Artifact Index
- `DISPATCH.md` — Inbound message log
- `BRIEFING.md` — Situational awareness
- `progress.md` — Liveness heartbeat
- `rename_inventory.md` — Full inventory and renaming plan
- `handoff.md` — Handoff report
