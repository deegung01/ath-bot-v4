//! Harness đối chiếu vi sai Rust ↔ TS cho P9-5: **chạy N CHU KỲ** trên bộ nến THẬT ĐÓNG BĂNG
//! (`build/p9/fixtures/candles_p9_5.json`) rồi trả về NGUYÊN VĂN bảng cùng định dạng mà
//! `build/p9/ts_probe_p9_5.mjs` in ra (bên TS đọc CÙNG file fixture).
//!
//! Vì sao harness nằm ở `src/` chứ không nằm trong bin: test có răng
//! (`engine/tests/p9_5_decisions.rs`) phải chạy ĐÚNG đường code này trên ĐÚNG fixture này —
//! nếu harness chỉ nằm trong `src/bin/` thì test chỉ có thể chép lại logic (hai bản dễ trôi).
//! Bin [`crate::bin`]... `engine/src/bin/p9_5_diff_probe.rs` chỉ là vỏ in:
//! `cargo run -q -p engine --bin p9_5_diff_probe > build/p9/rust.txt`.
//! **KHÔNG mạng · KHÔNG ký · KHÔNG phát · MODE=PAPER**: mọi cổng (`PipelinePorts`) đều được TIÊM —
//! nến đọc từ đĩa, quote/ví/đồng hồ là bản giả tất định. Đây là lưới an toàn trị giá nhất của dự án:
//! cùng đầu vào ⇒ Rust phải ra cùng QUYẾT ĐỊNH + cùng mã §108 như oracle TS.
//!
//! In mỗi dòng `cycle<TAB>field<TAB>value`, CÙNG bộ khoá · CÙNG thứ tự · CÙNG định dạng như bên TS.

use crate::breaker::{BreakerState, RiskLimits, RiskOverride, RiskOverrides, BREAKER_IDLE};
use crate::capital::{order_size_usd, to_raw_amount_usd, OrderSizeInput};
use crate::config::Mode;
use crate::cycle_runner::{apply_fill, run_cycle, CycleInputs, RUNNER_INIT};
use crate::db::{migrate, open_in_memory};
use crate::economics::{
    gas_cost_usd_raw, required_target_bps, RequiredTargetInput, RoundTripCostInput,
};
use crate::exits::{
    compute_stop_price, compute_target_price, compute_trail_price, ExitConfig, FillEvent, FillKind,
    PositionKind,
};
use crate::features::compute_features;
use crate::grid::GridConfig;
use crate::pipeline::{
    AssetIdentity, EquitySnapshot, GasState, IntentType, InventoryReconcile, Pipeline,
    PipelineConfig, PipelinePorts, QuoteResult, SimResult, Sleeper, TokensConfig, TxRequest,
    WalletSnapshot,
};
use crate::recovery::TxReceipt;
use crate::regime::Candle;
use crate::tier::{
    initial_tier_state, next_tier_state, TierState, TierThresholds, TIER_UPGRADE_STREAK,
};
use alloy::primitives::{address, Address};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

// ───────────────────────────── THAM SỐ HARNESS (NGUỒN SỰ THẬT — chép NGUYÊN từ probe TS) ─────────
const WALLET: Address = address!("0xf05749136b604669fA9d83125AD4f69c8d17d21A");
const USDT0: Address = address!("0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9");
const WETH: Address = address!("0x82aF49447D8a07e3bd95BD0d56f35241523fBab1");
const ROUTER: Address = address!("0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45");
const POOL: Address = address!("0x641C00A822e8b671738d32a431a4Fb6074E5c79d");

const FIRST_CYCLE: usize = 100;
const ETH_USD: f64 = 2400.0;
const GAS_PRICE_WEI: u128 = 20_000_000;
const QUOTE_GAS_UNITS: u128 = 96318;
const QUOTE_FEE: u32 = 500;
const QUOTE_IMPACT_BPS: f64 = 1.0;
const APPROVAL_GAS_UNITS: u128 = 46000;
const SETUP_AMORTIZE: f64 = 10.0;
const NOTIONAL_REF: f64 = 25.0;
const EXIT_COST_MARGIN_BPS: f64 = 2.0;
const COST_SAFETY_MULT: f64 = 1.0;
const MIN_NET_PROFIT_BPS: f64 = 5.0;
const MIN_ORDER_USD: f64 = 3.0;
const LIVE_NOTIONAL_CAP_USD: f64 = 25.0;
const USDT0_DECIMALS: u32 = 6;
const WETH_DECIMALS: u32 = 18;
const ALLOWANCE: u128 = 10u128.pow(30);
const USDT0_INVENTORY_RAW: u128 = 25_000_000;
const QUOTE_LIQUIDITY: u128 = 435_709_630_435_164_000;

