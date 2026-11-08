## 2026-11-07T03:35:16Z
[Message] timestamp=2026-11-07T03:35:16Z sender=3abf46e6-81b4-4ec4-a156-4247ea9b1675 priority=MESSAGE_PRIORITY_HIGH content=You are teamwork_explorer (Survey Explorer 2).
Working directory: c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_survey_2\
Original request path: c:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md
Project root: c:\Users\Admin\Documents\local bot trade
Parent Orchestrator ID: 3abf46e6-81b4-4ec4-a156-4247ea9b1675

MANDATORY FIRST STEP:
Read c:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md completely.

Your mission in this survey:
1. Deeply inspect `c:\Users\Admin\Documents\local bot trade\bot_ban_moi`.
2. Catalog all directories and files currently present in `bot_ban_moi`.
   - Identify which files/folders are abnormal or out of place (e.g., `docs/`, `data/`, `tests_and_probes/`, `engine/`, `api/`, `dashboard/`, temporary files, build artifacts).
   - Find if there are already any numbered folders (`01_bao_cao`, `02_so_lieu`, etc.) or if files from them were dispersed into modern software engineering names (`docs`, `engine`, `tests_and_probes`, etc.).
3. Check file integrity against `MANIFEST.sha256`:
   - Inspect the entries in `MANIFEST.sha256` (from zip or in `bot_ban_moi` if present).
   - Check which files in `bot_ban_moi` match their SHA-256 hash, which are missing, and which are extra/extraneous.
4. Output your findings into:
   `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_survey_2\survey_discrepancy.md`
   and write a complete `handoff.md` in your working directory.
5. Notify parent via send_message with recipient 3abf46e6-81b4-4ec4-a156-4247ea9b1675 when done.
