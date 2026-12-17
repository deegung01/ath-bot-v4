//! Đặc trưng cho tầng chiến lược (§28-39) — đầu vào THUẦN cho grid/regime/exit.
//!
//! **Port NGUYÊN** từ `argx/src/strategy/features.ts`. Xây trên [`crate::regime`]: KHÔNG cài lại chỉ báo,
//! chỉ gom + đổi đơn vị cho tầng trên.
//!
//! Hợp đồng an toàn (bài học C8/S3): `regime` và `data_sufficient` **LUÔN** lấy từ
//! [`crate::regime::classify_regime`] — chỉ báo một mình không phải kết luận về thị trường.
//! Thiếu dữ liệu ⇒ tầng trên KHÔNG được giao dịch, dù các số ở đây trông thế nào.
//!
//! Thuần: không I/O, không đọc đồng hồ; cùng đầu vào ⇒ cùng đầu ra (điều kiện replay P4).

use crate::regime::{
    atr_series, bollinger, classify_regime, di_series, ema_slope_series, last_of, range_series,
    Candle, Regime, Scores,
};

/// Bộ đặc trưng của một thời điểm (§28-39).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Features {
    /// ATR14 / close × 100 — đơn vị PHẦN TRĂM (mặc định §29: `1.507` nghĩa là 1.507%).
    pub atr_pct: f64,
    /// ATR14 theo đơn vị giá — dùng cho ngưỡng recenter (§30: `displacement > k × ATR`).
    pub atr_abs: f64,
    /// ADX14 (§33).
    pub adx: f64,
    pub plus_di: f64,
    pub minus_di: f64,
    /// (upper − lower) / middle × 100 của Bollinger 20/2.
    pub bb_width_pct: f64,
    /// % thay đổi EMA50 giữa 2 nến liền kề gần nhất.
    pub ema50_slope_pct: f64,
    /// (max − min) / close × 100 trong 50 nến gần nhất.
    pub range50_pct: f64,
    pub last_close: f64,
    pub bars: usize,
    /// `true` khi có ≥ [`crate::regime::MIN_HISTORY_BARS`] (400) nến ĐÃ ĐÓNG (§100/§5148).
    pub data_sufficient: bool,
    /// Kết luận của engine; khi `data_sufficient = false` chỉ là giá trị an toàn, KHÔNG phải kết luận.
    pub regime: Regime,
    /// Điểm số (§31-39) — features chỉ CHUYỂN TIẾP, không tự tính lại (§31-39, C8/S3).
    pub scores: Scores,
}