const EXIT_CFG: ExitConfig = ExitConfig {
    stop_atr_mult: 2.5,
    stop_min_bps: 300.0,
    stop_max_bps: 800.0,
    max_hold_hours: 96.0,
    trail_atr_mult: 2.5,
};
/// §169 NHƯNG `min_spacing_bps = 20` — hạ ngưỡng ĐẦU VÀO để cổng kinh tế §61 không chặn MỌI entry
/// trên nến 1m (ATR% ≈ 0,05% ⇒ spacing luôn kẹp SÀN). CÙNG giá trị ở hai bên probe.
const GRID_CFG: GridConfig = GridConfig {
    atr_mult: 0.8,
    min_spacing_bps: 20.0,
    max_spacing_bps: 400.0,
    recenter_atr_mult: 2.5,
    min_recenter_interval_min: 60.0,
};
const TIER_TH: TierThresholds = TierThresholds {
    min_order_usd: 3.0,
    t1_max_usd: 25.0,
    t2_max_usd: 250.0,
    t3_max_usd: 2500.0,
};

fn risk_limits() -> RiskLimits {
    RiskLimits {
        daily_loss_limit_bps: 300.0,
        drawdown_soft_bps: 500.0,
        drawdown_hard_bps: 1200.0,
        drawdown_emergency_bps: 1800.0,
        max_consecutive_losses: 3,
        cooldown_hours: 12.0,
    }
}

fn cfg_for(tier: crate::tier::Tier) -> PipelineConfig {
    PipelineConfig {
        mode: Mode::Paper,
        wallet: WALLET,
        router: ROUTER,
        max_quote_age_ms: 5000,
        max_price_impact_bps: 50.0,
        max_feed_deviation_bps: 100.0,
        protective_price_impact_mult: 3.0,
        protective_feed_deviation_mult: 3.0,
        max_gas_bps_of_notional: 100.0,
        min_net_profit_bps: MIN_NET_PROFIT_BPS,
        cost_safety_mult: COST_SAFETY_MULT,
        exit_cost_margin_bps: EXIT_COST_MARGIN_BPS,
        default_slippage_bps: 50.0,
        max_slippage_bps: 100.0,
        eth_usd: ETH_USD,
        gas_price_wei: GAS_PRICE_WEI,
        min_order_usd: MIN_ORDER_USD,
        min_viable_usd: MIN_ORDER_USD,
        approval_gas_units: APPROVAL_GAS_UNITS,
        setup_amortization_trades: SETUP_AMORTIZE,
        auto_approve_micro: false,
        max_approval_cost_bps: 100.0,
        exit_readiness_weth_mult: 1.1,
        tokens: TokensConfig {
            usdt0: USDT0,
            weth: WETH,
        },
        risk: risk_limits(),
        tier,
        risk_overrides: RiskOverrides {
            t1: Some(RiskOverride {
                daily_loss_limit_bps: 900.0,
                max_consecutive_losses: 2,
                cooldown_hours: 6.0,
            }),
            t2: None,
        },
        approve_confirm: None,
    }
}

/// Lịch vốn triển khai — ĐỔI để chạy được cả LÊN và XUỐNG tier (Part J.5 / C12.2).
fn deployable_at(i: usize) -> f64 {
    if i % 400 < 200 {
        300.0
    } else {
        25.0
    }
}

// ───────────────────────────── ĐỊNH DẠNG SỐ (khớp `String(v)` của JS) ────────────────────────────
/// JS `String(number)`: `Infinity`/`NaN` là chữ, còn lại là biểu diễn ngắn nhất; `-0` in ra `0`.
fn num(v: f64) -> String {
    if v.is_nan() {
        return "NaN".to_string();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    if v == 0.0 {
        return "0".to_string();
    }
    format!("{v}")
}

fn js_bool(v: bool) -> &'static str {
    if v {
        "true"
    } else {
        "false"
    }
}

// ───────────────────────────── CỔNG TIÊM (không mạng, tất định) ──────────────────────────────────
struct NoopSleeper;
impl Sleeper for NoopSleeper {
    fn sleep(&self, _ms: u64) {}
}
static NOOP_SLEEPER: NoopSleeper = NoopSleeper;

