//! Dựng / giải mã calldata của SwapRouter02 — port `argx/src/uniswap/encode.ts`.
//!
//! ## §E4 — vì sao file này là chỗ dễ mất tiền nhất
//! Route A dựng calldata **cục bộ** (không qua API Uniswap), nên §E4 nâng Rule 6 lên mức CHẶT HƠN:
//!   1. byte mã hoá phải khớp một **fixture vàng** trong bộ test (byte-identical) — xem test
//!      `calldata_khop_fixture_vang_byte_identical`;
//!   2. **trước khi ký**, calldata phải được GIẢI MÃ và kiểm lại với ý định ([`verify_encoded_swap`]);
//!   3. chỉ MỘT selector (`exactInputSingle = 0x04e45aaf`), KHÔNG danh sách lệnh động, `value == 0` (§72).
//!
//! Đường mã hoá ([`encode_swap`]) và đường giải mã ([`decode_swap`]) là HAI chiều của `sol!` của Alloy,
//! và phép kiểm so từng TRƯỜNG chứ không so lại byte (byte đã có fixture khoá) ⇒ bắt được cả việc ghi
//! đúng byte nhưng sai ô (ví dụ đổi chỗ `tokenIn`/`tokenOut` vẫn đủ 228 byte).

use alloy::primitives::{Address, Uint, U256};
use alloy::sol_types::SolCall;

use crate::uniswap::abis::{
    self, approveCall, exactInputSingleCall, ExactInputSingleParams, SELECTOR_EXACT_INPUT_SINGLE,
};

/// Yêu cầu giao dịch đã dựng (chưa ký). `value` là `U256` chứ không `u128`: §72 bắt buộc `value == 0`
/// nhưng kiểu phải đủ rộng để biểu diễn được giá trị SAI nếu nó xuất hiện (rồi bị từ chối ở phép kiểm).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TxRequest {
    pub to: Address,
    pub data: Vec<u8>,
    pub value: U256,
}

/// Tham số của `exactInputSingle`. Port `SwapParams` của bản TS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwapParams {
    pub token_in: Address,
    pub token_out: Address,
    pub fee: u32,
    pub recipient: Address,
    pub amount_in: U256,
    pub amount_out_minimum: U256,
    /// `None` ⇔ 0 (bản TS để `undefined` rồi `?? 0n`). E1 KHÔNG bao giờ dùng giới hạn giá.
    pub sqrt_price_limit_x96: Option<U256>,
}

/// `amountOutMinimum = amountOut × (1 − slippage)`, làm tròn XUỐNG, số nguyên (§47, §65).
///
/// `slippage_bps` là `i64` (không phải `u16`) vì bản TS kiểm cả `Number.isInteger` và `bips < 0`;
/// truyền kiểu không âm được sẽ làm phép kiểm "âm" trở thành mã chết — mà đó lại là một trong các
/// nhánh phải từ chối.
pub fn compute_amount_out_minimum(amount_out: U256, slippage_bps: i64) -> Result<U256, String> {
    if !(0..=9999).contains(&slippage_bps) {
        return Err(format!("slippageBps không hợp lệ: {slippage_bps}"));
    }
    let keep = U256::from(10_000u64 - slippage_bps as u64);
    Ok(amount_out
        .checked_mul(keep)
        .ok_or_else(|| "amountOut × (10000−bips) tràn uint256".to_string())?
        / U256::from(10_000u64))
}

/// Hard guard rejecting zero `amount_out_minimum` before building/signing any Arbitrum swap.
pub fn require_nonzero_amount_out_minimum(amount_out_minimum: U256) -> Result<(), String> {
    if amount_out_minimum == U256::ZERO {
        return Err("ZERO_AMOUNT_OUT_MIN: amountOutMinimum == 0 bi cam (khong bao ve truot gia)".to_string());
    }
    Ok(())
}

