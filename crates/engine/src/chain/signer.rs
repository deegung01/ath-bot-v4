//! Ký cục bộ bằng Alloy. Port `argx/src/engine/signer.ts` + §129.
//!
//! ## Bất biến
//! - **Không chạm mạng.** Ký hoàn toàn cục bộ; khoá riêng không bao giờ được ghi log (chỉ địa chỉ dẫn xuất).
//! - **§129**: sau khi ký KHÔNG được sửa giao dịch — chỉ được XÁC MINH. [`assert_fields_unchanged`] giải
//!   mã lại chính raw vừa ký và đối chiếu `to`/`data`/`value`/`chainId`/`nonce` với ý định; lệch ⇒ trả
//!   `Err` (KHÔNG trả về một tx đã ký mà lệch ý định).
//! - Loại tx: **EIP-1559** (dùng `maxFeePerGas`/`maxPriorityFeePerGas`) — cùng loại với bản TS.

use std::str::FromStr;

use alloy::consensus::transaction::SignerRecoverable;
use alloy::consensus::{SignableTransaction, Transaction, TxEip1559, TxEnvelope};
use alloy::eips::eip2718::{Decodable2718, Encodable2718};
use alloy::primitives::{keccak256, Address, Bytes, TxKind, B256};
use alloy::signers::local::PrivateKeySigner;
use alloy::signers::SignerSync;

use crate::chain::types::StartupError;
use crate::uniswap::encode::TxRequest;

/// Tham số phí/nonce của một lần ký. Mirror `SignParams` của bản TS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignParams {
    pub chain_id: u64,
    pub nonce: u64,
    pub gas: u64,
    pub max_fee_per_gas: u128,
    pub max_priority_fee_per_gas: u128,
}

/// Tx đã ký: hash = keccak256(raw) (khớp `keccak256(raw)` của viem).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedPayload {
    pub hash: B256,
    pub raw: Vec<u8>,
    pub from: Address,
}

/// Cổng ký. Tầng quyết định (pipeline) chỉ thấy trait này ⇒ test tiêm được bản giả.
pub trait Signer {
    fn address(&self) -> Address;
    fn sign(&self, tx: &TxRequest, p: &SignParams) -> Result<SignedPayload, String>;
    /// Khôi phục địa chỉ người gửi từ raw transaction (kiểm chữ ký hợp lệ).
    fn recover(&self, raw: &[u8]) -> Result<Address, String>;
}

/// Signer thật: khoá riêng secp256k1 (k256) cục bộ.
pub struct AlloySigner {
    signer: PrivateKeySigner,
}

impl std::fmt::Debug for AlloySigner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // KHÔNG in khoá — chỉ địa chỉ dẫn xuất (bí mật không bao giờ ra log).
        f.debug_struct("AlloySigner")
            .field("address", &self.signer.address())
            .finish()
    }
}

/// `makeSigner` của bản TS. Khoá hỏng ⇒ `BAD_PRIVATE_KEY` (không dẫn xuất bừa).
pub fn make_signer(private_key: &str) -> Result<AlloySigner, StartupError> {
    let key = normalize_private_key(private_key).map_err(|_| bad_private_key())?;
    let signer = PrivateKeySigner::from_str(&key).map_err(|_| bad_private_key())?;
    Ok(AlloySigner { signer })
}

fn bad_private_key() -> StartupError {
    StartupError::new(
        "BAD_PRIVATE_KEY",
        "khoá không dẫn xuất được tài khoản secp256k1",
    )
}

/// Chuẩn hoá khoá riêng theo quy ước của vỏ Go (`keys.ParsePrivateKey`): TrimSpace + strip `0x`/`0X`
/// + chấp nhận 1..64 ký tự hex; key NGẮN hơn 64 được PAD SỐ 0 vào TRƯỚC tới đủ 64 (big.Int SetString
///   bỏ số 0 đầu nên `abc123` ≡ `000…abc123`). Hex sai / rỗng / quá dài ⇒ Err.
pub fn normalize_private_key(raw: &str) -> Result<String, &'static str> {
    let s = raw.trim();
    let s = s.strip_prefix("0x").unwrap_or(s);
    let s = s.strip_prefix("0X").unwrap_or(s);
    if s.is_empty() || s.len() > 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("khoá rỗng / không phải hex / dài hơn 64 ký tự");
    }
    Ok(format!(
        "0x{}{}",
        "0".repeat(64 - s.len()),
        s.to_ascii_lowercase()
    ))
}

impl AlloySigner {
    /// Dựng tx EIP-1559 y như bản TS (`type: 'eip1559'`).
    fn build_tx(tx: &TxRequest, p: &SignParams) -> TxEip1559 {
        TxEip1559 {
            chain_id: p.chain_id,
            nonce: p.nonce,
            gas_limit: p.gas,
            max_fee_per_gas: p.max_fee_per_gas,
            max_priority_fee_per_gas: p.max_priority_fee_per_gas,
            to: TxKind::Call(tx.to),
            value: tx.value,
            access_list: Default::default(),
            input: Bytes::copy_from_slice(&tx.data),
        }
    }
}

