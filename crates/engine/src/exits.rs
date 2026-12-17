//! Máy trạng thái vị thế + quyết định THOÁT — Part D (§85-86, §99), mã lý do §108.
//!
//! **Port NGUYÊN** từ `argx/src/strategy/exits.ts`.
//!
//! THUẦN: `now_ms` truyền vào; không đọc đồng hồ, không I/O, không DB. Vòng lặp chuẩn của engine:
//! ```text
//! state = mark_price(state, price);        // §99: đỉnh chỉ tăng — phải lưu giữa các tick
//! d     = decide_exit(state, ctx, cfg);    // { intent, reason } — KHÔNG sửa state
//! state = on_fill(state, fill);            // BUY khớp: FLAT->LONG; exit khớp: LONG->FLAT (reset)
//! ```
//!
//! Tầng này CỐ Ý không tự áp cổng chi phí/kinh tế (gas trần, impact, lệch feed, economics): các cổng đó
//! nằm ở tầng cổng §68 (P9-2) — TARGET_EXIT còn phải qua `economicsValid`; TRAIL/PROTECTIVE được miễn để
//! vị thế đang lỗ luôn thoát được. Ở đây chỉ luật giá/đỉnh/thời gian/regime.
//!
//! Thứ tự xét khi LONG (Part D: "risk-REDUCING exits must never be blocked"; §I.8 "PROTECTIVE exits
//! first"): PROTECTIVE (stop ATR → time stop → regime xấu) TRƯỚC, rồi mới tới chế độ:
//!   - regime BULL (`trend_up`): §99 — trailing THAY THẾ target; trail chỉ bật sau khi lãi đỉnh
//!     ≥ `requiredTargetBps`, thoát khi giá ≤ trailPrice;
//!   - còn lại: chốt lời khi giá ≥ `entry × exp(max(plannedSpacingBps, requiredTargetBps))`.
//!
//! Mọi nhánh trả mã SCREAMING_SNAKE; không có nhánh im lặng.
//!
//! Đơn vị: `atr_pct_1h` tính bằng PHẦN TRĂM như `RegimeMetrics.atr_pct` (= ATR14(1h)/close × 100);
//! công thức Part D viết atrPct dạng phân số nên trong đây chia 100 trước khi áp.

use crate::regime::{js_max, js_min, Regime};

/// Ý định thoát (khớp `IntentType` của tầng cổng §68).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitIntent {
    TargetExit,
    TrailExit,
    ProtectiveExit,
}

impl ExitIntent {
    pub fn as_str(self) -> &'static str {
        match self {
            ExitIntent::TargetExit => "TARGET_EXIT",
            ExitIntent::TrailExit => "TRAIL_EXIT",
            ExitIntent::ProtectiveExit => "PROTECTIVE_EXIT",
        }
    }
}

/// Mã lý do (§108) — mọi quyết định đều có mã, kể cả khi KHÔNG thoát.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitReasonCode {
    NoPosition,
    DataInvalid,
    WaitExit,
    StopAtr,
    TimeStop,
    RegimeExit,
    TrailGiveback,
    TargetHit,
}

impl ExitReasonCode {
    pub fn as_str(self) -> &'static str {
        match self {
            ExitReasonCode::NoPosition => "NO_POSITION",
            ExitReasonCode::DataInvalid => "DATA_INVALID",
            ExitReasonCode::WaitExit => "WAIT_EXIT",
            ExitReasonCode::StopAtr => "STOP_ATR",
            ExitReasonCode::TimeStop => "TIME_STOP",
            ExitReasonCode::RegimeExit => "REGIME_EXIT",
            ExitReasonCode::TrailGiveback => "TRAIL_GIVEBACK",
            ExitReasonCode::TargetHit => "TARGET_HIT",
        }
    }
}

/// Trạng thái vị thế MICRO (Part D: đúng một vị thế). §85: FLAT↔CLOSED, LONG↔ENTERED/WAIT_EXIT.
///
/// `Corrupt` tương ứng giá trị KHÔNG nhận ra nạp từ DB hỏng (bản TS là union chuỗi nên `'MOON'` vẫn
/// biểu diễn được). Giữ biến thể này để **port đúng cái bẫy**: state rác ⇒ `DATA_INVALID`, KHÔNG im lặng
/// (§85/§108). Với `on_fill`, `Corrupt` xử sự như `Flat` (đúng như bản TS, vì TS chỉ so `=== 'LONG'`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionKind {
    Flat,
    Long,
    Corrupt,
}

impl PositionKind {
    /// Chuỗi đúng như oracle TS cho hai trạng thái hợp lệ; `Corrupt` (giá trị lạ nạp từ DB) trả
    /// `"CORRUPT"` — bản TS sẽ in nguyên giá trị lạ đó, nhưng cả hai bên đều coi nó là DATA_INVALID.
    pub fn as_str(self) -> &'static str {
        match self {
            PositionKind::Flat => "FLAT",
            PositionKind::Long => "LONG",
            PositionKind::Corrupt => "CORRUPT",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionState {
    pub position: PositionKind,
    pub entry_price: f64,
    pub entry_at_ms: f64,
    /// Đỉnh giá kể từ khi vào lệnh (§99) — chỉ tăng; xem [`mark_price`].
    pub peak_price: f64,
}

/// FLAT không mang dữ liệu cũ: mọi trường = 0.
pub const FLAT_STATE: PositionState = PositionState {
    position: PositionKind::Flat,
    entry_price: 0.0,
    entry_at_ms: 0.0,
    peak_price: 0.0,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExitDecision {
    pub intent: Option<ExitIntent>,
    pub reason: ExitReasonCode,
}

/// Đầu vào thị trường/engine cho một lần quyết định.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExitCtx {
    pub now_ms: f64,
    /// Giá hiện tại (feed mid, tươi).
    pub price: f64,
    /// ATR14(1h)/close × 100 (%) — đúng đơn vị `RegimeMetrics.atr_pct`.
    pub atr_pct_1h: f64,
    pub regime: Regime,
    /// Số nến ĐÃ ĐÓNG liên tiếp trong regime xấu (Part D: debounce 1 nến; 0 = chưa xác nhận).
    pub adverse_regime_bars: f64,
    /// Biên độ lưới lúc vào lệnh — `plannedSpacingBps` (§45, Part C).
    pub planned_spacing_bps: f64,
    /// §61 — engine tính từ chi phí thực; strategy chỉ tiêu thụ (§45), KHÔNG tự tính.
    pub required_target_bps: f64,
}

/// Tham số cấu hình thoát — tên theo §169 (STOP_ATR_MULT, STOP_MIN_BPS, …).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExitConfig {
    pub stop_atr_mult: f64,
    pub stop_min_bps: f64,
    pub stop_max_bps: f64,
    pub max_hold_hours: f64,
    pub trail_atr_mult: f64,
}

/// Sự kiện khớp lệnh để chuyển trạng thái.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillKind {
    Buy,
    Exit,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FillEvent {
    pub kind: FillKind,
    /// Giá khớp THỰC TẾ (exec price) — entry ghi theo giá này, không theo giá tín hiệu.
    pub price: f64,
    pub at_ms: f64,
}

const MS_PER_HOUR: f64 = 3_600_000.0;
const BPS: f64 = 10_000.0;

#[inline]
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    js_min(hi, js_max(lo, v))
}

