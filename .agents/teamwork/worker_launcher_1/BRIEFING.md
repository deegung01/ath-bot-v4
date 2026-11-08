# BRIEFING — 2026-11-08T06:21:00Z

## Mission
Redesign Go Launcher (`ATH-Bot.exe`) Win32 GUI & Settings Window for ATH Bot Commercial Edition (Milestone M1 - Requirement R1).

## 🔒 My Identity
- Archetype: teamwork_worker
- Roles: implementer, qa, specialist
- Working directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_launcher_1\
- Original parent: 2615e57d-4a8b-4277-9a63-2205d5fe250b
- Milestone: M1 (Launcher Win32 GUI & Settings Window Redesign)

## 🔒 Key Constraints
- EXCLUSIVE write ownership: `bot_ban_moi/06_ma_van_hanh/shell/**`. Do NOT modify files outside this directory.
- MANDATORY INTEGRITY: Do not cheat, do not hardcode test results, do not create dummy/facade implementations. Every implementation must maintain real state and real behavior.
- Win32 native Go only: zero external dependencies, zero allocation in message pump, non-blocking I/O.
- Zero batch file policy: no `.bat` / `.cmd`.

## Current Parent
- Conversation ID: 2615e57d-4a8b-4277-9a63-2205d5fe250b
- Updated: 2026-11-08T05:28:29Z

## Task Summary
- **What to build**:
  1. Deep Slate Dark Theme (`#0E1117`, `#161B22`, `#2B313A`, DWM dark titlebar, `#38B6FF` primary, `#0ECB81` success, `#F6465D` danger, pill badges).
  2. Network dropdown selector (`COMBOBOX` with `CBS_DROPDOWNLIST`) supporting Arbitrum One and Solana (SOL) via `NetworkProfile`, auto-updating RPC/chain id, zero manual typing.
  3. Permanent private key masking (`ES_PASSWORD`, permanent bullet ●, eliminate show button entirely, mask after save `••••••••`, zero handler revealing key).
  4. Instant Dashboard Token Generator (`[Tạo]` button next to `DASHBOARD_AUTH_TOKEN`, generating 32-hex secure random token with `crypto/rand`).
  5. Multi-chain address validation: EVM (0x + 40 hex) and Solana (Base58 32-44 chars).
  6. Unit tests and verification: `go test ./...` passing.
- **Success criteria**:
  - `go test ./...` passes without errors (achieved: 100% pass).
  - Go launcher compiles cleanly (achieved: `bin/ATH-Bot.exe` built).
  - Dropdown selector works for Arbitrum and Solana.
  - Private key permanently masked, no show button.
  - Dashboard token generate button works.
  - EVM and Solana address validation works.
- **Interface contracts**: `.agents/teamwork/PROJECT.md`
- **Code layout**: `bot_ban_moi/06_ma_van_hanh/shell/**`

## Key Decisions Made
- Use Deep Slate Dark Theme tokens in `internal/ui/theme.go` with WCAG 2.1 AAA contrast.
- Implement `NetworkProfile` in `internal/settings/settings.go` with Arbitrum and Solana, ready for Base/BSC/Ethereum expansion.
- Add zero-dependency Bitcoin/Solana Base58 encoder/decoder and address validator in `internal/keys/base58.go` and `internal/keys/solana.go`.
- Pair `{"ALERTS_CHANNEL", "TELEGRAM_CHAT_ID"}` in `layout.go` to keep settings window height within standard viewport without scrolling.
- Permanently remove `show` button for `PRIVATE_KEY` in layout and UI handlers; enforce bullet mask and permanent lock indicator `[🔒 ẨN VĨNH VIỄN]`.
- Add `idGenBase = 2900` for token generator button using `crypto/rand` 32 hex chars.

## Artifact Index
- `.agents/teamwork/worker_launcher_1/DISPATCH.md` — assignment dispatch
- `.agents/teamwork/worker_launcher_1/BRIEFING.md` — persistent memory
- `.agents/teamwork/worker_launcher_1/progress.md` — heartbeat and step progress
- `.agents/teamwork/worker_launcher_1/handoff.md` — 5-component handoff report

## Change Tracker
- **Files modified**:
  - `internal/keys/base58.go`: Standard Bitcoin/Solana Base58 encoder/decoder.
  - `internal/keys/solana.go`: Solana address validation & derivation.
  - `internal/keys/keys_test.go`: Base58 and Solana test cases.
  - `internal/settings/settings.go`: `NetworkProfile`, dropdown choices, auto RPC/chain-id, address validation.
  - `internal/settings/settings_test.go`: Network profile and validation tests.
  - `internal/ui/theme.go`: Deep Slate Dark Theme tokens & `rgb()` helper.
  - `internal/ui/theme_test.go`: Deep Slate Dark Theme contrast tests.
  - `internal/ui/paint.go`: DWM dark titlebar & theme startup logging.
  - `internal/ui/layout.go`: Generator button geometry, permanent mask layout, row pairs.
  - `internal/ui/settings.go`: Token generation button handler, permanent mask enforcement, combobox sync.
  - `internal/ui/guard.go`: Diagnostic message mapping for token generation.
  - `internal/ui/commercial_r1_test.go`: Comprehensive test suite for Requirement R1.
- **Build status**: `go test -count=1 ./...` PASSED; `bin/ATH-Bot.exe` compiled cleanly.
- **Pending issues**: None

## Quality Status
- **Build/test result**: PASS (all 12 shell packages passed).
- **Lint status**: Clean (go vet clean, zero lint errors).
- **Tests added/modified**: `internal/keys/keys_test.go`, `internal/settings/settings_test.go`, `internal/ui/theme_test.go`, `internal/ui/commercial_r1_test.go`.

## Loaded Skills
- None requested