impl Signer for AlloySigner {
    fn address(&self) -> Address {
        self.signer.address()
    }

    fn sign(&self, tx: &TxRequest, p: &SignParams) -> Result<SignedPayload, String> {
        let t = Self::build_tx(tx, p);
        let sig = self
            .signer
            .sign_hash_sync(&t.signature_hash())
            .map_err(|e| format!("SIGN_ERROR: ký cục bộ lỗi ({e})"))?;
        let signed = t.into_signed(sig);
        let envelope = TxEnvelope::from(signed);
        let raw = envelope.encoded_2718();
        // §129 — xác minh TRƯỚC khi trả ra: raw phải khớp TỪNG trường với ý định.
        assert_fields_unchanged(&raw, tx, p)?;
        Ok(SignedPayload {
            hash: *envelope.tx_hash(),
            raw,
            from: self.signer.address(),
        })
    }

    fn recover(&self, raw: &[u8]) -> Result<Address, String> {
        recover_signer(raw)
    }
}

/// Giải mã raw tx và đối chiếu với ý định (§129). Port `assertFieldsUnchanged`.
pub fn assert_fields_unchanged(raw: &[u8], tx: &TxRequest, p: &SignParams) -> Result<(), String> {
    let mut buf = raw;
    let env = TxEnvelope::decode_2718(&mut buf)
        .map_err(|e| format!("§129: không giải mã lại được raw tx vừa ký ({e})"))?;
    let mut problems: Vec<String> = Vec::new();
    if env.to() != Some(tx.to) {
        problems.push(format!("to {:?}", env.to()));
    }
    if env.input().as_ref() != tx.data.as_slice() {
        problems.push("data đã đổi".to_string());
    }
    if env.value() != tx.value {
        problems.push(format!("value {}", env.value()));
    }
    if env.chain_id() != Some(p.chain_id) {
        problems.push(format!("chainId {:?}", env.chain_id()));
    }
    if env.nonce() != p.nonce {
        problems.push(format!("nonce {}", env.nonce()));
    }
    if !problems.is_empty() {
        return Err(format!(
            "§129: giao dịch đã ký không khớp ý định: {}",
            problems.join(", ")
        ));
    }
    Ok(())
}

/// Khôi phục địa chỉ người gửi từ raw tx (chữ ký hợp lệ ⇒ đúng địa chỉ đã ký).
pub fn recover_signer(raw: &[u8]) -> Result<Address, String> {
    let mut buf = raw;
    let env = TxEnvelope::decode_2718(&mut buf)
        .map_err(|e| format!("không giải mã được raw tx ({e})"))?;
    env.recover_signer()
        .map_err(|e| format!("không khôi phục được địa chỉ người gửi ({e})"))
}

