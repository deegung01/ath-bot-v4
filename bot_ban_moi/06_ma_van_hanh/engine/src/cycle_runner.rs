//! Runner chu kỳ (§85) — **port NGUYÊN** từ `argx/src/strategy/cycleRunner.ts` (oracle, chỉ đọc).
//!
//! Ghép chuỗi quyết định của tầng chiến lược:
//! features (§100/§5148) → regime (§31-39) → lưới (§28-30) → vốn/cỡ lệnh (§42-44) → cổng kinh tế (§61)
//! → ENTRY / EXIT / HOLD, LUÔN kèm mã lý do SCREAMING_SNAKE (§108) — kể cả khi HOLD.
//!
//! THUẦN & TẤT ĐỊNH: không I/O, không đọc đồng hồ (`now_ms` truyền vào), không tự sinh id;
//! cùng `(state, inputs)` ⇒ cùng [`CycleDecision`] — đây là điều kiện replay của P4 GATE.
//!
//! Vì sao module này tồn tại ở P9-5: P9-1 đã port các hàm THUẦN (features/grid/exits/economics/
//! capital/regime/tier) và P9-2 đã port tầng cổng + pipeline, nhưng **chưa có ai ghép chúng thành
//! quyết định chu kỳ** trong Rust. Không có tầng này thì "đối chiếu vi sai ở tầng chu kỳ" (P9-5)
//! không thể chạy: pipeline Rust chỉ nhận `TradeIntent` — mà `TradeIntent` lại do CHÍNH runner sinh ra.
//!
//! Biên giới trách nhiệm (đọc trước khi "bổ sung" cổng vào đây):
//!  - cổng chi phí/chất lượng §68 (gas trần, impact, lệch feed, kinh tế quote) nằm ở [`crate::gates`] —
//!    runner KHÔNG lặp lại; lệnh thoát không bị BỎ cổng mà được NỚI trần (PROTECTIVE × hệ số, TRAIL đầy đủ).
//!  - `required_target_bps` do tầng gọi tính từ quote+gas THẬT (§45/§61) — runner chỉ tiêu thụ, không bịa.
//!  - cổng kinh tế ở đây đúng một phép so §61: `planned_spacing_bps >= required_target_bps` mới được ENTRY.

use crate::capital::{
    order_size_usd, sell_size_raw, to_raw_amount_usd, OrderSizeCode, OrderSizeInput, SellSizeCode,
    SellSizeInput,
};
use crate::exits::{
    decide_exit, decide_protective_only, mark_price, on_fill, ExitConfig, ExitCtx, ExitIntent,
    ExitReasonCode, FillEvent, FillKind, PositionState, ProtectiveExitCtx, FLAT_STATE,
};
use crate::features::compute_features;
use crate::grid::{
    decide_recenter, plan_grid_default, GridConfig, RecenterContext, RecenterReason, GRID_DEFAULTS,
};
use crate::pipeline::{IntentType, Side, TradeIntent};
use crate::regime::{classify_regime, regime_allows_entry, Candle, Regime};

/// Bộ nhớ của runner GIỮA các tick (§86 — persist state, không resume từ trí nhớ cũ):
/// vị thế micro, tâm lưới + regime lúc dựng tâm (§30), mốc dựng tâm, và biên độ lúc vào lệnh
/// (đầu vào `ExitCtx.planned_spacing_bps` — target của vị thế không được đổi theo lưới đang trôi).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RunnerState {
    pub position: PositionState,
    /// Tâm lưới đang hoạt động; 0 = chưa từng dựng (§30 "center invalid").
    pub grid_center: f64,
    /// Regime lúc dựng tâm (`prevRegime` của §30).
    pub grid_regime: Regime,
    /// Mốc dựng lại tâm gần nhất (ms); 0 = chưa từng dựng.
    pub last_recenter_ms: f64,
    /// Biên độ lưới KẾ HOẠCH lúc vào lệnh (bps); 0 khi chưa vào. [`apply_fill`] ghi lại khi BUY khớp.
    pub entry_spacing_bps: f64,
}

/// Trạng thái khởi đầu — FLAT, chưa có lưới (`RUNNER_INIT` của bản TS).
pub const RUNNER_INIT: RunnerState = RunnerState {
    position: FLAT_STATE,
    grid_center: 0.0,
    grid_regime: Regime::Quiet,
    last_recenter_ms: 0.0,
    entry_spacing_bps: 0.0,
};

