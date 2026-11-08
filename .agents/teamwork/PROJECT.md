# Project: ATH Bot Commercial Enterprise Edition — Multi-Chain, Telegram & Modern UI

## Architecture
- **Canonical Product Name**: **ATH Bot** (Commercial Enterprise Edition)
- **Primary Executable**: `ATH-Bot.exe` (Native Go 1.22.5 Win32 GUI Launcher, compiled with `-H=windowsgui -s -w` and embedded PE Icon Resource, zero console window, Win32 Job Object supervisor).
- **Backend Core**: `ath_bot.exe` (Rust 2021 multi-threaded execution engine + Axum HTTP API + `tower-http` `ServeDir` static web server).
- **Frontend Dashboard**: React 19 + TypeScript + Vite 7 + Tailwind CSS (`bot_ban_moi/07_dashboard/`) with 100% offline Lightweight Charts, self-hosted typography, relative asset paths (`base: './'`).
- **Single Port Unification**: Sole loopback port `http://127.0.0.1:8787` (Hard Security Rule: binds only to `127.0.0.1`, serving both REST API `/api/**` and Dashboard static assets `/`).
- **Multi-Chain Architecture**:
  - **Arbitrum One (ARB)**: EVM Chain ID 42161, secp256k1 keys, EIP-55 0x addresses, L2 base fee + L1 ArbGasInfo precompile, Uniswap v3 fee tiers.
  - **Solana (SOL)**: Chain ID `solana-mainnet`, ed25519 keys, Base58 32-44 char addresses, 5,000 lamports base fee + MicroLamports Compute Units priority fee, Jupiter v6 Quote/Swap interface.
- **Independent 2-Way Local Telegram Bot**:
  - Direct local long-polling (`getUpdates`) from client machine to `https://api.telegram.org/bot<token>/getUpdates`.
  - Zero centralized server / zero shared server.
  - Two-way command handling: `/status`, `/help`, `/ping`, `/balance`, `/mode`.
- **Win32 Security & Modern UX**:
  - Deep Slate Dark Theme (`#0E1117`, `#161B22`, `#2B313A`, DWM Dark Titlebar).
  - Network Dropdown Selector (`COMBOBOX` with `CBS_DROPDOWNLIST`, strict selection: Arbitrum One, Solana).
  - Permanent Private Key Masking (`ES_PASSWORD`, bullet ●, permanent mask, zero show toggle).
  - Dashboard Auth Token Generator: Instant secure 32-hex token creation button `[Tạo]`.
- **Zero Batch File Policy**: 100% elimination of all `.bat` / `.cmd` scripts. Native Win32 execution only.
- **Commercial Distribution**: Standalone directory `release/ATH-Bot/` and archive `release/ATH-Bot-v1.0.0-windows-x64.zip`.

## Feature Inventory
| # | Feature | Description | Milestone | Source |
|---|---------|-------------|-----------|--------|
| F1 | Win32 Dark Slate Commercial Theme | Modernize Go launcher (`ATH-Bot.exe`) and Settings window with Deep Slate dark theme, DWM dark titlebar, and pill badges | M1 | Explorer 1 |
| F2 | Win32 Network Dropdown Selector | Replace manual text with `CBS_DROPDOWNLIST` combobox supporting Arbitrum and Solana, auto-filling defaults | M1 | Explorer 1 |
| F3 | Permanent Private Key Masking | Permanently mask `PRIVATE_KEY` input with `ES_PASSWORD`, eliminate show button, never reveal plaintext | M1 | Explorer 1 |
| F4 | Instant Dashboard Token Generator | Add `[Tạo]` button next to `DASHBOARD_AUTH_TOKEN` to generate secure 32-hex random token via `crypto/rand` | M1 | Explorer 1 |
| F5 | Cyber Dark Glassmorphism Dashboard UI | Upgrade React dashboard to Cyber Dark Glassmorphism (`#0B0E14`, `#121722`), glowing decision aura, and pulse radar | M2 | Explorer 2 |
| F6 | Dynamic Multi-Chain Dashboard Badges | Display live network badge (Arbitrum L2 gas vs Solana Priority fee/CU), adapt `SwapDetailView` and explorer URLs | M2 | Explorer 2 |
| F7 | Dashboard Build & 100% API Binding | Maintain 100% live API polling (`127.0.0.1:8787`), pass TypeScript check and build static production bundle `dist/` | M2 | Explorer 2 |
| F8 | Local 2-Way Telegram Long-Polling | Implement direct local long-polling Telegram bot in Rust (`getUpdates`), strictly independent, supporting `/status` | M3 | Explorer 3 |
| F9 | Multi-Chain Engine: Arbitrum & Solana | Support Solana Base58 keys, RPC client, 5000 lamports + priority fee model, Jupiter quote/swap interface | M3 | Explorer 3 |
| F10 | Commercial Build & Packaging | Build Go launcher, Rust engine, sync Dashboard bundle, package `release/ATH-Bot/` & ZIP, verify zero `.bat` | M4 | Explorer 3 |
| F11 | Independent Multi-Agent Verification Gate | Reviewers (UI & Packaging), Challengers (Runtime, Telegram & Multi-chain), Forensic Auditor (Clean integrity) | M5 | All Explorers |

