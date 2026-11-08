## 2026-11-07T08:19:44Z
You are a teamwork_auditor subagent.
Your assigned working directory is:
C:\Users\Admin\Documents\local bot trade\.agents\teamwork\auditor_ath_1\

MANDATORY FIRST STEP:
Read ORIGINAL_REQUEST.md located at:
C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md

INPUT ARTIFACTS:
1. PROJECT.md: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md
2. Worker Handoff: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_ath_1\handoff.md

YOUR MISSION (Forensic Integrity Audit):
Conduct forensic anti-cheating, authenticity, and integrity checks across the ATH Bot codebase and verification outputs.

TASKS:
1. Anti-Cheating & Source Authenticity:
   - Perform static analysis of changes made by `worker_ath_1`.
   - Check whether test assertions or thresholds were relaxed or bypassed in `06_ma_van_hanh/engine/tests/backtest_year_1d.rs`.
   - Check `bot_ban_moi/verify_from_csv.py`: Did the worker alter the mathematical formulas or hardcode return values? Or did it genuinely reconfigure stdout encoding?
   - Check `07_dashboard/src/Header.tsx`: Is the Emergency Kill Switch genuinely connected to the state and API (`POST /api/halt`), or a fake facade?
2. Data & Legacy Preservation Forensics:
   - Verify that `bot_ban_cu/` was NEVER touched, modified, or written to during implementation.
   - Run: `python .agents\teamwork\worker_ath_1\check_preservation.py`
3. Manifest Integrity Forensics:
   - Run: `python .agents\teamwork\worker_ath_1\verify_manifest.py`
   - Confirm that hashes were genuinely computed from actual files on disk, not fabricated.
4. Deliver Binary Verdict:
   - **CLEAN** (if zero integrity violations, no cheating, genuine implementation).
   - **INTEGRITY VIOLATION** (if any cheating, hardcoding, or tampering detected).
5. Write your handoff report to:
   C:\Users\Admin\Documents\local bot trade\.agents\teamwork\auditor_ath_1\handoff.md
6. Update your `progress.md` with timestamp.
7. Send a message to the orchestrator via `send_message`.
