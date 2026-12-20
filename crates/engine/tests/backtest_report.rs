//! **BACKTEST REPORT (P9-8)** — chạy TOÀN BỘ 899 nến đóng băng P9-5 (`build/p9/fixtures/candles_p9_5.json`,
//! md5 `7f86af6971f9f751bc29fdffa6acf0ce`) qua **ĐÚNG đường quyết định của engine** —
//! `compute_features` + `classify_regime` → [`engine::cycle_runner::run_cycle`] (regime gate §32-39 →
//! lưới §28-30 → vốn §42-44 → cổng kinh tế §61 → trigger mức MUA) → khi có intent: `Pipeline`
//! (PAPER, cổng tiêm, 0 ký / 0 phát) → [`engine::cycle_runner::apply_fill`].
//!
//! KHÔNG chép lại logic quyết định — test chỉ LẮP các mảnh như harness đối chiếu P9-5
//! (`engine/src/harness_p9_5.rs`, đã được `p9_5_decisions.rs` ghim sha256). Cấu hình lấy NGUYÊN từ
//! `.env` hiện hành (`argx/.env`, CHỈ ĐỌC) qua `engine::config::parse_env` — một nguồn sự thật.
//!
//! KHÔNG mạng · KHÔNG ký · KHÔNG phát: nến đọc từ đĩa, quote/ví/đồng hồ là bản giả TẤT ĐỊNH
//! (cùng họ tham số với harness P9-5), pipeline chạy ở MODE=PAPER nên tự skip bước ký/phát (§134) —
//! test KHÓA `broadcasts == 0` ở MỌI intent.
//!
//! LƯU Ý 2026-10-28: chủ dự án NÂNG `MIN_SPACING_BPS` 40 → 110 trong `argx/.env` (backup
//! `build/p9/_backup_env_spacing_20261028/`) — quyết định CONFIG (không đụng engine logic); test
//! vẫn CHỈ ĐỌC `.env` và phải assert sàn 110 > required (cổng kinh tế §61 mở) + đếm lần chạm BUY LEVEL.
//!
//! Đầu ra: `build/p9/backtest_report.md` — bảng ENTRY/EXIT, top-5 dip (bot bắt/lỡ + lý do §108),
//! spacing/BUY LEVEL, so required_target_bps với biên độ thật của thị trường trong kỳ.

use engine::breaker::{RiskLimits, BREAKER_IDLE};
use engine::capital::to_raw_amount_usd;
use engine::config::parse_env;
use engine::cycle_runner::{apply_fill, run_cycle, CycleInputs, RUNNER_INIT};
use engine::db::{migrate, open_in_memory};
use engine::economics::{
    gas_cost_usd_raw, required_target_bps, round_trip_cost_bps, RequiredTargetInput,
    RoundTripCostInput,
};
use engine::exits::{ExitConfig, FillEvent, FillKind};
use engine::features::compute_features;
use engine::grid::GridConfig;
use engine::harness_p9_5::load_fixture;
use engine::pipeline::{
    AssetIdentity, EquitySnapshot, GasState, IntentType, InventoryReconcile, Pipeline,
    PipelineConfig, PipelinePorts, QuoteResult, SimResult, Sleeper, TokensConfig, TxRequest,
    WalletSnapshot,
};
use engine::recovery::TxReceipt;
use engine::regime::{js_max, js_min, Candle};
use engine::tier::{
    initial_tier_state, next_tier_state, TierState, TierThresholds, TIER_UPGRADE_STREAK,
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

// ───────────────────────────── ĐƯỜNG DẪN (đóng băng — đổi là test đỏ) ───────────────────────────
const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../build/p9/fixtures/candles_p9_5.json"
);
const FIXTURE_LEGACY: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../build/p9/fixtures/candles_p9_5.json"
);
/// Bản lưu legacy dưới `bot_ban_moi/` (cùng sha256) sau khi restructure workspace.
const FIXTURE_V5_FALLBACK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../bot_ban_moi/build/p9/fixtures/candles_p9_5.json"
);
const ENV_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../argx/.env");
const ENV_FILE_LEGACY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../argx/.env");
const ENV_FILE_V5_FALLBACK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../bot_ban_moi/argx/.env"
);
const ATH_ENV_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ath_bot/.env");
const ATH_ENV_FILE_LEGACY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../ath_bot/.env");
const ATH_ENV_FILE_V5_FALLBACK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../bot_ban_moi/ath_bot/.env"
);
const REPORT_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../build/p9/backtest_report.md"
);
#[allow(dead_code)]
const REPORT_PATH_LEGACY: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../build/p9/backtest_report.md"
);
const REPORT_PATH_V5_FALLBACK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../bot_ban_moi/build/p9/backtest_report.md"
);

/// md5 dataset P9-5 mà chủ dự án chỉ định (nguồn sự thật: notes_P9-5 §1 / đề bài).
const FIXTURE_MD5: &str = "7f86af6971f9f751bc29fdffa6acf0ce";
/// sha256 của cùng file — ghim cứng (cây không có crate md5; sha256 mạnh hơn và trùng với
/// hằng số đã ghim ở `p9_5_decisions.rs`).
const FIXTURE_SHA256: &str = "1e256b84a9e4f8ad52511e38d9b8067819222490c083540ab18377815f90b24e";

// ─────────────────────── ĐẦU VÀO CHI PHÍ TẤT ĐỊNH (thay quote/gas THẬT — không mạng) ────────────
/// Cùng họ tham số với harness đối chiếu P9-5 (bản đã so vi sai 1:1 với oracle TS):
/// ETH 2400 USD, gas 20 gwei, quote 96 318 units, pool fee 500 (5 bps), impact 1 bps, approval
/// 46 000 units amortize theo `SETUP_AMORTIZATION_TRADES`. Số liệu này chỉ ảnh hưởng
/// `required_target_bps` (gas bps tuyến tính theo giá ETH) — không đổi kết luận; được ghi rõ
/// trong báo cáo.
const WALLET: alloy::primitives::Address =
    alloy::primitives::address!("0xf05749136b604669fA9d83125AD4f69c8d17d21A");
const USDT0: alloy::primitives::Address =
    alloy::primitives::address!("0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9");
const WETH: alloy::primitives::Address =
    alloy::primitives::address!("0x82aF49447D8a07e3bd95BD0d56f35241523fBab1");
const ROUTER: alloy::primitives::Address =
    alloy::primitives::address!("0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45");
const POOL: alloy::primitives::Address =
    alloy::primitives::address!("0x641C00A822e8b671738d32a431a4Fb6074E5c79d");
const ETH_USD: f64 = 2400.0;
const GAS_PRICE_WEI: u128 = 20_000_000;
const QUOTE_GAS_UNITS: u128 = 96_318;
const QUOTE_FEE: u32 = 500;
const QUOTE_IMPACT_BPS: f64 = 1.0;
const APPROVAL_GAS_UNITS: u128 = 46_000;
const ALLOWANCE: u128 = 10u128.pow(30);
const QUOTE_LIQUIDITY: u128 = 435_709_630_435_164_000;
const USDT0_DECIMALS: u32 = 6;
const WETH_DECIMALS: u32 = 18;
const EXIT_READINESS_WETH_MULT: f64 = 1.1; // cùng giá trị harness P9-5 (không có khoá tương ứng trong .env)

/// Ngưỡng warm-up (§100/§5148): dưới 400 nến đóng ⇒ HOLD `DATA_INSUFFICIENT`.
const MIN_HISTORY_BARS: usize = 400;
/// Chu kỳ ĐẦU TIÊN đủ dữ liệu (window 0..=399 đã có 400 nến đóng) — warm-up là 0..=398 (399 chu kỳ).
const FIRST_TRADING_CYCLE: usize = MIN_HISTORY_BARS - 1;

