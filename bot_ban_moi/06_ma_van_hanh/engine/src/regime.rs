//! Chỉ báo chế độ thị trường (Regime) — §32-39, Part C.
//!
//! **Port NGUYÊN** từ `argx/src/regime/engine.ts` (oracle TS). Mọi phép tính giữ ĐÚNG thứ tự toán tử
//! của bản TS để hai bên cho **cùng chữ số** (mục tiêu "khớp số", không phải "gần giống").
//!
//! Thuần: không I/O, không đọc đồng hồ, cùng đầu vào ⇒ cùng đầu ra (điều kiện replay P4).
//!
//! ## Hai chi tiết port cần nhớ (TS ≠ Rust ở mức ngôn ngữ)
//! 1. `Math.max`/`Math.min` của JS **lan NaN** và phân biệt `-0`/`+0`; `f64::max`/`f64::min` của Rust
//!    thì **bỏ qua** NaN ⇒ dùng [`js_max`]/[`js_min`] để không lặng lẽ đổi kết luận khi nến có NaN.
//! 2. `tsconfig` bản TS bật `noUncheckedIndexedAccess` nên mọi truy cập mảng đều có `?? 0`; Rust đã
//!    an toàn chỉ số, nhưng vẫn giữ quy ước "thiếu dữ liệu ⇒ 0, KHÔNG ném lỗi" (nến thiếu là chuyện
//!    thường khi feed vừa khởi động).

/// §100/§5148: số nến ĐÃ ĐÓNG tối thiểu để được coi là "đủ dữ liệu để giao dịch".
pub const MIN_HISTORY_BARS: usize = 400;

/// Số nến tối thiểu để TÍNH được chỉ báo (chưa phải đèn xanh để giao dịch).
const MIN_BARS: usize = 200;

/// Một nến ĐÃ ĐÓNG (khớp `Candle` của `argx/src/feeds/feed.ts`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Candle {
    /// ms, mốc mở nến.
    pub ts: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
}

/// Kết luận chế độ thị trường (§32-39). `Quiet` là **giá trị an toàn** khi chưa đủ dữ liệu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Regime {
    TrendUp,
    TrendDown,
    Sideways,
    Volatile,
    Quiet,
}

/// Toàn bộ nhãn regime, theo đúng thứ tự bản TS (`REGIMES` trong `exits.ts`).
pub const REGIMES: [Regime; 5] = [
    Regime::TrendUp,
    Regime::TrendDown,
    Regime::Sideways,
    Regime::Volatile,
    Regime::Quiet,
];

impl Regime {
    /// Chuỗi đúng như oracle TS (`'trend_up'`, …) — dùng cho log/audit/so khớp vi sai.
    pub fn as_str(self) -> &'static str {
        match self {
            Regime::TrendUp => "trend_up",
            Regime::TrendDown => "trend_down",
            Regime::Sideways => "sideways",
            Regime::Volatile => "volatile",
            Regime::Quiet => "quiet",
        }
    }
}

/// `Math.max` của JS: lan NaN, `-0 < +0` theo IEEE nhưng trả về giá trị "lớn hơn" đúng như JS.
pub fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b {
        a
    } else {
        b
    }
}

/// `Math.min` của JS: lan NaN; giữ `-0` khi hai số bằng nhau về giá trị.
pub fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b {
        a
    } else if b < a {
        b
    } else if a.is_sign_negative() {
        a
    } else {
        b
    }
}

/// Điểm số §31-39 (nguồn duy nhất cho quyết định regime là [`classify_regime`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scores {
    pub trend_strength: f64,
    pub panic_score: f64,
    pub range_score: f64,
}

/// Kết quả phân loại regime — khớp `RegimeMetrics` của bản TS.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RegimeMetrics {
    pub adx: f64,
    pub plus_di: f64,
    pub minus_di: f64,
    /// ATR / close × 100.
    pub atr_pct: f64,
    /// (upper − lower) / middle × 100.
    pub bb_width: f64,
    /// % thay đổi EMA50 giữa 2 nến.
    pub ema50_slope: f64,
    /// (max − min) / close × 100 trong 50 nến.
    pub range50: f64,
    pub regime: Regime,
    /// `false` ⇒ **KHÔNG được giao dịch**; khi đó `regime` chỉ là giá trị an toàn, không phải kết luận.
    pub data_sufficient: bool,
    pub scores: Scores,
}

