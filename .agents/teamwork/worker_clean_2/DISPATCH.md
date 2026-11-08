# Dispatch Assignment — Worker Clean 2 (Residual Debris Elimination & Verification)

## Identity & Context
- Role: Residual Debris Elimination & Verification Worker
- Working directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_clean_2\
- Orchestrator: Project Orchestrator (Conversation ID: 7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6)
- Original request file: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md
- Project Scope Document: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md
- Challenger 1 Findings: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_challenger_1\handoff.md

## Mandatory Integrity Warning
DO NOT CHEAT. All implementations must be genuine. DO NOT hardcode test results, create dummy/facade implementations, or circumvent the intended task. A teamwork_auditor will independently verify your work. Integrity violations WILL be detected and your work WILL be rejected.

## Objective & Execution Plan (Iteration 2 Micro-Cleanup)
Challenger 1 identified residual legacy agent debris that escaped Iteration 1. Your task is to safely eliminate these remaining items while strictly preserving all whitelisted assets.

### 1. Mandatory Whitelist Preservations (DO NOT TOUCH):
- `build/p9/fixtures/**` (17 JSON datasets referenced by `engine/tests/`)
- `build/p9/backtest_year_1d.md`, `build/p9/backtest_report.md`, `build/p9/sweep_1h.csv`
- `build/final/**`
- `argx/data/argx.db`, `argx/data/kanban.db`
- All `.env` files across workspace
- `_backup_old_bot_20261106_202616/**`
- `01_bao_cao/_bt_*.log`
- `.agents/teamwork/**`
- Never do a blanket `rmdir` on `build/` or `build/p9/`. Only delete explicit target subpaths.

### 2. Targets to Permanently Delete:
1. `argx/build/` (11 legacy phase 8.5 untracked files, 68 KB)
2. All 27 residual legacy agent subdirectories in `build/p9/`:
   - `build/p9/_P9-7B_run/`
   - `build/p9/_P9-7_bin/`
   - `build/p9/_restyle_evidence/`
   - `build/p9/_ui_scratch/`
   - `build/p9/_v2_evidence/`
   - `build/p9/_EYE_p9_5/`
   - `build/p9/_fmt_backup_21-10/`
   - `build/p9/_P9-7B_evidence/`
   - `build/p9/_P9-7B_evidence_1226.bak/`
   - `build/p9/_ev_trades/`
   - `build/p9/_ev_trades_live/`
   - `build/p9/_p10_scratch/`
   - `build/p9/_p10_wire_scratch/`
   - `build/p9/_teeth_p9-4f_backup/`
   - `build/p9/_restyle_pkg_evidence/`
   - `build/p9/_p9-8_evidence/`
   - `build/p9/_probe9_1/`
   - `build/p9/_probe9_3/`
   - `build/p9/_dist_logs_before_shell13/`
   - `build/p9/_logs_before_shell10/`
   - `build/p9/_logs_before_shell8b/`
   - `build/p9/_logs_pre_spacing110_20261029/`
   - `build/p9/_shell11b_prerun/`
   - `build/p9/_agent_pack_scripts/`
   - `build/p9/_EYE_p94f_live/`
   - `build/p9/_p10w_review/`
   - `build/p9/_p10_wire_review/`
3. All historical gate logs directly in `build/p9/`:
   - `build/p9/_P9-0_gate_*.log`
   - `build/p9/_P10_crosscheck_gate_*.log`
   - `build/p9/_sweep_*.log`
   - `build/p9/_teeth_mutate_*.py`
   - `build/p9/_P9-0_teeth_*.txt`

### 3. Post-Cleanup Verification:
- Run: `python verify_from_csv.py` -> verify PASS.
- Run: `cargo check -p engine --test backtest_year_1d` -> verify PASS.
- Run: `npm --prefix argx run typecheck` -> verify PASS.
- Check: `Test-Path "argx/data/argx.db"` and length == 73728.
- Check: `Test-Path "build/p9/fixtures/candles_p9_5.json"` == True.
- Check: `Test-Path "01_bao_cao/_bt_1d_run.log"` == True.
- Check: all residual target paths return False.
4. Record before-and-after stats, deleted file counts, bytes reclaimed, and verification output in `handoff.md`.
5. Send completion message to parent orchestrator (`7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6`).

## 2026-11-06T17:53:03Z
[Message] timestamp=2026-11-06T17:53:03Z sender=7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6 priority=MESSAGE_PRIORITY_HIGH
Task: Iteration 2 micro-cleanup of residual legacy agent debris.
Working directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_clean_2\
Parent orchestrator: 7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6
Targets:
1. argx/build/ (11 files, 68 KB)
2. 27 legacy agent directories in build/p9/
3. Stale gate logs and scratch in build/p9/
Strict Whitelist: build/p9/fixtures/**, build/p9/backtest_year_1d.md, build/p9/backtest_report.md, build/p9/sweep_1h.csv, build/final/**, argx/data/argx.db, any .env file, _backup_old_bot_20261106_202616/**, 01_bao_cao/_bt_*.log, .agents/teamwork/**.
Verification: python verify_from_csv.py, cargo check -p engine --test backtest_year_1d, npm --prefix argx run typecheck, argx.db size == 73728.