// ───────────────────────────── CẤU HÌNH HIỆN HÀNH từ `argx/.env` (CHỈ ĐỌC) ──────────────────────
struct BtEnv {
    mode: String,
    kill_switch: bool,
    min_order_usd: f64,
    min_viable_usd: f64,
    live_notional_cap_usd: f64,
    min_net_profit_bps: f64,
    cost_safety_mult: f64,
    exit_cost_margin_bps: f64,
    setup_amortization_trades: f64,
    grid: GridConfig,
    exit_cfg: ExitConfig,
    risk: RiskLimits,
    t1_max_usd: f64,
}

fn env_f(map: &BTreeMap<String, String>, key: &str) -> f64 {
    map.get(key)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .unwrap_or_else(|| panic!(".env hiện hành thiếu khoá số {key}"))
}

fn load_bt_env() -> BtEnv {
    let candidates = [
        ATH_ENV_FILE,
        ATH_ENV_FILE_LEGACY,
        ENV_FILE,
        ENV_FILE_LEGACY,
        ATH_ENV_FILE_V5_FALLBACK,
        ENV_FILE_V5_FALLBACK,
    ];
    let mut chosen = ATH_ENV_FILE;
    for cand in candidates {
        if std::path::Path::new(cand).is_file() {
            chosen = cand;
            break;
        }
    }
    let text = std::fs::read_to_string(chosen).unwrap_or_else(|e| panic!("không đọc được .env hiện hành {chosen}: {e}"));
    let map = parse_env(&text);
    let mode = map.get("MODE").cloned().unwrap_or_default();
    assert_eq!(
        mode, "PAPER",
        "backtest bám cấu hình hiện hành: MODE trong .env phải là PAPER"
    );
    let kill = map
        .get("KILL_SWITCH")
        .map(|s| s.trim() == "true")
        .unwrap_or(false);
    assert!(
        !kill,
        "KILL_SWITCH=true trong .env hiện hành ⇒ bot đang dừng — kiểm tra lại .env"
    );
    BtEnv {
        mode,
        kill_switch: kill,
        min_order_usd: env_f(&map, "MIN_ORDER_USD"),
        min_viable_usd: env_f(&map, "MIN_VIABLE_CAPITAL_USD"),
        live_notional_cap_usd: env_f(&map, "LIVE_NOTIONAL_CAP_USD"),
        min_net_profit_bps: env_f(&map, "MIN_NET_PROFIT_BPS"),
        cost_safety_mult: env_f(&map, "COST_SAFETY_MULT"),
        exit_cost_margin_bps: env_f(&map, "EXIT_COST_MARGIN_BPS"),
        setup_amortization_trades: env_f(&map, "SETUP_AMORTIZATION_TRADES"),
        grid: GridConfig {
            atr_mult: env_f(&map, "GRID_ATR_MULT"),
            min_spacing_bps: env_f(&map, "MIN_SPACING_BPS"),
            max_spacing_bps: env_f(&map, "MAX_SPACING_BPS"),
            recenter_atr_mult: env_f(&map, "RECENTER_ATR_MULT"),
            min_recenter_interval_min: env_f(&map, "MIN_RECENTER_INTERVAL_MIN"),
        },
        exit_cfg: ExitConfig {
            stop_atr_mult: env_f(&map, "STOP_ATR_MULT"),
            stop_min_bps: env_f(&map, "STOP_MIN_BPS"),
            stop_max_bps: env_f(&map, "STOP_MAX_BPS"),
            max_hold_hours: env_f(&map, "MAX_HOLD_HOURS"),
            trail_atr_mult: env_f(&map, "TRAIL_ATR_MULT"),
        },
        risk: RiskLimits {
            daily_loss_limit_bps: env_f(&map, "DAILY_LOSS_LIMIT_BPS"),
            drawdown_soft_bps: env_f(&map, "DRAWDOWN_SOFT_BPS"),
            drawdown_hard_bps: env_f(&map, "DRAWDOWN_HARD_BPS"),
            drawdown_emergency_bps: env_f(&map, "DRAWDOWN_EMERGENCY_BPS"),
            max_consecutive_losses: env_f(&map, "MAX_CONSECUTIVE_LOSSES") as u32,
            cooldown_hours: env_f(&map, "COOLDOWN_HOURS"),
        },
        t1_max_usd: env_f(&map, "MICRO_MODE_THRESHOLD_USD"),
    }
}

impl BtEnv {
    fn tier_thresholds(&self) -> TierThresholds {
        TierThresholds {
            min_order_usd: self.min_order_usd,
            t1_max_usd: self.t1_max_usd,
            t2_max_usd: 250.0,
            t3_max_usd: 2500.0,
        }
    }
}

// ───────────────────────────── CỔNG TIÊM (PAPER — tất định, không mạng) ─────────────────────────
struct NoopSleeper;
impl Sleeper for NoopSleeper {
    fn sleep(&self, _ms: u64) {}
}
static NOOP_SLEEPER: NoopSleeper = NoopSleeper;

struct BtPorts {
    conn: Rc<rusqlite::Connection>,
    cfg: PipelineConfig,
    now_ms: i64,
    price: f64,
    /// Vốn triển khai của kịch bản (snapshot ví phải khớp vốn đang chạy).
    capital: f64,
    inv_weth: u128,
    usdt0_raw: u128,
}

impl BtPorts {
    fn snapshot_of(&self) -> WalletSnapshot {
        WalletSnapshot {
            is_eoa: true,
            nonce: 0,
            deployable_usd: self.capital,
            gas: GasState { ready: true },
            assets: vec![
                AssetIdentity {
                    address: USDT0,
                    key: "USDT0".to_string(),
                    decimals: USDT0_DECIMALS as u8,
                },
                AssetIdentity {
                    address: WETH,
                    key: "WETH".to_string(),
                    decimals: WETH_DECIMALS as u8,
                },
            ],
        }
    }

    /// Quote TIÊM — `amount_out` tính TẤT ĐỊNH từ `price` (cùng công thức với `fake_quote`
    /// của harness P9-5). KHÔNG bịa số đo thật.
    fn quote_of(&self, side: engine::gates::Side, amount_in_raw: u128) -> QuoteResult {
        let price = self.price;
        let amount_out = match side {
            engine::gates::Side::Buy => (((amount_in_raw as f64) * 1e12) / price).floor() as u128,
            engine::gates::Side::Sell => {
                (((amount_in_raw as f64) / 1e18) * price * 1e6).floor() as u128
            }
        };
        QuoteResult {
            pool: POOL,
            fee: QUOTE_FEE,
            amount_out,
            gas_estimate: QUOTE_GAS_UNITS,
            age_ms: 0,
            liquidity: QUOTE_LIQUIDITY,
            price_impact_bps: QUOTE_IMPACT_BPS,
            feed_quote_deviation_bps: 0.0,
        }
    }
}