/// Số cuối cùng của mảng, hoặc 0 nếu rỗng.
pub fn last_of(arr: &[f64]) -> f64 {
    match arr.last() {
        Some(v) => *v,
        None => 0.0,
    }
}

/// Trung bình động đơn giản. `period = 0` ⇒ mảng rỗng (bản TS cho NaN/rác ở đầu vào không hợp lệ này;
/// mọi caller của cả hai bản đều dùng period cố định > 0).
pub fn sma(values: &[f64], period: usize) -> Vec<f64> {
    let mut out = Vec::new();
    if period == 0 || values.len() < period {
        return out;
    }
    for i in (period - 1)..values.len() {
        let mut sum = 0.0;
        for v in &values[(i + 1 - period)..=i] {
            sum += *v;
        }
        out.push(sum / period as f64);
    }
    out
}

/// EMA theo seed = SMA của `period` phần tử đầu (đúng bản TS, không phải EMA "khởi động bằng giá đầu").
pub fn ema(values: &[f64], period: usize) -> Vec<f64> {
    if period == 0 || values.len() < period {
        return Vec::new();
    }
    let alpha = 2.0 / (period as f64 + 1.0);
    let mut cur = 0.0;
    for v in &values[..period] {
        cur += *v;
    }
    cur /= period as f64;
    let mut out = vec![cur];
    for v in &values[period..] {
        cur = alpha * *v + (1.0 - alpha) * cur;
        out.push(cur);
    }
    out
}

/// Làm mượt Wilder (ATR/DI/ADX).
pub fn wilder(values: &[f64], period: usize) -> Vec<f64> {
    if period == 0 || values.len() < period {
        return Vec::new();
    }
    let mut sum = 0.0;
    for v in &values[..period] {
        sum += *v;
    }
    let mut avg = sum / period as f64;
    let mut out = vec![avg];
    for v in &values[period..] {
        avg = (avg * (period as f64 - 1.0) + *v) / period as f64;
        out.push(avg);
    }
    out
}

/// True range — KHÔNG có phần tử cho nến đầu (giống bản TS).
pub fn true_range(candles: &[Candle]) -> Vec<f64> {
    let mut out = Vec::new();
    for i in 1..candles.len() {
        let c = candles[i];
        let prev = candles[i - 1];
        let hl = c.high - c.low;
        let hc = (c.high - prev.close).abs();
        let lc = (c.low - prev.close).abs();
        out.push(js_max(js_max(hl, hc), lc));
    }
    out
}

pub fn atr_series(candles: &[Candle], period: usize) -> Vec<f64> {
    wilder(&true_range(candles), period)
}

/// Chuỗi ADX / +DI / −DI.
#[derive(Debug, Clone, PartialEq)]
pub struct DiSeries {
    pub adx: Vec<f64>,
    pub plus_di: Vec<f64>,
    pub minus_di: Vec<f64>,
}

