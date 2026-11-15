# Project: ATH Bot Modernization & Rust Migration

## Architecture
- **Desktop Launcher (`ATH-Bot.exe`)**: Native Windows GUI application written in Rust (`#![windows_subsystem = "windows"]`), utilizing `windows-sys` Win32 API. Spawns and supervises `ath_bot.exe` inside a Windows Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`), provides configuration UI with strict security invariants, and opens default browser to verified loopback dashboard.
- **Backend Core & API (`ath_bot.exe`)**: Rust async service (Axum + Tokio + rusqlite + alloy) providing local execution engine for Arbitrum One (Uniswap v3) and Solana (Jupiter v6), strict loopback binding (`127.0.0.1:8787`), Bearer token authentication, local 2-way Telegram bot long-polling, emergency kill-switch (`HALT`), and static dashboard serving.
- **Web Dashboard (`bot_ban_moi/07_dashboard/`)**: React 19 + TypeScript + Tailwind CSS crypto trading terminal (Obsidian Pro dark aesthetic). Zero-CDN local loopback architecture, embedded TradingView Lightweight Charts, real-time KPI metrics, active trades, decision logs, Telegram status widget, and interactive security controls.
- **Commercial Release Distribution (`release/ATH-Bot/`)**: Standalone, portable Windows x64 distribution containing native executables (`ATH-Bot.exe`, `ath_bot.exe`), static web assets, config templates, and documentation. Strictly ZERO `.bat` or `.cmd` files.

## Feature Inventory
| # | Feature | Description | Milestone | Source |
|---|---------|-------------|-----------|--------|
| 1 | Rust Win32 GUI Subsystem | Pure Windows GUI launcher with `#![windows_subsystem = "windows"]`, zero console flash | M2 | R1, survey |
| 2 | Elimination of Go Dependencies | Complete removal of Go compilation and runtime requirements | M2 | R1, survey |
| 3 | Job Object Process Lifecycle | Supervise `ath_bot.exe` lifecycle via Win32 Job Object with `KILL_ON_JOB_CLOSE` | M2 | R1, survey |
| 4 | Launcher Network Selector Dropdown | Dropdown combo strictly restricted to `Arbitrum One` and `Solana` | M2 | R4, survey |
| 5 | Launcher Permanent Key Masking | Private key input masked with `••••••••`, zero reveal button, derivation match verification | M2 | R4, survey |
| 6 | Launcher Token Generator | In-place 32-byte hex crypto random generator button with Show/Hide toggle | M2 | R4, survey |
| 7 | Loopback Browser Launch | Open default browser to verified loopback `http://127.0.0.1:8787/` on background thread | M2 | survey |
| 8 | Atomic `.env` Management | Safe reading/writing of `.env` configuration with `.env.bak.<timestamp>` backup | M2 | survey |
| 9 | Modern Dark Terminal Aesthetic | Obsidian Pro high-contrast trading aesthetic with semantic CSS tokens | M1 | R2, survey |
| 10 | Dashboard Font Stack Clean-up | Replace missing `.woff2` font declarations with system Inter/JetBrains Mono (0 CDN) | M1 | R2, survey |
| 11 | Dashboard Network Selector | Interactive UI dropdown indicator strictly limited to Arbitrum One and Solana | M1 | R2, R4, survey |
| 12 | Dashboard Token Generator & Toggle | In-place 32-hex crypto generator button and password Show/Hide toggle in Header | M1 | R2, R4, survey |
| 13 | Dashboard Wallet Address Toggle | Show/Hide privacy toggle for wallet address display | M1 | R2, R4, survey |
| 14 | Dashboard Telegram Status Widget | Visual indicator for local 2-way Telegram bot polling status, username, last command | M1 | R2, survey |
| 15 | Real-time Event Log Ticker | Live terminal ticker streaming decision cycles, fills, and risk gate triggers | M1 | R2, survey |
| 16 | Dynamic Block Explorer Links | Smart explorer links for Arbiscan (Arbitrum) and Solscan (Solana) | M1 | survey |
| 17 | Static Dashboard Production Build | Optimized Vite build synced to backend static web serving root | M1 | survey |
| 18 | Strict Loopback REST API Binding | Backend strictly binds to `127.0.0.1:8787` (Law L5), terminates if external | M4 / E2E | R3, survey |
| 19 | Constant-Time Bearer Auth | All `/api/**` endpoints enforce constant-time `Authorization: Bearer <token>` | M4 / E2E | R3, survey |
| 20 | Arbitrum One Execution Verification | Uniswap v3 SwapRouter02 / QuoterV2 / ArbGasInfo L1 fee calculation contracts | M4 / E2E | R3, survey |
| 21 | Solana Execution Verification | Base58 ed25519 key/address validation, 5k lamports base + priority fee model, Jupiter simulation | M4 / E2E | R3, survey |
| 22 | Local 2-Way Telegram Bot Verification | Long-polling loop, single-user chat ID authorization, `/status`, `/mode`, `/ping` commands | M4 / E2E | R3, survey |
| 23 | Emergency Kill-Switch Contract | Immediate halt via `POST /api/halt` creating `data/HALT` and resume via `POST /api/resume` | M4 / E2E | R3, survey |
| 24 | Parameter Persistence Verification | Parameter updates in `.env` survive restarts and are faithfully applied | M4 / E2E | R3, survey |
| 25 | Zero Batch File Packaging Policy | Verification that distribution package contains strictly 0 `.bat` or `.cmd` files | M3 | R4, survey |
| 26 | Release Binary & Asset Sync | Package `ATH-Bot.exe`, `ath_bot.exe`, `dashboard/dist/`, and assets into `release/ATH-Bot/` | M3 | R4, survey |
| 27 | Final Commercial ZIP Distribution | Build clean `release/ATH-Bot-v1.0.0-windows-x64.zip` ready for commercial distribution | M3 | R4, survey |