struct ProbePorts {
    conn: Rc<rusqlite::Connection>,
    cfg: PipelineConfig,
    now_ms: i64,
    price: f64,
    deployable_usd: f64,
    inv_weth: u128,
}

impl ProbePorts {
    fn snapshot_of(&self) -> WalletSnapshot {
        WalletSnapshot {
            is_eoa: true,
            nonce: 0,
            deployable_usd: self.deployable_usd,
            gas: GasState { ready: true },
            assets: vec![
                AssetIdentity {
                    address: USDT0,
                    key: "USDT0".to_string(),
                    decimals: 6,
                },
                AssetIdentity {
                    address: WETH,
                    key: "WETH".to_string(),
                    decimals: 18,
                },
            ],
        }
    }
    /// Quote TIÊM — `amount_out` tính TẤT ĐỊNH từ `price` (cùng công thức, cùng thứ tự phép tính
    /// như `fakeQuote` của probe TS). KHÔNG bịa số đo thật.
    fn fake_quote(&self, side: crate::gates::Side, amount_in_raw: u128) -> QuoteResult {
        let price = self.price;
        let amount_out = match side {
            crate::gates::Side::Buy => (((amount_in_raw as f64) * 1e12) / price).floor() as u128,
            crate::gates::Side::Sell => {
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

impl PipelinePorts for ProbePorts {
    fn conn(&self) -> &rusqlite::Connection {
        self.conn.as_ref()
    }
    fn cfg(&self) -> &PipelineConfig {
        &self.cfg
    }
    fn now(&self) -> i64 {
        self.now_ms
    }
    /// Harness đối chiếu vi sai (P9-5) chạy ở chế độ SO SÁNH TẤT ĐỊNH với MODE=PAPER: công tắc dừng
    /// (§L12) luôn TẮT — nếu bật thì mọi chu kỳ sẽ dừng ở mã `KILL_SWITCH` và bảng đối chiếu Rust↔TS
    /// (hợp đồng đã ghim bằng sha256) mất hết ý nghĩa. Đây là khai báo TƯỜNG MINH, không phải quên.
    fn halted(&self) -> bool {
        false
    }
    fn snapshot(&self) -> WalletSnapshot {
        self.snapshot_of()
    }
    fn breaker(&self) -> BreakerState {
        BREAKER_IDLE
    }
    fn equity(&self) -> EquitySnapshot {
        EquitySnapshot {
            day_start_usd: NOTIONAL_REF,
            peak_usd: NOTIONAL_REF,
            current_usd: NOTIONAL_REF,
            consecutive_losses: 0,
            last_loss_at_ms: None,
        }
    }
    /// Tồn kho khoá theo **ĐỊA CHỈ lowercase** (Rule 4) — đúng đường của `paperRunner.ts` bên TS.
    fn inventory_raw(&self) -> HashMap<String, u128> {
        let mut m = HashMap::new();
        m.insert(format!("{USDT0:#x}"), USDT0_INVENTORY_RAW);
        m.insert(format!("{WETH:#x}"), self.inv_weth);
        m
    }
    fn pending_tx(&self) -> bool {
        false
    }
    fn regime_allowed(&self) -> Option<Box<dyn Fn(crate::gates::Side) -> bool + Send + Sync>> {
        None
    }
    fn nonce_lane(&self) -> Option<&dyn crate::pipeline::NonceLane> {
        None
    }
    fn signer(&self) -> Option<&dyn crate::pipeline::Signer> {
        None
    }
    fn broadcaster(&self) -> Option<&dyn crate::pipeline::Broadcaster> {
        None
    }
    fn receipt_waiter(&self) -> Option<&dyn crate::pipeline::ReceiptWaiter> {
        None
    }
    fn sleeper(&self) -> &dyn Sleeper {
        &NOOP_SLEEPER
    }
    fn alert_sink(&self) -> Option<&dyn crate::pipeline::AlertSink> {
        None
    }
    fn obtain_quote(
        &self,
        side: crate::gates::Side,
        amount_in_raw: u128,
    ) -> Result<Option<QuoteResult>, String> {
        Ok(Some(self.fake_quote(side, amount_in_raw)))
    }
    fn simulate(&self, _tx: &TxRequest, _with_funding: bool) -> Result<SimResult, String> {
        Ok(SimResult {
            ok: true,
            code: None,
            data: "0x".to_string(),
        })
    }
    fn get_allowance(&self, _token: &Address, _spender: &Address) -> Result<u128, String> {
        Ok(ALLOWANCE)
    }
    fn approve_cap_raw(&self) -> u128 {
        0
    }
    fn wait_receipt(&self, _tx_hash: &str) -> Result<TxReceipt, String> {
        Err("không tiêm cổng chờ biên lai (PAPER không phát tx)".to_string())
    }
    fn get_wallet_snapshot(&self, _address: &Address) -> Result<WalletSnapshot, String> {
        Ok(self.snapshot_of())
    }
    fn reconcile_inventory(&self, _wallet: &Address) -> Result<InventoryReconcile, String> {
        Ok(InventoryReconcile {
            ok: true,
            discrepancies: Vec::new(),
        })
    }
}

// ───────────────────────────── NẠP FIXTURE ───────────────────────────────────────────────────────
pub fn load_fixture(path: &str) -> (Vec<Candle>, serde_json::Value) {
    let raw = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("không đọc được fixture {path}: {e}"));
    let v: serde_json::Value = serde_json::from_str(&raw)
        .unwrap_or_else(|e| panic!("fixture {path} không phải JSON hợp lệ: {e}"));
    let arr = v
        .get("candles")
        .and_then(|c| c.as_array())
        .unwrap_or_else(|| panic!("fixture {path} thiếu mảng `candles`"));
    let candles: Vec<Candle> = arr
        .iter()
        .map(|c| Candle {
            ts: c.get("ts").and_then(|x| x.as_i64()).expect("candle.ts"),
            open: c.get("open").and_then(|x| x.as_f64()).expect("candle.open"),
            high: c.get("high").and_then(|x| x.as_f64()).expect("candle.high"),
            low: c.get("low").and_then(|x| x.as_f64()).expect("candle.low"),
            close: c
                .get("close")
                .and_then(|x| x.as_f64())
                .expect("candle.close"),
            volume: c
                .get("volume")
                .and_then(|x| x.as_f64())
                .expect("candle.volume"),
        })
        .collect();
    (candles, v)
}

/// Chạy các chu kỳ trên fixture rồi trả về NGUYÊN VĂN bảng `cycle<TAB>field<TAB>value`.
///
/// Tất định, KHÔNG mạng, KHÔNG ký, KHÔNG phát (PAPER): mọi cổng được TIÊM.
pub fn run_fixture(fixture_path: &str) -> String {
    let (candles, meta) = load_fixture(fixture_path);

    let out: RefCell<String> = RefCell::new(String::with_capacity(1 << 22));
    {
        let w = |cycle: &str, field: &str, value: &str| {
            let mut s = out.borrow_mut();
            s.push_str(cycle);
            s.push('\t');
            s.push_str(field);
            s.push('\t');
            s.push_str(value);
            s.push('\n');
        };

        // ── CONFIG: hai bên phải in GIỐNG HỆT ──
        w("CONFIG", "firstCycle", &num(FIRST_CYCLE as f64));
        w("CONFIG", "ethUsd", &num(ETH_USD));
        w("CONFIG", "gasPriceWei", &GAS_PRICE_WEI.to_string());
        w("CONFIG", "quoteGasUnits", &QUOTE_GAS_UNITS.to_string());
        w("CONFIG", "quoteFee", &QUOTE_FEE.to_string());
        w("CONFIG", "quoteImpactBps", &num(QUOTE_IMPACT_BPS));
        w(
            "CONFIG",
            "approvalGasUnits",
            &APPROVAL_GAS_UNITS.to_string(),
        );
        w("CONFIG", "setupAmortizeCycles", &num(SETUP_AMORTIZE));
        w("CONFIG", "notionalRefUsd", &num(NOTIONAL_REF));
        w("CONFIG", "exitCostMarginBps", &num(EXIT_COST_MARGIN_BPS));
        w("CONFIG", "costSafetyMult", &num(COST_SAFETY_MULT));
        w("CONFIG", "minNetProfitBps", &num(MIN_NET_PROFIT_BPS));
        w("CONFIG", "minOrderUsd", &num(MIN_ORDER_USD));
        w("CONFIG", "liveNotionalCapUsd", &num(LIVE_NOTIONAL_CAP_USD));
        w(
            "CONFIG",
            "grid.minSpacingBps",
            &num(GRID_CFG.min_spacing_bps),
        );
        w(
            "CONFIG",
            "grid.maxSpacingBps",
            &num(GRID_CFG.max_spacing_bps),
        );
        w(
            "CONFIG",
            "tierUpgradeStreak",
            &TIER_UPGRADE_STREAK.to_string(),
        );
        w(
            "CONFIG",
            "fixture.source",
            meta.get("meta")
                .and_then(|m| m.get("source"))
                .and_then(|s| s.as_str())
                .unwrap_or("?"),
        );
        w(
            "CONFIG",
            "fixture.timeframe",
            meta.get("meta")
                .and_then(|m| m.get("timeframe"))
                .and_then(|s| s.as_str())
                .unwrap_or("?"),
        );
        w("CONFIG", "fixture.closedOnly", "true");
        w("CONFIG", "fixture.count", &candles.len().to_string());
        w(
            "CONFIG",
            "fixture.firstTs",
            &candles.first().map(|c| c.ts).unwrap_or(0).to_string(),
        );
        w(
            "CONFIG",
            "fixture.lastTs",
            &candles.last().map(|c| c.ts).unwrap_or(0).to_string(),
        );

        let gas_usd_swap = gas_cost_usd_raw(QUOTE_GAS_UNITS, GAS_PRICE_WEI, ETH_USD);
        let setup_gas_usd = gas_cost_usd_raw(APPROVAL_GAS_UNITS, GAS_PRICE_WEI, ETH_USD);
        let required_bps = required_target_bps(RequiredTargetInput {
            cost: RoundTripCostInput {
                entry_quote_cost_bps: QUOTE_IMPACT_BPS + (QUOTE_FEE as f64) / 100.0 / 2.0,
                exit_cost_margin_bps: EXIT_COST_MARGIN_BPS,
                gas_usd_entry: gas_usd_swap,
                gas_usd_exit: gas_usd_swap,
                notional_usd: NOTIONAL_REF,
                setup_gas_usd: Some(setup_gas_usd),
                setup_amortize_cycles: Some(SETUP_AMORTIZE),
                approvals_done: Some(false),
            },
            cost_safety_mult: COST_SAFETY_MULT,
            min_net_profit_bps: MIN_NET_PROFIT_BPS,
        });
        w("CONFIG", "requiredTargetBps", &num(required_bps));
        let os_ref = order_size_usd(OrderSizeInput {
            deployable_usd: NOTIONAL_REF,
            min_order_usd: MIN_ORDER_USD,
            live_notional_cap_usd: LIVE_NOTIONAL_CAP_USD,
        });
        w("CONFIG", "orderSizeUsd", &num(os_ref.usd));

        // ── VÒNG CHU KỲ ──
        let conn = open_in_memory().expect("mở SQLite in-memory");
        migrate(&conn).expect("migrate schema (§87/§120)");
        let conn = Rc::new(conn);

        let mut state = RUNNER_INIT;
        let mut tier_state: TierState = initial_tier_state(deployable_at(FIRST_CYCLE), TIER_TH);
        let mut inv_weth: u128 = 0;

        for i in FIRST_CYCLE..candles.len() {
            let cyc = format!("c{i}");
            let window = &candles[0..=i];
            let price = candles[i].close;
            let now_ms = (candles[i].ts + 60_000) as f64;
            let deployable_usd = deployable_at(i);
            let step = next_tier_state(tier_state, deployable_usd, TIER_TH, TIER_UPGRADE_STREAK);
            tier_state = step.state;

            let f = compute_features(window);
            let inputs = CycleInputs {
                now_ms,
                candles: window,
                price,
                atr_pct_1h: f.atr_pct,
                adverse_regime_bars: 0.0,
                deployable_usd,
                min_order_usd: MIN_ORDER_USD,
                live_notional_cap_usd: LIVE_NOTIONAL_CAP_USD,
                required_target_bps: required_bps,
                inventory_weth_raw: inv_weth,
                usdt0_decimals: USDT0_DECIMALS,
                weth_decimals: WETH_DECIMALS,
                usdt0_usd_price: 1.0,
                exit_cfg: EXIT_CFG,
                grid_cfg: Some(GRID_CFG),
                cycle_id: cyc.clone(),
                intent_id: format!("i{i}"),
            };

            let d = run_cycle(state, &inputs);
            let pos = d.state.position;
            let long = pos.position == PositionKind::Long;

            w(
                &cyc,
                "intentType",
                d.intent_type.map(|t| t.as_str()).unwrap_or("HOLD"),
            );
            w(&cyc, "reason", d.reason.as_str());
            w(&cyc, "side", d.side.map(|s| s.as_str()).unwrap_or("-"));
            w(&cyc, "amountInRaw", &d.amount_in_raw.to_string());
            w(&cyc, "orderUsd", &num(d.order_usd));
            w(&cyc, "regime", d.regime.as_str());
            w(&cyc, "dataSufficient", js_bool(f.data_sufficient));
            w(&cyc, "bars", &f.bars.to_string());
            w(&cyc, "atrPct", &num(f.atr_pct));
            w(&cyc, "atrPct1h", &num(f.atr_pct));
            w(&cyc, "atrAbs", &num(f.atr_abs));
            w(&cyc, "adx", &num(f.adx));
            w(&cyc, "plusDI", &num(f.plus_di));
            w(&cyc, "minusDI", &num(f.minus_di));
            w(&cyc, "bbWidthPct", &num(f.bb_width_pct));
            w(&cyc, "ema50SlopePct", &num(f.ema50_slope_pct));
            w(&cyc, "range50Pct", &num(f.range50_pct));
            w(&cyc, "lastClose", &num(f.last_close));
            w(&cyc, "trendStrength", &num(f.scores.trend_strength));
            w(&cyc, "panicScore", &num(f.scores.panic_score));
            w(&cyc, "rangeScore", &num(f.scores.range_score));
            w(&cyc, "gridCenter", &num(d.grid_center));
            w(&cyc, "plannedSpacingBps", &num(d.planned_spacing_bps));
            w(&cyc, "buyLevel", &num(d.buy_level));
            w(&cyc, "requiredTargetBps", &num(d.required_target_bps));
            w(&cyc, "effectiveTargetBps", &num(d.effective_target_bps));
            w(
                &cyc,
                "recenter",
                d.recenter.map(|r| r.as_str()).unwrap_or("-"),
            );
            w(&cyc, "position", pos.position.as_str());
            w(&cyc, "entryPrice", &num(pos.entry_price));
            w(&cyc, "peakPrice", &num(pos.peak_price));
            w(
                &cyc,
                "targetPrice",
                &num(if long {
                    compute_target_price(pos.entry_price, d.effective_target_bps)
                } else {
                    0.0
                }),
            );
            w(
                &cyc,
                "stopPrice",
                &num(if long {
                    compute_stop_price(pos.entry_price, f.atr_pct, EXIT_CFG)
                } else {
                    0.0
                }),
            );
            w(
                &cyc,
                "trailPrice",
                &num(if long {
                    compute_trail_price(pos.peak_price, f.atr_pct, price, EXIT_CFG)
                } else {
                    0.0
                }),
            );
            w(&cyc, "deployableUsd", &num(deployable_usd));
            w(&cyc, "tier", tier_state.tier.as_str());
            w(&cyc, "tierStreak", &tier_state.upgrade_streak.to_string());
            w(
                &cyc,
                "tierChange",
                step.change.map(|c| c.reason.as_str()).unwrap_or("-"),
            );

            if let Some(intent) = d.intent.clone() {
                let ports = ProbePorts {
                    conn: Rc::clone(&conn),
                    cfg: cfg_for(tier_state.tier),
                    now_ms: now_ms as i64,
                    price,
                    deployable_usd,
                    inv_weth,
                };
                let res = Pipeline::new(ports).run(intent);
                w(&cyc, "pipelineOk", js_bool(res.ok));
                w(&cyc, "pipelineSteps", &res.trace.len().to_string());
                w(
                    &cyc,
                    "pipelineReason",
                    res.reason.as_ref().map(|r| r.code.as_str()).unwrap_or("-"),
                );
                w(&cyc, "pipelineBroadcasts", &res.broadcasts.to_string());
                w(&cyc, "pipelineBreakerActive", js_bool(res.breaker.active));
            } else {
                for k in [
                    "pipelineOk",
                    "pipelineSteps",
                    "pipelineReason",
                    "pipelineBroadcasts",
                    "pipelineBreakerActive",
                ] {
                    w(&cyc, k, "-");
                }
            }

            // Sổ ảo TỐI THIỂU (định nghĩa GIỐNG NHAU ở hai bên — xem notes_P9-5 §2)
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
                }
                Some(_) => {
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
                }
                None => state = d.state,
            }
        }
    }

    out.into_inner()
}