/// keccak256 của raw tx (khớp `keccak256(raw)` của viem) — dùng để test hash.
pub fn raw_tx_hash(raw: &[u8]) -> B256 {
    keccak256(raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uniswap::encode::{encode_swap, SwapParams};
    use alloy::primitives::{address, U256};

    const USDT0: Address = address!("0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9");
    const WETH: Address = address!("0x82aF49447D8a07e3bd95BD0d56f35241523fBab1");
    const WALLET: Address = address!("0xf05749136b604669fA9d83125AD4f69c8d17d21A");
    const ROUTER: Address = address!("0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45");

    fn pk() -> String {
        format!("0x{}", "42".repeat(32))
    }

    fn swap_tx() -> TxRequest {
        encode_swap(
            ROUTER,
            &SwapParams {
                token_in: USDT0,
                token_out: WETH,
                fee: 500,
                recipient: WALLET,
                amount_in: U256::from(3_700_000u64),
                amount_out_minimum: U256::from(1_435_515_052_524_257u64),
                sqrt_price_limit_x96: None,
            },
        )
        .unwrap()
    }

    fn params(nonce: u64) -> SignParams {
        SignParams {
            chain_id: 42161,
            nonce,
            gas: 200_000,
            max_fee_per_gas: 100_000_000,
            max_priority_fee_per_gas: 1_000_000,
        }
    }

    /// Port `signer.test.ts:14-28`: raw tx khớp TỪNG trường với ý định.
    #[test]
    fn ky_ra_raw_tx_khop_tung_truong_voi_y_dinh() {
        let s = make_signer(&pk()).unwrap();
        let tx = swap_tx();
        let signed = s.sign(&tx, &params(7)).unwrap();
        assert_eq!(signed.from, s.address());
        assert_eq!(signed.hash, raw_tx_hash(&signed.raw));

        let mut buf = signed.raw.as_slice();
        let env = TxEnvelope::decode_2718(&mut buf).unwrap();
        assert_eq!(env.to(), Some(ROUTER));
        assert_eq!(env.input().as_ref(), tx.data.as_slice());
        assert_eq!(env.value(), U256::ZERO, "§72: value == 0");
        assert_eq!(env.chain_id(), Some(42161), "D3: chainId cố định");
        assert_eq!(env.nonce(), 7);
        assert_eq!(env.gas_limit(), 200_000);
    }

    /// Port `signer.test.ts:30-34`.
    #[test]
    fn khoi_phuc_duoc_dia_chi_nguoi_gui() {
        let s = make_signer(&pk()).unwrap();
        let signed = s.sign(&swap_tx(), &params(7)).unwrap();
        assert_eq!(s.recover(&signed.raw).unwrap(), s.address());
    }

    /// Port `signer.test.ts:36-38`.
    #[test]
    fn khoa_hong_thi_loi_ro_rang_khong_dan_xuat_bua() {
        let e = make_signer("0xnotakey").unwrap_err();
        assert_eq!(e.code, "BAD_PRIVATE_KEY");
    }

    /// Khoá NGẮN được pad-0 TRƯỚC và dẫn xuất RA CÙNG địa chỉ với bản đã đủ 64 (quyết định mới của
    /// chủ dự án: "đừng giới hạn ký tự" — khớp `keys.ParsePrivateKey` phía Go).
    #[test]
    fn khoa_ngan_duoc_pad_so_0_truoc() {
        let full = format!("0x{}abc123", "0".repeat(58));
        let short = make_signer("abc123").unwrap();
        let padded = make_signer(&full).unwrap();
        assert_eq!(short.address(), padded.address());
        // 0x/0X + space vẫn chấp nhận (cùng giá trị).
        let mixed = make_signer(" 0XABC123 ").unwrap();
        assert_eq!(mixed.address(), padded.address());
        // Hex sai / rỗng / quá dài vẫn TỪ CHỐI.
        assert!(make_signer("0xzz").is_err());
        assert!(make_signer("").is_err());
        assert!(make_signer(&"f".repeat(65)).is_err());
    }

    /// Port `signer.test.ts:40-45`.
    #[test]
    fn nonce_khac_nhau_thi_hash_khac_nhau() {
        let s = make_signer(&pk()).unwrap();
        let a = s.sign(&swap_tx(), &params(7)).unwrap();
        let b = s.sign(&swap_tx(), &params(8)).unwrap();
        assert_ne!(a.hash, b.hash, "không ký trùng");
    }

    /// RĂNG §129: raw tx bị SỬA sau khi ký ⇒ `assert_fields_unchanged` PHẢI bắt.
    #[test]
    fn raw_tx_bi_sua_sau_khi_ky_thi_bi_bat() {
        let s = make_signer(&pk()).unwrap();
        let tx = swap_tx();
        let signed = s.sign(&tx, &params(7)).unwrap();
        // Ý định KHÁC (amountIn +1) nhưng raw vẫn là bản cũ ⇒ lệch ở `data`.
        let other = encode_swap(
            ROUTER,
            &SwapParams {
                token_in: USDT0,
                token_out: WETH,
                fee: 500,
                recipient: WALLET,
                amount_in: U256::from(3_700_001u64),
                amount_out_minimum: U256::from(1_435_515_052_524_257u64),
                sqrt_price_limit_x96: None,
            },
        )
        .unwrap();
        let e = assert_fields_unchanged(&signed.raw, &other, &params(7)).unwrap_err();
        assert!(e.contains("§129"), "{e}");
        assert!(e.contains("data"), "{e}");

        // Lệch `nonce` cũng phải bị bắt.
        let e2 = assert_fields_unchanged(&signed.raw, &tx, &params(8)).unwrap_err();
        assert!(e2.contains("nonce"), "{e2}");

        // Lệch `value` cũng phải bị bắt.
        let mut with_value = tx.clone();
        with_value.value = U256::from(1u64);
        let e3 = assert_fields_unchanged(&signed.raw, &with_value, &params(7)).unwrap_err();
        assert!(e3.contains("value"), "{e3}");
    }

    /// Bản TS đối chiếu `to` KHÔNG phân biệt HOA/thường (địa chỉ là chuỗi); Rust so KIỂU `Address`
    /// ⇒ mạnh hơn, nhưng test này khoá lại rằng cùng một địa chỉ viết kiểu nào cũng qua.
    #[test]
    fn dia_chi_khong_phan_biet_hoa_thuong() {
        let s = make_signer(&pk()).unwrap();
        let tx = swap_tx();
        let signed = s.sign(&tx, &params(1)).unwrap();
        let lower = Address::from_str("0x68b3465833fb72a70ecdf485e0e4c7bd8665fc45").unwrap();
        assert_eq!(lower, ROUTER);
        assert!(assert_fields_unchanged(&signed.raw, &tx, &params(1)).is_ok());
    }
}
