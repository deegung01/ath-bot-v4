# BRIEFING — 2026-11-07T17:15:00Z

## Mission
Investigate Axum backend API contracts, dashboard build & asset pipeline, commercial release packaging (`release/ATH-Bot/`), and independent verification methods.

## 🔒 My Identity
- Archetype: explorer
- Roles: Backend API contract analyzer, build system & commercial packaging investigator, verification designer
- Working directory: c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_dash_3\
- Original parent: 556138a6-5ab0-4261-a088-08990b47f83c
- Milestone: milestone_1_investigation

## 🔒 Key Constraints
- Read-only investigation — do NOT implement
- Do NOT modify source code files
- Zero .bat file usage
- Maintain exact Axum API data fidelity
- Communicate only via files and send_message to parent

## Current Parent
- Conversation ID: 556138a6-5ab0-4261-a088-08990b47f83c
- Updated: 2026-11-07T17:15:00Z

## Investigation State
- **Explored paths**:
  - `bot_ban_moi/06_ma_van_hanh/api/src/{app.rs, main.rs, status.rs, market.rs, ledger.rs, halt.rs, host.rs}`
  - `bot_ban_moi/06_ma_van_hanh/shell/` (`cmd/ath-shell/main.go`, `internal/ui/ui.go`)
  - `bot_ban_moi/07_dashboard/` (`package.json`, `vite.config.ts`, `index.html`, `src/api.ts`, `src/types.ts`, `src/poll.ts`, `src/App.tsx`, `mau_thiet_ke/`)
  - `release/ATH-Bot/` (`.env`, `ATH-Bot.exe`, `ath_bot.exe`, `dashboard/dist/`, `HUONG_DAN_SU_DUNG.txt`)
  - `release/ATH-Bot-v1.0.0-windows-x64.zip`
- **Key findings**:
  - Full Axum route catalog & JSON payload structures mapped (`/health`, `/api/status`, `/api/market`, `/api/candles`, `/api/ledger`, `/api/trades`, `/api/cycles`, `/api/decisions`, `/api/alerts`, `/api/halt`, `/api/resume`, `/halt`, `/resume`).
  - Auth token strictly enforced via `Authorization: Bearer <token>` in header (never in query params or URLs).
  - Loopback-only enforcement (`127.0.0.1:8787`).
  - `ATH-Bot.exe` is a native Go Win32 launcher that spawns `ath_bot.exe` (Rust Axum core) inside a Win32 Job Object and uses Win32 `ShellExecuteW` to open browser without any `.bat` files.
  - Dashboard build produces self-contained relative bundles with `base: './'`.
  - Packaging synchronization requires cleaning stale assets in `release/ATH-Bot/dashboard/dist/assets/` before copying fresh bundle from `bot_ban_moi/07_dashboard/dist/`.
  - Re-pack zip with native PowerShell `Compress-Archive`.
- **Unexplored areas**: None for Explorer 3 scope.

## Key Decisions Made
- Confirmed exact JSON schema contracts for all API endpoints.
- Defined clear, independent, script-free verification protocol using native PowerShell web requests and process checks.

## Artifact Index
- DISPATCH.md — Task dispatch and assignment instructions
- BRIEFING.md — Persistent working memory
- progress.md — Liveness and execution heartbeat
- handoff.md — Final structured handoff report
