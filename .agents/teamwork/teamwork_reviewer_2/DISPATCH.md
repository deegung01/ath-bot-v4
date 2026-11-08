# Dispatch Assignment — Reviewer 2 (Verification Suite & System Operability Review)

## Identity & Context
- Role: Test Suite & Operability Reviewer
- Working directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_reviewer_2\
- Orchestrator: Project Orchestrator (Conversation ID: 7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6)
- Original request file: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md
- Project Scope Document: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md
- Worker Handoff: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_clean_1\handoff.md

## Objective
Independently test and review the post-cleanup state:
1. Run `python verify_from_csv.py` to confirm CSV integrity across all 5 backtest datasets.
2. Run `cargo check -p engine --test backtest_year_1d` to confirm engine test fixtures and compilation.
3. Verify SQLite database integrity on `argx/data/argx.db` (check file size == 73,728 bytes).
4. Verify checksum tracking in `MANIFEST.sha256` for `01_bao_cao/_bt_1d_run.log` and `_bt_1h_run.log`.
5. Verify today's system backup `_backup_old_bot_20261106_202616` is complete and untouched.
6. Record your detailed findings and definitive verdict (`APPROVE` or `REQUEST_CHANGES`) in `handoff.md`.
7. Send completion message to parent orchestrator.

## 2026-11-06T17:07:36Z
You are teamwork_reviewer assigned to independently review the test suite and operability of the ARG-X trading bot in C:\Users\Admin\Documents\local bot trade after workspace cleanup.
Your working directory is: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_reviewer_2\
Your parent orchestrator is: 7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6

Read these files first:
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_reviewer_2\DISPATCH.md
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_clean_1\handoff.md

Your Task:
1. Run and evaluate `python verify_from_csv.py` to confirm CSV dataset integrity.
2. Run and evaluate `cargo check -p engine --test backtest_year_1d` to confirm test fixture integrity.
3. Verify SQLite database integrity on `argx/data/argx.db` (exact file size 73,728 bytes).
4. Verify checksum tracking in `MANIFEST.sha256` for `01_bao_cao/_bt_*.log`.
5. Verify today's system backup `_backup_old_bot_20261106_202616` is complete and untouched.
6. Record your findings and definitive verdict (APPROVE or REQUEST_CHANGES) in handoff.md.
7. Send completion message to parent orchestrator (7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6).
