//! Lưới ảo theo biến động — §28 (GRID MODEL) · §29 (GRID SPACING) · §30 (GRID RECENTERING).
//!
//! **Port NGUYÊN** từ `argx/src/strategy/grid.ts`.
//!
//! Lưới của dự án là VIRTUAL / STATEFUL / EVENT-DRIVEN — không phải tập lệnh limit nằm on-chain (§28).
//! File này chỉ là phần TÍNH TOÁN thuần: tâm lưới, biên độ, mức vào/ra, quyết định dựng lại tâm.
//! Không I/O, không đọc đồng hồ (mọi mốc thời gian truyền vào), cùng đầu vào ⇒ cùng đầu ra.
//!
//! Đơn vị: bps theo Part H (50 bps = 0,5%). "log-return" của biên độ = `spacingBps / 1e4` (§29).

use crate::regime::{js_max, js_min, Candle, Regime};

/// Tham số lưới — đúng nhóm `# --- grid ---` của §169. Giá trị chỉ được đổi qua operator (§133).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridConfig {
    /// GRID_ATR_MULT
    pub atr_mult: f64,
    /// MIN_SPACING_BPS
    pub min_spacing_bps: f64,
    /// MAX_SPACING_BPS
    pub max_spacing_bps: f64,
    /// RECENTER_ATR_MULT
    pub recenter_atr_mult: f64,
    /// MIN_RECENTER_INTERVAL_MIN
    pub min_recenter_interval_min: f64,
}

/// Mặc định khởi điểm §169 — dùng khi tầng trên chưa truyền config động.
pub const GRID_DEFAULTS: GridConfig = GridConfig {
    atr_mult: 0.8,
    // MIN_SPACING_BPS = 110 — quyết định chủ dự án 2026-10-28 (lựa chọn 1): mở cổng kinh tế §61
    // ở vốn nhỏ (required ~99 bps < 110). Bản §169 gốc 40 bị kẹp dưới required ⇒ 0 lệnh vĩnh viễn
    // (xem build/p9/notes_spacing110.md).
    min_spacing_bps: 110.0,
    max_spacing_bps: 400.0,
    recenter_atr_mult: 2.5,
    min_recenter_interval_min: 60.0,
};

/// Cửa sổ lấy tâm: trung vị 96 nến 15m đã đóng (Part C — "Grid (15m)").
pub const GRID_CENTER_WINDOW: f64 = 96.0;

#[inline]
fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    js_min(hi, js_max(lo, v))
}

/// Giá dùng được: hữu hạn và > 0 (dữ liệu hỏng không được kéo lệch tâm/mức).
#[inline]
fn usable_price(v: f64) -> bool {
    v.is_finite() && v > 0.0
}

/// Tâm lưới = TRUNG VỊ giá đóng của `window` nến gần nhất (Part C).
///
/// - Chưa đủ `window` nến thì dùng toàn bộ số đang có (khởi động không kẹt vì thiếu nến).
/// - Trả 0 khi không có nến hợp lệ — "center invalid" của §30, tầng trên PHẢI từ chối dựng lưới.
pub fn grid_center(candles: &[Candle], window: f64) -> f64 {
    let w = if window.is_finite() && window > 0.0 {
        window.floor()
    } else {
        candles.len() as f64
    };
    // JS: `Math.max(0, len - w)` trên number; w có thể là số thực nhưng đã floor ở trên.
    let skip = js_max(0.0, candles.len() as f64 - w) as usize;
    let mut closes: Vec<f64> = candles[skip.min(candles.len())..]
        .iter()
        .map(|c| c.close)
        .filter(|v| usable_price(*v))
        .collect();
    if closes.is_empty() {
        return 0.0;
    }
    closes.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = closes.len() / 2;
    if closes.len() % 2 == 1 {
        closes[mid]
    } else {
        (closes[mid - 1] + closes[mid]) / 2.0
    }
}

/// Tâm lưới với cửa sổ mặc định ([`GRID_CENTER_WINDOW`]).
pub fn grid_center_default(candles: &[Candle]) -> f64 {
    grid_center(candles, GRID_CENTER_WINDOW)
}

