//! Kinh tế học giao dịch §61 (ECONOMICS GATE) + §63 (GAS COST) + §59 (APPROVAL ECONOMICS).
//!
//! **Port NGUYÊN** từ `argx/src/strategy/economics.ts`. Hàm THUẦN, không I/O: mọi phụ thuộc
//! (quote, giá gas, ETH/USD) truyền vào qua tham số, để tầng chiến lược test được mọi nhánh không cần mạng.
//!
//! ## Luật sở hữu chi phí (§61/§62 — KHÔNG bao giờ đếm hai lần)
//! - phí pool + price impact + lệch feed/pool: đến từ QUOTE, gói sẵn trong `entry_quote_cost_bps`;
//! - gas: chỉ đến từ mô hình gas (§63) qua `gas_usd_entry` / `gas_usd_exit`;
//! - **slippage: là tham số BẢO VỆ, KHÔNG phải chi phí (§65)** — module cố ý **KHÔNG có** trường
//!   slippage trong BẤT KỲ struct đầu vào nào, nên không tồn tại đường nào để trừ nó như một khoản chi phí.
//!   (Bản TS chứng minh điều này bằng cách nhét thêm `slippageBps` vào đầu vào và khẳng định kết quả
//!   KHÔNG đổi; ở Rust điều đó mạnh hơn: không có trường thì không thể nhét — và test "5 số hạng đúng
//!   một lần" vẫn ghim con số.)
//!
//! Tương thích số học với bản TS: cùng thứ tự phép tính như `requiredTargetBps` trong
//! `argx/src/engine/pipeline.ts` ⇒ cùng kết quả; bộ số nghiệm thu nằm ở `argx/tests/strategy.economics.test.ts`
//! (khoá bằng `toBeCloseTo(…, 10)`) và được port lại trong `#[cfg(test)]` bên dưới.

/// §59: approval gas ước tính một lần (USD) — giá trị mặc định của bản đang chạy, giữ nguyên để không đổi hành vi.
pub const DEFAULT_SETUP_GAS_USD: f64 = 0.05;

/// §59/§169: `SETUP_AMORTIZATION_TRADES` — số kỳ phân bổ chi phí approve một lần (B10: hết magic `10`).
pub const DEFAULT_SETUP_AMORTIZE_CYCLES: f64 = 10.0;

/// §63: `expectedGasUsd = gasUnits × (baseFee + priorityFee) × ETHUSD(feed)`.
///
/// §63 nói gas là **đơn vị nguyên** (units/wei); trường từ chain là số nguyên lớn ⇒ dùng
/// [`gas_cost_usd_raw`] cho `u128` (tương đương `Number(bigint)` của bản TS: cùng một phép đổi IEEE-754).
pub fn gas_cost_usd(gas_units: f64, gas_price_wei: f64, eth_usd: f64) -> f64 {
    (gas_units * gas_price_wei / 1e18) * eth_usd
}

/// Như [`gas_cost_usd`] nhưng nhận số nguyên lớn (dạng dữ liệu thật từ chain / `QuoterV2.gasEstimate`).
pub fn gas_cost_usd_raw(gas_units: u128, gas_price_wei: u128, eth_usd: f64) -> f64 {
    gas_cost_usd(gas_units as f64, gas_price_wei as f64, eth_usd)
}

/// §61: `gasBps(tx) = expectedGasUsd / notionalUsd × 1e4`.
///
/// `notional <= 0` ⇒ `+∞`, KHÔNG chia 0 im lặng: không có giao dịch notional 0 nào hợp lệ
/// (bước 9 của pipeline §128 cũng dùng đúng quy ước này cho `gasCostBps`).
pub fn gas_bps_of_notional(gas_usd: f64, notional_usd: f64) -> f64 {
    if notional_usd > 0.0 {
        (gas_usd / notional_usd) * 1e4
    } else {
        f64::INFINITY
    }
}

