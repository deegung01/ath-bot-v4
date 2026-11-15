# E2E Test Infra: ATH Bot Modernization & Commercial Release

## Test Philosophy
- **Opaque-box, requirement-driven**: Tests interact exclusively through public contracts, APIs, CLI flags, configuration files, and binary artifacts without depending on internal private code structures.
- **Methodology**: Systematic 4-tier methodology:
  1. *Tier 1 — Feature Coverage*: Equivalence class representatives exercising every primary requirement. Minimum ≥5 tests per feature area.
  2. *Tier 2 — Boundary & Corner Cases*: Inputs at, just inside, and just outside defined thresholds (empty strings, malformed encodings, zero amounts, edge network values). Minimum ≥5 tests per feature area.
  3. *Tier 3 — Cross-Feature Combinations*: Pairwise interactions validating state transitions across subsystems (network switching, authentication invalidation, emergency halt effects on Telegram and API).
  4. *Tier 4 — Real-World Application Scenarios*: Full end-to-end user workflows from startup to shutdown, configuration changes, recovery, and packaging distribution integrity. Minimum ≥5 application scenarios.

---

## Feature Inventory Coverage Matrix
| # | Feature Area | Primary Requirement | Tier 1 (Count) | Tier 2 (Count) | Tier 3 | Tier 4 |
|---|--------------|---------------------|:--------------:|:--------------:|:------:|:------:|
| 1 | Launcher Binary & Subsystem | R1, PROJECT #1, #2, #3 | 5 | 5 | ✓ | ✓ |
| 2 | Configuration & Security UI Invariants | R4, PROJECT #4, #5, #6, #8 | 5 | 5 | ✓ | ✓ |
| 3 | REST API & Loopback Binding | R3, PROJECT #18, #19 | 8 | 6 | ✓ | ✓ |
| 4 | Core Endpoints & Data Delivery | R3, PROJECT #8, #9, #10, #11, #12, #13 | 6 | 5 | ✓ | ✓ |
| 5 | Multi-Chain Contracts (Arbitrum & Solana) | R3, PROJECT #20, #21 | 6 | 6 | ✓ | ✓ |
| 6 | Local 2-Way Telegram Bot | R3, R4, PROJECT #22 | 5 | 5 | ✓ | ✓ |
| 7 | Emergency Kill Switch Lifecycle | R3, PROJECT #23 | 5 | 5 | ✓ | ✓ |
| 8 | Commercial Packaging & Distribution | R4, PROJECT #25, #26, #27 | 5 | 5 | ✓ | ✓ |

*Total Minimum Test Count: Tier 1 (≥45) + Tier 2 (≥42) + Tier 3 (≥10) + Tier 4 (≥5) = ≥102 tests.*

---

## Test Architecture

### Directory Layout
```
tests/e2e/
├── fixtures/
│   ├── sample_config.env
│   └── test_keys.json
├── tier1_feature_coverage.ps1
├── tier2_boundary_corner.ps1
├── tier3_cross_feature.ps1
├── tier4_real_world_scenarios.ps1
└── run_all_e2e.ps1
```

### Execution Interface & Pass/Fail Semantics
- **Full Suite Runner**:
  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File tests/e2e/run_all_e2e.ps1
  ```
- **Return Code Semantics**:
  - Exit Code `0`: 100% of tests passed across all 4 tiers.
  - Non-Zero Exit Code (`1`): One or more assertions failed. A detailed failure summary is emitted to stdout and logged to `tests/e2e/e2e_results.log`.
- **Isolation & Port Safety**:
  - E2E tests run against local loopback `127.0.0.1` and verify safety invariants without broadcasting real blockchain transactions or connecting to external private endpoints.

---

## Real-World Application Scenarios (Tier 4)
| # | Scenario Name | Features Exercised | Expected Outcome |
|---|---------------|--------------------|------------------|
| 1 | Cold Start & Health Handshake | Launcher executable check, backend startup, loopback bind, unauthenticated `/health` ping | Server binds to `127.0.0.1`, returns `{ok: true, local: true}` within 5s |
| 2 | Authenticated Operational Lifecycle | Bearer token generation, `/api/status`, `/api/market`, `/api/candles`, `/api/ledger` inspection | All endpoints return HTTP 200 with valid schema, unauthenticated returns 401 |
| 3 | Emergency Kill Switch & Engine Recovery | Active engine state, `POST /api/halt`, verify `data/HALT` creation, Telegram `/status` reports HALTED, `POST /api/resume`, verify normal state restored | Engine stops new orders when halted, resumes without corruption upon resume |
| 4 | Multi-Chain Configuration Switching | Update `.env` from Arbitrum One to Solana, restart/reload engine, verify chain status, address format, and fee model switch | Arbitrum uses EVM/42161 and Uniswap v3; Solana uses ed25519/solana-mainnet and Jupiter fee model |
| 5 | Clean Commercial Packaging Audit | Verify `release/ATH-Bot/` directory and `.zip` archive, inspect PE headers (`ATH-Bot.exe` GUI subsystem 2), verify 0 `.bat` and 0 `.cmd` files | Full release bundle conforms to commercial security standards without script wrappers |

---

## Coverage Thresholds
- **Tier 1 (Feature Coverage)**: ≥5 test cases per feature area.
- **Tier 2 (Boundary & Corner Cases)**: ≥5 test cases per boundary domain.
- **Tier 3 (Cross-Feature Combinations)**: Pairwise coverage for all interacting subsystem pairs.
- **Tier 4 (Real-World Application Scenarios)**: ≥5 end-to-end integration workflows.
- **Acceptance Gate**: 100% pass rate with zero skips, zero unhandled errors, and clean forensic audit.
