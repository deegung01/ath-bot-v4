//! `/api/market` + `/api/candles` — 6 mục của SPEC dashboard (`build/p9/DASHBOARD_SPEC.md` §1,2,6,7,8,9,10)
//! trong **MỘT** lần đọc nhất quán, cộng helper đọc allowlist/token/cặp dùng chung cả crate.
//!
//! Mọi số ở đây đến từ 3 nguồn THẬT và đều nói rõ nguồn:
//!  - **chain (chỉ-đọc)**: `V3Factory.getPool` + `pool.liquidity()` + `QuoterV2.quoteExactInputSingle`
//!    + `ERC20.balanceOf` + `ArbGasInfo.getL1BaseFeeEstimate`;
//!  - **feed công khai 2 nguồn**: OKX + Kraken (chỉ nến **ĐÃ ĐÓNG**);
//!  - **SQLite chỉ-đọc**: `cycles`/`txs` (đếm hoạt động 24h).
//!
//! Không có số nào "tự xuất hiện": thiếu nguồn ⇒ `null` + `notes`/`reason` (bài học B10).
//! Toàn bộ file chạy trong `spawn_blocking` (xem `app.rs`): không `block_on` lồng trong runtime Axum.

use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Instant;

use alloy::primitives::{address, Address, U256};
use axum::{
    extract::{Query, State},
    http::HeaderMap,
    response::Response,
};
use serde::Deserialize;
use serde_json::{json, Value};

use engine::chain::allowlist::BroadcastAllowlist;
use engine::chain::types::{Pricing, TokenSpec};
use engine::uniswap::encode::compute_amount_out_minimum;
use engine::uniswap::quoter::{
    exec_price_str, factory_get_pool, gas_cost_usd, pick_best_quote_net, pool_liquidity,
    quote_all_fee_tiers, GasAwarePickParams, LocalRoute, QuoteSet, TierQuote,
};

use crate::app::{bad_gateway, bad_request, require_token, AppState};
use crate::feeds::{self, Candle};
use crate::store;

/// `UniswapV3Factory` trên Arbitrum One — **hằng số của CHAIN** (cùng giá trị với oracle
/// `argx/src/dashboard/market.ts:61` và test của `engine::uniswap::quoter`). Địa chỉ *giao dịch*
/// (router/quoter/token) thì LUÔN lấy từ allowlist, không dán vào mã (Rule 5/§171).
pub const V3_FACTORY_ADDRESS: Address = address!("0x1F98431c8aD98523631AE4a59f267346ea31F984");

/// Ba fee tier được hỏi (0,01% · 0,05% · 0,30%) — cùng bộ oracle dùng cho cặp USD₮0/WETH.
pub const FEE_TIERS: [u32; 3] = [100, 500, 3000];

/// Gas của một lệnh `approve` (cho `setupBps` §59) khi `.env` không khai `APPROVAL_GAS_UNITS`.
const APPROVAL_GAS_UNITS_DEFAULT: u128 = 46_000;

/// Nguồn hiển thị của từng khối (mọi con số phải nói từ đâu ra).
pub const POOL_SOURCE: &str =
    "chain chỉ-đọc: V3Factory.getPool + pool.liquidity() + QuoterV2.quoteExactInputSingle + chọn theo giá trị RÒNG sau gas";
pub const PRICES_SOURCE: &str =
    "feed công khai 2 nguồn: OKX ticker + Kraken ticker (mid của bid/ask)";
pub const VOLUME_SOURCE: &str =
    "nến 1H ĐÃ ĐÓNG (OKX là nguồn chuẩn, Kraken đối chiếu) + SQLite chỉ-đọc (cycles/txs)";
pub const LIQUIDITY_SOURCE: &str =
    "chain chỉ-đọc: pool.liquidity() + ERC20.balanceOf(pool) hai bên";
pub const SWAP_SOURCE: &str =
    "quote THẬT (QuoterV2) + mô hình gas §63 (engine::gas) + ngưỡng §61 (engine::economics) + tham số .env";
pub const COST_MODEL: &str =
    "MỘT mô hình: entryQuoteCostBps (quote) + exitQuoteCostBps (entry + EXIT_COST_MARGIN_BPS) + gas ×2 (§63, đã gồm overhead tx + phí L1 khi đọc được) + setupBps (khi còn phải approve) — §61/§62/§63, không đếm trùng";
pub const LATENCY_SOURCE: &str =
    "đo TRỰC TIẾP trong tiến trình dashboard (một mẫu mỗi lần đọc): eth_call · OKX · Kraken · QuoterV2";

/// Đường dẫn allowlist: `ALLOWLIST_PATH` (tương đối ⇒ tính từ thư mục chứa `.env`) hoặc
/// `<env_dir>/config/allowlist.arbitrum.json`.
pub fn allowlist_path(env: &std::collections::BTreeMap<String, String>, base: &Path) -> PathBuf {
    match env
        .get("ALLOWLIST_PATH")
        .map(String::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        Some(raw) => {
            let path = Path::new(raw);
            if path.is_absolute() {
                path.to_path_buf()
            } else {
                base.join(path)
            }
        }
        None => {
            let primary = base.join("config").join("allowlist.arbitrum.json");
            if primary.exists() {
                return primary;
            }
            let flat = base.join("allowlist.arbitrum.json");
            if flat.exists() {
                return flat;
            }
            if let Ok(exe) = std::env::current_exe() {
                if let Some(dir) = exe.parent() {
                    let beside = dir.join("allowlist.arbitrum.json");
                    if beside.exists() {
                        return beside;
                    }
                    let cfg_beside = dir.join("config").join("allowlist.arbitrum.json");
                    if cfg_beside.exists() {
                        return cfg_beside;
                    }
                }
            }
            primary
        }
    }
}

/// Allowlist của state (chainId + đích phát) — địa chỉ đến từ FILE, không dán vào mã (Rule 5/§171).
pub fn allowlist_of(state: &AppState) -> Result<BroadcastAllowlist, String> {
    crate::load_allowlist(&allowlist_path(&state.env, &state.base_dir))
}

fn read_json_file(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("allowlist_unreadable: {error} ({})", path.display()))?;
    serde_json::from_str(&text)
        .map_err(|error| format!("allowlist_invalid_json: {error} ({})", path.display()))
}

/// Token của allowlist (`key`/`address`/`decimals`/`tradable`/`pricing`) — danh tính là ĐỊA CHỈ (§137).
pub fn token_specs_of(state: &AppState) -> Result<Vec<TokenSpec>, String> {
    let value = read_json_file(&allowlist_path(&state.env, &state.base_dir))?;
    let tokens = value
        .get("tokens")
        .and_then(Value::as_object)
        .ok_or_else(|| "allowlist_khong_co_tokens".to_string())?;

    let mut specs = Vec::new();
    for (key, raw) in tokens {
        let Some(address_raw) = raw.get("address").and_then(Value::as_str) else {
            continue;
        };
        let address = Address::from_str(address_raw.trim())
            .map_err(|error| format!("allowlist_dia_chi_sai ({key}): {error}"))?;
        let decimals = raw
            .get("decimals")
            .and_then(Value::as_u64)
            .unwrap_or(0)
            .min(u64::from(u8::MAX)) as u8;
        let pricing = match raw.get("pricing").and_then(Value::as_str) {
            Some("eth") => Pricing::Eth,
            Some("usd") => Pricing::Usd,
            _ => Pricing::Other,
        };
        specs.push(TokenSpec {
            key: key.clone(),
            address,
            decimals,
            symbol: key.clone(),
            tradable: raw
                .get("tradable")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            pricing,
        });
    }
    specs.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(specs)
}

/// Cặp giao dịch của bot theo cặp chuẩn (`ETH-USDT` -> WETH, `BTC-USDT` -> WBTC).
pub fn pair_for_pair(specs: &[TokenSpec], canonical_pair: &str) -> Option<(TokenSpec, TokenSpec)> {
    let usd = specs
        .iter()
        .find(|s| s.tradable && matches!(s.pricing, Pricing::Usd))?
        .clone();
    let want_key = if canonical_pair == "BTC-USDT" {
        "WBTC"
    } else {
        "WETH"
    };
    let base = specs
        .iter()
        .find(|s| s.tradable && s.key.eq_ignore_ascii_case(want_key))
        .or_else(|| specs.iter().find(|s| s.tradable && matches!(s.pricing, Pricing::Eth)))?
        .clone();
    Some((usd, base))
}

/// Cặp giao dịch mặc định (USDT, WETH).
pub fn pair_of(specs: &[TokenSpec]) -> Option<(TokenSpec, TokenSpec)> {
    pair_for_pair(specs, "ETH-USDT")
}

/// QuoterV2 từ allowlist (`quoterV2`) — địa chỉ KHÔNG dán vào mã.
pub fn quoter_of(state: &AppState) -> Result<Address, String> {
    let value = read_json_file(&allowlist_path(&state.env, &state.base_dir))?;
    value
        .get("quoterV2")
        .and_then(Value::as_str)
        .ok_or_else(|| "allowlist_thieu_quoterV2".to_string())
        .and_then(|raw| {
            Address::from_str(raw.trim())
                .map_err(|error| format!("allowlist_dia_chi_sai (quoterV2): {error}"))
        })
}

/// `U256 → u128` cho mô hình gas (`engine::gas`/`economics` dùng `u128`); tràn ⇒ bão hoà.
pub fn u256_to_u128(v: U256) -> u128 {
    v.to_string().parse::<u128>().unwrap_or(u128::MAX)
}

