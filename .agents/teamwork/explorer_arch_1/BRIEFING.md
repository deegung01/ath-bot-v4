# BRIEFING — 2026-11-07T11:06:00Z

## Mission
Investigate codebase architecture in bot_ban_moi/ vs bot_ban_cu/, inspect Go shell, Rust engine, API, and Dashboard, identify root causes of startup/runtime errors, legacy references, hardcoded paths, build configurations, and propose structural fixes.

## 🔒 My Identity
- Archetype: explorer
- Roles: Architecture & Legacy Investigator
- Working directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_1
- Original parent: ed746d6d-d4de-4c9e-b06c-d6da0c166eb9
- Milestone: Investigation & Architecture Analysis

## 🔒 Key Constraints
- Read-only investigation — do NOT implement
- Write reports and analysis files ONLY in own working directory (.agents/teamwork/explorer_arch_1)
- Never place source code, tests, or data files in .agents/teamwork/
- Never create or use .bat files

## Current Parent
- Conversation ID: ed746d6d-d4de-4c9e-b06c-d6da0c166eb9
- Updated: not yet

## Investigation State
- **Explored paths**:
  - Workspace root: `C:\Users\Admin\Documents\local bot trade`
  - `bot_ban_moi/` (all subdirectories `01_bao_cao` to `07_dashboard`, `ath_bot`, `argx`, `target`)
  - `06_ma_van_hanh/shell`: `cmd/ath-shell`, `internal/*`, `bin/`, `scripts/build.sh`, `go.mod`
  - `06_ma_van_hanh/engine`: `Cargo.toml`, `src/lib.rs`, `src/paper_runner.rs`, `src/bin/`
  - `06_ma_van_hanh/api`: `Cargo.toml`, `src/main.rs`, `src/app.rs`, `src/store.rs`
  - `07_dashboard`: `package.json`, `vite.config.ts`, `src/api.ts`, `src/App.tsx`, `dist/`
  - Root `.bat` files: `CHAY_ATH_BOT.bat`, `MO_GIAO_DIEN_DASHBOARD.bat`
- **Key findings**:
  1. `bot_ban_cu/` does not exist in workspace; `README.md` references it as past archive.
  2. Rust workspace (`engine` + `api`) compiles cleanly (`cargo check` exited 0).
  3. Dashboard builds cleanly with 0 errors (`npm run build` in 7.25s).
  4. Axum `api` binary serves BOTH the REST API and the static React dashboard from `dashboard/dist` on port 8787.
  5. Go shell (`cmd/ath-shell`) manages the lifecycle of `api.exe`/`ath_bot.exe`, probing `/health` and launching browser to `http://127.0.0.1:8787`.
  6. Startup failure root cause: Rust core binary (`api.exe` / `ath_bot.exe`) was never compiled into `target/release/` or placed alongside the shell, so clicking "Chạy bot" or "Mở dashboard" fails with "Không tìm thấy nhân Rust (argx.exe)".
  7. Go test failure root cause: `cmd/argx-shell` was renamed to `cmd/ath-shell`, but `internal/ui/design_test.go:162` and `scripts/build.sh:17` still hardcode `..\..\cmd\argx-shell\main.go`.
  8. Two legacy `.bat` files exist in workspace root violating R2.
- **Unexplored areas**: None. All components in scope investigated.

## Key Decisions Made
- Confirmed full architectural flow: Go Shell -> spawns Rust Core (Axum API + Trading Engine) -> Axum serves React Dashboard directly -> browser opens `http://127.0.0.1:8787`.
- Synthesized 5 root causes and detailed technical remediation steps for implementation team.

## Artifact Index
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_1\BRIEFING.md — Working memory & identity
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_1\progress.md — Liveness heartbeat
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_1\handoff.md — 5-component handoff report
