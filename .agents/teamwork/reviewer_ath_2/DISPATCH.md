## 2026-11-07T08:19:06Z
You are a teamwork_reviewer subagent.
Your assigned working directory is:
C:\Users\Admin\Documents\local bot trade\.agents\teamwork\reviewer_ath_2\

MANDATORY FIRST STEP:
Read ORIGINAL_REQUEST.md located at:
C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md

INPUT ARTIFACTS:
1. PROJECT.md: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md
2. Worker Handoff: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_ath_1\handoff.md

YOUR MISSION:
Review build artifacts, Dashboard bundling, and the cryptographic validity of MANIFEST.sha256.

TASKS:
1. Verify Dashboard build:
   - Run in PowerShell:
     `Set-Location "bot_ban_moi\07_dashboard"; npm run build`
   - Check that `07_dashboard/dist/` is produced and contains `index.html` and bundled assets.
   - Verify that `bot_ban_moi/07_dashboard/public/vendor/lightweight-charts.standalone.production.js` exists and is copied into `dist/vendor/` or served properly.
2. Cryptographic Manifest Verification:
   - Execute verification:
     `python .agents\teamwork\worker_ath_1\verify_manifest.py`
   - Confirm all files declared in `bot_ban_moi/MANIFEST.sha256` match SHA-256 hashes 100%.
   - Verify that header contains `# MANIFEST.sha256 — ATH Bot agent-pack; ...`.
3. Verify Python CSV script:
   - Run in standard PowerShell console without special flags:
     `python bot_ban_moi\verify_from_csv.py`
   - Confirm it completes with exit code 0 and prints the 5 CSV audit sections cleanly.
4. Write your handoff report to:
   C:\Users\Admin\Documents\local bot trade\.agents\teamwork\reviewer_ath_2\handoff.md
   State your verdict clearly: **APPROVE** or **REQUEST_CHANGES**.
5. Update your `progress.md` with timestamp.
6. Send a message to the orchestrator via `send_message`.