pub fn di_series(candles: &[Candle], period: usize) -> DiSeries {
    let mut plus_dm: Vec<f64> = Vec::new();
    let mut minus_dm: Vec<f64> = Vec::new();
    for i in 1..candles.len() {
        let c = candles[i];
        let prev = candles[i - 1];
        let up = c.high - prev.high;
        let down = prev.low - c.low;
        plus_dm.push(if up > down && up > 0.0 { up } else { 0.0 });
        minus_dm.push(if down > up && down > 0.0 { down } else { 0.0 });
    }
    let tr = wilder(&true_range(candles), period);
    let p_s = wilder(&plus_dm, period);
    let m_s = wilder(&minus_dm, period);
    let mut plus_di: Vec<f64> = Vec::new();
    let mut minus_di: Vec<f64> = Vec::new();
    for i in 0..p_s.len() {
        let denom = tr.get(i).copied().unwrap_or(0.0);
        plus_di.push(if denom > 0.0 {
            (p_s[i] / denom) * 100.0
        } else {
            0.0
        });
        minus_di.push(if denom > 0.0 {
            (m_s[i] / denom) * 100.0
        } else {
            0.0
        });
    }
    let mut dx: Vec<f64> = Vec::new();
    for i in 0..plus_di.len() {
        let p = plus_di[i];
        let m = minus_di[i];
        let denom = p + m;
        dx.push(if denom > 0.0 {
            ((p - m).abs() / denom) * 100.0
        } else {
            0.0
        });
    }
    DiSeries {
        adx: wilder(&dx, period),
        plus_di,
        minus_di,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BollingerSeries {
    pub upper: Vec<f64>,
    pub middle: Vec<f64>,
    pub lower: Vec<f64>,
}

pub fn bollinger(values: &[f64], period: usize, mult: f64) -> BollingerSeries {
    let middle = sma(values, period);
    let mut upper: Vec<f64> = Vec::new();
    let mut lower: Vec<f64> = Vec::new();
    for (i, mean) in middle.iter().enumerate() {
        let mean = *mean;
        let end = i + period - 1;
        let mut variance = 0.0;
        for v in &values[(end + 1 - period)..=end] {
            variance += (*v - mean) * (*v - mean);
        }
        let std = (variance / period as f64).sqrt();
        upper.push(mean + mult * std);
        lower.push(mean - mult * std);
    }
    BollingerSeries {
        upper,
        middle,
        lower,
    }
}

/// Biên độ (max − min)/close × 100 trên cửa sổ `window` nến, trả chuỗi theo thời gian.
pub fn range_series(candles: &[Candle], window: usize) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    if window == 0 || candles.len() < window {
        return out;
    }
    for i in (window - 1)..candles.len() {
        let mut hi = f64::NEG_INFINITY;
        let mut lo = f64::INFINITY;
        for c in &candles[(i + 1 - window)..=i] {
            if c.high > hi {
                hi = c.high;
            }
            if c.low < lo {
                lo = c.low;
            }
        }
        let close = candles[i].close;
        out.push(if close > 0.0 && hi.is_finite() && lo.is_finite() {
            ((hi - lo) / close) * 100.0
        } else {
            0.0
        });
    }
    out
}

pub fn ema_slope_series(values: &[f64], period: usize) -> Vec<f64> {
    let line = ema(values, period);
    let mut out: Vec<f64> = Vec::new();
    for i in 1..line.len() {
        let prev = line[i - 1];
        let cur = line[i];
        out.push(if prev > 0.0 {
            ((cur - prev) / prev) * 100.0
        } else {
            0.0
        });
    }
    out
}

/// Bộ số "an toàn": chưa đủ dữ liệu ⇒ KHÔNG kết luận gì.
fn empty_metrics() -> RegimeMetrics {
    RegimeMetrics {
        adx: 0.0,
        plus_di: 0.0,
        minus_di: 0.0,
        atr_pct: 0.0,
        bb_width: 0.0,
        ema50_slope: 0.0,
        range50: 0.0,
        regime: Regime::Quiet,
        data_sufficient: false,
        scores: Scores {
            trend_strength: 0.0,
            panic_score: 0.0,
            range_score: 0.0,
        },
    }
}

/// Phân loại regime từ nến đóng (cần ≥ 200 nến để TÍNH; ≥ 400 mới `data_sufficient`).
///
/// Thứ tự phân loại QUAN TRỌNG (§31): xét TREND trước VOLATILE — xu hướng mạnh luôn có BB rộng,
/// nếu xét volatile trước thì mọi xu hướng thật đều bị nuốt.
pub fn classify_regime(candles: &[Candle]) -> RegimeMetrics {
    if candles.len() < MIN_BARS {
        return empty_metrics();
    }
    let close: Vec<f64> = candles.iter().map(|c| c.close).collect();
    let close_last = last_of(&close);
    if close_last <= 0.0 {
        return empty_metrics();
    }

    let di = di_series(candles, 14);
    let atr = atr_series(candles, 14);
    let bb = bollinger(&close, 20, 2.0);
    let slope = ema_slope_series(&close, 50);
    let range50v = range_series(candles, 50);

    let adx_val = last_of(&di.adx);
    let plus_di_val = last_of(&di.plus_di);
    let minus_di_val = last_of(&di.minus_di);
    let atr_pct = (last_of(&atr) / close_last) * 100.0;
    let mid = last_of(&bb.middle);
    let bb_width = if mid > 0.0 {
        ((last_of(&bb.upper) - last_of(&bb.lower)) / mid) * 100.0
    } else {
        0.0
    };
    let slope_val = last_of(&slope);
    let range50_val = last_of(&range50v);

    let trend_strength = js_max(adx_val, (plus_di_val - minus_di_val).abs());
    let panic_score = js_max(0.0, atr_pct * 10.0 - bb_width);
    let range_score = js_max(0.0, 100.0 - js_max(trend_strength, panic_score));

    let regime = if trend_strength >= 70.0 && plus_di_val > minus_di_val {
        Regime::TrendUp
    } else if trend_strength >= 70.0 && minus_di_val > plus_di_val {
        Regime::TrendDown
    } else if atr_pct > 4.0 && bb_width > 4.0 {
        Regime::Volatile
    } else if range50_val < 2.0 {
        Regime::Quiet
    } else {
        Regime::Sideways
    };

    RegimeMetrics {
        adx: adx_val,
        plus_di: plus_di_val,
        minus_di: minus_di_val,
        atr_pct,
        bb_width,
        ema50_slope: slope_val,
        range50: range50_val,
        regime,
        // §100/§5148: cần ≥ MIN_HISTORY_BARS (400) NẾN ĐÃ ĐÓNG mới coi là "đủ dữ liệu để giao dịch".
        data_sufficient: candles.len() >= MIN_HISTORY_BARS,
        scores: Scores {
            trend_strength: trend_strength.round(),
            panic_score: panic_score.round(),
            range_score: range_score.round(),
        },
    }
}

/// Map regime → chiến lược (Part C, §32-39). `trend_down` → `none` vì spot long-only.
///
/// `data_sufficient` là tham số BẮT BUỘC (không có mặc định) để không thể map regime sang chiến lược
/// mà quên kiểm tra dữ liệu: **thiếu dữ liệu ⇒ `none`, KHÔNG giao dịch** (bài học "quiet" từng bị đọc
/// thành "thị trường yên ắng" trong khi sự thật là "chưa biết gì cả").
pub fn regime_to_strategy(regime: Regime, data_sufficient: bool) -> &'static str {
    if !data_sufficient {
        return "none";
    }
    match regime {
        Regime::TrendUp => "ema_cross",
        Regime::Sideways => "adaptive_grid",
        Regime::Volatile => "rsi_revert",
        Regime::Quiet => "sma_cross",
        Regime::TrendDown => "none",
    }
}

