# BRIEFING — 2026-11-07T04:16:00Z

## Mission
Inspect bot_ban_moi directory structure, catalog abnormal/extraneous files, and verify integrity against MANIFEST.sha256.

## 🔒 My Identity
- Archetype: teamwork_explorer
- Roles: investigator, synthesizer
- Working directory: c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_survey_2
- Original parent: 3abf46e6-81b4-4ec4-a156-4247ea9b1675
- Milestone: Survey Phase - bot_ban_moi discrepancy and MANIFEST.sha256 analysis

## 🔒 Key Constraints
- Read-only investigation — do NOT implement
- Do not modify source code files outside working directory
- Do not make irreversible changes

## Current Parent
- Conversation ID: 3abf46e6-81b4-4ec4-a156-4247ea9b1675
- Updated: 2026-11-07T03:35:16Z

## Investigation State
- **Explored paths**: `bot_ban_moi` root & subdirectories (`api`, `argx`, `build`, `dashboard`, `data`, `docs`, `engine`, `shell`, `target`, `tests_and_probes`), `agent-pack.zip`, `bot_ban_moi\MANIFEST.sha256`, `bot_ban_cu` (read-only verification).
- **Key findings**:
  1. Zero numbered folders exist in `bot_ban_moi`.
  2. 237 of 249 manifest files were relocated to modern names (`docs/reports`, `docs/spec`, `data/sweeps`, `data/candles`, `tests_and_probes`, `api`, `argx/src`, `engine`, `shell`, `dashboard`) with 100% matching SHA-256 hashes.
  3. 5 files completely missing from `bot_ban_moi`: `Cargo.toml` (root workspace version overwritten by `workspace.Cargo.toml`), `PROMPT_ARGON.md`, `PROMPT_THEM_4_VAI_tuy_chon.md`, `SWEEP_GRID_1D.json`, `SWEEP_GRID_1H.json`.
  4. 17,892 extraneous file instances found (`argx/node_modules`: 16,699, `target`: 583, `argx/.git`: 161, `argx/dist`: 114, `argx/tests`: 48, `argx/vendor`: 17, `argx/data`: 5, build fixtures extras: 15).
  5. `bot_ban_cu` is untouched.
- **Unexplored areas**: None for survey scope. Remediation implementation handed off to next phase.

## Key Decisions Made
- Executed read-only deep inspection and full SHA-256 verification against MANIFEST.sha256.
- Traced relocation matrix for all 249 files.
- Documented findings in `survey_discrepancy.md` and `handoff.md`.

## Artifact Index
- c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_survey_2\DISPATCH.md — Dispatch log
- c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_survey_2\progress.md — Liveness and progress
- c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_survey_2\survey_discrepancy.md — Discrepancy analysis report
- c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_survey_2\handoff.md — Handoff report