/// `U256 → f64` qua chuỗi thập phân (đường ổn định, không phụ thuộc chi tiết nội bộ của ruint).
pub fn u256_to_f64(v: U256) -> f64 {
    v.to_string().parse::<f64>().unwrap_or(0.0)
}

/// Số đơn vị người-đọc-được từ số thô + decimals.
fn units(raw: U256, decimals: u8) -> f64 {
    u256_to_f64(raw) / 10f64.powi(i32::from(decimals))
}

/// `costBps` của §61 (CÓ DẤU) của giá quote so với mid tham chiếu; `None` khi thiếu mid hoặc vô nghĩa.
///
/// ⚠️ `mid_exec_price` PHẢI ở CÙNG ĐƠN VỊ với `exec_price`. Với vế USD₮0 → WETH thì `execPrice` là
/// "WETH trên 1 USD₮0" ⇒ mid = `1 / giá_ETH_USD`. Truyền thẳng `ethUsd` (USD/ETH) là SAI ĐƠN VỊ và cho
/// ra ≈ −9999,99 bps — đúng lỗi đã xảy ra ở lượt chạy thật đầu tiên của P9-4, bắt được bằng số đo thật.
fn cost_vs_mid_bps(exec_price: &str, mid_exec_price: Option<f64>) -> Option<f64> {
    let cost = engine::uniswap::quoter::quote_cost_bps(exec_price, mid_exec_price?);
    cost.is_finite().then_some(cost)
}

/// Giá USD của một đơn vị token theo `pricing` TƯỜNG MINH trong allowlist (KHÔNG suy từ symbol — B4).
fn price_of_with_btc(spec: &TokenSpec, eth_usd: Option<f64>, btc_usd: Option<f64>) -> Option<f64> {
    match spec.pricing {
        Pricing::Usd => Some(1.0),
        Pricing::Eth => eth_usd,
        Pricing::Other => {
            if spec.key.eq_ignore_ascii_case("WBTC") {
                btc_usd
            } else {
                None
            }
        }
    }
}

#[allow(dead_code)]
fn price_of(spec: &TokenSpec, eth_usd: Option<f64>) -> Option<f64> {
    price_of_with_btc(spec, eth_usd, None)
}

/// Một lần đọc có ĐO THỜI GIAN. `ms = None` nghĩa là KHÔNG đo được (kèm `reason`) — UI hiện `—`.
struct Timed<T> {
    value: Result<T, String>,
    ms: Option<i64>,
    reason: Option<String>,
    at_ms: i64,
}

impl<T> Timed<T> {
    /// Đo một lời gọi; 0 ms (dưới độ phân giải đồng hồ) ⇒ `ms = None` + lý do (KHÔNG hiện `0`).
    fn measure(label: &str, now_ms: i64, f: impl FnOnce() -> Result<T, String>) -> Self {
        let start = Instant::now();
        let value = f();
        let elapsed = start.elapsed().as_millis().min(i64::MAX as u128) as i64;
        if elapsed <= 0 {
            Self {
                value,
                ms: None,
                reason: Some(format!(
                    "{label}: 0 ms (dưới độ phân giải đồng hồ) — không hiện 0 như một số đo"
                )),
                at_ms: now_ms,
            }
        } else {
            Self {
                value,
                ms: Some(elapsed),
                reason: None,
                at_ms: now_ms,
            }
        }
    }

    /// Kênh KHÔNG đo được (ví dụ chain không dùng được) — `ms = None` + lý do.
    fn unavailable(label: &str, reason: &str, now_ms: i64) -> Self {
        Self {
            value: Err(reason.to_string()),
            ms: None,
            reason: Some(format!("{label}: {reason}")),
            at_ms: now_ms,
        }
    }

    /// `{ms, reason}` cho khối độ trễ.
    fn reading(&self) -> Value {
        json!({ "ms": self.ms, "reason": self.reason })
    }
}

/// Tham số vận hành lấy từ `.env` (thiếu ⇒ mặc định NÓI RÕ trong `notes`, không im lặng).
struct MarketParams {
    cap_bps: f64,
    max_quote_age_ms: i64,
    slippage_bps: i64,
    max_slippage_bps: i64,
    exit_cost_margin_bps: f64,
    cost_safety_mult: f64,
    min_net_profit_bps: f64,
    setup_amortization_trades: f64,
    approval_gas_units: u128,
    min_order_usd: Option<f64>,
    notes: Vec<String>,
}

/// Đọc tham số từ `.env`.
fn market_params(state: &AppState) -> MarketParams {
    let mut notes: Vec<String> = Vec::new();
    if let Some(note) = &state.chain_note {
        notes.push(note.clone());
    }
    for key in [
        "MAX_FEED_QUOTE_DEVIATION_BPS",
        "MAX_QUOTE_AGE_MS",
        "DEFAULT_SLIPPAGE_BPS",
        "MAX_SLIPPAGE_BPS",
        "EXIT_COST_MARGIN_BPS",
        "COST_SAFETY_MULT",
        "MIN_NET_PROFIT_BPS",
        "SETUP_AMORTIZATION_TRADES",
        "MIN_ORDER_USD",
    ] {
        if state.env_str(key).is_none() {
            notes.push(format!(
                ".env không khai `{key}` ⇒ khối dùng nó sẽ để trống/ghi rõ mặc định"
            ));
        }
    }
    if state.env_f64("APPROVAL_GAS_UNITS").is_none() {
        notes.push(format!(
            ".env không khai `APPROVAL_GAS_UNITS` ⇒ dùng {APPROVAL_GAS_UNITS_DEFAULT} gas (số đã đo của oracle)"
        ));
    }
    MarketParams {
        cap_bps: state
            .env_f64("MAX_FEED_QUOTE_DEVIATION_BPS")
            .unwrap_or(100.0),
        max_quote_age_ms: state.env_i64("MAX_QUOTE_AGE_MS").unwrap_or(5_000),
        slippage_bps: state.env_i64("DEFAULT_SLIPPAGE_BPS").unwrap_or(50),
        max_slippage_bps: state.env_i64("MAX_SLIPPAGE_BPS").unwrap_or(100),
        exit_cost_margin_bps: state.env_f64("EXIT_COST_MARGIN_BPS").unwrap_or(10.0),
        cost_safety_mult: state.env_f64("COST_SAFETY_MULT").unwrap_or(1.5),
        min_net_profit_bps: state.env_i64("MIN_NET_PROFIT_BPS").unwrap_or(30) as f64,
        setup_amortization_trades: state.env_f64("SETUP_AMORTIZATION_TRADES").unwrap_or(10.0),
        approval_gas_units: state
            .env_f64("APPROVAL_GAS_UNITS")
            .map(|v| v.max(0.0) as u128)
            .unwrap_or(APPROVAL_GAS_UNITS_DEFAULT),
        min_order_usd: state.env_f64("MIN_ORDER_USD"),
        notes,
    }
}

/// Bối cảnh chain đã dựng xong (allowlist + cặp + quoter).
#[derive(Clone)]
struct ChainCtx {
    token_usd: TokenSpec,
    token_eth: TokenSpec,
    quoter: Address,
}

/// Query của `/api/candles`.
#[derive(Debug, Deserialize)]
pub struct CandlesQuery {
    pub tf: Option<String>,
    pub bars: Option<usize>,
    pub pair: Option<String>,
}

/// `/api/candles?tf=1H&bars=400&pair=ETH-USDT` — nến **ĐÃ ĐÓNG** của 2 nguồn (OKX chuẩn, Kraken đối chiếu).
pub async fn candles_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<CandlesQuery>,
) -> Response {
    if let Some(deny) = require_token(&state, &headers) {
        return deny;
    }
    let tf = query.tf.unwrap_or_else(|| "1H".to_string());
    if feeds::timeframe_ms(&tf).is_none() {
        return bad_request(
            "bad_timeframe",
            format!("`tf={tf}` không hợp lệ — dùng 1m/5m/15m/1H/4H/1D"),
        );
    }
    let bars = query.bars.unwrap_or(400).clamp(1, 17_520);
    let rt = state.runtime_v3.read().await.clone();
    let raw_pair = match query
        .pair
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(p) => p.to_string(),
        None => rt.trading_pair.clone(),
    };
    let (norm_pair, _, _) = feeds::normalize_trading_pair(&raw_pair);
    let net_str = rt.network_enum().as_str().to_string();
    let cap_bps = state
        .env_f64("MAX_FEED_QUOTE_DEVIATION_BPS")
        .unwrap_or(100.0);

    // Cache theo khoá `network:pair/tf/bars` — không lẫn cache giữa Arbitrum/Solana hay ETH/BTC/SOL.
    let key = format!("{net_str}:{norm_pair}/{tf}/{bars}");
    crate::app::serve_cached(&state, &state.cache.candles, key, || {
        let tf_for_read = tf.clone();
        let state_for_read = state.clone();
        async move {
            let now_ms = state_for_read.now_ms();
            let db_path = state_for_read.db_path();
            let read = crate::app::blocking("candles", move || {
                state_for_read.feeds.consensus_candles_cached(
                    &db_path,
                    &net_str,
                    norm_pair,
                    &tf_for_read,
                    bars,
                    cap_bps,
                    now_ms,
                )
            })
            .await;
            match read {
                Err(error) => Err(bad_gateway("candles_failed", error)),
                Ok(Err(error)) => Err(bad_gateway("feed_unavailable", error)),
                Ok(Ok(consensus)) => Ok(json!({
                    "pair": norm_pair,
                    "timeframe": tf,
                    "requestedBars": bars,
                    "sources": consensus.sources,
                    "degraded": consensus.degraded,
                    "comparison": consensus.comparison.map(|c| json!({
                        "compared": c.compared,
                        "unmatched": c.unmatched,
                        "maxDeviationBps": c.max_deviation_bps,
                    })),
                    "count": consensus.candles.len(),
                    "candles": consensus.candles.iter().map(candle_json).collect::<Vec<_>>(),
                })),
            }
        }
    })
    .await
}