/// Đầu vào một chu kỳ — mọi thứ đến từ ngoài (caller), runner không tự đi lấy.
#[derive(Debug, Clone)]
pub struct CycleInputs<'a> {
    /// Mốc thời gian chu kỳ (ms) — caller truyền, runner KHÔNG đọc đồng hồ.
    pub now_ms: f64,
    /// Nến ĐÃ ĐÓNG của khung chính. `< MIN_HISTORY_BARS` ⇒ không giao dịch.
    pub candles: &'a [Candle],
    /// Giá hiện tại (feed mid) — trigger lưới / trail / recenter; KHÔNG thay thế nến.
    pub price: f64,
    /// ATR14(1h)/close × 100 (%) — đúng đơn vị `ExitCtx` (khung khác với `candles`).
    pub atr_pct_1h: f64,
    /// Số nến ĐÃ ĐÓNG liên tiếp trong regime xấu — debounce thoát theo regime (Part D).
    pub adverse_regime_bars: f64,
    /// §42: totalEquity − gasReserve.
    pub deployable_usd: f64,
    /// MIN_ORDER_USD (§169) — sàn lệnh; runner KHÔNG BAO GIỜ phát lệnh dưới mức này.
    pub min_order_usd: f64,
    /// LIVE_NOTIONAL_CAP_USD (D11) — trần per-trade, chỉ CẮT cỡ lệnh, không chặn giao dịch.
    pub live_notional_cap_usd: f64,
    /// §61: ngưỡng lợi nhuận cần (bps) — tầng gọi tính từ quote+gas thật (§45), runner tiêu thụ.
    pub required_target_bps: f64,
    /// Tồn kho WETH thô — SELL chỉ được phát khi > 0 (P4 GATE: không bao giờ SELL rỗng).
    pub inventory_weth_raw: u128,
    /// Decimals USDT0 (allowlist Arbitrum: 6) — cho `to_raw_amount_usd` của chiều BUY.
    pub usdt0_decimals: u32,
    /// Decimals WETH (allowlist Arbitrum: 18) — cho `sell_size_raw` của chiều SELL.
    pub weth_decimals: u32,
    /// Giá USD của 1 USDT0 (§46: BUY = USDT0 → WETH, giao dịch giá theo USD).
    pub usdt0_usd_price: f64,
    /// Tham số thoát (§169: STOP_ATR_MULT, STOP_MIN_BPS, MAX_HOLD_HOURS, TRAIL_ATR_MULT).
    pub exit_cfg: ExitConfig,
    /// Tham số lưới; mặc định [`GRID_DEFAULTS`] (§169).
    pub grid_cfg: Option<GridConfig>,
    /// Id chu kỳ / id ý định — tầng gọi sinh; replay tất định thì dùng lại id đã ghi (§87).
    pub cycle_id: String,
    pub intent_id: String,
}

/// Mã lý do của runner (§108) — HỢP của mã riêng với mã chảy xuyên từ các module con
/// (một nguồn sự thật: `order_size_usd`, `sell_size_raw`, `decide_exit`), không chép lại chuỗi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CycleReasonCode {
    DataInsufficient,
    RegimeBlocked,
    CenterInvalid,
    InsufficientEconomicEdge,
    WaitBuyLevel,
    InvalidAmount,
    EntryReady,
    /// `CAPITAL_TOO_LOW | ORDER_BELOW_MIN_ORDER | ABOVE_LIVE_CAP` (mã từ chối lấy NGUYÊN từ `order_size_usd`).
    OrderSize(OrderSizeCode),
    /// `SELL_NO_INVENTORY`.
    SellSize(SellSizeCode),
    /// `DATA_INVALID | WAIT_EXIT | STOP_ATR | TIME_STOP | REGIME_EXIT | TRAIL_GIVEBACK | TARGET_HIT | NO_POSITION`.
    Exit(ExitReasonCode),
}