/// `approve(spender, cap)` — gửi tới **chính token**, `value = 0` (E3: approve TRỰC TIẾP cho router,
/// KHÔNG Permit2).
///
/// Vì sao không trả `Result` như bản TS: bản TS ném khi `cap < 0n`, nhưng `U256` **không biểu diễn được**
/// số âm ⇒ nhánh đó là mã chết ở Rust (không phải bỏ sót — kiểu đã loại trừ). Hai phép kiểm còn lại
/// (selector, định dạng địa chỉ) do `sol!` + kiểu `Address` lo ở thời điểm biên dịch.
pub fn encode_approve(token: Address, spender: Address, cap: U256) -> TxRequest {
    let data = approveCall {
        spender,
        amount: cap,
    }
    .abi_encode();
    debug_assert_eq!(data.get(..4), Some(&abis::SELECTOR_APPROVE[..]));
    TxRequest {
        to: token,
        data,
        value: U256::ZERO,
    }
}

/// `exactInputSingle` cho SwapRouter02 — MỘT hop, MỘT selector (E4).
///
/// Trả `Err` khi tham số không biểu diễn được bằng ABI (`fee` ngoài `uint24`, giới hạn giá ngoài
/// `uint160`). viem của bản TS cũng ném trong hai trường hợp đó ⇒ `Result` tương đương ngữ nghĩa,
/// và KHÔNG có đường nào mã hoá ra calldata sai một cách im lặng.
pub fn encode_swap(router: Address, p: &SwapParams) -> Result<TxRequest, String> {
    let params = ExactInputSingleParams {
        tokenIn: p.token_in,
        tokenOut: p.token_out,
        fee: u24(p.fee)?,
        recipient: p.recipient,
        amountIn: p.amount_in,
        amountOutMinimum: p.amount_out_minimum,
        sqrtPriceLimitX96: u160(p.sqrt_price_limit_x96.unwrap_or(U256::ZERO))?,
    };
    let data = exactInputSingleCall { params }.abi_encode();
    if data.get(..4) != Some(&SELECTOR_EXACT_INPUT_SINGLE[..]) {
        return Err(format!(
            "selector exactInputSingle sai: {}",
            hex0x(data.get(..4).unwrap_or(&[]))
        ));
    }
    Ok(TxRequest {
        to: router,
        data,
        value: U256::ZERO,
    })
}

/// Giải mã calldata trở lại thành tham số (bước kiểm TRƯỚC KHI KÝ, E4). Đường ĐỘC LẬP với [`encode_swap`].
///
/// ⚠️ `sol!` kiểm cả SELECTOR khi giải mã ⇒ calldata bị đổi một byte ở selector cũng bị từ chối ở đây,
/// không chỉ ở phép so `starts_with` bên dưới.
pub fn decode_swap(data: &[u8]) -> Result<SwapParams, String> {
    let call =
        exactInputSingleCall::abi_decode(data).map_err(|e| format!("giải mã calldata lỗi: {e}"))?;
    let p = call.params;
    Ok(SwapParams {
        token_in: p.tokenIn,
        token_out: p.tokenOut,
        fee: p.fee.to::<u64>() as u32,
        recipient: p.recipient,
        amount_in: p.amountIn,
        amount_out_minimum: p.amountOutMinimum,
        sqrt_price_limit_x96: Some(U256::from(p.sqrtPriceLimitX96)),
    })
}

/// Điều mong đợi để đối chiếu calldata (địa chỉ ví, router allowlist, tham số ý định).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwapExpectation {
    pub router: Address,
    pub wallet: Address,
    pub token_in: Address,
    pub token_out: Address,
    pub fee: u32,
    pub amount_in: U256,
    pub amount_out_minimum: U256,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyResult {
    pub ok: bool,
    pub problems: Vec<String>,
}

/// Độ dài calldata hợp lệ: 4 byte selector + 7 word (KHÔNG có `deadline`).
pub const EXPECTED_SWAP_CALLDATA_LEN: usize = 4 + 32 * 7;

