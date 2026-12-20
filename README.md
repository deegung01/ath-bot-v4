# ATH Bot V5

Lightweight, local-first quantitative trading engine & desktop app for **Arbitrum One** and **Solana** (Jupiter v6) — default `config/.env.example` runs Arbitrum One, PAPER, ETH-USDT — engineered to run smoothly on low-power hardware (**Intel N6000 / 4GB RAM / 120GB SSD**).

> **Safety First**: Defaults to `MODE=PAPER` (simulation with live market prices, zero real funds at risk). Loopback-only API (`127.0.0.1:8787`) with constant-time Bearer token auth and native SOL gas protection (`>= 0.01 SOL`).

---

## Repository Structure

```text
ath-bot/
├── Cargo.toml                  # Rust workspace root
├── Cargo.lock
├── .env.example                # Clean configuration template
├── LICENSE                     # MIT License
├── crates/
│   ├── engine/                 # Quant V4.2 strategy, Solana/Jupiter client, SQLite
│   ├── api/                    # Axum loopback REST API & 24/7 worker (ath_bot.exe)
│   └── launcher/               # Windows WebView2 launcher (ATH-Bot.exe)
├── web/                        # React + TypeScript + Tailwind V5 Dashboard
├── config/
│   └── allowlist.solana.json   # Single-source Solana token allowlist
└── docs/                       # Architecture & operational documentation
```

---

## Key Features

- **4H Trend-Rider + Cross-Asset Rotation (V4.2)**: Multi-pair portfolio rotation across `CBBTC-USDT`, `NVDAX-USDT`, `SPCX-USDT`, `ANT-USDT` with volatility-parity sizing, drawdown heat brake, and Chandelier trailing stops.
- **Zero-Token Local Auto-Login**: Launching the dashboard from `ATH-Bot.exe` authenticates automatically via URL fragment (`#token=...`) and strips it immediately from the address bar.
- **Solana Gas & Execution Safety**: Protects `0.01 SOL` native reserve, verifies Jupiter v6 Program ID before signing, and enforces strict slippage/quote-age gates.
- **Ultra-Lightweight Footprint**: ~18 MB RSS backend runtime, zero external CDN dependencies, zero `.bat`/`.cmd` scripts.

---

## Development & Build

### Prerequisites
- Rust toolchain (stable)
- Node.js 20+

### Run Tests
```powershell
cargo test --workspace --offline
```

### Build Web Dashboard
```powershell
cd web
npm install
npm run build
```

### Build Release Binaries
```powershell
cargo build --release --workspace --offline
```

---

## License

MIT — see [LICENSE](LICENSE).