impl CycleReasonCode {
    pub fn as_str(self) -> &'static str {
        match self {
            CycleReasonCode::DataInsufficient => "DATA_INSUFFICIENT",
            CycleReasonCode::RegimeBlocked => "REGIME_BLOCKED",
            CycleReasonCode::CenterInvalid => "CENTER_INVALID",
            CycleReasonCode::InsufficientEconomicEdge => "INSUFFICIENT_ECONOMIC_EDGE",
            CycleReasonCode::WaitBuyLevel => "WAIT_BUY_LEVEL",
            CycleReasonCode::InvalidAmount => "INVALID_AMOUNT",
            CycleReasonCode::EntryReady => "ENTRY_READY",
            CycleReasonCode::OrderSize(c) => c.as_str(),
            CycleReasonCode::SellSize(c) => c.as_str(),
            CycleReasonCode::Exit(c) => c.as_str(),
        }
    }
}

/// Quyết định một chu kỳ — bản ghi audit: đọc được là hiểu vì sao (§108).
#[derive(Debug, Clone, PartialEq)]
pub struct CycleDecision {
    /// Ý định thật của pipeline (§45) — `None` khi HOLD.
    pub intent: Option<TradeIntent>,
    pub intent_type: Option<IntentType>,
    pub side: Option<Side>,
    /// Raw token-unit (BUY: USDT0; SELL: WETH); 0 khi HOLD.
    pub amount_in_raw: u128,
    /// LUÔN có mã SCREAMING_SNAKE (§108) — không nhánh im lặng.
    pub reason: CycleReasonCode,
    /// State kế tiếp để persist (§86): đỉnh giá, tâm lưới, regime lưới.
    pub state: RunnerState,
    pub regime: Regime,
    /// Tâm lưới đang dùng (0 = chưa dựng).
    pub grid_center: f64,
    /// Mức MUA của lưới (0 khi không áp dụng — nhánh LONG không đánh giá trigger vào).
    pub buy_level: f64,
    /// Biên độ lưới ATR (§29); với LONG là biên độ đã vào lệnh.
    pub planned_spacing_bps: f64,
    /// §61 — ngưỡng cần (tầng gọi tính sẵn).
    pub required_target_bps: f64,
    /// `max(planned_spacing_bps, required_target_bps)` — target hiệu dụng (§61).
    pub effective_target_bps: f64,
    /// Cỡ lệnh USD đã duyệt cho ENTRY (0 với HOLD/EXIT).
    pub order_usd: f64,
    /// Lý do của lần xét dựng lại tâm (§30) — `None` khi nhánh LONG không xét.
    pub recenter: Option<RecenterReason>,
}

/// Tham số dựng [`CycleDecision`] — trường vắng mặt lấy mặc định "không áp dụng"
/// (đúng `buildDecision` của bản TS: `a.x ?? default`, riêng `gridCenter` mặc định theo `state`).
pub struct BuildArgs {
    pub state: RunnerState,
    pub reason: CycleReasonCode,
    pub regime: Regime,
    pub grid_center: Option<f64>,
    pub buy_level: Option<f64>,
    pub planned_spacing_bps: Option<f64>,
    pub required_target_bps: Option<f64>,
    pub order_usd: Option<f64>,
    pub recenter: Option<RecenterReason>,
    pub intent: Option<TradeIntent>,
    pub intent_type: Option<IntentType>,
    pub side: Option<Side>,
    pub amount_in_raw: Option<u128>,
}

/// `buildDecision` của bản TS — mọi trường thiếu lấy mặc định, `effectiveTargetBps = max(planned, required)`.
fn build_decision(a: BuildArgs) -> CycleDecision {
    let planned = a.planned_spacing_bps.unwrap_or(0.0);
    let required = a.required_target_bps.unwrap_or(0.0);
    CycleDecision {
        intent: a.intent,
        intent_type: a.intent_type,
        side: a.side,
        amount_in_raw: a.amount_in_raw.unwrap_or(0),
        reason: a.reason,
        state: a.state,
        regime: a.regime,
        grid_center: a.grid_center.unwrap_or(a.state.grid_center),
        buy_level: a.buy_level.unwrap_or(0.0),
        planned_spacing_bps: planned,
        required_target_bps: required,
        effective_target_bps: crate::regime::js_max(planned, required),
        order_usd: a.order_usd.unwrap_or(0.0),
        recenter: a.recenter,
    }
}