/// Chế độ TRAIL: BULL_TREND (§35: "exit mode -> TRAIL_EXIT") — trong P3 regime, `trend_up` là ánh xạ.
/// BREAKOUT_UP (§37) cũng đi TRAIL; P3 chưa tách được breakout nên tầng trên truyền `trend_up`.
pub fn is_trail_mode(regime: Regime) -> bool {
    regime == Regime::TrendUp
}

/// Regime xấu buộc thoát bảo vệ (§36 BEAR_TREND; §38/§39 BREAKOUT_DOWN/PANIC — debounce ở ctx).
/// `volatile` KHÔNG tính: P3 vẫn cho vào lệnh ở volatile (`regime_allows_entry`), tức không phải PANIC.
pub fn is_adverse_exit_regime(regime: Regime) -> bool {
    regime == Regime::TrendDown
}

/// `stopPrice` (Part D): `entry × (1 − clamp(STOP_ATR_MULT × atrPct(1h) × 1e4, STOP_MIN_BPS, STOP_MAX_BPS) / 1e4)`.
pub fn compute_stop_price(entry_price: f64, atr_pct_1h: f64, cfg: ExitConfig) -> f64 {
    let raw_bps = cfg.stop_atr_mult * (atr_pct_1h / 100.0) * BPS;
    let bps = clamp(raw_bps, cfg.stop_min_bps, cfg.stop_max_bps);
    entry_price * (1.0 - bps / BPS)
}

/// `trailPrice` (§99): `đỉnh − TRAIL_ATR_MULT × ATR14(1h)`; ATR(1h) quy ra USD theo giá hiện tại.
pub fn compute_trail_price(peak_price: f64, atr_pct_1h: f64, price: f64, cfg: ExitConfig) -> f64 {
    peak_price - cfg.trail_atr_mult * (atr_pct_1h / 100.0) * price
}

/// `targetPrice` (Part C): `entry × exp(targetSpacingBps/1e4)`, `targetSpacingBps = max(planned, required)` (§45/§61).
pub fn compute_target_price(entry_price: f64, target_spacing_bps: f64) -> f64 {
    entry_price * (target_spacing_bps / BPS).exp()
}

/// Cập nhật đỉnh (§99): chỉ tăng, chỉ khi LONG, bỏ qua giá không dùng được.
/// Gọi trước [`decide_exit`] mỗi tick để đỉnh sống qua các lần gọi.
pub fn mark_price(state: PositionState, price: f64) -> PositionState {
    if state.position != PositionKind::Long {
        return state;
    }
    if !price.is_finite() || price <= 0.0 {
        return state;
    }
    if price <= state.peak_price {
        return state;
    }
    PositionState {
        peak_price: price,
        ..state
    }
}

/// Chuyển trạng thái khi lệnh khớp:
///  - BUY khớp: FLAT → LONG, ghi `entry_price`/`entry_at_ms`/`peak_price` theo giá khớp; nếu đang LONG
///    thì BỎ QUA (một vị thế duy nhất — §87, không ghi đè entry/stop/target đã đặt).
///  - Exit khớp: LONG → FLAT, reset sạch mọi trường (kể cả khi đang FLAT — idempotent).
///
/// Giá BUY không hợp lệ (NaN/≤0) ⇒ giữ nguyên, không mở vị thế bằng dữ liệu rác.
pub fn on_fill(state: PositionState, fill: FillEvent) -> PositionState {
    if fill.kind == FillKind::Buy {
        if state.position == PositionKind::Long {
            return state;
        }
        if !fill.price.is_finite() || fill.price <= 0.0 {
            return state;
        }
        if !fill.at_ms.is_finite() || fill.at_ms < 0.0 {
            return state;
        }
        return PositionState {
            position: PositionKind::Long,
            entry_price: fill.price,
            entry_at_ms: fill.at_ms,
            peak_price: fill.price,
        };
    }
    FLAT_STATE
}

/// Kiểm tra toàn bộ số liệu đầu vào dùng được chưa (§100 tinh thần: dữ liệu hỏng ⇒ không quyết định).
///
/// Ghi chú port: bản TS còn kiểm `REGIMES.includes(ctx.regime)`; ở Rust regime là `enum` nên giá trị
/// không nhận ra **không biểu diễn được** — ràng buộc đó được bảo đảm bởi kiểu, không cần nhánh chạy.
fn inputs_valid(state: PositionState, ctx: ExitCtx, cfg: ExitConfig) -> bool {
    if !state.entry_price.is_finite() || state.entry_price <= 0.0 {
        return false;
    }
    if !state.entry_at_ms.is_finite() || state.entry_at_ms < 0.0 {
        return false;
    }
    // Đỉnh không bao giờ thấp hơn entry nếu state còn nguyên vẹn; lệch = state rác (DB hỏng).
    if !state.peak_price.is_finite() || state.peak_price < state.entry_price {
        return false;
    }
    if !ctx.now_ms.is_finite() || ctx.now_ms < state.entry_at_ms {
        return false;
    }
    if !ctx.price.is_finite() || ctx.price <= 0.0 {
        return false;
    }
    if !ctx.atr_pct_1h.is_finite() || ctx.atr_pct_1h < 0.0 {
        return false;
    }
    if !ctx.adverse_regime_bars.is_finite() || ctx.adverse_regime_bars < 0.0 {
        return false;
    }
    if !ctx.planned_spacing_bps.is_finite() || ctx.planned_spacing_bps < 0.0 {
        return false;
    }
    if !ctx.required_target_bps.is_finite() || ctx.required_target_bps < 0.0 {
        return false;
    }
    if !cfg.stop_atr_mult.is_finite() || cfg.stop_atr_mult < 0.0 {
        return false;
    }
    if !cfg.stop_min_bps.is_finite() || !cfg.stop_max_bps.is_finite() {
        return false;
    }
    if cfg.stop_min_bps < 0.0 || cfg.stop_max_bps < cfg.stop_min_bps {
        return false;
    }
    if !cfg.max_hold_hours.is_finite() || cfg.max_hold_hours < 0.0 {
        return false;
    }
    if !cfg.trail_atr_mult.is_finite() || cfg.trail_atr_mult < 0.0 {
        return false;
    }
    true
}