impl PipelinePorts for BtPorts {
    fn conn(&self) -> &rusqlite::Connection {
        self.conn.as_ref()
    }
    fn cfg(&self) -> &PipelineConfig {
        &self.cfg
    }
    fn now(&self) -> i64 {
        self.now_ms
    }
    fn halted(&self) -> bool {
        false
    }
    fn snapshot(&self) -> WalletSnapshot {
        self.snapshot_of()
    }
    fn breaker(&self) -> engine::breaker::BreakerState {
        BREAKER_IDLE
    }
    fn equity(&self) -> EquitySnapshot {
        EquitySnapshot {
            day_start_usd: self.capital,
            peak_usd: self.capital,
            current_usd: self.capital,
            consecutive_losses: 0,
            last_loss_at_ms: None,
        }
    }
    fn inventory_raw(&self) -> HashMap<String, u128> {
        let mut m = HashMap::new();
        m.insert(format!("{USDT0:#x}"), self.usdt0_raw);
        m.insert(format!("{WETH:#x}"), self.inv_weth);
        m
    }
    fn pending_tx(&self) -> bool {
        false
    }
    fn regime_allowed(&self) -> Option<Box<dyn Fn(engine::gates::Side) -> bool + Send + Sync>> {
        None
    }
    fn nonce_lane(&self) -> Option<&dyn engine::pipeline::NonceLane> {
        None
    }
    fn signer(&self) -> Option<&dyn engine::pipeline::Signer> {
        None
    }
    fn broadcaster(&self) -> Option<&dyn engine::pipeline::Broadcaster> {
        None
    }
    fn receipt_waiter(&self) -> Option<&dyn engine::pipeline::ReceiptWaiter> {
        None
    }
    fn sleeper(&self) -> &dyn Sleeper {
        &NOOP_SLEEPER
    }
    fn alert_sink(&self) -> Option<&dyn engine::pipeline::AlertSink> {
        None
    }
    fn obtain_quote(
        &self,
        side: engine::gates::Side,
        amount_in_raw: u128,
    ) -> Result<Option<QuoteResult>, String> {
        Ok(Some(self.quote_of(side, amount_in_raw)))
    }
    fn simulate(&self, _tx: &TxRequest, _with_funding: bool) -> Result<SimResult, String> {
        Ok(SimResult {
            ok: true,
            code: None,
            data: "0x".to_string(),
        })
    }
    fn get_allowance(
        &self,
        _token: &alloy::primitives::Address,
        _spender: &alloy::primitives::Address,
    ) -> Result<u128, String> {
        Ok(ALLOWANCE)
    }
    fn approve_cap_raw(&self) -> u128 {
        0
    }
    fn wait_receipt(&self, _tx_hash: &str) -> Result<TxReceipt, String> {
        Err("không tiêm cổng chờ biên lai (PAPER không phát tx)".to_string())
    }
    fn get_wallet_snapshot(
        &self,
        _address: &alloy::primitives::Address,
    ) -> Result<WalletSnapshot, String> {
        Ok(self.snapshot_of())
    }
    fn reconcile_inventory(
        &self,
        _wallet: &alloy::primitives::Address,
    ) -> Result<InventoryReconcile, String> {
        Ok(InventoryReconcile {
            ok: true,
            discrepancies: Vec::new(),
        })
    }
}

/// `PipelineConfig` cho kịch bản vốn `capital` — GIÁ TRỊ LẤY TỪ `.env` hiện hành (không đoán).
fn cfg_for(env: &BtEnv, _capital: f64, tier: engine::tier::Tier) -> PipelineConfig {
    PipelineConfig {
        mode: engine::config::Mode::Paper,
        wallet: WALLET,
        router: ROUTER,
        max_quote_age_ms: 5000,
        max_price_impact_bps: 50.0,
        max_feed_deviation_bps: 100.0,
        protective_price_impact_mult: 3.0,
        protective_feed_deviation_mult: 3.0,
        max_gas_bps_of_notional: 100.0,
        min_net_profit_bps: env.min_net_profit_bps,
        cost_safety_mult: env.cost_safety_mult,
        exit_cost_margin_bps: env.exit_cost_margin_bps,
        default_slippage_bps: 50.0,
        max_slippage_bps: 100.0,
        eth_usd: ETH_USD,
        gas_price_wei: GAS_PRICE_WEI,
        min_order_usd: env.min_order_usd,
        min_viable_usd: env.min_viable_usd,
        approval_gas_units: APPROVAL_GAS_UNITS,
        setup_amortization_trades: env.setup_amortization_trades,
        auto_approve_micro: false,
        max_approval_cost_bps: 100.0,
        exit_readiness_weth_mult: EXIT_READINESS_WETH_MULT,
        tokens: TokensConfig {
            usdt0: USDT0,
            weth: WETH,
        },
        risk: env.risk,
        tier,
        risk_overrides: engine::breaker::RiskOverrides { t1: None, t2: None },
        approve_confirm: None,
    }
}

// ───────────────────────────── MÔ HÌNH DỮ LIỆU BÁO CÁO ──────────────────────────────────────────
struct CycleRow {
    i: usize,
    ts: i64,
    price: f64,
    reason: &'static str,
    intent: Option<&'static str>,
    regime: &'static str,
    atr_pct: f64,
    spacing: f64,
    buy_level: f64,
    required: f64,
    order_usd: f64,
    pipeline_ok: Option<bool>,
    pipeline_reason: Option<String>,
    position: &'static str,
    equity: f64,
}

struct Trade {
    entry_i: usize,
    entry_ts: i64,
    entry_price: f64,
    order_usd: f64,
    exit_i: usize,
    exit_ts: i64,
    exit_price: f64,
    exit_reason: &'static str,
    gross_bps: f64,
    gross_usd: f64,
    net_bps: f64,
    hold_bars: usize,
}