/// Dựng `BuildArgs` "trần" (mọi trường "không áp dụng") — giữ chữ ký hàm gọn như bản TS.
fn args(state: RunnerState, reason: CycleReasonCode, regime: Regime) -> BuildArgs {
    BuildArgs {
        state,
        reason,
        regime,
        grid_center: None,
        buy_level: None,
        planned_spacing_bps: None,
        required_target_bps: None,
        order_usd: None,
        recenter: None,
        intent: None,
        intent_type: None,
        side: None,
        amount_in_raw: None,
    }
}

/// Cấu hình lưới hợp lệ? (NaN trong cfg sẽ đầu độc spacing ⇒ phải chặn TRƯỚC khi tính, §108.)
fn valid_grid_cfg(c: GridConfig) -> bool {
    if !c.atr_mult.is_finite() || c.atr_mult < 0.0 {
        return false;
    }
    if !c.min_spacing_bps.is_finite() || c.min_spacing_bps <= 0.0 {
        return false;
    }
    if !c.max_spacing_bps.is_finite() || c.max_spacing_bps < c.min_spacing_bps {
        return false;
    }
    if !c.recenter_atr_mult.is_finite() || c.recenter_atr_mult < 0.0 {
        return false;
    }
    if !c.min_recenter_interval_min.is_finite() || c.min_recenter_interval_min < 0.0 {
        return false;
    }
    true
}

/// Mọi số đầu vào dùng được chưa (§100 tinh thần). NaN lọt qua so sánh (NaN < x luôn false)
/// là lỗi im lặng nguy hiểm nhất — nên chặn ở cửa, trả `DATA_INVALID` thay vì quyết định bừa.
/// `required_target_bps` cho phép `+∞` (chi phí vô hạn = không đủ biên ⇒ từ chối ở cổng kinh tế),
/// nhưng KHÔNG cho NaN/số âm.
pub fn inputs_usable(inputs: &CycleInputs<'_>, grid_cfg: GridConfig) -> bool {
    if !inputs.now_ms.is_finite() || inputs.now_ms < 0.0 {
        return false;
    }
    if !inputs.price.is_finite() || inputs.price <= 0.0 {
        return false;
    }
    if !inputs.atr_pct_1h.is_finite() || inputs.atr_pct_1h < 0.0 {
        return false;
    }
    if !inputs.adverse_regime_bars.is_finite() || inputs.adverse_regime_bars < 0.0 {
        return false;
    }
    if !inputs.deployable_usd.is_finite() {
        return false;
    }
    if !inputs.min_order_usd.is_finite() || inputs.min_order_usd <= 0.0 {
        return false;
    }
    if !inputs.live_notional_cap_usd.is_finite() || inputs.live_notional_cap_usd <= 0.0 {
        return false;
    }
    if inputs.required_target_bps.is_nan() || inputs.required_target_bps < 0.0 {
        return false;
    }
    if !inputs.usdt0_usd_price.is_finite() || inputs.usdt0_usd_price <= 0.0 {
        return false;
    }
    if inputs.usdt0_decimals > 36 {
        return false;
    }
    if inputs.weth_decimals > 36 {
        return false;
    }
    if !valid_grid_cfg(grid_cfg) {
        return false;
    }
    if inputs.cycle_id.is_empty() {
        return false;
    }
    if inputs.intent_id.is_empty() {
        return false;
    }
    true
}