/// Tính bộ đặc trưng từ nến ĐÃ ĐÓNG (§100/§5148 — "closed candles only").
///
/// Chỉ báo vẫn được tính khi chưa đủ 200 nến (replay cần thấy dữ liệu dần về), NHƯNG
/// `regime`/`data_sufficient`/`scores` lấy nguyên từ [`classify_regime`] — dưới ngưỡng đó engine
/// coi như "chưa biết gì cả". Mọi phép chia đều có chốt `> 0`; mảng rỗng trả bộ số 0 an toàn,
/// không bao giờ NaN.
pub fn compute_features(candles: &[Candle]) -> Features {
    let close: Vec<f64> = candles.iter().map(|c| c.close).collect();
    let last_close = last_of(&close);

    let atr_abs = last_of(&atr_series(candles, 14));
    let di = di_series(candles, 14);
    let bb = bollinger(&close, 20, 2.0);
    let mid = last_of(&bb.middle);
    let slope = ema_slope_series(&close, 50);

    // NGUỒN DUY NHẤT cho regime/data_sufficient/scores (§31-39, C8/S3).
    let m = classify_regime(candles);

    Features {
        atr_pct: if last_close > 0.0 {
            (atr_abs / last_close) * 100.0
        } else {
            0.0
        },
        atr_abs,
        adx: last_of(&di.adx),
        plus_di: last_of(&di.plus_di),
        minus_di: last_of(&di.minus_di),
        bb_width_pct: if mid > 0.0 {
            ((last_of(&bb.upper) - last_of(&bb.lower)) / mid) * 100.0
        } else {
            0.0
        },
        ema50_slope_pct: last_of(&slope),
        range50_pct: last_of(&range_series(candles, 50)),
        last_close,
        bars: candles.len(),
        data_sufficient: m.data_sufficient,
        regime: m.regime,
        scores: m.scores,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regime::{classify_regime, flat_candles, gen_candles};

    fn close_to(a: f64, b: f64, digits: i32) {
        let tol = 0.5 * 10f64.powi(-digits);
        assert!((a - b).abs() <= tol, "{a} != {b} (sai số > 10^-{digits})");
    }

    /// Bản TS: `expect(f.X).toBeCloseTo(m.X, 9)` cho mọi trường ⇒ features KHÔNG tự diễn giải lại.
    #[test]
    fn tren_400_nen_khop_tung_so_voi_classify_regime() {
        let c = gen_candles(500, 0.3, 1.5, 7);
        let f = compute_features(&c);
        let m = classify_regime(&c);
        assert_eq!(f.bars, 500);
        close_to(f.last_close, c[c.len() - 1].close, 10);
        close_to(f.atr_pct, m.atr_pct, 9);
        close_to(f.adx, m.adx, 9);
        close_to(f.plus_di, m.plus_di, 9);
        close_to(f.minus_di, m.minus_di, 9);
        close_to(f.bb_width_pct, m.bb_width, 9);
        close_to(f.ema50_slope_pct, m.ema50_slope, 9);
        close_to(f.range50_pct, m.range50, 9);
        assert_eq!(f.regime, m.regime);
        assert!(f.data_sufficient);
    }

    #[test]
    fn atr_abs_va_atr_pct_nhat_quan() {
        let f = compute_features(&gen_candles(260, 0.2, 2.0, 3));
        assert!(f.atr_abs > 0.0);
        close_to(f.atr_pct, (f.atr_abs / f.last_close) * 100.0, 9);
    }

    #[test]
    fn nguong_400_va_399_nen_da_dong() {
        assert!(compute_features(&gen_candles(400, 0.2, 1.0, 42)).data_sufficient);
        assert!(!compute_features(&gen_candles(399, 0.2, 1.0, 42)).data_sufficient);
    }

    #[test]
    fn duoi_200_nen_chi_bao_van_tinh_nhung_khong_phai_ket_luan() {
        let f = compute_features(&gen_candles(120, 0.5, 1.0, 42));
        assert!(!f.data_sufficient);
        assert_eq!(f.regime, Regime::Quiet);
        assert_eq!(f.scores.trend_strength, 0.0);
        assert!(f.atr_abs > 0.0);
    }

    #[test]
    fn gia_phang_tuyet_doi_khong_nan_cac_bien_do_bang_0() {
        let f = compute_features(&flat_candles(80, 100.0));
        for v in [
            f.atr_pct,
            f.atr_abs,
            f.adx,
            f.plus_di,
            f.minus_di,
            f.bb_width_pct,
            f.ema50_slope_pct,
            f.range50_pct,
            f.last_close,
        ] {
            assert!(v.is_finite(), "phải hữu hạn, gặp {v}");
        }
        assert_eq!(f.atr_pct, 0.0);
        assert_eq!(f.bb_width_pct, 0.0);
        assert_eq!(f.range50_pct, 0.0);
    }

    #[test]
    fn mang_rong_tra_bo_so_an_toan() {
        let f = compute_features(&[]);
        assert_eq!(f.bars, 0);
        assert_eq!(f.last_close, 0.0);
        assert!(!f.data_sufficient);
        assert_eq!(f.atr_pct, 0.0);
        assert_eq!(f.adx, 0.0);
    }

    #[test]
    fn thuan_va_tat_dinh() {
        let c = gen_candles(240, 0.1, 1.2, 11);
        assert_eq!(compute_features(&c), compute_features(&c));
    }
}