## Milestones
| # | Name | Scope | Dependencies | Status |
|---|------|-------|-------------|--------|
| M1 | Launcher Win32 GUI & Settings Window Redesign | F1, F2, F3, F4 (Go shell: Dark theme, Network dropdown, Masked PK, Generate token) | None | PLANNED |
| M2 | Web Dashboard Commercial UI Redesign & Build | F5, F6, F7 (React: Cyber Dark Glassmorphism, Multi-chain badges, Swap detail, Vite build) | None | PLANNED |
| M3 | Rust Engine Multi-Chain & 2-Way Telegram Bot | F8, F9 (Rust: Arbitrum/Solana RPC & fees, local Telegram long-polling with `/status`) | None | PLANNED |
| M4 | Commercial Compilation & ZIP Release Packaging | F10 (Build Go & Rust binaries, sync Dashboard dist, create release ZIP, zero `.bat`) | M1, M2, M3 | PLANNED |
| M5 | Comprehensive Independent Verification Gate | F11 (Reviewers, Challengers, Forensic Auditor verification & final gate approval) | M4 | PLANNED |

## Interface Contracts
### 1. Launcher (`ATH-Bot.exe`) ↔ Backend Rust (`ath_bot.exe`)
- **Configuration Contract**: Transferred via `.env` file path in environment variable `ATH_ENV_FILE` and `ARGX_ENV_FILE`.
- **Network Setting**: `NETWORK=arbitrum` or `NETWORK=solana`. `CHAIN_ID=42161` or `CHAIN_ID=solana-mainnet`.
- **Telegram Setting**: `TELEGRAM_BOT_TOKEN=<token>` and `TELEGRAM_CHAT_ID=<chat_id>`.
- **Dashboard Token**: `DASHBOARD_AUTH_TOKEN=<32-hex>`.
- **Process Supervision**: Spawns `ath_bot.exe` attached to Win32 Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`).

### 2. Backend (`ath_bot.exe`) ↔ Frontend React Dashboard
- **Protocol**: HTTP/1.1 Loopback ONLY (`http://127.0.0.1:8787`).
- **Authentication**: `Authorization: Bearer <DASHBOARD_AUTH_TOKEN>` transmitted strictly in HTTP headers.
- **System Status (`GET /api/status`)**:
  - Returns `network`: `"arbitrum"` | `"solana"`.
  - Returns chain-specific metrics: `gas` (Gwei for Arbitrum, MicroLamports/CU for Solana), `mode`, `risk`, `equity`.
- **Market Decision (`GET /api/market`)**:
  - Returns `decision` (`ENTRY` | `EXIT` | `NO_TRADE`), gate conditions, price feeds, and swap model.
- **Telegram Bot Status (`GET /api/telegram/status`)**:
  - Returns `{"enabled": bool, "active": bool, "last_query": string, "chat_id": string}`.
- **Emergency Halt (`POST /api/halt`)**: Halts execution, writes `./data/HALT`.

### 3. Telegram Bot ↔ User
- **Protocol**: HTTPS direct to `https://api.telegram.org/bot<token>/getUpdates` and `sendMessage`.
- **Commands**:
  - `/status`: Replies with current operational state, active network (Arbitrum/Solana), last execution/decision, connectivity status, uptime.
  - `/help`: Replies with available commands.
  - `/ping`: Replies with pong and latency.
  - `/mode`: Replies with current trading mode (DRY_RUN / LIVE).

## Code Layout & Write Ownership
- **Milestone 1 Worker (`worker_launcher_1`) owns**:
  - `bot_ban_moi/06_ma_van_hanh/shell/internal/ui/theme.go`
  - `bot_ban_moi/06_ma_van_hanh/shell/internal/ui/settings.go`
  - `bot_ban_moi/06_ma_van_hanh/shell/internal/ui/layout.go`
  - `bot_ban_moi/06_ma_van_hanh/shell/internal/ui/paint.go`
  - `bot_ban_moi/06_ma_van_hanh/shell/internal/settings/settings.go`
  - `bot_ban_moi/06_ma_van_hanh/shell/internal/keys/solana.go` (if added)
- **Milestone 2 Worker (`worker_dashboard_1`) owns**:
  - `bot_ban_moi/07_dashboard/src/styles.css`
  - `bot_ban_moi/07_dashboard/src/App.tsx`
  - `bot_ban_moi/07_dashboard/src/Header.tsx`
  - `bot_ban_moi/07_dashboard/src/components/DecisionCard.tsx`
  - `bot_ban_moi/07_dashboard/src/views/SwapDetailView.tsx`
  - `bot_ban_moi/07_dashboard/src/components/StatusPanel.tsx`
  - `bot_ban_moi/07_dashboard/src/explorer.ts`
  - `bot_ban_moi/07_dashboard/dist/`
- **Milestone 3 Worker (`worker_engine_1`) owns**:
  - `bot_ban_moi/06_ma_van_hanh/api/src/telegram.rs`
  - `bot_ban_moi/06_ma_van_hanh/api/src/main.rs`
  - `bot_ban_moi/06_ma_van_hanh/api/src/config.rs`
  - `bot_ban_moi/06_ma_van_hanh/engine/src/solana.rs` (or multi-chain swap adapters)
  - `bot_ban_moi/06_ma_van_hanh/engine/src/fees.rs`
  - `bot_ban_moi/06_ma_van_hanh/api/Cargo.toml`
- **Milestone 4 Worker (`worker_packaging_1`) owns**:
  - `release/ATH-Bot/**`
  - `release/ATH-Bot-v1.0.0-windows-x64.zip`