fn candle_json(c: &Candle) -> Value {
    json!({
        "time": c.ts_ms / 1000,
        "open": c.open,
        "high": c.high,
        "low": c.low,
        "close": c.close,
        "volume": c.volume,
    })
}
/// Query của `/api/market`.
#[derive(Debug, Default, Deserialize)]
pub struct MarketQuery {
    pub pair: Option<String>,
    pub network: Option<String>,
}

/// `/api/market` — gói 6 mục của spec trong MỘT lần đọc (latency · pool · prices · volume24h ·
/// liquidity · swap + sources/notes). Cache theo `"{network}:{pair}"`.
pub async fn market_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<MarketQuery>,
) -> Response {
    if let Some(deny) = require_token(&state, &headers) {
        return deny;
    }
    let rt = state.runtime_v3.read().await.clone();
    let net_override = q
        .network
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|raw| engine::config::Network::parse(Some(raw), None));
    let pair_override = q
        .pair
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|raw| feeds::normalize_trading_pair(raw).0.to_string());
    let eff_net = net_override.unwrap_or_else(|| rt.network_enum());
    let eff_pair = pair_override
        .clone()
        .unwrap_or_else(|| rt.trading_pair.clone());
    let cache_key = format!("{}:{eff_pair}", eff_net.as_str());

    crate::app::serve_cached(&state, &state.cache.market, cache_key, || {
        let state_for_read = state.clone();
        async move {
            crate::app::blocking("market", move || {
                read_market_for(&state_for_read, net_override, pair_override)
            })
            .await
            .map_err(|error| bad_gateway("market_failed", error))
        }
    })
    .await
}

#[allow(dead_code)]
pub fn read_market(state: &AppState) -> Value {
    read_market_for(state, None, None)
}