/// Kiểm tra TRƯỚC KHI KÝ (§E4). Bất kỳ sai lệch nào ⇒ **KHÔNG ký**. Port `verifyEncodedSwap`.
pub fn verify_encoded_swap(tx: &TxRequest, expected: &SwapExpectation) -> VerifyResult {
    let mut problems: Vec<String> = Vec::new();
    if tx.to != expected.router {
        problems.push(format!(
            "đích {} khác router trong allowlist {}",
            tx.to, expected.router
        ));
    }
    if tx.value != U256::ZERO {
        problems.push(format!(
            "value = {} nhưng §72 bắt buộc value == 0",
            tx.value
        ));
    }
    if tx.data.get(..4) != Some(&SELECTOR_EXACT_INPUT_SINGLE[..]) {
        problems.push(format!(
            "selector {} không phải exactInputSingle",
            hex0x(tx.data.get(..4).unwrap_or(&[]))
        ));
    }
    if tx.data.len() < EXPECTED_SWAP_CALLDATA_LEN {
        problems.push(format!("calldata quá ngắn ({} bytes)", tx.data.len()));
    }
    let p = match decode_swap(&tx.data) {
        Ok(p) => p,
        Err(e) => {
            problems.push(e);
            return VerifyResult {
                ok: false,
                problems,
            };
        }
    };
    if p.token_in != expected.token_in {
        problems.push(format!("tokenIn {} != {}", p.token_in, expected.token_in));
    }
    if p.token_out != expected.token_out {
        problems.push(format!(
            "tokenOut {} != {}",
            p.token_out, expected.token_out
        ));
    }
    if p.fee != expected.fee {
        problems.push(format!("fee {} != {}", p.fee, expected.fee));
    }
    if p.recipient != expected.wallet {
        problems.push(format!(
            "recipient {} != ví {}",
            p.recipient, expected.wallet
        ));
    }
    if p.amount_in != expected.amount_in {
        problems.push(format!(
            "amountIn {} != {}",
            p.amount_in, expected.amount_in
        ));
    }
    if p.amount_out_minimum != expected.amount_out_minimum {
        problems.push(format!(
            "amountOutMinimum {} != {}",
            p.amount_out_minimum, expected.amount_out_minimum
        ));
    }
    if p.sqrt_price_limit_x96.is_some_and(|v| v != U256::ZERO) {
        problems.push(format!(
            "sqrtPriceLimitX96 phải là 0, đang là {}",
            p.sqrt_price_limit_x96.unwrap_or(U256::ZERO)
        ));
    }
    VerifyResult {
        ok: problems.is_empty(),
        problems,
    }
}

/// `uint24` (fee tier). Ngoài khoảng ⇒ `Err`, không cắt bớt im lặng.
pub fn u24(fee: u32) -> Result<Uint<24, 1>, String> {
    if fee > 0x00ff_ffff {
        return Err(format!("fee {fee} không biểu diễn được bằng uint24"));
    }
    Ok(Uint::<24, 1>::from_limbs([u64::from(fee)]))
}

/// `uint160` (giới hạn giá). Ngoài khoảng ⇒ `Err`, không cắt bớt im lặng.
pub fn u160(value: U256) -> Result<Uint<160, 3>, String> {
    if value.bit_len() > 160 {
        return Err(format!(
            "sqrtPriceLimitX96 {value} vượt uint160 — từ chối, không cắt bớt"
        ));
    }
    let l = value.as_limbs();
    Ok(Uint::<160, 3>::from_limbs([l[0], l[1], l[2]]))
}