/// Runner chu kỳ — điểm vào duy nhất. Thứ tự ghép đúng chuỗi P4:
/// 1) cửa dữ liệu: inputs hỏng ⇒ `DATA_INVALID`; thiếu nến (< 400 đóng, §100/§5148) ⇒ HOLD
///    `DATA_INSUFFICIENT` (KHÔNG ENTRY — regime lúc này không phải kết luận); riêng vị thế đang LONG
///    còn tồn kho thì stop ATR + time stop VẪN chạy (`decide_protective_only`, SỬA 2);
/// 2) đang LONG ⇒ quản lý thoát (Part D): PROTECTIVE trước, không bao giờ SELL khi ví hết WETH;
/// 3) đang FLAT ⇒ tìm điểm vào: regime cổng (§32-39) → lưới (§28-30) → vốn (§42-44)
///    → cổng kinh tế (§61) → trigger mức MUA → ENTRY.
pub fn run_cycle(state: RunnerState, inputs: &CycleInputs<'_>) -> CycleDecision {
    let grid_cfg = inputs.grid_cfg.unwrap_or(GRID_DEFAULTS);
    let f = compute_features(inputs.candles);
    let metrics = classify_regime(inputs.candles);

    // 1) Cửa dữ liệu — trước mọi quyết định.
    if !inputs_usable(inputs, grid_cfg) {
        let mut a = args(
            state,
            CycleReasonCode::Exit(ExitReasonCode::DataInvalid),
            metrics.regime,
        );
        a.required_target_bps = Some(if inputs.required_target_bps.is_finite() {
            inputs.required_target_bps
        } else {
            0.0
        });
        return build_decision(a);
    }
    if !metrics.data_sufficient {
        // §100 ("pause new trading") + §5148 + SỬA 2: vị thế LONG còn tồn kho vẫn phải THOÁT ĐƯỢC.
        if state.position.position == crate::exits::PositionKind::Long
            && inputs.inventory_weth_raw > 0
        {
            let guard = decide_protective_only(
                state.position,
                ProtectiveExitCtx {
                    now_ms: inputs.now_ms,
                    price: inputs.price,
                    atr_pct_1h: inputs.atr_pct_1h,
                },
                inputs.exit_cfg,
            );
            if guard.intent == Some(ExitIntent::ProtectiveExit) {
                let sell = sell_size_raw(SellSizeInput {
                    inventory_raw: inputs.inventory_weth_raw,
                    decimals: inputs.weth_decimals,
                });
                if sell.reason.is_none() && sell.raw > 0 {
                    let intent = TradeIntent {
                        intent_id: inputs.intent_id.clone(),
                        cycle_id: inputs.cycle_id.clone(),
                        intent_type: IntentType::ProtectiveExit,
                        side: Side::Sell,
                        amount_in_raw: sell.raw,
                        planned_spacing_bps: state.entry_spacing_bps,
                        created_at_ms: inputs.now_ms as i64,
                    };
                    let mut a = args(state, CycleReasonCode::Exit(guard.reason), metrics.regime);
                    a.grid_center = Some(state.grid_center);
                    a.buy_level = Some(0.0);
                    a.planned_spacing_bps = Some(state.entry_spacing_bps);
                    a.required_target_bps = Some(inputs.required_target_bps);
                    a.intent = Some(intent);
                    a.intent_type = Some(IntentType::ProtectiveExit);
                    a.side = Some(Side::Sell);
                    a.amount_in_raw = Some(sell.raw);
                    return build_decision(a);
                }
            }
        }
        return build_decision(args(
            state,
            CycleReasonCode::DataInsufficient,
            metrics.regime,
        ));
    }

    // 2) Đang LONG — quản lý vị thế. Cổng chi phí không có mặt ở đây (Part D).
    if state.position.position == crate::exits::PositionKind::Long {
        let marked = mark_price(state.position, inputs.price);
        let base = RunnerState {
            position: marked,
            ..state
        };
        if inputs.inventory_weth_raw == 0 {
            // Bất đối xứng trạng thái — rung chuông (§88), tuyệt đối không phát SELL rỗng (P4 GATE).
            let mut a = args(
                base,
                CycleReasonCode::SellSize(SellSizeCode::SellNoInventory),
                metrics.regime,
            );
            fill_long_common(&mut a, state, inputs);
            return build_decision(a);
        }

        let ex = decide_exit(
            marked,
            ExitCtx {
                now_ms: inputs.now_ms,
                price: inputs.price,
                atr_pct_1h: inputs.atr_pct_1h,
                regime: metrics.regime,
                adverse_regime_bars: inputs.adverse_regime_bars,
                planned_spacing_bps: state.entry_spacing_bps,
                required_target_bps: inputs.required_target_bps,
            },
            inputs.exit_cfg,
        );
        if ex.intent.is_none() {
            let mut a = args(base, CycleReasonCode::Exit(ex.reason), metrics.regime);
            fill_long_common(&mut a, state, inputs);
            return build_decision(a);
        }

        let sell = sell_size_raw(SellSizeInput {
            inventory_raw: inputs.inventory_weth_raw,
            decimals: inputs.weth_decimals,
        });
        if sell.reason.is_some() || sell.raw == 0 {
            let mut a = args(
                base,
                CycleReasonCode::SellSize(SellSizeCode::SellNoInventory),
                metrics.regime,
            );
            fill_long_common(&mut a, state, inputs);
            return build_decision(a);
        }

        let exit_intent = ex.intent.expect("đã kiểm is_none ở trên");
        // Cùng một tập giá trị (TARGET/TRAIL/PROTECTIVE) — `ExitIntent` của Part D và `IntentType` của
        // tầng cổng §68 là hai kiểu khác nhau, nên đổi tường minh chứ không cast ngầm.
        let exit_type = match exit_intent {
            ExitIntent::TargetExit => IntentType::TargetExit,
            ExitIntent::TrailExit => IntentType::TrailExit,
            ExitIntent::ProtectiveExit => IntentType::ProtectiveExit,
        };
        let intent = TradeIntent {
            intent_id: inputs.intent_id.clone(),
            cycle_id: inputs.cycle_id.clone(),
            intent_type: exit_type,
            side: Side::Sell,
            amount_in_raw: sell.raw,
            planned_spacing_bps: state.entry_spacing_bps,
            created_at_ms: inputs.now_ms as i64,
        };
        let mut a = args(base, CycleReasonCode::Exit(ex.reason), metrics.regime);
        fill_long_common(&mut a, state, inputs);
        a.intent = Some(intent);
        a.intent_type = Some(exit_type);
        a.side = Some(Side::Sell);
        a.amount_in_raw = Some(sell.raw);
        return build_decision(a);
    }

    // 3) FLAT — tìm điểm vào.
    // 3a) Cổng regime (§32-39; `regime_allows_entry` đòi đủ dữ liệu + không phải trend_down — long-only D2).
    if !regime_allows_entry(&metrics) {
        return build_decision(args(state, CycleReasonCode::RegimeBlocked, metrics.regime));
    }

    // 3b) Lưới (§28-30): kế hoạch tính từ nến; tâm là TRẠNG THÁI — chỉ đổi khi `decide_recenter` cho phép.
    let plan = match plan_grid_default(inputs.candles, f.atr_pct, grid_cfg) {
        Some(p) => p,
        None => return build_decision(args(state, CycleReasonCode::CenterInvalid, metrics.regime)),
    };
    let rc = decide_recenter(
        RecenterContext {
            center: state.grid_center,
            price: inputs.price,
            atr_abs: f.atr_abs,
            regime: metrics.regime,
            prev_regime: state.grid_regime,
            last_recenter_ms: state.last_recenter_ms,
            now_ms: inputs.now_ms,
        },
        grid_cfg,
    );
    let center = if rc.recenter {
        plan.center
    } else {
        state.grid_center
    };
    let next_state = if rc.recenter {
        RunnerState {
            grid_center: plan.center,
            grid_regime: metrics.regime,
            last_recenter_ms: inputs.now_ms,
            ..state
        }
    } else {
        state
    };
    if !center.is_finite() || center <= 0.0 {
        // Tâm chưa dựng được (hoặc đang trong cooldown dựng lại — §30 "never recenter on every tick").
        let mut a = args(next_state, CycleReasonCode::CenterInvalid, metrics.regime);
        a.recenter = Some(rc.reason);
        return build_decision(a);
    }
    let buy = crate::grid::buy_level(center, plan.spacing_bps);

    // 3c) Vốn + cỡ lệnh (§42-44). Mã từ chối lấy NGUYÊN từ `order_size_usd` (một nguồn sự thật).
    let os = order_size_usd(OrderSizeInput {
        deployable_usd: inputs.deployable_usd,
        min_order_usd: inputs.min_order_usd,
        live_notional_cap_usd: inputs.live_notional_cap_usd,
    });
    if os.usd <= 0.0 || os.usd < inputs.min_order_usd {
        let reason = match os.reason {
            Some(c) => CycleReasonCode::OrderSize(c),
            None => CycleReasonCode::OrderSize(OrderSizeCode::OrderBelowMinOrder),
        };
        return build_decision(flat_common(
            next_state,
            reason,
            metrics.regime,
            center,
            buy,
            plan.spacing_bps,
            inputs,
            rc.reason,
        ));
    }

    // 3d) Cổng kinh tế §61: biên độ lưới phải phủ được chi phí vòng tròn + lợi nhuận tối thiểu.
    if plan.spacing_bps < inputs.required_target_bps {
        return build_decision(flat_common(
            next_state,
            CycleReasonCode::InsufficientEconomicEdge,
            metrics.regime,
            center,
            buy,
            plan.spacing_bps,
            inputs,
            rc.reason,
        ));
    }

    // 3e) Trigger (§28 "Price Trigger"): chỉ vào khi giá đã chạm/dưới mức MUA — không đuổi giá.
    if inputs.price > buy {
        return build_decision(flat_common(
            next_state,
            CycleReasonCode::WaitBuyLevel,
            metrics.regime,
            center,
            buy,
            plan.spacing_bps,
            inputs,
            rc.reason,
        ));
    }

    // 3f) Cỡ lệnh raw — số học tiền bằng số nguyên (`to_raw_amount_usd` floor, không tiêu quá USD cho phép).
    let amount_raw = to_raw_amount_usd(os.usd, inputs.usdt0_usd_price, inputs.usdt0_decimals);
    if amount_raw == 0 {
        return build_decision(flat_common(
            next_state,
            CycleReasonCode::InvalidAmount,
            metrics.regime,
            center,
            buy,
            plan.spacing_bps,
            inputs,
            rc.reason,
        ));
    }
    let intent = TradeIntent {
        intent_id: inputs.intent_id.clone(),
        cycle_id: inputs.cycle_id.clone(),
        intent_type: IntentType::Entry,
        side: Side::Buy,
        amount_in_raw: amount_raw,
        planned_spacing_bps: plan.spacing_bps,
        created_at_ms: inputs.now_ms as i64,
    };
    let mut a = flat_common(
        next_state,
        CycleReasonCode::EntryReady,
        metrics.regime,
        center,
        buy,
        plan.spacing_bps,
        inputs,
        rc.reason,
    );
    a.intent = Some(intent);
    a.intent_type = Some(IntentType::Entry);
    a.side = Some(Side::Buy);
    a.amount_in_raw = Some(amount_raw);
    a.order_usd = Some(os.usd);
    build_decision(a)
}