## Milestones
| # | Name | Scope | Dependencies | Status |
|---|------|-------|-------------|--------|
| M1 | Modern Web Dashboard UI Redesign | Components, Obsidian Pro CSS tokens, Header security controls (network dropdown, token gen/toggle, wallet toggle), Telegram widget, event log ticker, Vite production build | none | DONE |
| M2 | Rust Desktop Launcher Migration | Rust Win32 GUI crate `launcher` (`ATH-Bot.exe`), `#![windows_subsystem = "windows"]`, Job Object lifecycle, security settings dialog, atomic env, zero Go dependencies | none | DONE |
| M3 | Commercial Packaging & Distribution Sync | Sync binaries and assets into `release/ATH-Bot/`, rebuild release zip, zero `.bat`/`.cmd` audit, verify PE header | M1, M2 | DONE |
| M4 | Final Acceptance: 100% E2E Verification & Adversarial Hardening | Pass 100% E2E test suite (Tiers 1-4) published by E2E track, then Tier 5 adversarial hardening | M1, M2, M3, E2E | DONE |

## Interface Contracts
### Launcher (`ATH-Bot.exe`) ↔ Backend Core (`ath_bot.exe`)
- **Invocation**: `ath_bot.exe` spawned with flags `CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP`.
- **Supervision**: Associated with Win32 Job Object configured with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
- **Readiness**: Launcher scans child stdout for `ARGX_API_OK <url>` and polls `GET http://127.0.0.1:8787/health`.
- **Shutdown**: Closed gracefully via `TerminateJobObject` or process kill upon launcher window closure.

### Web Dashboard ↔ Backend REST API (`http://127.0.0.1:8787`)
- **Headers**: `Authorization: Bearer <DASHBOARD_AUTH_TOKEN>`, `Accept: application/json`.
- **Endpoints**:
  - `GET /health` -> `{ ok: true, local: true, uptimeMs: number }` (public, no auth)
  - `GET /api/status` -> Operational status, network, mode, equity, gas
  - `GET /api/market` -> Pool stats, consensus prices, swap calculations
  - `GET /api/candles?tf=...` -> TradingView OHLCV candle bars
  - `GET /api/ledger?limit=50` -> Trade history, order records, PnL
  - `GET /api/telegram/status` -> `{ enabled: bool, active: bool, botUsername: string, lastQuery: string, ... }`
  - `POST /api/halt` -> Emergency kill switch trigger
  - `POST /api/resume` -> Resume execution

### Configuration Interface (`.env`)
- **Path**: Co-located `.env` in release folder or development root.
- **Invariants**:
  - `NETWORK`: Strictly `"Arbitrum One"` or `"Solana"`
  - `CHAIN_ID`: `42161` (Arbitrum) or `101` / `solana-mainnet` (Solana)
  - `PRIVATE_KEY`: Valid EVM (0x+64 hex) or Solana (Base58/hex), matching derived `WALLET_ADDRESS`
  - `DASHBOARD_AUTH_TOKEN`: Minimum 16 characters (recommended 32-byte hex)
  - `DASHBOARD_HOST`: Strictly loopback `127.0.0.1`

## Code Layout
- `bot_ban_moi/06_ma_van_hanh/launcher/` — Rust Win32 GUI Launcher crate (`ATH-Bot.exe`)
- `bot_ban_moi/06_ma_van_hanh/api/` — Rust backend engine & REST API server (`ath_bot.exe`)
- `bot_ban_moi/06_ma_van_hanh/engine/` — Core trading logic, multi-chain rules, and risk gates
- `bot_ban_moi/07_dashboard/` — React 19 + TypeScript + Vite Web Dashboard
- `release/ATH-Bot/` — Clean commercial release package
- `release/ATH-Bot-v1.0.0-windows-x64.zip` — Compressed release archive
- `tests/e2e/` — Independent E2E test suites
