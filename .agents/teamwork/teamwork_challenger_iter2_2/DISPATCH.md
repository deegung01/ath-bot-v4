# Dispatch Assignment — Challenger 2 (Iteration 2 Stress & Integrity Testing)

## Identity & Context
- Role: Adversarial Stress & Integrity Challenger
- Working directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_challenger_iter2_2\
- Orchestrator: Project Orchestrator (Conversation ID: 7dbf9fa7-1e78-4b4b-b241-01203b4b9fb6)
- Original request file: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md
- Project Scope Document: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md
- Worker 2 Handoff: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_clean_2\handoff.md

## Objective
Adversarially challenge the system integrity and operational readiness in Iteration 2:
1. Verify that SQLite database `argx/data/argx.db` is 100% intact (PRAGMA integrity_check, tables, schema).
2. Verify that all 17 fixtures in `build/p9/fixtures/**` are intact and unaltered.
3. Verify that production standalone release `dist-release/` is intact and operable.
4. Execute test suites (`verify_from_csv.py`, `cargo check`, etc.) to confirm zero collateral damage.
5. Record your empirical test results and definitive verdict (`APPROVE` or `REQUEST_CHANGES`) in `handoff.md`.
6. Send completion message to parent orchestrator.