/// Cổng vào lệnh theo regime: phải ĐỦ DỮ LIỆU và không phải xu hướng giảm (long-only, D2).
pub fn regime_allows_entry(m: &RegimeMetrics) -> bool {
    m.data_sufficient && m.regime != Regime::TrendDown
}

/// Sinh nến tổng hợp **tất định** (LCG) — dùng cho test và cho probe đối chiếu vi sai Rust↔TS.
///
/// Cố ý dùng `f64` cho `seed`: bản TS viết `seed * 1103515245` bằng number nên **mất độ chính xác**
/// trên 2^53 trước khi lấy `% 2^31`. Giữ nguyên chuỗi phép tính f64 ⇒ sinh ra **cùng** bộ nến như TS
/// (nếu dùng số nguyên 64-bit ở đây thì hai bên sẽ lệch nhau ngay từ nến thứ 2).
pub fn gen_candles(n: usize, drift_pct: f64, noise_pct: f64, seed: u32) -> Vec<Candle> {
    let mut seed = seed as f64;
    let mut rnd = || {
        seed = (seed * 1103515245.0 + 12345.0) % 2147483648.0;
        seed / 2147483648.0 - 0.5
    };
    let mut out = Vec::with_capacity(n);
    let mut price = 2000.0_f64;
    for i in 0..n {
        price *= 1.0 + drift_pct / 100.0 + (noise_pct / 100.0) * rnd();
        let high = price * (1.0 + (noise_pct / 2.0 / 100.0) * rnd().abs());
        let low = price * (1.0 - (noise_pct / 2.0 / 100.0) * rnd().abs());
        out.push(Candle {
            ts: 1_700_000_000_000 + (i as i64) * 900_000,
            open: price,
            high,
            low,
            close: price,
            volume: 100.0 + i as f64,
        });
    }
    out
}

