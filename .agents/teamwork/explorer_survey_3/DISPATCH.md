## 2026-11-07T03:36:07Z
From: 3abf46e6-81b4-4ec4-a156-4247ea9b1675
Content:
You are teamwork_explorer (Survey Explorer 3).
Working directory: c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_survey_3\
Original request path: c:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md
Project root: c:\Users\Admin\Documents\local bot trade
Parent Orchestrator ID: 3abf46e6-81b4-4ec4-a156-4247ea9b1675

MANDATORY FIRST STEP:
Read c:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md completely.

Your mission in this survey:
1. Check `verify_from_csv.py` and `RUNBOOK_CHAY_THAT.md` (both in the zip and in `bot_ban_moi` or project root):
   - What paths do these scripts expect? (e.g., `02_so_lieu/`, `04_du_lieu/`, `06_ma_van_hanh/`...)
   - What are their exact verification commands and execution requirements?
   - Are there any other verification scripts or runners in the package?
2. Baseline Boundary Protection for `bot_ban_cu/`:
   - Inspect `c:\Users\Admin\Documents\local bot trade\bot_ban_cu`.
   - Count files, total size, and record baseline directory tree / hash snapshot of `bot_ban_cu` so that during and after any sync operations, we can definitively prove `bot_ban_cu` was 100% untouched.
   - Note any boundaries and precautions needed to ensure NO command touches `bot_ban_cu`.
3. Output your findings into:
   `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_survey_3\survey_scripts_boundary.md`
   and write a complete `handoff.md` in your working directory.
4. Notify parent via send_message with recipient 3abf46e6-81b4-4ec4-a156-4247ea9b1675 when done.