/// Dựng TOÀN BỘ `/api/market`. **ĐỒNG BỘ** — chỉ được gọi trong `spawn_blocking` (xem `app.rs`).
pub fn read_market_for(
    state: &AppState,
    network_override: Option<engine::config::Network>,
    pair_override: Option<String>,
) -> Value {
    let mut params = market_params(state);
    let now_ms = state.now_ms();
    let rt = state.runtime_v3.blocking_read().clone();
    let active_network = network_override.unwrap_or_else(|| rt.network_enum());
    let active_pair_raw = pair_override.unwrap_or_else(|| rt.trading_pair.clone());
    let (canonical_pair, okx_inst, kraken_pair) = feeds::normalize_trading_pair(&active_pair_raw);
    let is_solana = active_network.is_solana();

    // ── HAI NGUỒN FEED (đo độ trễ từng kênh cho đúng cặp đang chọn) ────────────────────────────
    let okx = Timed::measure("feed okx", now_ms, || {
        state.feeds.okx_mid(okx_inst, now_ms)
    });
    let kraken = Timed::measure("feed kraken", now_ms, || {
        state.feeds.kraken_mid(kraken_pair, now_ms)
    });
    let consensus =
        state
            .feeds
            .consensus_mid_from(okx.value.clone(), kraken.value.clone(), params.cap_bps);
    let mut prices_notes = consensus.notes.clone();
    let asset_usd = consensus.price;
    let eth_usd = if is_solana {
        None
    } else if canonical_pair == "ETH-USDT" {
        asset_usd
    } else {
        state.feeds.pair_consensus_mid("ETH-USDT", params.cap_bps, now_ms).price
    };
    let btc_usd = if canonical_pair == "BTC-USDT" {
        asset_usd
    } else {
        None
    };
    let mid_exec_ref = asset_usd.filter(|p| *p > 0.0).map(|p| 1.0 / p);
    let ticks: Vec<Value> = [okx.value.as_ref(), kraken.value.as_ref()]
        .into_iter()
        .filter_map(Result::ok)
        .map(|tick| {
            json!({
                "source": tick.source,
                "price": tick.price,
                "tsMs": tick.ts_ms,
                "ageMs": (now_ms - tick.ts_ms).max(0),
            })
        })
        .collect();

    // ── ALLOWLIST + CẶP + QUOTER (chỉ cho EVM/Arbitrum) ─────────────────────────────────────────
    let chain_ctx: Option<ChainCtx> = if is_solana {
        None
    } else {
        match (token_specs_of(state), quoter_of(state)) {
            (Ok(specs), Ok(quoter)) => match pair_for_pair(&specs, canonical_pair) {
                Some((token_usd, token_eth)) => Some(ChainCtx {
                    token_usd,
                    token_eth,
                    quoter,
                }),
                None => {
                    params.notes.push(format!(
                        "allowlist không có cặp tradable cho {canonical_pair} ⇒ không hỏi được chain"
                    ));
                    None
                }
            },
            (Err(note), _) | (_, Err(note)) => {
                params.notes.push(note);
                None
            }
        }
    };

    // ── CHAIN: giá gas · phí L1 · kênh RPC · quote 3 fee tier ────────────────────────────────────
    let mut chain_notes: Vec<String> = Vec::new();
    let gas_price = chain_ctx
        .as_ref()
        .and_then(|_| state.reader.get_gas_price().ok());
    if chain_ctx.is_some() && gas_price.is_none() {
        chain_notes.push("gas: không đọc được `eth_gasPrice` ⇒ gasUsd/gasBps = null".to_string());
    }
    let l1_base_fee = chain_ctx
        .as_ref()
        .and_then(|_| engine::chain::gas_l1::read_l1_base_fee_wei(&*state.reader));
    if chain_ctx.is_some() && l1_base_fee.is_none() {
        chain_notes.push(
            "phí L1: `ArbGasInfo.getL1BaseFeeEstimate` không trả số ⇒ `l1FeeUsd` = null và gasUsd chỉ là CẬN DƯỚI"
                .to_string(),
        );
    }
    let gas_price_wei = gas_price.unwrap_or(U256::ZERO);

    let rpc: Timed<String> = match &chain_ctx {
        Some(ctx) => Timed::measure("rpc eth_call getPool", now_ms, || {
            factory_get_pool(
                &*state.reader,
                V3_FACTORY_ADDRESS,
                ctx.token_usd.address,
                ctx.token_eth.address,
                FEE_TIERS[0],
            )
            .map(|pool| pool.to_string())
        }),
        None => Timed::unavailable(
            "rpc eth_call getPool",
            "chain không dùng được (xem notes)",
            now_ms,
        ),
    };
    if let Err(error) = &rpc.value {
        chain_notes.push(format!("rpc: {error}"));
    }

    let notional_usd = params.min_order_usd;
    let quote: Timed<QuoteSet> = match (&chain_ctx, notional_usd) {
        (Some(ctx), Some(usd)) => Timed::measure("quote (QuoterV2 × 3 fee tier)", now_ms, || {
            let amount_in =
                engine::uniswap::quoter::usd_to_out_units(usd, 1.0, ctx.token_usd.decimals);
            Ok(quote_all_fee_tiers(&LocalRoute {
                reader: &*state.reader,
                factory: V3_FACTORY_ADDRESS,
                quoter: ctx.quoter,
                token_in: &ctx.token_usd,
                token_out: &ctx.token_eth,
                fee_tiers: &FEE_TIERS,
                amount_in,
            }))
        }),
        (Some(_), None) => Timed::unavailable(
            "quote (QuoterV2 × 3 fee tier)",
            "NOTIONAL_UNAVAILABLE: .env không khai MIN_ORDER_USD ⇒ không có cỡ lệnh để quote",
            now_ms,
        ),
        (None, _) => Timed::unavailable(
            "quote (QuoterV2 × 3 fee tier)",
            "chain không dùng được (xem notes)",
            now_ms,
        ),
    };
    if let Err(error) = &quote.value {
        chain_notes.push(format!("quote: {error}"));
    }
    let quote_set = quote.value.as_ref().ok();
    let quote_age_ms = quote_set.map(|_| (state.now_ms() - quote.at_ms).max(0));

    // Thanh khoản từng tier (`liquidity()`), CHỈ để hiện; việc chọn pool vẫn theo giá trị ròng sau gas.
    let mut liquidity_by_fee: Vec<(u32, U256)> = Vec::new();
    if let Some(set) = quote_set {
        for tier in &set.quotes {
            if let Ok(liquidity) = pool_liquidity(&*state.reader, tier.pool) {
                liquidity_by_fee.push((tier.fee, liquidity));
            }
        }
    }
    let liquidity_of = |fee: u32| -> Option<U256> {
        liquidity_by_fee
            .iter()
            .find(|(f, _)| *f == fee)
            .map(|(_, v)| *v)
    };

    let decimals_in = chain_ctx
        .as_ref()
        .map(|c| c.token_usd.decimals)
        .unwrap_or(6);
    let decimals_out = chain_ctx
        .as_ref()
        .map(|c| c.token_eth.decimals)
        .unwrap_or(18);

    let best = match (quote_set, eth_usd, asset_usd, gas_price) {
        (Some(set), Some(eth), Some(out_usd), Some(_)) => pick_best_quote_net(
            set,
            &GasAwarePickParams {
                gas_price_wei,
                eth_usd: eth,
                out_token_usd_per_unit: out_usd,
            },
        ),
        _ => None,
    };

    // ── §2 POOL HIỆN TẠI ────────────────────────────────────────────────────────────────────────
    let (candidates, rejected) = match quote_set {
        None => (Vec::new(), Vec::new()),
        Some(set) => {
            let chosen_fee = best.as_ref().map(|b| b.fee);
            let candidates = set
                .quotes
                .iter()
                .map(|tier| {
                    pool_candidate(
                        tier,
                        liquidity_of(tier.fee),
                        gas_price_wei,
                        eth_usd,
                        chosen_fee,
                        decimals_in,
                        decimals_out,
                    )
                })
                .collect::<Vec<_>>();
            let rejected = set
                .rejected
                .iter()
                .map(|r| json!({ "fee": r.fee, "reason": r.reason, "detail": r.detail }))
                .collect::<Vec<_>>();
            (candidates, rejected)
        }
    };
    let pool_reason_code = if best.is_some() {
        Value::Null
    } else if quote_set.is_none() {
        json!("QUOTE_ERROR")
    } else {
        json!("NO_POOL")
    };
    let pool = json!({
        "pair": chain_ctx.as_ref().map(|c| json!({
            "side": format!("{}/{}", c.token_usd.symbol, c.token_eth.symbol),
            "symbolIn": c.token_usd.symbol,
            "symbolOut": c.token_eth.symbol,
            "tokenIn": c.token_usd.address.to_string(),
            "tokenOut": c.token_eth.address.to_string(),
        })),
        "selected": best.as_ref().map(|b| json!({
            "pool": b.pool.to_string(),
            "fee": b.fee,
            "feeBps": b.fee as f64 / 100.0,
            "liquidity": liquidity_of(b.fee).map(|v| v.to_string()),
            "execPrice": b.exec_price,
            "amountOut": b.amount_out.to_string(),
            "gasEstimate": b.gas_estimate.to_string(),
            "ticksCrossed": b.ticks_crossed,
            "decisionBps": null,
        })),
        "reasonCode": pool_reason_code,
        "reason": if best.is_some() {
            Some("chọn theo GIÁ TRỊ RÒNG = amountOut − chi phí gas của chính quote đó; bằng nhau ⇒ fee thấp hơn")
        } else if quote_set.is_some() {
            Some("cả 3 fee tier đều bị từ chối (xem `rejected`) — thường là NO_POOL/ZERO_LIQUIDITY")
        } else {
            Some("chưa lấy được quote nào từ QuoterV2 (xem `notes`)")
        },
        "candidates": candidates,
        "rejected": rejected,
        "source": POOL_SOURCE,
        "notes": chain_notes.clone(),
    });

    // ── §8+§9 GIÁ THAM CHIẾU · GIÁ TỪNG NGUỒN · GIÁ POOL ─────────────────────────────────────────
    let pool_exec_price = best.as_ref().map(|b| b.exec_price.clone());
    let pool_exec_value = pool_exec_price
        .as_deref()
        .and_then(|raw| raw.parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value > 0.0);
    let pool_fee_bps = best.as_ref().map(|b| b.fee as f64 / 100.0).unwrap_or(0.0);
    // §61 (đúng oracle `market.ts:268-290`): `costBps` CÓ DẤU so với mid → `deviationBps` = |cost| →
    // `priceImpactBps = max(0, deviation − fee/2)`; `entryQuoteCostBps = priceImpactBps + fee/2`.
    let pool_cost_bps = pool_exec_price
        .as_deref()
        .and_then(|exec| cost_vs_mid_bps(exec, mid_exec_ref));
    let pool_deviation_bps = pool_cost_bps.map(f64::abs);
    let pool_impact_bps =
        pool_deviation_bps.map(|deviation| (deviation - pool_fee_bps / 2.0).max(0.0));
    if consensus.price.is_none() {
        prices_notes
            .push("giá tham chiếu: cả 2 feed đều không trả lời ⇒ null (không bịa giá)".to_string());
    }
    if mid_exec_ref.is_none() {
        prices_notes.push(
            "giá pool so với giá tham chiếu: thiếu giá ETH (feed chết) ⇒ không quy được vế WETH/USD₮0 ⇒ để trống"
                .to_string(),
        );
    }
    if consensus.degraded && consensus.missing.is_empty() && !ticks.is_empty() {
        prices_notes.push(
            "2 nguồn LỆCH quá trần (`degraded` của cổng §68) nhưng vẫn ĐỦ 2 nguồn ⇒ giá tham chiếu vẫn dùng được, cổng sẽ chặn ở tầng giao dịch"
                .to_string(),
        );
    }
    if ticks.len() < 2 {
        prices_notes
            .push("lệch 2 nguồn: cần ĐỦ 2 nguồn mới đo được ⇒ để trống (không hiện 0)".to_string());
    }
    // Tuổi giá tham chiếu THẬT = bây giờ − dấu thời gian CŨ NHẤT trong lần đọc (không bịa 0):
    // OKX tick mang `ts` của sàn; Kraken không trả dấu thời gian ⇒ tuổi của nó ≈ 0 theo thời điểm đọc.
    let reference_age_ms = ticks
        .iter()
        .filter_map(|tick| tick.get("ageMs").and_then(Value::as_i64))
        .max();
    let prices = json!({
        "reference": {
            "price": consensus.price,
            "atMs": if ticks.is_empty() { Value::Null } else { json!(now_ms) },
            "ageMs": reference_age_ms.map(|age| json!(age)).unwrap_or(Value::Null),
            "degraded": if ticks.is_empty() { Value::Null } else { json!(!consensus.missing.is_empty()) },
            "sources": consensus.sources,
            "missing": consensus.missing,
        },
        "capBps": params.cap_bps,
        "deviationBps": consensus.deviation_bps,
        "agreed": consensus.agreed,
        "perSource": ticks,
        "pool": {
            "execPrice": pool_exec_price,
            "price": pool_exec_value,
            "diffBps": pool_cost_bps,
            "fee": best.as_ref().map(|b| b.fee),
            "pool": best.as_ref().map(|b| b.pool.to_string()),
        },
        "source": PRICES_SOURCE,
        "notes": prices_notes,
    });

    // ── §6 KL24H CỦA CẶP (nến 1H ĐÃ ĐÓNG) + SỐ LỆNH/SỐ CHU KỲ ──────────────────────────────────
    // Đọc cache SQLite chỉ-đọc: /api/market (poll 3 s) không gọi mạng (nhất là GeckoTerminal quota
    // thấp); cache do /api/candles hoặc /api/v4/signal làm ấm sẽ tự hiện ở lượt poll kế tiếp.
    let mut volume_notes: Vec<String> = Vec::new();
    let db_path = state.db_path();
    let (window, volume_sources, volume_degraded) =
        match state.feeds.consensus_candles_cached_only(
            &db_path,
            active_network.as_str(),
            canonical_pair,
            "1H",
            24,
            now_ms,
        ) {
            Ok(consensus_candles) => {
                let window = consensus_candles
                    .candles
                    .iter()
                    .rev()
                    .take(24)
                    .rev()
                    .cloned()
                    .collect::<Vec<Candle>>();
                (
                    window,
                    consensus_candles.sources,
                    Some(consensus_candles.degraded),
                )
            }
            Err(error) => {
                volume_notes.push(format!("nến 1H: {error}"));
                (Vec::new(), Vec::new(), None)
            }
        };
    let volume = if window.is_empty() {
        volume_notes
            .push("KL24h: không có nến 1H ĐÃ ĐÓNG nào ⇒ volume = null (không hiện 0)".to_string());
        None
    } else {
        if window.len() < 24 {
            volume_notes.push(format!(
                "KL24h: chỉ có {}/24 nến 1H đã đóng ⇒ tổng {} nến là CẬN DƯỚI của 24h",
                window.len(),
                window.len()
            ));
        }
        Some(window.iter().map(|c| c.volume).sum::<f64>())
    };
    let activity = store::read_activity_counts(&state.db_path(), now_ms - 24 * 3_600_000);
    let volume24h = json!({
        "timeframe": "1H",
        "windowHours": 24,
        "bars": window.len(),
        "fromMs": window.first().map(|c| c.ts_ms),
        "toMs": window.last().map(|c| c.ts_ms),
        "volume": volume,
        "sources": volume_sources,
        "degraded": volume_degraded,
        "orders24h": activity.txs_in_window,
        "cycles24h": activity.cycles_in_window,
        "cyclesTotal": activity.cycles_total,
        "source": VOLUME_SOURCE,
        "notes": volume_notes,
    });

    // ── §7 "LÃI SUẤT MỞ" = TVL/THANH KHOẢN CỦA POOL SPOT + ĐỘ SÂU + LƯỢNG TOKEN 2 BÊN ────────────
    let mut liquidity_notes: Vec<String> = Vec::new();
    let mut token0 = Value::Null;
    let mut token1 = Value::Null;
    let mut reserve0 = Value::Null;
    let mut reserve1 = Value::Null;
    let mut reserve0_units = Value::Null;
    let mut reserve1_units = Value::Null;
    let mut reserve_usd = Value::Null;
    if let (Some(best), Some(ctx)) = (best.as_ref(), chain_ctx.as_ref()) {
        // Thứ tự token0 < token1 theo ĐỊA CHỈ (chuẩn Uniswap V3) — không suy từ symbol.
        let (t0, t1) = if ctx.token_usd.address < ctx.token_eth.address {
            (ctx.token_usd.clone(), ctx.token_eth.clone())
        } else {
            (ctx.token_eth.clone(), ctx.token_usd.clone())
        };
        token0 = json!(t0.address.to_string());
        token1 = json!(t1.address.to_string());
        match (
            state.reader.get_token_balance(t0.address, best.pool),
            state.reader.get_token_balance(t1.address, best.pool),
        ) {
            (Ok(r0), Ok(r1)) => {
                reserve0 = json!(r0.to_string());
                reserve1 = json!(r1.to_string());
                reserve0_units = json!(units(r0, t0.decimals));
                reserve1_units = json!(units(r1, t1.decimals));
                match (
                    price_of_with_btc(&t0, eth_usd, btc_usd).map(|p| units(r0, t0.decimals) * p),
                    price_of_with_btc(&t1, eth_usd, btc_usd).map(|p| units(r1, t1.decimals) * p),
                ) {
                    (Some(usd0), Some(usd1)) => reserve_usd = json!(usd0 + usd1),
                    _ => liquidity_notes.push(
                        "TVL: thiếu nguồn giá USD của một trong hai token (pricing trong allowlist) ⇒ TVL để trống, không cộng một nửa"
                            .to_string(),
                    ),
                }
            }
            _ => liquidity_notes.push(
                "TVL: không đọc được `balanceOf(pool)` của một trong hai token ⇒ reserve/TVL để trống"
                    .to_string(),
            ),
        }
    } else {
        liquidity_notes
            .push("thanh khoản: chưa chọn được pool ⇒ không có reserve/TVL để hiện".to_string());
    }
    let liquidity = json!({
        "label": "TVL/thanh khoản pool (spot)",
        "pool": best.as_ref().map(|b| b.pool.to_string()),
        "fee": best.as_ref().map(|b| b.fee),
        "liquidityRaw": best.as_ref().and_then(|b| liquidity_of(b.fee)).map(|v| v.to_string()),
        "token0": token0,
        "token1": token1,
        "reserve0": reserve0,
        "reserve1": reserve1,
        "reserve0Units": reserve0_units,
        "reserve1Units": reserve1_units,
        "reserveUsd": reserve_usd,
        "depth": {
            "notionalUsd": notional_usd,
            "impactBps": pool_impact_bps,
            "definition": "độ sâu quanh giá hiện tại = PRICE IMPACT của chính lệnh THĂM DÒ ở cỡ lệnh đang dùng: |chi phí so với mid| − nửa phí pool (§61, cùng oracle `market.ts:290`)",
        },
        "perpNote": "Đây là pool SPOT (AMM): KHÔNG có open interest/funding như perp. Số kiểu perp cần nguồn dữ liệu thứ ba NGOÀI allowlist ⇒ không tự thêm (đã ghi nợ).",
        "source": LIQUIDITY_SOURCE,
        "notes": liquidity_notes,
    });

    // ── §10 CHI TIẾT MỘT LỆNH SWAP (một mô hình chi phí duy nhất) ────────────────────────────────
    let mut swap = swap_detail(SwapInput {
        params: &params,
        best: best.as_ref(),
        ctx: chain_ctx.as_ref(),
        notional_usd,
        eth_usd,
        gas_price_wei,
        gas_price_known: gas_price.is_some(),
        l1_base_fee,
        quote_age_ms,
        mid_exec_price: mid_exec_ref,
        notes: chain_notes.clone(),
    });

    // ── SOLANA REAL JUPITER QUOTE (KHÔNG bịa sol_price=150 hay simulate giả) ───────────────────
    let mut solana_route: Option<Value> = None;
    if is_solana {
        let cu_price = state
            .env_f64("SOLANA_COMPUTE_UNIT_PRICE_MICRO_LAMPORTS")
            .or_else(|| state.env_f64("SOLANA_PRIORITY_FEE_MICRO_LAMPORTS"))
            .map(|v| v as u64)
            .unwrap_or(50_000);
        let compute_units = 200_000u64;
        let fee_lamports =
            engine::chain::solana::calculate_solana_fee_lamports(compute_units, cu_price);
        let jup_base = state
            .env_str("SOLANA_JUPITER_URL")
            .unwrap_or("https://quote-api.jup.ag");

        if let (Some(sol_al), Some(sol_px), Some(notional)) =
            (state.solana_allowlist.as_ref(), asset_usd.filter(|p| *p > 0.0), notional_usd)
        {
            if let (Some(usdt_tok), Some(wsol_tok)) = (
                sol_al.find_token_by_key("USDT").filter(|t| t.tradable),
                sol_al.find_token_by_key("WSOL").filter(|t| t.tradable),
            ) {
                let amount_in_u64 =
                    (notional * 10f64.powi(i32::from(usdt_tok.decimals))).floor().max(1.0) as u64;
                if let Ok(transport) = engine::chain::solana::HttpSolanaTransport::new() {
                    match engine::chain::solana::fetch_jupiter_quote(
                        &transport,
                        jup_base,
                        sol_al,
                        &usdt_tok.mint,
                        &wsol_tok.mint,
                        amount_in_u64,
                        params.slippage_bps as u32,
                        params.max_slippage_bps.max(params.slippage_bps) as u32,
                    ) {
                        Ok(jup) => {
                            let fee_usd =
                                engine::chain::solana::solana_fee_usd(fee_lamports, sol_px);
                            let impact_bps = jup.price_impact_pct.abs() * 10_000.0;
                            let gas_bps = if notional > 0.0 {
                                (fee_usd / notional) * 10_000.0
                            } else {
                                0.0
                            };
                            solana_route = Some(json!({
                                "dex": "JUPITER_V6",
                                "inputMint": jup.input_mint,
                                "outputMint": jup.output_mint,
                                "inAmount": jup.in_amount.to_string(),
                                "outAmount": jup.out_amount.to_string(),
                                "otherAmountThreshold": jup.other_amount_threshold.to_string(),
                                "slippageBps": jup.slippage_bps,
                                "priceImpactPct": jup.price_impact_pct,
                                "fee": {
                                    "baseFeeLamports": sol_al.rent_reserves.tx_base_fee_lamports,
                                    "priorityFeeMicroLamports": cu_price,
                                    "computeUnits": compute_units,
                                    "totalFeeLamports": fee_lamports,
                                    "totalFeeUsd": fee_usd,
                                }
                            }));
                            swap = json!({
                                "available": true,
                                "reason": null,
                                "network": "solana",
                                "side": "USDT/WSOL",
                                "notionalUsd": notional,
                                "notionalSource": "MIN_ORDER_USD (.env)",
                                "amountIn": jup.in_amount.to_string(),
                                "amountOut": jup.out_amount.to_string(),
                                "amountOutMinimum": jup.other_amount_threshold.to_string(),
                                "decimalsIn": usdt_tok.decimals,
                                "decimalsOut": wsol_tok.decimals,
                                "poolFeeBps": 25.0,
                                "priceImpactBps": impact_bps,
                                "gasUsd": fee_usd,
                                "gasBps": gas_bps,
                                "gasUnits": compute_units.to_string(),
                                "l1FeeUsd": null,
                                "l1BaseFeeWei": null,
                                "baseFeeLamports": sol_al.rent_reserves.tx_base_fee_lamports,
                                "priorityFeeMicroLamports": cu_price,
                                "computeUnits": compute_units,
                                "slippageBps": params.slippage_bps,
                                "maxSlippageBps": params.max_slippage_bps,
                                "feedQuoteDeviationBps": null,
                                "maxFeedQuoteDeviationBps": params.cap_bps as i64,
                                "requiredTargetBps": null,
                                "plannedTargetBps": null,
                                "plannedTargetSource": "V4 regime sizing",
                                "atrPct": null,
                                "quoteAgeMs": 0,
                                "maxQuoteAgeMs": params.max_quote_age_ms,
                                "totalCostBps": impact_bps + gas_bps * 2.0,
                                "totalCostUsd": (impact_bps / 10_000.0) * notional + fee_usd * 2.0,
                                "expectedNetPnlUsd": null,
                                "simulation": { "attempted": false, "ok": null, "code": null },
                                "costModel": COST_MODEL,
                                "source": "Jupiter v6 /v6/quote + SOL-USDT consensus feed",
                                "notes": [],
                            });
                        }
                        Err(e) => {
                            chain_notes.push(format!("solana jupiter quote lỗi: {e}"));
                        }
                    }
                }
            } else {
                chain_notes.push("solana allowlist thiếu USDT hoặc WSOL tradable".to_string());
            }
        } else {
            chain_notes.push(
                "solanaRoute: thiếu allowlist.solana.json, giá SOL-USDT thật hoặc MIN_ORDER_USD ⇒ null (không bịa quote)"
                    .to_string(),
            );
        }
        if solana_route.is_none() {
            if let Some(obj) = swap.as_object_mut() {
                obj.insert("network".to_string(), json!("solana"));
                obj.insert("side".to_string(), json!("USDT/WSOL"));
                obj.insert(
                    "reason".to_string(),
                    json!("cần: allowlist.solana.json + MIN_ORDER_USD + giá SOL-USDT (feed 2 nguồn) + Jupiter v6 quote"),
                );
                obj.insert(
                    "source".to_string(),
                    json!("Jupiter v6 /v6/quote + SOL-USDT consensus feed"),
                );
            }
        }
    }

    // ── §1 ĐỘ TRỄ 4 KÊNH + TUỔI QUOTE ───────────────────────────────────────────────────────────
    let latency = json!({
        "measuredAtMs": now_ms,
        "rpc": rpc.reading(),
        "okx": okx.reading(),
        "kraken": kraken.reading(),
        "quoteSim": quote.reading(),
        "quoteAgeMs": quote_age_ms,
        "maxQuoteAgeMs": params.max_quote_age_ms,
        "source": LATENCY_SOURCE,
        "notes": [
            "độ trễ (ms) là MỘT MẪU đo trong tiến trình dashboard; `quoteAgeMs` là TUỔI QUOTE — thứ cổng STALE_QUOTE dùng, hai đại lượng khác nhau",
            "kênh không đo được ⇒ hiện `—` kèm lý do; KHÔNG hiện 0",
        ],
    });

    // ── GOM LẠI ─────────────────────────────────────────────────────────────────────────────────
    let mut notes = params.notes.clone();
    notes.extend(chain_notes);
    notes.extend(merge_block_notes(
        &latency, &pool, &prices, &volume24h, &liquidity, &swap,
    ));

    json!({
        "generatedAtMs": now_ms,
        "network": active_network.as_str(),
        "chainId": active_network.chain_id(),
        "pair": canonical_pair,
        "latency": latency,
        "pool": pool,
        "prices": prices,
        "volume24h": volume24h,
        "liquidity": liquidity,
        "swap": swap,
        "solanaRoute": solana_route,
        "sources": {
            "latency": LATENCY_SOURCE,
            "pool": POOL_SOURCE,
            "prices": PRICES_SOURCE,
            "volume24h": VOLUME_SOURCE,
            "liquidity": LIQUIDITY_SOURCE,
            "swap": SWAP_SOURCE,
        },
        "notes": notes,
    })
}