/// Quyết định thoát cho một tick. Không sửa `state`/`ctx`/`cfg`; `now_ms` do caller truyền.
///
/// FLAT ⇒ `NO_POSITION` (không bao giờ có exit). Dữ liệu không dùng được ⇒ `DATA_INVALID` (không quyết định).
/// Đỉnh dùng để tính trail là `max(state.peak_price, ctx.price)`; muốn đỉnh bền vững giữa các tick thì
/// gọi [`mark_price`] — `decide_exit` không tự sửa state.
pub fn decide_exit(state: PositionState, ctx: ExitCtx, cfg: ExitConfig) -> ExitDecision {
    match state.position {
        PositionKind::Flat => {
            return ExitDecision {
                intent: None,
                reason: ExitReasonCode::NoPosition,
            }
        }
        PositionKind::Long => {}
        PositionKind::Corrupt => {
            return ExitDecision {
                intent: None,
                reason: ExitReasonCode::DataInvalid,
            }
        }
    }
    if !inputs_valid(state, ctx, cfg) {
        return ExitDecision {
            intent: None,
            reason: ExitReasonCode::DataInvalid,
        };
    }

    // 1) PROTECTIVE — giảm rủi ro trước tiên (Part D; §I.8 "PROTECTIVE exits first").
    let stop_price = compute_stop_price(state.entry_price, ctx.atr_pct_1h, cfg);
    if ctx.price <= stop_price {
        return ExitDecision {
            intent: Some(ExitIntent::ProtectiveExit),
            reason: ExitReasonCode::StopAtr,
        };
    }

    let hold_ms = ctx.now_ms - state.entry_at_ms;
    if hold_ms >= cfg.max_hold_hours * MS_PER_HOUR {
        return ExitDecision {
            intent: Some(ExitIntent::ProtectiveExit),
            reason: ExitReasonCode::TimeStop,
        };
    }

    if is_adverse_exit_regime(ctx.regime) && ctx.adverse_regime_bars >= 1.0 {
        return ExitDecision {
            intent: Some(ExitIntent::ProtectiveExit),
            reason: ExitReasonCode::RegimeExit,
        };
    }

    // 2) Chế độ thoát theo regime.
    if is_trail_mode(ctx.regime) {
        // §99: trailing thay thế target; chỉ bật sau khi lãi ĐỈNH ≥ requiredTargetBps (không khoá lỗ ròng
        // vì phí); trước khi bật, vị thế được bảo vệ bởi stopPrice.
        let peak = js_max(state.peak_price, ctx.price);
        let peak_gain_bps = (peak / state.entry_price - 1.0) * BPS;
        if peak_gain_bps >= ctx.required_target_bps {
            let trail_price = compute_trail_price(peak, ctx.atr_pct_1h, ctx.price, cfg);
            if ctx.price <= trail_price {
                return ExitDecision {
                    intent: Some(ExitIntent::TrailExit),
                    reason: ExitReasonCode::TrailGiveback,
                };
            }
        }
        return ExitDecision {
            intent: None,
            reason: ExitReasonCode::WaitExit,
        };
    }

    // 3) TARGET — chốt lời theo biên độ (Part C). Xác nhận kinh tế của quote nằm ở tầng cổng.
    let target_price = compute_target_price(
        state.entry_price,
        js_max(ctx.planned_spacing_bps, ctx.required_target_bps),
    );
    if ctx.price >= target_price {
        return ExitDecision {
            intent: Some(ExitIntent::TargetExit),
            reason: ExitReasonCode::TargetHit,
        };
    }
    ExitDecision {
        intent: None,
        reason: ExitReasonCode::WaitExit,
    }
}

/// Ngữ cảnh TỐI THIỂU cho thoát bảo vệ khi THIẾU DỮ LIỆU (SỬA 2, operator duyệt 2026-10-10):
/// chỉ `now_ms` + `price` + `atr_pct_1h` — không regime, không spacing, không requiredTargetBps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProtectiveExitCtx {
    pub now_ms: f64,
    /// Giá hiện tại (feed mid); cửa dữ liệu tầng trên đã kiểm finite/positive trước khi gọi.
    pub price: f64,
    /// ATR14(1h)/close × 100 (%); stop vẫn kẹp STOP_MIN/MAX_BPS.
    pub atr_pct_1h: f64,
}

/// Chỉ kiểm thứ hàm THỰC SỰ dùng (khác `inputs_valid` của `decide_exit`: không peak, không regime,
/// không spacing/trail). Cố ý KHÔNG kiểm `peak_price`: chặn thoát bảo vệ vì một trường thừa đang hỏng
/// là khoá vị thế đang lỗ — đúng thứ Part D rationale cấm.
fn protective_inputs_valid(state: PositionState, ctx: ProtectiveExitCtx, cfg: ExitConfig) -> bool {
    if !state.entry_price.is_finite() || state.entry_price <= 0.0 {
        return false;
    }
    if !state.entry_at_ms.is_finite() || state.entry_at_ms < 0.0 {
        return false;
    }
    if !ctx.now_ms.is_finite() || ctx.now_ms < state.entry_at_ms {
        return false;
    }
    if !ctx.price.is_finite() || ctx.price <= 0.0 {
        return false;
    }
    if !ctx.atr_pct_1h.is_finite() || ctx.atr_pct_1h < 0.0 {
        return false;
    }
    if !cfg.stop_atr_mult.is_finite() || cfg.stop_atr_mult < 0.0 {
        return false;
    }
    if !cfg.stop_min_bps.is_finite() || !cfg.stop_max_bps.is_finite() {
        return false;
    }
    if cfg.stop_min_bps < 0.0 || cfg.stop_max_bps < cfg.stop_min_bps {
        return false;
    }
    if !cfg.max_hold_hours.is_finite() || cfg.max_hold_hours < 0.0 {
        return false;
    }
    true
}

