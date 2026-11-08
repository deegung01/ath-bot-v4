//! Mô hình gas — **ĐÃ ĐO THẬT**, không phải hằng số đoán. Port từ `argx/src/chain/gas.ts`.
//!
//! `QuoterV2.gasEstimate` (94.169 cho pool 0,05%) **KHÔNG** phải chi phí thật của một tx: nó là gas của lần
//! MÔ PHỎNG lời gọi quote — thiếu **gas nội tại của tx** (21.000), **calldata** (Arbitrum tính gas cho byte
//! calldata) và **overhead của router + transfer ERC-20**. Đo trên 6 tx `SwapRouter02` THẬT trên Arbitrum
//! (`build/probe/probe_l1_fee2.mjs`, 2026-10-11): `gasUsed` = **127.250 – 151.229** ⇒ cao hơn số quote
//! **+35% … +60%**.
//!
//! Arbitrum (Nitro) còn thu **phí L1 data fee** TRẢ THÊM bằng ETH: `phí L1 = receipt.gasUsedForL1 × L1 base
//! fee`, với `gasUsedForL1` ≈ **552** gas/swap. Ở L1 base fee hiện tại (0,0021 gwei) phí này chỉ ~0,04% của
//! phí L2 — nhưng nó tỉ lệ THUẬN với L1 base fee, nên ở mức L1 ~10 gwei nó đã xấp xỉ hoặc vượt phí L2.
//! Coi nó bằng 0 là sai; coi nó là hằng số cũng sai ⇒ nó là THAM SỐ do tầng gọi đọc từ chain.
//!
//! **MỘT bản duy nhất** của cách tính (`swap_cost_usd`): pipeline §61 nội bộ và tầng dự trữ gas phải dùng
//! CÙNG hàm — trước P7-I mục 6, pipeline tự ráp `quote.gasEstimate × gasPrice × ethUsd` (thiếu overhead +
//! L1) nên ngưỡng §61 **LẠC QUAN** so với mô hình mà runner đã đo.

use crate::economics::gas_cost_usd_raw;

/// `QuoterV2.gasEstimate` cho pool USD₮0/WETH **0,05%** — pool đang dùng (đo 2026-10-07).
pub const QUOTE_GAS_ESTIMATE_0P05: u128 = 94_169;
/// `QuoterV2.gasEstimate` cho pool **0,01%**: 158.722 gas/swap (+65% — lý do KHÔNG dùng pool đó ở vốn nhỏ).
pub const QUOTE_GAS_ESTIMATE_0P01: u128 = 158_722;
/// Số gas dùng cho các BẢNG DỰ TRỮ/backtest (§22, §61, §105) — số của bảng §61 (spec dòng 2016, pool 0,05%).
pub const RESERVE_SWAP_GAS_UNITS: u128 = 96_318;
/// Gas nội tại của MỌI tx (không phụ thuộc pool) — số quote KHÔNG bao gồm phần này.
pub const TX_INTRINSIC_GAS_UNITS: u128 = 21_000;
/// Overhead thêm của một tx swap thật (calldata + router + transfer) so với số quote — mức BẢO THỦ 45.000.
pub const TX_OVERHEAD_GAS_UNITS: u128 = 45_000;
/// `receipt.gasUsedForL1` đo được trên tx SwapRouter02 thật (trung vị của 6 tx).
pub const L1_GAS_UNITS_PER_SWAP: u128 = 552;

/// Chi phí gas L2 của một tx, quy ra USD.
pub fn gas_per_swap_usd(gas_units: u128, gas_price_wei: u128, eth_usd: f64) -> f64 {
    gas_cost_usd_raw(gas_units, gas_price_wei, eth_usd)
}

/// Phí L1 data fee (Arbitrum Nitro), quy ra USD: `gasUsedForL1 × L1 base fee`.
/// Đây là ETH THẬT phải trả THÊM cho mỗi tx, không phải khoản tượng trưng.
pub fn l1_fee_usd(l1_gas_units: u128, l1_base_fee_wei: u128, eth_usd: f64) -> f64 {
    gas_cost_usd_raw(l1_gas_units, l1_base_fee_wei, eth_usd)
}