/// Biên độ lưới theo §29 + công thức chốt (Part C — "Grid (15m)"):
///
/// ```text
/// spacingBps = clamp( GRID_ATR_MULT × atrPct × 1e4, MIN_SPACING_BPS, MAX_SPACING_BPS )
/// ```
///
/// `atr_pct` truyền vào là SỐ PHẦN TRĂM (1.507 nghĩa là 1.507%) — tức "ATR%" trong công thức spec là
/// PHÂN SỐ `atr/close`. Kiểm chứng bằng chính ví dụ của spec:
///   1.507% → (1.507/100) × 0.8 × 1e4 ≈ 120.6 bps; 0.158% → 12.6 bps → kẹp SÀN 40 bps.
///
/// Biên độ BÁM biến động: ATR tăng gấp đôi (trong vùng chưa kẹp) ⇒ biên độ gấp đôi; KHÔNG có
/// "lưới 1% cố định cho mọi điều kiện" (§29).
///
/// Không đọc được biến động (0/âm/NaN) ⇒ trả SÀN (nhất quán, không NaN). Quyền giao dịch KHÔNG nằm ở
/// đây — tầng trên chặn bằng `data_sufficient` (§100), không bằng biên độ.
pub fn spacing_bps(atr_pct: f64, cfg: GridConfig) -> f64 {
    if !atr_pct.is_finite() || atr_pct <= 0.0 {
        return cfg.min_spacing_bps;
    }
    let raw = (atr_pct / 100.0) * cfg.atr_mult * 10_000.0;
    clamp(raw, cfg.min_spacing_bps, cfg.max_spacing_bps)
}

/// Biên độ lưới với config mặc định §169.
pub fn spacing_bps_default(atr_pct: f64) -> f64 {
    spacing_bps(atr_pct, GRID_DEFAULTS)
}

/// Mức MUA = `center × exp(-spacing)` — §29 "use log-price levels", chốt tại Part C.
///
/// Đầu vào không hợp lệ ⇒ 0 — 0 KHÔNG phải mức giá dùng được (tầng trên phải từ chối); không bao giờ NaN.
pub fn buy_level(center: f64, spacing: f64) -> f64 {
    if !usable_price(center) || !spacing.is_finite() {
        return 0.0;
    }
    center * (-spacing / 10_000.0).exp()
}

/// Giá đích cho TARGET_EXIT = giá khớp THẬT × `exp(targetSpacingBps/1e4)` (Part C).
///
/// Dùng giá khớp thật chứ không dùng tâm: trượt giá lúc vào lệnh không được ăn vào mục tiêu.
/// Đầu vào không hợp lệ ⇒ 0 (cùng quy ước với [`buy_level`]), không bao giờ NaN.
pub fn target_price(entry_exec_price: f64, target_spacing: f64) -> f64 {
    if !usable_price(entry_exec_price) || !target_spacing.is_finite() {
        return 0.0;
    }
    entry_exec_price * (target_spacing / 10_000.0).exp()
}

/// Kế hoạch lưới tĩnh — đủ để tầng trên sinh TradeIntent ENTRY (§45/§46).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridPlan {
    pub center: f64,
    pub spacing_bps: f64,
    pub buy_level: f64,
    pub bars: usize,
}

/// Dựng kế hoạch lưới từ nến + ATR% (§28-29). Thuần, tất định.
///
/// Trả `None` khi tâm không hợp lệ — nghĩa là "KHÔNG được phép dựng lưới" (§108: tầng trên phải từ chối
/// kèm mã lý do); `None` KHÔNG có nghĩa "lưới biên độ 0".
pub fn plan_grid(
    candles: &[Candle],
    atr_pct: f64,
    cfg: GridConfig,
    window: f64,
) -> Option<GridPlan> {
    let center = grid_center(candles, window);
    if !usable_price(center) {
        return None;
    }
    let sp = spacing_bps(atr_pct, cfg);
    Some(GridPlan {
        center,
        spacing_bps: sp,
        buy_level: buy_level(center, sp),
        bars: candles.len(),
    })
}