/// §59: `setupBps = approvalGasUsd / SETUP_AMORTIZATION_TRADES / notionalUsd × 1e4`.
///
/// Khi đã có đủ 2 approval, tầng gọi truyền `approvals_done: Some(true)` cho [`round_trip_cost_bps`]
/// ⇒ `setupBps = 0` ("0 once both approvals exist"). `notional <= 0` hoặc số kỳ ≤ 0 ⇒ 0
/// (không có gì để phân bổ; không chia 0 im lặng).
pub fn setup_bps_of_notional(setup_gas_usd: f64, amortize_trades: f64, notional_usd: f64) -> f64 {
    if notional_usd > 0.0 && amortize_trades > 0.0 {
        (setup_gas_usd / amortize_trades / notional_usd) * 1e4
    } else {
        0.0
    }
}

/// Đầu vào [`round_trip_cost_bps`] — đúng các số hạng §61, mỗi thứ đúng MỘT nguồn (không double-count).
///
/// CỐ Ý **không có** trường slippage (§65 — tham số bảo vệ, không phải chi phí).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoundTripCostInput {
    /// Chi phí phía VÀO (bps), LẤY TỪ QUOTE (§61: `(quotedExecPrice − mid)/mid × 1e4`); đã gồm phí pool +
    /// price impact + lệch feed/pool — tầng gọi KHÔNG cộng thêm các khoản đó lần nữa.
    pub entry_quote_cost_bps: f64,
    /// `EXIT_COST_MARGIN_BPS` (§61): ước lượng phía RA khi chưa có quote thật.
    pub exit_cost_margin_bps: f64,
    /// `expectedGasUsd` (§63) của chiều vào — dùng [`gas_cost_usd`]/[`gas_cost_usd_raw`] để quy đổi.
    pub gas_usd_entry: f64,
    /// `expectedGasUsd` (§63) của chiều ra. Pipeline tính gas MỘT lần: truyền cùng giá trị cho cả hai chiều.
    pub gas_usd_exit: f64,
    pub notional_usd: f64,
    /// §59: chi phí setup (approve) một lần, USD; `None` ⇒ [`DEFAULT_SETUP_GAS_USD`] (B10 — hết magic 0.05).
    pub setup_gas_usd: Option<f64>,
    /// §59: số kỳ amortize; `None` ⇒ [`DEFAULT_SETUP_AMORTIZE_CYCLES`] (B10 — hết magic 10).
    pub setup_amortize_cycles: Option<f64>,
    /// `Some(true)` khi đã có đủ 2 approval ⇒ `setupBps = 0` (§59).
    pub approvals_done: Option<bool>,
}

impl RoundTripCostInput {
    /// Đầu vào với các trường tuỳ chọn để mặc định (tiện cho tầng gọi).
    pub fn new(
        entry_quote_cost_bps: f64,
        exit_cost_margin_bps: f64,
        gas_usd_entry: f64,
        gas_usd_exit: f64,
        notional_usd: f64,
    ) -> Self {
        Self {
            entry_quote_cost_bps,
            exit_cost_margin_bps,
            gas_usd_entry,
            gas_usd_exit,
            notional_usd,
            setup_gas_usd: None,
            setup_amortize_cycles: None,
            approvals_done: None,
        }
    }
}

/// §61: `roundTripCostBps = entryQuoteCostBps + exitQuoteCostBps + gasBps(entry) + gasBps(exit) + setupBps`
/// với `exitQuoteCostBps = entryQuoteCostBps + EXIT_COST_MARGIN_BPS`.
///
/// Đúng 5 số hạng, mỗi số hạng một lần (§62).
pub fn round_trip_cost_bps(input: RoundTripCostInput) -> f64 {
    let exit = input.entry_quote_cost_bps + input.exit_cost_margin_bps;
    let gas_entry = gas_bps_of_notional(input.gas_usd_entry, input.notional_usd);
    let gas_exit = gas_bps_of_notional(input.gas_usd_exit, input.notional_usd);
    let setup = if input.approvals_done.unwrap_or(false) {
        0.0
    } else {
        setup_bps_of_notional(
            input.setup_gas_usd.unwrap_or(DEFAULT_SETUP_GAS_USD),
            input
                .setup_amortize_cycles
                .unwrap_or(DEFAULT_SETUP_AMORTIZE_CYCLES),
            input.notional_usd,
        )
    };
    input.entry_quote_cost_bps + exit + gas_entry + gas_exit + setup
}