/// SỬA 2 — thoát bảo vệ khi THIẾU DỮ LIỆU (`data_sufficient = false`) mà đang LONG: CHỈ xét STOP_ATR
/// trước, rồi TIME_STOP. KHÔNG xét regime (lúc này regime chỉ là giá trị an toàn, không phải kết luận),
/// KHÔNG trail, KHÔNG target — tất cả đều đọc dữ liệu không đáng tin.
///
/// Hàm THUẦN như [`decide_exit`]; mã lý do §108: STOP_ATR / TIME_STOP / WAIT_EXIT / NO_POSITION / DATA_INVALID.
pub fn decide_protective_only(
    state: PositionState,
    ctx: ProtectiveExitCtx,
    cfg: ExitConfig,
) -> ExitDecision {
    match state.position {
        PositionKind::Flat => {
            return ExitDecision {
                intent: None,
                reason: ExitReasonCode::NoPosition,
            }
        }
        PositionKind::Long => {}
        PositionKind::Corrupt => {
            return ExitDecision {
                intent: None,
                reason: ExitReasonCode::DataInvalid,
            }
        }
    }
    if !protective_inputs_valid(state, ctx, cfg) {
        return ExitDecision {
            intent: None,
            reason: ExitReasonCode::DataInvalid,
        };
    }

    let stop_price = compute_stop_price(state.entry_price, ctx.atr_pct_1h, cfg);
    if ctx.price <= stop_price {
        return ExitDecision {
            intent: Some(ExitIntent::ProtectiveExit),
            reason: ExitReasonCode::StopAtr,
        };
    }

    let hold_ms = ctx.now_ms - state.entry_at_ms;
    if hold_ms >= cfg.max_hold_hours * MS_PER_HOUR {
        return ExitDecision {
            intent: Some(ExitIntent::ProtectiveExit),
            reason: ExitReasonCode::TimeStop,
        };
    }

    ExitDecision {
        intent: None,
        reason: ExitReasonCode::WaitExit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRY_MS: f64 = 1_000_000.0;

    /// §169: STOP_ATR_MULT=2.5, STOP_MIN_BPS=300, STOP_MAX_BPS=800, MAX_HOLD_HOURS=96, TRAIL_ATR_MULT=2.5.
    fn cfg() -> ExitConfig {
        ExitConfig {
            stop_atr_mult: 2.5,
            stop_min_bps: 300.0,
            stop_max_bps: 800.0,
            max_hold_hours: 96.0,
            trail_atr_mult: 2.5,
        }
    }

    /// Vị thế LONG với các trường trong `over` (mọi caller truyền struct ĐÃ ĐẦY ĐỦ, dựng từ
    /// [`long_default`] rồi ghi đè); `position` luôn bị ép về `Long`.
    ///
    /// Lưu ý bẫy Rust: KHÔNG được viết `PositionState { position: Long, entry_price: 100.0, ..over }`
    /// — trường liệt kê tường minh LUÔN thắng `..over`, nên mọi ghi đè của caller sẽ bị nuốt im lặng.
    fn make_long(over: PositionState) -> PositionState {
        PositionState {
            position: PositionKind::Long,
            ..over
        }
    }

    fn long_default() -> PositionState {
        PositionState {
            position: PositionKind::Long,
            entry_price: 100.0,
            entry_at_ms: ENTRY_MS,
            peak_price: 100.0,
        }
    }

    fn ctx() -> ExitCtx {
        ExitCtx {
            now_ms: ENTRY_MS + 3_600_000.0,
            price: 100.0,
            atr_pct_1h: 1.57,
            regime: Regime::Sideways,
            adverse_regime_bars: 0.0,
            planned_spacing_bps: 200.0,
            required_target_bps: 150.0,
        }
    }

    fn none_wait() -> ExitDecision {
        ExitDecision {
            intent: None,
            reason: ExitReasonCode::WaitExit,
        }
    }

    #[test]
    fn flat_khong_bao_gio_co_exit() {
        for c in [
            ctx(),
            ExitCtx {
                price: f64::NAN,
                ..ctx()
            },
            ExitCtx {
                price: -1.0,
                ..ctx()
            },
            ExitCtx {
                now_ms: f64::NAN,
                ..ctx()
            },
            ExitCtx {
                regime: Regime::TrendDown,
                adverse_regime_bars: 9.0,
                ..ctx()
            },
            ExitCtx {
                atr_pct_1h: 999.0,
                ..ctx()
            },
            ExitCtx {
                required_target_bps: 1e6,
                ..ctx()
            },
        ] {
            let d = decide_exit(FLAT_STATE, c, cfg());
            assert_eq!(d.intent, None);
            assert_eq!(d.reason, ExitReasonCode::NoPosition);
        }
    }

    #[test]
    fn long_chua_cham_nguong_nao_thi_wait_exit() {
        assert_eq!(decide_exit(long_default(), ctx(), cfg()), none_wait());
    }

    #[test]
    fn cham_target_thi_target_exit_bien_lon_hon_bang() {
        let target = 100.0 * (200.0_f64 / 10_000.0).exp();
        let at = |p: f64| decide_exit(long_default(), ExitCtx { price: p, ..ctx() }, cfg());
        assert_eq!(
            at(target),
            ExitDecision {
                intent: Some(ExitIntent::TargetExit),
                reason: ExitReasonCode::TargetHit
            }
        );
        assert_eq!(
            at(target * 1.001),
            ExitDecision {
                intent: Some(ExitIntent::TargetExit),
                reason: ExitReasonCode::TargetHit
            }
        );
        assert_eq!(at(target * 0.999), none_wait());
    }

    #[test]
    fn target_dung_max_planned_required() {
        let c = ExitCtx {
            required_target_bps: 500.0,
            ..ctx()
        };
        let target = 100.0 * (500.0_f64 / 10_000.0).exp();
        assert_eq!(
            decide_exit(
                long_default(),
                ExitCtx {
                    price: target * 0.999,
                    ..c
                },
                cfg()
            ),
            none_wait()
        );
        assert_eq!(
            decide_exit(
                long_default(),
                ExitCtx {
                    price: target * 1.001,
                    ..c
                },
                cfg()
            ),
            ExitDecision {
                intent: Some(ExitIntent::TargetExit),
                reason: ExitReasonCode::TargetHit
            }
        );
    }

    /// §99 — trend_up: target bị THAY bằng trailing. Test CÓ RĂNG: bỏ `is_trail_mode` ⇒ assertion đầu ĐỎ.
    #[test]
    fn trend_up_thi_trailing_thay_the_target() {
        let c = ExitCtx {
            regime: Regime::TrendUp,
            price: 103.0,
            ..ctx()
        };
        assert_eq!(decide_exit(long_default(), c, cfg()), none_wait());
        assert_eq!(
            decide_exit(
                long_default(),
                ExitCtx {
                    regime: Regime::Sideways,
                    ..c
                },
                cfg()
            ),
            ExitDecision {
                intent: Some(ExitIntent::TargetExit),
                reason: ExitReasonCode::TargetHit
            }
        );
    }

    #[test]
    fn trail_giveback_roi_tu_dinh_nhung_con_tren_gia_vao() {
        let s = make_long(PositionState {
            peak_price: 110.0,
            ..long_default()
        });
        let d = decide_exit(
            s,
            ExitCtx {
                regime: Regime::TrendUp,
                price: 104.0,
                ..ctx()
            },
            cfg(),
        );
        assert_eq!(
            d,
            ExitDecision {
                intent: Some(ExitIntent::TrailExit),
                reason: ExitReasonCode::TrailGiveback
            }
        );
        assert!(104.0 > s.entry_price);
    }

    #[test]
    fn trail_chua_kich_hoat_thi_chua_thoat() {
        let s = make_long(PositionState {
            peak_price: 110.0,
            ..long_default()
        });
        assert_eq!(
            decide_exit(
                s,
                ExitCtx {
                    regime: Regime::TrendUp,
                    price: 104.0,
                    required_target_bps: 2000.0,
                    ..ctx()
                },
                cfg()
            ),
            none_wait()
        );
    }

    #[test]
    fn gia_con_tren_trail_price_thi_wait() {
        let s = make_long(PositionState {
            peak_price: 110.0,
            ..long_default()
        });
        assert_eq!(
            decide_exit(
                s,
                ExitCtx {
                    regime: Regime::TrendUp,
                    price: 106.0,
                    ..ctx()
                },
                cfg()
            ),
            none_wait()
        );
        assert_eq!(
            decide_exit(
                long_default(),
                ExitCtx {
                    regime: Regime::Sideways,
                    price: 104.0,
                    ..ctx()
                },
                cfg()
            ),
            ExitDecision {
                intent: Some(ExitIntent::TargetExit),
                reason: ExitReasonCode::TargetHit
            }
        );
    }

    /// Clamp `STOP_MIN_BPS`/`STOP_MAX_BPS` — TEST CÓ RĂNG (bỏ clamp ⇒ 97 / 92 sai).
    #[test]
    fn stop_atr_kep_dung_san_va_tran() {
        assert!((compute_stop_price(100.0, 1.57, cfg()) - 96.075).abs() < 1e-6);
        assert!((compute_stop_price(100.0, 0.5, cfg()) - 97.0).abs() < 1e-9);
        assert!((compute_stop_price(100.0, 8.0, cfg()) - 92.0).abs() < 1e-9);
        let stop = |price: f64, atr: f64| {
            decide_exit(
                long_default(),
                ExitCtx {
                    price,
                    atr_pct_1h: atr,
                    ..ctx()
                },
                cfg(),
            )
        };
        assert_eq!(
            stop(96.0, 1.57),
            ExitDecision {
                intent: Some(ExitIntent::ProtectiveExit),
                reason: ExitReasonCode::StopAtr
            }
        );
        assert_eq!(stop(96.2, 1.57), none_wait());
        assert_eq!(
            stop(96.9, 0.5),
            ExitDecision {
                intent: Some(ExitIntent::ProtectiveExit),
                reason: ExitReasonCode::StopAtr
            }
        );
        assert_eq!(
            stop(91.9, 8.0),
            ExitDecision {
                intent: Some(ExitIntent::ProtectiveExit),
                reason: ExitReasonCode::StopAtr
            }
        );
        assert_eq!(stop(92.1, 8.0), none_wait());
    }

    #[test]
    fn time_stop_dung_bien_lon_hon_bang() {
        let max_hold_ms = 96.0 * 3_600_000.0;
        let at = |now: f64| {
            decide_exit(
                long_default(),
                ExitCtx {
                    now_ms: now,
                    ..ctx()
                },
                cfg(),
            )
        };
        assert_eq!(
            at(ENTRY_MS + max_hold_ms),
            ExitDecision {
                intent: Some(ExitIntent::ProtectiveExit),
                reason: ExitReasonCode::TimeStop
            }
        );
        assert_eq!(at(ENTRY_MS + max_hold_ms - 1.0), none_wait());
    }

    #[test]
    fn uu_tien_protective_truoc() {
        let stop = ExitDecision {
            intent: Some(ExitIntent::ProtectiveExit),
            reason: ExitReasonCode::StopAtr,
        };
        let time = ExitDecision {
            intent: Some(ExitIntent::ProtectiveExit),
            reason: ExitReasonCode::TimeStop,
        };
        assert_eq!(
            decide_exit(
                long_default(),
                ExitCtx {
                    price: 95.0,
                    now_ms: ENTRY_MS + 200.0 * 3_600_000.0,
                    ..ctx()
                },
                cfg()
            ),
            stop
        );
        assert_eq!(
            decide_exit(
                long_default(),
                ExitCtx {
                    price: 103.0,
                    now_ms: ENTRY_MS + 200.0 * 3_600_000.0,
                    ..ctx()
                },
                cfg()
            ),
            time
        );
        assert_eq!(
            decide_exit(
                make_long(PositionState {
                    peak_price: 130.0,
                    ..long_default()
                }),
                ExitCtx {
                    regime: Regime::TrendUp,
                    price: 96.0,
                    ..ctx()
                },
                cfg()
            ),
            stop
        );
    }

    #[test]
    fn regime_exit_can_debounce_1_nen() {
        assert_eq!(
            decide_exit(
                long_default(),
                ExitCtx {
                    regime: Regime::TrendDown,
                    adverse_regime_bars: 1.0,
                    ..ctx()
                },
                cfg()
            ),
            ExitDecision {
                intent: Some(ExitIntent::ProtectiveExit),
                reason: ExitReasonCode::RegimeExit
            }
        );
        assert_eq!(
            decide_exit(
                long_default(),
                ExitCtx {
                    regime: Regime::TrendDown,
                    adverse_regime_bars: 0.0,
                    ..ctx()
                },
                cfg()
            ),
            none_wait()
        );
        assert_eq!(
            decide_exit(
                long_default(),
                ExitCtx {
                    regime: Regime::Volatile,
                    adverse_regime_bars: 5.0,
                    ..ctx()
                },
                cfg()
            ),
            none_wait()
        );
    }

    #[test]
    fn anh_xa_che_do() {
        assert!(is_trail_mode(Regime::TrendUp));
        for r in [
            Regime::TrendDown,
            Regime::Sideways,
            Regime::Volatile,
            Regime::Quiet,
        ] {
            assert!(!is_trail_mode(r));
        }
        assert!(is_adverse_exit_regime(Regime::TrendDown));
        for r in [
            Regime::TrendUp,
            Regime::Sideways,
            Regime::Volatile,
            Regime::Quiet,
        ] {
            assert!(!is_adverse_exit_regime(r));
        }
    }

    #[test]
    fn data_invalid_khi_dau_vao_khong_dung_duoc() {
        let invalid = ExitDecision {
            intent: None,
            reason: ExitReasonCode::DataInvalid,
        };
        let bad_states = [
            PositionState {
                entry_price: f64::NAN,
                ..long_default()
            },
            PositionState {
                entry_price: 0.0,
                ..long_default()
            },
            PositionState {
                entry_at_ms: f64::NAN,
                ..long_default()
            },
            PositionState {
                peak_price: f64::NAN,
                ..long_default()
            },
            PositionState {
                peak_price: 90.0,
                ..long_default()
            },
        ];
        for s in bad_states {
            assert_eq!(decide_exit(s, ctx(), cfg()), invalid);
        }
        let bad_ctx = [
            ExitCtx {
                price: f64::NAN,
                ..ctx()
            },
            ExitCtx {
                price: 0.0,
                ..ctx()
            },
            ExitCtx {
                price: -1.0,
                ..ctx()
            },
            ExitCtx {
                atr_pct_1h: f64::NAN,
                ..ctx()
            },
            ExitCtx {
                atr_pct_1h: -0.5,
                ..ctx()
            },
            ExitCtx {
                now_ms: f64::NAN,
                ..ctx()
            },
            ExitCtx {
                now_ms: ENTRY_MS - 1.0,
                ..ctx()
            },
            ExitCtx {
                adverse_regime_bars: -1.0,
                ..ctx()
            },
            ExitCtx {
                planned_spacing_bps: f64::NAN,
                ..ctx()
            },
            ExitCtx {
                planned_spacing_bps: -2.0,
                ..ctx()
            },
            ExitCtx {
                required_target_bps: f64::NAN,
                ..ctx()
            },
        ];
        for c in bad_ctx {
            assert_eq!(decide_exit(long_default(), c, cfg()), invalid);
        }
        // state kiểu dữ liệu rác (DB hỏng) cũng KHÔNG được im lặng
        let broken = PositionState {
            position: PositionKind::Corrupt,
            ..long_default()
        };
        assert_eq!(decide_exit(broken, ctx(), cfg()), invalid);
    }

    #[test]
    fn data_invalid_khi_cau_hinh_thoat_hong() {
        let bad = [
            ExitConfig {
                stop_atr_mult: f64::NAN,
                ..cfg()
            },
            ExitConfig {
                stop_atr_mult: -1.0,
                ..cfg()
            },
            ExitConfig {
                stop_min_bps: -5.0,
                ..cfg()
            },
            ExitConfig {
                stop_max_bps: f64::NAN,
                ..cfg()
            },
            ExitConfig {
                stop_min_bps: 400.0,
                stop_max_bps: 300.0,
                ..cfg()
            },
            ExitConfig {
                max_hold_hours: f64::NAN,
                ..cfg()
            },
            ExitConfig {
                max_hold_hours: -1.0,
                ..cfg()
            },
            ExitConfig {
                trail_atr_mult: -1.0,
                ..cfg()
            },
            ExitConfig {
                trail_atr_mult: f64::NAN,
                ..cfg()
            },
        ];
        for c in bad {
            assert_eq!(
                decide_exit(long_default(), ctx(), c),
                ExitDecision {
                    intent: None,
                    reason: ExitReasonCode::DataInvalid
                }
            );
        }
    }

    /// Part D — tầng chiến lược KHÔNG có cổng chi phí: PROTECTIVE phát bất chấp kinh tế.
    #[test]
    fn protective_khong_bi_chan_boi_kinh_te() {
        let c = ExitCtx {
            price: 96.0,
            required_target_bps: 1_000_000.0,
            planned_spacing_bps: 0.0,
            ..ctx()
        };
        assert_eq!(
            decide_exit(long_default(), c, cfg()),
            ExitDecision {
                intent: Some(ExitIntent::ProtectiveExit),
                reason: ExitReasonCode::StopAtr
            }
        );
    }

    #[test]
    fn du_8_ma_ly_do_deu_toi_duoc() {
        let collected = [
            decide_exit(FLAT_STATE, ctx(), cfg()).reason,
            decide_exit(long_default(), ctx(), cfg()).reason,
            decide_exit(
                long_default(),
                ExitCtx {
                    price: 103.0,
                    ..ctx()
                },
                cfg(),
            )
            .reason,
            decide_exit(
                make_long(PositionState {
                    peak_price: 110.0,
                    ..long_default()
                }),
                ExitCtx {
                    regime: Regime::TrendUp,
                    price: 104.0,
                    ..ctx()
                },
                cfg(),
            )
            .reason,
            decide_exit(
                long_default(),
                ExitCtx {
                    price: 96.0,
                    ..ctx()
                },
                cfg(),
            )
            .reason,
            decide_exit(
                long_default(),
                ExitCtx {
                    now_ms: ENTRY_MS + 97.0 * 3_600_000.0,
                    ..ctx()
                },
                cfg(),
            )
            .reason,
            decide_exit(
                long_default(),
                ExitCtx {
                    regime: Regime::TrendDown,
                    adverse_regime_bars: 1.0,
                    ..ctx()
                },
                cfg(),
            )
            .reason,
            decide_exit(
                long_default(),
                ExitCtx {
                    price: f64::NAN,
                    ..ctx()
                },
                cfg(),
            )
            .reason,
        ];
        let mut seen: Vec<&str> = collected.iter().map(|r| r.as_str()).collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 8, "đủ 8 mã khác nhau: {seen:?}");
    }

    #[test]
    fn khong_sua_state_ctx_cfg() {
        let s = make_long(PositionState {
            peak_price: 110.0,
            ..long_default()
        });
        let c = ExitCtx {
            regime: Regime::TrendUp,
            price: 104.0,
            ..ctx()
        };
        let before = (s, c);
        let d1 = decide_exit(s, c, cfg());
        let d2 = decide_exit(s, c, cfg());
        assert_eq!(d1, d2);
        assert_eq!((s, c), before);
        // decide_exit KHÔNG tự cập nhật đỉnh — việc đó của mark_price
        let s2 = long_default();
        let _ = decide_exit(
            s2,
            ExitCtx {
                price: 120.0,
                regime: Regime::TrendUp,
                ..ctx()
            },
            cfg(),
        );
        assert_eq!(s2.peak_price, 100.0);
    }

    #[test]
    fn fuzz_co_seed_khong_nan_am() {
        // mulberry32(20261009) — cùng PRNG như bộ test TS (port từng phép `Math.imul` một).
        let mut a: u32 = 20261009;
        let mut rnd = move || {
            a = a.wrapping_add(0x6d2b79f5);
            let t1 = a ^ (a >> 15);
            let t2 = t1.wrapping_mul(1 | a);
            let t3 = (t2.wrapping_add((t2 ^ (t2 >> 7)).wrapping_mul(61 | t2))) ^ t2;
            ((t3 ^ (t3 >> 14)) as f64) / 4294967296.0
        };
        let regimes = [
            Regime::TrendUp,
            Regime::TrendDown,
            Regime::Sideways,
            Regime::Volatile,
            Regime::Quiet,
        ];
        for _ in 0..250 {
            let entry = 50.0 + rnd() * 4950.0;
            let peak = entry * (1.0 + rnd() * 0.5);
            let price = entry * (0.9 + rnd() * 0.35);
            let atr = 0.1 + rnd() * 9.9;
            let planned = 1.0 + rnd() * 400.0;
            let required = 1.0 + rnd() * 300.0;
            let regime = regimes[(rnd() * 5.0).floor() as usize % 5];
            let adverse = (rnd() * 4.0).floor();
            let now = ENTRY_MS + (rnd() * 400.0 * 3_600_000.0).floor();
            let c = ExitCtx {
                now_ms: now,
                price,
                atr_pct_1h: atr,
                regime,
                adverse_regime_bars: adverse,
                planned_spacing_bps: planned,
                required_target_bps: required,
            };
            let d = decide_exit(
                PositionState {
                    position: PositionKind::Long,
                    entry_price: entry,
                    entry_at_ms: ENTRY_MS,
                    peak_price: peak,
                },
                c,
                cfg(),
            );
            // §108: mã lý do LUÔN là SCREAMING_SNAKE (không nhánh im lặng).
            assert!(d
                .reason
                .as_str()
                .chars()
                .all(|ch| ch.is_ascii_uppercase() || ch == '_'));
            let stop = compute_stop_price(entry, atr, cfg());
            assert!(stop.is_finite() && stop > 0.0 && stop <= entry);
            assert!(compute_trail_price(peak, atr, price, cfg()).is_finite());
            let target = compute_target_price(entry, js_max(planned, required));
            assert!(target.is_finite() && target > entry);
        }
    }

    #[test]
    fn mark_price_dinh_chi_tang() {
        let mut s = on_fill(
            FLAT_STATE,
            FillEvent {
                kind: FillKind::Buy,
                price: 100.0,
                at_ms: ENTRY_MS,
            },
        );
        let mut max_seen = 100.0;
        for p in [104.0, 101.0, 112.0, 108.0, 112.5, 107.0] {
            s = mark_price(s, p);
            if p > max_seen {
                max_seen = p;
            }
            assert_eq!(s.peak_price, max_seen);
        }
        assert_eq!(s.peak_price, 112.5);
        assert_eq!(mark_price(FLAT_STATE, 999.0), FLAT_STATE);
        assert_eq!(mark_price(s, f64::NAN).peak_price, 112.5);
        assert_eq!(mark_price(s, -1.0).peak_price, 112.5);
    }

    #[test]
    fn on_fill_buy_va_exit() {
        let s = on_fill(
            FLAT_STATE,
            FillEvent {
                kind: FillKind::Buy,
                price: 101.25,
                at_ms: 42_000.0,
            },
        );
        assert_eq!(
            s,
            PositionState {
                position: PositionKind::Long,
                entry_price: 101.25,
                entry_at_ms: 42_000.0,
                peak_price: 101.25
            }
        );
        assert_eq!(
            on_fill(
                s,
                FillEvent {
                    kind: FillKind::Buy,
                    price: 999.0,
                    at_ms: 43_000.0
                }
            ),
            s
        );
        assert_eq!(
            on_fill(
                FLAT_STATE,
                FillEvent {
                    kind: FillKind::Buy,
                    price: f64::NAN,
                    at_ms: 1.0
                }
            ),
            FLAT_STATE
        );
        assert_eq!(
            on_fill(
                FLAT_STATE,
                FillEvent {
                    kind: FillKind::Buy,
                    price: 0.0,
                    at_ms: 1.0
                }
            ),
            FLAT_STATE
        );
        assert_eq!(
            on_fill(
                FLAT_STATE,
                FillEvent {
                    kind: FillKind::Buy,
                    price: 100.0,
                    at_ms: f64::NAN
                }
            ),
            FLAT_STATE
        );

        let f = on_fill(
            make_long(PositionState {
                entry_price: 123.0,
                peak_price: 150.0,
                ..long_default()
            }),
            FillEvent {
                kind: FillKind::Exit,
                price: 140.0,
                at_ms: 999.0,
            },
        );
        assert_eq!(f, FLAT_STATE);
        assert_eq!(
            on_fill(
                FLAT_STATE,
                FillEvent {
                    kind: FillKind::Exit,
                    price: 1.0,
                    at_ms: 1.0
                }
            ),
            FLAT_STATE
        );
        assert_eq!(
            decide_exit(f, ctx(), cfg()).reason,
            ExitReasonCode::NoPosition
        );
    }

    #[test]
    fn vong_doi_flat_long_target_flat() {
        let mut s = on_fill(
            FLAT_STATE,
            FillEvent {
                kind: FillKind::Buy,
                price: 100.0,
                at_ms: ENTRY_MS,
            },
        );
        let c = ctx();
        assert_eq!(decide_exit(s, c, cfg()), none_wait());
        s = mark_price(s, 103.0);
        assert_eq!(s.peak_price, 103.0);
        let target = 100.0 * (200.0_f64 / 10_000.0).exp();
        assert_eq!(
            decide_exit(
                s,
                ExitCtx {
                    price: target * 1.0005,
                    ..c
                },
                cfg()
            ),
            ExitDecision {
                intent: Some(ExitIntent::TargetExit),
                reason: ExitReasonCode::TargetHit
            }
        );
        s = on_fill(
            s,
            FillEvent {
                kind: FillKind::Exit,
                price: 102.4,
                at_ms: ENTRY_MS + 3_600_000.0,
            },
        );
        assert_eq!(s, FLAT_STATE);
        assert_eq!(decide_exit(s, c, cfg()).intent, None);
    }

    #[test]
    fn trend_up_e2e_dinh_112_roi_ve_106_trail_exit() {
        let mut s = on_fill(
            FLAT_STATE,
            FillEvent {
                kind: FillKind::Buy,
                price: 100.0,
                at_ms: ENTRY_MS,
            },
        );
        s = mark_price(s, 112.0);
        assert_eq!(
            decide_exit(
                s,
                ExitCtx {
                    regime: Regime::TrendUp,
                    price: 106.0,
                    ..ctx()
                },
                cfg()
            ),
            ExitDecision {
                intent: Some(ExitIntent::TrailExit),
                reason: ExitReasonCode::TrailGiveback
            }
        );
    }

    // ---------- SỬA 2: decide_protective_only ----------

    /// Ngữ cảnh bảo vệ mặc định; các ca khác ghi đè bằng struct-update `..p_default()`.
    fn p_default() -> ProtectiveExitCtx {
        ProtectiveExitCtx {
            now_ms: ENTRY_MS + 3_600_000.0,
            price: 100.0,
            atr_pct_1h: 1.57,
        }
    }

    #[test]
    fn protective_only_flat_khong_bao_gio_co_exit() {
        for p in [
            p_default(),
            ProtectiveExitCtx {
                price: f64::NAN,
                ..p_default()
            },
            ProtectiveExitCtx {
                now_ms: f64::NAN,
                ..p_default()
            },
            ProtectiveExitCtx {
                atr_pct_1h: 999.0,
                ..p_default()
            },
        ] {
            let d = decide_protective_only(FLAT_STATE, p, cfg());
            assert_eq!(d.intent, None);
            assert_eq!(d.reason, ExitReasonCode::NoPosition);
        }
    }

    #[test]
    fn protective_only_stop_atr_va_kep_san_tran() {
        let stop = ExitDecision {
            intent: Some(ExitIntent::ProtectiveExit),
            reason: ExitReasonCode::StopAtr,
        };
        assert_eq!(
            decide_protective_only(
                long_default(),
                ProtectiveExitCtx {
                    price: 96.0,
                    ..p_default()
                },
                cfg()
            ),
            stop
        );
        assert_eq!(
            decide_protective_only(
                long_default(),
                ProtectiveExitCtx {
                    price: 96.2,
                    ..p_default()
                },
                cfg()
            ),
            none_wait()
        );
        assert_eq!(
            decide_protective_only(
                long_default(),
                ProtectiveExitCtx {
                    price: 91.9,
                    atr_pct_1h: 8.0,
                    ..p_default()
                },
                cfg()
            ),
            stop
        );
        assert_eq!(
            decide_protective_only(
                long_default(),
                ProtectiveExitCtx {
                    price: 92.1,
                    atr_pct_1h: 8.0,
                    ..p_default()
                },
                cfg()
            ),
            none_wait()
        );
        // ATR 0 ⇒ kẹp SÀN 300 bps ⇒ stop ~97 (không chia 0, không stop giá 0)
        assert_eq!(
            decide_protective_only(
                long_default(),
                ProtectiveExitCtx {
                    price: 96.5,
                    atr_pct_1h: 0.0,
                    ..p_default()
                },
                cfg()
            ),
            stop
        );
        assert_eq!(
            decide_protective_only(
                long_default(),
                ProtectiveExitCtx {
                    price: 97.5,
                    atr_pct_1h: 0.0,
                    ..p_default()
                },
                cfg()
            ),
            none_wait()
        );
    }

    #[test]
    fn protective_only_time_stop() {
        let max_hold_ms = 96.0 * 3_600_000.0;
        let time = ExitDecision {
            intent: Some(ExitIntent::ProtectiveExit),
            reason: ExitReasonCode::TimeStop,
        };
        assert_eq!(
            decide_protective_only(
                long_default(),
                ProtectiveExitCtx {
                    now_ms: ENTRY_MS + max_hold_ms,
                    ..p_default()
                },
                cfg()
            ),
            time
        );
        assert_eq!(
            decide_protective_only(
                long_default(),
                ProtectiveExitCtx {
                    now_ms: ENTRY_MS + max_hold_ms - 1.0,
                    ..p_default()
                },
                cfg()
            ),
            none_wait()
        );
    }

    #[test]
    fn protective_only_khong_co_nhanh_target_hay_trail() {
        let target = 100.0 * (200.0_f64 / 10_000.0).exp();
        assert_eq!(
            decide_protective_only(
                long_default(),
                ProtectiveExitCtx {
                    price: target * 1.001,
                    ..p_default()
                },
                cfg()
            ),
            none_wait()
        );
        let s = make_long(PositionState {
            peak_price: 110.0,
            ..long_default()
        });
        assert_eq!(
            decide_protective_only(
                s,
                ProtectiveExitCtx {
                    price: 104.0,
                    ..p_default()
                },
                cfg()
            ),
            none_wait()
        );
        // đối chiếu: decide_exit (đủ dữ liệu, trend_up) LẠI bắn TRAIL — đây là phần CỐ Ý bỏ khi thiếu dữ liệu
        assert_eq!(
            decide_exit(
                s,
                ExitCtx {
                    regime: Regime::TrendUp,
                    price: 104.0,
                    ..ctx()
                },
                cfg()
            )
            .intent,
            Some(ExitIntent::TrailExit)
        );
        // và trend_down + debounce KHÔNG tạo REGIME_EXIT ở nhánh này (ctx không có trường regime)
        assert_eq!(
            decide_protective_only(long_default(), p_default(), cfg()),
            none_wait()
        );
    }

    #[test]
    fn protective_only_data_invalid() {
        let invalid = ExitDecision {
            intent: None,
            reason: ExitReasonCode::DataInvalid,
        };
        for p in [
            ProtectiveExitCtx {
                price: f64::NAN,
                ..p_default()
            },
            ProtectiveExitCtx {
                price: 0.0,
                ..p_default()
            },
            ProtectiveExitCtx {
                price: -1.0,
                ..p_default()
            },
            ProtectiveExitCtx {
                atr_pct_1h: f64::NAN,
                ..p_default()
            },
            ProtectiveExitCtx {
                atr_pct_1h: -0.5,
                ..p_default()
            },
            ProtectiveExitCtx {
                now_ms: f64::NAN,
                ..p_default()
            },
            ProtectiveExitCtx {
                now_ms: ENTRY_MS - 1.0,
                ..p_default()
            },
        ] {
            assert_eq!(decide_protective_only(long_default(), p, cfg()), invalid);
        }
        for s in [
            PositionState {
                entry_price: f64::NAN,
                ..long_default()
            },
            PositionState {
                entry_price: 0.0,
                ..long_default()
            },
            PositionState {
                entry_at_ms: f64::NAN,
                ..long_default()
            },
            PositionState {
                entry_at_ms: -1.0,
                ..long_default()
            },
        ] {
            assert_eq!(decide_protective_only(s, p_default(), cfg()), invalid);
        }
        let broken = PositionState {
            position: PositionKind::Corrupt,
            ..long_default()
        };
        assert_eq!(decide_protective_only(broken, p_default(), cfg()), invalid);
    }

    #[test]
    fn protective_only_cau_hinh_hong_chan_con_trail_hong_thi_khong() {
        for c in [
            ExitConfig {
                stop_atr_mult: f64::NAN,
                ..cfg()
            },
            ExitConfig {
                stop_min_bps: -5.0,
                ..cfg()
            },
            ExitConfig {
                stop_min_bps: 400.0,
                stop_max_bps: 300.0,
                ..cfg()
            },
            ExitConfig {
                max_hold_hours: f64::NAN,
                ..cfg()
            },
        ] {
            assert_eq!(
                decide_protective_only(long_default(), p_default(), c),
                ExitDecision {
                    intent: None,
                    reason: ExitReasonCode::DataInvalid
                }
            );
        }
        assert_eq!(
            decide_protective_only(
                long_default(),
                ProtectiveExitCtx {
                    price: 95.0,
                    ..p_default()
                },
                ExitConfig {
                    trail_atr_mult: f64::NAN,
                    ..cfg()
                }
            )
            .reason,
            ExitReasonCode::StopAtr
        );
    }

    /// CỐ Ý không kiểm `peak_price` ở nhánh bảo vệ: đỉnh rác KHÔNG được chặn thoát.
    #[test]
    fn protective_only_bo_qua_peak_price() {
        let corrupt = make_long(PositionState {
            peak_price: 90.0,
            ..long_default()
        });
        assert_eq!(
            decide_exit(corrupt, ctx(), cfg()),
            ExitDecision {
                intent: None,
                reason: ExitReasonCode::DataInvalid
            }
        );
        assert_eq!(
            decide_protective_only(
                corrupt,
                ProtectiveExitCtx {
                    price: 95.0,
                    ..p_default()
                },
                cfg()
            ),
            ExitDecision {
                intent: Some(ExitIntent::ProtectiveExit),
                reason: ExitReasonCode::StopAtr
            }
        );
    }

    #[test]
    fn protective_only_ma_tra_ve_dung_5_ma() {
        let mut seen: Vec<&str> = [
            decide_protective_only(FLAT_STATE, p_default(), cfg()).reason,
            decide_protective_only(long_default(), p_default(), cfg()).reason,
            decide_protective_only(
                long_default(),
                ProtectiveExitCtx {
                    price: 95.0,
                    ..p_default()
                },
                cfg(),
            )
            .reason,
            decide_protective_only(
                long_default(),
                ProtectiveExitCtx {
                    now_ms: ENTRY_MS + 97.0 * 3_600_000.0,
                    ..p_default()
                },
                cfg(),
            )
            .reason,
            decide_protective_only(
                long_default(),
                ProtectiveExitCtx {
                    price: f64::NAN,
                    ..p_default()
                },
                cfg(),
            )
            .reason,
        ]
        .iter()
        .map(|r| r.as_str())
        .collect();
        seen.sort_unstable();
        assert_eq!(
            seen,
            vec![
                "DATA_INVALID",
                "NO_POSITION",
                "STOP_ATR",
                "TIME_STOP",
                "WAIT_EXIT"
            ]
        );
    }
}
