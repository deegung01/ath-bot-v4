//! Động cơ vốn §42-44 + §43 ORDER SIZE — hàm THUẦN, không I/O (test được mọi nhánh từ chối).
//!
//! **Port NGUYÊN** từ `argx/src/strategy/capital.ts`.
//!
//! Phạm vi có chủ đích: §43 đòi `orderSize = min(capitalBasedSize, riskBasedSize, inventoryBasedSize,
//! liquidityBasedSize, venueMinimum, venueMaximum)`. Đây là PHẦN LÕI vốn + sàn + trần:
//!  - `capitalBasedSize` = vốn triển khai được (§42: micro mode ⇒ đúng 1 chu kỳ mở, cỡ lệnh lấy từ vốn);
//!  - `venueMinimum` = MIN_ORDER_USD (sàn lệnh, §169);
//!  - `venueMaximum` = LIVE_NOTIONAL_CAP_USD (trần per-trade, D11);
//!  - các ràng buộc còn lại do tầng gọi áp thêm — chúng chỉ được phép LÀM NHỎ hơn kết quả ở đây.
//!
//! §44: vốn dưới sàn lệnh ⇒ `CAPITAL_TOO_LOW` = OBSERVE_ONLY (vẫn đo/thu thập, KHÔNG swap thật).
//!
//! ## Ghi chú port (Rust ≠ TS ở mức kiểu)
//! Bản TS dùng `bigint` vô hạn cho số học tiền raw. Rust dùng `u128` (tối đa ≈3,4e38) và **bão hoà theo
//! hướng AN TOÀN**: mọi tràn số ⇒ trả `0` (tầng gọi TỪ CHỐI kèm mã §108), **không bao giờ** wrap-around
//! (wrap = tiêu nhiều hơn số USD cho phép). Không thêm crate `num-bigint`: máy operator 4 GB và dep mới
//! phải tải về — trong khi `u128` thừa sức cho mọi cỡ lệnh thật (USDT0 6 decimals, WETH 18 decimals).

/// §43: đầu vào cỡ lệnh từ vốn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrderSizeInput {
    /// §42: `totalEquity − gasReserve`.
    pub deployable_usd: f64,
    /// MIN_ORDER_USD — sàn lệnh (và ở micro, mặc định cũng là ngưỡng vốn tối thiểu §44).
    pub min_order_usd: f64,
    /// LIVE_NOTIONAL_CAP_USD — trần per-trade (D11); chỉ CẮT cỡ lệnh, không chặn giao dịch.
    pub live_notional_cap_usd: f64,
}

/// Mã lý do cỡ lệnh (§108).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderSizeCode {
    CapitalTooLow,
    OrderBelowMinOrder,
    AboveLiveCap,
}

