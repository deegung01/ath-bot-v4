//! Gas thật: `eth_estimateGas` + **phí L1 của Arbitrum**. Port phần ĐỌC của `argx/src/chain/gas.ts`
//! và `argx/src/dashboard/market.ts` (`readL1BaseFeeWei`).
//!
//! ## Bài học B7 — đừng bỏ sót phí L1
//! Arbitrum (Nitro) thu **phí L1 data fee** TRẢ THÊM bằng ETH: `phí L1 = gasUsedForL1 × L1 base fee`.
//! Đo được `gasUsedForL1` ≈ **552** gas/swap. Ở L1 base fee 0,0021 gwei phí này chỉ ~0,04% phí L2 — nhưng
//! nó tỉ lệ THUẬN với L1 base fee, nên ở mức L1 ~10 gwei (bình thường hơn) nó **xấp xỉ hoặc vượt** L2.
//! Coi nó bằng 0 là SAI; coi nó là hằng số cũng SAI ⇒ nó là tham số ĐỌC TỪ CHAIN.
//!
//! ## Hai đường tính chi phí — KHÔNG trộn
//! | đường | dùng khi | gồm |
//! |---|---|---|
//! | [`cost_from_estimate`] | đã đo `eth_estimateGas` cho CHÍNH tx đó | gas nội tại + calldata + router + transfer (EVM đã tính hết) **+ phí L1** |
//! | [`cost_from_quote`] | chỉ có `QuoterV2.gasEstimate` | số quote **+ `TX_OVERHEAD_GAS_UNITS` (45.000)** + phí L1 — vì số quote THIẾU gas nội tại/calldata/overhead |
//!
//! Cộng thêm 45.000 lên một số `eth_estimateGas` là ĐẾM HAI LẦN — không có hàm nào ở đây làm thế.

use alloy::primitives::{address, Address, U256};

use crate::chain::types::ChainReader;
use crate::gas::{self, L1_GAS_UNITS_PER_SWAP};

/// Precompile ArbGasInfo của Arbitrum Nitro (chỉ ĐỌC L1 base fee).
/// Hằng số của CHAIN, không phải của giao thức (Rule 5 cho phép khai hằng số chain ở đây).
pub const ARB_GAS_INFO_ADDRESS: Address = address!("0x000000000000000000000000000000000000006C");

/// `ArbGasInfo.getL1BaseFeeEstimate()` — selector đo THẬT ở `build/probe/probe_l1_fee2.mjs`.
pub const GET_L1_BASE_FEE_ESTIMATE_SELECTOR: [u8; 4] = [0xf5, 0xd6, 0xde, 0xd7];

/// Đọc `ArbGasInfo.getL1BaseFeeEstimate()`. `None` = KHÔNG đọc được ⇒ **KHÔNG đoán** (bản TS trả `null`).
pub fn read_l1_base_fee_wei(reader: &dyn ChainReader) -> Option<U256> {
    let raw = reader
        .call(ARB_GAS_INFO_ADDRESS, &GET_L1_BASE_FEE_ESTIMATE_SELECTOR)
        .ok()?;
    if raw.len() < 32 {
        return None;
    }
    let mut word = [0u8; 32];
    word.copy_from_slice(&raw[..32]);
    Some(U256::from_be_bytes(word))
}