/// `0x…` thường (chỉ dùng cho thông báo lỗi).
fn hex0x(bytes: &[u8]) -> String {
    let mut s = String::from("0x");
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloy::primitives::address;
    use std::str::FromStr;

    const USDT0: Address = address!("0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9");
    const WETH: Address = address!("0x82aF49447D8a07e3bd95BD0d56f35241523fBab1");
    const WALLET: Address = address!("0xf05749136b604669fA9d83125AD4f69c8d17d21A");
    const ROUTER: Address = address!("0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45");

    /// Số ĐO THẬT ngày 2026-10-07 (khớp `argx/tests/encode.test.ts:10-12`).
    const AMOUNT_IN: u64 = 3_700_000;
    const QUOTED_OUT: u128 = 1_442_728_696_004_279;
    const SLIP: i64 = 50;

    const GOLDEN: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../argx/tests/fixtures/swap-golden.json"
    );

    fn golden() -> Option<serde_json::Value> {
        let text = std::fs::read_to_string(GOLDEN).ok()?;
        Some(serde_json::from_str(&text).expect("fixture vàng là JSON hợp lệ"))
    }

    fn params() -> SwapParams {
        SwapParams {
            token_in: USDT0,
            token_out: WETH,
            fee: 500,
            recipient: WALLET,
            amount_in: U256::from(AMOUNT_IN),
            amount_out_minimum: compute_amount_out_minimum(U256::from(QUOTED_OUT), SLIP).unwrap(),
            sqrt_price_limit_x96: None,
        }
    }

    fn expected(p: &SwapParams) -> SwapExpectation {
        SwapExpectation {
            router: ROUTER,
            wallet: WALLET,
            token_in: p.token_in,
            token_out: p.token_out,
            fee: p.fee,
            amount_in: p.amount_in,
            amount_out_minimum: p.amount_out_minimum,
        }
    }

    fn hex_bytes(s: &str) -> Vec<u8> {
        let s = s.trim_start_matches("0x");
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap())
            .collect()
    }

    // ─────────────────────────── §E4 · FIXTURE VÀNG ───────────────────────────

    /// RĂNG CHÍNH của P9-3: calldata do Alloy dựng phải **byte-identical** với fixture vàng đã khoá
    /// (sinh bởi viem/TS và đã được review). Sai 1 byte ⇒ ĐỎ.
    #[test]
    fn calldata_khop_fixture_vang_byte_identical() {
        let Some(g) = golden() else {
            eprintln!("skip: {GOLDEN} không tồn tại");
            return;
        };
        let p = params();
        let tx = encode_swap(ROUTER, &p).unwrap();

        let want_data = g["swap"]["data"].as_str().unwrap();
        let got_data = hex0x(&tx.data);
        assert_eq!(
            got_data, want_data,
            "swap calldata phải byte-identical với fixture vàng"
        );
        // Khẳng định thêm ở mức BYTE (không chỉ chuỗi hex) + đúng con số 228 byte của card.
        assert_eq!(tx.data, hex_bytes(want_data));
        assert_eq!(tx.data.len(), 228, "4 selector + 7 word = 228 byte");
        assert_eq!(tx.to, ROUTER);
        assert_eq!(tx.value, U256::ZERO);

        let approve = encode_approve(USDT0, ROUTER, U256::from(4_000_000u64));
        assert_eq!(hex0x(&approve.data), g["approve"]["data"].as_str().unwrap());
        assert_eq!(approve.to, USDT0, "approve gửi tới CHÍNH token (E3)");
        assert_eq!(approve.value, U256::ZERO);
    }

    /// Fixture vàng cũng khoá META (`fee`/`slippageBps`/`amountIn`/`quotedAmountOut`) — phải khớp số
    /// đang dùng, nếu không thì "khớp fixture" chỉ là khớp byte của một bộ số khác.
    #[test]
    fn so_trong_fixture_vang_khop_tham_so_dang_dung() {
        let Some(g) = golden() else {
            eprintln!("skip: {GOLDEN} không tồn tại");
            return;
        };
        assert_eq!(g["meta"]["fee"].as_u64().unwrap() as u32, params().fee);
        assert_eq!(g["meta"]["slippageBps"].as_i64().unwrap(), SLIP);
        assert_eq!(
            g["meta"]["amountIn"].as_str().unwrap(),
            AMOUNT_IN.to_string()
        );
        assert_eq!(
            g["meta"]["quotedAmountOut"].as_str().unwrap(),
            QUOTED_OUT.to_string()
        );
        assert_eq!(
            params().amount_out_minimum,
            U256::from(1_435_515_052_524_257u64),
            "amountOutMinimum = floor(quotedOut × 9950/10000) = 0x51997e4c682e1 (word 5 của fixture vàng)"
        );
    }

    /// Bytes THẬT của fixture vàng — khoá bằng sha256. Sửa 1 byte trong fixture ⇒ test này ĐỎ.
    const FIXTURE_SHA256: &str = "2a8eb283412dfd0d02eb6b23463be24330f51ab66e70076f540daa49674c81ce";
    /// Kích thước (byte) của fixture — cùng lý do, và để thông báo lỗi nói ngay điều gì đã đổi.
    const FIXTURE_BYTES: usize = 939;

    /// RĂNG CHỐNG SỬA-FIXTURE: fixture vàng nằm NGOÀI crate (`../argx/tests/fixtures/`) nên nếu chỉ so
    /// byte với nó thì người ta sửa gold là test xanh IM LẶNG — đúng lớp lỗi đã xảy ra với một hằng số
    /// chép tay ở lượt làm dở trước. Ghim sha256 ⇒ mọi thay đổi của fixture bị bắt TẠI ĐÂY trước.
    #[test]
    fn fixture_vang_bi_sua_thi_do_ngay() {
        use sha2::{Digest, Sha256};
        let Ok(bytes) = std::fs::read(GOLDEN) else {
            eprintln!("skip: {GOLDEN} không tồn tại");
            return;
        };
        let mut h = Sha256::new();
        h.update(&bytes);
        let got = h
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        assert_eq!(
            got, FIXTURE_SHA256,
            "FIXTURE VÀNG ĐÃ ĐỔI (sha256 {got}). Fixture là ORACLE byte-identical của §E4 — sửa nó là sửa \
             nguồn sự thật: phải qua review + cập nhật hằng số này trong cùng một thay đổi có chủ ý."
        );
        assert_eq!(
            bytes.len(),
            FIXTURE_BYTES,
            "kích thước fixture vàng đã đổi: {} (ghim {FIXTURE_BYTES})",
            bytes.len()
        );
        // Cơ chế phát hiện hoạt động thật: đổi 1 bit ⇒ sha256 KHÁC (không phải hằng số trang trí).
        let mut tampered = bytes.clone();
        tampered[0] ^= 0x01;
        let mut h2 = Sha256::new();
        h2.update(&tampered);
        let got2 = h2
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        assert_ne!(got2, FIXTURE_SHA256, "phép ghim phải nhạy với 1 bit đổi");
    }

    // ─────────────────────────── TỪ CHỐI KHI LỆCH 1 BYTE ───────────────────────────

    /// Đột biến đúng 1 byte ở ô `amountOutMinimum` (word 5) ⇒ phải TỪ CHỐI.
    #[test]
    fn lech_1_byte_o_amount_out_minimum_thi_tu_choi() {
        let p = params();
        let tx = encode_swap(ROUTER, &p).unwrap();
        let mut bad = tx.clone();
        // Ô `amountOutMinimum` là word thứ 5 ⇒ byte cuối của nó ở offset 4 + 6*32 − 1.
        let idx = 4 + 6 * 32 - 1;
        bad.data[idx] ^= 0x01;
        assert_ne!(bad.data, tx.data, "đã sửa thật 1 byte");
        let v = verify_encoded_swap(&bad, &expected(&p));
        assert!(
            !v.ok,
            "sửa 1 byte amountOutMinimum mà vẫn cho ký ⇒ MẤT TIỀN"
        );
        assert!(
            v.problems.iter().any(|s| s.contains("amountOutMinimum")),
            "phải nêu đúng trường lệch: {:?}",
            v.problems
        );
    }

    /// Đổi 1 byte trong ô `fee` (500 → 501) ⇒ từ chối.
    #[test]
    fn lech_1_byte_o_fee_thi_tu_choi() {
        let p = params();
        let mut bad = encode_swap(ROUTER, &p).unwrap();
        bad.data[4 + 2 * 32 + 31] ^= 0x01;
        let v = verify_encoded_swap(&bad, &expected(&p));
        assert!(!v.ok);
        assert!(v.problems.iter().any(|s| s.contains("fee")));
    }

    /// Đổi 1 byte ở SELECTOR ⇒ từ chối (cả ở phép so `starts_with` LẪN ở `sol!` khi giải mã).
    #[test]
    fn lech_1_byte_o_selector_thi_tu_choi_ngay() {
        let p = params();
        let mut bad = encode_swap(ROUTER, &p).unwrap();
        bad.data[3] ^= 0x01;
        let v = verify_encoded_swap(&bad, &expected(&p));
        assert!(!v.ok);
        assert!(
            v.problems.iter().any(|s| s.contains("selector")),
            "{:?}",
            v.problems
        );
    }

    /// Đổi chỗ `tokenIn`/`tokenOut` vẫn đủ 228 byte ⇒ phải bắt được (byte-dài không cứu được).
    #[test]
    fn doi_cho_token_in_va_out_van_bi_bat() {
        let p = params();
        let swapped = SwapParams {
            token_in: p.token_out,
            token_out: p.token_in,
            ..p.clone()
        };
        let bad = encode_swap(ROUTER, &swapped).unwrap();
        assert_eq!(bad.data.len(), 228);
        let v = verify_encoded_swap(&bad, &expected(&p));
        assert!(!v.ok, "đổi chỗ tokenIn/tokenOut phải bị bắt");
        assert!(v.problems.iter().any(|s| s.contains("tokenIn")));
        assert!(v.problems.iter().any(|s| s.contains("tokenOut")));
    }

    // ─────────────────────────── §47/§65 · amountOutMinimum ───────────────────────────

    #[test]
    fn amount_out_minimum_lam_tron_xuong_dung_cong_thuc() {
        let out = U256::from(QUOTED_OUT);
        assert_eq!(compute_amount_out_minimum(out, 0).unwrap(), out);
        assert_eq!(
            compute_amount_out_minimum(out, 50).unwrap(),
            out * U256::from(9950u64) / U256::from(10_000u64)
        );
        assert_eq!(
            compute_amount_out_minimum(U256::from(10_000u64), 10).unwrap(),
            U256::from(9990u64)
        );
        // 3 × 0,995 = 2,985 ⇒ 2 (xuống), KHÔNG phải 3
        assert_eq!(
            compute_amount_out_minimum(U256::from(3u64), 50).unwrap(),
            U256::from(2u64)
        );
    }

    #[test]
    fn slippage_sai_thi_tra_loi_khong_doan_bua() {
        assert!(compute_amount_out_minimum(U256::from(1u64), -1).is_err());
        assert!(compute_amount_out_minimum(U256::from(1u64), 10_000).is_err());
    }

    // ─────────────────────────── vòng tròn encode → decode ───────────────────────────

    #[test]
    fn encode_roi_decode_lai_ra_dung_tham_so() {
        let p = params();
        let tx = encode_swap(ROUTER, &p).unwrap();
        let back = decode_swap(&tx.data).unwrap();
        assert_eq!(back.token_in, USDT0);
        assert_eq!(back.token_out, WETH);
        assert_eq!(back.fee, 500);
        assert_eq!(back.recipient, WALLET);
        assert_eq!(back.amount_in, U256::from(AMOUNT_IN));
        assert_eq!(back.amount_out_minimum, p.amount_out_minimum);
        assert_eq!(back.sqrt_price_limit_x96, Some(U256::ZERO));
    }

    #[test]
    fn calldata_rac_thi_tra_loi_chu_khong_vo() {
        assert!(decode_swap(&hex_bytes("0xdeadbeef")).is_err());
        assert!(decode_swap(&[]).is_err());
    }

    // ─────────────────────────── các nhánh TỪ CHỐI khác của §E4 ───────────────────────────

    #[test]
    fn dich_khac_allowlist_thi_tu_choi() {
        let p = params();
        let tx = TxRequest {
            to: address!("0x1111111111111111111111111111111111111111"),
            ..encode_swap(ROUTER, &p).unwrap()
        };
        assert!(!verify_encoded_swap(&tx, &expected(&p)).ok);
    }

    #[test]
    fn value_khac_0_thi_tu_choi() {
        let p = params();
        let tx = TxRequest {
            value: U256::from(1u64),
            ..encode_swap(ROUTER, &p).unwrap()
        };
        let v = verify_encoded_swap(&tx, &expected(&p));
        assert!(!v.ok);
        assert!(v.problems.iter().any(|s| s.contains("value")));
    }

    #[test]
    fn recipient_khac_vi_thi_tu_choi() {
        let p = params();
        let p2 = SwapParams {
            recipient: address!("0x2222222222222222222222222222222222222222"),
            ..p.clone()
        };
        let v = verify_encoded_swap(&encode_swap(ROUTER, &p2).unwrap(), &expected(&p));
        assert!(!v.ok);
        assert!(v.problems.iter().any(|s| s.contains("recipient")));
    }

    #[test]
    fn amount_in_lech_thi_tu_choi() {
        let p = params();
        let p2 = SwapParams {
            amount_in: U256::from(AMOUNT_IN + 1),
            ..p.clone()
        };
        assert!(!verify_encoded_swap(&encode_swap(ROUTER, &p2).unwrap(), &expected(&p)).ok);
    }

    #[test]
    fn amount_out_minimum_lech_thi_tu_choi() {
        let p = params();
        let p2 = SwapParams {
            amount_out_minimum: U256::from(1u64),
            ..p.clone()
        };
        assert!(!verify_encoded_swap(&encode_swap(ROUTER, &p2).unwrap(), &expected(&p)).ok);
    }

    #[test]
    fn sqrt_price_limit_khac_0_thi_tu_choi_khong_cat_bot() {
        let p = params();
        let p2 = SwapParams {
            sqrt_price_limit_x96: Some(U256::from(1u64)),
            ..p.clone()
        };
        let v = verify_encoded_swap(&encode_swap(ROUTER, &p2).unwrap(), &expected(&p));
        assert!(!v.ok);
        assert!(v.problems.iter().any(|s| s.contains("sqrtPriceLimitX96")));
    }

    #[test]
    fn fee_ngoai_uint24_va_gioi_han_gia_ngoai_uint160_thi_tra_loi() {
        let p = params();
        let p2 = SwapParams {
            fee: 0x0100_0000,
            ..p.clone()
        };
        assert!(encode_swap(ROUTER, &p2).is_err(), "fee > uint24 phải Err");
        let p3 = SwapParams {
            sqrt_price_limit_x96: Some(U256::MAX),
            ..p.clone()
        };
        assert!(encode_swap(ROUTER, &p3).is_err(), "> uint160 phải Err");
    }

    #[test]
    fn approve_khop_selector_va_gui_toi_token() {
        let tx = encode_approve(USDT0, ROUTER, U256::from(4_000_000u64));
        assert_eq!(tx.data.get(..4), Some(&abis::SELECTOR_APPROVE[..]));
        assert_eq!(tx.data.len(), 4 + 2 * 32);
        assert_eq!(tx.to, USDT0);
        assert_eq!(tx.value, U256::ZERO);
        // spender nằm ở word 0, canh PHẢI 20 byte — bản tạm P9-2 từng ghi ngược ô này.
        assert_eq!(&tx.data[4 + 12..4 + 32], ROUTER.as_slice());
    }

    #[test]
    fn parse_address_tu_chuoi_hoa_thuong_deu_duoc() {
        // Rule 4/§137: địa chỉ là danh tính; chấp cả HOA/thường nhưng KHÔNG chấp chuỗi rác.
        let a = Address::from_str("0xfd086bc7cd5c481dcc9c85ebe478a1c0b69fcbb9").unwrap();
        assert_eq!(a, USDT0);
        assert!(Address::from_str("0xkhong-phai-dia-chi").is_err());
    }

    #[test]
    fn zero_amount_out_minimum_is_rejected() {
        let err = require_nonzero_amount_out_minimum(U256::ZERO).unwrap_err();
        assert!(err.contains("ZERO_AMOUNT_OUT_MIN"), "{err}");
        assert!(require_nonzero_amount_out_minimum(U256::from(1u64)).is_ok());
    }
}
