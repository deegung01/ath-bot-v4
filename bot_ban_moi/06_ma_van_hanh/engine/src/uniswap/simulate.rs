//! Phân loại revert + mô phỏng cục bộ. Port `argx/src/uniswap/simulate.ts`.
//!
//! Mô phỏng §73-75/§128 b.17: dùng `eth_call` với `from` TƯỜNG MINH (không cần chữ ký), **không** gửi
//! gì lên chain. Revert KHÔNG phải lỗi RPC — nó là DỮ LIỆU để phân loại (§108: mọi từ chối có mã).

use crate::chain::types::{Address, ChainReader, SimResult, StateOverride};
use crate::uniswap::abis::SELECTOR_EXACT_INPUT_SINGLE;
use crate::uniswap::encode::TxRequest;
use alloy::primitives::U256;

/// Kết quả mô phỏng đã PHÂN LOẠI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SimOutcome {
    Success { data: Vec<u8> },
    Revert { reason_code: String, raw: String },
}

/// Phân loại lý do revert thành mã đọc được. Các chuỗi này là những gì router/pool THỰC SỰ ném ra —
/// giữ NGUYÊN VĂN để đối chiếu với bản TS (thứ tự kiểm cũng giữ nguyên: `stf` trước `too little`…).
pub fn classify_revert(message: &str) -> String {
    let m = message.to_lowercase();
    if m.contains("stf") {
        return "INSUFFICIENT_ALLOWANCE_OR_BALANCE".to_string(); // Safe Transfer From failed
    }
    if m.contains("too little received") {
        return "SLIPPAGE_TOO_TIGHT".to_string();
    }
    if m.contains("spl") {
        return "SQUARE_ROOT_PRICE_LIMIT_REACHED".to_string();
    }
    if m.contains("transaction reverted") {
        return "EXECUTION_REVERTED".to_string();
    }
    if m.contains("exceeds max") || m.contains("gas required") {
        return "GAS_LIMIT".to_string();
    }
    if m.contains("nonce") {
        return "NONCE_ERROR".to_string();
    }
    if m.contains("insufficient funds") {
        return "INSUFFICIENT_NATIVE_FOR_GAS".to_string();
    }
    "UNKNOWN_REVERT".to_string()
}

/// Mô phỏng một giao dịch hoàn toàn CỤC BỘ. Trả về kết quả đã phân loại.
pub fn simulate_tx(
    reader: &dyn ChainReader,
    tx: &TxRequest,
    from: Address,
    state_override: &[StateOverride],
) -> Result<SimOutcome, String> {
    let res = reader.simulate(from, tx.to, &tx.data, state_override)?;
    Ok(sim_outcome(&res))
}

/// Phân loại một [`SimResult`] đã có (tách ra để test được không cần reader).
pub fn sim_outcome(res: &SimResult) -> SimOutcome {
    if res.ok {
        return SimOutcome::Success {
            data: res.data.clone(),
        };
    }
    let raw = res
        .raw_error
        .clone()
        .or_else(|| res.revert_reason.clone())
        .unwrap_or_else(|| "không rõ".to_string());
    SimOutcome::Revert {
        reason_code: classify_revert(&raw),
        raw,
    }
}

/// Bất biến CỨNG trước khi mô phỏng/ký: `value == 0` và ĐÚNG selector (§72, E4).
///
/// Trả `Err` (không panic) vì đây là ranh giới giữa dữ liệu tới từ ngoài và đường ra tiền.
pub fn assert_simulatable_swap(tx: &TxRequest) -> Result<(), String> {
    if tx.value != U256::ZERO {
        return Err(format!("§72: value phải == 0, đang là {}", tx.value));
    }
    if tx.data.get(..4) != Some(&SELECTOR_EXACT_INPUT_SINGLE[..]) {
        return Err(format!(
            "E4: chỉ cho phép selector exactInputSingle, đang là {}",
            hex0x(tx.data.get(..4).unwrap_or(&[]))
        ));
    }
    Ok(())
}

fn hex0x(b: &[u8]) -> String {
    let mut s = String::from("0x");
    for x in b {
        s.push_str(&format!("{x:02x}"));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::mock::mock_reader;
    use crate::uniswap::encode::{encode_swap, SwapParams};
    use alloy::primitives::address;

    const USDT0: Address = address!("0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9");
    const WETH: Address = address!("0x82aF49447D8a07e3bd95BD0d56f35241523fBab1");
    const WALLET: Address = address!("0xf05749136b604669fA9d83125AD4f69c8d17d21A");
    const ROUTER: Address = address!("0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45");

    fn swap_tx() -> TxRequest {
        encode_swap(
            ROUTER,
            &SwapParams {
                token_in: USDT0,
                token_out: WETH,
                fee: 500,
                recipient: WALLET,
                amount_in: U256::from(3_700_000u64),
                amount_out_minimum: U256::from(1u64),
                sqrt_price_limit_x96: None,
            },
        )
        .unwrap()
    }

    /// Port `simulate.test.ts:6-19` — 4 ca phân loại.
    #[test]
    fn phan_loai_revert_theo_chuoi_that_cua_router() {
        assert_eq!(
            classify_revert("Execution reverted with reason: STF."),
            "INSUFFICIENT_ALLOWANCE_OR_BALANCE"
        );
        assert_eq!(
            classify_revert("reverted: Too little received"),
            "SLIPPAGE_TOO_TIGHT"
        );
        assert_eq!(classify_revert("SPL"), "SQUARE_ROOT_PRICE_LIMIT_REACHED");
        assert_eq!(classify_revert("something else entirely"), "UNKNOWN_REVERT");
    }

    #[test]
    fn phan_loai_them_cac_ma_con_lai() {
        assert_eq!(classify_revert("nonce too low"), "NONCE_ERROR");
        assert_eq!(
            classify_revert("insufficient funds for gas * price + value"),
            "INSUFFICIENT_NATIVE_FOR_GAS"
        );
        assert_eq!(classify_revert("gas required exceeds max"), "GAS_LIMIT");
    }

    /// Port `simulate.test.ts:21-32`.
    #[test]
    fn bat_bien_truoc_khi_mo_phong_va_ky() {
        assert!(assert_simulatable_swap(&swap_tx()).is_ok());
        let bad = TxRequest {
            value: U256::from(1u64),
            ..swap_tx()
        };
        let e = assert_simulatable_swap(&bad).unwrap_err();
        assert!(e.contains("value"), "{e}");
        let bad2 = TxRequest {
            data: vec![0xde, 0xad, 0xbe, 0xef],
            ..swap_tx()
        };
        let e2 = assert_simulatable_swap(&bad2).unwrap_err();
        assert!(e2.contains("exactInputSingle"), "{e2}");
    }

    /// Port `simulate.test.ts:34-53`.
    #[test]
    fn mo_phong_thanh_cong_va_revert_stf() {
        let r = mock_reader().with_simulate_default(SimResult::success(vec![0x01]));
        assert!(matches!(
            simulate_tx(&r, &swap_tx(), WALLET, &[]).unwrap(),
            SimOutcome::Success { .. }
        ));

        let r = mock_reader()
            .with_simulate_default(SimResult::revert("Execution reverted with reason: STF."));
        match simulate_tx(&r, &swap_tx(), WALLET, &[]).unwrap() {
            SimOutcome::Revert { reason_code, raw } => {
                assert_eq!(reason_code, "INSUFFICIENT_ALLOWANCE_OR_BALANCE");
                assert!(raw.contains("STF"));
            }
            other => panic!("phải là REVERT, được {other:?}"),
        }
    }
}