/// Một hàng ứng viên pool (§2): đủ trường để giải thích VÌ SAO pool này được chọn (hoặc không).
#[allow(clippy::too_many_arguments)]
fn pool_candidate(
    tier: &TierQuote,
    liquidity: Option<U256>,
    gas_price_wei: U256,
    eth_usd: Option<f64>,
    chosen_fee: Option<u32>,
    decimals_in: u8,
    decimals_out: u8,
) -> Value {
    let gas_usd = eth_usd.map(|eth| gas_cost_usd(tier.gas_estimate, gas_price_wei, eth));
    // Chi phí gas quy ra ĐƠN VỊ TOKEN RA — cùng phép tính mà `pick_best_quote_net` dùng để xếp hạng.
    let gas_in_out_units = match (gas_usd, eth_usd) {
        (Some(usd), Some(eth)) if eth > 0.0 => {
            engine::uniswap::quoter::usd_to_out_units(usd, eth, decimals_out)
        }
        _ => U256::ZERO,
    };
    let net = tier
        .amount_out
        .checked_sub(gas_in_out_units)
        .unwrap_or(U256::ZERO);
    json!({
        "fee": tier.fee,
        "feeBps": tier.fee as f64 / 100.0,
        "pool": tier.pool.to_string(),
        "liquidity": liquidity.map(|v| v.to_string()),
        "amountOut": tier.amount_out.to_string(),
        "gasEstimate": tier.gas_estimate.to_string(),
        "ticksCrossed": tier.ticks_crossed,
        "execPrice": exec_price_str(decimals_in, decimals_out, tier.amount_in, tier.amount_out).ok(),
        "netOutRaw": net.to_string(),
        "gasCostUsd": gas_usd,
        "chosen": chosen_fee == Some(tier.fee),
    })
}

