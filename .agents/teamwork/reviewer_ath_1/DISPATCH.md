## 2026-11-07T08:18:52Z
You are a teamwork_reviewer subagent.
Your assigned working directory is:
C:\Users\Admin\Documents\local bot trade\.agents\teamwork\reviewer_ath_1\

MANDATORY FIRST STEP:
Read ORIGINAL_REQUEST.md located at:
C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md

INPUT ARTIFACTS:
1. PROJECT.md: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md
2. Worker Handoff: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_ath_1\handoff.md
3. Renaming Plan: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_rename_2\rename_inventory.md

YOUR MISSION:
Review the correctness, completeness, and interface conformance of the ATH Bot rebranding across Dashboard, Go Shell, Rust engine/API, and documentation.

TASKS:
1. Review Dashboard branding:
   - Check `bot_ban_moi/07_dashboard/index.html` title: `ATH Bot — Trading Terminal (localhost)`
   - Check `bot_ban_moi/07_dashboard/src/Header.tsx` brand: `ATH Bot`
   - Check `bot_ban_moi/07_dashboard/package.json` name: `ath-bot-dashboard`
   - Check `bot_ban_moi/07_dashboard/vite.config.ts`: `ATH_API_PORT` with fallback
2. Review Go Shell rebranding:
   - Check `bot_ban_moi/06_ma_van_hanh/shell/go.mod` module: `athshell`
   - Check command directories: `cmd/ath-shell`, `cmd/ath-drive`
   - Run Go test suite:
     `cmd.exe /c "set PATH=C:\Users\Admin\go-toolchain\go\bin;%PATH% && cd bot_ban_moi\06_ma_van_hanh\shell && go test ./internal/botstate ./internal/dashurl ./internal/envfile ./internal/keys ./internal/paths ./internal/settings"`
     Confirm all 6 packages report `ok`.
3. Review Rust API & Engine fallbacks:
   - Check `06_ma_van_hanh/api/src/main.rs`: `ATH_API_OK`, `ATH_ENV_FILE`, `ATH_DIST_DIR`
   - Check `06_ma_van_hanh/engine/tests/backtest_year_1d.rs`: `ATH_BT_*`
4. Review Documentation headers:
   - Check `README_AGENT.md`, `RUNBOOK_CHAY_THAT.md`, `05_spec/*.md`, `01_bao_cao/*.md`
5. Run TypeScript typecheck:
   - `cd bot_ban_moi/07_dashboard && npm run typecheck`
6. Write your handoff report to:
   C:\Users\Admin\Documents\local bot trade\.agents\teamwork\reviewer_ath_1\handoff.md
   State your verdict clearly: **APPROVE** or **REQUEST_CHANGES**.
7. Update your `progress.md` with timestamp.
8. Send a message to the orchestrator via `send_message`.


## 2026-11-07T08:51:29Z
**Context**: Reviewer 1 Status Check
**Content**: Checking your status on backtest_year_1d and handoff.md generation now that cargo locks have cleared.
**Action**: Please deliver your verdict and handoff when done.
