# ARG-X v5.1-R3
## Uniswap / Arbitrum — Final Technical Design & Implementation Specification
## (LOCAL-ONLY EDITION — the bot runs on the operator's own PC, no cloud)

> **IMPORTANT:** This document supersedes ARG-X v5, the original ARG-X v5.1, and the first review pass (v5.1-R1).
> Wherever the text says "v5.1" it means this edition (v5.1-R2). First reviewed 2026-09-19; a second, independent
> pass (2026-09-24) found and fixed real leftover contradictions in the first pass — see the R1 -> R2 log below.
> Wherever the text says "v5.1-R1" below, it means "the first review pass," now superseded by this edition.
>
> **PRECEDENCE RULE [v5.2-fix2 — made mechanical]:** Every numbered section (1-184) has now been reconciled by this second review pass: it either carries a **[v5.2]** or **[v5.2-fix2]** tag (meaning it is current) or it does not (meaning it was already consistent with D1-D12 and Parts A-H and needed no change — read it at face value). If the agent finds a numbered section with NO version tag that still contradicts a tagged section or a Part A-H rule, that is a bug in this document: the agent does NOT guess or apply "stricter wins" silently — it stops, records the exact contradiction in `SPEC_CONFLICTS.md` with both section numbers, follows the TAGGED section for that decision, and continues.
>
> **BUILD PROTOCOL:** the agent builds in PHASES (Part A below). It must NOT try to implement all 184 sections in one pass. After each phase: run the phase gate, write `PHASE_REPORT_<n>.md` with evidence (test output), then STOP and wait for the operator's explicit "go".
>
> The agent must inspect the existing project first (if any), preserve working components, implement missing modules, and never claim a gate passed without evidence.
>
> **v5.1-R3 — LOCAL-ONLY EDITION (2026-10-06):** supersedes v5.1-R2. The bot runs **entirely on the
> operator's own Windows machine in every phase, including LIVE**. No cloud, no VPS, no managed
> database, no public endpoint, no CI/CD. Fourteen local decisions **L1–L14** (Part B) now have the
> same authority as D1–D12; the old hosted-deployment rules in Part F are replaced, and a new
> **Part I — Local Runtime Architecture** is added. Wherever older text still implies hosting, a
> managed Postgres, a public dashboard, or a free-tier caveat, **L1–L14 win** and that text is a bug.

**Egress allowlist (all phases).** The runtime may open outbound connections ONLY to:
Arbitrum RPC (primary + fallback) · Uniswap Trading API · OKX + Kraken public market data ·
optional Telegram Bot API. Nothing else may leave the machine.
**Inbound: nothing.** The dashboard listens on `127.0.0.1` only.

> **v5.1-R3.1 — OPERATOR DECISIONS (2026-10-06):** the operator decided OD1 no UPS, OD2 no backup
> copy leaves the machine, OD3 the dashboard is deferred. See the OPERATOR DECISIONS block in Part B.
> These three override every "recommended" in Part F and every dashboard requirement in §107/§166;
> they do not weaken any safety gate or the L1-L14 local-only rules.
>
> **v5.1-R3.4 (route A):** the operator chose the LOCAL EXECUTION ROUTE and will not create a Uniswap
> Trading API key. Part B now carries decisions **E1-E4** (local quotes via QuoterV2, target
> SwapRouter02, direct approve instead of Permit2, Rule 6 reinterpreted as gold-fixture-verified local
> encoding), the affected sections carry supersede pointers, and SPEC_CONFLICTS.md records it as C4.
> This makes the bot independent of every hosted service except the RPC and the price feeds.
>
> **v5.1-R3.3:** P0 implementation corrections - the Part J.2b risk invariant is now expressed in
> USD exposure (the first wording compared bps and contradicted the shipped defaults), and
> SPEC_CONFLICTS.md records three deviations (node:sqlite instead of better-sqlite3; the USD
> invariant; Rule 4 catching a real token-prefix bug during wallet inspection).
>
> **v5.1-R3.2:** adds on-chain MEASURED facts (§61 cost/gas snapshot, §16 SOL is not tradable on
> Arbitrum, §70 four UniversalRouter variants) and **Part J — Capital-Adaptive Modes & Dynamic Pool
> Handling**: one engine, tiered limits by wallet size (T0-T4), and a hard rule that pools/routes are
> discovered per quote and never configured.

---

## v5.1 → v5.1-R1 CHANGE LOG (why this edition exists)

| # | Problem found in v5.1 | Fix in this edition |
|---|---|---|
| 1 | §13 WETH address was truncated and corrupted | Full address + verification (§13, Part G) |
| 2 | Router version treated as a body/config value; `GET /supported_chains` and `POST /permissions` could not be found in the official Uniswap docs | Version is an HTTP header (default 2.0); pinned + verified allowlist; tradability = successful CLASSIC quote (§6, §7, §18, Part G) |
| 3 | Routing list incomplete (CHAINED missing from list, DUTCH_LIMIT / LIMIT_ORDER missing, BRIDGE → /swap missing) | Allowlist: only `CLASSIC` is accepted, everything else rejected (§6) |
| 4 | Native ETH was both gas and inventory (wrap/unwrap, value checks, accounting complexity) | Trade WETH ↔ USDT0 only; native ETH = gas only; every tx has value 0 (D2, §72) |
| 5 | Economics gate could block stop-loss/exits, leaving a position that can never be sold | Exit types TARGET / TRAIL / PROTECTIVE + gate matrix (Part D) |
| 6 | Approval was sent before economics; a BUY could be opened without the ability to exit | Reordered pipeline (§128) + Exit-Readiness Gate before every BUY |
| 7 | Scores and thresholds referenced but never defined (trend/range/panic score, requiredEdge, gas reserve, `...` in config) | Formulas (Part C, §61) and a complete defaults table (§169) |
| 8 | Three booleans (LIVE_TRADING / DRY_RUN / PAPER) for one mode; DRY_RUN vs PAPER undefined | Single `MODE` enum with definitions (§134) |
| 9 | No market-data source defined; no feed-vs-quote sanity check | OKX primary + Kraken cross-check + deviation gate (Part E) |
| 10 | Initial wallet has < $0.01 ETH, so the bot is GAS_STARVED; §183 ignored this | Operator gas-funding step; §183 rewritten (§23, Part F) |
| 11 | No stop-loss / time-stop for grid positions (bag-holding risk) | Stop, time stop and trailing defaults (Part D, §99) |
| 12 | Persistence and hosting unspecified (SQLite on an ephemeral disk loses state) | Deployment rules (Part F) |
| 13 | AI subsystem, walk-forward optimizer, replaced-tx handling = scope bloat for a micro bot | Deferred / out of scope (§132, Part A) |

---

## v5.1-R1 → v5.1-R2 CHANGE LOG (external review caught real leftovers)

The first pass patched specific sections and appended Parts C-H, but left many *untouched* original sections still
contradicting the new rules — two independent reviews caught this. All confirmed below; fixed by rewriting the
original section directly (tagged `[v5.2]` / `[v5.2-fix2]` / `[v5.2-fix3]`), not by appending another caveat on top.

