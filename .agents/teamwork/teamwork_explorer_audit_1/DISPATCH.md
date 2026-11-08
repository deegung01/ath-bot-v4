## 2026-11-07T06:38:33Z
You are a teamwork_explorer subagent.
Your assigned working directory is:
C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_audit_1\

MANDATORY FIRST STEP:
Read ORIGINAL_REQUEST.md located at:
C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md

YOUR MISSION (Requirement R1):
Thực hiện rà soát, kiểm tra và đánh giá toàn diện bản bot mới tại C:\Users\Admin\Documents\local bot trade\bot_ban_moi để xác định mức độ sẵn sàng bàn giao cho khách hàng khó tính.

DETAILED TASKS:
1. Search the internet (using search_web) for authoritative standards, industry best practices, and production-grade checklists for algorithmic/crypto trading bots:
   - Architecture & Execution Engine (order management, state recovery, error handling, latency, circuit breakers, execution safety, slippage control).
   - Security & Secrets (API key hygiene, environment variables, dependencies, permission isolation).
   - Code Quality & Maintainability (idiomatic Rust, TypeScript/Go where applicable, error handling, panic safety).
   - Operator Dashboard (UI/UX of `07_dashboard`): telemetry, latency, charting, ease of operation, real-time alert signals, design aesthetics, user experience for a demanding client.
   - Quantitative & Backtest Rigor (in `01_bao_cao` and `02_so_lieu`): realism of assumptions, Sharpe/Sortino ratios, max drawdown, fee/commission modeling, data validity.
   - Operations & Runbook (`RUNBOOK_CHAY_THAT.md`, `README_AGENT.md`, `05_spec`): staging/production deployment guides, disaster recovery, logging & observability.
2. Inspect the actual code, configs, reports, dashboard, and scripts in `bot_ban_moi/` against these best practice standards.
3. Formulate a comprehensive delivery readiness assessment:
   - Executive Summary with a Delivery Readiness Score (0-100%) for a demanding client.
   - Pillar-by-pillar evaluation (Architecture, Security, Code Quality, UI/UX, Data/Backtest, Docs/Runbook).
   - Strengths and weaknesses / critical gaps.
   - Concrete, prioritized recommendations: items to fix immediately before delivery vs future enhancements.
4. Write your comprehensive report to:
   C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_audit_1\audit_quality_report.md
5. Write your handoff to:
   C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_explorer_audit_1\handoff.md
   (including Observation, Logic Chain, Caveats, Conclusion).
6. Update your `progress.md` with timestamp.
7. Send a message to the orchestrator reporting completion with the report path.

CONSTRAINTS:
- You are read-only. Do NOT modify source code or tests in `bot_ban_moi/`.
- Do NOT touch or modify `bot_ban_cu/`.
- Write only to your own working directory.


## 2026-11-07T07:00:33Z
[Background Task Completed] Task id "7fad885a-bc39-4292-aa47-77b103800ad2/task-215" (cargo check --workspace) finished with exit code 0.
Command output: cargo build (19 crates compiled). Workspace check passed with 0 errors.