/// §61: `requiredTargetBps = roundTripCostBps × COST_SAFETY_MULT + MIN_NET_PROFIT_BPS`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RequiredTargetInput {
    pub cost: RoundTripCostInput,
    pub cost_safety_mult: f64,
    pub min_net_profit_bps: f64,
}

/// Ngưỡng lợi nhuận tối thiểu (bps) mà `plannedTargetBps` (biên độ lưới) phải đạt được thì ENTRY mới hợp lệ.
///
/// Ở vốn micro, sàn chi phí này chi phối: lưới rộng ra và giao dịch thưa đi — đúng hành vi §61 mong muốn.
pub fn required_target_bps(input: RequiredTargetInput) -> f64 {
    round_trip_cost_bps(input.cost) * input.cost_safety_mult + input.min_net_profit_bps
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Số đo §61 (probe read-only 2026-10-06 trên Arbitrum, QuoterV2, KHÔNG gửi giao dịch).
    const ETH_USD: f64 = 2714.0;
    const GAS_PRICE_WEI: u128 = 20_000_000; // 0,02 gwei

    /// Quote giả định đúng hình dạng QuoteResult; số gas lấy từ probe §61.
    #[derive(Clone, Copy)]
    struct LegacyQuote {
        price_impact_bps: f64,
        fee: f64,
        gas_estimate: u128,
    }

    #[derive(Clone, Copy)]
    struct LegacyCfg {
        exit_cost_margin_bps: f64,
        cost_safety_mult: f64,
        min_net_profit_bps: f64,
    }

    /// Bản SAO NGUYÊN VĂN công thức đang chạy trong `src/engine/pipeline.ts` (hàm `requiredTargetBps`,
    /// khoảng dòng 337-346) — chỉ dùng làm MỐC PIN trong test.
    fn legacy_required_target_bps(
        q: LegacyQuote,
        notional_usd: f64,
        cfg: LegacyCfg,
        gas_bps_override: Option<f64>,
    ) -> f64 {
        let entry = q.price_impact_bps + (q.fee / 100.0) / 2.0;
        let exit = entry + cfg.exit_cost_margin_bps;
        let gas_bps = gas_bps_override.unwrap_or_else(|| {
            (q.gas_estimate as f64 * GAS_PRICE_WEI as f64 / 1e18 * ETH_USD) / notional_usd * 10000.0
        });
        let setup = if notional_usd > 0.0 {
            (0.05 / 10.0 / notional_usd) * 10000.0
        } else {
            0.0
        };
        let rt = entry + exit + 2.0 * gas_bps + setup;
        rt * cfg.cost_safety_mult + cfg.min_net_profit_bps
    }

    /// Gọi module MỚI quanh cùng đầu vào.
    fn new_required_target_bps(
        q: LegacyQuote,
        notional_usd: f64,
        cfg: LegacyCfg,
        gas_usd_override: Option<f64>,
    ) -> f64 {
        let gas_usd = gas_usd_override
            .unwrap_or_else(|| gas_cost_usd_raw(q.gas_estimate, GAS_PRICE_WEI, ETH_USD));
        required_target_bps(RequiredTargetInput {
            cost: RoundTripCostInput {
                entry_quote_cost_bps: q.price_impact_bps + (q.fee / 100.0) / 2.0,
                exit_cost_margin_bps: cfg.exit_cost_margin_bps,
                gas_usd_entry: gas_usd,
                gas_usd_exit: gas_usd,
                notional_usd,
                setup_gas_usd: Some(0.05), // B10: hằng số cũ 0.05 / 10 nay là tham số tường minh
                setup_amortize_cycles: Some(10.0),
                approvals_done: None,
            },
            cost_safety_mult: cfg.cost_safety_mult,
            min_net_profit_bps: cfg.min_net_profit_bps,
        })
    }

    const Q_005: LegacyQuote = LegacyQuote {
        price_impact_bps: 2.5,
        fee: 500.0,
        gas_estimate: 96318,
    };
    const Q_001: LegacyQuote = LegacyQuote {
        price_impact_bps: 4.8,
        fee: 100.0,
        gas_estimate: 158722,
    };
    const CFG: LegacyCfg = LegacyCfg {
        exit_cost_margin_bps: 10.0,
        cost_safety_mult: 1.5,
        min_net_profit_bps: 30.0,
    };
    const NOTIONALS: [f64; 5] = [3.54, 3.7, 23.5, 25.0, 100.0];

    /// Đầu vào dùng chung cho các test quan hệ (quote đo C7: pool 0,05%, gas 94150, ETH $2714).
    fn base_rt() -> RoundTripCostInput {
        let gas = gas_cost_usd_raw(94150, 20_000_000, ETH_USD);
        RoundTripCostInput::new(6.2, 10.0, gas, gas, 3.7)
    }

    fn close_to(a: f64, b: f64, digits: i32) {
        assert!(
            (a - b).abs() <= 0.5 * 10f64.powi(-digits),
            "{a} != {b} (quá 10^-{digits})"
        );
    }

    #[test]
    fn gas_cost_usd_khop_so_do_61() {
        let usd = gas_cost_usd(96318.0, 20_000_000.0, ETH_USD);
        close_to(usd, 0.0052, 4); // §61: "0.0052 USD per swap"
        close_to(usd, 0.00522814104, 10);
        // số nguyên (dạng dữ liệu thật từ chain) và number phải cho CÙNG kết quả
        assert_eq!(gas_cost_usd_raw(96318, GAS_PRICE_WEI, ETH_USD), usd);
    }

    #[test]
    fn gas_bps_va_notional_khong_chia_0_im_lang() {
        let g = gas_cost_usd(96318.0, 20_000_000.0, ETH_USD);
        close_to(gas_bps_of_notional(g, 3.54), 14.76876, 10);
        assert_eq!(gas_bps_of_notional(0.01, 0.0), f64::INFINITY);
        assert_eq!(gas_bps_of_notional(0.01, -1.0), f64::INFINITY);
    }

    #[test]
    fn setup_bps_theo_so_ky_va_chot_chong_chia_0() {
        close_to(
            setup_bps_of_notional(0.05, 10.0, 3.54),
            14.124293785310734,
            10,
        );
        assert_eq!(setup_bps_of_notional(0.05, 10.0, 0.0), 0.0);
        assert_eq!(setup_bps_of_notional(0.05, 0.0, 3.54), 0.0);
    }

    /// §62 "mỗi khoản một chủ": kết quả ĐÚNG BẰNG tổng 5 số hạng viết tay, mỗi khoản đúng MỘT lần.
    ///
    /// Đây cũng là chốt §65: nếu ai thêm slippage (hay bất cứ khoản nào) vào công thức thì tổng tay
    /// KHÔNG còn khớp ⇒ test ĐỎ.
    #[test]
    fn round_trip_moi_so_hang_dung_mot_lan() {
        let input = base_rt();
        let gas_bps = (input.gas_usd_entry / 3.7) * 1e4;
        let setup_bps = (0.05 / 10.0 / 3.7) * 1e4;
        let expected = 6.2 + (6.2 + 10.0) + gas_bps + gas_bps + setup_bps;
        close_to(round_trip_cost_bps(input), expected, 10);
    }

    /// PIN §61: KẾT QUẢ Y HỆT công thức đang chạy trong pipeline.ts (2 quote × 5 notional).
    #[test]
    fn pin_ket_qua_y_het_cong_thuc_pipeline() {
        for q in [Q_005, Q_001] {
            for n in NOTIONALS {
                close_to(
                    new_required_target_bps(q, n, CFG, None),
                    legacy_required_target_bps(q, n, CFG, None),
                    10,
                );
            }
        }
    }

    /// PIN đường ghi đè gasBps (pipeline bước 9 → 15: gas tính MỘT lần rồi truyền xuống).
    #[test]
    fn pin_duong_ghi_de_gas_bps() {
        let n = 23.5;
        let override_bps = 40.0;
        let gas_usd = (override_bps * n) / 1e4;
        close_to(
            new_required_target_bps(Q_005, n, CFG, Some(gas_usd)),
            legacy_required_target_bps(Q_005, n, CFG, Some(override_bps)),
            10,
        );
    }

    /// Khớp CỠ SỐ với ví dụ ĐO của §61: ~3,54 USD → ~126 bps; ~23,50 USD → ~70 bps.
    #[test]
    fn khop_co_so_vi_du_do_cua_61() {
        let at354 = new_required_target_bps(Q_005, 3.54, CFG, None);
        assert!(
            (at354 - 126.0).abs() < 2.0,
            "3,54 USD → {at354} (kỳ vọng ~125,49)"
        );
        let at2350 = new_required_target_bps(Q_005, 23.5, CFG, None);
        assert!(
            (at2350 - 70.0).abs() < 1.0,
            "23,5 USD → {at2350} (kỳ vọng ~69,87)"
        );
    }

    #[test]
    fn required_target_bps_bang_round_trip_nhan_he_so_cong_san() {
        let rt = round_trip_cost_bps(base_rt());
        close_to(
            required_target_bps(RequiredTargetInput {
                cost: base_rt(),
                cost_safety_mult: 1.0,
                min_net_profit_bps: 0.0,
            }),
            rt,
            10,
        );
        close_to(
            required_target_bps(RequiredTargetInput {
                cost: base_rt(),
                cost_safety_mult: 2.0,
                min_net_profit_bps: 7.0,
            }),
            rt * 2.0 + 7.0,
            10,
        );
    }

    #[test]
    fn approvals_done_thi_so_hang_setup_bien_mat() {
        let with_setup = round_trip_cost_bps(base_rt());
        let without_setup = round_trip_cost_bps(RoundTripCostInput {
            approvals_done: Some(true),
            ..base_rt()
        });
        let setup = setup_bps_of_notional(
            DEFAULT_SETUP_GAS_USD,
            DEFAULT_SETUP_AMORTIZE_CYCLES,
            base_rt().notional_usd,
        );
        close_to(with_setup - without_setup, setup, 10);
    }

    #[test]
    fn b10_tham_so_tuong_minh_giu_nguyen_hanh_vi_cu() {
        assert_eq!(DEFAULT_SETUP_GAS_USD, 0.05);
        assert_eq!(DEFAULT_SETUP_AMORTIZE_CYCLES, 10.0);
        let rt_default = round_trip_cost_bps(base_rt());
        let rt_explicit = round_trip_cost_bps(RoundTripCostInput {
            setup_gas_usd: Some(0.05),
            setup_amortize_cycles: Some(10.0),
            ..base_rt()
        });
        assert_eq!(rt_default, rt_explicit);
        let n = base_rt().notional_usd;
        let rt_double_gas = round_trip_cost_bps(RoundTripCostInput {
            setup_gas_usd: Some(0.1),
            ..base_rt()
        });
        close_to(
            rt_double_gas - rt_default,
            ((0.1 - 0.05) / 10.0 / n) * 1e4,
            10,
        );
        let rt_half_amort = round_trip_cost_bps(RoundTripCostInput {
            setup_amortize_cycles: Some(20.0),
            ..base_rt()
        });
        close_to(
            rt_default - rt_half_amort,
            (0.05 / 10.0 / n - 0.05 / 20.0 / n) * 1e4,
            10,
        );
    }
}