/// `plan_grid` với cửa sổ mặc định [`GRID_CENTER_WINDOW`].
pub fn plan_grid_default(candles: &[Candle], atr_pct: f64, cfg: GridConfig) -> Option<GridPlan> {
    plan_grid(candles, atr_pct, cfg, GRID_CENTER_WINDOW)
}

/// Nhóm regime — "đổi chất" của §30 là đổi NHÓM, không phải đổi nhãn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegimeClass {
    Trend,
    Range,
    Volatile,
}

/// Xếp regime vào nhóm: xu hướng / đi ngang / biến động.
pub fn regime_class(r: Regime) -> RegimeClass {
    match r {
        Regime::TrendUp | Regime::TrendDown => RegimeClass::Trend,
        Regime::Volatile => RegimeClass::Volatile,
        // sideways | quiet
        _ => RegimeClass::Range,
    }
}

/// §30 "regime changed materially": chỉ tính khi ĐỔI NHÓM (vd sideways → trend_up).
///
/// Đổi nhãn trong cùng nhóm (sideways ↔ quiet) không đáng dựng lại tâm — nếu tính, mỗi lần regime lật
/// nhãn vì nhiễu sẽ lật cả lưới, đúng thứ §30 cấm ("never recenter on every tick").
pub fn regime_changed_materially(prev: Regime, next: Regime) -> bool {
    if prev == next {
        return false;
    }
    regime_class(prev) != regime_class(next)
}

/// Trạng thái + đầu vào của một lần xét recenter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RecenterContext {
    /// Tâm hiện tại của lưới.
    pub center: f64,
    /// Giá hiện tại (mid).
    pub price: f64,
    /// ATR14 theo đơn vị giá (`Features.atr_abs`).
    pub atr_abs: f64,
    /// Regime hiện tại.
    pub regime: Regime,
    /// Regime lúc dựng tâm.
    pub prev_regime: Regime,
    /// Mốc dựng lại tâm gần nhất (0 = chưa từng dựng).
    pub last_recenter_ms: f64,
    /// Mốc hiện tại — truyền vào, KHÔNG đọc đồng hồ.
    pub now_ms: f64,
}

/// Mã lý do (§108: mọi nhánh đều có mã, không nhánh im lặng).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecenterReason {
    CenterInvalid,
    RegimeChanged,
    DisplacementExceedsAtr,
    RecenterCooldown,
    DisplacementWithinThreshold,
}

