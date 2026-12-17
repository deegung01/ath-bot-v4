//! Kiểu dùng chung cho tầng chain + cổng ĐỌC chain. Port `argx/src/chain/types.ts`.
//!
//! ## Vì sao trait này là **ĐỒNG BỘ** trong khi Alloy là `async`
//! P9-2 đã chốt: `engine` là lõi THUẦN, **không có runtime** (xem `notes_P9-2.md` §3.1). Alloy là async.
//! Cách nối hai thứ: bản THẬT ([`crate::chain::alloy_reader::AlloyChainReader`]) sở hữu một runtime
//! `tokio` **cục bộ** và `block_on` từng lời gọi RPC; tầng quyết định chỉ thấy một hàm đồng bộ.
//! ⇒ Toàn bộ đường ống vẫn test được bằng bản giả (`MockChainReader`) mà không cần mạng, và bản THẬT
//! chỉ là MỘT chỗ duy nhất biết "Alloy".
//!
//! ⚠️ Hệ quả cho P9-4: gọi `AlloyChainReader` từ TRONG một runtime tokio đang chạy (Axum) sẽ panic
//! (`block_on` lồng nhau). Xem notes §5 — phải gọi qua `spawn_blocking` hoặc dựng reader ở thread riêng.
//!
//! ## Quan hệ với `crate::pipeline::ChainReader`
//! `pipeline::ChainReader` là cổng HẸP mà P9-2 định nghĩa (chỉ `simulate`/`get_allowance`/`wait_receipt`/
//! `get_wallet_snapshot`/`reconcile_inventory`) cho tầng quyết định. Trait ở đây là cổng ĐỌC CHAIN đầy đủ
//! của tầng EVM (đúng như `ChainReader` của bản TS). P9-5 sẽ viết adapter giữa hai cổng — KHÔNG gộp chúng
//! ở P9-3 để không phải sửa 199 test đã xanh của P9-2.

use std::fmt;

pub use alloy::primitives::{Address, B256, U256};

/// Chain mục tiêu (§3/§153). Sai chain ⇒ FAIL STARTUP, không bao giờ tự chuyển mạng.
pub const CHAIN_ID_ARBITRUM: u64 = 42161;

/// Sentinels: native ETH dùng địa chỉ 0 theo quy ước Uniswap; danh tính TÁCH HẲN khỏi WETH (§155).
pub const NATIVE_ETH_SENTINEL: Address = Address::ZERO;

/// Vị trí đọc `eth_getTransactionCount` (§77).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockTag {
    Latest,
    /// §77: "Use: pending nonce" — làn nonce PHẢI đọc `pending`.
    Pending,
}

impl BlockTag {
    pub fn as_str(self) -> &'static str {
        match self {
            BlockTag::Latest => "latest",
            BlockTag::Pending => "pending",
        }
    }
}

/// Kết quả mô phỏng cục bộ (`eth_call`, không gửi gì lên chain).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimResult {
    pub ok: bool,
    pub data: Vec<u8>,
    pub revert_reason: Option<String>,
    /// Chuỗi lỗi thô — giữ NGUYÊN VĂN để phân loại revert (§108) đối chiếu được với bản TS.
    pub raw_error: Option<String>,
}

impl SimResult {
    pub fn success(data: Vec<u8>) -> Self {
        Self {
            ok: true,
            data,
            revert_reason: None,
            raw_error: None,
        }
    }

    pub fn revert(raw: impl Into<String>) -> Self {
        let raw = raw.into();
        Self {
            ok: false,
            data: Vec::new(),
            revert_reason: Some(raw.clone()),
            raw_error: Some(raw),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TxStatus {
    Success,
    Reverted,
}

/// Trạng thái biên lai. `found = false` ⇔ RPC chưa biết tx ⇒ **KHÔNG** kết luận là thất bại
/// (bài học §88/§121-122: tx đang bay không phải tx hỏng).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TxReceipt {
    pub found: bool,
    pub status: Option<TxStatus>,
    pub block_number: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateDiff {
    pub slot: B256,
    pub value: B256,
}

/// Ghi đè trạng thái cho mô phỏng (§73-75 layer 3) — chỉ ảnh hưởng `eth_call`, KHÔNG gửi gì lên chain.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StateOverride {
    pub address: Address,
    pub code: Option<Vec<u8>>,
    pub balance: Option<U256>,
    pub state_diff: Vec<StateDiff>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenMetadata {
    pub symbol: String,
    pub name: String,
    pub decimals: u8,
}

/// NGUỒN GIÁ để quy ra USD — khai báo TƯỜNG MINH, không suy từ symbol (Rule 4 / §137).
///
/// Vì sao bắt buộc phải có: bản TS trước đây suy giá bằng `key.includes('WETH') ? ethUsd : 1` — thêm
/// token thứ ba (vd ARB) là **âm thầm** định giá nó $1 và làm sai vốn triển khai (review P4 mục B4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pricing {
    /// Định giá theo giá ETH (WETH).
    Eth,
    /// Neo 1 USD (stablecoin).
    Usd,
    /// KHÔNG biết giá ⇒ `usd = null`, KHÔNG cộng vào vốn triển khai (fail-safe).
    #[default]
    Other,
}

/// Một tài sản Tier-1 trong allowlist. Danh tính = `chainId + address`, KHÔNG BAO GIỜ là symbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenSpec {
    pub key: String,
    pub address: Address,
    pub decimals: u8,
    pub symbol: String,
    pub tradable: bool,
    pub pricing: Pricing,
}

impl TokenSpec {
    /// Tra token theo ĐỊA CHỈ (§137: symbol không bao giờ là danh tính).
    pub fn find_by_address(specs: &[TokenSpec], address: Address) -> Option<&TokenSpec> {
        specs.iter().find(|s| s.address == address)
    }