/// Nến phẳng tuyệt đối (mọi trường = `v`) — tiện cho ca biên.
pub fn flat_candles(n: usize, v: f64) -> Vec<Candle> {
    (0..n)
        .map(|i| Candle {
            ts: i as i64,
            open: v,
            high: v,
            low: v,
            close: v,
            volume: 1.0,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sma_ema_dung_kich_thuoc_va_gia_tri_bien() {
        assert_eq!(sma(&[1.0, 2.0, 3.0, 4.0], 2), vec![1.5, 2.5, 3.5]);
        assert_eq!(last_of(&[]), 0.0);
        let e = ema(&[1.0, 2.0, 3.0, 4.0, 5.0], 3);
        assert_eq!(e.len(), 3);
        assert!((e[0] - 2.0).abs() < 1e-10);
    }

    #[test]
    fn atr_im_khi_gia_phang_va_duong_khi_bien_dong() {
        assert_eq!(last_of(&atr_series(&flat_candles(60, 100.0), 14)), 0.0);
        let noisy = gen_candles(60, 0.0, 2.0, 42);
        assert!(last_of(&atr_series(&noisy, 14)) > 0.0);
    }

    #[test]
    fn di_xu_huong_tang_thi_plus_di_lon_hon() {
        let up = gen_candles(220, 0.8, 0.6, 42);
        let d = di_series(&up, 14);
        assert!(last_of(&d.plus_di) > last_of(&d.minus_di));
    }

    #[test]
    fn bollinger_dai_tren_lon_hon_hoac_bang_giua() {
        let c = gen_candles(120, 0.1, 2.0, 42);
        let close: Vec<f64> = c.iter().map(|x| x.close).collect();
        let bb = bollinger(&close, 20, 2.0);
        assert!(last_of(&bb.upper) >= last_of(&bb.middle));
        assert!(last_of(&bb.middle) >= last_of(&bb.lower));
    }

    #[test]
    fn range_series_dung_cong_thuc() {
        let flat: Vec<Candle> = (0..60)
            .map(|i| Candle {
                ts: i,
                open: 100.0,
                high: 101.0,
                low: 99.0,
                close: 100.0,
                volume: 1.0,
            })
            .collect();
        assert!((last_of(&range_series(&flat, 50)) - 2.0).abs() < 1e-6);
    }

    #[test]
    fn duoi_200_nen_thi_khong_giao_dich() {
        let short = gen_candles(50, 1.0, 1.0, 42);
        let m = classify_regime(&short);
        assert!(!m.data_sufficient);
        assert_eq!(m.regime, Regime::Quiet);
        assert_eq!(m.scores.trend_strength, 0.0);
        assert_eq!(regime_to_strategy(m.regime, m.data_sufficient), "none");
        assert!(!regime_allows_entry(&m));
    }

    #[test]
    fn nguong_400_nen_do_su_dung() {
        assert!(classify_regime(&gen_candles(500, 0.3, 1.0, 42)).data_sufficient);
        let mid = classify_regime(&gen_candles(300, 0.3, 1.0, 42));
        assert!(!mid.data_sufficient);
        assert!(!regime_allows_entry(&mid));
    }

    #[test]
    fn thieu_du_lieu_thi_chien_luoc_luon_la_none() {
        for r in REGIMES {
            assert_eq!(regime_to_strategy(r, false), "none");
        }
        assert_eq!(regime_to_strategy(Regime::Sideways, true), "adaptive_grid");
    }

    #[test]
    fn xu_huong_tang_manh_ra_trend_up_va_map_ema_cross() {
        let up = gen_candles(500, 1.2, 0.4, 42);
        let m = classify_regime(&up);
        assert_eq!(m.regime, Regime::TrendUp);
        assert_eq!(regime_to_strategy(m.regime, m.data_sufficient), "ema_cross");
        assert!(m.plus_di > m.minus_di);
        assert!(regime_allows_entry(&m));
    }

    #[test]
    fn xu_huong_giam_manh_ra_trend_down_va_khong_mo_lenh() {
        let down = gen_candles(260, -1.2, 0.4, 42);
        let m = classify_regime(&down);
        assert_eq!(m.regime, Regime::TrendDown);
        assert_eq!(regime_to_strategy(Regime::TrendDown, true), "none");
        assert!(!regime_allows_entry(&m));
    }

    #[test]
    fn di_ngang_bien_do_nho_khong_phai_trend() {
        let m = classify_regime(&gen_candles(260, 0.0, 0.25, 42));
        assert!(m.regime == Regime::Sideways || m.regime == Regime::Quiet);
        assert_ne!(m.regime, Regime::TrendUp);
    }

    #[test]
    fn bien_dong_manh_ra_volatile_hoac_co_diem_panic() {
        let m = classify_regime(&gen_candles(260, 0.0, 9.0, 42));
        if m.regime == Regime::Volatile {
            assert_eq!(
                regime_to_strategy(m.regime, m.data_sufficient),
                "rsi_revert"
            );
        } else {
            assert!(m.scores.panic_score > 0.0);
        }
    }

    /// §31 — thứ tự xét TREND trước VOLATILE.
    ///
    /// Bộ nến chọn CÓ CHỦ Ý nằm trong **vùng giao**: thỏa điều kiện volatile (`atrPct > 4 && bbWidth > 4`)
    /// VÀ điều kiện trend (`trendStrength >= 70`). Ở vùng đó **thứ tự xét là thứ duy nhất quyết định**
    /// kết quả ⇒ đảo thứ tự là test ĐỎ.
    ///
    /// (Ca cũ port từ bản TS — `gen(260, drift 1.5, noise 3)` — KHÔNG có răng: nó vẫn ra trend kể cả khi
    /// đảo thứ tự, vì bộ nến đó không thỏa điều kiện volatile. Đã đo bằng teeth m3: XANH ⇒ test mù ⇒ sửa.
    /// Bộ nến mới tìm bằng quét oracle: 59/588 ca thỏa CẢ HAI điều kiện, chọn ca mạnh nhất.)
    #[test]
    fn trend_duoc_xet_truoc_volatile() {
        let m = classify_regime(&gen_candles(260, 4.0, 12.0, 2));
        assert!(
            m.atr_pct > 4.0 && m.bb_width > 4.0,
            "phải THỎA điều kiện volatile (atrPct={}, bbWidth={})",
            m.atr_pct,
            m.bb_width
        );
        assert!(
            js_max(m.adx, (m.plus_di - m.minus_di).abs()) >= 70.0,
            "phải THỎA điều kiện trend bằng GIÁ TRỊ THÔ (adx={}, +DI-−DI={})",
            m.adx,
            m.plus_di - m.minus_di
        );
        assert_eq!(
            m.regime,
            Regime::TrendUp,
            "xu hướng mạnh có BB rộng vẫn PHẢI ra trend (đảo thứ tự ⇒ volatile)"
        );
        assert!(m.plus_di > m.minus_di);
    }

    /// Mặt còn lại của §31: bộ nến chỉ thỏa điều kiện volatile (KHÔNG đủ `trendStrength` THÔ) ⇒ volatile.
    ///
    /// ⚠️ Bẫy đã gặp: `scores.trend_strength` là số ĐÃ LÀM TRÒN (`Math.round`/`.round()`), còn quyết định
    /// phân loại dùng giá trị THÔ. Ca này có `scores.trend_strength == 70` nhưng `adx == 69.71 < 70`
    /// ⇒ KHÔNG phải trend. Vì vậy test khẳng định trên `adx`/`+DI−−DI`, không trên `scores`.
    #[test]
    fn chi_co_dieu_kien_volatile_thi_ra_volatile() {
        let m = classify_regime(&gen_candles(260, 2.0, 15.0, 3));
        assert!(m.atr_pct > 4.0 && m.bb_width > 4.0);
        assert!(
            m.adx < 70.0 && (m.plus_di - m.minus_di).abs() < 70.0,
            "ca này KHÔNG đủ mạnh để thành trend"
        );
        assert!(
            m.scores.trend_strength < 70.5,
            "điểm ĐÃ LÀM TRÒN có thể chạm 70 — xem ghi chú"
        );
        assert_eq!(m.regime, Regime::Volatile);
    }

    /// PIN `wilder()` — làm mượt Wilder phải khớp TỪNG BIT với oracle TS.
    ///
    /// Mốc lấy từ oracle (`node -e "import(...dist/src/regime/engine.js).wilder(...)"`), KHÔNG chép tay.
    /// Test CÓ RĂNG: đổi công thức làm mượt (vd `avg = values[i]`) ⇒ ĐỎ ngay.
    #[test]
    fn wilder_lam_muot_dung_tung_so() {
        let values: Vec<f64> = (1..=10).map(|i| i as f64).collect();
        let expected: [f64; 8] = [
            2.0,
            2.6666666666666665,
            3.444444444444444,
            4.296296296296297,
            5.197530864197531,
            6.131687242798354,
            7.0877914951989025,
            8.058527663465936,
        ];
        let got = wilder(&values, 3);
        assert_eq!(got.len(), expected.len());
        for (i, (g, e)) in got.iter().zip(expected.iter()).enumerate() {
            assert_eq!(g.to_bits(), e.to_bits(), "wilder[{i}] = {g} ≠ {e}");
        }
        // Giá phẳng ⇒ làm mượt giữ nguyên (không trôi), và mảng dài hơn cửa sổ thì mất `period-1` phần tử đầu.
        assert_eq!(wilder(&[5.0; 6], 3), vec![5.0, 5.0, 5.0, 5.0]);
        assert!(wilder(&[1.0, 2.0], 3).is_empty());
        // ATR14 = wilder(trueRange) — 3 số cuối trên cùng bộ nến như probe (gen 60/0.5/2/seed 3).
        let atr = atr_series(&gen_candles(60, 0.5, 2.0, 3), 14);
        assert_eq!(atr.len(), 46);
        let tail = &atr[43..];
        let expected_tail: [f64; 3] = [21.382341439908167, 20.393706331085724, 21.790059799622643];
        for (i, (g, e)) in tail.iter().zip(expected_tail.iter()).enumerate() {
            assert_eq!(g.to_bits(), e.to_bits(), "atr tail[{i}] = {g} ≠ {e}");
        }
    }

    #[test]
    fn tat_dinh_cung_du_lieu_cung_ket_qua() {
        let c = gen_candles(250, 0.3, 1.5, 7);
        assert_eq!(classify_regime(&c), classify_regime(&c));
    }

    /// Nến có NaN: JS lan NaN qua `Math.max` ⇒ giữ nguyên hành vi đó (không lặng lẽ thành số).
    #[test]
    fn js_max_min_lan_nan_nhu_js() {
        assert!(js_max(f64::NAN, 1.0).is_nan());
        assert!(js_min(f64::NAN, 1.0).is_nan());
        assert_eq!(js_max(-0.0, 0.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(js_min(0.0, -0.0).to_bits(), (-0.0_f64).to_bits());
    }

    #[test]
    fn mang_rong_khong_nan_khong_nem() {
        let m = classify_regime(&[]);
        assert_eq!(m.adx, 0.0);
        assert!(!m.data_sufficient);
        assert!(true_range(&[]).is_empty());
        assert!(atr_series(&[], 14).is_empty());
    }
}