/// Chi phí THẬT của một swap = L2 (quote + overhead) + L1 (khi biết L1 base fee).
///
/// `eth_usd` truyền riêng (không nằm trong struct) vì đây là đại lượng f64; giữ chữ ký gọn như bản TS.
pub fn swap_cost_usd(
    quote_gas_units: u128,
    gas_price_wei: u128,
    eth_usd: f64,
    tx_overhead_gas_units: Option<u128>,
    l1_base_fee_wei: Option<u128>,
    l1_gas_units: Option<u128>,
) -> f64 {
    let overhead = tx_overhead_gas_units.unwrap_or(TX_OVERHEAD_GAS_UNITS);
    let l2 = gas_per_swap_usd(quote_gas_units + overhead, gas_price_wei, eth_usd);
    match l1_base_fee_wei {
        None => l2,
        Some(base) => l2 + l1_fee_usd(l1_gas_units.unwrap_or(L1_GAS_UNITS_PER_SWAP), base, eth_usd),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ETH_USD: f64 = 2714.4;
    const GAS_PRICE: u128 = 20_000_000;

    #[test]
    fn chi_phi_swap_dung_mo_hinh_day_du_khong_chi_quote() {
        let quote_only = gas_per_swap_usd(QUOTE_GAS_ESTIMATE_0P05, GAS_PRICE, ETH_USD);
        let full = swap_cost_usd(
            QUOTE_GAS_ESTIMATE_0P05,
            GAS_PRICE,
            ETH_USD,
            None,
            None,
            None,
        );
        // Overhead 45.000 trên 94.169 gas ⇒ chi phí đầy đủ CAO HƠN ~48%.
        let ratio = full / quote_only;
        assert!(
            (1.45..1.52).contains(&ratio),
            "tỉ lệ overhead phải ~1,478 (45.000/94.169) — thực tế {ratio}"
        );
        // Con số tuyệt đối: 139.169 gas × 0,02 gwei = 2,78338e12 wei = 2,78338e-6 ETH × 2714,4 USD
        assert!(
            (full - 0.0075551).abs() < 1e-6,
            "chi phí swap đầy đủ ≈ $0,0075551 — thực tế {full}"
        );
    }

    #[test]
    fn phi_l1_duoc_dem_khi_biet_base_fee_va_lam_nguong_cao_hon() {
        let no_l1 = swap_cost_usd(
            QUOTE_GAS_ESTIMATE_0P05,
            GAS_PRICE,
            ETH_USD,
            None,
            None,
            None,
        );
        let with_l1 = swap_cost_usd(
            QUOTE_GAS_ESTIMATE_0P05,
            GAS_PRICE,
            ETH_USD,
            None,
            Some(1_000_000_000), // 1 gwei
            None,
        );
        assert!(with_l1 > no_l1, "có L1 base fee ⇒ chi phí PHẢI cao hơn");
        // 552 gas × 1 gwei = 5,52e11 wei = 5,52e-7 ETH × 2714,4 = $0,001498
        assert!(
            (with_l1 - no_l1 - 0.0014983).abs() < 1e-6,
            "chênh {}",
            with_l1 - no_l1
        );
        // Tắt overhead (Some(0)) ⇒ đúng bằng số quote (dùng cho test đối chiếu).
        let no_overhead = swap_cost_usd(
            QUOTE_GAS_ESTIMATE_0P05,
            GAS_PRICE,
            ETH_USD,
            Some(0),
            None,
            None,
        );
        assert_eq!(
            no_overhead,
            gas_per_swap_usd(QUOTE_GAS_ESTIMATE_0P05, GAS_PRICE, ETH_USD)
        );
    }

    #[test]
    fn hang_so_do_that_giu_nguyen_gia_tri() {
        assert_eq!(TX_INTRINSIC_GAS_UNITS, 21_000);
        assert_eq!(TX_OVERHEAD_GAS_UNITS, 45_000);
        assert_eq!(L1_GAS_UNITS_PER_SWAP, 552);
        assert_eq!(RESERVE_SWAP_GAS_UNITS, 96_318);
        assert_eq!(QUOTE_GAS_ESTIMATE_0P05, 94_169);
    }
}
