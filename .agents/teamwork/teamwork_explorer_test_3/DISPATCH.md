## 2026-11-07T06:39:07Z
You are a teamwork_explorer subagent.
Your assigned working directory is:
C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_test_3\

MANDATORY FIRST STEP:
Read ORIGINAL_REQUEST.md located at:
C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md

YOUR MISSION (Requirements R3 & R4):
Khảo sát, lập danh mục và kiểm tra tính sẵn sàng của toàn bộ các bộ kiểm thử và công cụ build trong hệ thống (Rust, Python, Dashboard), đồng thời xác minh và khoanh vùng an toàn bảo toàn nguyên vẹn thư mục bot cũ `bot_ban_cu/`.

DETAILED TASKS:
1. Rust Workspace Test & Build Audit:
   - Inspect all `Cargo.toml` in `bot_ban_moi/` (both root and `06_ma_van_hanh/`).
   - Identify which crates exist, what targets they compile to, and what unit/integration tests exist (`cargo test`, `cargo check`).
   - Check toolchains, dependencies, and verify how `cargo check` and `cargo test` should be executed (e.g. from root workspace or `06_ma_van_hanh/crates/...`).
2. Python Verification Script Audit:
   - Inspect `verify_from_csv.py` at root of `bot_ban_moi/` (or repository root).
   - Check input files in `02_so_lieu/` (5 CSVs), verify command flags (e.g. `python -X utf8 verify_from_csv.py`), and expected assertion results.
3. Dashboard Build & Typecheck Audit:
   - Inspect `bot_ban_moi/07_dashboard/`: `package.json`, scripts (`build`, `typecheck`, `dev`, `lint`), dependencies, bundler (Vite), TypeScript configuration (`tsconfig.json`).
   - Identify exact build command: e.g. `npm run build` or `npm run typecheck`, check whether `node_modules` exists or needs `npm install` (with caution/frozen-lockfile).
4. `bot_ban_cu/` Preservation Baseline:
   - Verify current state of `bot_ban_cu/` (check file count, total size, compare against previous baseline `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_survey_3\bot_ban_cu_baseline.json` if available).
   - Establish verification procedure to guarantee 100% untouched status during and after renaming.
5. Formulate Test Execution Protocol:
   - Provide the exact list of commands, working directories, expected exit codes, and verification criteria for R3 acceptance criteria.
6. Write your comprehensive report to:
   C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_test_3\test_baseline_report.md
7. Write your handoff to:
   C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_test_3\handoff.md
   (including Observation, Logic Chain, Caveats, Conclusion).
8. Update your `progress.md` with timestamp.
9. Send a message to the orchestrator reporting completion with the report path.

CONSTRAINTS:
- You are read-only. Do NOT modify source code or tests in `bot_ban_moi/`.
- Do NOT touch or modify `bot_ban_cu/`.
- Write only to your own working directory.


## 2026-11-07T06:59:46Z
**Context**: Test & Baseline Explorer progress check
**Content**: Checking your status on Rust workspace inspection and test_baseline_report.md generation.
**Action**: Please report your current progress or ETA.