/// Chi phí một swap đã CHIA hai tầng — để soát được "đã cộng phí L1 chưa".
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GasCostBreakdown {
    pub l2_usd: f64,
    pub l1_usd: f64,
    pub total_usd: f64,
    /// `None` ⇔ CHƯA biết L1 base fee ⇒ `total_usd` là **CẬN DƯỚI** (phải nói ra, không im lặng).
    pub l1_base_fee_wei: Option<U256>,
    pub l1_gas_units: u128,
    pub source: GasCostSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GasCostSource {
    /// Từ `eth_estimateGas` cho chính tx (đầy đủ, không cộng overhead).
    EstimatedGas,
    /// Từ `QuoterV2.gasEstimate` (THIẾU gas nội tại/calldata/overhead ⇒ phải cộng 45.000).
    QuotePlusOverhead,
}

impl GasCostBreakdown {
    /// Có phải là CẬN DƯỚI vì thiếu L1 base fee không (dùng cho cảnh báo/detail log).
    pub fn is_lower_bound(&self) -> bool {
        self.l1_base_fee_wei.is_none()
    }
}

/// Chi phí từ số `eth_estimateGas` ĐO THẬT. Không cộng overhead (EVM đã tính phần đó cho chính tx này).
pub fn cost_from_estimate(
    gas_units: u64,
    gas_price_wei: U256,
    eth_usd: f64,
    l1_base_fee_wei: Option<U256>,
    l1_gas_units: u128,
) -> GasCostBreakdown {
    let l2 = gas::gas_per_swap_usd(u128::from(gas_units), u256_to_u128(gas_price_wei), eth_usd);
    let l1 = l1_base_fee_wei
        .map(|b| gas::l1_fee_usd(l1_gas_units, u256_to_u128(b), eth_usd))
        .unwrap_or(0.0);
    GasCostBreakdown {
        l2_usd: l2,
        l1_usd: l1,
        total_usd: l2 + l1,
        l1_base_fee_wei,
        l1_gas_units,
        source: GasCostSource::EstimatedGas,
    }
}

/// Chi phí khi CHỈ có số quote của QuoterV2 — dùng [`gas::swap_cost_usd`] (nơi ĐÃ cộng overhead + L1).
/// Đây là đường mà §61 (ngưỡng kinh tế) đang dùng; giữ nguyên một bản duy nhất của phép tính.
pub fn cost_from_quote(
    quote_gas_units: u128,
    gas_price_wei: U256,
    eth_usd: f64,
    l1_base_fee_wei: Option<U256>,
    l1_gas_units: u128,
) -> GasCostBreakdown {
    let total = gas::swap_cost_usd(
        quote_gas_units,
        u256_to_u128(gas_price_wei),
        eth_usd,
        None,
        l1_base_fee_wei.map(u256_to_u128),
        Some(l1_gas_units),
    );
    let l2_only = gas::swap_cost_usd(
        quote_gas_units,
        u256_to_u128(gas_price_wei),
        eth_usd,
        None,
        None,
        None,
    );
    let l1 = l1_base_fee_wei
        .map(|b| gas::l1_fee_usd(l1_gas_units, u256_to_u128(b), eth_usd))
        .unwrap_or(0.0);
    GasCostBreakdown {
        l2_usd: l2_only,
        l1_usd: l1,
        total_usd: total,
        l1_base_fee_wei,
        l1_gas_units,
        source: GasCostSource::QuotePlusOverhead,
    }
}

/// Đo gas cho một tx CỤ THỂ bằng `eth_estimateGas` (§128 b.15), rồi quy ra USD kèm phí L1.
///
/// ⚠️ `eth_estimateGas` của một swap KHÔNG có allowance sẽ revert ⇒ phải gọi sau khi approve, hoặc
/// chấp nhận lỗi và dùng [`cost_from_quote`] (bài học của `TX_OVERHEAD_GAS_UNITS`).
pub fn measure_gas_cost(
    reader: &dyn ChainReader,
    from: Address,
    to: Address,
    data: &[u8],
    value: U256,
    gas_price_wei: U256,
    eth_usd: f64,
) -> Result<GasCostBreakdown, String> {
    let gas_units = reader.estimate_gas(Some(from), to, data, value)?;
    let l1 = read_l1_base_fee_wei(reader);
    Ok(cost_from_estimate(
        gas_units,
        gas_price_wei,
        eth_usd,
        l1,
        L1_GAS_UNITS_PER_SWAP,
    ))
}

fn u256_to_u128(v: U256) -> u128 {
    if v.bit_len() > 128 {
        u128::MAX
    } else {
        v.to::<u128>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::mock::mock_reader;

    const GAS_PRICE: u64 = 20_000_000; // 0,02 gwei
    const ETH_USD: f64 = 2714.4;

    fn word(v: U256) -> Vec<u8> {
        v.to_be_bytes::<32>().to_vec()
    }

    #[test]
    fn doc_duoc_l1_base_fee_tu_precompile_arbgasinfo() {
        let one_gwei = U256::from(1_000_000_000u64);
        let r = mock_reader().with_call(ARB_GAS_INFO_ADDRESS, word(one_gwei));
        assert_eq!(read_l1_base_fee_wei(&r), Some(one_gwei));
        assert_eq!(
            r.call_count(ARB_GAS_INFO_ADDRESS),
            1,
            "phải hỏi đúng precompile ArbGasInfo"
        );
        assert_eq!(
            r.call_data(ARB_GAS_INFO_ADDRESS, 0).unwrap(),
            GET_L1_BASE_FEE_ESTIMATE_SELECTOR.to_vec()
        );
    }

    #[test]
    fn khong_doc_duoc_l1_base_fee_thi_none_khong_doan() {
        // `0x` và `0x` quá ngắn ⇒ None (KHÔNG mặc định 0 — 0 là một con số SAI, không phải "không biết").
        let r = mock_reader().with_call(ARB_GAS_INFO_ADDRESS, Vec::new());
        assert_eq!(read_l1_base_fee_wei(&r), None);
        let r2 = mock_reader().with_call(ARB_GAS_INFO_ADDRESS, vec![0u8; 16]);
        assert_eq!(read_l1_base_fee_wei(&r2), None);
    }

    /// RĂNG B7: bỏ phí L1 ⇒ chi phí THẤP HƠN ⇒ ngưỡng §61 lạc quan. Test khoá phép cộng đó.
    #[test]
    fn phai_cong_phi_l1_va_o_l1_cao_thi_no_khong_con_nho() {
        let gas_units = 139_169u64; // quote 94.169 + overhead 45.000
        let no_l1 = cost_from_estimate(gas_units, U256::from(GAS_PRICE), ETH_USD, None, 552);
        assert!(no_l1.is_lower_bound());
        assert_eq!(no_l1.l1_usd, 0.0);

        let ten_gwei = U256::from(10_000_000_000u64);
        let with_l1 = cost_from_estimate(
            gas_units,
            U256::from(GAS_PRICE),
            ETH_USD,
            Some(ten_gwei),
            552,
        );
        assert!(with_l1.total_usd > no_l1.total_usd);
        assert!(!with_l1.is_lower_bound());
        // 552 gas × 10 gwei = 5,52e12 wei = 5,52e-6 ETH × 2714,4 = $0,014983…
        assert!(
            (with_l1.l1_usd - 0.0149835).abs() < 1e-6,
            "phí L1 ~ $0,0149835 — thực tế {}",
            with_l1.l1_usd
        );
        // Ở L1 10 gwei, phí L1 đã ≈ 2× phí L2 của 139.169 gas @ 0,02 gwei ($0,00756) ⇒ KHÔNG thể coi là 0.
        assert!(
            with_l1.l1_usd > with_l1.l2_usd,
            "ở L1 10 gwei phí L1 phải VƯỢT L2 ({} vs {})",
            with_l1.l1_usd,
            with_l1.l2_usd
        );
    }

    #[test]
    fn duong_estimate_khong_cong_them_overhead_45k() {
        // Hai đường phải cho CÙNG số khi quote = estimate − overhead (chứng minh không đếm hai lần).
        let estimate = 139_169u64;
        let a = cost_from_estimate(estimate, U256::from(GAS_PRICE), ETH_USD, None, 552);
        let b = cost_from_quote(94_169, U256::from(GAS_PRICE), ETH_USD, None, 552);
        assert!(
            (a.l2_usd - b.l2_usd).abs() < 1e-12,
            "estimate({}) phải bằng quote+45.000({})",
            a.l2_usd,
            b.l2_usd
        );
        assert_eq!(a.source, GasCostSource::EstimatedGas);
        assert_eq!(b.source, GasCostSource::QuotePlusOverhead);
    }

    #[test]
    fn do_gas_that_bang_estimate_gas_va_kem_phi_l1() {
        let to = alloy::primitives::address!("0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45");
        let from = alloy::primitives::address!("0xf05749136b604669fA9d83125AD4f69c8d17d21A");
        let data = vec![0x04, 0xe4, 0x5a, 0xaf];
        let one_gwei = U256::from(1_000_000_000u64);
        let r = mock_reader()
            .with_estimate_gas(to, data.clone(), 127_250)
            .with_call(ARB_GAS_INFO_ADDRESS, word(one_gwei));
        let c = measure_gas_cost(
            &r,
            from,
            to,
            &data,
            U256::ZERO,
            U256::from(GAS_PRICE),
            ETH_USD,
        )
        .unwrap();
        assert_eq!(c.l1_base_fee_wei, Some(one_gwei));
        assert!(c.l1_usd > 0.0);
        // 127.250 gas × 0,02 gwei = 2,545e12 wei = 2,545e-6 ETH × 2714,4 = $0,006908
        assert!((c.l2_usd - 0.006_908_3).abs() < 1e-5, "{}", c.l2_usd);
    }

    #[test]
    fn estimate_gas_loi_thi_tra_loi_khong_bia_so() {
        let to = alloy::primitives::address!("0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45");
        let r = mock_reader(); // chưa lập trình estimate_gas
        let e = measure_gas_cost(&r, to, to, &[], U256::ZERO, U256::from(GAS_PRICE), ETH_USD)
            .unwrap_err();
        assert!(e.contains("estimate_gas"), "{e}");
    }
}