/// Đầu vào của khối §10 (gom lại để không truyền mười mấy đối số rời).
struct SwapInput<'a> {
    params: &'a MarketParams,
    best: Option<&'a engine::uniswap::quoter::BestQuote>,
    ctx: Option<&'a ChainCtx>,
    notional_usd: Option<f64>,
    eth_usd: Option<f64>,
    gas_price_wei: U256,
    gas_price_known: bool,
    l1_base_fee: Option<U256>,
    quote_age_ms: Option<i64>,
    /// Mid tham chiếu ĐÃ QUY VỀ ĐƠN VỊ CỦA QUOTE (`1 / giá ETH` cho vế USD₮0 → WETH).
    mid_exec_price: Option<f64>,
    notes: Vec<String>,
}

/// Khối §10 — chi tiết MỘT lệnh swap. Thiếu nguồn ⇒ `available = false` + `reason` (KHÔNG bịa số).
fn swap_detail(input: SwapInput<'_>) -> Value {
    let SwapInput {
        params,
        best,
        ctx,
        notional_usd,
        eth_usd,
        gas_price_wei,
        gas_price_known,
        l1_base_fee,
        quote_age_ms,
        mid_exec_price,
        mut notes,
    } = input;

    let side = ctx
        .map(|c| format!("{}/{}", c.token_usd.symbol, c.token_eth.symbol))
        .unwrap_or_else(|| "—".to_string());
    let notional_source = "MIN_ORDER_USD (.env) — cỡ lệnh bot sẽ dùng";

    let (Some(best), Some(notional), Some(eth), true) =
        (best, notional_usd, eth_usd, gas_price_known)
    else {
        notes.push(
            "swap: thiếu pool chọn được / cỡ lệnh (MIN_ORDER_USD) / giá ETH (feed) / giá gas (chain) ⇒ bảng chi tiết để trống, KHÔNG dựng số từ dữ liệu thiếu"
                .to_string(),
        );
        return json!({
            "available": false,
            "reason": "cần: pool (QuoterV2) + MIN_ORDER_USD + giá ETH (feed 2 nguồn) + eth_gasPrice (chain)",
            "side": side,
            "notionalUsd": notional_usd,
            "notionalSource": notional_source,
            "amountIn": null, "amountOut": null, "amountOutMinimum": null,
            "decimalsIn": ctx.map(|c| c.token_usd.decimals),
            "decimalsOut": ctx.map(|c| c.token_eth.decimals),
            "poolFeeBps": null, "priceImpactBps": null,
            "gasUsd": null, "gasBps": null, "gasUnits": null,
            "l1FeeUsd": null, "l1BaseFeeWei": null,
            "slippageBps": null, "maxSlippageBps": null,
            "feedQuoteDeviationBps": null, "maxFeedQuoteDeviationBps": params.cap_bps as i64,
            "requiredTargetBps": null, "plannedTargetBps": null,
            "plannedTargetSource": "chưa có nến/ATR ⇒ không tính được biên độ lưới (nợ P9-5)",
            "atrPct": null,
            "quoteAgeMs": quote_age_ms, "maxQuoteAgeMs": params.max_quote_age_ms,
            "totalCostBps": null, "totalCostUsd": null, "expectedNetPnlUsd": null,
            "simulation": { "attempted": false, "ok": null, "code": null },
            "costModel": COST_MODEL,
            "source": SWAP_SOURCE,
            "notes": notes,
        });
    };

    let gas_units = u256_to_u128(best.gas_estimate);
    let l1_base = l1_base_fee.map(u256_to_u128);
    let gas_usd = engine::gas::swap_cost_usd(
        gas_units,
        u256_to_u128(gas_price_wei),
        eth,
        None,
        l1_base,
        None,
    );
    let l1_usd =
        l1_base.map(|base| engine::gas::l1_fee_usd(engine::gas::L1_GAS_UNITS_PER_SWAP, base, eth));
    if l1_usd.is_none() {
        notes.push(
            "phí L1: chưa đọc được ArbGasInfo ⇒ `gasUsd` là CẬN DƯỚI (chưa gồm phí L1)".to_string(),
        );
    }
    let gas_bps = engine::economics::gas_bps_of_notional(gas_usd, notional);
    let fee_bps = best.fee as f64 / 100.0;

    // §61 (ĐÚNG oracle `market.ts:268-290,576`): `costBps` CÓ DẤU so với mid (đơn vị của quote) ⇒
    // `deviationBps = |costBps|`, `priceImpactBps = max(0, deviation − fee/2)`,
    // `entryQuoteCostBps = priceImpactBps + fee/2`. Mid phải CÙNG ĐƠN VỊ với giá quote (`1/giá ETH`).
    let cost_bps = cost_vs_mid_bps(&best.exec_price, mid_exec_price);
    let deviation_bps = cost_bps.map(f64::abs);
    let impact_bps = deviation_bps.map(|deviation| (deviation - fee_bps / 2.0).max(0.0));
    let entry_quote_cost_bps = impact_bps
        .map(|impact| impact + fee_bps / 2.0)
        .unwrap_or(fee_bps);
    if mid_exec_price.is_none() {
        notes.push(
            "entryQuoteCostBps: chưa có mid tham chiếu (feed chết) ⇒ dùng CHÍNH phí pool làm cận dưới của chi phí vào"
                .to_string(),
        );
    }

    let approval_gas_usd =
        engine::gas::gas_per_swap_usd(params.approval_gas_units, u256_to_u128(gas_price_wei), eth);
    let cost = engine::economics::RoundTripCostInput {
        entry_quote_cost_bps,
        exit_cost_margin_bps: params.exit_cost_margin_bps,
        gas_usd_entry: gas_usd,
        gas_usd_exit: gas_usd,
        notional_usd: notional,
        setup_gas_usd: Some(approval_gas_usd),
        setup_amortize_cycles: Some(params.setup_amortization_trades),
        // Khối này KHÔNG đọc allowance ⇒ không coi là "đã approve" (fail-closed: vẫn tính setup).
        approvals_done: None,
    };
    let total_cost_bps = engine::economics::round_trip_cost_bps(cost);
    let required_bps =
        engine::economics::required_target_bps(engine::economics::RequiredTargetInput {
            cost,
            cost_safety_mult: params.cost_safety_mult,
            min_net_profit_bps: params.min_net_profit_bps,
        });

    notes.push(
        "kế hoạch `plannedTargetBps`: chưa có nến/ATR trong tiến trình dashboard ⇒ không so được với ngưỡng cần (nợ P9-5)"
            .to_string(),
    );
    notes.push(
        "mô phỏng: P9-4 KHÔNG gọi `simulate` (không ký/không phát) ⇒ `simulation.attempted = false`".to_string(),
    );

    json!({
        "available": true,
        "reason": null,
        "side": side,
        "notionalUsd": notional,
        "notionalSource": notional_source,
        "amountIn": best.amount_in.to_string(),
        "amountOut": best.amount_out.to_string(),
        "amountOutMinimum": compute_amount_out_minimum(best.amount_out, params.slippage_bps)
            .map(|v| v.to_string())
            .ok(),
        "decimalsIn": ctx.map(|c| c.token_usd.decimals),
        "decimalsOut": ctx.map(|c| c.token_eth.decimals),
        "poolFeeBps": fee_bps,
        "priceImpactBps": impact_bps,
        "gasUsd": gas_usd,
        "gasBps": gas_bps,
        "gasUnits": best.gas_estimate.to_string(),
        "l1FeeUsd": l1_usd,
        "l1BaseFeeWei": l1_base_fee.map(|v| v.to_string()),
        "slippageBps": params.slippage_bps,
        "maxSlippageBps": params.max_slippage_bps,
        "feedQuoteDeviationBps": deviation_bps,
        "maxFeedQuoteDeviationBps": params.cap_bps as i64,
        "requiredTargetBps": required_bps,
        "plannedTargetBps": null,
        "plannedTargetSource": "chưa có nến/ATR ⇒ không tính được biên độ lưới (nợ P9-5)",
        "atrPct": null,
        "quoteAgeMs": quote_age_ms,
        "maxQuoteAgeMs": params.max_quote_age_ms,
        "totalCostBps": total_cost_bps,
        "totalCostUsd": total_cost_bps / 10_000.0 * notional,
        "expectedNetPnlUsd": null,
        "simulation": { "attempted": false, "ok": null, "code": null },
        "costModel": COST_MODEL,
        "source": SWAP_SOURCE,
        "notes": notes,
    })
}