| # | Leftover contradiction | Fix |
|---|---|---|
| 1 | §35-39, §46, §83, §96, §26-27, §107, §108, §123, §156 still said "ETH" / "trade ETH" / "ETH inventory" after D2 made WETH the trading asset | Rewritten to WETH/USDT0 throughout |
| 2 | §2, §52 still listed UniswapX as usable "if enabled"; §127 adapter still had `getSupportedChainInfo()` / `checkTokenPermissions()` (the unconfirmed endpoints from fix #2 in the first log) | Explicit hard-reject wording; those two methods removed from the adapter interface |
| 3 | §42's grid-band table (2-3 levels, $10-$25) directly conflicted with §25's MICRO rule (2 levels) added in the first pass | §42 rewritten so $0-$25 is one MICRO band matching §25 |
| 4 | §45 `TradeIntent.requiredEdgeBps` was never reconciled with the `requiredTargetBps` the economics gate (§61) actually computes; §167's log example used the same orphaned name | Field renamed to `plannedSpacingBps` (what the strategy can know); engine owns `requiredTargetBps`; log example matched |
| 5 | §31 referenced `rangeScore` with no formula (changelog #7 of the first pass claimed this was fixed; it wasn't) | Formula added: `rangeScore = 100 - max(trendStrength, panicScore)` |
| 6 | §101 (1m-1D) vs Part E (5m/15m/1h) timeframe mismatch | §101 rewritten to match Part E; 4h/1D explicitly deferred to P5+ |
| 7 | §103 walk-forward is deferred (Part A) but §133's production-promotion pipeline still hard-required it, making LIVE unreachable | §133 rewritten: walk-forward step is skipped while deferred, not silently mandatory |
| 8 | §108's own stale-quote example still said `max = 1000 ms` after §49 raised it to 5000 ms | Example numbers fixed |
| 9 | §170 still validated `LIVE=true` after §134 replaced it with a `MODE` enum | Rewritten to `MODE=LIVE` checks, incl. `LIVE_CONFIRM` |
| 10 | §22's own gas-reserve fix (from the first pass) compared a USD quantity and a native quantity with `max()` — a real unit bug introduced while "fixing" it | Corrected: convert `quote.gasFeeUSD` to native via `ETHUSD` before comparing |
| 11 | §63's Arbitrum L1-fee claim was stated as flat fact with no caveat for a detail that can change across Nitro upgrades | Softened to "verify at startup, log a warning on disagreement" |
| 12 | `APPROVAL_CAP_USD=100` was a flat default against a ~$4 wallet — a bigger approval blast radius than the capital at risk | Capped relative to `deployableCapitalUsd`, with $100 as a ceiling, not the working value |
| 13 | The "LOCKED DECISIONS" block was never labelled "Part B", breaking the Part-letter cross-reference scheme | Labelled `## PART B — LOCKED DECISIONS` |
| 14 | Precedence rule ("[v5.2] overrides old text") was fuzzy once nearly everything carried a v5.2 tag | Made mechanical: untagged text is presumed already-consistent; any remaining contradiction is a documented bug, not a judgment call |

**Not changed (reviewer claims that didn't hold up):** the WETH, Permit2 and Universal-Router-2.0 addresses were re-verified against Uniswap's own `universal-router` GitHub deploy records and Arbiscan just now — they're correct. The USDT0 address is the SAME contract Arbiscan lists — it's Tether's canonical Arbitrum stablecoin, labelled "USDT" until 2025 and "USD₮0" from 2025-2026 as Tether upgraded it in place (same proxy address); the alias handling in §12 was already the right way to handle that, not a hand-waved gap.

**Known, accepted limitations (raised by the reviews, deliberately not "fixed" further):** no HSM/multisig for the LIVE signer, no multi-RPC consensus, no formal change-review process beyond "manual + fork test" for the allowlist file, Part H's fork tests stay approximate because the Trading API quotes against live state while Anvil forks a fixed block. These are real gaps for an institutional system; for a single operator's own hot wallet capped at $25 they're a reasonable line to hold rather than scope creep. Flagged here so the decision is explicit, not silent.

---

## v5.1-R2 → v5.1-R3 CHANGE LOG (LOCAL-ONLY EDITION — why this edition exists)

The R2 edition kept the whole system on a hosted always-on machine for LIVE (Part F: "paid always-on
service with a persistent disk, a managed Postgres, or a small VPS"). The operator runs this bot on his
own Windows PC and does not want any cloud dependency — not for LIVE either. This edition rewrites
hosting, secrets, uptime, backup and the phase gates for a single local machine, and records the
trade-off honestly instead of hiding it.

| # | R2 (cloud-era) text | R3 (local) outcome |
|---|---|---|
| 1 | Part F: LIVE requires an always-on host / managed Postgres / VPS | **L1**: the host is the operator's own PC in every phase, LIVE included |
| 2 | D1 allowed "Postgres if hosted with a managed DB" | **L2**: local SQLite (WAL) only, on an internal disk |
| 3 | Dashboard could be hosted separately (frontend reads a public read-only API) | **L5**: dashboard bound to `127.0.0.1`, local auth token, nothing public |
| 4 | Secrets "in environment variables / hosting secrets" | **L3**: local `.env` + Windows file ACL; never a cloud secret panel |
| 5 | Free tiers that sleep / ephemeral disks "not acceptable for LIVE" — with no local answer | **L6/L9**: Windows service + watchdog + local relational DB on real disk + daily local backup |
| 6 | Uptime was the hosting provider's problem | **L7**: uptime is now the operator's — power, sleep, lid, Windows Update, UPS |
| 7 | Nothing about the machine clock | **L8**: NTP-synced clock, logged skew, deadlines measured on chain/RPC time |
| 8 | No backup story (the hosted disk was assumed safe) | **L9**: `DATA_DIR` backup + rotate + one tested restore, optional off-box encrypted copy |
| 9 | Kill switch = env var *or* DB flag | **L12**: adds a local `HALT` file and `POST /halt` on loopback; stopping the service also counts |
| 10 | Deployment was a hosting action | **L13**: `git pull` → `npm ci` → `npm run check` → restart service, by hand, on the PC |
| 11 | P6 "deployment"; P7 LIVE anywhere | **L14**: P6 = local service + supervisor + loopback dashboard; P7 = LIVE on the PC after host-readiness L6–L9 |
| 12 | No outbound network policy | **L4**: egress allowlist; anything else is a bug |
| 13 | §107/§166 knew nothing about the host | Added host indicators: heartbeat age, watchdog state, disk free, clock skew, backup age, RPC health |
| 14 | §171 data policy was a contract-address rule | Extended: secrets and runtime state never leave the machine |
| 15 | §182 "final deployment state" implied a server | Rewritten: §182 = final LOCAL deployment state |
| 16 | Part E: "pick a server region from which the feeds are reachable" | Replaced: no region to pick — fallback + record, never trade on stale data |

**Accepted, explicit cost of going local (not hidden):** if the PC is off, asleep, updating, or offline
while a position is open, no exit can run. R3 mitigates this (L6 watchdog, L7 power hygiene, L8 clock,
L9 backup, $25 notional cap, PROTECTIVE exit on restart, heartbeat-loss alert) but it cannot remove it.
This is the price of refusing cloud hosting, and it is accepted deliberately.

---

## PART B — LOCKED DECISIONS (do not re-decide, do not "improve")

```text
D1  Stack: Node.js 22 LTS, TypeScript (strict), viem, zod (validate every API response),
    better-sqlite3 (WAL) — LOCAL FILE DB ONLY, no managed/cloud Postgres (L2) —, dotenv, vitest.
    One long-running process.
D2  Trading pair: WETH <-> USDT0 (both ERC-20). Native ETH is GAS ONLY: never traded,
    wrapped or unwrapped. Every tx the bot sends has value == 0.
D3  Network: Arbitrum One (chainId 42161) only.
D4  Routing: request protocols=[V2,V3,V4], routingPreference=BEST_PRICE (names validated
    against the current OAS). Accept ONLY quote.routing == "CLASSIC".
D5  Universal Router: header `x-universal-router-version: 2.0` on /check_approval, /quote
    and /swap. The swap target must equal the allowlisted 2.0 router address.
D6  Approvals: ERC-20 approve(Permit2, BOUNDED cap) built locally + a per-quote Permit2
    signature made from the SAME quote.
D7  MODE = DRY_RUN | PAPER | LIVE. Default DRY_RUN. LIVE also requires LIVE_CONFIRM.
D8  Micro strategy: one position at a time, FLAT -> LONG -> FLAT. Long-only spot.
    No leverage, margin, futures, perpetuals, shorting, borrowing.
D9  Market data: OKX spot ETH/USDT candles via ccxt (public endpoints, no key), Kraken
    ETH/USDT as cross-check. Execution price ALWAYS comes from a fresh Uniswap quote.
D10 Exits: TARGET_EXIT, TRAIL_EXIT, PROTECTIVE_EXIT. Protective exits are never blocked by
    economics / regime / daily-loss gates — only by integrity gates.
D11 LIVE_NOTIONAL_CAP_USD=25 (per trade and total deployed) until asset-change simulation
    (§75 layer 4) is implemented and tested.
D12 Dashboard is READ-ONLY. The only write endpoint that may exist is an authenticated
    HALT. No endpoint may change config, enable LIVE, sign, or trade.
    The dashboard binds to 127.0.0.1 only (L5) and requires a local auth token.
```

```text
LOCAL-ONLY DECISIONS (L1-L14) [v5.1-R3 — same authority as D1-D12]

L1  HOST = the operator's own Windows 10/11 PC, one machine, in every phase including LIVE.
    One process = one wallet = one execution lane. No cloud, no VPS, no managed hosting,
    no container runtime as a delivery target (Docker is a dev convenience only).
L2  PERSISTENCE = local SQLite (better-sqlite3, WAL) under DATA_DIR on an INTERNAL disk.
    No managed Postgres, no cloud DB, no network/synced folder (OneDrive/Dropbox) for DATA_DIR.
L3  SECRETS = local .env, loaded by dotenv, protected by Windows file ACL, .gitignored.
    Never in a cloud secret panel, never in Git, never in the frontend bundle, never in logs.
L4  EGRESS ALLOWLIST = Arbitrum RPC (primary + fallback), Uniswap Trading API, OKX + Kraken
    public market data, optional Telegram Bot API. Every other outbound destination is a bug:
    log it, stop new entries, record it in SPEC_CONFLICTS.md.
L5  INBOUND = nothing. Dashboard/API binds 127.0.0.1 only, plus a local auth token.
    No port forwarding, no public tunnel, no reverse proxy. Remote viewing is optional and only
    over a channel the operator owns (private VPN/SSH); the bot itself exposes nothing.
L6  AVAILABILITY = run as a Windows service (NSSM or Task Scheduler "at startup" +
    "restart on failure"), auto-start on boot, plus a supervisor/watchdog process that restarts
    the bot when the heartbeat file goes stale.
L7  POWER / HOST HYGIENE (mandatory before LIVE): sleep and hibernate disabled on AC power,
    High-performance power plan, lid-close = do nothing (laptop), Windows Update active hours
    configured, and a documented manual-recovery procedure for a power cut while a position is
    open (OD1: no UPS - a power cut with an open position is an accepted risk).
L8  TIME = machine clock NTP-synced (w32tm); clock skew logged at startup and periodically;
    all deadlines/recvWindow logic measured against chain/RPC server time, never the local wall
    clock alone.
L9  LOCAL DISK INTEGRITY = free-space floor (MIN_FREE_DISK_PCT), periodic WAL checkpoint,
    daily backup of DATA_DIR into BACKUP_DIR with rotation, and (recommended before LIVE) one
    encrypted copy on media the operator owns. A RESTORE must be tested at least once.
L10 LOCAL != OFFLINE. The bot still needs the internet for RPC and market data; "local" means
    no rented infrastructure. A local Arbitrum full node is OUT OF SCOPE (too heavy for this
    machine); a local Anvil fork is used for TESTS only.
L11 ALERTS = outbound only (Telegram, optional) or none. No inbound webhook, no alerting SaaS.
L12 KILL SWITCH = MODE/KILL_SWITCH=true in .env, OR the presence of the HALT file in DATA_DIR,
    OR an authenticated POST /halt on loopback. Stopping the Windows service is also a kill
    switch. Entries are blocked by all three; PROTECTIVE exits stay allowed unless an
    INTEGRITY-class breaker is active (Part D, §89).
L13 UPDATES = manual, on the machine: git pull -> npm ci -> npm run check -> restart the service.
    No CI/CD, no remote deploy. Uniswap router/API changes stay manual reviewed changes (Part G).
L14 PHASES unchanged (Part A), but P6 = local service + supervisor + local backup job
    (dashboard deferred, OD3) and P7 = LIVE on the local host after the host-readiness
    checklist (L6-L9) in Part F is PASS. PHASE_REPORT_<n>.md stays on the machine.
```

OPERATOR DECISIONS (OD1-OD3) [2026-10-06 - the operator's own choices; they bind Part A / SS135 / SS169 / Part F]

OD1 POWER - NO UPS. A power cut while a position is open is an ACCEPTED risk (design doc R1).
    The written F.12 recovery procedure is the only mitigation. No UPS step at LIVE.
OD2 BACKUP - NO COPY LEAVES THE MACHINE. BACKUP_OFFSITE_ENCRYPTED stays false in EVERY mode,
    LIVE included. Consequence, stated plainly: internal-disk failure = complete state loss.
    Accepted. In exchange the on-box requirements get STRICTER and are enforced at startup
    (SS170): BACKUP_KEEP >= 2, PRAGMA integrity_check on every snapshot, and one TESTED restore.
OD3 DASHBOARD - DEFERRED. It is not a P6 deliverable and not required for LIVE. Until it exists,
    every SS107 / SS166 indicator must still be observable from the structured log / status output
    (SS167) without a browser. If/when it is built it MUST bind 127.0.0.1 + token (L5, D12) - that
    rule does not lapse just because the dashboard is late.

EXECUTION ROUTE DECISIONS (E1-E4) [v5.1-R3.4 - the operator chose the LOCAL route; no Uniswap API key]

Why this block exists: the planning assumed a Uniswap Trading API key would be created. The operator
decided not to create one. Requiring a hosted key was also the only part of the design that pulled the
bot OUT of its own "local-only" principle (L1): with E1-E4 the bot depends on nothing but an Arbitrum
RPC endpoint and the two market-data feeds. Everything else stays as locked.

E1  ROUTING SOURCE = LOCAL CHAIN, not the API. Quotes come from UniswapV3Factory.getPool + QuoterV2
    .quoteExactInputSingle read on Arbitrum One; the swap transaction is encoded locally from the
    official SwapRouter02 ABI. This SUPERSEDES D4 (protocols/routingPreference via the API) and D5
    (x-universal-router-version header) for EXECUTION. The intent of D4 is preserved in a stricter
    form: the accepted route is exactly one V3 pool, chosen by the best quoter output over the
    configured fee tiers. No multi-hop, no V2/V4 mixing, no UniswapX, nothing exotic.
E2  EXECUTION TARGET = SwapRouter02 0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45 on chain 42161
    (bytecode verified: 24,497 bytes, 2026-10-07). It lives in config/allowlist.arbitrum.json under
    routersV3.swapRouter02, and QuoterV2 under quoterV2. The Universal Router entry stays in the file
    but is NOT a broadcast target while E1 holds.
E3  APPROVAL = direct ERC-20 approve(SwapRouter02, bounded cap). Permit2 and the per-quote EIP-712
    signature are NOT used (supersedes D6). Rationale: SwapRouter02's exactInputSingle pulls the token
    directly, so one approval replaces a signature per quote - fewer steps that can fail, and the
    bounded-cap rule of SS60 still applies unchanged.
E4  RULE 6 ("never modify Uniswap-generated calldata") is REINTERPRETED - stricter, not looser:
    the bot CONSTRUCTS calldata from the official ABI with ONE allowlisted selector
    (exactInputSingle = 0x04e45aaf) and a fixed parameter set. Therefore, in addition to "never patch
    calldata", the local route must satisfy:
      - the encoded bytes must match a golden fixture committed in the test suite (byte-identical)
      - before signing, the calldata is DECODED and re-checked against the intent (tokenIn, tokenOut,
        fee, recipient == wallet, amountIn, amountOutMinimum)
      - no dynamic command lists, no arbitrary selectors, no value != 0 (SS72 unchanged)
      - any change to the encoding path requires a new reviewed fixture + a fork/state-override test
    A deviation from the API route is therefore recorded in SPEC_CONFLICTS.md (C4) rather than hidden.

LOCAL ADAPTER CONTRACT (replaces the three API endpoints of SS127 while E1 holds)

```text
1  quoteForFeeTier(poolKey, amountIn)   -> via QuoterV2.quoteExactInputSingle   [read-only]
     for each fee tier in V3_FEE_TIERS_TO_TRY: read the pool (must exist, liquidity() > 0),
     quote, record amountOut + gasEstimate + initializedTicksCrossed
2  pickBestQuote(quotes[])              -> highest amountOut after cost model (SS61); ties broken
     toward the LOWER fee tier. The chosen quote carries: fee, pool address, amountOut,
     priceImpactBps = (mid - exec)/mid, and the gas estimate (real, not guessed)
3  encodeApprove(token, spender, cap)   -> ERC-20 approve(SwapRouter02, cap)      [local encode]
4  encodeSwap(intent, quote)            -> exactInputSingle(...) for SwapRouter02 [local encode]
     amountOutMinimum = quote.amountOut x (1 - slippage) with slippage from SS47/SS65, integer
     math only (bigint), recipient = wallet, sqrtPriceLimitX96 = 0, value = 0
```

Everything else in the pipeline is UNCHANGED: the gate matrix (SS68), the 28-step engine (SS128),
the economics gate (SS61), the exit-readiness gate, the approval cap (SS60), duplicate protection
(SS87), restart recovery (SS88), and the tier behaviour (Part J). Only steps 7, 8, 11-13 of SS128
change their SOURCE (chain instead of API), not their ORDER or their gates.


---

## PART A — BUILD PHASES (mandatory order)

```text
P0  Scaffold: repo, strict TS, config loader + validation (§170), structured redacted logs
    (§167-168), SQLite schema with unique constraints (§87, §120), test runner, script
    `npm run check` = typecheck + lint + tests.
    GATE: `npm run check` passes; config-validation tests pass; secret-redaction test passes.

P1  Chain & wallet: viem clients, chainId == 42161 check, signer == WALLET_ADDRESS check,
    Tier-1 asset discovery (native ETH, USDT0, USDC, WETH), token verification by
    address + bytecode + decimals, balance refresh, nonce lane with lock, gas reserve,
    MICRO / GAS_STARVED detection, `verify-allowlist` (Part G).
    GATE: tests §136-139, §153, §155 pass on an Anvil fork (Part H).

P2  Uniswap adapter: /check_approval, /quote, /swap with the required headers, zod schemas
    taken from the CURRENT OAS, routing allowlist, requestId persistence, rate limiter +
    quote dedupe + backoff (§109-112), QuoteAmountTooLow handling.
    GATE: recorded-fixture unit tests pass; a live contract test (quote only, no tx) passes;
    tests §151, §152, §158-159, §165 pass.

P3  Execution engine (no strategy yet): full gate pipeline (§68-69, §128), simulation layers
    1-3 (+4 if available), Permit2 signing, approval flow, sign/broadcast, receipt, actual
    fill, reconciliation, duplicate protection, restart recovery, circuit breaker. Driven by
    hand-written TradeIntents from a CLI.
    GATE: on an Anvil fork tests §140-150, §154, §156-157, §162 pass; a real USDT0 -> WETH and
    WETH -> USDT0 round trip executes on the fork with correct reconciliation; killing the
    process mid-flight recovers correctly.

P4  Strategy: market feed + validation (Part E), features, regime (Part C), grid, micro state
    machine and exits (Part D), capital engine, economics gate (§61). DRY_RUN end-to-end
    producing TradeIntents and explained rejections (§108).
    GATE: replay tests on stored candles; every rejection has a reason code; no order below
    MIN_ORDER_USD; no SELL without WETH inventory.

P5  PAPER mode + backtest with cost model (§102) + reduced stress suite (§104) + capital
    scaling table (§105).
    GATE: reports generated; all micro success criteria (§106) true.

P6  LOCAL RUNTIME (Part F, Part I, L6/L9): Windows service + supervisor/watchdog, heartbeat,
    daily local backup job, alerts. The read-only dashboard/API is DEFERRED (OD3) and is NOT a P6
    deliverable; when it is built it must bind 127.0.0.1 + token (L5, D12).
    GATE: a forced kill of the bot process is recovered by the watchdog; the daily backup ran at
    least twice and ONE RESTORE was test-verified; every §166 indicator is present in the
    structured log / status output (§167); a test proves that whatever API surface ships has no
    write endpoint and no non-loopback listener.

P7  LIVE enable (OPERATOR-run, manual, ON THE LOCAL PC): Part F checklist including the
    host-readiness items L6-L9, >= 48h DRY_RUN soak with no unexplained rejection, first trade at
    minimum size.
    GATE: V5_1_PREFLIGHT_REPORT.md (§181) all PASS, each with stated evidence.

DEFERRED (do NOT implement in v5.1-R1): AI subsystem (§132), UniswapX, CHAINED, bridge,
cross-chain, multi-pair, multi-level grid at micro capital, walk-forward optimizer (§103),
replaced / speed-up tx handling (§123: Arbitrum has a centralized sequencer and no public
mempool, so keep only "unknown tx state -> stop trading + alert").
```

---

# 0. PRIMARY OBJECTIVE

Build ARG-X v5.1 as a:

```text
SPOT-ONLY
REGIME-AWARE
ADAPTIVE VIRTUAL GRID
+
TREND INVENTORY
+
RISK ENGINE
+
ECONOMIC EXECUTION GATE
+
WALLET-AWARE
+
UNISWAP / ARBITRUM EXECUTION ENGINE
```

The system must work with tiny capital and scale upward.

Current intended startup scenario:

```text
Arbitrum One
USDT ≈ $3.92
native ETH < $0.01
```

Do NOT hardcode this balance.

It is only the initial test scenario.

At runtime the bot must read the actual wallet state from chain.

---

# 1. NON-NEGOTIABLE PRINCIPLES

## Rule 1

```text
NO TRADE > BAD TRADE
```

## Rule 2

The bot must never execute simply because a grid level was touched.

The complete execution gate must pass.

## Rule 3

The strategy layer must never directly construct or send blockchain transactions.

## Rule 4

The bot must never assume that a token symbol identifies a token.

Identity:

```text
chainId + token contract address
```

## Rule 5

The bot must never invent contract addresses.

## Rule 6

The bot must never modify Uniswap-generated calldata.

## Rule 7

The bot must never broadcast a transaction that has not passed all mandatory pre-broadcast checks.

## Rule 8

Never use:

```text
leverage
margin
futures
perpetuals
shorting
borrowing
```

## Rule 9

No automatic production strategy modification by AI.

## Rule 10

No automatic live trading by default.

Default:

```text
MODE=DRY_RUN   (LIVE needs MODE=LIVE and LIVE_CONFIRM, see §134)
```

---

# 2. IMPORTANT ARCHITECTURAL CORRECTION

Uniswap is NOT the wallet ledger.

The wallet balance exists on Arbitrum.

Correct architecture:

```text
Arbitrum blockchain
        ↓
Wallet Asset Discovery
        ↓
Portfolio State
        ↓
Uniswap Route / Quote Validation
        ↓
Execution
```

Uniswap is used for:

```text
route discovery (CLASSIC only, §6)
quote
swap transaction construction
approval assistance
execution routing
```

[v5.2] UniswapX is NOT used in v5.1-R1 (§6, §52). "optional UniswapX routing" from the original v5.1 text is removed.

The blockchain is used for:

```text
native ETH balance
ERC-20 balances
allowances
nonce
receipts
logs
actual execution result
```

---

# 3. NETWORK

Primary network:

```text
ARBITRUM ONE
chainId = 42161
```

Startup must verify:

```text
rpc.chainId === 42161
```

If not:

```text
FAIL STARTUP
```

Never silently switch to another network.

---

# 4. TECHNOLOGY

Preferred:

```text
Node.js 22 LTS
TypeScript
viem
SQLite (local file, WAL) — the persistence of record (L2)
dotenv
```

[v5.1-R3] Local runtime target (L1): one Windows 10/11 machine, Node.js 22 LTS installed on it,
the bot running as a Windows service with a supervisor/watchdog. A container image, a serverless
runtime or a cloud VM is NOT a delivery target for this project. Docker may be used as a
development convenience and is never required to run, test or deploy the bot.

Use Uniswap official API / SDK according to the current official API specification.

The implementation MUST treat the current Uniswap OpenAPI specification as the API schema source of truth.

Current API specification:

```text
https://trade-api.gateway.uniswap.org/v1/api.json
```

Do not invent request fields.

Do not invent enum values.

Do not rely on stale examples if they conflict with the current OAS.

---

# 5. UNISWAP TRADING API

[v5.1-R3.4] NOT USED under E1 (no API key). This section is kept for reference only: if a key is
ever created, the API route may be re-enabled by setting ROUTE_MODE=api, which requires a reviewed
change (SS133) plus the allowlist/header rules of D5. Until then the base URL below must not appear
anywhere in the running code.

Base API:

```text
https://trade-api.gateway.uniswap.org/v1
```

All API requests requiring authentication must use:

```text
x-api-key
```

The API key must exist only in the local runtime's `.env` on the operator's machine (L3).

[v5.1-R3.1] Agent attribution and observed limits - source: Uniswap's own AI skill
`swap-integration` v1.6.0 (github.com/Uniswap/uniswap-ai), installed 2026-10-06:

```text
header: x-agent-info: {"integration_name":"argx","decision_origin":"autonomous","version":"<ver>"}
observed limits: /check_approval ~10 req/s | /quote ~10 req/s | /swap ~10 req/s
```

The docs overview calls the attribution header optional; Uniswap's own skill calls `decision_origin`
required for agents ("autonomous" = no human approves each action) - ARG-X is autonomous, so it sends
it. The **exact field names and shape MUST be re-checked against the current OAS at P2 (§172)** before
anything depends on it. The ~10 req/s figure backs §111's rate-limiter defaults (poll interval is far
below it: ~6 tx/day).

Never:

```text
frontend
Git
source code
logs
database
client bundle
```

Store through environment variables.

Example:

```env
UNISWAP_API_KEY=...
```

---

# 6. ROUTING MODEL [v5.2]

[v5.1-R3.4] SUPERSEDED FOR EXECUTION by E1 (Part B): routing is chosen locally by QuoterV2 over a
fixed fee-tier set; the API's `routing`/`protocols` field no longer exists in this design. The
CLASSIC-only intent is preserved as "exactly one V3 pool, nothing exotic".

Routing types the Trading API may return (from the current docs/OAS — the agent must re-read the OAS, the list can grow):

```text
CLASSIC  WRAP  UNWRAP  BRIDGE  DUTCH_V2  DUTCH_V3  DUTCH_LIMIT  LIMIT_ORDER  PRIORITY  CHAINED
```

Endpoint mapping (official integration guide):

```text
CLASSIC / WRAP / UNWRAP / BRIDGE                 -> POST /swap
DUTCH_V2 / DUTCH_V3 / PRIORITY (UniswapX family) -> POST /order
CHAINED                                          -> /plan flow
```

ARG-X policy is an ALLOWLIST, not a blocklist:

```text
request:  protocols = [V2, V3, V4], routingPreference = BEST_PRICE   (validate names against the OAS)
accept:   quote.routing == "CLASSIC"  ONLY
anything else (including values this document does not know) -> REJECT: ROUTING_NOT_ALLOWED
```

- Never call /order, /plan or a bridge flow.
- WRAP / UNWRAP are never used: the bot trades WETH (an ERC-20), see D2.
- UniswapX would also need a minimum size (about 1,000 USDC-equivalent on Arbitrum per the current docs), so it is impossible at micro capital anyway.
- Reason for CLASSIC only: the grid engine expects trigger -> fresh quote -> transaction -> confirmed fill, not trigger -> signed order -> solver/auction -> later settlement.

---

# 7. ROUTER VERSION MANAGEMENT [v5.2]

[v5.1-R3.4] The `x-universal-router-version` header applies ONLY to the API route. Under E1 the
target is SwapRouter02 from the allowlist (routersV3.swapRouter02); "which router version" becomes
"which allowlisted address", and it changes only through a reviewed allowlist edit (Part G).

The Universal Router version is selected with the HTTP header `x-universal-router-version` (NOT a body field). The same value must be sent on /check_approval, /quote and /swap.

```env
UNISWAP_ROUTER_VERSION=2.0
```

- 2.0 is the Trading API default on Arbitrum at the time of writing. Do not use 2.1.x unless the operator sets it explicitly (2.1.1 is superseded by 2.1.2 and is only needed for fractional-bps integrator fees, which ARG-X does not use).
- The router address depends on the version. The allowlist is keyed by version (Part G).

Startup verification (this replaces the earlier `GET /supported_chains` step: that endpoint could not be confirmed in the official docs — do NOT invent or call it; if the current OAS does list such an endpoint it may be used as an additional check):

```text
1. Load config/allowlist.arbitrum.json.
2. router address for UNISWAP_ROUTER_VERSION must exist in the allowlist; eth_getCode(router) non-empty.
3. Send one small test /quote (USDT0 -> WETH) with the header. It must succeed with routing CLASSIC.
4. Any transaction target returned later by /swap must equal the allowlisted router.
5. If the API errors on the header/version, FAIL STARTUP. No silent fallback to another router or version.
```

---

# 8. IMPORTANT DISTINCTION: API ROUTER VS PROTOCOL DEPLOYMENT

Uniswap has multiple generations of deployments.

Do NOT assume:

```text
"latest Universal Router deployment"
=
"router version currently expected by my Trading API request"
```

The bot must distinguish:

```text
Uniswap protocol deployment information
```

from:

```text
Trading API-supported contract/version information
```

Trading API compatibility must win for the Trading API execution path.

---

# 9. WALLET

Environment:

```env
WALLET_ADDRESS=...
PRIVATE_KEY=...
```

The private key must never be hardcoded.

The wallet address must be derived from the signer where possible and compared against configured address.

Before transaction:

```text
derivedSignerAddress == configuredWalletAddress
```

If not:

```text
FAIL
```

---

# 10. ASSET DISCOVERY — CRITICAL

The bot must automatically detect the wallet's actual assets.

But it must NOT pretend that a normal RPC can enumerate every ERC-20 token on Earth.

A standard EVM RPC can directly answer:

```text
native ETH balance
balanceOf(token, wallet)
allowance(...)
```

only when the token contract address is known.

Therefore use three discovery layers.

---

# 11. ASSET DISCOVERY TIER 1 — CORE WATCHLIST

Mandatory configured assets:

```text
native ETH
USDT / USDT0
USDC
WETH
```

For every configured ERC-20:

```text
balanceOf(wallet)
decimals()
symbol()
name()
```

Use the contract address as identity.

---

# 12. ARBITRUM USDT / USDT0

[v5.2] This address is Tether's canonical Arbitrum stablecoin contract. It has historically been labelled "USDT" on block explorers and was upgraded (same proxy address) to "USD₮0" during 2025-2026 as Tether migrated to the omnichain USDT0 standard — confirm the CURRENT label at build time, do not assume either name. Candidate address (verify, do not trust):

```text
0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9
```

Decimals:

```text
6
```

However:

> NEVER trust this value merely because it is in this document.

At startup verify:

```text
chainId
contract bytecode
decimals
symbol
```

and optionally verify against the current canonical source.

If wallet has a different token whose symbol is:

```text
USDT
```

do NOT automatically classify it as canonical USDT.

It must be treated as:

```text
UNKNOWN_TOKEN
```

until verified.

[v5.2] Symbol is informational only. The on-chain symbol of this token may read "USDT", "USDT0" or "USD₮0" depending on the upgrade state.

```text
Identity = chainId + address + bytecode present + decimals == 6.
Accept symbols listed in USDT0_SYMBOL_ALIASES (default: USDT,USDT0,USD₮0) and LOG the observed one.
FAIL if address / bytecode / decimals checks fail. Do NOT fail on a symbol alias mismatch alone.
```

Native USDC (watchlist only, not traded): `0xaf88d065e77c8cC2239327C5EDb3A432268e5831` (6 decimals). Bridged USDC.e is a DIFFERENT token and stays UNKNOWN_TOKEN until explicitly added to the registry.

---

# 13. ARBITRUM WETH [v5.2 — FIXED]

The v5.1 text contained a truncated, corrupted address. Never copy an address from a truncated string.

Canonical Arbitrum One WETH (ERC-20, 18 decimals):

```text
0x82aF49447D8a07e3bd95BD0d56f35241523fBab1
```

Verify at startup and in `verify-allowlist`: chainId, eth_getCode non-empty, decimals() == 18, symbol() == "WETH"; at build time compare with the Uniswap token list / Arbiscan.

WETH is the bot's ETH TRADING asset (D2). Native ETH is gas only. They remain separate asset identities.

---

[v5.1-R3.2 - VERIFIED] The Uniswap UI displays this ERC-20 as "ETH" (and USD<u>0</u> as "USDT"),
which is why a wallet holding native ETH shows no "WETH" entry at all. Two hard reasons the bot must
still trade the ERC-20 and never native ETH: (1) SS72 requires `value == 0` on every transaction the
bot sends, and a native-ETH swap would carry value > 0; (2) the Trading API returns routing values
WRAP/UNWRAP for native-ETH flows, and D4 accepts only CLASSIC. Trading WETH keeps both rules intact
and keeps gas (native ETH) separate from inventory (WETH). The interface can hide the wrap because it
does it for the user; the bot deliberately does not wrap.

# 14. ASSET DISCOVERY TIER 2 — TRANSFER HISTORY

Optional automatic discovery:

```text
ERC-20 Transfer events involving wallet
```

Use logs/indexing to discover token addresses that the wallet has interacted with.

Possible sources:

```text
RPC logs
indexer API
Blockscout / explorer API
other configured indexer
```

Do not scan the entire Arbitrum chain from genesis on every startup.

Maintain:

```text
discovered_token_registry
```

with:

```text
address
first_seen_block
last_seen_block
symbol
decimals
balance
```

---

# 15. ASSET DISCOVERY TIER 3 — OPTIONAL INDEXER

If an indexer is configured:

```env
INDEXER_ENABLED=true
```

use it for broader token discovery.

If no indexer exists:

```text
core watchlist + known wallet transfer history
```

is acceptable.

The bot must NOT claim:

```text
"all wallet tokens discovered"
```

unless it actually has complete indexing coverage.

---

# 16. DISCOVERY ≠ TRADABLE

[v5.1-R3.4] Under E1, "tradable" is redefined accordingly: a token pair is tradable when
`getPool` returns a pool with `liquidity() > 0` AND `QuoterV2.quoteExactInputSingle` returns a
non-reverting positive amountOut for an amount equal to MIN_ORDER_USD. The API's "successful CLASSIC
quote" test is replaced by exactly this two-call check. Measured example: USDT0/WETH 0.05% passes;
USDT0/SOL reverts and its only pool has liquidity 0 -> not tradable (see the SOL note above).

Every discovered token gets:

```text
DISCOVERED
```

not automatically:

```text
TRADABLE
```

Transition:

```text
DISCOVERED
 ↓
TOKEN_VALIDATION
 ↓
UNISWAP_PERMISSION_CHECK
 ↓
ROUTE_CHECK
 ↓
LIQUIDITY_CHECK
 ↓
RISK POLICY
 ↓
TRADABLE
```

---

[v5.1-R3.2 - MEASURED, 2026-10-06] **SOL is NOT tradable by this bot on Arbitrum.** Evidence:
`SOL` (Wormhole) does exist on Arbitrum at `0xb74Da9FE2F96B9E0a5f4A3cf0b92dd2bEC617124` (symbol `SOL`,
9 decimals, name "Wrapped SOL (Wormhole)", listed in Uniswap's official token list), BUT
`UniswapV3Factory.getPool(USDT0, SOL, fee)` returns a pool only for fee 500 and that pool's
`liquidity()` is **0**; every route tried reverts - direct USDT0->SOL and five two-hop paths
USDT0->WETH->SOL (100/500, 500/500, 100/3000, 500/3000, 100/10000). A zero-liquidity pool means no
executable quote, so no entry and no exit. Consequence: **D2 stays WETH <-> USDT0**; adding SOL would
require a different chain or a different DEX, both outside D3 and the CLASSIC-only rule (D4).
Re-check cheaply at P2 with one real `/quote` once the API key exists (V4 pools are not covered by the
probe above, and a successful CLASSIC quote remains the only definition of tradable - §18).
For the record, SOL is *more* volatile than ETH (4h ATR% median 1.893% vs 1.507%, 86% of candles
qualify) - it would be the better grid asset on a chain where it actually trades.

# 17. TOKEN VALIDATION

At minimum:

```text
chainId
address
bytecode exists
decimals
symbol
balance
```

For trade-enabled tokens:

```text
Uniswap supported/permission status
route availability
liquidity
price impact
```

If unsupported:

```text
do not trade
```

---

# 18. TOKEN PERMISSIONS [v5.2]

`POST /permissions` was specified in v5.1 but could not be confirmed in the official Uniswap docs. Do not call endpoints that are not in the current OAS.

Tradability of a token = ALL of:

```text
(a) address is in the verified registry / allowlist
(b) a fresh /quote succeeds with routing == CLASSIC
(c) token is not on Uniswap's unsupported-token list (the API returns no quote for those)
(d) liquidity and price-impact gates pass
```

In v5.1-R1 only USDT0 and WETH are TRADABLE. Every other discovered asset stays DISCOVERED-only.

---

# 19. PORTFOLIO MODEL

Portfolio state:

```ts
interface PortfolioState {
    chainId: number
    walletAddress: string

    nativeEth: bigint

    assets: AssetBalance[]

    totalEquityUsd?: number

    tradingCapitalUsd: number
    gasReserveUsd: number
    deployableCapitalUsd: number

    ethRatio: number
    stableRatio: number

    timestamp: number
}
```

---

# 20. BALANCE REFRESH

Refresh balances:

```text
startup
periodically
before execution
after approval
after swap
after restart recovery
```

Before broadcasting, refresh again.

Never assume the balance from five seconds ago is still valid.

---

# 21. GAS ASSET [v5.2]

Native ETH is 100% gas asset (D2). There is no such thing as "native-ETH trading inventory" in v5.1-R1: the ETH-side of the trading pair is WETH (an ERC-20, §13), held and accounted separately from the native-ETH gas reserve.

```text
gas reserve        = native ETH (§22)
trading inventory   = WETH lots (Part D)
```

Never move native ETH into or out of a trade. Never derive the gas reserve from WETH balance.

---

# 22. GAS RESERVE [v5.2-fix2 — unit-mismatch in the first review pass corrected]

Both inputs must be in the SAME unit (native ETH, wei) before comparing:

```text
quoteGasNative     = quote.gasFeeUSD / ETHUSD(feed)             (quote.gasFeeUSD is USD, §63 — convert first)
pendingTxNative    = estimateGas x maxFeePerGas                 (already native/wei)
worstCaseTxNative  = max( max(last 5 quoteGasNative), pendingTxNative )
gasReserveNative   = GAS_RESERVE_TX_COUNT x worstCaseTxNative x GAS_RESERVE_MULTIPLIER
```

A unit test must assert this function rejects a call where any input is passed already-in-USD.

Default `GAS_RESERVE_TX_COUNT=6` (2 approvals + entry + exit + one protective retry + spare), multiplier 1.5.

- Native ETH is never inventory (D2). Inventory = WETH lots only.
- Before any quote exists, use eth_estimateGas of a representative approve() call x 3 as a temporary estimate.
- Never use a hardcoded USD constant.

---

# 23. GAS-STARVED MODE

If:

```text
nativeETH < requiredGasReserve
```

then:

```text
GAS_STARVED
```

Actions:

```text
no new live swap
no automatic gas-spending loop
continue market monitoring
continue paper simulation
log opportunity
```

Do NOT spend the last ETH on a trade merely because strategy says BUY.

[v5.2] With the initial scenario (native ETH < $0.01) the bot is GAS_STARVED at startup and will NOT trade. That is correct behaviour.

- The operator must send a small amount of native ETH (roughly $1-2 worth is plenty on Arbitrum One) to the bot wallet before P6 / P7.
- The bot must NOT try to obtain gas by swapping USDT0 for ETH (that swap itself needs gas).

---

# 24. CURRENT MICRO-CAPITAL PROFILE

Expected initial state:

```text
USDT ≈ $3.92
native ETH < $0.01
ETH trading inventory ≈ 0
```

At startup:

```text
MICRO_MODE = true
```

when:

```text
deployableCapital < $25
```

---

# 25. MICRO MODE RULES

For:

```text
$0–$10
```

use:

```text
maxPairs = 1
maxActiveGridLevels = 2
maxOpenCycles = 1
maxSimultaneousEntries = 1
```

No multi-pair rotation.

No large grid.

No frequent rebalance.

No unnecessary approvals.

No meaningless dust transactions.

[v5.2] The $10-$25 band (still MICRO because MICRO_MODE_THRESHOLD_USD=25) uses the same limits as $0-$10: maxPairs=1, maxActiveGridLevels=2, maxOpenCycles=1, maxSimultaneousEntries=1.

---

# 26. INITIAL ONE-SIDED BOOTSTRAP [v5.2-fix3 — WETH, not native ETH]

Because current wallet state is approximately:

```text
USDT0 ≈ $3.92
WETH  ≈ 0
native ETH ≈ 0 (gas, D2)
```

the bot initially holds no WETH, so it cannot start with a SELL.

Initial state:

```text
USDT0 inventory
    ↓
WAIT BUY TRIGGER
    ↓
BUY (USDT0 -> WETH)
    ↓
WETH lot exists
    ↓
CREATE EXIT (TARGET_EXIT / TRAIL_EXIT / PROTECTIVE_EXIT, Part D)
```

Do NOT create SELL intents before a WETH lot exists.

---

# 27. TWO-SIDED CYCLE AFTER BOOTSTRAP [v5.2-fix3]

Once a WETH lot exists, the position holds both:

```text
WETH lot (Part D)
+
remaining USDT0 inventory
```

Example conceptual cycle:

```text
USDT0
 ↓ BUY
WETH
 ↓ SELL
USDT0
```

Every cycle is individually accounted for (§85-88).

---

# 28. GRID MODEL

The grid is:

```text
VIRTUAL
STATEFUL
EVENT-DRIVEN
```

It is NOT a set of native limit orders sitting on-chain.

Flow:

```text
Price Trigger
      ↓
Fresh Quote
      ↓
Execution Cost Model
      ↓
Risk Gate
      ↓
Economics Gate
      ↓
Approval Check
      ↓
Transaction Build
      ↓
Simulation
      ↓
Broadcast
      ↓
Receipt
      ↓
Actual Fill
```

---

# 29. GRID SPACING

Starting model:

```text
gridSpacing = ATR × multiplier
```

Use log-price levels where appropriate.

Clamp:

```text
minSpacing
maxSpacing
```

Spacing must respond to volatility.

Do not use a fixed:

```text
1%
```

grid for all conditions.

---

# 30. GRID RECENTERING

Recenter only when:

```text
price displacement > threshold × ATR
```

or:

```text
center invalid
```

or:

```text
regime changed materially
```

with:

```text
minimumRecenterInterval
```

Never recenter on every tick.

---

# 31. RANGE REGIME [v5.2]

Use the grid when `regime == RANGE` (Part C).

```text
rangeScore = 100 - max(trendStrength, panicScore)      (0..100; Part C defines both inputs)
```

Requirements:

```text
validData
rangeScore >= RANGE_MIN_SCORE            (default 45 — i.e. trendStrength and panicScore both moderate)
volatility acceptable  (MIN_SPACING_BPS <= GRID_ATR_MULT x atrPct(15m) x 1e4 <= MAX_SPACING_BPS)
liquidity sufficient   (§75 layers pass, price impact within bounds)
risk allowed           (Part D gate matrix)
capital sufficient     (>= MIN_VIABLE_CAPITAL_USD deployable)
economics positive     (§61)
```

`rangeScore` is informational / a secondary sanity check — the actual RANGE entry decision is `regime == RANGE`, which Part C already derives from `trendStrength` and `panicScore` directly (§ decision table). RANGE_MIN_SCORE add to §169 defaults.

---

# 32. REGIME ENGINE

Supported regimes:

```text
RANGE
BULL_TREND
BEAR_TREND
BREAKOUT_UP
BREAKOUT_DOWN
PANIC
TRANSITION
```

---

# 33. REGIME FEATURES

Use:

```text
EMA25
EMA50
EMA100
EMA200

ATR
realized volatility
volatility percentile
ADX
EMA slope

5m returns
15m returns
1h returns
4h returns

volume ratio
range width
breakout distance
price acceleration
```

No single indicator may be the sole regime decision.

---

# 34. REGIME HYSTERESIS

Starting values:

```text
trendEnterScore = 70
trendExitScore = 55
```

These are configurable starting points.

Use:

```text
minimum regime duration
```

If scores are ambiguous:

```text
TRANSITION
```

TRANSITION behavior:

```text
reduce size
reduce frequency
increase required edge
```

---

# 35. BULL TREND [v5.2]

```text
prefer holding the WETH lot over exiting at the first grid level (D10, Part D: exit mode -> TRAIL_EXIT)
do not sell the full WETH lot merely because one grid level was touched
allow the trailing stop (§99) to run
```

[MICRO_MODE has only one lot; the "increase target inventory" language from the original v5.1 text applied to the multi-level grid (P5+, §42) and is superseded there — see §40.]

---

# 36. BEAR TREND [v5.2]

```text
no new ENTRIES (Part C entry-permission table)
if already LONG: PROTECTIVE_EXIT gate is active (regime-triggered exit, Part D), debounced 1 closed bar
never: unlimited averaging down / DCA into a losing position
```

---

# 37. BREAKOUT UP [v5.2]

```text
no new ENTRIES (no chasing, Part C)
if already LONG: switch to TRAIL_EXIT mode (§99), do not exit early on a nearby grid level
```

---

# 38. BREAKOUT DOWN [v5.2]

```text
no new ENTRIES
if already LONG: PROTECTIVE_EXIT gate is active (Part D), debounced 1 closed bar
```

---

# 39. PANIC [v5.2]

```text
no new ENTRIES
if already LONG: PROTECTIVE_EXIT gate is active (Part D) — this is a debounced regime-triggered exit through the
normal quote -> simulate -> sign pipeline, NEVER an unconditional market-sell-everything
```

Recovery to normal entries requires panicScore < PANIC_EXIT_SCORE for 6 consecutive bars (Part C).

---

# 40. INVENTORY TARGETS

Starting values:

```text
PANIC        0–10% ETH
BEAR        10–30%
RANGE       35–55%
BULL        55–75%
STRONG_BULL 60–80%
```

These are configurable.

Use smoothing.

No instant:

```text
20% → 80%
```

inventory flip.

[v5.2] In MICRO_MODE the inventory-target table and its smoothing are DISABLED. State is simply FLAT or LONG (one position, Part D; regime behaviour is §35-39). The targets apply only when deployableCapital >= MICRO_MODE_THRESHOLD_USD and the multi-level grid is enabled (P5+).

---

# 41. STRATEGY BLENDING

Conceptual:

```text
RANGE:
    grid = high
    trend = low

BULL:
    grid = medium
    trend = high

BEAR:
    grid = low
    defensive = high

BREAKOUT:
    grid = reduced
    trend = high

PANIC:
    grid = off
    defensive = high
```

Weights transition gradually.

---

# 42. CAPITAL ENGINE

Compute:

```text
totalEquity
-
gasReserve
=
deployableCapital
```

Grid count must scale sublinearly.

Starting bands [v5.2 — reconciled with §25/MICRO_MODE_THRESHOLD_USD=25]:

```text
$0–$25          → MICRO_MODE: exactly 1 open cycle, maxActiveGridLevels=2 (Part D, one FLAT<->LONG position)
$25–$100        → 3-6
$100–$1,000     → 5-12
$1,000+         → 8-24
```

The multi-level table only applies once capital is OUT of MICRO_MODE (>= MICRO_MODE_THRESHOLD_USD). Liquidity and economics (§61) can reduce these further; they never increase them.

---

# 43. ORDER SIZE

Use:

```text
orderSize =
min(
    capitalBasedSize,
    riskBasedSize,
    inventoryBasedSize,
    liquidityBasedSize,
    venueMinimum,
    venueMaximum
)
```

If resulting size is invalid:

```text
REJECT
```

---

# 44. MINIMUM VIABLE CAPITAL

If:

```text
deployableCapital < minimumViableCapital
```

then:

```text
OBSERVE_ONLY
```

Bot continues:

```text
market data
features
regime
paper simulation
logging
```

but:

```text
NO LIVE SWAP
```

---

# 45. TRADE INTENT

Strategy produces only:

```ts
interface TradeIntent {
    intentId: string
    strategyId: string
    cycleId?: string

    tokenIn: Address
    tokenOut: Address

    side: "BUY" | "SELL"
    intentType: "ENTRY" | "TARGET_EXIT" | "TRAIL_EXIT" | "PROTECTIVE_EXIT"

    amountIn: bigint                 // token-unit bigint, never a float

    triggerPrice: bigint             // fixed-point (1e18) or tick, never `number`
    targetPrice?: bigint

    maxSlippageBps: number
    maxPriceImpactBps: number

    plannedSpacingBps: number        // [v5.2] the ATR-based grid spacing the STRATEGY computed (Part C).
                                      // Renamed from the removed `requiredEdgeBps`, which duplicated
                                      // requiredTargetBps (§61) with no defined relationship. The
                                      // strategy does NOT compute requiredTargetBps: it has no gas/quote
                                      // data. The execution engine computes requiredTargetBps (§61) from
                                      // live cost data and takes effectiveTargetBps = max(plannedSpacingBps,
                                      // requiredTargetBps). ENTRY is rejected if that max is unreachable
                                      // given current volatility (§169 MAX_SPACING_BPS).

    regime: Regime
}
```

Prices and amounts are `bigint` end to end (Part H, engineering rules); `number` is only for logs/UI, converted at the boundary.

Strategy must not know:

```text
router
RPC
gas transaction format
nonce
private key
```

---

# 46. EXACT INPUT [v5.2]

All live swaps use `EXACT_INPUT` (exact amount in, minimum amount out).

```text
BUY  (USDT0 -> WETH): exact USDT0 input,  minimum WETH output
SELL (WETH -> USDT0): exact WETH input,   minimum USDT0 output
```

Both legs are ERC-20 -> ERC-20 (D2). Neither leg ever touches native ETH; `value == 0` on every transaction (§72).

---

# 47. SLIPPAGE UNITS

Internal system:

```text
basis points
```

Example:

```text
50 bps = 0.50%
```

Uniswap API request format must follow the current API schema.

Where the API expects:

```text
slippageTolerance = percent
```

convert correctly:

```text
50 bps → 0.50
```

Do not accidentally send:

```text
50
```

when the API expects:

```text
0.50
```

---

# 48. FRESH QUOTE

Each trade trigger requires:

```text
fresh /quote
```

Do not reuse old quote data.

Store:

```text
requestId
timestamp
tokenIn
tokenOut
amount
quote
routing
gas
price impact
slippage
permitData if present
```

---

# 49. QUOTE FRESHNESS [v5.2]

```env
MAX_QUOTE_AGE_MS=5000
MAX_REQUOTES_PER_INTENT=2
EXIT_RETRY_BACKOFF_MS=500
EXIT_RETRY_BACKOFF_MAX_MS=8000
EXIT_RETRY_JITTER_PCT=25
```

- Retry backoff for PROTECTIVE_EXIT is exponential (`EXIT_RETRY_BACKOFF_MS x 2^(n-1)`), capped at
  `EXIT_RETRY_BACKOFF_MAX_MS`, with symmetric jitter of `EXIT_RETRY_JITTER_PCT` so repeated attempts do not
  line up. Total attempts = `MAX_REQUOTES_PER_INTENT + 1`.
- Quote age = time from receiving the API response to signing.
- The swap transaction carries its own minimum output and deadline, so quote freshness protects the ECONOMICS decision while slippage/minOut protects the fill. A 1,000 ms limit is unrealistic for a multi-step pipeline.
- After an approval confirmation, or any wait longer than MAX_QUOTE_AGE_MS: re-quote and re-run economics.
- After MAX_REQUOTES_PER_INTENT failed attempts: HOLD (for ENTRY) or retry with backoff and alert (for PROTECTIVE_EXIT).

---

# 50. ROUTING POLICY

Default:

```text
protocols = [V2, V3, V4]
routingPreference = BEST_PRICE
```

This restricts the strategy to Uniswap AMM liquidity.

Do NOT silently add:

```text
UNISWAPX_V2
UNISWAPX_V3
```

---

# 51. CLASSIC ROUTE

If quote says:

```text
routing == CLASSIC
```

then:

```text
POST /swap
```

is used.

---

# 52. UNISWAPX ROUTE — REJECTED IN v5.1-R1 [v5.2]

The routing allowlist (§6) rejects `DUTCH_V2` / `DUTCH_V3` / `DUTCH_LIMIT` / `LIMIT_ORDER` / `PRIORITY` outright: `ROUTING_NOT_ALLOWED`. No code path calls `POST /order`.

```env
UNISWAPX_ENABLED=false     # startup FAILS if this is not false (§170)
```

There is no "future configuration enables UniswapX" branch to implement in v5.1-R1. If UniswapX is ever wanted later, it needs its own reviewed change: new intent type, new adapter method, and — per the official docs — a practical minimum order size that a micro wallet cannot meet anyway.

---

# 53. CHAINED ROUTE [v5.2]

Rejected by the routing allowlist (§6). No code path may call /plan, /order or a bridge endpoint in v5.1-R1.

---

# 54. BRIDGE

Cross-chain bridging:

```text
DISABLED
```

for current ARG-X v5.1.

---

# 55. WRAP / UNWRAP [v5.2]

Not used in v5.1-R1. The bot trades WETH directly (D2); native ETH is never wrapped or unwrapped. A quote with routing WRAP or UNWRAP is rejected by the routing allowlist.

---

# 56. APPROVAL FLOW [v5.2]

For an ERC-20 input (USDT0 or WETH):

```text
1. Read the on-chain allowance(owner = wallet, spender = PERMIT2).
   Also call /check_approval (same x-universal-router-version header) as a cross-check.
   On disagreement: the on-chain allowance wins, log a warning.
2. If allowance < needed -> approval required.
   It is NEVER sent before the preliminary Economics check (§128), and never when AUTO_APPROVE is off
   (log APPROVAL_REQUIRED instead).
3. Approval tx = ERC-20 approve(PERMIT2, cap), built locally with viem's ABI encoder.
   (It is not Uniswap-generated calldata, so Rule 6 does not apply. The API's approval tx is used only
   if the operator sets APPROVAL_SOURCE=api; the API example returns an UNLIMITED approval.)
   Checks: tx.to == the token address (allowlist); decoded spender == PERMIT2; amount == cap; value == 0.
4. If /check_approval returns a non-null `cancel` transaction (token requires an allowance reset first),
   send the reset first, wait for confirmation, then approve.
5. Wait for confirmation, refresh the allowance from chain, then RE-QUOTE (the old quote is stale) and continue.
```

---

# 57. PERMIT2

If `/quote` returns:

```text
permitData
```

the bot must:

```text
sign the Permit2 data from THAT SAME QUOTE
```

and send both:

```text
quote
permitData
signature
```

to `/swap` as required by the current API schema.

Never reuse a signature from an older quote.

Never attach a signature without the matching permitData.

[v5.2] Additional checks before signing permitData:

```text
domain.chainId == 42161
domain.verifyingContract == PERMIT2 (allowlist)
permitted spender == allowlisted router
token == tokenIn, amount >= amountIn
expiry / sigDeadline in the future and <= 30 minutes ahead
```

Sign exactly the returned domain/types/values with viem `signTypedData`. If `/quote` returns permitData == null, send neither `signature` nor `permitData`. The signature lives in memory only, for one /swap call; never persist or log it.

---

# 58. APPROVAL TRANSACTION SAFETY

If a token approval is required:

```text
approval transaction
```

must separately pass:

```text
chainId
from
to
data
value
gas
simulation
risk
gas reserve
```

Then wait for confirmation before relying on the new allowance.

---

# 59. APPROVAL ECONOMICS [v5.2]

Approval gas is a ONE-TIME setup cost:

```text
setupBps = approvalGasUsd / SETUP_AMORTIZATION_TRADES / notionalUsd x 1e4      (0 once both approvals exist)
```

- Both approvals (USDT0 -> PERMIT2 and WETH -> PERMIT2) must exist BEFORE the first BUY (Exit-Readiness Gate, Part D).
- Default `AUTO_APPROVE_MICRO=false`: the bot logs `APPROVAL_REQUIRED` and spends no gas; the operator runs `cli approve --token USDT0|WETH` once (must support `--dry-run`).
- If `AUTO_APPROVE_MICRO=true`: allowed only for allowlisted tokens, spender == PERMIT2, and approvalGasUsd / deployableCapitalUsd <= MAX_APPROVAL_COST_BPS (default 100 bps).

---

# 60. APPROVAL ALLOWANCE POLICY [v5.2]

```text
EXACT      approve the exact trade amount each time (extra gas on every trade; not for micro)
BOUNDED    approve a cap (default)
UNLIMITED  NOT allowed in v5.1-R1
```

[v5.2-fix2] `APPROVAL_CAP_USD` must not dwarf the wallet it protects: at MICRO capital a flat $100 cap against a ~$4 wallet is a bigger blast radius than the funds at risk.

```text
cap(token) = clamp( 5 x deployableCapitalUsd, 10 x MIN_ORDER_USD, APPROVAL_CAP_USD )   converted to token units
             (USDT0: 6 decimals; WETH: divide by ETHUSD, round up)
```

`APPROVAL_CAP_USD=100` (§169) is now a ceiling, not the default working cap — re-approve (small extra gas) as capital grows rather than pre-authorizing far beyond current holdings. A bounded cap that is never hit means no re-approval gas in practice; growth in `deployableCapitalUsd` naturally raises the cap over time.

---

# 61. ECONOMICS GATE [v5.2]

All values in bps of trade notional unless stated.

```text
mid                 = market-feed mid price (Part E)
entryQuoteCostBps   = (quotedExecPrice - mid) / mid x 1e4          (BUY; sign-flipped for SELL)
                      -> already contains pool fee + price impact + feed/pool basis
exitQuoteCostBps    = entryQuoteCostBps + EXIT_COST_MARGIN_BPS      (estimate; replaced by a real quote at exit)
gasBps(tx)          = expectedGasUsd(tx) / notionalUsd x 1e4        (§63)
setupBps            = see §59

roundTripCostBps    = entryQuoteCostBps + exitQuoteCostBps + gasBps(entry) + gasBps(exit) + setupBps
requiredTargetBps   = roundTripCostBps x COST_SAFETY_MULT + MIN_NET_PROFIT_BPS
```

ENTRY is allowed only if `plannedTargetBps >= requiredTargetBps`, where plannedTargetBps is the grid spacing (Part C). Effective target = max(ATR-based spacing, requiredTargetBps): at micro capital the COST FLOOR dominates, the effective grid is wide and trades are rare. That is correct behaviour.

TARGET_EXIT executes only when the fresh exit quote gives:

```text
expectedNetPnlBps = (exitExecPrice / entryExecPrice - 1) x 1e4 - gasBps(entryActual) - gasBps(exit)  >=  MIN_NET_PROFIT_BPS
```

TRAIL_EXIT and PROTECTIVE_EXIT do not use this gate (Part D matrix).

Ownership (no double counting): fee / price impact / basis come from the QUOTE only; gas comes from the gas model only; slippage tolerance is a protection parameter and is never subtracted as a cost.

[v5.1-R3.2 - MEASURED ON-CHAIN, 2026-10-06] Numbers from a read-only probe on Arbitrum One
(UniswapV3Factory.getPool + QuoterV2.quoteExactInputSingle + eth_getGasPrice); no transaction was sent:

```text
pool USDT0/WETH 0.05% (0x641C00A822e8b671738d32a431a4Fb6074E5c79d) - largest V3 pool of the four:
    round trip of 4 USDT0 = 10 bps all-in (pool fee + impact), gas 96.318 units per swap
    gas price 0.02 gwei, ETH $2.714 -> 0.0052 USD per swap
    => requiredTargetBps at notional 3.54 USD  = 126 bps   (ATR% >= 1.57% for spacing >= 126)
    => requiredTargetBps at notional 23.50 USD = 70 bps
pool 0.01% (0x42161084d0672e1d3F26a9B53E653bE2084ff19C): 9 bps round trip but 158.722 gas per swap
    => 153 bps required at 3.54 USD - WORSE than the 0.05% pool at micro size (gas dominates the 4 bps saving)
pool 0.30% (0xc82819F72A9e77E2c0c3A69B3196478f44303cf4): 59 bps round trip -> 199 bps required at 3.54 USD
```

CROSS-CHECK FROM THE UNISWAP INTERFACE (same day, Arbitrum, no wallet connected):
the swap panel quoted 1 ETH -> 2,719.49 USDT while the panel's own mid was 2,721.34 USDT
(= 6.8 bps visible cost), which agrees with the 10 bps round trip measured with QuoterV2.
The interface labels the tokens "ETH" and "USDT": those are DISPLAY aliases - on chain the pool's
token0 is WETH (0x82aF...) and token1 is USD<u>0</u> (0xFd08...) - see SS13 and SS12.

Consequence for the strategy: at ~4 USD the economics gate is cleared on the **4h timeframe only**
(ETH/USDT 4h ATR% median 1.507% -> spacing 121 bps; 40.9% of the last 300 closed 4h candles qualify;
15m and 1h: 0%). At ~25 USD the 4h grid clears it comfortably. Prefer the 0.05% pool at micro size;
`plannedTargetBps` must still be >= requiredTargetBps, so a 15m grid simply never enters - correct.

---

# 62. NO DOUBLE COUNTING [v5.2]

Defined by the ownership rule at the end of §61. Each cost term has exactly one owner; the implementation must include a unit test that recomputes a known quote and shows no term is counted twice.

---

# 63. GAS COST [v5.2]

```text
expectedGasUsd  = gasUseEstimate (from the quote, else eth_estimateGas) x (baseFee + priorityFee) x ETHUSD(feed)
worstCaseGasUsd = quote.gasFeeUSD, or gasLimit x maxFeePerGas x ETHUSD  (the API gas fee is gasLimit x maxFeePerGas = an upper bound)
```

- Economics (§61) uses expectedGasUsd. MAX_GAS_BPS_OF_NOTIONAL and the gas reserve use worstCaseGasUsd.
- [v5.2-fix2] On current Arbitrum Nitro, `eth_estimateGas` folds the L1 data-posting cost into its gas estimate, so no separate L1 fee is normally added. This is an Arbitrum-internals detail that can change across upgrades: at startup, `verify-allowlist` (Part G) should sanity-check one estimateGas result against `NodeInterface.gasEstimateComponents` (or the current equivalent precompile/RPC method) and log a warning — not silently trust this document — if they disagree.
- Record actual gasUsed x effectiveGasPrice from the receipt (§83).

---

# 64. PRICE IMPACT

Reject if:

```text
priceImpact > maxAllowedPriceImpact
```

Threshold is strategy/config dependent.

Do not compensate for excessive price impact merely by increasing slippage.

---

# 65. SLIPPAGE

Slippage is a protection limit.

It is NOT:

```text
expected trading edge
```

Higher allowed slippage must never be interpreted as higher expected profitability.

---

# 66. LIQUIDITY GATE

Trade size must not consume an excessive fraction of available route liquidity.

If liquidity is insufficient:

```text
reduce size
```

or:

```text
REJECT
```

---

# 67. RISK GATE

Trade must satisfy:

```text
drawdown
daily loss
inventory limits
capital limits
gas reserve
pair limits
consecutive loss
circuit breaker
```

---

# 68. FINAL TRADE GATE [v5.2]

A transaction may be signed only when ALL gates applicable to its intent type pass (matrix in Part D).

```text
ALL intent types:
  validData, quoteValid (CLASSIC + fresh), routeValid, tokenAllowed, gasAllowed, liquidityValid,
  priceImpactValid, slippageValid, feedQuoteDeviationValid, simulationSuccess, noDuplicate,
  noPendingTx, targetAllowed, valueZero

ENTRY additionally:
  regimeAllowed, capitalAllowed, inventoryAllowed, riskAllowed, economicsValid,
  exitReadiness, noCircuitBreaker

TARGET_EXIT additionally: economicsValid (expectedNetPnlBps >= MIN_NET_PROFIT_BPS)
TRAIL_EXIT / PROTECTIVE_EXIT: no economics / regime / daily-loss gates
```

---

# 69. PRE-BROADCAST CHECKLIST

Before signing:

```text
[ ] chainId == 42161
[ ] signer address correct
[ ] tokenIn verified
[ ] tokenOut verified
[ ] token balances current
[ ] native ETH balance current
[ ] gas reserve preserved
[ ] allowance current
[ ] quote current
[ ] quote routing supported
[ ] amountIn still available
[ ] min amountOut valid
[ ] price impact valid
[ ] slippage valid
[ ] economics valid
[ ] transaction target allowed
[ ] transaction data non-empty
[ ] transaction value valid
[ ] deadline valid
[ ] nonce current
[ ] no duplicate intent
[ ] no conflicting pending transaction
[ ] risk state unchanged
```

Then:

```text
build → simulate → re-check → sign
```

---

# 70. TRANSACTION TARGET ALLOWLIST [v5.2]

[v5.1-R3.4 - E2] The broadcast target under the local route is the allowlisted SwapRouter02
(`routersV3.swapRouter02`, `0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45`), reached with the single
selector `exactInputSingle` (0x04e45aaf). The Universal Router entry remains in the allowlist for a
future API route but MUST NOT be a broadcast target while E1 holds: the target check stays an exact,
case-insensitive equality against the allowlist, never a set membership.

Allowed transaction targets are ROLE-BASED (chain 42161). Values live in `config/allowlist.arbitrum.json` (Part G).

```text
TOKEN   USDT0  0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9
        WETH   0x82aF49447D8a07e3bd95BD0d56f35241523fBab1
        -> only for approve(PERMIT2, cap)   (selector 0x095ea7b3)
ROUTER  Universal Router 2.0  0xa51afafe0263b40edaef0df8781ea9aa03e381a3
        -> only for the swap transaction returned by /swap
PERMIT2 0x000000000022D473030F116dDEE9F6B43aC78BA3
        -> spender / EIP-712 verifyingContract; not a broadcast target in v5.1-R1
```

[v5.1-R3.2 - MEASURED, 2026-10-06] The official feed `developers.uniswap.org/deployments.json`
(chainId 42161, generated 2026-09-22) lists FOUR UniversalRouter deployments:
`0x96b2FD2F80e9428Daa65d859653117D453981AB4`, `#v2.1.1 0x8B844f885672f333Bc0042cB669255f93a4C1E6b`,
`#v2.1.2 0x2d01411773c8C24805306E89A41F7855C3c4Fe65`, plus the allowlisted
`0xa51afafe0263b40edaef0df8781ea9aa03e381a3` (all four have bytecode on chain: 19499 / 21738 /
24546 / 24380 bytes). The feed does not label any of them "2.0", so which address a real `/swap`
returns is an OPEN question: answer it at P2 (one live quote + `/swap` call, no signature) and update
`config/allowlist.arbitrum.json` + `UNISWAP_ROUTER_VERSION` to match what the API actually targets,
then record it in SPEC_CONFLICTS.md. Never widen the allowlist to "any of the four".

Compare addresses case-insensitively after `getAddress()`. Any other `to` -> NO SIGN, NO BROADCAST. The bot must NOT use an arbitrary target, an unknown contract or an AI-generated address. The allowlist is read-only at runtime.

---

# 71. TRANSACTION DATA

For API-generated swap transactions:

```text
data
```

must be treated as opaque validated calldata.

Do not modify:

```text
data
```

Do not patch calldata manually.

Do not append commands manually.

Do not decode/re-encode and resend unless the official integration explicitly requires it.

[v5.2] READ-ONLY decoding of the calldata for verification (e.g. recipient == wallet, no unexpected commands) is ALLOWED and recommended. Decode -> re-encode -> send remains forbidden.

---

# 72. VALUE [v5.2]

Every transaction the bot sends (approve or swap) must have `value == 0`, because native ETH is never traded (D2). Any non-zero value -> NO SIGN.

---

# 73. SIMULATION LAYER 1

The `/quote` response is already simulated by the Uniswap API.

Use that as:

```text
route viability check
```

But it is not sufficient as the only final protection.

---

# 74. SIMULATION LAYER 2

When calling `/swap`:

```text
simulateTransaction=true
```

when supported by the current API request schema.

If the API says simulation fails:

```text
NO BROADCAST
```

The API documentation explicitly notes that simulation is not a guarantee of later on-chain success because state, gas and slippage can change after simulation.

---

# 75. SIMULATION LAYER 3 — LOCAL RPC

After `/swap` returns the transaction:

perform a local RPC simulation when practical:

```text
eth_call
```

using the intended:

```text
from
to
data
value
```

If local simulation fails:

```text
NO BROADCAST
```

[v5.2] SIMULATION LAYER 4 — asset-change verification (required before LIVE_NOTIONAL_CAP_USD may be raised above $25):

Simulate the exact transaction with a method that reports asset changes (for example `eth_simulateV1` via viem `simulateCalls` with `traceAssetChanges`, on an RPC that supports it, or a provider simulation API) and assert:

```text
wallet tokenIn  balance decreases by <= amountIn
wallet tokenOut balance increases by >= minAmountOut
no other token / native balance leaves the wallet (beyond gas)
```

If the RPC cannot do this, LIVE stays capped at LIVE_NOTIONAL_CAP_USD. Reason: the calldata comes from a third-party API and is opaque; this is the only pre-broadcast proof that the funds go where the quote says.

---

# 76. FINAL REVALIDATION AFTER SIMULATION

Immediately before signing:

```text
refresh balance
refresh nonce
check gas
check quote age
check deadline
check allowance
check risk
check circuit breaker
```

Simulation must not be considered a permanent authorization.

---

# 77. NONCE MANAGEMENT

Only one transaction execution lane per wallet.

Use:

```text
pending nonce
```

with explicit locking.

State:

```text
confirmedNonce
nextNonce
pendingTransactions
```

A pending transaction must block duplicate cycle execution.

---

# 78. BROADCAST

Only after all checks:

```text
sign
broadcast
```

Persist:

```text
intentId
cycleId
nonce
txHash
timestamp
```

before waiting for confirmation.

---

# 79. NO BLIND RETRY

If a transaction has been broadcast:

```text
DO NOT SEND ANOTHER TRANSACTION
```

until its state is known.

Track:

```text
pending
confirmed
failed
replaced
unknown
```

---

# 80. TRANSACTION STATUS

Monitor:

```text
transaction receipt
```

and optionally Uniswap API status endpoints when applicable.

On confirmation:

```text
parse receipt
```

and continue reconciliation.

---

# 81. ACTUAL FILL

Quote output is NOT actual output.

After confirmation calculate:

```text
actualInput
actualOutput
actualGas
actualExecutionPrice
actualFee
actualSlippage
```

from:

```text
receipt
logs
balance changes
```

---

# 82. BALANCE RECONCILIATION

Before:

```text
USDT_before
ETH_before
```

After:

```text
USDT_after
ETH_after
```

Expected delta:

```text
expectedInput
expectedOutput
```

Compare:

```text
expected
vs
actual
```

If mismatch exceeds policy:

```text
STATE_MISMATCH
```

→ circuit breaker.

---

# 83. GAS ACCOUNTING [v5.2]

```text
tradeAmount   = WETH bought or sold (an ERC-20 transfer, from the receipt / actual fill)
gasAmount     = native ETH spent as gas (gasUsed x effectiveGasPrice, from the receipt)
```

These are different assets (WETH vs native ETH, D2) and are NEVER netted against each other or displayed as one number. Both are recorded per transaction and rolled up per cycle (§84).

---

# 84. PNL ACCOUNTING

Record:

```text
grossPnL
fees
gas
slippage
priceImpact
netPnL
```

For a cycle:

```text
entry
→ exit
→ realized PnL
```

Do not use wallet total change alone as cycle PnL because gas/other wallet activity may distort it.

---

# 85. GRID CYCLE STATE MACHINE

```text
CREATED
 ↓
TRIGGERED
 ↓
QUOTE_PENDING
 ↓
ECONOMICS_PENDING
 ↓
APPROVAL_PENDING
 ↓
SIMULATION_PENDING
 ↓
EXECUTION_PENDING
 ↓
ENTERED
 ↓
WAIT_EXIT
 ↓
EXIT_TRIGGERED
 ↓
EXIT_QUOTE_PENDING
 ↓
EXIT_SIMULATION
 ↓
EXIT_EXECUTION
 ↓
EXITED
 ↓
CLOSED
```

Error branches:

```text
REJECTED
CANCELLED
FAILED
RECOVERY_PENDING
```

---

# 86. CYCLE STATE

Persist:

```text
cycleId
intentId
entryPrice
entryQuantity
entryTxHash
entryGas
entryFee

targetPrice

exitPrice
exitQuantity
exitTxHash
exitGas
exitFee

slippage
priceImpact

grossPnL
netPnL
status
```

---

# 87. DUPLICATE PROTECTION

Unique identifiers:

```text
intentId
strategyId
cycleId
gridId
executionId
nonce
txHash
```

Database constraints must prevent duplicate execution of the same intent.

---

# 88. RESTART RECOVERY

At restart:

```text
load persisted state
↓
read wallet balances
↓
read pending tx
↓
reconcile nonce
↓
reconcile cycles
↓
reconcile inventory
↓
reconcile grid
↓
repair mismatches
↓
resume
```

Never resume directly from stale local memory.

---

# 89. CIRCUIT BREAKER [v5.2]

Trip on: invalid data, RPC failure, Uniswap API failure, unexpected target, bad calldata, simulation-failure spike, revert spike, nonce collision, balance mismatch, duplicate transaction, gas exhaustion, state corruption, abnormal price movement.

Effect by class:

```text
ALWAYS:       block new ENTRIES.
INTEGRITY     (unexpected target, bad calldata, nonce collision, balance mismatch / STATE_MISMATCH,
class:         duplicate tx, state corruption, signer mismatch)
              -> block ALL trading including exits, raise an alert, require an operator reset.
              Do NOT auto-sell.
OPERATIONAL   (RPC/API outage, invalid data, simulation-failure spike, gas)
class:         -> entries blocked; exits still allowed whenever a valid quote + simulation can be
              obtained; PROTECTIVE exits keep retrying with backoff.
Reset:        INTEGRITY class = manual CLI; OPERATIONAL class = timed auto-reset with cooldown.
              State survives restart.
```

The breaker never triggers "SELL EVERYTHING" by itself.

---

# 90. DRAWDOWN CONTROLLER

States:

```text
NORMAL
SOFT_DEFENSIVE
HARD_DEFENSIVE
EMERGENCY
```

Starting values:

```text
5%
12%
18%
```

SOFT:

```text
reduce size
increase edge requirement
reduce grid density
```

HARD:

```text
reduce exposure
reduce buys
increase stable reserve
```

EMERGENCY:

```text
stop normal strategy
```

---

# 91. DAILY LOSS

Starting:

```text
3%
```

If breached:

```text
pause new entries
```

Persist this across restart.

---

# 92. COOLDOWN

After:

```text
N consecutive losing cycles
```

enter:

```text
COOLDOWN
```

Cooldown state must survive restart.

---

# 93. MICRO-CAPITAL ECONOMIC EXAMPLE

Suppose:

```text
capital = $3.92
```

and:

```text
gross edge = 0.30%
```

but:

```text
gas + slippage + price impact + setup amortization
= 0.45%
```

then:

```text
REJECT
```

Even if:

```text
grid trigger = TRUE
```

---

# 94. DUST ORDER PROTECTION

If:

```text
orderSize
```

is too small for practical execution:

```text
REJECT
```

Do not create hundreds of tiny swaps.

---

# 95. MICRO-CAPITAL STRATEGY PRIORITY

At:

```text
$3.92
```

priority:

```text
capital preservation
gas preservation
low transaction count
meaningful edge
state correctness
```

not:

```text
maximum trade frequency
```

---

# 96. WETH/USDT0 INITIAL STATE [v5.2-fix3]

Expected:

```text
USDT0 ≈ 3.92
WETH  ≈ 0
native ETH ≈ 0
```

Behavior:

```text
detect assets
↓
verify USDT contract
↓
calculate gas reserve
↓
MICRO_MODE
↓
wait for signal
↓
quote
↓
economics
↓
risk
↓
execution
```

If no gas:

```text
HOLD
```

If approval needed and auto-approval disabled:

```text
APPROVAL_REQUIRED
```

If quote is uneconomic:

```text
HOLD
```

---

# 97. EXAMPLE VIRTUAL GRID WITH TINY CAPITAL

DO NOT hardcode this exact parameterization.

Concept only:

```text
Grid center
Level -1
Level +1
```

At startup with no WETH:

```text
SELL levels disabled
BUY levels conditional
```

After BUY:

```text
WETH lot created
```

then:

```text
SELL target activated
```

---

# 98. ETH PROFILE

Starting configuration:

```text
ATR spacing multiplier = 0.8
breakout sensitivity = MEDIUM
grid density = MEDIUM_HIGH
execution risk = 1.0
```

All values must remain configurable.

Do not assume they are optimal.

---

# 99. TREND TRAILING [v5.2]

```text
trailPrice = max( trailPrice_prev, highestPriceSinceEntry - TRAIL_ATR_MULT x ATR14(1h) )      never decreases
```

- Trailing activates only after unrealized gain >= requiredTargetBps (so a trail exit cannot lock in a net loss caused by costs). Before activation the position is protected by stopPrice (Part D).
- In BULL_TREND (and BREAKOUT_UP while LONG) the fixed target is replaced by the trailing exit. TRAIL_EXIT triggers when price <= trailPrice, confirmed with a fresh exit quote.
- Trailing state is persisted per cycle and survives restart.

---

# 100. DATA VALIDATION

Reject:

```text
missing candles
duplicate candles
out-of-order candles
future timestamps
stale prices
invalid OHLC
invalid volume
abnormal data gap
API failure
```

Invalid market data:

```text
pause new trading
```

---

# 101. MARKET DATA TIMEFRAMES [v5.2 — reconciled with Part E]

```text
5m    trigger proximity (§111 quote-trigger check)
15m   grid (center, spacing, recenter)
1h    regime (Part C)
```

4h and 1D ("major trend" / "macro context") are DEFERRED to P5+ (Part A) along with the multi-timeframe backtest. v5.1-R1 does not use 1m data: Arbitrum block times and quote latency make 1m execution-context claims from the original v5.1 text unrealistic at micro capital: retriggering. Only CLOSED candles are ever used (no lookahead).

---

# 102. BACKTEST ENGINE

Must simulate:

```text
fees
slippage
gas
price impact
minimum order
partial execution
latency
quote failure
API failure
transaction failure
```

No lookahead.

---

# 103. WALK-FORWARD — DEFERRED [v5.2]

Deferred per Part A. Not implemented in v5.1-R1; §133's production-promotion path is adjusted accordingly (its walk-forward step is SKIPPED, not silently required, until this is built). If/when built: rolling windows, e.g. 12m train / 3m validation / 3m test, no whole-dataset optimization.

---

# 104. STRESS TEST

Mandatory:

```text
sideways
slow bull
strong bull
slow bear
crash
flash crash
V recovery
low volatility
high volatility
liquidity reduction
fee increase
slippage increase
gas increase
RPC outage
API outage
stale quote
approval required
approval failure
insufficient native ETH (gas)
insufficient USDT0
insufficient WETH inventory
reverted transaction
pending transaction
restart during transaction
duplicate event
nonce collision
```

---

# 105. CAPITAL SCALING

Test:

```text
$3.90
$5
$10
$25
$50
$100
$500
$1,000
$5,000
```

Measure:

```text
grid levels
order size
gas reserve
required edge
fees
gas
trade count
rejected trade count
economic rejection rate
```

---

# 106. SUCCESS CRITERIA FOR MICRO MODE

Do NOT define success as:

```text
"must make profit at $3.92"
```

Instead verify:

```text
no impossible orders
no gas depletion
no excessive transaction count
no minimum-order violations
no approval abuse
no duplicate swaps
no stale quote execution
no state corruption
no risk bypass
```

---

# 107. MONITORING [v5.2]

Dashboard must show (read-only, D12). [OD3] The dashboard is deferred; until it exists EVERY item below must be emitted in the structured log / status output (§167) and readable without a browser.

```text
Wallet
  Native ETH (gas only)
  USDT0
  USDC (watchlist)
  WETH
  Other discovered assets (UNKNOWN_TOKEN)

Capital
  Trading capital
  Gas reserve
  Deployable capital
  MICRO_MODE on/off

Market / regime
  Current price (feed mid)
  Regime, regime scores (trendStrength, panicScore, rangeScore)

Grid
  Grid center, spacing, active levels

Position (MICRO: 0 or 1)
  WETH lot size, entry price, stopPrice, targetPrice / trailPrice, holdTime

PnL
  Realized PnL, Unrealized PnL, Net PnL, Drawdown

Costs
  Fees, gas, slippage, price impact (from the last quote / fill)

Execution
  Current quote, quote age, routing type (must read CLASSIC)
  Approval state (both allowances)
  Last transaction, pending transaction, nonce

Risk
  Risk state, circuit breaker state (+ class), MODE

Local runtime (host indicators — mandatory in this edition, L1-L9)
  Process uptime, last start reason (boot / watchdog restart / manual)
  Heartbeat age (ms) and heartbeat file path
  Watchdog state (armed / last restart time / restart count in the last 24h)
  Service autostart state (installed / enabled / last exit code)
  Disk: free % on the DATA_DIR volume, DB size, WAL size
  Clock skew vs RPC server time (ms), last NTP sync
  RPC health: primary up/down, fallback up/down, last failover time
  Last successful backup (timestamp + size) and next scheduled backup
  Egress allowlist violations (must always read 0)
```

"Target ETH ratio" / multi-level inventory fields (original v5.1 text) apply only once out of MICRO_MODE (§42, P5+); the dashboard shows them only then.

---

# 108. EXPLAINABLE REJECTIONS

Every rejected trade must state exactly why.

Examples:

```text
REJECTED:
gas reserve insufficient
```

```text
REJECTED:
wallet has insufficient WETH inventory for SELL
```

```text
REJECTED:
expected net edge = 0.21%
required edge = 0.70%
```

```text
REJECTED:
price impact = 1.42%
max allowed = 0.75%
```

```text
REJECTED:
quote stale
age = 5840 ms
max = 5000 ms          [v5.2 — matches MAX_QUOTE_AGE_MS, §49]
```

```text
REJECTED:
token unsupported
```

---

# 109. API ERROR HANDLING

Handle at minimum:

```text
400
401
404
429
500
503
504
```

429:

```text
exponential backoff
jitter
retry limit
```

Do NOT retry a broadcast transaction blindly.

---

# 110. QUOTEAMOUNTTOOLOW

If Uniswap returns:

```text
QuoteAmountTooLowError
```

treat it as:

```text
NO VALID ROUTE FOR CURRENT REQUEST
```

Do not spam requests with tiny variations.

Possible action:

```text
reduce trading frequency
wait for larger opportunity
```

---

# 111. API RATE LIMITING

Bot must have:

```text
request queue
rate limiter
deduplication
cache for read-only metadata
```

Do not repeatedly call `/quote` every millisecond.

Quote only when:

```text
trigger condition
```

is close enough to matter.

---

# 112. QUOTE REQUEST DEDUPLICATION

Do not concurrently request 20 identical quotes.

Use:

```text
pair
tokenIn
tokenOut
amountIn
regime
gridLevel
```

as part of a short-lived quote key.

---

# 113. PRICE DATA

Strategy market price and execution quote are different concepts.

Strategy uses:

```text
market data
```

Execution uses:

```text
fresh Uniswap quote
```

Do not use a CEX price as though it were the exact executable Uniswap price.

---

# 114. PRICE SOURCE

For grid signals:

```text
primary strategy market feed
```

For actual execution:

```text
Uniswap quote
```

For final PnL:

```text
actual fill
```

[v5.2] Feed-vs-quote guard on every trade: if `|quotedExecPrice - feedMid| / feedMid x 1e4 > MAX_FEED_QUOTE_DEVIATION_BPS` -> REJECT `QUOTE_FEED_DEVIATION` (pool anomaly, stale feed or bad quote). See Part E and the gate matrix in Part D.

---

# 115. SLIPPAGE VS MARKET SIGNAL

Never use:

```text
slippage tolerance
```

as:

```text
grid spacing
```

They are independent.

---

# 116. TRANSACTION SIMULATION POLICY

Order:

```text
quote simulation
↓
swap simulation
↓
optional local RPC simulation
↓
broadcast
```

A failure anywhere:

```text
NO BROADCAST
```

---

# 117. SIGNING POLICY

Only the execution engine can request a signature.

Strategy cannot access:

```text
private key
wallet signer
```

AI research subsystem cannot access:

```text
private key
wallet signer
```

---

# 118. SECRET SECURITY

Never log:

```text
privateKey
seed
mnemonic
API key
Permit2 signature
session credentials
```

Use redaction.

[v5.1-R3 — LOCAL SECRET STORAGE, L3] The `.env` file lives only on the operator's machine. Restrict
it so only the operator account can read it, e.g.:

```text
icacls .env /inheritance:r /grant:r "%USERNAME%":R
```

`.env` is in `.gitignore`, is never inside a synced/roaming folder, is never copied into `DATA_DIR`
backups unencrypted-and-committed, and is never pasted into a cloud secret panel. The dashboard auth
token and the Telegram token follow the same rule (they are secrets too).

---

# 119. PERSISTENCE

Store:

```text
portfolio state
asset state
grid state
cycle state
regime
inventory target
risk state
pending intents
pending transactions
nonce
fills
fees
gas
PnL
last market data timestamp
last quote
```

[v5.1-R3 — WHERE THE STATE LIVES, L2/L9] All of the above lives in ONE local directory, `DATA_DIR`
(default `./data`) on an internal disk:

```text
DATA_DIR/
  state.db          SQLite (WAL), schema per §120 — the memory of the bot
  state.db-wal      write-ahead log (normal while running)
  config.json       effective config snapshot (no secrets)
  logs/             structured JSON logs (rotated)
  heartbeat.json    written every cycle, read by the watchdog
  HALT              presence = kill switch (L12)
```

`DATA_DIR` must NOT be a network share, a mapped drive, or a folder synced by OneDrive/Dropbox/Drive:
a sync client writing concurrently with SQLite can corrupt the database. The directory is the bot's
only memory — losing it without a backup means losing the position history and the duplicate/restart
protection state (L9, §88, §120).

---

# 120. DATABASE INTEGRITY

Use unique constraints for:

```text
intentId
cycleId
executionId
txHash
```

Use transactions around critical state changes.

---

# 121. RESTART DURING APPROVAL

If restart occurs after approval broadcast:

```text
query tx
```

Do not approve again until state is known.

---

# 122. RESTART DURING SWAP

If restart occurs after swap broadcast:

```text
find pending tx
```

and reconcile.

Never execute the same cycle again until original state is resolved.

---

# 123. REPLACED TRANSACTION — NOT APPLICABLE AS WRITTEN [v5.2]

Deferred per Part A: Arbitrum One has a centralized sequencer and no public mempool for third parties to race, so mainnet-style speed-up/replacement logic does not apply as designed.

v5.1-R1 behaviour instead: if a broadcast transaction's state cannot be determined (RPC lost it, timeout with no receipt after a bounded wait), treat it as `UNKNOWN_TX_STATE` -> STOP new trading on that nonce lane, alert the operator, and require a manual check (via the RPC and a block explorer) before resuming. The bot never re-broadcasts a modified version of an in-flight transaction on its own.

---

# 124. PARTIAL FILLS

AMM transaction swaps are atomic at transaction level.

Therefore do NOT incorrectly model them as CEX-style partial fills.

For an on-chain transaction:

```text
success
or
revert
```

unless another explicitly supported mechanism is being used.

This is different from CEX order partial-fill logic.

---

# 125. ATOMICITY

A successful Uniswap AMM swap transaction should be treated as one atomic execution result.

The bot must not create a phantom:

```text
"50% filled"
```

state merely because a quote expected some amount.

---

# 126. ERROR CLASSIFICATION

Separate:

```text
MARKET_ERROR
QUOTE_ERROR
APPROVAL_ERROR
SIMULATION_ERROR
RPC_ERROR
TX_REVERT
NONCE_ERROR
BALANCE_ERROR
RISK_REJECTION
ECONOMIC_REJECTION
STATE_MISMATCH
```

Do not collapse everything into:

```text
trade failed
```

---

# 127. UNISWAP ADAPTER [v5.2 — endpoints not in the current OAS removed]

[v5.1-R3.4 - E1] The adapter is now the LOCAL ADAPTER CONTRACT defined in Part B: QuoterV2 for
quotes, local encoding of `approve` + `exactInputSingle` for transactions. The three API endpoints
of the older text (`/check_approval`, `/quote`, `/swap`) are NOT used and must NOT be called, because
no API key exists. Keep the interface shapes (quote -> validate -> economics -> approval -> encode ->
simulate -> sign), swap only the implementation behind them.

`getSupportedChainInfo()` and `checkTokenPermissions()` (original v5.1 text) map to `GET /supported_chains` and `POST /permissions`, which could not be confirmed in the official Uniswap docs (§7, §18, changelog #2). They are REMOVED from this interface. Tradability is instead decided by §18's rule (registry + a successful CLASSIC quote).

```ts
interface UniswapAdapter {
    getWalletAssets(): Promise<WalletAssetSnapshot>
    getTokenMetadata(address: Address): Promise<TokenMetadata>

    checkApproval(params: ApprovalParams): Promise<ApprovalStatus>       // /check_approval
    buildApproval(params: ApprovalParams): Promise<TransactionRequest | null>

    getQuote(params: QuoteParams): Promise<UniswapQuote>                 // /quote
    buildSwap(params: BuildSwapParams): Promise<SwapBuildResult>         // /swap

    simulateApiSwap(params: SimulateSwapParams): Promise<SimulationResult>   // if the OAS exposes it
    simulateLocal(tx: TransactionRequest): Promise<SimulationResult>         // eth_call / eth_simulateV1

    estimateGas(tx: TransactionRequest): Promise<GasEstimate>
    sendTransaction(tx: TransactionRequest): Promise<TxHash>
    waitForReceipt(txHash: TxHash): Promise<TxReceipt>
    getActualFill(txHash: TxHash): Promise<ActualFill>
    refreshBalances(): Promise<WalletAssetSnapshot>
}
```

If the current OAS exposes an equivalent supported-chains or permissions endpoint under a different name, the agent may wire it in as an ADDITIONAL check (never as a replacement for the §18 rule) and must record the exact OAS path used in `SPEC_CONFLICTS.md`.

---

# 128. EXECUTION ENGINE [v5.2 — reordered: economics BEFORE approval spend]

[v5.1-R3.4 - E1] Step 7 "obtain fresh quote" now means: call QuoterV2 for every configured fee
tier and pick the best by SS61 cost (record pool address + fee + gasEstimate). Steps 11-13
("approval check", "build swap") mean: read the on-chain allowance to SwapRouter02, and encode
exactInputSingle locally from the chosen quote. The ORDER, the gates and the 28 steps are unchanged.

Mandatory flow:

```text
 1  Receive TradeIntent (intentType: ENTRY | TARGET_EXIT | TRAIL_EXIT | PROTECTIVE_EXIT)
 2  Validate intent (schema, token identities, side vs inventory, duplicate intentId)
 3  Lock intent/cycle and acquire the single execution lane
 4  Refresh wallet (native ETH, token balances, nonce)
 5  Validate gas reserve
 6  Validate inventory (BUY: enough USDT0; SELL: enough WETH lot)
 7  Obtain fresh quote (headers per D5; routing must be CLASSIC)
 8  Validate quote (routing, tokens, amounts, price impact, feed<->quote deviation)
 9  PRELIMINARY Economics Gate (includes approval setup cost if approval is missing) and Risk Gate,
    per the gate matrix (Part D)
10  Exit-Readiness Gate (ENTRY only)
11  Approval check (on-chain allowance + /check_approval)
12  If approval missing -> approval policy (§59). If it must be sent: simulate -> sign -> broadcast ->
    wait -> refresh allowance -> GO BACK TO 7 (re-quote). Never continue with the old quote.
13  Build swap (/swap; include permitData + signature only if the quote returned permitData)
14  Validate transaction (allowlisted target, value == 0, data non-empty, deadline, from == signer)
15  Estimate gas; FINAL economics recalculation with real gas
16  API simulation (simulateTransaction if supported by the OAS)
17  Local simulation (eth_call) [+ asset-change simulation, §75 layer 4, when available]
18  Final revalidation (balances, nonce, gas, quote age, allowance, risk, breaker, kill switch)
19  Sign
20  Broadcast
21  Persist tx (txHash, nonce, intentId, cycleId) BEFORE waiting
22  Wait for receipt
23  Parse receipt / logs
24  Refresh balances
25  Compute actual fill, actual gas, actual PnL
26  Reconcile inventory
27  Persist cycle
28  Unlock
```

No shortcut.

---

# 129. PRE-SIGN VS POST-SIGN

Before signing:

```text
all safety validation
```

After signing:

```text
do not mutate transaction
```

After broadcast:

```text
monitor
```

---

# 130. WALLET AS SOURCE OF TRUTH

For current actual balances:

```text
blockchain
```

wins over:

```text
database
dashboard
strategy memory
last quote
```

If local state conflicts with chain:

```text
chain wins
```

then reconcile.

---

# 131. STRATEGY INVENTORY SOURCE

Strategy may read:

```text
PortfolioState
```

but it cannot directly modify:

```text
actual balances
```

It only creates intents.

---

# 132. AI SUBSYSTEM — OUT OF SCOPE [v5.2]

Not implemented in v5.1-R1. Rules kept for the future: an AI may read logs and backtests and propose parameters as a REPORT; it may never enable LIVE, change risk / gas / simulation settings, hold keys, sign or send transactions. Production parameter changes are manual and follow §133.

---

# 133. PRODUCTION PROMOTION [v5.2 — fixed: no longer blocked on a deferred step]

```text
candidate
  -> unit tests
  -> integration tests (fork, Part H)
  -> backtest (§102)
  -> [walk-forward (§103) — SKIPPED while deferred; MANDATORY once implemented]
  -> stress test (§104)
  -> paper (§134 PAPER mode)
  -> manual approval (operator, Part F)
  -> production (LIVE, on the local host per L1)
```

While walk-forward is deferred, a parameter change may reach LIVE only through backtest + stress + a real PAPER run + explicit manual approval — never by skipping straight from backtest to LIVE. Once walk-forward is implemented, it becomes mandatory again and this note is removed.

---

# 134. MODES [v5.2]

```text
MODE = DRY_RUN | PAPER | LIVE      (exactly one)
```

The legacy booleans LIVE_TRADING / DRY_RUN / PAPER are removed (derive them internally if needed).

```text
DRY_RUN (default)
  Real chain reads, real Uniswap quotes, real API + local simulation.
  NEVER signs or broadcasts. No virtual balances.
  Records "would have traded" decisions and rejection reasons.

PAPER
  DRY_RUN + a virtual ledger. Approved intents "fill" virtually at the quote's minimum-safe output with
  modeled gas, so the state machine, exits, PnL and risk gates run through full cycles.
  Never signs or broadcasts.

LIVE
  Signs and broadcasts.
  Requires MODE=LIVE AND LIVE_CONFIRM=I_UNDERSTAND_THIS_USES_REAL_FUNDS AND the §135 checks.
```

The mode is shown on the dashboard and stamped on every log line and DB row.

---

# 135. LIVE MODE CHECK

Before starting live:

```text
[ ] wallet correct
[ ] network correct
[ ] private key loaded
[ ] API key loaded
[ ] router mapping verified
[ ] token registry verified
[ ] gas reserve sufficient
[ ] simulation working
[ ] persistence working
[ ] duplicate protection working
[ ] circuit breaker working
```

If any mandatory safety item fails:

```text
DO NOT START LIVE
```

[v5.2] Additional LIVE preconditions: `verify-allowlist` PASS, both approvals confirmed on chain, >= 48h DRY_RUN soak with no unexplained rejection, fork round trip passed (P3), notional <= LIVE_NOTIONAL_CAP_USD, kill switch tested. Full operator checklist: Part F.

[v5.1-R3 — HOST READINESS (local edition). Every line is mandatory before LIVE, L1-L9]

```text
[ ] bot runs as an auto-start Windows service with restart-on-failure      (L6)
[ ] supervisor/watchdog installed AND tested: kill the bot -> it comes back (L6)
[ ] sleep + hibernate disabled on AC; power plan = High performance        (L7)
[ ] lid-close action = do nothing (laptop)                                 (L7)
[ ] Windows Update active hours configured; reboot behaviour known         (L7)
[ ] the written power-loss procedure is known and printed (OD1: no UPS - accepted risk)  (L7)
[ ] clock NTP-synced; last logged skew <= NTP_MAX_SKEW_MS                  (L8)
[ ] free disk space above MIN_FREE_DISK_PCT; DB/WAL size recorded          (L9)
[ ] daily backup job ran >= 2 times and ONE RESTORE was actually tested    (L9)
[ ] egress firewall test: only the L4 allowlist is reachable, rest blocked  (L4)
[ ] dashboard reachable ONLY via 127.0.0.1; no non-loopback listener       (L5)
[ ] kill switch tested on all three paths (env / HALT file / POST /halt)    (L12)
```

If any line fails: `DO NOT START LIVE`.

---

# 136. TEST: WALLET DISCOVERY

Scenario:

```text
USDT ≈ $3.92
ETH ≈ $0
```

Expected:

```text
USDT detected
ETH detected
ETH classified as gas asset
MICRO_MODE=true
```

---

# 137. TEST: WRONG USDT CONTRACT

Wallet contains:

```text
fake token
symbol = USDT
```

Expected:

```text
NOT automatically accepted
```

---

# 138. TEST: NO ETH GAS

Expected:

```text
GAS_STARVED
NO SWAP
```

---

# 139. TEST: SELL WITHOUT ETH

TradeIntent:

```text
SELL ETH
```

wallet:

```text
ETH = 0
```

Expected:

```text
REJECT
```

---

# 140. TEST: UNECONOMIC QUOTE

Expected:

```text
REJECT
```

No transaction.

---

# 141. TEST: STALE QUOTE

Expected:

```text
REQUOTE
```

No broadcast using old quote.

---

# 142. TEST: API SIMULATION FAILURE

Expected:

```text
NO BROADCAST
```

---

# 143. TEST: LOCAL SIMULATION FAILURE

Expected:

```text
NO BROADCAST
```

---

# 144. TEST: BALANCE CHANGES BETWEEN SIMULATION AND BROADCAST

Expected:

```text
FINAL REVALIDATION
```

If invalid:

```text
NO BROADCAST
```

---

# 145. TEST: TRANSACTION SUCCEEDS

Expected:

```text
receipt confirmed
balances refreshed
actual fill calculated
PnL updated
cycle updated
state persisted
```

---

# 146. TEST: TRANSACTION REVERTS

Expected:

```text
classify TX_REVERT
update cycle
do not blindly retry
evaluate circuit breaker
```

---

# 147. TEST: RESTART DURING PENDING TX

Expected:

```text
detect pending transaction
reconcile nonce
do not duplicate
resume after state known
```

---

# 148. TEST: DUPLICATE INTENT

Two identical:

```text
intentId
```

Expected:

```text
only one execution
```

---

# 149. TEST: APPROVAL REQUIRED

Expected:

```text
check approval
approval cost calculated
approval policy evaluated
approval transaction simulated
```

If micro auto-approval is disabled:

```text
APPROVAL_REQUIRED
NO AUTO BROADCAST
```

---

# 150. TEST: PERMIT2

If quote returns:

```text
permitData
```

test:

```text
signature generated from exact permitData
same quote submitted to /swap
```

Test that stale permit signatures are rejected by application logic.

---

# 151. TEST: ROUTING MISMATCH

Quote:

```text
routing = DUTCH_V3
```

but code tries:

```text
/swap
```

Expected:

```text
BLOCK
```

---

# 152. TEST: ROUTER VERSION MISMATCH

Configured version not currently supported:

```text
FAIL STARTUP
```

No automatic fallback.

---

# 153. TEST: WRONG CHAIN

RPC returns:

```text
chainId != 42161
```

Expected:

```text
FAIL STARTUP
```

---

# 154. TEST: WRONG TRANSACTION TARGET

Transaction target not in verified allowlist.

Expected:

```text
NO SIGN
NO BROADCAST
```

---

# 155. TEST: NATIVE ETH CONFUSION

Test:

```text
native ETH
vs
WETH
```

Expected:

```text
separate asset identities
```

---

# 156. TEST: GAS ACCOUNTING [v5.2]

Swap: WETH -> USDT0 (a SELL).

Expected reporting (separate fields, §83):

```text
tradeAmount   (WETH sold, from the actual fill)
gasAmount     (native ETH gas, from the receipt)
```

Assert the two are never summed or displayed as a single "ETH" figure.

---

# 157. TEST: MICRO-CAPITAL APPROVAL

If:

```text
approval gas cost
```

is an excessive fraction of `$3.92`:

```text
reject/defer according to approval policy
```

Do not blindly approve.

---

# 158. TEST: QUOTE AMOUNT TOO LOW

Expected:

```text
no repeated spam
wait / observe
```

---

# 159. TEST: UNISWAPX DISABLED

If API returns UniswapX route because code accidentally omitted protocol restrictions:

Expected:

```text
route rejected
request policy corrected
```

The bot must not accidentally execute UniswapX in default AMM-only mode.

---

# 160. TEST: UNKNOWN TOKEN

Expected:

```text
wallet shows asset
portfolio records it
strategy does not trade it
```

---

# 161. TEST: TOKEN WITH NO ROUTE

Expected:

```text
DISCOVERED
but
NOT_TRADABLE
```

---

# 162. TEST: BALANCE MISMATCH

Expected:

```text
STATE_MISMATCH
CIRCUIT_BREAKER
```

---

# 163. TEST: API OUTAGE

Expected:

```text
no new live trades
existing transaction monitoring continues through RPC
```

---

# 164. TEST: RPC OUTAGE

Expected:

```text
no new blockchain execution
safe degraded mode
```

---

# 165. TEST: API RATE LIMIT

Expected:

```text
backoff
retry
no request storm
```

---

# 166. DASHBOARD SAFETY INDICATORS

Mandatory prominent indicators. [OD3] Rendered on the dashboard once it exists; until then emitted in the status/log output (§167) - the list itself is unchanged.

```text
LIVE / PAPER / DRY
GAS_READY / GAS_STARVED
RISK_STATE
CIRCUIT_BREAKER
QUOTE_AGE
ROUTING
APPROVAL_STATE
PENDING_TX
MICRO_MODE
```

[v5.1-R3 — mandatory host indicators on the same dashboard, L1-L9]

```text
SERVICE_RUNNING / last exit code     WATCHDOG (armed, restarts 24h)
HEARTBEAT_AGE (s)                    DISK_FREE (%)
CLOCK_SKEW (ms)                      BACKUP (last ok, next due)
RPC_HEALTH (primary / fallback)      LOCAL (always show that MODE runs on the local host)
```

---

# 167. LOG FORMAT

Use structured JSON logs.

Example:

```json
{
  "event": "TRADE_REJECTED",
  "intentId": "...",
  "cycleId": "...",
  "reason": "INSUFFICIENT_ECONOMIC_EDGE",
  "plannedTargetBps": 31,
  "requiredTargetBps": 70,
  "gasUsd": 0.04
}
```

---

# 168. SECURITY LOG REDACTION

Never print:

```text
private key
mnemonic
API key
signed Permit2 payload
sensitive wallet secrets
```

Addresses may be logged only when appropriate.

---

# 169. CONFIGURATION [v5.2 — complete defaults]

All numbers below are STARTING VALUES. They may be tuned only through backtest/paper and a manual change (§133), never automatically in production. Every value must be validated at startup (§170).

```env
# --- core ---
CHAIN_ID=42161
MODE=DRY_RUN
LIVE_CONFIRM=
WALLET_ADDRESS=
PRIVATE_KEY=
RPC_URL_PRIMARY=
RPC_URL_FALLBACK=
UNISWAP_API_KEY=
UNISWAP_ROUTER_VERSION=2.0
ROUTE_MODE=local_v3            # local_v3 = QuoterV2 + SwapRouter02 (E1) | api = dùng Trading API
V3_FEE_TIERS_TO_TRY=100,500,3000
UNISWAPX_ENABLED=false
CROSS_CHAIN_ENABLED=false
KILL_SWITCH=false
USDT0_SYMBOL_ALIASES=USDT,USDT0,USD₮0
INDEXER_ENABLED=false

# --- capital / micro ---
MICRO_MODE_THRESHOLD_USD=25
MIN_VIABLE_CAPITAL_USD=3.00
MIN_ORDER_USD=3.00
MAX_ORDER_PCT_OF_DEPLOYABLE_MICRO=95
MAX_ACTIVE_GRID_LEVELS_MICRO=2
MAX_OPEN_CYCLES_MICRO=1
LIVE_NOTIONAL_CAP_USD=25
MAX_TX_PER_DAY_MICRO=6
MAX_GAS_SPEND_USD_PER_DAY_MICRO=0.50

# --- gas ---
GAS_RESERVE_TX_COUNT=6
GAS_RESERVE_MULTIPLIER=1.5
MAX_GAS_BPS_OF_NOTIONAL=100

# --- approvals ---
AUTO_APPROVE_MICRO=false
APPROVAL_SOURCE=local
APPROVAL_CAP_USD=100
SETUP_AMORTIZATION_TRADES=10
APPROVAL_GAS_UNITS=46000
MAX_APPROVAL_COST_BPS=100

# --- quote / execution ---
MAX_QUOTE_AGE_MS=5000
MAX_REQUOTES_PER_INTENT=2
DEFAULT_SLIPPAGE_BPS=50
MAX_SLIPPAGE_BPS=100
MAX_PRICE_IMPACT_BPS=50
PROTECTIVE_PRICE_IMPACT_MULT=3
PROTECTIVE_FEED_DEVIATION_MULT=3
MAX_FEED_QUOTE_DEVIATION_BPS=100
QUOTE_TRIGGER_PROXIMITY_BPS=15
EXIT_READINESS_WETH_MULT=1.1    # Part D (dòng 5110): Exit-Readiness đòi allowance WETH >= 1.1 x lượng WETH dự kiến thu về
EXIT_RETRY_BACKOFF_MS=500
EXIT_RETRY_BACKOFF_MAX_MS=8000
EXIT_RETRY_JITTER_PCT=25

# --- economics ---
MIN_NET_PROFIT_BPS=30
COST_SAFETY_MULT=1.5
EXIT_COST_MARGIN_BPS=10

# --- grid ---
GRID_ATR_MULT=0.8
MIN_SPACING_BPS=40
MAX_SPACING_BPS=400
RECENTER_ATR_MULT=2.5
MIN_RECENTER_INTERVAL_MIN=60

# --- regime ---
TREND_ENTER_SCORE=70
TREND_EXIT_SCORE=55
RANGE_MIN_SCORE=45
MIN_REGIME_BARS=3
PANIC_ENTER_SCORE=75
PANIC_EXIT_SCORE=50

# --- exits ---
STOP_ATR_MULT=2.5
STOP_MIN_BPS=300
STOP_MAX_BPS=800
MAX_HOLD_HOURS=96
TRAIL_ATR_MULT=2.5

# --- risk ---
DAILY_LOSS_LIMIT_BPS=300
DRAWDOWN_SOFT_BPS=500
DRAWDOWN_HARD_BPS=1200
DRAWDOWN_EMERGENCY_BPS=1800
MAX_CONSECUTIVE_LOSSES=3
COOLDOWN_HOURS=12

# --- market data ---
PRIMARY_FEED=okx
SECONDARY_FEED=kraken
FEED_STALE_MS=15000
FEED_DEVIATION_MAX_BPS=100

# --- capital tiers / adaptivity (v5.1-R3.2, Part J) ---
TIER_AUTO=true
TIER_T1_MAX_USD=25
TIER_T2_MAX_USD=250
TIER_T3_MAX_USD=2500
TIER_UPGRADE_STREAK=12
TIMEFRAMES_T1=4H
TIMEFRAMES_T2=4H,1H
TIMEFRAMES_T3=4H,1H
TIMEFRAMES_T4=4H,1H,1D
ROUTE_COST_DRIFT_ALERT_PCT=50
ROUTE_COST_DRIFT_WINDOW_TRADES=20
# tier-aware risk overrides (Part J.2b) - STARTING VALUES, validate at P5
DAILY_LOSS_LIMIT_BPS_T1=900
MAX_CONSECUTIVE_LOSSES_T1=2
COOLDOWN_HOURS_T1=6
DAILY_LOSS_LIMIT_BPS_T2=300
MAX_CONSECUTIVE_LOSSES_T2=3
COOLDOWN_HOURS_T2=12

# --- local runtime (v5.1-R3, L1-L13) ---
DATA_DIR=./data
LOG_DIR=./data/logs
DASHBOARD_HOST=127.0.0.1          # loopback ONLY; any other value is rejected at startup (L5)
DASHBOARD_PORT=8787
DASHBOARD_AUTH_TOKEN=             # required whenever MODE != DRY_RUN
HALT_FILE=./data/HALT
KILL_SWITCH=false
HEARTBEAT_FILE=./data/heartbeat.json
HEARTBEAT_MAX_AGE_MS=90000
WATCHDOG_ENABLED=true
WATCHDOG_RESTART_LIMIT_24H=10     # beyond this the supervisor stops restarting and alerts (crash loop)
SERVICE_AUTOSTART=true
POWER_POLICY_ENFORCED=true        # startup WARN if sleep/hibernate are still enabled on AC (L7)
NTP_MAX_SKEW_MS=2000
MIN_FREE_DISK_PCT=10
DB_WAL_CHECKPOINT_MIN=15
BACKUP_DIR=./backups
BACKUP_INTERVAL_HOURS=24
BACKUP_KEEP=7
BACKUP_OFFSITE_ENCRYPTED=false    # DECISION OD2: false in every mode - no copy leaves the machine
ALERTS_CHANNEL=none               # none | telegram   (outbound only, L11)
TELEGRAM_BOT_TOKEN=
TELEGRAM_CHAT_ID=
OUTBOUND_ALLOWLIST=rpc,uniswap_api,market_data,telegram
LOCAL_NODE_ENABLED=false          # Anvil fork for TESTS only; never a production data source (L10)
ANVIL_PORT=8545
```

Do not hardcode secrets.

---

# 170. CONFIG VALIDATION

At startup reject:

```text
negative limits
invalid chain ID
invalid addresses
invalid slippage
invalid thresholds
MODE=LIVE with missing signer                 [v5.2 — was "LIVE=true", superseded by §134's MODE enum]
MODE=LIVE with missing API key   [v5.1-R3.5 — SUPERSEDED by E1-E4 (route A: the operator does not create a Uniswap API key): only ROUTE_MODE=api requires a key, per the R3.4 rule below; the LIVE path quotes via QuoterV2 and broadcasts to SwapRouter02 locally]
MODE=LIVE without LIVE_CONFIRM
MICRO auto approval without configured safety policy
```

[v5.2] Also reject at startup: [v5.1-R3.4] Also reject at startup: ROUTE_MODE outside {local_v3, api}; ROUTE_MODE=local_v3 with a
missing allowlist.quoterV2 or routersV3.swapRouter02, or with an empty V3_FEE_TIERS_TO_TRY;
V3_FEE_TIERS_TO_TRY containing anything other than 100/500/3000/10000; ROUTE_MODE=api without
UNISWAP_API_KEY (in any mode other than DRY_RUN).

unknown MODE; MODE=LIVE without LIVE_CONFIRM; UNISWAPX_ENABLED=true or CROSS_CHAIN_ENABLED=true (unsupported in v5.1-R1); UNISWAP_ROUTER_VERSION not present in the allowlist; LIVE_NOTIONAL_CAP_USD above 25 while asset-change simulation is unavailable; MIN_ORDER_USD below MIN_VIABLE_CAPITAL_USD.

[v5.1-R3] Also reject at startup (local-only rules):
DATA_DIR or BACKUP_DIR on a network share / mapped drive / synced folder (OneDrive, Dropbox, Google
Drive); BACKUP_DIR inside DATA_DIR; DASHBOARD_HOST that is not a loopback address (any mode);
DASHBOARD_PORT colliding with ANVIL_PORT while LOCAL_NODE_ENABLED=true; HEARTBEAT_MAX_AGE_MS shorter
than the poll interval (the watchdog would restart a healthy process); MIN_FREE_DISK_PCT <= 0;
BACKUP_KEEP < 2; BACKUP_INTERVAL_HOURS > 168; MODE != DRY_RUN with an empty DASHBOARD_AUTH_TOKEN;
MODE != DRY_RUN with an empty TIMEFRAMES_T<n> set for the current tier; tier bounds not strictly
increasing (T1 < T2 < T3); TIER_UPGRADE_STREAK < 1; a TIMEFRAMES_* entry that is not one of
15m/1H/4H/1D (15m must be rejected outright as it can never clear the gate, Part J.2);
ROUTE_COST_DRIFT_ALERT_PCT outside 10..500; a tier risk override that breaks the USD invariant
below. [v5.1-R3.3 - corrected: the first wording compared BPS across tiers, which contradicts
Part J.2b itself, where T1 deliberately has a HIGHER bps limit than T2. The invariant that actually
matters is the EXPOSURE IN USD, and it must never shrink as capital grows:

```text
exposure(tier) = dailyLossLimitBps(tier) / 10000 x tierCapUsd(tier)
require  exposure(T1) <= exposure(T2) <= exposure(T3..T4)
shipped defaults: 900bps x $25 = $2.25  <=  300bps x $250 = $7.50  <=  300bps x $2500 = $75.00
```

A limit in bps may be larger for a small wallet (fixed costs are divided by a smaller notional);
a limit in USD may never be. Rejecting the bps comparison is what makes the shipped defaults legal
and is enforced by tests/config.test.ts]; MODE=LIVE with no SUCCESSFUL backup recorded within 2 x BACKUP_INTERVAL_HOURS (OD2: with no off-box copy, a stale backup is treated as no backup); ALERTS_CHANNEL=telegram
without TELEGRAM_BOT_TOKEN and TELEGRAM_CHAT_ID; any OUTBOUND_ALLOWLIST entry outside the L4 set.

---

# 171. DEPLOYMENT DATA POLICY [v5.2 / v5.1-R3 local]

[v5.1-R3 — LOCAL-FIRST, L1-L5] No contract address, secret, key or unit of runtime state may be moved
to a hosted service, a cloud secret store, a remote database or a third-party dashboard. The
repository carries code plus `config/allowlist.arbitrum.json` only; everything else stays on the
operator's machine. The runtime's outbound connections are limited to the L4 allowlist (Arbitrum RPC,
Uniswap Trading API, OKX/Kraken market data, optional Telegram); any other destination is a bug —
log it, stop new entries, record it in `SPEC_CONFLICTS.md`.

The coding agent MUST NOT paste contract addresses from old code or from this document into source files. All addresses live in `config/allowlist.arbitrum.json` and are checked by `verify-allowlist` (Part G) against: the Uniswap developer docs "Supported Chains" table, the Uniswap/universal-router deployment records, on-chain bytecode and token calls (decimals, symbol), and the Uniswap token list / Arbiscan for WETH.

---

# 172. SOURCE-OF-TRUTH POLICY [v5.2]

For the Trading API integration, the current OAS (`https://trade-api.gateway.uniswap.org/v1/api.json`) and the current official Uniswap developer docs take precedence over the examples in this document. If the OAS contradicts a field name, enum, header or endpoint used here, the agent follows the OAS and records the deviation in `SPEC_CONFLICTS.md`. Protocol deployment records verify contracts; they do not replace the Trading API's execution configuration.

---

# 173. NO HARDCODED API SCHEMA

Never assume:

```text
old request body
```

still works.

The agent must inspect the current OAS before implementation.

---

# 174. NO HARDCODED ENUMS WITHOUT VALIDATION

Every API enum must be taken from current schema.

Examples:

```text
routing
protocols
routingPreference
safetyMode
```

must be validated against current documentation/OAS.

---

# 175. CURRENT API OBSERVABILITY

Persist:

```text
requestId
```

for Uniswap API requests.

This makes debugging possible.

---

# 176. EXECUTION AUDIT

For every swap:

```text
strategy signal
↓
trade intent
↓
wallet state
↓
quote
↓
economic calculation
↓
risk decision
↓
approval
↓
simulation
↓
transaction
↓
receipt
↓
actual fill
↓
PnL
```

Every stage must be auditable.

---

# 177. BOT PHILOSOPHY

ARG-X is not:

```text
"always trade"
```

It is:

```text
trade only when the market condition,
inventory,
capital,
risk,
execution,
and economics
all agree.
```

---

# 178. CONCEPTUAL MODEL

```text
WALLET
  ↓
ASSET DISCOVERY
  ↓
PORTFOLIO
  ↓
MARKET DATA
  ↓
FEATURES
  ↓
REGIME
  ↓
GRID / TREND / BREAKOUT / DEFENSIVE
  ↓
INVENTORY
  ↓
CAPITAL
  ↓
RISK
  ↓
ECONOMICS
  ↓
UNISWAP QUOTE
  ↓
ROUTING VALIDATION
  ↓
APPROVAL / PERMIT2
  ↓
TRANSACTION BUILD
  ↓
SIMULATION
  ↓
FINAL REVALIDATION
  ↓
SIGN
  ↓
ARBITRUM
  ↓
RECEIPT
  ↓
ACTUAL FILL
  ↓
RECONCILIATION
  ↓
PERSISTENCE
```

---

# 179. ABSOLUTE RULES

```text
1. Never invent token addresses.
2. Never invent router addresses.
3. Never invent API fields.
4. Never use a stale quote.
5. Never modify Uniswap calldata.
6. Never sign before final validation.
7. Never broadcast an unsimulated transaction when simulation is available.
8. Never use a stale Permit2 signature.
9. Never execute /swap for a UniswapX quote.
10. Never execute a chained quote through the single-swap path.
11. Never spend the gas reserve merely to create a trade.
12. Never sell inventory the wallet does not have.
13. Never trust token symbol alone.
14. Never treat discovered assets as automatically tradable.
15. Never retry an already-broadcast transaction blindly.
16. Never allow two execution lanes to race the same nonce.
17. Never bypass the Economics Gate.
18. Never bypass the Risk Engine.
19. Never enable LIVE mode automatically.
20. Never let AI override live safety controls.
21. Never use leverage.
22. Never short.
23. Never borrow.
24. Never force trades in MICRO_MODE.
25. Never claim complete asset discovery without complete indexing coverage.
```

---

# 180. FINAL PREFLIGHT

Before declaring:

```text
ARG-X v5.1 COMPLETE
```

the coding agent MUST:

### Code

```text
[ ] inspect existing source tree
[ ] preserve working components
[ ] implement missing modules
[ ] remove obsolete execution paths
[ ] compile successfully
```

### Uniswap

```text
[ ] current OAS verified
[ ] allowlist verified (verify-allowlist)
[ ] Arbitrum supported
[ ] configured router version verified
[ ] transaction target verified
[ ] quote implemented
[ ] routing branch implemented
[ ] /swap implemented
[ ] /order blocked by default
[ ] chained route blocked by default
[ ] approval implemented
[ ] Permit2 implemented correctly
```

### Wallet

```text
[ ] native ETH balance
[ ] ERC20 balance
[ ] decimals
[ ] token identity
[ ] nonce
[ ] allowance
[ ] actual fill
```

### Safety

```text
[ ] gas reserve
[ ] risk engine
[ ] economics gate
[ ] transaction simulation
[ ] final revalidation
[ ] duplicate protection
[ ] circuit breaker
[ ] restart recovery
```

### Strategy

```text
[ ] adaptive grid
[ ] regime detection
[ ] hysteresis
[ ] trend inventory
[ ] breakout
[ ] panic
[ ] capital scaling
[ ] micro mode
```

### Testing

```text
[ ] unit tests
[ ] integration tests
[ ] wallet tests
[ ] quote tests
[ ] approval tests
[ ] Permit2 tests
[ ] routing tests
[ ] simulation tests
[ ] transaction tests
[ ] reconciliation tests
[ ] restart tests
[ ] duplicate tests
[ ] micro-capital tests
[ ] stress tests
```

[v5.2] Every PASS in the preflight report must state its EVIDENCE type: `fork` | `fixture` | `live-quote` | `dry-run` | `live`. A claim without evidence counts as FAIL.

---

# 181. PREFLIGHT REPORT

The coding agent MUST create:

```text
V5_1_PREFLIGHT_REPORT.md
```

Format:

```text
ARG-X v5.1 PREFLIGHT REPORT

Build:
PASS / FAIL

Typecheck:
PASS / FAIL

Unit Tests:
PASS / FAIL

Integration:
PASS / FAIL

Arbitrum:
PASS / FAIL

Wallet Discovery:
PASS / FAIL

USDT Verification:
PASS / FAIL

Uniswap API:
PASS / FAIL

Router Version:
PASS / FAIL

Quote:
PASS / FAIL

Approval:
PASS / FAIL

Permit2:
PASS / FAIL

Simulation:
PASS / FAIL

Risk:
PASS / FAIL

Economics:
PASS / FAIL

Nonce:
PASS / FAIL

Duplicate Protection:
PASS / FAIL

Reconciliation:
PASS / FAIL

Restart Recovery:
PASS / FAIL

Micro Capital:
PASS / FAIL

Live Safety:
PASS / FAIL
```

Any FAIL in:

```text
wallet
chain
router
approval
simulation
nonce
duplicate protection
gas
risk
reconciliation
```

means:

```text
NOT READY
```

---

# 182. FINAL LOCAL DEPLOYMENT STATE [v5.1-R3]

For the first real run — on the operator's own PC, no hosted component anywhere (L1):

```env
CHAIN_ID=42161
MODE=DRY_RUN
UNISWAPX_ENABLED=false
CROSS_CHAIN_ENABLED=false
AUTO_APPROVE_MICRO=false
KILL_SWITCH=false
DATA_DIR=./data
DASHBOARD_HOST=127.0.0.1
WATCHDOG_ENABLED=true
BACKUP_INTERVAL_HOURS=24
```

Host state expected alongside the config (L6-L9): the bot installed as an auto-start Windows service
with restart-on-failure, the supervisor/watchdog armed, sleep/hibernate disabled on AC, the clock
NTP-synced, and the daily backup job already having produced at least one restorable copy.

The first stage must be:

```text
DRY_RUN
-> verify balances
-> verify asset discovery
-> verify quotes
-> verify economics
-> verify simulations
-> verify transaction construction (on a fork)
-> verify reconciliation
```

Only after this passes, and after BOTH Part F (operator checklist) and the host-readiness list in
§135 are complete, may LIVE be enabled manually by the operator — on this machine.

---

# 183. FINAL SYSTEM BEHAVIOR FOR THE INITIAL WALLET [v5.2]

Initial expected state: a few dollars of USDT0 and native ETH ≈ 0.

```text
 1  Connect to Arbitrum; verify chainId == 42161; verify signer == WALLET_ADDRESS.
 2  Read native ETH and Tier-1 balances; verify USDT0 and WETH by address, bytecode, decimals.
 3  Compute the gas reserve. If native ETH < reserve -> GAS_STARVED: monitor and paper-trade only, log
    "operator must fund gas". Do NOT try to swap USDT0 for gas.
 4  (After the operator funds gas) MICRO_MODE = deployable capital < MICRO_MODE_THRESHOLD_USD.
 5  Check both approvals (USDT0 -> PERMIT2, WETH -> PERMIT2). If missing and AUTO_APPROVE_MICRO=false ->
    APPROVAL_REQUIRED; no entry.
 6  WETH inventory ≈ 0 -> SELL intents disabled.
 7  Monitor the market. On an ENTRY trigger run the §128 pipeline (quote -> economics -> exit-readiness ->
    approval check -> build -> simulate -> revalidate -> sign) and execute only if ALL gates pass.
 8  After a BUY: refresh the wallet, compute the ACTUAL WETH received, create the WETH lot, set stopPrice,
    targetPrice (or trailing) and the time stop.
 9  Exits (Part D): TARGET_EXIT / TRAIL_EXIT / PROTECTIVE_EXIT, each with a fresh quote and simulation.
10  After an exit: refresh the wallet, compute the ACTUAL USDT0 received, close the cycle, compute net PnL
    including gas, persist state.
```

---

# 184. FINAL RULE

The system must prefer:

```text
correct HOLD
```

over:

```text
incorrect TRADE
```

and prefer:

```text
safe rejection
```

over:

```text
unsafe execution
```

The bot is complete only when it can correctly say:

```text
BUY
```

when all required conditions pass,

and correctly say:

```text
NO TRADE
```

when they do not.

---

# PART C — REGIME & GRID FORMULAS [v5.2]

Starting values. Tune only through backtest/paper and a manual change (§133).

```text
Definitions (CLOSED candles only, no lookahead):
  ATR14(tf) = Wilder ATR(14);   atrPct(tf) = ATR14 / close
  1h series: EMA25, EMA50, EMA100, EMA200, ADX14, volRatio = volume / SMA(volume, 20),
             donHi / donLo = max high / min low of the previous 48 closed bars
  ret1h = close / close[-1] - 1
  medAtrPct30d = median of atrPct(1h) over the last 30 days

trendStrength (0..100) =
    40 x clamp01( (ADX14 - 18) / 14 )
  + 30 x clamp01( |EMA25 - EMA100| / (2 x ATR14) )
  + 30 x clamp01( |EMA50[t] - EMA50[t-12]| / (0.5 x ATR14) )

direction = UP   if EMA25 > EMA100 and EMA50[t] > EMA50[t-12]
            DOWN if both are reversed
            NONE otherwise

breakoutUp   = close > donHi + 0.5 x ATR14  AND  volRatio >= 1.5
breakoutDown = close < donLo - 0.5 x ATR14  AND  volRatio >= 1.5

panicScore (0..100) =
    40 x clamp01( max(0, -ret1h) / (3 x atrPct) )
  + 30 x clamp01( (volRatio - 1) / 2 )
  + 30 x clamp01( (atrPct / medAtrPct30d - 1) / 1.5 )
```

Regime decision (priority PANIC > BREAKOUT > BULL/BEAR > RANGE > TRANSITION):

```text
PANIC        enter: panicScore >= PANIC_ENTER_SCORE (1 bar)
             exit : panicScore <  PANIC_EXIT_SCORE for 6 consecutive bars
BULL / BEAR  enter: trendStrength >= TREND_ENTER_SCORE with direction UP / DOWN for MIN_REGIME_BARS bars
             leave: trendStrength <  TREND_EXIT_SCORE for MIN_REGIME_BARS bars
RANGE        trendStrength < TREND_EXIT_SCORE, no breakout, no panic
TRANSITION   everything else; any entry then needs requiredTargetBps x 1.5
```

Entry permission (long-only, MICRO):

```text
RANGE                                  allowed
BULL_TREND                             allowed (pullback entries; exit mode = TRAIL)
TRANSITION                             allowed with x1.5 edge requirement
BEAR_TREND / BREAKOUT_DOWN / PANIC     NO new entries
BREAKOUT_UP                            NO new entries (no chasing); if already LONG, exit mode -> TRAIL
```

Grid (15m):

```text
center    = median of the last 96 closed 15m closes
spacing   = clamp( GRID_ATR_MULT x atrPct(15m), MIN_SPACING_BPS, MAX_SPACING_BPS )     (log-return)
buyLevel  = center x exp(-spacing)
ENTRY trigger = live price <= buyLevel AND regime permits AND price within QUOTE_TRIGGER_PROXIMITY_BPS
                (quote only when close to the trigger, §111)
targetSpacingBps = max(spacing, requiredTargetBps)                                      (§61)
targetPrice      = entryExecPrice x exp(targetSpacing)
Recenter when |price - center| > RECENTER_ATR_MULT x ATR14(15m) or the regime changed, at most once per
MIN_RECENTER_INTERVAL_MIN. Never per tick.
Extra grid levels for capital >= MICRO_MODE_THRESHOLD_USD follow §42 (P5+ only).
```

---

# PART D — MICRO STRATEGY: STATES, GATES, EXITS [v5.2]

Position state (MICRO): `FLAT -> ENTRY_PENDING -> LONG -> EXIT_PENDING -> FLAT`, plus `FAILED` / `RECOVERY_PENDING`. It maps onto the §85 / §86 cycle states.

## Exit-Readiness Gate (before EVERY BUY — never open a position that cannot be closed)

```text
1. allowance(wallet -> PERMIT2) on chain: USDT0 >= order size AND WETH >= 1.1 x expected WETH out
2. native ETH >= gasReserve AFTER paying the entry gas
3. a fresh WETH -> USDT0 quote for the expected quantity returns routing CLASSIC and
   priceImpact <= MAX_PRICE_IMPACT_BPS
4. daily tx count and daily gas budget (MAX_TX_PER_DAY_MICRO, MAX_GAS_SPEND_USD_PER_DAY_MICRO) not exhausted
5. kill switch off, no pending tx, circuit breaker clear
```

## Exit types

```text
TARGET_EXIT      price >= targetPrice AND the fresh exit quote gives expectedNetPnlBps >= MIN_NET_PROFIT_BPS
                 (otherwise keep waiting; do not sell at a net loss just because the level was touched)
TRAIL_EXIT       (BULL / BREAKOUT_UP while LONG) price <= trailPrice (§99)
PROTECTIVE_EXIT any of:
                   price <= stopPrice
                   holdTime >= MAX_HOLD_HOURS
                   regime becomes PANIC / BEAR_TREND / BREAKOUT_DOWN while LONG (debounced: 1 closed bar)

stopPrice = entryExecPrice x ( 1 - clamp( STOP_ATR_MULT x atrPct(1h) x 1e4, STOP_MIN_BPS, STOP_MAX_BPS ) / 1e4 )
```

## Gate matrix (R = required, - = not applied)

| Gate group | ENTRY | TARGET | TRAIL | PROTECTIVE |
|---|---|---|---|---|
| Integrity: chain, signer, allowlisted target, token identity, routing == CLASSIC, value == 0, simulation success, nonce / duplicate, quote age, fresh balances | R | R | R | R |
| Gas reserve | R | R | R | R |
| Price impact <= MAX_PRICE_IMPACT_BPS | R | R | R | x PROTECTIVE_PRICE_IMPACT_MULT |
| Feed vs quote deviation | R | R | R | cap x3; if exceeded: retry with backoff + alert, never silently give up |
| Economics (requiredTargetBps / expectedNetPnl) | R | R (net >= MIN_NET_PROFIT_BPS) | - | - |
| Regime permission, drawdown, daily loss, cooldown, consecutive losses | R | - | - | - |
| Exit-Readiness Gate | R | - | - | - |
| Circuit breaker | R | INTEGRITY class blocks; OPERATIONAL class allows with valid quote + simulation | same | same |

Rationale: risk-REDUCING exits must never be blocked by rules whose purpose is to limit NEW risk. Otherwise a losing position can become unsellable.

## Micro-capital reality (informational — do not hardcode)

At a few dollars of capital the round-trip cost (2 x pool fee/impact + 2 x gas + setup) usually exceeds the ATR-based grid spacing. `requiredTargetBps` then sets the target and the bot trades rarely. "No trade" is a correct output. The success criteria are §106, not profit.

---

# PART E — MARKET DATA [v5.2]

```text
Primary feed   : ccxt `okx` spot ETH/USDT OHLCV + ticker (public endpoints, no API key)
Secondary feed : ccxt `kraken` ETH/USDT (cross-check only)
Timeframes     : 5m (trigger proximity), 15m (grid), 1h (regime). 4h / 1D only from P5.
History        : keep >= 400 closed bars per timeframe (EMA200 warm-up). Closed candles only.
```

Validation (adds to §100):

```text
last closed candle age <= 3 x interval
primary vs secondary close deviation <= FEED_DEVIATION_MAX_BPS, else DATA_INVALID
live price = primary ticker, staleness <= FEED_STALE_MS
DATA_INVALID -> no new ENTRIES (exits stay allowed, they rely on Uniswap quotes)
```

Feed-vs-quote guard (all trades): see §114. Local-network note [v5.1-R3 — replaces the old "pick a
server region" rule]: there is no region to choose — the feeds and the RPC are reached over the
operator's own connection (L10). If a feed answers 403/451, or the RPC host is unreachable from this
network/ISP, switch to the configured fallback, record it in `SPEC_CONFLICTS.md`, and for a persistent
block change the feed/DNS/ISP. The bot never falls back to trading on stale data (§100, §114).

---

# PART F — LOCAL OPERATION & OPERATOR SETUP [v5.1-R3 — no cloud]

[v5.1-R3] The old Part F told the operator to rent an always-on host, a persistent disk, a managed
Postgres or a VPS for LIVE. That is REMOVED. The host is the operator's own PC (L1); this Part
describes how to make that PC a safe host, what must be true before LIVE, and what to do when the
machine, the power or the connection fails.

## F.1 Operator (human) checklist before P6 / P7

```text
[ ] Create a NEW dedicated wallet for the bot. Never reuse a main wallet. Fund it only with bot capital.
[ ] Private key only in the local .env on this machine (L3); restrict the file ACL; never in Git,
    never in the frontend bundle, never in a cloud secret panel.
[ ] Create a Uniswap Trading API key (Uniswap Developer Platform). It goes in the local .env only.
[ ] Get an Arbitrum RPC URL + one fallback (see F.9 for what is acceptable).
[ ] Fund the wallet: test USDT0 + about $1-2 of native ETH for gas.
[ ] Create and verify DATA_DIR on an INTERNAL disk (never a synced/networked folder, L2/L9).
[ ] Install the bot as an auto-start service with restart-on-failure (F.4) and the watchdog (F.5).
[ ] Apply the power settings (F.6) and check the clock (F.7).
[ ] Configure the daily backup job and TEST ONE RESTORE (F.8).
[ ] Run verify-allowlist -> PASS.
[ ] Run 48h DRY_RUN on this machine. Review the rejection log: every rejection must be explained (§108).
[ ] Run `cli approve --token USDT0 --dry-run`, then for real; same for `--token WETH`.
[ ] Confirm the fork round trip (P3) passed on the current code version.
[ ] Test the kill switch on all three paths (env / HALT file / POST /halt) (L12).
[ ] Complete the host-readiness list in §135. Any FAIL -> do not start LIVE.
[ ] Set MODE=LIVE and LIVE_CONFIRM=I_UNDERSTAND_THIS_USES_REAL_FUNDS. First trade at minimum size;
    watch reconciliation.
```

## F.2 Host requirements

```text
OS            Windows 10/11 x64, 64-bit, on AC power (a laptop is acceptable only with F.6 applied)
Node.js       22 LTS installed system-wide (same major version as the dev machine)
RAM           >= 4 GB free for the bot process; the bot itself is small (SDK40 MB RSS typical)
Disk          internal SSD/HDD with >= 5 GB free above MIN_FREE_DISK_PCT after DATA_DIR growth
              (DATA_DIR is small: candles + trades + logs; the growth risk is logs, so rotate them)
Network       a stable connection; the bot uses the internet continuously (L10) but sends few requests
Extra         OD1: NO UPS is used. A power cut with an open position is an accepted risk; the
              written F.12 recovery procedure is the only mitigation. Keep the $25 cap in mind.
```

## F.3 First install (on this machine)

```text
1  git clone <repo> ; cd <repo>
2  npm ci
3  copy .env.example .env   and fill it (§169 + the local runtime group)
4  npm run check            (typecheck + lint + tests)  -> must pass before anything else
5  npm run verify-allowlist -> must PASS
6  npm run start            with MODE=DRY_RUN, watch logs for the startup self-check (Part I §I.4)
7  open http://127.0.0.1:8787 with the dashboard token -> every §166 indicator must render
8  only then install it as a service (F.4) and arm the watchdog (F.5)
```

Never run two instances against the same wallet (one process = one wallet = one execution lane).

## F.4 Running it as a Windows service

The bot must survive a logout, a crash and a reboot. Two supported ways:

```text
Option A (recommended): NSSM wraps node.exe as a real Windows service.
  nssm install ARG-X "C:/Program Files/nodejs/node.exe" "index.js"
  nssm set ARG-X AppDirectory  <repo path>
  nssm set ARG-X AppEnvironmentExtra MODE=DRY_RUN
  nssm set ARG-X Start SERVICE_AUTO_START
  nssm set ARG-X AppExit Default Restart
  nssm set ARG-X AppRestartDelay 10000
  nssm set ARG-X AppStdout <repo path>/data/logs/service.out.log
  nssm set ARG-X AppStderr <repo path>/data/logs/service.err.log
  nssm start ARG-X

Option B: Task Scheduler with trigger "At startup" + "Restart every 1 minute, up to N times".
  schtasks /Create /TN ARG-X /SC ONSTART /RU SYSTEM /TR "node <repo>/index.js"
  -> restart-on-failure and the restart limit are NOT exposed by the schtasks CLI; set them in
     Task Scheduler (Task Properties -> Settings) or import a task XML. If that is a problem,
     use Option A.
```

Notes that matter in practice:

```text
- The service account needs read access to the repo and write access to DATA_DIR, LOG_DIR, BACKUP_DIR.
- The .env is read by the service account too: grant it explicitly (icacls) - do not make the file world-readable.
- Uninstalling: nssm stop ARG-X ; nssm remove ARG-X confirm
- After ANY .env change: restart the service. The running process never re-reads secrets.
- Windows Update reboots the machine: the service must be AUTO_START so the bot comes back without a login.
```

## F.5 Supervisor / watchdog and heartbeat

```text
Contract (Part I §I.5): the bot writes HEARTBEAT_FILE every cycle with {ts, mode, cycleId, state}.
The supervisor is a SEPARATE process (it must not die with the bot) and:
  - reads the heartbeat every SUPERVISOR_TICK (<= HEARTBEAT_MAX_AGE_MS / 3)
  - if the age exceeds HEARTBEAT_MAX_AGE_MS: restart the service, log WATCHDOG_RESTART, alert (L11)
  - if it restarted more than WATCHDOG_RESTART_LIMIT_24H times in 24h: STOP restarting,
    log CRASH_LOOP, alert, and leave the bot down (a crash loop is a bug, not weather)
  - never restarts the bot while MODE=LIVE is being deliberately changed by the operator
    (operator sets a maintenance flag file first)
```

Restart is not the same as recovery: after any restart the bot runs the §88 / Part I §I.8 recovery
path (find pending tx, reconcile, PROTECTIVE exits first) BEFORE it may trade again.

## F.6 Power, sleep and system updates (L7)

```text
powercfg /change standby-timeout-ac 0        # never sleep on AC
powercfg /change hibernate-timeout-ac 0      # never hibernate on AC
powercfg /hibernate off                      # remove hibernate entirely (also kills fast startup surprises)
powercfg /setactive SCHEME_MIN               # High performance
powercfg /setacvalueindex SCHEME_CURRENT SUB_BUTTONS LIDACTION 0   # lid close = do nothing
powercfg /setactive SCHEME_CURRENT
powercfg /change monitor-timeout-ac 15       # screen may sleep; the machine may not
```

- Do NOT rely on the screen being off, but DO verify with `powercfg /requests` that nothing (including
  the bot's own HTTP keep-alives) is silently keeping the machine awake "for the wrong reason".
- Windows Update: set Active Hours; decide the reboot policy. A reboot is survivable (F.4 auto-start +
  Part I recovery), but it must be a decision, not a surprise mid-position.
- Laptop on battery: STOP the argument, not the bot. If the lid must close, set lid-close = do nothing
  AND disable sleep on battery too, OR accept that a bare laptop is not a LIVE host.
- UPS - DECISION OD1: **not used.** Recorded here so it is never discovered by surprise: the bot
  cannot close a position it cannot reach, so a power cut during an open position means the
  position sits unmanaged until the machine comes back (then Part I recovery + a PROTECTIVE exit).
  That is the accepted risk, bounded by the $25 notional cap. F.12 is the whole mitigation.

## F.7 Clock discipline (L8)

```text
w32tm /query /status          # check the source + last sync
w32tm /resync                 # force a resync
```

The bot logs the clock skew against the RPC server time at startup and periodically; if skew exceeds
`NTP_MAX_SKEW_MS` it logs a WARN (and, in LIVE, refuses to send signed transactions until it is back
inside the bound - a skewed clock produces rejected/duplicate-signature-looking errors that are easy
to misdiagnose, §77).

## F.8 Data, backup and restore (L9)

```text
What must be backed up: DATA_DIR as a whole (state.db, config.json, logs index, allowlist copy).
Truth: state.db is the bot's memory. Losing it loses cycle/duplicate/restart-protection state (§88).
Never: copy a live .db file with a file copy while the bot is writing (WAL = the copy can be torn).
Correct local snapshot (SQLite-native, safe while running):
  sqlite3 data/state.db ".backup 'backups/state-YYYYMMDD-HHmm.db'"
  or, inside the app: VACUUM INTO 'backups/state-YYYYMMDD-HHmm.db'
Rotation: keep BACKUP_KEEP copies (default 7); verify size > 0 and PRAGMA integrity_check on each.
Schedule: BACKUP_INTERVAL_HOURS=24, run by Task Scheduler (a job that does not need the bot to be up).
Off-box - DECISION OD2: NO copy leaves the machine, in any mode. BACKUP_OFFSITE_ENCRYPTED=false is
  the permanent setting. Accepted consequence: if the internal disk dies, the bot's memory is gone.
  What that buys us instead: the on-box rules below are mandatory, not "recommended".
RESTORE (test it once, for real):
  1 stop the service  2 copy the newest good backup over DATA_DIR/state.db  3 start the service
  4 confirm the startup self-check reports RECONCILED and the dashboard shows the expected position
Any restore is followed by a full reconcile against chain (wallet is the source of truth, §130).
```

## F.9 Network boundary (L4 / L5)

```text
Outbound (allowed, complete list): Arbitrum RPC primary + fallback, Uniswap Trading API,
OKX + Kraken public market data, optional Telegram Bot API.
Inbound: nothing. The dashboard binds 127.0.0.1. No port forwarding, no tunnel, no reverse proxy.

How the allowlist is enforced (be honest about Windows): Windows ships with outbound ALLOWED by
default, so the real enforcement is in code - the bot uses ONE HTTP client factory whose host set is
the allowlist; a request to any other host throws and increments the EGRESS_VIOLATION counter shown
in §107 (which must always read 0). An operator who also wants OS-level filtering can add a
per-binary outbound block rule for node.exe and then allow the four destinations explicitly; that is
optional and must be re-applied after a Node.js upgrade.

RPC choice: a public/free Arbitrum RPC (or a free-tier key from a provider) is acceptable for this
bot's request rate; keep a SECOND provider configured as fallback, and treat a provider outage as a
DATA/RPC event (no new entries), never as a reason to guess. A local Arbitrum full node is NOT part
of this architecture (L10). If a feed/RPC is blocked from this network (403/451), see Part E.
```

## F.10 Kill switch and alerts (L11 / L12)

```text
Kill switch - three independent paths, all checked at pipeline step 18:
  1  KILL_SWITCH=true in .env        (takes effect on next cycle; restart clears it)
  2  the HALT file existing in DATA_DIR   (immediate, no restart, no config edit needed)
  3  an authenticated POST /halt on 127.0.0.1 with DASHBOARD_AUTH_TOKEN
  Stopping the Windows service is also a kill switch (and the bluntest one).
Effect: blocks ENTRIES. PROTECTIVE exits remain allowed unless an INTEGRITY-class breaker is active
(§89, Part D). Releasing the switch is explicit: remove the HALT file / set KILL_SWITCH=false and
restart - the bot never un-halts itself.

Alerts (outbound only, optional): BREAKER_TRIPPED, LIVE trade executed, GAS_STARVED, PROTECTIVE_EXIT,
RECOVERY_PENDING, APPROVAL_REQUIRED, WATCHDOG_RESTART, CRASH_LOOP, HEARTBEAT_LOST, BACKUP_FAILED,
DISK_LOW, CLOCK_SKEW, EGRESS_VIOLATION. No inbound webhook, no alerting SaaS (L11).
```

## F.11 Upgrades and rollback (L13)

```text
1  stop the service (or use the HALT file if a position is open and you want it managed)
2  if a position is open: let the bot close/reconcile FIRST, or accept that the position is unmanaged
   during the upgrade - the operator decides, the document just refuses to pretend this is free
3  git pull ; npm ci ; npm run check ; npm run verify-allowlist
4  back up DATA_DIR before the first start on a new version
5  start, watch the startup self-check + first cycles
6  rollback = git checkout <previous tag> ; npm ci ; restore the pre-upgrade backup if the schema changed
No CI/CD, no remote deploy, no unattended upgrade. Router/API changes from Uniswap remain manual,
reviewed changes (Part G step 6).
```

## F.12 Incident playbook (local edition)

```text
Power cut / machine shut down with a position open
  -> on boot the service starts (AUTO_START); the bot runs recovery FIRST (Part I §I.8): read wallet,
     find the pending/unknown tx, reconcile, then evaluate a PROTECTIVE exit against a fresh quote.
  -> if the position is underwater, the exit still runs: protecting capital beats the economics gate
     (Part D). If gas is missing: GAS_STARVED -> alert, held, operator funds gas, bot resumes.
Internet down
  -> no new entries (RPC/feed stale). Open position stays; on reconnect, reconcile then manage exits.
  -> if the outage outlives the operator's tolerance, the answer is a UPS/4G backup or accepting risk,
     not a cloud failover (L1).
Disk almost full (below MIN_FREE_DISK_PCT)
  -> the bot stops new ENTRIES, logs DISK_LOW, alerts; it does NOT stop exits (never trap a position).
SQLite corrupted / restore needed
  -> stop the service, restore per F.8, start, reconcile, verify the dashboard, then resume trading.
Clock skew alarm
  -> w32tm /resync; if it persists, fix the NTP source. In LIVE the bot will not sign until inside bound.
Crash loop (CRASH_LOOP alert)
  -> the supervisor has stopped restarting on purpose. Read logs, fix the cause, start manually with
     MODE=DRY_RUN first. Never "just restart it" repeatedly against the same bug.
Suspected key compromise
  -> stop the service, move funds out with a clean wallet, treat the API key as burned, rotate both.
```

## F.13 The accepted cost of local hosting (stated, not hidden)

Cloud hosting removed one class of failure (home power/network) and added several that are worse for
this project: renting infrastructure, giving a third party custody of a hot key, a public attack
surface, and a free tier that sleeps or wipes state. The local edition removes those and accepts
exactly one new risk: **while the machine is off, asleep, updating or offline, an open position is
unmanaged.** R3 makes that window as small as the operator's discipline allows (L6-L9, §135 host
readiness, $25 notional cap D11, PROTECTIVE exit on restart, heartbeat-loss alerting). It does not
make it zero. This is a deliberate trade, recorded here so it is never discovered later by surprise.

# PART G — ALLOWLIST FILE & VERIFY SCRIPT [v5.2]

`config/allowlist.arbitrum.json` (committed; read-only at runtime):

```json
{
  "chainId": 42161,
  "routers": { "2.0": "0xa51afafe0263b40edaef0df8781ea9aa03e381a3" },
  "permit2": "0x000000000022D473030F116dDEE9F6B43aC78BA3",
  "tokens": {
    "USDT0": { "address": "0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9", "decimals": 6,  "tradable": true },
    "WETH":  { "address": "0x82aF49447D8a07e3bd95BD0d56f35241523fBab1", "decimals": 18, "tradable": true },
    "USDC":  { "address": "0xaf88d065e77c8cC2239327C5EDb3A432268e5831", "decimals": 6,  "tradable": false }
  }
}
```

Provenance: the router 2.0 address for chain 42161 comes from the Uniswap developer docs "Supported Chains" table; Permit2 is the canonical cross-chain deployment; token addresses are the canonical Arbitrum deployments. The script below MUST confirm all of them — this file is data to be verified, not truth.

```text
verify-allowlist
 1. eth_chainId == 42161
 2. eth_getCode non-empty for router, permit2 and every token
 3. decimals() matches; symbol() / name() are logged
 4. WETH: symbol() == "WETH" and decimals == 18
 5. BUILD-TIME only (network allowed): compare the router with the Uniswap docs Supported Chains table and the
    Uniswap/universal-router deployment records; fail with a diff on mismatch
 6. WARN (do not fail) if a newer Universal Router version exists. Upgrading is a manual, reviewed change:
    new header value + new allowlist entry + fork test.
Runs at build, from the local shell, and in a lightweight form (steps 1-4) at every startup. Step 5
needs the network and is a manual, operator-run check on this machine (L13): there is no CI service.
```

---

# PART H — TEST INFRASTRUCTURE & ENGINEERING RULES [v5.2]

## Fork testing (no real money)

```text
anvil --fork-url $ARBITRUM_RPC --chain-id 42161          (Foundry)
- fund the test wallet with anvil_setBalance (ETH)
- get USDT0 by impersonating a large holder (anvil_impersonateAccount) and transferring
- point the bot's RPC at Anvil; keep the REAL Uniswap API. Quotes/calldata are built for live state, so fork a
  recent block and re-fork if simulation fails from state drift.
- no automated test may broadcast to mainnet; live-API contract tests run only when UNISWAP_API_KEY is set and never sign
- recorded API fixtures live in tests/fixtures and are refreshed manually
```

## Additional REQUIRED tests (on top of §136-165)

```text
T-A  PROTECTIVE_EXIT executes even when the quote is "uneconomic" (economics gate not applied)
T-B  ENTRY blocked when WETH -> PERMIT2 allowance is missing (Exit-Readiness Gate)
T-C  any tx with value != 0 is rejected
T-D  routing != CLASSIC (including an unknown enum value) is rejected
T-E  after an approval, the old quote is never used (forced re-quote)
T-F  feed-vs-quote deviation above the cap is rejected
T-G  corrupted or truncated token address in the allowlist -> startup FAIL
T-H  dashboard/API has no write endpoints except an authenticated HALT
T-I  MODE=LIVE without LIVE_CONFIRM -> startup FAIL
T-J  USDT0 symbol alias accepted; wrong address with symbol "USDT" rejected
T-K  native ETH ≈ 0 at startup -> GAS_STARVED, no swap attempt, no attempt to swap for gas
T-L  economics unit test: a known quote recomputed by hand shows no cost counted twice (§62)
T-M  integrity-class breaker blocks exits; operational-class breaker still allows a protective exit
```

## Engineering rules for the agent

```text
- token amounts are bigint; number is used only for analytics and converted at the boundary; bps are integers
- all timestamps are UTC epoch ms from an injectable clock
- every external response is validated with zod; missing required fields -> QUOTE_ERROR (never guess a default)
- no `any`; no non-null assertions on API data
- strategy code is pure: it must not import chain / uniswap / signer modules (enforce with a lint rule or test)
- critical DB writes are transactional and idempotent
- every reject path returns a machine-readable reason code plus a human sentence (§108)
- the agent never invents endpoints, headers, fields or enum values: if it is not in the current OAS/docs, stop and log SPEC_CONFLICTS.md
```

---

# PART I — LOCAL RUNTIME ARCHITECTURE [v5.1-R3]

## I.1 Principle

The runtime is one long-running Node.js process on the operator's PC, plus a small supervisor. The
architecture is chosen for a single operator with a hot wallet capped at $25: predictability,
recoverability and auditability beat sophistication. Nothing in this Part may be replaced by a hosted
service (L1).

## I.2 Process model

```text
  [ Windows service manager ]
        starts / restarts
              |
              v
  [ argx bot process ]  <-- one process, one wallet, one execution lane (L1/D1)
        |  writes heartbeat every cycle
        v
  [ heartbeat.json ]  <-- observed by
              ^
              |
  [ supervisor / watchdog  (separate process, survives the bot) ]   (L6, Part F §F.5)

  Optional siblings on the same machine, never required for trading:
    [ Anvil fork (tests only, L10) ]      [ dashboard (same process, loopback only) ]
```

Rules: the strategy layer still cannot touch the signer (Rule 3 / §117); the supervisor can restart,
halt and alert, but can NEVER sign, send or modify config; the dashboard is read-only plus `HALT`
(D12). One machine, one wallet, one lane - two instances against one wallet is a bug, not a scaling
strategy.

## I.3 On-disk layout (single machine)

```text
<repo>/
  index.js, src/, config/allowlist.arbitrum.json, .env (secret, ACL-restricted)
  data/            DATA_DIR - the bot's memory (L2/L9)
    state.db  state.db-wal  config.json  heartbeat.json  logs/  HALT?
  backups/         BACKUP_DIR - rotated SQLite snapshots (never inside data/)
  .env.example     documented template - the ONLY file of this pair that is committed
```

`DATA_DIR` and `BACKUP_DIR` must be on internal storage: no mapped drives, no network shares, no
OneDrive/Dropbox/Google Drive folders (a sync client writing while SQLite writes can corrupt state).
`.env` is git-ignored, ACL-restricted and never lands in a backup that is going off-box, unless the
off-box copy is itself encrypted.

## I.4 Startup self-check (must run before any trading)

```text
 1 config validate (§170, incl. the local-only rejects)
 2 chainId == 42161, RPC primary alive, else fail over to fallback and log it
 3 signer == WALLET_ADDRESS, key present (never printed)
 4 SQLite open, quick_check/integrity on the DB, WAL checkpoint if the WAL is large
 5 DATA_DIR/BACKUP_DIR writability; MIN_FREE_DISK_PCT; last backup age
 6 clock skew vs RPC server time; WARN/fail per mode (L8)
 7 power policy check (WARN if sleep/hibernate still enabled on AC) (L7)
 8 heartbeat file touched; supervisor heartbeat contract started (I.5)
 9 dashboard bound to 127.0.0.1; assert no non-loopback listener
10 egress allowlist loaded; EGRESS_VIOLATION counter reset to 0
11 RECOVERY: any unresolved intent/tx from a previous run -> resolve or report UNKNOWN_TX_STATE
12 ONLY THEN: strategy loop starts; in LIVE, only after §135 host-readiness is PASS
```

Any failure in steps 1-5, 9 or 11 => the bot starts in a non-trading state (or refuses to start) and
alerts. It never "starts anyway and sorts it out later".

## I.5 Heartbeat and watchdog contract

```text
Writer  : the bot, every cycle -> { key=ts, mode, cycleId, state, version }
Interval: <= HEARTBEAT_MAX_AGE_MS / 3 (config)
Reader  : the supervisor, on SUPERVISOR_TICK, plus a human reading the dashboard (§107 host block)
Missed  : age > HEARTBEAT_MAX_AGE_MS  -> WATCHDOG_RESTART (service restart), alert, count it
Limit   : > WATCHDOG_RESTART_LIMIT_24H in 24h -> CRASH_LOOP: stop restarting, alert, stay down
Maintenance: if MAINTENANCE flag file exists, the supervisor does not restart (operator is
             upgrading/restoring on purpose)
Stale heartbeat with a live process is also a bug: the bot must fail loudly, not keep the file fresh
while its trading loop is wedged. The heartbeat is written at the END of a cycle, after state is
persisted - a fresh heartbeat means "a full cycle completed", not "the process exists".
```

## I.6 Failure modes -> required behaviour

```text
Failure                             Required behaviour
----------------------------------  ---------------------------------------------------------------
PC rebooted / power cut             AUTO_START service; run I.4 recovery; PROTECTIVE exit evaluated
                                    with a fresh quote BEFORE any new entry (§88, Part D)
Bot process crashed                 Supervisor restarts; recovery runs; no duplicate execution (§87)
Crash loop                          Supervisor stops at the limit; CRASH_LOOP alert; manual fix
Internet / RPC down                 No new ENTRIES; exits still attempted via fallback; DATA_INVALID
RPC primary dead                    Fail over to fallback, log, alert; never guess a price
Market feed stale/deviation         DATA_INVALID -> no entries; exits rely on Uniswap quotes (Part E)
Disk below MIN_FREE_DISK_PCT        Block new ENTRIES, alert DISK_LOW; exits keep working
DB corruption detected              Refuse to trade; restore path (F.8); reconcile after restore
Clock skew beyond bound             WARN in DRY_RUN/PAPER; refuse signed txs in LIVE until fixed
Unknown tx state after a restart    UNKNOWN_TX_STATE -> stop the lane, alert, manual check (§123)
Windows Update reboot               Survivable by design; must not happen mid-position by surprise (F.6)
Key/secret compromised              Operator stops the service and rotates (F.12)
```

## I.7 Explicitly NOT in this architecture

```text
- any rented host, VM, container platform, serverless runtime or managed database (L1/L2)
- a public dashboard, public API, tunnel, reverse proxy or webhook receiver (L5/L11)
- a local Arbitrum full node (L10); a local Anvil fork is for TESTS only
- CI/CD pipelines or remote deploys; the machine pulls and runs itself (L13)
- an AI that tunes parameters or touches keys (§132 stays out of scope)
- cross-machine state: there is one DATA_DIR, on one disk, on one machine
```

## I.8 Recovery priority order (restated for the local case)

```text
1 PROTECT  - determine the real exposure: wallet balances + any pending/unknown tx (§130, §122)
2 RECONCILE- resolve the tx, update cycles/lots, recompute PnL; no assumptions, wallet is truth
3 PROTECT AGAIN - evaluate a PROTECTIVE exit for an open position with a fresh quote + simulation
4 RESUME   - only with all gates restored: then the strategy loop may propose new entries
```

Never step 4 before 1-3. A restarted bot that immediately starts hunting entries while an old position
is unresolved is the failure this ordering exists to prevent.

---

# PART J — CAPITAL-ADAPTIVE MODES & DYNAMIC POOL HANDLING [v5.1-R3.2]

Added because two assumptions in earlier editions were wrong: (1) that one fixed market shape
(a pool at a fixed fee tier) can be named in advance, and (2) that one behaviour fits every wallet
size. Both are false. $4 and $4000 must run the SAME engine with different limits, and the bot must
re-derive its own economics from the live market on every cycle.

## J.1 Principle

```text
ONE ENGINE, TIERED LIMITS.
The tier sets WHAT IS ALLOWED (sizes, levels, timeframes, features).
The market sets WHAT IS POSSIBLE (route, pool, cost) - discovered per quote, never configured.
Nothing about the market is hardcoded: no pool address, no fee tier, no "the 0.05% pool is best".
```

Two consequences, both mandatory:

```text
- Everything economic is computed at runtime from the live quote + live gas estimate (SS61).
  Any number in this document is a CALIBRATION SNAPSHOT, not a constant.
- The wallet tier is re-evaluated every cycle from real balances, and downgrades take effect at once.
```

## J.2 Wallet tiers (all of these are CONFIG thresholds, SS169)

Timeframe qualification below is measured: 300 closed candles per timeframe (OKX ETH/USDT,
2026-10-06), requiring spacing_bps = clamp(ATR% x 0.8 x 10000, 40, 400) >= requiredTargetBps.
"Qualification %" = share of candles in which the economics gate would allow an entry.

```text
tier | deployable capital | features ENABLED                                                  | timeframe set | measured qualification
T0   | < MIN_ORDER_USD    | none. DRY_RUN / PAPER only, plus measurement and alerting          | -             | -
T1   | 3 - 25 USD (MICRO) | 1 position, 1-2 grid levels, PROTECTIVE + TARGET exits, no regime  | 4H            | 4H: 48.6% @ $4 -> 94.1% @ $25
T2   | 25 - 250 USD       | + regime engine, + TRAIL exit, + cooldown/loss guards, 2-3 levels  | 4H, 1H        | 4H: 96%, 1H: 5-20%
T3   | 250 - 2500 USD     | + strategy blending, inventory targets, multi-level grid, 1H       | 4H, 1H        | 4H: 97%, 1H: ~21%
T4   | > 2500 USD         | the full documented behaviour (SS41-43, SS105 scaling)             | 4H, 1H, 1D    | 4H/1D: ~97-100%
```

```text
requiredTargetBps by notional (calibration, SS61 formula, pool 0.05% snapshot):
   $3.80 -> 121 bps   |  $23.75 -> 70 bps  |  $95 -> 62 bps  |  $475 -> 60 bps
FLOOR: even with unlimited capital the requirement cannot go below ~60 bps
       (MIN_NET_PROFIT_BPS 30 + COST_SAFETY_MULT x ~20 bps of inescapable cost).
WHY 15m IS DISABLED EVERYWHERE: ETH 15m ATR% median 0.158% -> spacing 40 bps, i.e. below the 60 bps
       floor. A 15m grid is not "risky", it is arithmetically impossible. Same reason 1H only opens
       at T2+ (median spacing 46 bps: it needs the occasional volatility spike, and it needs the
       capital to make gas irrelevant). Raising GRID_ATR_MULT (0.8 -> ~1.7) is the ONLY lever that
       makes 1H trade most of the time - a deliberate, tested parameter change (SS133), not a default.
```

The bot must NOT ask the operator which tier it is in: it derives the tier from `deployableCapital`
each cycle, applies that tier's limits, logs `TIER` on every line, and refuses entries whose
timeframe cannot clear the gate - with the reason code `TIMEFRAME_TOO_TIGHT`.

## J.2b Tier-aware RISK limits (found by arithmetic, not by taste)

A flat risk limit is wrong at small size. Measured at ~4 USD with the 0.05% pool: one stop-out costs
0.78 USD = 313 bps of the wallet - while the flat `DAILY_LOSS_LIMIT_BPS=300` is 0.75 USD. The
documented limit is therefore breached by the FIRST losing trade of the day, so a T1 wallet would
trade once, lose once, and sit out until midnight. That is not "safe", it is "inert".

```text
tier | DAILY_LOSS_LIMIT_BPS | MAX_CONSECUTIVE_LOSSES | COOLDOWN_HOURS | rationale
T1   | 900 (2.25 USD @ 25)  | 2                       | 6               | one stop-out must not end the day;
                                                                        two in a row still stands the wallet down
T2+  | 300 (documented)     | 3                       | 12              | at 100 USD a stop-out is ~35 bps of the wallet,
                                                                        so the flat limit is already meaningful
```

These are STARTING VALUES like everything in SS169: they must be validated in PAPER + backtest and
changed only through SS133. The point of this paragraph is the rule, not the numbers:

```text
A risk limit that a single normal outcome breaches is a bug, not a safety feature.
When capital changes by an order of magnitude, the limits expressed in BPS must be re-derived -
the limits expressed in USD stay roughly constant.

INVARIANT (enforced at startup, SS170):
exposure(tier) = dailyLossLimitBps(tier) / 10000 x tierCapUsd(tier)
exposure(T1) <= exposure(T2) <= exposure(T3..T4)      # phoi nhiem USD khong giam khi von tang
BPS may rise as the tier gets smaller; USD exposure may never rise as the tier gets smaller.
```

## J.3 Dynamic pools and routes (the market is never fixed)

```text
- Pools and fee tiers are NEVER written into config or code. The ONLY fixed addresses are the
  CONTRACTS in config/allowlist.arbitrum.json (router, Permit2, tokens), and even those are
  re-verified (Part G).
- Routing is requested per quote: protocols [V2, V3, V4], routingPreference BEST_PRICE (D4), and
  only a CLASSIC quote is accepted. Which pool, which fee tier, and how many hops is the API's
  answer, evaluated fresh for every intent - it is data, not configuration.
- For every quote the engine persists: routing type, the returned pool/route identifiers when the
  schema exposes them, the effective cost in bps, and the requestId (SS175). This is the audit trail
  that later explains "why was the cost 140 bps that day".
- ROUTE COST DRIFT WATCH: keep a rolling window (default 20 fills) of realized round-trip cost bps.
  If the current quote's expected cost exceeds the window median by more than
  ROUTE_COST_DRIFT_ALERT_PCT (default 50%), then: raise the effective spacing for new entries to
  cover it, log ROUTE_COST_DRIFT, and alert. If it exceeds MAX_GAS_BPS_OF_NOTIONAL-equivalent
  economics outright, entries stop. This is how the bot adapts when liquidity moves house,
  a new V4 pool appears, or the best pool of yesterday dies.
- A pool dying must be a non-event: `QuoteAmountTooLow`, `NoQuoteAvailable`, a revert in simulation,
  or a routing value outside the accepted set all mean NO TRADE (SS108/SS110) - never "pick another
  pool by hand", never a widened slippage to force a fill, never a different DEX (D4).
- A better pool appearing must require no code change at all: the quote simply improves and the same
  gates recompute. If that new pool improves cost, more entries qualify automatically - the tier and
  the gate already handle it.
```

## J.4 Timeframe selection is derived, never assumed

```text
For the current tier, the engine evaluates its allowed timeframe set and computes
spacing_bps(tf) for each. It may enter only on a timeframe where
    spacing_bps(tf) >= requiredTargetBps(live quote, live gas)
If none qualifies: NO TRADE, reason TIMEFRAME_TOO_TIGHT, and the log states the best candidate and
the gap in bps. The engine never "downgrades the gate" to make a timeframe fit.
When capital grows, the required bps fall and MORE timeframes qualify - that is the entire
mechanism by which a bigger wallet gets the fuller behaviour of this document. No operator action.
```

## J.5 Tier transitions (hysteresis, SS34-style)

```text
- Recompute tier from the equity snapshot every cycle.
- DOWNGRADE (capital fell): immediate. Sizes, level count and daily tx limit tighten at once,
  before any new entry. Existing positions are managed under the new tier's exit rules.
- UPGRADE (capital grew): needs BOTH (a) a reconcile with no unresolved intent, and
  (b) the new tier's conditions satisfied for TIER_UPGRADE_STREAK consecutive cycles (default 12).
  This prevents a single deposit spike from unlocking T4 behaviour on a wallet that is about to
  withdraw again.
- Never change tier mid-cycle (between intent creation and reconciliation). Log TIER_CHANGE with
  from/to, the capital figures and the streak count.
```

---

End of ARG-X v5.1-R3 (Local-Only Edition) specification.