impl OrderSizeCode {
    pub fn as_str(self) -> &'static str {
        match self {
            OrderSizeCode::CapitalTooLow => "CAPITAL_TOO_LOW",
            OrderSizeCode::OrderBelowMinOrder => "ORDER_BELOW_MIN_ORDER",
            OrderSizeCode::AboveLiveCap => "ABOVE_LIVE_CAP",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrderSizeDecision {
    /// Cỡ lệnh USD hợp lệ để đưa xuống tầng dưới; 0 = TỪ CHỐI (khi đó `reason` luôn khác `None`).
    pub usd: f64,
    /// `None` = không có gì phải báo; `Some(..)` = mã lý do SCREAMING_SNAKE (§108). Không nhánh im lặng.
    pub reason: Option<OrderSizeCode>,
}

/// §43/§44: cỡ lệnh tối đa đặt được từ vốn triển khai.
///
/// - vốn < sàn lệnh ⇒ `CAPITAL_TOO_LOW` (§44 OBSERVE_ONLY);
/// - `min(vốn, trần LIVE)`: nếu sau khi áp trần mà cỡ tụt dưới sàn ⇒ `ORDER_BELOW_MIN_ORDER` (§43 "invalid → REJECT");
/// - vốn > trần ⇒ cỡ = trần kèm mã `ABOVE_LIVE_CAP` để nói rõ vì sao lệnh nhỏ hơn vốn (D11: cap là trần
///   per-trade "until asset-change simulation", **không** phải lệnh cấm giao dịch — lệnh vẫn được đặt, ở mức trần).
pub fn order_size_usd(input: OrderSizeInput) -> OrderSizeDecision {
    if input.deployable_usd < input.min_order_usd {
        return OrderSizeDecision {
            usd: 0.0,
            reason: Some(OrderSizeCode::CapitalTooLow),
        };
    }
    let usd = crate::regime::js_min(input.deployable_usd, input.live_notional_cap_usd);
    if usd < input.min_order_usd {
        return OrderSizeDecision {
            usd: 0.0,
            reason: Some(OrderSizeCode::OrderBelowMinOrder),
        };
    }
    OrderSizeDecision {
        usd,
        reason: if input.deployable_usd > input.live_notional_cap_usd {
            Some(OrderSizeCode::AboveLiveCap)
        } else {
            None
        },
    }
}

/// Mã lý do cỡ lệnh BÁN.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SellSizeCode {
    SellNoInventory,
}

impl SellSizeCode {
    pub fn as_str(self) -> &'static str {
        match self {
            SellSizeCode::SellNoInventory => "SELL_NO_INVENTORY",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SellSizeInput {
    /// Raw amount đang giữ của token sẽ bán (WETH: 18 decimals).
    pub inventory_raw: u128,
    /// decimals của token — dùng để trả kèm `units` đọc được cho log/audit (§167); số học tiền luôn bằng số nguyên.
    pub decimals: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SellSizeDecision {
    /// Raw amount sẽ bán; 0 = không bán được.
    pub raw: u128,
    /// `raw / 10^decimals`, CHỈ để log — không dùng cho số học tiền.
    pub units: f64,
    pub reason: Option<SellSizeCode>,
}

/// Spot long-only: lệnh thoát BÁN đúng phần đang giữ (toàn bộ tồn kho) — không bao giờ bán quá tồn kho.
///
/// Muốn bán một phần (chốt lời từng mức lưới) thì tầng gọi truyền `inventory_raw` đã cắt bớt.
/// §P4 GATE: tồn kho = 0 ⇒ từ chối `SELL_NO_INVENTORY`, không im lặng phát lệnh bán rỗng (§108).
pub fn sell_size_raw(input: SellSizeInput) -> SellSizeDecision {
    if input.inventory_raw == 0 {
        return SellSizeDecision {
            raw: 0,
            units: 0.0,
            reason: Some(SellSizeCode::SellNoInventory),
        };
    }
    SellSizeDecision {
        raw: input.inventory_raw,
        units: (input.inventory_raw as f64) / 10f64.powi(input.decimals as i32),
        reason: None,
    }
}

/// Floor CHÍNH XÁC của `value × 10^decimals`, tính trên **biểu diễn thập phân** của `f64`.
///
/// Lý do không dùng `floor((usd/price) × 10^decimals)` bằng số thực: phép nhân hụt vài ulp
/// (vd `3.54 / 1 × 1e6 = 3539999.9999999995`) rồi floor mất oan 1 đơn vị nhỏ nhất; còn phép dịch chữ số
/// thập phân thì **không bao giờ hụt và không bao giờ làm tròn LÊN**.
///
/// `format!("{}", v)` của Rust in ra biểu diễn thập phân NGẮN NHẤT đủ round-trip — cùng thuật toán với
/// `Number.prototype.toString()` của V8 ⇒ cùng chữ số ⇒ cùng kết quả (được kiểm bằng probe đối chiếu).
///
/// Tràn `u128` ⇒ trả 0 (từ chối), xem ghi chú đầu file.
fn floor_scaled_decimal(value: f64, decimals: u32) -> u128 {
    const TEN: u128 = 10;
    let s = format!("{value}");
    // Rust không bao giờ in dạng mũ cho `Display`, nhưng vẫn xử lý để khớp nhánh JS ("1e-7"/"1e+21").
    let (mantissa, exp) = match s.split_once(['e', 'E']) {
        Some((m, e)) => (m.to_string(), e.parse::<i32>().unwrap_or(0)),
        None => (s, 0),
    };
    let (int_raw, frac_raw) = match mantissa.split_once('.') {
        Some((i, f)) => (i.to_string(), f.to_string()),
        None => (mantissa, String::new()),
    };
    let digits = format!("{int_raw}{frac_raw}"); // toàn chữ số, không dấu (value > 0)
    let frac_digits = frac_raw.len() as i32 - exp; // số chữ số sau dấu chấm của giá trị đầy đủ
    let Ok(n) = digits.parse::<u128>() else {
        return 0; // chuỗi chữ số vượt u128 ⇒ từ chối (không phải cỡ lệnh thật)
    };
    let shift = decimals as i32 - frac_digits;
    if shift >= 0 {
        TEN.checked_pow(shift as u32)
            .and_then(|p| n.checked_mul(p))
            .unwrap_or(0)
    } else {
        match TEN.checked_pow((-shift) as u32) {
            Some(p) => n / p, // chia nguyên với n ≥ 0 chính là floor
            None => 0,
        }
    }
}

/// Quy số USD → raw amount của token (giá USD trên 1 token), **FLOOR** xuống đơn vị nhỏ nhất:
/// không bao giờ tiêu quá số USD cho phép.
///
/// Trả 0 khi tham số vô nghĩa (`usd <= 0`, `price <= 0`, decimals không hợp lệ) — tầng gọi phải tự từ chối
/// theo §108, hàm này không giả vờ thành công.
pub fn to_raw_amount_usd(usd: f64, price_usd_per_token: f64, decimals: u32) -> u128 {
    // `!(x > 0.0)` của bản TS loại CẢ NaN (NaN > 0 = false) ⇒ viết tường minh để không đổi nghĩa.
    if usd.is_nan()
        || usd <= 0.0
        || price_usd_per_token.is_nan()
        || price_usd_per_token <= 0.0
        || decimals > 36
    {
        return 0;
    }
    let units = usd / price_usd_per_token;
    if !units.is_finite() || units <= 0.0 {
        return 0;
    }
    floor_scaled_decimal(units, decimals)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// §169: MIN_ORDER_USD=3, LIVE_NOTIONAL_CAP_USD=25 (mặc định của spec).
    const MIN_ORDER: f64 = 3.0;
    const LIVE_CAP: f64 = 25.0;

    const fn input(deployable_usd: f64, live_notional_cap_usd: f64) -> OrderSizeInput {
        OrderSizeInput {
            deployable_usd,
            min_order_usd: MIN_ORDER,
            live_notional_cap_usd,
        }
    }

    #[test]
    fn duoi_tran_thi_co_lenh_bang_von_khong_canh_bao() {
        assert_eq!(
            order_size_usd(input(4.0, LIVE_CAP)),
            OrderSizeDecision {
                usd: 4.0,
                reason: None
            }
        );
    }

    #[test]
    fn bien_dung_bang_san_thi_duoc_vao_lenh() {
        assert_eq!(
            order_size_usd(input(3.0, LIVE_CAP)),
            OrderSizeDecision {
                usd: 3.0,
                reason: None
            }
        );
        assert_eq!(
            order_size_usd(input(2.999, LIVE_CAP)),
            OrderSizeDecision {
                usd: 0.0,
                reason: Some(OrderSizeCode::CapitalTooLow)
            }
        );
    }

    #[test]
    fn bien_dung_bang_tran_la_hop_le_khong_canh_bao() {
        assert_eq!(
            order_size_usd(input(LIVE_CAP, LIVE_CAP)),
            OrderSizeDecision {
                usd: LIVE_CAP,
                reason: None
            }
        );
    }

    #[test]
    fn vuot_tran_thi_cat_ve_tran_kem_ma() {
        assert_eq!(
            order_size_usd(input(100.0, LIVE_CAP)),
            OrderSizeDecision {
                usd: LIVE_CAP,
                reason: Some(OrderSizeCode::AboveLiveCap)
            }
        );
    }

    #[test]
    fn tran_thap_hon_san_thi_tu_choi() {
        assert_eq!(
            order_size_usd(input(10.0, 2.0)),
            OrderSizeDecision {
                usd: 0.0,
                reason: Some(OrderSizeCode::OrderBelowMinOrder)
            }
        );
    }

    #[test]
    fn von_0_hoac_am_thi_capital_too_low() {
        assert_eq!(
            order_size_usd(input(0.0, LIVE_CAP)).reason,
            Some(OrderSizeCode::CapitalTooLow)
        );
        assert_eq!(
            order_size_usd(input(-1.0, LIVE_CAP)).reason,
            Some(OrderSizeCode::CapitalTooLow)
        );
    }

    /// P4 GATE: không bao giờ có cỡ > trần, và mọi cỡ dùng được đều ≥ sàn.
    #[test]
    fn khong_bao_gio_vuot_tran_hoac_duoi_san() {
        for deployable in [3.0, 4.0, 15.0, 25.0, 40.0, 100.0] {
            for cap in [2.0, 3.0, 10.0, 25.0] {
                let r = order_size_usd(input(deployable, cap));
                assert!(r.usd <= cap);
                if r.usd > 0.0 {
                    assert!(r.usd >= MIN_ORDER);
                }
                if r.reason.is_none() {
                    assert!(r.usd >= MIN_ORDER);
                }
            }
        }
    }

    #[test]
    fn sell_khong_co_ton_kho_thi_tu_choi() {
        assert_eq!(
            sell_size_raw(SellSizeInput {
                inventory_raw: 0,
                decimals: 18
            }),
            SellSizeDecision {
                raw: 0,
                units: 0.0,
                reason: Some(SellSizeCode::SellNoInventory)
            }
        );
    }

    #[test]
    fn sell_co_ton_kho_thi_ban_dung_phan_dang_giu() {
        let r = sell_size_raw(SellSizeInput {
            inventory_raw: 5_500_000_000_000_000,
            decimals: 18,
        });
        assert_eq!(r.raw, 5_500_000_000_000_000);
        assert!((r.units - 0.0055).abs() < 1e-12);
        assert_eq!(r.reason, None);
        assert_eq!(
            sell_size_raw(SellSizeInput {
                inventory_raw: 1,
                decimals: 18
            })
            .reason,
            None
        );
    }

    /// USDT0 6 decimals — chính xác tuyệt đối, KHÔNG hụt 1 đơn vị vì sai số nhị phân.
    #[test]
    fn to_raw_usdt0_6_decimals_chinh_xac_tuyet_doi() {
        assert_eq!(to_raw_amount_usd(3.0, 1.0, 6), 3_000_000);
        assert_eq!(to_raw_amount_usd(3.54, 1.0, 6), 3_540_000); // 3.54/1 × 1e6 = 3539999.9999999995 nếu floor bằng số thực
        assert_eq!(to_raw_amount_usd(2.9, 1.0, 6), 2_900_000);
    }

    /// WETH 18 decimals — floor đúng, không bao giờ vượt số USD cho phép.
    #[test]
    fn to_raw_weth_18_decimals_floor_dung() {
        let raw = to_raw_amount_usd(3.7, 2714.0, 18);
        assert_eq!(raw, 1_363_301_400_147_384, "floor của 3,7/2714 × 1e18");
        assert!((raw as f64 / 1e18) * 2714.0 <= 3.7 * (1.0 + 1e-9));
        assert_eq!(to_raw_amount_usd(3.7, 2714.0, 6), 1363); // floor, KHÔNG làm tròn lên
        assert_eq!(to_raw_amount_usd(4.0, 2.0, 0), 2); // decimals = 0: floor(2) = 2
        assert_eq!(to_raw_amount_usd(5.9, 2.0, 0), 2); // floor(2,95) = 2 — bằng chứng là floor, không phải round
    }

    #[test]
    fn to_raw_tham_so_vo_nghia_tra_0() {
        assert_eq!(to_raw_amount_usd(0.0, 1.0, 6), 0);
        assert_eq!(to_raw_amount_usd(-1.0, 1.0, 6), 0);
        assert_eq!(to_raw_amount_usd(3.0, 0.0, 6), 0);
        assert_eq!(to_raw_amount_usd(3.0, 1.0, 37), 0); // decimals > 36 (bản TS: !Number.isInteger hoặc > 36)
        assert_eq!(to_raw_amount_usd(f64::NAN, 1.0, 6), 0);
    }

    /// Bão hoà AN TOÀN: cỡ lệnh vượt `u128` ⇒ 0 (từ chối), KHÔNG wrap-around.
    #[test]
    fn tran_u128_thi_tu_choi_khong_wrap() {
        // 1e30 token × 1e18 đơn vị = 1e48 > u128::MAX (~3,4e38)
        assert_eq!(to_raw_amount_usd(1e30, 1.0, 18), 0);
        assert_eq!(to_raw_amount_usd(1e300, 1.0, 18), 0);
        // nhưng cỡ lệnh thật thì vẫn đúng
        assert_eq!(to_raw_amount_usd(100.0, 1.0, 6), 100_000_000);
    }
}