/// Các trường `common` của nhánh LONG (bản TS: `common` trong `if (state.position.position === 'LONG')`).
fn fill_long_common(a: &mut BuildArgs, state: RunnerState, inputs: &CycleInputs<'_>) {
    a.grid_center = Some(state.grid_center);
    a.buy_level = Some(0.0);
    a.planned_spacing_bps = Some(state.entry_spacing_bps);
    a.required_target_bps = Some(inputs.required_target_bps);
}

/// Các trường `common` của nhánh FLAT sau khi đã có tâm/mức mua.
#[allow(clippy::too_many_arguments)]
fn flat_common(
    state: RunnerState,
    reason: CycleReasonCode,
    regime: Regime,
    center: f64,
    buy: f64,
    spacing_bps: f64,
    inputs: &CycleInputs<'_>,
    recenter: RecenterReason,
) -> BuildArgs {
    let mut a = args(state, reason, regime);
    a.grid_center = Some(center);
    a.buy_level = Some(buy);
    a.planned_spacing_bps = Some(spacing_bps);
    a.required_target_bps = Some(inputs.required_target_bps);
    a.recenter = Some(recenter);
    a
}

/// Áp sự kiện khớp lệnh vào state (§86): BUY → LONG (ghi biên độ lúc vào lệnh nếu caller đưa),
/// EXIT → FLAT (reset sạch). BUY khi đang LONG bị bỏ qua (§87 — một vị thế duy nhất).
///
/// Caller NÊN truyền biên độ từ quyết định ENTRY để target của vị thế không trôi theo lưới.
pub fn apply_fill(
    state: RunnerState,
    fill: FillEvent,
    entry_spacing_bps: Option<f64>,
) -> RunnerState {
    let position = on_fill(state.position, fill);
    if fill.kind == FillKind::Buy
        && state.position.position == crate::exits::PositionKind::Flat
        && position.position == crate::exits::PositionKind::Long
    {
        return RunnerState {
            position,
            entry_spacing_bps: entry_spacing_bps.unwrap_or(state.entry_spacing_bps),
            ..state
        };
    }
    if fill.kind == FillKind::Exit && position.position == crate::exits::PositionKind::Flat {
        return RunnerState {
            position,
            entry_spacing_bps: 0.0,
            ..state
        };
    }
    RunnerState { position, ..state }
}