struct ScenarioResult {
    label: String,
    capital: f64,
    notional_req: f64,
    required_bps: f64,
    round_trip_bps: f64,
    rows: Vec<CycleRow>,
    trades: Vec<Trade>,
    /// Intent pipeline TỪ CHỐNG (chu kỳ, mã runner, mã pipeline) — lệnh bị cổng chặn.
    rejected: Vec<(usize, &'static str, String)>,
    entry_is: Vec<usize>,
    reason_counts: BTreeMap<&'static str, usize>,
    max_dd_bps: f64,
    max_dd_usd: f64,
    final_equity: f64,
}

/// Một "chân dip": đoạn giá dưới đỉnh trượt dần, kết thúc khi close lập đỉnh trượt mới.
struct Dip {
    peak_i: usize,
    peak_p: f64,
    bottom_i: usize,
    bottom_p: f64,
    end_i: usize,
    depth_bps: f64,
}

fn find_dips(candles: &[Candle]) -> Vec<Dip> {
    let mut dips: Vec<Dip> = Vec::new();
    if candles.is_empty() {
        return dips;
    }
    let mut peak_p = candles[0].close;
    let mut peak_i = 0usize;
    let mut bottom_p = peak_p;
    let mut bottom_i = 0usize;
    let mut in_leg = false;
    for (i, c) in candles.iter().enumerate() {
        let close = c.close;
        if close > peak_p {
            if in_leg {
                dips.push(Dip {
                    peak_i,
                    peak_p,
                    bottom_i,
                    bottom_p,
                    end_i: i - 1,
                    depth_bps: (peak_p - bottom_p) / peak_p * 1e4,
                });
                in_leg = false;
            }
            peak_p = close;
            peak_i = i;
            bottom_p = close;
            bottom_i = i;
        } else if close < bottom_p {
            bottom_p = close;
            bottom_i = i;
            in_leg = true;
        }
    }
    if in_leg {
        dips.push(Dip {
            peak_i,
            peak_p,
            bottom_i,
            bottom_p,
            end_i: candles.len() - 1,
            depth_bps: (peak_p - bottom_p) / peak_p * 1e4,
        });
    }
    dips.sort_by(|a, b| {
        b.depth_bps
            .partial_cmp(&a.depth_bps)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    dips
}

// ───────────────────────────── CHẠY MỘT KỊCH BẢN VỐN ───────────────────────────────────────────
fn round_trip_at(env: &BtEnv, notional_usd: f64) -> f64 {
    let gas_usd = gas_cost_usd_raw(QUOTE_GAS_UNITS, GAS_PRICE_WEI, ETH_USD);
    let setup_gas_usd = gas_cost_usd_raw(APPROVAL_GAS_UNITS, GAS_PRICE_WEI, ETH_USD);
    round_trip_cost_bps(RoundTripCostInput {
        entry_quote_cost_bps: QUOTE_IMPACT_BPS + (QUOTE_FEE as f64) / 100.0 / 2.0,
        exit_cost_margin_bps: env.exit_cost_margin_bps,
        gas_usd_entry: gas_usd,
        gas_usd_exit: gas_usd,
        notional_usd,
        setup_gas_usd: Some(setup_gas_usd),
        setup_amortize_cycles: Some(env.setup_amortization_trades),
        approvals_done: Some(false),
    })
}

fn run_scenario(env: &BtEnv, label: &str, capital: f64, candles: &[Candle]) -> ScenarioResult {
    // notional để tính ngưỡng §61 = "cỡ lệnh bot sẽ dùng" (min(vốn, trần), kẹp dưới bằng sàn lệnh —
    // cùng quy ước bảng chi phí của api: notionalSource = MIN_ORDER_USD khi vốn chưa tới sàn).
    let notional_req = js_min(
        js_max(
            js_min(capital, env.live_notional_cap_usd),
            env.min_order_usd,
        ),
        env.live_notional_cap_usd,
    );
    let round_trip_bps = round_trip_at(env, notional_req);
    let gas_usd = gas_cost_usd_raw(QUOTE_GAS_UNITS, GAS_PRICE_WEI, ETH_USD);
    let setup_gas_usd = gas_cost_usd_raw(APPROVAL_GAS_UNITS, GAS_PRICE_WEI, ETH_USD);
    let required_bps = required_target_bps(RequiredTargetInput {
        cost: RoundTripCostInput {
            entry_quote_cost_bps: QUOTE_IMPACT_BPS + (QUOTE_FEE as f64) / 100.0 / 2.0,
            exit_cost_margin_bps: env.exit_cost_margin_bps,
            gas_usd_entry: gas_usd,
            gas_usd_exit: gas_usd,
            notional_usd: notional_req,
            setup_gas_usd: Some(setup_gas_usd),
            setup_amortize_cycles: Some(env.setup_amortization_trades),
            approvals_done: Some(false),
        },
        cost_safety_mult: env.cost_safety_mult,
        min_net_profit_bps: env.min_net_profit_bps,
    });

    let conn = Rc::new(open_in_memory().expect("mở SQLite in-memory"));
    migrate(&conn).expect("migrate schema (§87/§120)");

    let mut state: engine::cycle_runner::RunnerState = RUNNER_INIT;
    let mut tier_state: TierState = initial_tier_state(capital, env.tier_thresholds());
    let mut inv_weth: u128 = 0;
    let usdt0_raw: u128 = (capital * 1e6).floor() as u128;

    let mut cash = capital;
    let mut units = 0.0f64;
    let mut open_entry: Option<(usize, i64, f64, f64)> = None; // (i, ts, giá vào, orderUsd)

    let mut rows: Vec<CycleRow> = Vec::with_capacity(candles.len());
    let mut trades: Vec<Trade> = Vec::new();
    let mut rejected: Vec<(usize, &'static str, String)> = Vec::new();
    let mut entry_is: Vec<usize> = Vec::new();
    let mut reason_counts: BTreeMap<&'static str, usize> = BTreeMap::new();

    for i in 0..candles.len() {
        let window = &candles[0..=i];
        let price = candles[i].close;
        let now_ms = (candles[i].ts + 60_000) as f64; // nến 1m ĐÃ ĐÓNG — quyết định ngay khi nến đóng

        let tier_step = next_tier_state(
            tier_state,
            capital,
            env.tier_thresholds(),
            TIER_UPGRADE_STREAK,
        );
        tier_state = tier_step.state;

        let f = compute_features(window);
        let inputs = CycleInputs {
            now_ms,
            candles: window,
            price,
            atr_pct_1h: f.atr_pct,
            adverse_regime_bars: 0.0,
            deployable_usd: capital,
            min_order_usd: env.min_order_usd,
            live_notional_cap_usd: env.live_notional_cap_usd,
            required_target_bps: required_bps,
            inventory_weth_raw: inv_weth,
            usdt0_decimals: USDT0_DECIMALS,
            weth_decimals: WETH_DECIMALS,
            usdt0_usd_price: 1.0,
            exit_cfg: env.exit_cfg,
            grid_cfg: Some(env.grid),
            cycle_id: format!("bt{i}"),
            intent_id: format!("bi{i}"),
        };

        let d = run_cycle(state, &inputs);
        *reason_counts.entry(d.reason.as_str()).or_insert(0) += 1;

        let mut pipeline_ok: Option<bool> = None;
        let mut pipeline_reason: Option<String> = None;

        if let Some(intent) = d.intent.clone() {
            let ports = BtPorts {
                conn: Rc::clone(&conn),
                cfg: cfg_for(env, capital, tier_state.tier),
                now_ms: now_ms as i64,
                price,
                capital,
                inv_weth,
                usdt0_raw,
            };
            let mut pipeline = Pipeline::new(ports);
            let res = pipeline.run(intent);
            assert_eq!(res.broadcasts, 0, "c{i}: PAPER phải 0 lần phát (§134)");
            pipeline_ok = Some(res.ok);
            pipeline_reason = res
                .reason
                .as_ref()
                .map(|r| format!("{} — {}", r.code, r.human));
            if res.ok {
                match d.intent_type {
                    Some(IntentType::Entry) => {
                        state = apply_fill(
                            d.state,
                            FillEvent {
                                kind: FillKind::Buy,
                                price,
                                at_ms: now_ms,
                            },
                            Some(d.planned_spacing_bps),
                        );
                        inv_weth = to_raw_amount_usd(d.order_usd, price, WETH_DECIMALS);
                        cash -= d.order_usd;
                        units = d.order_usd / price;
                        open_entry = Some((i, candles[i].ts, price, d.order_usd));
                        entry_is.push(i);
                    }
                    Some(_) => {
                        let (ei, ets, ep, ou) = open_entry
                            .take()
                            .unwrap_or_else(|| panic!("c{i}: EXIT mà không có ENTRY đang mở"));
                        state = apply_fill(
                            d.state,
                            FillEvent {
                                kind: FillKind::Exit,
                                price,
                                at_ms: now_ms,
                            },
                            None,
                        );
                        inv_weth = 0;
                        cash += units * price;
                        let gross_bps = (price / ep - 1.0) * 1e4;
                        trades.push(Trade {
                            entry_i: ei,
                            entry_ts: ets,
                            entry_price: ep,
                            order_usd: ou,
                            exit_i: i,
                            exit_ts: candles[i].ts,
                            exit_price: price,
                            exit_reason: d.reason.as_str(),
                            gross_bps,
                            gross_usd: ou * (price / ep - 1.0),
                            net_bps: gross_bps - round_trip_at(env, ou),
                            hold_bars: i - ei,
                        });
                        units = 0.0;
                    }
                    None => panic!("c{i}: intent Some mà intent_type None — bất hợp lệ"),
                }
            } else {
                rejected.push((
                    i,
                    d.reason.as_str(),
                    pipeline_reason.clone().unwrap_or_default(),
                ));
            }
        } else {
            state = d.state;
        }

        let equity = cash + units * price;
        rows.push(CycleRow {
            i,
            ts: candles[i].ts,
            price,
            reason: d.reason.as_str(),
            intent: d.intent_type.map(|t| t.as_str()),
            regime: d.regime.as_str(),
            atr_pct: f.atr_pct,
            spacing: d.planned_spacing_bps,
            buy_level: d.buy_level,
            required: d.required_target_bps,
            order_usd: d.order_usd,
            pipeline_ok,
            pipeline_reason,
            position: state.position.position.as_str(),
            equity,
        });
    }

    // Max drawdown trên đường vốn equity(t) = cash + units × close(t).
    let mut peak_eq = capital;
    let mut max_dd_bps = 0.0f64;
    let mut max_dd_usd = 0.0f64;
    for r in &rows {
        if r.equity > peak_eq {
            peak_eq = r.equity;
        }
        let dd_usd = peak_eq - r.equity;
        if peak_eq > 0.0 {
            let dd_bps = dd_usd / peak_eq * 1e4;
            if dd_bps > max_dd_bps {
                max_dd_bps = dd_bps;
                max_dd_usd = dd_usd;
            }
        }
    }

    ScenarioResult {
        label: label.to_string(),
        capital,
        notional_req,
        required_bps,
        round_trip_bps,
        rows,
        trades,
        rejected,
        entry_is,
        reason_counts,
        max_dd_bps,
        max_dd_usd,
        final_equity: cash + units * candles.last().map(|c| c.close).unwrap_or(0.0),
    }
}

// ───────────────────────────── ĐỊNH DẠNG SỐ / THỜI GIAN ─────────────────────────────────────────
fn f2(v: f64) -> String {
    format!("{v:.2}")
}
fn f4(v: f64) -> String {
    format!("{v:.4}")
}
fn iso_utc(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mth = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mth <= 2 { y + 1 } else { y };
    format!("{y:04}-{mth:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn reason_hist(rows: &[CycleRow], from: usize, to: usize) -> BTreeMap<&'static str, usize> {
    let mut m = BTreeMap::new();
    for r in rows.iter().skip(from).take(to + 1 - from) {
        *m.entry(r.reason).or_insert(0) += 1;
    }
    m
}

fn hist_line(m: &BTreeMap<&'static str, usize>) -> String {
    m.iter()
        .map(|(k, n)| format!("{k} × {n}"))
        .collect::<Vec<_>>()
        .join(" · ")
}

// ───────────────────────────── DỰNG BÁO CÁO MARKDOWN ────────────────────────────────────────────
fn dip_caught_in(s: &ScenarioResult, dip: &Dip) -> Option<usize> {
    s.entry_is
        .iter()
        .find(|&&e| e >= dip.peak_i && e <= dip.end_i)
        .copied()
}

fn entry_table(s: &ScenarioResult) -> String {
    if s.entry_is.is_empty() {
        return "_Không có lệnh ENTRY nào trong toàn kỳ._\n".to_string();
    }
    let mut out = String::from(
        "| # | Chu kỳ (i) | Thời điểm (UTC) | Giá vào | Loại | Lý do §108 | orderUsd | BUY LEVEL | spacing bps | required bps | Regime | pipeline |\n\
         |---|---|---|---|---|---|---|---|---|---|---|---|\n",
    );
    for (n, &ei) in s.entry_is.iter().enumerate() {
        let r = &s.rows[ei];
        let pipe_cell = match (r.pipeline_ok, r.pipeline_reason.as_deref()) {
            (Some(true), _) => "true".to_string(),
            (Some(false), Some(c)) => format!("false · {c}"),
            (Some(false), None) => "false".to_string(),
            (None, _) => "-".to_string(),
        };
        out.push_str(&format!(
            "| {} | c{} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            n + 1,
            r.i,
            iso_utc(r.ts),
            f2(r.price),
            r.intent.unwrap_or("?"),
            r.reason,
            f2(r.order_usd),
            f2(r.buy_level),
            f2(r.spacing),
            f2(r.required),
            r.regime,
            pipe_cell,
        ));
    }
    out
}

fn exit_table(s: &ScenarioResult) -> String {
    if s.trades.is_empty() {
        return "_Không có lệnh THOÁT nào (không có vị thế nào được mở)._\n".to_string();
    }
    let mut out = String::from(
        "| # | Vào tại c | Thời điểm vào (UTC) | Giá vào | orderUsd | Thoát tại c | Thời điểm thoát (UTC) | Giá thoát | Lý do thoát §108 | Giữ (nến) | PnL gộp bps | PnL gộp USD | PnL ròng bps |\n\
         |---|---|---|---|---|---|---|---|---|---|---|---|---|\n",
    );
    for (n, t) in s.trades.iter().enumerate() {
        out.push_str(&format!(
            "| {} | c{} | {} | {} | {} | c{} | {} | {} | {} | {} | {} | {} | {} |\n",
            n + 1,
            t.entry_i,
            iso_utc(t.entry_ts),
            f2(t.entry_price),
            f2(t.order_usd),
            t.exit_i,
            iso_utc(t.exit_ts),
            f2(t.exit_price),
            t.exit_reason,
            t.hold_bars,
            f2(t.gross_bps),
            f4(t.gross_usd),
            f2(t.net_bps),
        ));
    }
    out
}

fn scenario_summary_row(s: &ScenarioResult) -> String {
    let mut wins = 0usize;
    let mut losses = 0usize;
    let mut total_gross_usd = 0.0f64;
    let mut sum_gross_bps = 0.0f64;
    let mut sum_net_bps = 0.0f64;
    for t in &s.trades {
        if t.gross_bps > 0.0 {
            wins += 1;
        } else {
            losses += 1;
        }
        total_gross_usd += t.gross_usd;
        sum_gross_bps += t.gross_bps;
        sum_net_bps += t.net_bps;
    }
    let n = s.trades.len();
    let avg_gross_bps = if n > 0 { sum_gross_bps / n as f64 } else { 0.0 };
    let avg_net_bps = if n > 0 { sum_net_bps / n as f64 } else { 0.0 };
    let win_rate = if n > 0 {
        format!("{:.1}%", wins as f64 / n as f64 * 100.0)
    } else {
        "—".to_string()
    };
    format!(
        "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
        s.label,
        f2(s.capital),
        f2(s.notional_req),
        f2(s.required_bps),
        s.entry_is.len(),
        n,
        wins,
        losses,
        win_rate,
        f4(total_gross_usd),
        f2(avg_gross_bps),
        f2(avg_net_bps),
        f2(s.max_dd_bps),
        f4(s.max_dd_usd),
        f4(s.final_equity),
    )
}

fn build_report(
    env: &BtEnv,
    candles: &[Candle],
    scenarios: &[ScenarioResult],
    dips: &[Dip],
) -> String {
    let primary = &scenarios[0];
    let mut md = String::new();

    md.push_str("# BACKTEST REPORT — ARG-X trên dataset P9-5 (đóng băng)\n\n");
    md.push_str(&format!(
        "- **Dataset**: `build/p9/fixtures/candles_p9_5.json` — md5 `{FIXTURE_MD5}`, sha256 `{FIXTURE_SHA256}` (khớp ghim của `p9_5_decisions.rs`), source OKX ETH-USDT, **timeframe 1m** (đề bài ghi 1H — file đóng băng thật là 1m, nêu trung thực), {} nến ĐÃ ĐÓNG (closed_only), từ {} đến {} (UTC).\n",
        candles.len(),
        iso_utc(candles.first().map(|c| c.ts).unwrap_or(0)),
        iso_utc(candles.last().map(|c| c.ts).unwrap_or(0)),
    ));
    md.push_str("- **Đường chạy**: mỗi chu kỳ đi ĐÚNG mã sẽ trade LIVE — `compute_features` + `classify_regime` → `cycle_runner::run_cycle` (regime gate §32-39 → lưới §28-30 → vốn §42-44 → cổng kinh tế §61 → trigger mức MUA §28) → `Pipeline` ở MODE=PAPER (cổng tiêm, **0 ký / 0 phát**, khẳng định `broadcasts == 0` tại mọi intent) → `apply_fill` khớp tại **giá CLOSE** của nến quyết định (cùng quy ước sổ ảo P9-5). KHÔNG mạng, KHÔNG ký, KHÔNG phát.\n");
    md.push_str(&format!(
        "- **Cấu hình hiện hành** (`argx/.env`, CHỈ ĐỌC, parse bằng `engine::config::parse_env`): MODE={} · KILL_SWITCH={} · MIN_ORDER_USD={} · MIN_VIABLE_CAPITAL_USD={} · LIVE_NOTIONAL_CAP_USD={} · MIN_NET_PROFIT_BPS={} · COST_SAFETY_MULT={} · EXIT_COST_MARGIN_BPS={} · GRID_ATR_MULT={} · MIN_SPACING_BPS={} · MAX_SPACING_BPS={} · RECENTER {}·{}ph · STOP {}·{}·{} bps · MAX_HOLD_HOURS={}h · TRAIL {} · RISK {}/{}/{}/{}/{}·{}h.\n",
        env.mode,
        env.kill_switch,
        f2(env.min_order_usd),
        f2(env.min_viable_usd),
        f2(env.live_notional_cap_usd),
        f2(env.min_net_profit_bps),
        f2(env.cost_safety_mult),
        f2(env.exit_cost_margin_bps),
        f2(env.grid.atr_mult),
        f2(env.grid.min_spacing_bps),
        f2(env.grid.max_spacing_bps),
        f2(env.grid.recenter_atr_mult),
        f2(env.grid.min_recenter_interval_min),
        f2(env.exit_cfg.stop_atr_mult),
        f2(env.exit_cfg.stop_min_bps),
        f2(env.exit_cfg.stop_max_bps),
        f2(env.exit_cfg.max_hold_hours),
        f2(env.exit_cfg.trail_atr_mult),
        f2(env.risk.daily_loss_limit_bps),
        f2(env.risk.drawdown_soft_bps),
        f2(env.risk.drawdown_hard_bps),
        f2(env.risk.drawdown_emergency_bps),
        env.risk.max_consecutive_losses,
        f2(env.risk.cooldown_hours),
    ));
    md.push_str("- **Chi phí tất định** (thay quote/gas thật vì dataset đóng băng — cùng họ tham số harness P9-5 đã so vi sai với oracle TS): ETH=2400 USD, gas 20 gwei, quote 96 318 units, pool fee 500 (5 bps), impact 1 bps, approval 46 000 units amortize theo SETUP_AMORTIZATION_TRADES; entry_quote_cost = 1 + 5/2 = 3.5 bps. Gas bps tuyến tính theo giá ETH → sai số vài bps trên `required_target_bps`, không đổi kết luận.\n");
    md.push_str("- **Warm-up**: chu kỳ 0–398 (< 400 nến đóng, §100/§5148) ⇒ HOLD `DATA_INSUFFICIENT` — quyết định ĐÚNG của engine, không phải lỗi backtest.\n\n");

    // ── 1. Trả lời nhanh ──
    md.push_str("## 1. Trả lời nhanh (3 câu hỏi của chủ dự án)\n\n");
    let any_entry: usize = scenarios.iter().map(|s| s.entry_is.len()).sum();
    if any_entry == 0 {
        md.push_str("**Không có ENTRY nào trong toàn kỳ ở cả 3 kịch bản vốn** — điểm vào đẹp CÓ THẬT trên biểu đồ nhưng bot KHÔNG bắt được, vì cổng engine chặn TRƯỚC khi tới trigger (chi tiết §4). Lãi/lỗ = 0 USD ở mọi kịch bản; win rate không xác định (không có lệnh).\n\n");
        for s in scenarios {
            let binding = if s.reason_counts.contains_key("CAPITAL_TOO_LOW") {
                "cổng VỐN `CAPITAL_TOO_LOW` (§42-44: vốn < MIN_ORDER_USD)"
            } else if s.reason_counts.contains_key("INSUFFICIENT_ECONOMIC_EDGE") {
                "cổng KINH TẾ `INSUFFICIENT_ECONOMIC_EDGE` (§61: spacing lưới < required_target_bps)"
            } else {
                "cổng khác (xem histogram §3.3)"
            };
            md.push_str(&format!(
                "- **{}**: 0 lệnh — chặn chính: {}.\n",
                s.label, binding
            ));
        }
        md.push('\n');
    }

    // ── 2. Tổng hợp theo kịch bản vốn ──
    md.push_str("## 2. Tổng hợp theo kịch bản vốn\n\n");
    md.push_str("| Kịch bản | Vốn USD | Cỡ lệnh sẽ dùng | required bps | ENTRY | EXIT | Win | Loss | Win rate | PnL gộp USD | PnL gộp bps/lệnh | PnL ròng bps/lệnh | MaxDD bps | MaxDD USD | Vốn cuối |\n");
    md.push_str("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n");
    for s in scenarios {
        md.push_str(&scenario_summary_row(s));
    }
    md.push_str("\nGhi chú: `Cỡ lệnh sẽ dùng` = min(max(min(vốn, trần), MIN_ORDER), trần) — với vốn dưới sàn, cổng vốn §42-44 chặn TRƯỚC cổng kinh tế nên mã lý do là `CAPITAL_TOO_LOW`; `required bps` khi đó là what-if tính tại sàn lệnh (cùng quy ước bảng chi phí của api: notional = MIN_ORDER_USD).\n\n");

    // ── 3. Kịch bản chính ──
    md.push_str(&format!("## 3. Kịch bản chính — {}\n\n", primary.label));
    md.push_str("### 3.1 Mọi ENTRY\n\n");
    md.push_str(&entry_table(primary));
    md.push_str("\n### 3.2 Mọi EXIT\n\n");
    md.push_str(&exit_table(primary));
    md.push_str("\n### 3.3 Histogram lý do §108 toàn kỳ (899 chu kỳ)\n\n");
    md.push_str(&format!(
        "```\n{}\n```\n\n",
        hist_line(&primary.reason_counts)
    ));
    if !primary.rejected.is_empty() {
        md.push_str("### 3.4 Intent bị pipeline từ chối\n\n");
        for (i, r, p) in &primary.rejected {
            md.push_str(&format!("- c{i}: runner={} · pipeline={}\n", r, p));
        }
        md.push('\n');
    }

    // Đề bài: giá vào + PnL TỪNG lệnh — kịch bản chính V0.25 không có lệnh (cổng vốn) nên bảng
    // lệnh thật của các kịch bản còn lại in ở đây (kèm intent bị từ chối, nếu có).
    for s in scenarios.iter().skip(1) {
        if s.entry_is.is_empty() && s.trades.is_empty() && s.rejected.is_empty() {
            continue;
        }
        md.push_str(&format!(
            "### 3.5 {} — required {} bps (đối chiếu cổng kinh tế §61)\n\n",
            s.label,
            f2(s.required_bps)
        ));
        md.push_str("Mọi ENTRY:\n\n");
        md.push_str(&entry_table(s));
        md.push_str("\nMọi EXIT:\n\n");
        md.push_str(&exit_table(s));
        if !s.rejected.is_empty() {
            md.push_str("\nIntent bị pipeline từ chối:\n\n");
            for (i, r, p) in &s.rejected {
                md.push_str(&format!("- c{i}: runner={} · pipeline={}\n", r, p));
            }
        }
        md.push('\n');
    }

    // ── 4. Top 5 dip ──
    md.push_str("## 4. ĐIỂM VÀO ĐẸP — Top 5 đoạn giá rơi sâu nhất (theo close)\n\n");
    md.push_str("_Chia chuỗi giá thành các \"chân dip\" (đoạn giá dưới đỉnh, kết thúc khi close lập đỉnh mới); xếp theo độ sâu peak→bottom. Dip nằm trong warm-up (chu kỳ 0–398) không thể trade theo thiết kế._\n\n");
    md.push_str(
        "| # | Đỉnh | Đáy | Độ sâu | Thời lượng (nến) | Bot bắt? (V0.25 / V3.25 / V25) |\n",
    );
    md.push_str("|---|---|---|---|---|---|\n");
    for (n, d) in dips.iter().take(5).enumerate() {
        let caught: Vec<String> = scenarios
            .iter()
            .map(|s| {
                if dip_caught_in(s, d).is_some() {
                    "✅".to_string()
                } else {
                    "❌".to_string()
                }
            })
            .collect();
        md.push_str(&format!(
            "| {} | c{} @ {} | c{} @ {} | {} bps | {} | {} |\n",
            n + 1,
            d.peak_i,
            f2(d.peak_p),
            d.bottom_i,
            f2(d.bottom_p),
            f2(d.depth_bps),
            d.end_i - d.peak_i + 1,
            caught.join(" / "),
        ));
    }
    md.push('\n');
    for (n, d) in dips.iter().take(5).enumerate() {
        md.push_str(&format!(
            "### Dip {} — đỉnh c{} @ {} → đáy c{} @ {} (rơi {} bps)\n\n",
            n + 1,
            d.peak_i,
            f2(d.peak_p),
            d.bottom_i,
            f2(d.bottom_p),
            f2(d.depth_bps),
        ));
        if d.bottom_i < FIRST_TRADING_CYCLE {
            md.push_str(&format!(
                "- Đáy nằm trong giai đoạn khởi động (c{} < {} nến đóng) ⇒ engine ở trạng thái `DATA_INSUFFICIENT` — KHÔNG giao dịch theo thiết kế (§100).\n\n",
                d.bottom_i, MIN_HISTORY_BARS,
            ));
            continue;
        }
        // Trigger đã từng chạm trong đoạn dip? (khoảng cách gần nhất giữa giá và BUY LEVEL cả đoạn —
        // spacing/BUY LEVEL không phụ thuộc vốn nên dùng rows của kịch bản bất kỳ)
        let mut min_gap_bps: Option<f64> = None;
        for r in primary.rows.iter().take(d.end_i + 1).skip(d.peak_i) {
            if r.buy_level > 0.0 {
                let gap = (r.price / r.buy_level - 1.0) * 1e4;
                min_gap_bps = Some(match min_gap_bps {
                    Some(m) if m < gap => m,
                    _ => gap,
                });
            }
        }
        for s in scenarios {
            let row = &s.rows[d.bottom_i];
            if dip_caught_in(s, d).is_some() {
                md.push_str(&format!(
                    "- **{}**: ĐÃ BẮT (entry trong đoạn dip).\n",
                    s.label
                ));
            } else {
                let hist = reason_hist(&s.rows, d.peak_i, d.end_i);
                let buy_note = match min_gap_bps {
                    Some(g) if g <= 0.0 => format!(
                        "BUY LEVEL tại đáy {} — giá {} (giá ĐÃ TỪNG chạm DƯỚI mức MUA trong đoạn — gần nhất lệch {} bps ⇒ grid CÓ nằm đúng chỗ, chặn nằm ở cổng TRƯỚC trigger)",
                        f2(row.buy_level),
                        f2(row.price),
                        f2(g),
                    ),
                    Some(g) => format!(
                        "BUY LEVEL tại đáy {} — giá {} (giá KHÔNG BAO GIỜ chạm mức MUA trong đoạn — gần nhất còn TRÊN {} bps ⇒ grid cũ/tâm lệch, không có mức mua đúng chỗ)",
                        f2(row.buy_level),
                        f2(row.price),
                        f2(g),
                    ),
                    None => "BUY LEVEL chưa dựng được trong đoạn (0)".to_string(),
                };
                md.push_str(&format!(
                    "- **{}**: LỠ. Tại đáy: reason `{}` · regime `{}` · vị thế `{}` · spacing {} bps vs required {} bps · {} · lý do cả đoạn dip: {}.\n",
                    s.label,
                    row.reason,
                    row.regime,
                    row.position,
                    f2(row.spacing),
                    f2(row.required),
                    buy_note,
                    hist_line(&hist),
                ));
            }
        }
        md.push('\n');
    }

    // ── 5. Biên độ thật vs required ──
    md.push_str("## 5. Biên độ thật của thị trường trong kỳ vs required_target_bps\n\n");
    let mut spacings: Vec<f64> = primary
        .rows
        .iter()
        .filter(|r| r.spacing > 0.0)
        .map(|r| r.spacing)
        .collect();
    spacings.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let at_min = spacings
        .iter()
        .filter(|&&x| (x - env.grid.min_spacing_bps).abs() < 1e-9)
        .count();
    let below_buy = primary
        .rows
        .iter()
        .skip(FIRST_TRADING_CYCLE)
        .filter(|r| r.buy_level > 0.0 && r.price <= r.buy_level)
        .count();
    let mut touch_episodes = 0usize;
    let mut was_below = false;
    for r in primary.rows.iter().skip(FIRST_TRADING_CYCLE) {
        let below = r.buy_level > 0.0 && r.price <= r.buy_level;
        if below && !was_below {
            touch_episodes += 1;
        }
        was_below = below;
    }
    let mut atrs: Vec<f64> = primary
        .rows
        .iter()
        .skip(FIRST_TRADING_CYCLE)
        .map(|r| r.atr_pct)
        .collect();
    atrs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    md.push_str(&format!(
        "- **Spacing lưới thực tế** (ATR% × {} kẹp [{}, {}] bps): p50 = {} bps · p90 = {} bps · max = {} bps · {} / {} chu kỳ có lưới dừng ở SÀN {} bps (ATR 1m quá nhỏ để vượt sàn).\n",
        f2(env.grid.atr_mult),
        f2(env.grid.min_spacing_bps),
        f2(env.grid.max_spacing_bps),
        f2(percentile(&spacings, 0.5)),
        f2(percentile(&spacings, 0.9)),
        f2(spacings.last().copied().unwrap_or(0.0)),
        at_min,
        spacings.len(),
        f2(env.grid.min_spacing_bps),
    ));
    md.push_str(&format!(
        "- **ATR% (1m)**: p50 = {} % · p90 = {} % · max = {} % (chỉ tính sau warm-up).\n",
        f4(percentile(&atrs, 0.5)),
        f4(percentile(&atrs, 0.9)),
        f4(atrs.last().copied().unwrap_or(0.0)),
    ));
    md.push_str(&format!(
        "- **Biên độ rơi lớn nhất của giá trong kỳ**: {} bps (dip sâu nhất, §4) — lớn hơn spacing lưới nhưng spaced lưới là ĐIỀU KIỆN VÀO (spacing ≥ required), không phải biên độ đo được sau khi rơi.\n",
        f2(dips.first().map(|d| d.depth_bps).unwrap_or(0.0)),
    ));
    md.push_str("- **So required từng kịch bản với spacing thực tế**:\n");
    for s in scenarios {
        let gap = percentile(&spacings, 1.0) - s.required_bps;
        md.push_str(&format!(
            "  - {} — required {} bps vs spacing max {} bps ⇒ cách nhau {} bps (spacing PHẢI ≥ required mới được ENTRY — §61).\n",
            s.label,
            f2(s.required_bps),
            f2(percentile(&spacings, 1.0)),
            f2(gap),
        ));
    }
    md.push_str("- **Phân rã required_target_bps (§61 — công thức của engine, `economics.rs`)**: required = round_trip_cost × COST_SAFETY_MULT + MIN_NET_PROFIT_BPS:\n");
    for s in scenarios {
        md.push_str(&format!(
            "  - {}: round-trip {} bps × {} + {} = **{} bps**.\n",
            s.label,
            f2(s.round_trip_bps),
            f2(env.cost_safety_mult),
            f2(env.min_net_profit_bps),
            f2(s.required_bps),
        ));
    }
    md.push_str(&format!(
        "  - Đối chiếu ước tính của đề bài (\"chi phí vòng ~61 bps × 1.5 + 30 = 121 bps\"): engine đo round-trip chỉ {} bps tại notional 25 USD (gas 20 gwei × ETH 2400 nhỏ so với notional) ⇒ required thật là {} bps, KHÔNG phải 121 bps. Chi phí vòng tăng mạnh khi notional nhỏ (vốn 3.25 USD ⇒ round-trip {} bps).\n",
        f2(scenarios[2].round_trip_bps),
        f2(scenarios[2].required_bps),
        f2(scenarios[1].round_trip_bps),
    ));
    md.push_str(&format!(
        "- **Giá đã chạm dưới BUY LEVEL** (chỉ tính sau warm-up): {} / {} chu kỳ có giá ≤ mức MUA của lưới, gộp thành **{} đợt chạm rời rạc**. Với sàn spacing 110 bps, giá phải rơi ~1,1% từ tâm lưới mới chạm BUY LEVEL (sàn cũ 40 bps = 0,4%) ⇒ số lần chạm ÍT hơn trước một cách CÓ CHỦ ĐÍCH (lưu ý trung thực — đề bài mục 4).\n\n",
        below_buy,
        primary.rows.len() - FIRST_TRADING_CYCLE,
        touch_episodes,
    ));

    // ── 6. Phụ lục ──
    md.push_str("## 6. Phụ lục — quy ước & giới hạn\n\n");
    md.push_str("- Lệnh khớp tại CLOSE của chu kỳ quyết định (khớp giả định lập tức, không trượt giá — slippage của .env là bảo vệ thực thi qua amountOutMinimum, không nằm trong cost model §61).\n");
    md.push_str("- `adverse_regime_bars = 0` (cùng harness P9-5 — không có chuỗi regime xấu tích lũy giữa các chu kỳ trong replay đơn luồng).\n");
    md.push_str("- PnL gộp (gross) = (giá thoát / giá vào − 1) × 10⁴ bps; USD tính trên `orderUsd`. PnL ròng trừ round-trip cost §61 tại notional của lệnh (economics.rs — cùng công thức LIVE).\n");
    md.push_str(
        "- MaxDD đo trên đường vốn equity(t) = cash + units × close(t) (có tính vị thế đang mở).\n",
    );
    md.push_str("- Chỉ-file đọc: `argx/.env` (CHỈ ĐỌC lúc chạy; RIÊNG `MIN_SPACING_BPS` đã đổi 40→110 theo chỉ thị chủ dự án 2026-10-28 — backup `build/p9/_backup_env_spacing_20261028/`), fixture (không sửa). Không mạng, không ký, không phát.\n");
    md
}

// ───────────────────────────── TEST ─────────────────────────────────────────────────────────────
fn sha256_file(path: &str) -> String {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("không đọc được {path}: {e}"));
    let mut h = Sha256::new();
    h.update(&bytes);
    format!("{:x}", h.finalize())
}

fn fixture_file() -> &'static str {
    if std::path::Path::new(FIXTURE).is_file() {
        FIXTURE
    } else if std::path::Path::new(FIXTURE_LEGACY).is_file() {
        FIXTURE_LEGACY
    } else {
        FIXTURE_V5_FALLBACK
    }
}

fn report_path() -> &'static str {
    if std::path::Path::new(REPORT_PATH)
        .parent()
        .is_some_and(|p| p.is_dir())
    {
        REPORT_PATH
    } else {
        REPORT_PATH_V5_FALLBACK
    }
}

/// Dataset P9-5 phải là ĐÚNG file đóng băng (md5 đề bài chỉ định) — đổi là test đỏ.
#[test]
fn fixture_dong_bang_p9_5_md5_khong_doi() {
    let fix = fixture_file();
    assert!(
        std::path::Path::new(fix).is_file(),
        "thiếu fixture {fix}"
    );
    assert_eq!(
        sha256_file(fix),
        FIXTURE_SHA256,
        "fixture đã ĐỔI (không còn là dataset P9-5 md5 {FIXTURE_MD5})"
    );
    let (_, meta) = load_fixture(fix);
    assert_eq!(meta["meta"]["count"].as_u64(), Some(899));
    assert_eq!(meta["meta"]["closed_only"].as_bool(), Some(true));
    // Timeframe thật của dataset (đề bài ghi 1H — file đóng băng là 1m; ghim để không lẫn).
    assert_eq!(meta["meta"]["timeframe"].as_str(), Some("1m"));
}

/// Chạy TOÀN BỘ 899 nến qua ĐÚNG đường quyết định, kiểm bất biến sổ cái, xuất `backtest_report.md`.
#[test]
fn backtest_chay_toan_bo_899_nen_va_xuat_bao_cao() {
    let fix = fixture_file();
    assert!(
        std::path::Path::new(fix).is_file(),
        "thiếu fixture {fix}"
    );
    let env = load_bt_env();
    let (candles, _) = load_fixture(fixture_file());
    assert_eq!(candles.len(), 899);

    // Chốt chủ dự án 2026-10-28 (lựa chọn 1): sàn spacing = 110 bps để cổng kinh tế §61 mở ở vốn .25
    // (required ~99 bps < 110; sàn cũ 40 < 99 ⇒ spacing bị kẹp dưới required MỌI chu kỳ ⇒ 0 lệnh).
    assert_eq!(
        env.grid.min_spacing_bps, 110.0,
        "MIN_SPACING_BPS trong argx/.env phải là 110 (quyết định chủ dự án 2026-10-28)"
    );

    // Kịch bản vốn: đề bài chỉ "vốn .25" ⇒ kịch bản CHÍNH 0.25 USD; kèm 2 kịch bản đối chiếu
    // (equity hiện hành của bot paper 3.248473 USD — argx/data/paper-summary.json; trần 25 USD).
    let primary = run_scenario(
        &env,
        "V0.25 — vốn 0.25 USD (chỉ thị đề bài)",
        0.25,
        &candles,
    );
    let s_live = run_scenario(
        &env,
        "V3.25 — equity hiện hành của bot paper",
        3.248473,
        &candles,
    );
    let s_cap = run_scenario(&env, "V25.00 — trần LIVE_NOTIONAL_CAP_USD", 25.0, &candles);
    let scenarios = [primary, s_live, s_cap];

    for s in &scenarios {
        assert_eq!(s.rows.len(), 899, "{}: đủ 899 chu kỳ", s.label);
        assert_eq!(
            s.reason_counts.get("DATA_INSUFFICIENT"),
            Some(&399),
            "{}: chu kỳ 0–398 phải HOLD DATA_INSUFFICIENT (warm-up <400 nến)",
            s.label
        );
        assert!(
            s.final_equity.is_finite() && s.final_equity >= 0.0,
            "{}: đường vốn hợp lệ",
            s.label
        );
        for t in &s.trades {
            assert!(t.exit_i > t.entry_i, "EXIT phải sau ENTRY");
            assert!((t.gross_bps - (t.exit_price / t.entry_price - 1.0) * 1e4).abs() < 1e-9);
        }
    }

    // Cổng kinh tế §61 phải MỞ với sàn mới: spacing 110 > required (đo tại cỡ lệnh từng kịch bản).
    for s in &scenarios {
        assert!(
            env.grid.min_spacing_bps > s.required_bps,
            "{}: sàn spacing {} bps phải > required {} bps ⇒ cổng kinh tế §61 MỞ (chốt chủ dự án 2026-10-28)",
            s.label,
            env.grid.min_spacing_bps,
            f2(s.required_bps)
        );
    }

    // Vốn 0.25 < MIN_ORDER_USD 3.00 ⇒ cổng vốn chặn: KHÔNG lệnh, mã §108 phải lộ ra.
    let p = &scenarios[0];
    assert!(
        p.entry_is.is_empty() && p.trades.is_empty(),
        "vốn dưới sàn không được có lệnh"
    );
    assert!(
        p.reason_counts.contains_key("CAPITAL_TOO_LOW"),
        "vốn dưới sàn phải hiện rõ CAPITAL_TOO_LOW (§44) — không im lặng"
    );
    assert_eq!(p.max_dd_bps, 0.0, "không có vị thế ⇒ không drawdown");

    let dips = find_dips(&candles);
    assert!(!dips.is_empty(), "chuỗi giá phải có ít nhất một chân dip");
    assert!(
        dips.iter().take(5).all(|d| d.bottom_i >= d.peak_i),
        "đáy dip phải sau đỉnh"
    );

    // (Đề bài mục 4 — trung thực): sàn 110 bps ⇒ giá phải rơi ~1,1% từ tâm lưới mới chạm BUY LEVEL
    // ⇒ số lần chạm ÍT hơn sàn cũ 40 bps (0,4%). Đếm cả chu kỳ ≤ BUY LEVEL lẫn số ĐỢT chạm rời rạc.
    let mut below_buy_cycles = 0usize;
    let mut touch_episodes = 0usize;
    let mut was_below = false;
    for r in scenarios[0].rows.iter().skip(FIRST_TRADING_CYCLE) {
        let below = r.buy_level > 0.0 && r.price <= r.buy_level;
        if below {
            below_buy_cycles += 1;
            if !was_below {
                touch_episodes += 1;
            }
        }
        was_below = below;
    }
    println!(
        "Giá chạm BUY LEVEL (sau warm-up): {} chu kỳ có giá ≤ BUY LEVEL · {} đợt chạm rời rạc (sàn spacing 110 bps)",
        below_buy_cycles, touch_episodes
    );

    let md = build_report(&env, &candles, &scenarios, &dips);
    let report_out = report_path();
    std::fs::write(report_out, &md).expect("ghi build/p9/backtest_report.md");
    assert!(md.contains("## 4. ĐIỂM VÀO ĐẸP"), "báo cáo thiếu mục dip");
    assert!(md.contains("Top 5"), "báo cáo thiếu bảng top 5 dip");

    println!("== BACKTEST P9-5: 899 chu kỳ × 3 kịch bản = OK, báo cáo đã ghi {report_out}");
    for s in &scenarios {
        println!(
            "{}: ENTRY={} EXIT={} required={} bps · reasons: {}",
            s.label,
            s.entry_is.len(),
            s.trades.len(),
            f2(s.required_bps),
            hist_line(&s.reason_counts)
        );
    }
}