impl RecenterReason {
    pub fn as_str(self) -> &'static str {
        match self {
            RecenterReason::CenterInvalid => "CENTER_INVALID",
            RecenterReason::RegimeChanged => "REGIME_CHANGED",
            RecenterReason::DisplacementExceedsAtr => "DISPLACEMENT_EXCEEDS_ATR",
            RecenterReason::RecenterCooldown => "RECENTER_COOLDOWN",
            RecenterReason::DisplacementWithinThreshold => "DISPLACEMENT_WITHIN_THRESHOLD",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecenterDecision {
    pub recenter: bool,
    pub reason: RecenterReason,
}

/// §30 — CHỈ dựng lại tâm khi: tâm không hợp lệ, regime đổi chất, hoặc `|price − center| >
/// RECENTER_ATR_MULT × ATR14`. Kể cả khi đủ điều kiện, vẫn chặn bởi minimumRecenterInterval
/// ("at most once per MIN_RECENTER_INTERVAL_MIN" — never recenter on every tick).
///
/// Thứ tự ưu tiên khi nhiều điều kiện cùng đúng: `CENTER_INVALID > REGIME_CHANGED > DISPLACEMENT` —
/// tâm hỏng là nặng nhất (không tính được gì), rồi tới đổi chất, cuối cùng là lệch giá.
///
/// ATR không đọc được (0/NaN) ⇒ nhánh displacement KHÔNG kích hoạt: ngưỡng 0 sẽ biến mọi dao động
/// thành "vượt ngưỡng" và lật lưới liên tục; thiếu ATR thì để hai nhánh kia quyết định.
pub fn decide_recenter(ctx: RecenterContext, cfg: GridConfig) -> RecenterDecision {
    let mut trigger: Option<RecenterReason> = None;
    if !usable_price(ctx.center) {
        trigger = Some(RecenterReason::CenterInvalid);
    } else if regime_changed_materially(ctx.prev_regime, ctx.regime) {
        trigger = Some(RecenterReason::RegimeChanged);
    } else if ctx.price.is_finite()
        && ctx.atr_abs.is_finite()
        && ctx.atr_abs > 0.0
        && (ctx.price - ctx.center).abs() > cfg.recenter_atr_mult * ctx.atr_abs
    {
        trigger = Some(RecenterReason::DisplacementExceedsAtr);
    }
    let Some(trigger) = trigger else {
        return RecenterDecision {
            recenter: false,
            reason: RecenterReason::DisplacementWithinThreshold,
        };
    };

    let interval_ms = cfg.min_recenter_interval_min * 60_000.0;
    let elapsed = ctx.now_ms - ctx.last_recenter_ms;
    if elapsed.is_finite() && elapsed >= interval_ms {
        return RecenterDecision {
            recenter: true,
            reason: trigger,
        };
    }
    RecenterDecision {
        recenter: false,
        reason: RecenterReason::RecenterCooldown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::compute_features;
    use crate::regime::{flat_candles, gen_candles};

    fn mk(closes: &[f64]) -> Vec<Candle> {
        closes
            .iter()
            .enumerate()
            .map(|(i, v)| Candle {
                ts: i as i64,
                open: *v,
                high: *v,
                low: *v,
                close: *v,
                volume: 1.0,
            })
            .collect()
    }

    fn base_ctx() -> RecenterContext {
        RecenterContext {
            center: 2000.0,
            price: 2000.0,
            atr_abs: 10.0,
            regime: Regime::Sideways,
            prev_regime: Regime::Sideways,
            last_recenter_ms: 0.0,
            now_ms: 10.0 * 3_600_000.0,
        }
    }

    /// §29 — clamp HAI biên. Test CÓ RĂNG: bỏ `clamp` ⇒ 2 assertion đầu ĐỎ.
    #[test]
    fn clamp_bien_do_hai_bien() {
        assert_eq!(
            spacing_bps(0.05, GRID_DEFAULTS),
            GRID_DEFAULTS.min_spacing_bps
        );
        assert_eq!(
            spacing_bps(10.0, GRID_DEFAULTS),
            GRID_DEFAULTS.max_spacing_bps
        );
        assert!((spacing_bps(1.507, GRID_DEFAULTS) - 120.56).abs() < 0.005);
    }

    #[test]
    fn bien_do_tang_tuyen_tinh_theo_atr() {
        // Sàn 110 (quyết định chủ dự án 2026-10-28, §169 gốc 40): chọn ATR vùng CHƯA kẹp
        // (raw = atr × 0.8 × 1e4 ≥ 120 > 110) để chứng minh tính tuyến tính còn nguyên.
        assert_eq!(
            spacing_bps(1.0, GRID_DEFAULTS),
            GRID_DEFAULTS.min_spacing_bps,
            "raw 80 bps < sàn 110 ⇒ phải bị kẹp ở sàn"
        );
        let s1 = spacing_bps(1.5, GRID_DEFAULTS);
        let s2 = spacing_bps(3.0, GRID_DEFAULTS);
        assert!((s1 - 120.0).abs() < 1e-9);
        assert!((s2 - s1 * 2.0).abs() < 1e-9);
        let seq = [1.5, 2.0, 2.5].map(|a| spacing_bps(a, GRID_DEFAULTS));
        for i in 1..seq.len() {
            assert!(seq[i] > seq[i - 1]);
        }
    }

    #[test]
    fn hai_che_do_bien_dong_ra_hai_bien_do() {
        let calm = compute_features(&gen_candles(500, 0.0, 0.3, 5));
        let wild = compute_features(&gen_candles(500, 0.0, 5.0, 5));
        let s_calm = spacing_bps(calm.atr_pct, GRID_DEFAULTS);
        let s_wild = spacing_bps(wild.atr_pct, GRID_DEFAULTS);
        assert!(s_wild > s_calm);
        assert!(s_calm >= GRID_DEFAULTS.min_spacing_bps);
        assert!(s_wild <= GRID_DEFAULTS.max_spacing_bps);
    }

    #[test]
    fn khong_doc_duoc_bien_dong_thi_ve_san() {
        assert_eq!(
            spacing_bps(f64::NAN, GRID_DEFAULTS),
            GRID_DEFAULTS.min_spacing_bps
        );
        assert_eq!(
            spacing_bps(-1.0, GRID_DEFAULTS),
            GRID_DEFAULTS.min_spacing_bps
        );
        assert_eq!(
            spacing_bps(0.0, GRID_DEFAULTS),
            GRID_DEFAULTS.min_spacing_bps
        );
    }

    #[test]
    fn grid_center_la_trung_vi_va_bo_gia_hong() {
        assert_eq!(
            grid_center(&mk(&[10.0, 20.0, 30.0, 40.0, 50.0]), GRID_CENTER_WINDOW),
            30.0
        );
        assert_eq!(
            grid_center(&mk(&[10.0, 20.0, 30.0, 40.0]), GRID_CENTER_WINDOW),
            25.0
        );
        assert_eq!(grid_center(&mk(&[999.0, 1.0, 2.0, 3.0, 4.0]), 4.0), 2.5);
        assert_eq!(grid_center(&[], GRID_CENTER_WINDOW), 0.0);
        assert_eq!(
            grid_center(&mk(&[-5.0, 0.0, 10.0]), GRID_CENTER_WINDOW),
            10.0
        );
    }

    #[test]
    fn muc_vao_ra_theo_log_price() {
        let center = 2000.0;
        let bl = buy_level(center, 121.0);
        assert!((bl - center * (-0.0121_f64).exp()).abs() < 1e-9);
        assert!(bl < center);
        let entry = 1975.95;
        let tp = target_price(entry, 150.0);
        assert!((tp - entry * 0.015_f64.exp()).abs() < 1e-9);
        assert!(tp > entry);
        assert_eq!(buy_level(0.0, 121.0), 0.0);
        assert_eq!(target_price(entry, f64::NAN), 0.0);
    }

    #[test]
    fn plan_grid_du_lieu_hop_le_va_tu_choi_tuong_minh() {
        let c = gen_candles(500, 0.0, 1.5, 9);
        let f = compute_features(&c);
        let plan = plan_grid_default(&c, f.atr_pct, GRID_DEFAULTS).expect("phải có kế hoạch");
        assert!(plan.center > 0.0);
        assert!(plan.spacing_bps >= GRID_DEFAULTS.min_spacing_bps);
        assert!(plan.buy_level < plan.center);
        assert_eq!(plan.bars, 500);
        assert!(plan_grid_default(&[], 1.0, GRID_DEFAULTS).is_none());
    }

    #[test]
    fn chi_recenter_khi_vuot_nguong_atr() {
        let d = |price: f64| {
            decide_recenter(
                RecenterContext {
                    price,
                    ..base_ctx()
                },
                GRID_DEFAULTS,
            )
        };
        assert_eq!(
            d(2020.0),
            RecenterDecision {
                recenter: false,
                reason: RecenterReason::DisplacementWithinThreshold
            }
        );
        assert_eq!(
            d(1975.0),
            RecenterDecision {
                recenter: false,
                reason: RecenterReason::DisplacementWithinThreshold
            },
            "đúng 25 = ngưỡng thì KHÔNG vượt"
        );
        assert_eq!(
            d(2026.0),
            RecenterDecision {
                recenter: true,
                reason: RecenterReason::DisplacementExceedsAtr
            }
        );
    }

    #[test]
    fn cooldown_59_phut_chan_60_phut_cho_phep() {
        let t0 = 1_000_000.0;
        let far = RecenterContext {
            price: 2100.0,
            last_recenter_ms: t0,
            ..base_ctx()
        };
        assert_eq!(
            decide_recenter(
                RecenterContext {
                    now_ms: t0 + 59.0 * 60_000.0,
                    ..far
                },
                GRID_DEFAULTS
            ),
            RecenterDecision {
                recenter: false,
                reason: RecenterReason::RecenterCooldown
            }
        );
        assert_eq!(
            decide_recenter(
                RecenterContext {
                    now_ms: t0 + 60.0 * 60_000.0,
                    ..far
                },
                GRID_DEFAULTS
            ),
            RecenterDecision {
                recenter: true,
                reason: RecenterReason::DisplacementExceedsAtr
            }
        );
    }

    #[test]
    fn doi_nhom_regime_moi_dung_lai_tam() {
        assert!(!regime_changed_materially(Regime::Sideways, Regime::Quiet));
        assert!(!regime_changed_materially(
            Regime::TrendUp,
            Regime::TrendDown
        ));
        assert!(regime_changed_materially(Regime::Sideways, Regime::TrendUp));
        assert!(regime_changed_materially(
            Regime::Volatile,
            Regime::Sideways
        ));
        assert_eq!(
            decide_recenter(
                RecenterContext {
                    regime: Regime::TrendUp,
                    price: 2001.0,
                    ..base_ctx()
                },
                GRID_DEFAULTS
            ),
            RecenterDecision {
                recenter: true,
                reason: RecenterReason::RegimeChanged
            }
        );
        assert_eq!(
            decide_recenter(
                RecenterContext {
                    regime: Regime::Quiet,
                    price: 2001.0,
                    ..base_ctx()
                },
                GRID_DEFAULTS
            ),
            RecenterDecision {
                recenter: false,
                reason: RecenterReason::DisplacementWithinThreshold
            }
        );
    }

    #[test]
    fn center_invalid_van_bi_khung_interval_chan() {
        assert_eq!(
            decide_recenter(
                RecenterContext {
                    center: f64::NAN,
                    ..base_ctx()
                },
                GRID_DEFAULTS
            ),
            RecenterDecision {
                recenter: true,
                reason: RecenterReason::CenterInvalid
            }
        );
        assert_eq!(
            decide_recenter(
                RecenterContext {
                    center: 0.0,
                    ..base_ctx()
                },
                GRID_DEFAULTS
            ),
            RecenterDecision {
                recenter: true,
                reason: RecenterReason::CenterInvalid
            }
        );
        assert_eq!(
            decide_recenter(
                RecenterContext {
                    center: f64::NAN,
                    last_recenter_ms: 1_000_000.0,
                    now_ms: 1_000_000.0 + 59.0 * 60_000.0,
                    ..base_ctx()
                },
                GRID_DEFAULTS
            ),
            RecenterDecision {
                recenter: false,
                reason: RecenterReason::RecenterCooldown
            }
        );
    }

    #[test]
    fn atr_bang_0_thi_khong_recenter_du_gia_nhich() {
        let flat = compute_features(&flat_candles(80, 100.0));
        assert_eq!(flat.atr_abs, 0.0);
        let sp = spacing_bps(flat.atr_pct, GRID_DEFAULTS);
        assert_eq!(sp, GRID_DEFAULTS.min_spacing_bps);
        assert!(buy_level(100.0, sp).is_finite());
        assert!(target_price(100.0, sp).is_finite());
        let ctx = RecenterContext {
            center: 100.0,
            price: 100.0,
            atr_abs: flat.atr_abs,
            regime: Regime::Quiet,
            prev_regime: Regime::Quiet,
            ..base_ctx()
        };
        assert_eq!(
            decide_recenter(ctx, GRID_DEFAULTS),
            RecenterDecision {
                recenter: false,
                reason: RecenterReason::DisplacementWithinThreshold
            }
        );
        assert_eq!(
            decide_recenter(
                RecenterContext {
                    price: 150.0,
                    ..ctx
                },
                GRID_DEFAULTS
            ),
            RecenterDecision {
                recenter: false,
                reason: RecenterReason::DisplacementWithinThreshold
            }
        );
    }

    #[test]
    fn tat_dinh_replay() {
        let c = gen_candles(500, 0.2, 2.0, 21);
        let f = compute_features(&c);
        assert_eq!(
            plan_grid_default(&c, f.atr_pct, GRID_DEFAULTS),
            plan_grid_default(&c, f.atr_pct, GRID_DEFAULTS)
        );
        let ctx = RecenterContext {
            price: 2100.0,
            atr_abs: 12.0,
            ..base_ctx()
        };
        assert_eq!(
            decide_recenter(ctx, GRID_DEFAULTS),
            decide_recenter(ctx, GRID_DEFAULTS)
        );
    }
}