/// Gom `notes` của mọi khối vào `notes` gốc (mỗi dòng có nhãn khối) — người vận hành đọc được LÝ DO
/// của mọi trường `null` mà không phải mở từng khối.
fn merge_block_notes(
    latency: &Value,
    pool: &Value,
    prices: &Value,
    volume: &Value,
    liquidity: &Value,
    swap: &Value,
) -> Vec<String> {
    let mut out = Vec::new();
    for (label, block) in [
        ("độ trễ", latency),
        ("pool", pool),
        ("giá", prices),
        ("KL24h", volume),
        ("thanh khoản", liquidity),
        ("swap", swap),
    ] {
        if let Some(notes) = block.get("notes").and_then(Value::as_array) {
            for note in notes {
                if let Some(text) = note.as_str() {
                    out.push(format!("{label}: {text}"));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::{test_state, ENV_TEXT};

    /// Đọc allowlist THẬT của dự án (chỉ đọc) — bản Rust phải nuốt được file thật.
    #[test]
    fn allowlist_that_doc_du_token_va_chon_duoc_cap() {
        let state = test_state();
        let specs = token_specs_of(&state).expect("allowlist thật phải đọc được");
        assert!(
            specs
                .iter()
                .any(|s| s.key == "WETH" && matches!(s.pricing, Pricing::Eth)),
            "phải có WETH pricing=eth: {specs:?}"
        );
        assert!(
            specs
                .iter()
                .any(|s| s.key == "USDT0" && matches!(s.pricing, Pricing::Usd) && s.tradable),
            "phải có USDT0 pricing=usd tradable"
        );
        let (usd, eth) = pair_of(&specs).expect("phải chọn được cặp usd/eth");
        assert_eq!(usd.key, "USDT0");
        assert_eq!(eth.key, "WETH");
        assert_eq!(usd.decimals, 6);
        assert_eq!(eth.decimals, 18);
        assert_eq!(
            specs.iter().find(|s| s.key == "USDC").map(|s| s.tradable),
            Some(false),
            "USDC trong allowlist là tradable=false ⇒ không được chọn làm vế cặp"
        );
    }

    #[test]
    fn allowlist_mac_dinh_nam_canh_file_env() {
        let env = std::collections::BTreeMap::new();
        let path = allowlist_path(&env, Path::new("argx"));
        assert_eq!(
            path,
            PathBuf::from("argx/config/allowlist.arbitrum.json"),
            "mặc định phải nằm cạnh .env (không phụ thuộc cwd)"
        );
    }

    #[test]
    fn tham_so_doc_dung_tu_env() {
        let state = test_state();
        let params = market_params(&state);
        assert_eq!(params.cap_bps, 100.0);
        assert_eq!(params.max_quote_age_ms, 5_000);
        assert_eq!(params.slippage_bps, 50);
        assert_eq!(params.max_slippage_bps, 100);
        assert_eq!(params.min_order_usd, Some(3.0));
        assert_eq!(params.exit_cost_margin_bps, 10.0);
        assert_eq!(params.cost_safety_mult, 1.5);
        assert_eq!(params.min_net_profit_bps, 30.0);
        assert_eq!(params.setup_amortization_trades, 10.0);
        assert_eq!(params.approval_gas_units, APPROVAL_GAS_UNITS_DEFAULT);
        assert!(
            !ENV_TEXT.contains("APPROVAL_GAS_UNITS"),
            "test này phải đi qua NHÁNH MẶC ĐỊNH (env không khai)"
        );
    }

    #[test]
    fn thieu_env_thi_notes_noi_ro_chu_khong_im_lang() {
        let state = test_state();
        let params = market_params(&state);
        assert!(
            params
                .notes
                .iter()
                .any(|n| n.contains("APPROVAL_GAS_UNITS")),
            "mặc định phải được nói rõ trong notes: {:?}",
            params.notes
        );
    }

    /// RĂNG (SPEC §1): kênh đo được 0 ms ⇒ `ms = null` + lý do, KHÔNG hiện `0` như một số đo.
    #[test]
    fn do_duoi_do_phan_giai_dong_ho_thi_ms_null_kem_ly_do() {
        let timed = Timed::measure("kênh giả", 1_000, || Ok::<u8, String>(1));
        assert_eq!(timed.ms, None, "0 ms không được hiện như một số đo");
        assert!(timed.reason.as_deref().unwrap_or_default().contains("0 ms"));
        assert_eq!(timed.reading()["ms"], Value::Null);

        let unavailable = Timed::<u8>::unavailable("kênh giả", "chain không dùng được", 1_000);
        assert_eq!(unavailable.ms, None);
        assert!(unavailable.value.is_err());
    }

    #[test]
    fn doi_u256_sang_u128_va_f64_khong_panic() {
        assert_eq!(u256_to_u128(U256::from(94_169u64)), 94_169);
        assert!((u256_to_f64(U256::from(1_000_000u64)) - 1_000_000.0).abs() < f64::EPSILON);
        assert_eq!(
            u256_to_u128(U256::MAX),
            u128::MAX,
            "tràn ⇒ bão hoà, không panic"
        );
    }

    /// Chi phí gas quy ra đơn vị token RA: phải KHỚP công thức `pickBestQuoteNet` (không lệch một bản).
    #[test]
    fn net_out_cua_ung_vien_tru_dung_chi_phi_gas() {
        let gas_price = U256::from(20_000_000u64); // 0,02 gwei (số đo thật)
        let eth_usd_value = 2_714.4_f64;
        let eth_usd = Some(eth_usd_value);
        let tier = TierQuote {
            fee: 500,
            pool: Address::ZERO,
            amount_in: U256::from(3_000_000u64),
            amount_out: U256::from(1_000_000_000_000_000u64),
            gas_estimate: U256::from(94_169u64),
            ticks_crossed: 1,
        };
        let candidate = pool_candidate(&tier, None, gas_price, eth_usd, Some(500), 6, 18);
        let net = candidate["netOutRaw"]
            .as_str()
            .unwrap()
            .parse::<f64>()
            .unwrap();
        let gas_usd = gas_cost_usd(tier.gas_estimate, gas_price, eth_usd_value);
        let expected = u256_to_f64(tier.amount_out)
            - u256_to_f64(engine::uniswap::quoter::usd_to_out_units(
                gas_usd,
                eth_usd_value,
                18,
            ));
        assert!(
            (net - expected).abs() < 1e-6,
            "netOutRaw phải = amountOut − gas (đơn vị token ra): {net} vs {expected}"
        );
        assert_eq!(candidate["chosen"], Value::Bool(true));
        assert!((candidate["feeBps"].as_f64().unwrap() - 5.0).abs() < f64::EPSILON);
    }

    /// RĂNG (lỗi đã xảy ra ở lượt chạy thật): mid tham chiếu phải ở **CÙNG ĐƠN VỊ** với giá quote.
    /// Vế USD₮0 → WETH: `execPrice` = WETH/USD₮0 ⇒ mid đúng = `1/giá ETH`, KHÔNG phải `giá ETH` (USD/ETH).
    #[test]
    fn cost_bps_phai_dung_don_vi_cua_gia_quote() {
        let exec = "0.000409749662102176"; // WETH trên 1 USD₮0 (số THẬT từ QuoterV2, lượt chạy 21/10)
        let eth_usd = 2444.175_f64;

        let correct = cost_vs_mid_bps(exec, Some(1.0 / eth_usd)).expect("phải tính được");
        assert!(
            correct.abs() < 50.0,
            "mid CÙNG ĐƠN VỊ ⇒ chi phí phải nhỏ (vài bps): {correct}"
        );

        let wrong = cost_vs_mid_bps(exec, Some(eth_usd)).expect("phải tính được");
        assert!(
            (wrong + 9_999.998_323_566_593).abs() < 0.01,
            "mid SAI ĐƠN VỊ (giá ETH USD/ETH) cho ra ≈ −9999,99 bps — đúng con số vô nghĩa đã thấy: {wrong}"
        );

        assert_eq!(
            cost_vs_mid_bps(exec, None),
            None,
            "thiếu mid ⇒ None, không đoán"
        );
        assert_eq!(
            cost_vs_mid_bps("0", Some(eth_usd)),
            None,
            "giá 0 ⇒ không hữu hạn ⇒ None"
        );
    }

    /// `priceImpactBps = max(0, |costBps| − fee/2)` — công thức §61 của oracle, KHÔNG được âm.
    #[test]
    fn price_impact_bang_deviation_tru_nua_phi_pool_va_khong_am() {
        let fee_bps = 1.0_f64; // pool 0,01%
        let deviation = 0.0001_f64;
        let impact = (deviation - fee_bps / 2.0).max(0.0);
        assert_eq!(
            impact, 0.0,
            "lệch nhỏ hơn nửa phí pool ⇒ impact = 0 (không âm)"
        );

        let deviation_big = 30.0_f64;
        let impact_big = (deviation_big - fee_bps / 2.0).max(0.0);
        assert!((impact_big - 29.5).abs() < f64::EPSILON);
        // Chi phí phía VÀO dựng lại từ impact + fee/2 ⇒ bằng đúng |deviation| (một mô hình, không đếm trùng).
        assert!((impact_big + fee_bps / 2.0 - deviation_big).abs() < f64::EPSILON);
    }

    /// `price_of` phải theo `pricing` TƯỜNG MINH, không suy từ symbol (bài học B4).
    #[test]
    fn gia_usd_theo_pricing_tuong_minh() {
        let spec = |key: &str, pricing: Pricing| TokenSpec {
            key: key.to_string(),
            address: Address::ZERO,
            decimals: 18,
            symbol: key.to_string(),
            tradable: true,
            pricing,
        };
        assert_eq!(
            price_of(&spec("USDT0", Pricing::Usd), Some(2_000.0)),
            Some(1.0)
        );
        assert_eq!(
            price_of(&spec("WETH", Pricing::Eth), Some(2_000.0)),
            Some(2_000.0)
        );
        assert_eq!(
            price_of(&spec("WETHFAKE", Pricing::Other), Some(2_000.0)),
            None,
            "pricing=other ⇒ KHÔNG biết giá (không đoán $1)"
        );
    }

    #[tokio::test]
    async fn candles_handler_supports_pair_query_param() {
        use axum::body::{to_bytes, Body};
        use axum::http::{header, Request as HttpRequest, StatusCode};
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use tower::ServiceExt;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            for _ in 0..4 {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    continue;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let target = req.lines().next().unwrap_or("").split_whitespace().nth(1).unwrap_or("/");
                if target == "/__stop" {
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                    break;
                }
                let body = if target.contains("instId=BTC-USDT") {
                    json!({
                        "code": "0",
                        "msg": "",
                        "data": [
                            ["1760003600000", "90000", "91000", "89500", "90500", "10", "0", "0", "1"],
                            ["1760000000000", "89000", "90200", "88800", "90000", "12", "0", "0", "1"]
                        ]
                    })
                    .to_string()
                } else {
                    json!({"error": [], "result": {"XBTUSDT": [
                        [1760000000, "89000", "90200", "88800", "90000", "0", "12", 1],
                        [1760003600, "90000", "91000", "89500", "90500", "0", "10", 1],
                        [1760007200, "90500", "90500", "90500", "90500", "0", "0", 0]
                    ]}})
                    .to_string()
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let mut state = crate::app::test_support::test_state();
        let mut env = (*state.env).clone();
        let base_url = format!("http://{addr}");
        env.insert("OKX_API_BASE".to_string(), base_url.clone());
        env.insert("KRAKEN_API_BASE".to_string(), base_url.clone());
        state.feeds = std::sync::Arc::new(crate::feeds::Feeds::from_env_map(&env).unwrap());
        state.env = std::sync::Arc::new(env);
        let token = state.token.clone();
        let app = crate::app::router(state);

        let resp = app
            .oneshot(
                HttpRequest::builder()
                    .uri("/api/candles?tf=1H&bars=2&pair=BTC-USDT")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["pair"], "BTC-USDT");
        assert_eq!(body["count"], 2);

        if let Ok(mut s) = std::net::TcpStream::connect(addr) {
            let _ = s.write_all(b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        }
        let _ = handle.join();
    }

    #[tokio::test]
    async fn candles_cap_lifted_past_1000_and_solana_market_never_fakes_150() {
        use axum::body::{to_bytes, Body};
        use axum::http::{header, Request as HttpRequest, StatusCode};
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use tower::ServiceExt;

        let hour_ms = 3_600_000_i64;
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        let last_ts = ((now_ms / hour_ms) - 1) * hour_ms;
        let total = 1_900i64;
        let base_ts = last_ts - (total - 1) * hour_ms;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            loop {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    continue;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let target = first_line.split_whitespace().nth(1).unwrap_or("/");
                if target == "/__stop" {
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                    break;
                }
                let body = if target.starts_with("/api/v5/market/candles")
                    || target.starts_with("/api/v5/market/history-candles")
                {
                    let after_ts = target
                        .split("after=")
                        .nth(1)
                        .and_then(|s| s.split('&').next())
                        .and_then(|s| s.parse::<i64>().ok());
                    let max_idx = match after_ts {
                        Some(a) => ((a - base_ts) / hour_ms - 1).clamp(-1, total - 1),
                        None => total - 1,
                    };
                    let mut rows = Vec::new();
                    if max_idx >= 0 {
                        let cnt = 300.min(max_idx + 1);
                        for j in 0..cnt {
                            let idx = max_idx - j;
                            let ts = base_ts + idx * hour_ms;
                            let px = 190.0 + idx as f64 * 0.01;
                            rows.push(json!([ts.to_string(), px.to_string(), (px + 1.0).to_string(), (px - 1.0).to_string(), px.to_string(), "100", "0", "0", "1"]));
                        }
                    }
                    json!({"code": "0", "msg": "", "data": rows}).to_string()
                } else {
                    json!({"error": ["feed_down"]}).to_string()
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let dir = std::env::temp_dir().join(format!("ath-mkt-sol-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let mut state = crate::app::test_support::test_state();
        let mut env = (*state.env).clone();
        let base_url = format!("http://{addr}");
        env.insert("DATA_DIR".to_string(), dir.join("data").display().to_string());
        env.insert("OKX_API_BASE".to_string(), base_url.clone());
        env.insert("KRAKEN_API_BASE".to_string(), base_url);
        state.feeds = std::sync::Arc::new(crate::feeds::Feeds::from_env_map(&env).unwrap());
        state.env = std::sync::Arc::new(env);
        state.solana_allowlist = None;
        let token = state.token.clone();
        let app = crate::app::router(state);

        // /api/candles?bars=1850 returns 1850 bars (old cap was 1000)
        let c_resp = app
            .clone()
            .oneshot(
                HttpRequest::builder()
                    .uri("/api/candles?tf=1H&bars=1850&pair=SOL-USDT")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(c_resp.status(), StatusCode::OK);
        let c_body: Value = serde_json::from_slice(&to_bytes(c_resp.into_body(), 4 * 1024 * 1024).await.unwrap()).unwrap();
        assert_eq!(c_body["count"], 1_850);

        // /api/market?network=solana&pair=SOL-USDT without allowlist/Jupiter returns solanaRoute=null (no $150 fake quote)
        let m_resp = app
            .oneshot(
                HttpRequest::builder()
                    .uri("/api/market?network=solana&pair=SOL-USDT")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(m_resp.status(), StatusCode::OK);
        let m_body: Value = serde_json::from_slice(&to_bytes(m_resp.into_body(), 1024 * 1024).await.unwrap()).unwrap();
        assert_eq!(m_body["network"], "solana");
        assert_eq!(m_body["pair"], "SOL-USDT");
        assert!(m_body["solanaRoute"].is_null());

        if let Ok(mut s) = std::net::TcpStream::connect(addr) {
            let _ = s.write_all(b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        }
        let _ = handle.join();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