    /// Tra theo KEY của allowlist (chữ hoa/thường đều được) — dùng cho cấu hình, KHÔNG cho giao dịch.
    pub fn find_by_key<'a>(specs: &'a [TokenSpec], key: &str) -> Option<&'a TokenSpec> {
        specs
            .iter()
            .find(|s| s.key.eq_ignore_ascii_case(key.trim()))
    }
}

/// Bảng giá USD cho MỘT đơn vị nguyên của từng token, KHOÁ THEO ĐỊA CHỈ — port `usdPricesFromSpecs`.
/// Token `pricing = Other` (hoặc thiếu) KHÔNG có giá: thà không biết giá còn hơn định giá sai.
pub fn usd_prices_from_specs(specs: &[TokenSpec], eth_usd: f64) -> Vec<(Address, f64)> {
    let mut out = Vec::new();
    for s in specs {
        match s.pricing {
            Pricing::Eth => out.push((s.address, eth_usd)),
            Pricing::Usd => out.push((s.address, 1.0)),
            Pricing::Other => {}
        }
    }
    out
}

/// Lỗi khởi động (§153, §170). Mã nằm ngay trong `Display` để log đọc được bằng cả máy lẫn người.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupError {
    pub code: String,
    pub message: String,
}

impl StartupError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for StartupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for StartupError {}

/// Cổng ĐỌC chain (mirror `ChainReader` của bản TS). Bản giả dùng cho test; bản thật dùng Alloy.
pub trait ChainReader {
    /// Nhãn để log (`"primary"`/`"fallback"`/`"mock"`).
    fn label(&self) -> &str;
    /// chainId mà reader này ĐƯỢC PHÉP phục vụ (§153).
    fn expected_chain_id(&self) -> u64;

    fn get_chain_id(&self) -> Result<u64, String>;

    /// Kiểm chain đúng một lần ở startup; sai ⇒ `WRONG_CHAIN` (FAIL STARTUP, §3).
    fn verify_chain(&self) -> Result<u64, String> {
        let id = self.get_chain_id()?;
        let expected = self.expected_chain_id();
        if id != expected {
            return Err(format!(
                "WRONG_CHAIN: RPC trả chainId={id}, cần {expected}. FAIL STARTUP (§3)."
            ));
        }
        Ok(id)
    }

    /// `None`/rỗng ⇔ EOA (không có code). Ví hợp đồng / EIP-7702 ⇒ có code.
    fn get_code(&self, address: Address) -> Result<Option<Vec<u8>>, String>;
    fn get_balance(&self, address: Address) -> Result<U256, String>;
    /// §77: làn nonce đọc `Pending`; chỗ khác đọc `Latest`.
    fn get_transaction_count(&self, address: Address, tag: BlockTag) -> Result<u64, String>;
    fn get_gas_price(&self) -> Result<U256, String>;
    fn get_token_metadata(&self, token: Address) -> Result<TokenMetadata, String>;
    fn get_token_balance(&self, token: Address, holder: Address) -> Result<U256, String>;
    fn get_allowance(
        &self,
        token: Address,
        owner: Address,
        spender: Address,
    ) -> Result<U256, String>;
    /// Gọi thô (`getPool` / `QuoterV2` / precompile ArbGasInfo).
    fn call(&self, to: Address, data: &[u8]) -> Result<Vec<u8>, String>;
    /// Mô phỏng cục bộ, `from` tường minh (không cần chữ ký).
    fn simulate(
        &self,
        from: Address,
        to: Address,
        data: &[u8],
        state_override: &[StateOverride],
    ) -> Result<SimResult, String>;
    fn get_tx_receipt(&self, hash: B256) -> Result<TxReceipt, String>;
    /// `eth_estimateGas` — đo THẬT cho một tx cụ thể (khác `quote.gasEstimate`, xem `chain/gas_l1.rs`).
    fn estimate_gas(
        &self,
        from: Option<Address>,
        to: Address,
        data: &[u8],
        value: U256,
    ) -> Result<u64, String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_error_in_ma_ngay_trong_display() {
        let e = StartupError::new(
            "SIGNER_MISMATCH",
            "PRIVATE_KEY dẫn xuất khác WALLET_ADDRESS",
        );
        assert!(e.to_string().starts_with("[SIGNER_MISMATCH]"));
    }

    #[test]
    fn block_tag_pending_dung_cho_lan_nonce_theo_spec_77() {
        assert_eq!(BlockTag::Pending.as_str(), "pending");
        assert_eq!(BlockTag::Latest.as_str(), "latest");
    }
}
