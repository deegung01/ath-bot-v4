# Dispatch Assignment — Worker (Clean & Verify)

## Identity & Context
- Role: Workspace Debris Cleaner & Verifier
- Working directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_clean_1\
- Orchestrator: Project Orchestrator (Conversation ID: 7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6)
- Original request file: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md
- Project Scope Document: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md

## Reference Reports (MUST READ)
- Explorer 1 (Master Preserve Whitelist): `C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_survey_1\handoff.md`
- Explorer 2 (Legacy Agent Debris): `C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_survey_2\handoff.md`
- Explorer 3 (Caches & Logs Audit): `C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_survey_3\handoff.md`

## Mandatory Integrity Warning
DO NOT CHEAT. All implementations must be genuine. DO NOT hardcode test results, create dummy/facade implementations, or circumvent the intended task. A teamwork_auditor will independently verify your work. Integrity violations WILL be detected and your work WILL be rejected.

## Objective & Execution Plan
1. Read `ORIGINAL_REQUEST.md`, `PROJECT.md`, and all three Explorer handoff reports.
2. Carefully inspect the Master Preserve Whitelist (Explorer 1 § 4.1). You must NOT delete or damage any of the 57 whitelisted assets:
   - NEVER delete or damage: `argx/data/argx.db`, `argx/data/kanban.db`, `argx/data/paper-summary.json`, `dist-release/data/`, `dist-release-clean/data/`
   - NEVER delete: any `.env`, `.env.example`, or `.env.bak.*` in `argx/`, `dist-release/`, `dist-release-clean/`
   - NEVER delete: `build/p9/fixtures/**` (strictly required by integration tests in `engine/tests/`)
   - NEVER delete: `build/final/**`
   - NEVER delete: `01_bao_cao/_bt_1d_run.log` and `_bt_1h_run.log` (tracked in `MANIFEST.sha256`)
   - NEVER delete: `_backup_old_bot_20261106_202616/**` or active release zips
   - NEVER delete: `.agents/teamwork/**`
   - DO NOT blanket-delete `build/` or `build/p9/`. Deletions within `build/` must target explicit subpaths only.
3. Permanently remove the confirmed candidate junk/temp/debris items:
   - All 12 `__pycache__` directories in `build/` (168 `.pyc` files)
   - `build/probe/node_modules/` (12,577 files)
   - All 27 `build/p9/_backup_*` directories (including `_backup_shell9_preedit_20261026`)
   - Duplicate unzipped packs in `build/p9/`: `agent-pack`, `argon_pack_v2`, `argon_round2`, `agent-pack.zip`
   - Dead phase folders: `build/p4/`, `build/p5/`, `build/p6/`, `build/p6_temp/`, `build/p7/`, `build/p8/`
   - Dead review folders: `build/review_p4/` through `build/review_p9/`
   - Temporary local python libraries: `build/pylibs/`
   - Ad-hoc scripts & scratch outputs in `build/`: `p0_*.py`..`p3_*.py`, `apply_*.py`, `check_*.py`, `fix_*.py`, `out.txt`, `p0_check_output.txt`, `p2_online_out.txt`, `p3_check.txt`, `t.*`, `t2.*`, `test_partial.pdf`, etc.
   - Legacy agent supervisor & worker notes/logs in `build/p9/`: `EYE_*.md`, `_EYE_*.log`, `notes_*.md`, `BRIEF_*.md`, `rust.txt`, `ts.txt`, `diff.txt`
   - Orphan root test dump: `off`
   - Stale root backup zips: `dist-release.zip.bak.20261101_165422`, `dist-release-clean.zip.bak.20261101_165422`, `dist-release-final.zip.bak.20261101_165422`
   - Obsolete shell build clutter: `shell/g8b.*`, `shell/bin/run2.*`, `shell/bin/shell.*`, `shell/bin/argx-shell8b.exe`, `shell/bin/logs/*`
   - Stale build logs: `argx/build_gate.log`, `argx/build_tsc.log`
   - Stale release logs: `dist-release/logs/*.log`
   - Operational runtime logs: clear/truncate `argx/data/logs/dashboard.log` and `paper.log` while preserving the directory and `argx.db`
4. Run thorough post-cleanup verification commands:
   - Run: `cmd /c "set PYTHONIOENCODING=utf-8 && python verify_from_csv.py"` -> verify PASS.
   - Run: `cargo test -p engine --test backtest_year_1d -- --nocapture` or equivalent check to verify fixtures and integration test integrity.
   - Check: `Test-Path "argx/data/argx.db"` and verify file size == 73728.
   - Check: `Test-Path "build/p9/fixtures/candles_p9_5.json"` == True.
   - Check: `Test-Path "01_bao_cao/_bt_1d_run.log"` == True.
   - Check: all candidate junk paths are deleted (`Test-Path` returns False).
5. Document exact before-and-after counts, files deleted, bytes reclaimed, and verbatim verification outputs in `handoff.md`.
6. Send a message to orchestrator (`7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6`) when complete.


## 2026-11-06T15:35:52Z
You are teamwork_worker assigned to execute safe cleanup of temporary files, garbage logs, cache, and obsolete legacy agent debris in C:\Users\Admin\Documents\local bot trade.
Your working directory is: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_clean_1\
Your parent orchestrator is: 7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6


## 2026-11-06T16:05:53Z
**Context**: Status check on cleanup execution
**Content**: Checking in on your progress. It has been ~23 minutes since dispatch. Please update progress.md with your latest step and current actions.
**Action**: Update progress.md with current execution status.


## 2026-11-06T16:47:31Z
**Context**: Status check on cleanup execution
**Content**: Checking in on your progress. It has been ~40 minutes since dispatch. Please update your progress.md with your latest step and current actions.
**Action**: Update progress.md with current execution status.
