//! Bản THẬT của [`ChainReader`] — **Alloy `Provider`** sau một façade ĐỒNG BỘ.
//! Port `argx/src/chain/client.ts` (đọc chain + failover) với ba khác biệt CÓ CHỦ Ý:
//!
//! 1. **Đồng bộ bên ngoài, async bên trong**: `engine` không có runtime (quyết định §3.1 của P9-2) nên
//!    struct này sở hữu một runtime `tokio` **current-thread** và `block_on` từng lời gọi RPC.
//!    ⚠️ **P9-4**: gọi từ TRONG một runtime tokio đang chạy (Axum) sẽ panic (`block_on` lồng nhau) —
//!    phải gọi qua `spawn_blocking`/thread riêng, hoặc dựng reader ở nơi không có runtime. Ghi ở notes §5.
//! 2. **`eth_call` ghim `latest`**: `Provider::call` của Alloy mặc định ghim block `pending`; bản TS
//!    (viem) mặc định `latest` ⇒ ghim `latest` để **trùng oracle**. Khác với LÀN NONCE, nơi §77 bắt buộc
//!    `pending` (xem `chain/nonce.rs`) — hai chỗ, hai quy tắc, đều có lý do.
//! 3. **Chỉ ĐỌC**: struct này không có `send_raw_transaction`. Đường phát nằm ở [`crate::chain::writer`],
//!    đúng một cửa. Đây là ràng buộc KIẾN TRÚC, không phải quy ước.

use alloy::consensus::TxReceipt as _;
use alloy::network::TransactionBuilder;
use alloy::primitives::map::B256HashMap;
use alloy::primitives::{Address, Bytes, B256, U256};
use alloy::providers::{DynProvider, Provider, ProviderBuilder};
use alloy::rpc::types::eth::state::{AccountOverride, StateOverride as RpcStateOverride};
use alloy::rpc::types::{BlockId, TransactionRequest};
use alloy::sol_types::SolCall;
use alloy::transports::http::reqwest::Url;
use tokio::runtime::Runtime;

use crate::chain::types::{
    BlockTag, ChainReader, SimResult, StartupError, StateOverride, TokenMetadata, TxReceipt,
    TxStatus,
};
use crate::uniswap::abis::{allowanceCall, balanceOfCall, decimalsCall, symbolCall};

/// Reader thật qua một endpoint HTTP. Giữ runtime riêng để lời gọi RPC trở thành ĐỒNG BỘ với tầng trên.
pub struct AlloyChainReader {
    runtime: Runtime,
    provider: DynProvider,
    expected_chain_id: u64,
    label: String,
}

impl std::fmt::Debug for AlloyChainReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // KHÔNG in URL (có thể chứa API key của RPC provider) — chỉ nhãn + chain.
        f.debug_struct("AlloyChainReader")
            .field("label", &self.label)
            .field("expected_chain_id", &self.expected_chain_id)
            .finish()
    }
}

impl AlloyChainReader {
    /// Dựng reader. `expected_chain_id` lấy từ cấu hình (Arbitrum One = 42161) — §153.
    pub fn new(rpc_url: &str, expected_chain_id: u64, label: &str) -> Result<Self, StartupError> {
        let url = Url::parse(rpc_url.trim())
            .map_err(|e| StartupError::new("BAD_RPC_URL", format!("RPC URL không hợp lệ: {e}")))?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| {
                StartupError::new(
                    "RUNTIME_ERROR",
                    format!("không dựng được runtime tokio cục bộ cho tầng EVM: {e}"),
                )
            })?;
        let provider = DynProvider::new(ProviderBuilder::new().connect_http(url));
        Ok(Self {
            runtime,
            provider,
            expected_chain_id,
            label: label.to_string(),
        })
    }

    /// Gọi `eth_call` (mặc định `latest`, kèm state override tuỳ chọn) — dùng chung cho QuoterV2/factory/
    /// ArbGasInfo/ERC-20. Trả `Err(String)` khi RPC lỗi; revert của EVM cũng là `Err` (tầng trên phân loại
    /// bằng `simulate`).
    fn eth_call(
        &self,
        from: Option<Address>,
        to: Address,
        data: &[u8],
        overrides: Option<RpcStateOverride>,
    ) -> Result<Vec<u8>, String> {
        let mut tx = TransactionRequest::default()
            .with_to(to)
            .with_input(Bytes::copy_from_slice(data));
        if let Some(f) = from {
            tx = tx.with_from(f);
        }
        let provider = &self.provider;
        let fut = async move {
            let call = provider.call(tx).block(BlockId::latest());
            match overrides {
                Some(ov) => call.overrides(ov).await,
                None => call.await,
            }
        };
        let out = self.runtime.block_on(fut).map_err(|e| e.to_string())?;
        Ok(out.to_vec())
    }

    fn abi_u256(&self, to: Address, data: Vec<u8>, what: &str) -> Result<U256, String> {
        let raw = self.eth_call(None, to, &data, None)?;
        decode_word(&raw)
            .map(U256::from_be_bytes)
            .ok_or_else(|| format!("{what}: output không phải 1 word ({} byte)", raw.len()))
    }
}

/// Giải mã một word 32 byte ở đầu output.
fn decode_word(raw: &[u8]) -> Option<[u8; 32]> {
    if raw.len() < 32 {
        return None;
    }
    let mut w = [0u8; 32];
    w.copy_from_slice(&raw[..32]);
    Some(w)
}

impl ChainReader for AlloyChainReader {
    fn label(&self) -> &str {
        &self.label
    }

    fn expected_chain_id(&self) -> u64 {
        self.expected_chain_id
    }

    fn get_chain_id(&self) -> Result<u64, String> {
        let provider = &self.provider;
        self.runtime
            .block_on(async move { provider.get_chain_id().await.map_err(|e| e.to_string()) })
    }

    fn get_code(&self, address: Address) -> Result<Option<Vec<u8>>, String> {
        let provider = &self.provider;
        let out = self.runtime.block_on(async move {
            provider
                .get_code_at(address)
                .await
                .map_err(|e| e.to_string())
        })?;
        // `0x` ⇒ không có code ⇒ EOA (§Part F: `!code || code === '0x'`).
        if out.is_empty() {
            Ok(None)
        } else {
            Ok(Some(out.to_vec()))
        }
    }

    fn get_balance(&self, address: Address) -> Result<U256, String> {
        let provider = &self.provider;
        self.runtime.block_on(async move {
            provider
                .get_balance(address)
                .await
                .map_err(|e| e.to_string())
        })
    }

    fn get_transaction_count(&self, address: Address, tag: BlockTag) -> Result<u64, String> {
        let provider = &self.provider;
        self.runtime.block_on(async move {
            let call = provider.get_transaction_count(address);
            match tag {
                // §77: làn nonce đọc `pending`.
                BlockTag::Pending => call.pending().await,
                // Mặc định của viem/TS là `latest` — giữ đúng cho mọi chỗ khác.
                BlockTag::Latest => call.latest().await,
            }
            .map_err(|e| e.to_string())
        })
    }

    fn get_gas_price(&self) -> Result<U256, String> {
        let provider = &self.provider;
        let wei = self
            .runtime
            .block_on(async move { provider.get_gas_price().await.map_err(|e| e.to_string()) })?;
        Ok(U256::from(wei))
    }

    fn get_token_metadata(&self, token: Address) -> Result<TokenMetadata, String> {
        let symbol_raw = self.eth_call(None, token, &symbolCall {}.abi_encode(), None)?;
        let symbol = symbolCall::abi_decode_returns(&symbol_raw)
            .map_err(|e| format!("không giải mã được symbol(): {e}"))?;
        let decimals_raw = self.eth_call(None, token, &decimalsCall {}.abi_encode(), None)?;
        let decimals = decimalsCall::abi_decode_returns(&decimals_raw)
            .map_err(|e| format!("không giải mã được decimals(): {e}"))?;
        Ok(TokenMetadata {
            // `name()` KHÔNG được đọc: §137/§12 dùng symbol làm cảnh báo MỀM, và nhiều token đổi tên
            // tại chỗ (USDT → USD₮0). Đọc thêm `name()` chỉ thêm một đường có thể revert.
            name: symbol.clone(),
            symbol,
            decimals,
        })
    }

    fn get_token_balance(&self, token: Address, holder: Address) -> Result<U256, String> {
        self.abi_u256(
            token,
            balanceOfCall { owner: holder }.abi_encode(),
            "balanceOf",
        )
    }

    fn get_allowance(
        &self,
        token: Address,
        owner: Address,
        spender: Address,
    ) -> Result<U256, String> {
        self.abi_u256(
            token,
            allowanceCall { owner, spender }.abi_encode(),
            "allowance",
        )
    }

    fn call(&self, to: Address, data: &[u8]) -> Result<Vec<u8>, String> {
        self.eth_call(None, to, data, None)
    }

    fn simulate(
        &self,
        from: Address,
        to: Address,
        data: &[u8],
        state_override: &[StateOverride],
    ) -> Result<SimResult, String> {
        let overrides = if state_override.is_empty() {
            None
        } else {
            let mut ov = RpcStateOverride::default();
            for o in state_override {
                let mut acc = AccountOverride::default();
                if let Some(code) = &o.code {
                    acc.code = Some(Bytes::copy_from_slice(code));
                }
                if let Some(b) = o.balance {
                    acc.balance = Some(b);
                }
                if !o.state_diff.is_empty() {
                    let mut m = B256HashMap::default();
                    for d in &o.state_diff {
                        m.insert(d.slot, d.value);
                    }
                    acc.state_diff = Some(m);
                }
                ov.insert(o.address, acc);
            }
            Some(ov)
        };
        // ⚠️ `Overrides` chỉ bật được qua `nouner`/`other` — xem builder; gọi theo nhánh tường minh.
        match self.eth_call(Some(from), to, data, overrides) {
            Ok(data) => Ok(SimResult::success(data)),
            // Revert KHÔNG phải lỗi RPC: trả `ok = false` để tầng trên PHÂN LOẠI (§108), không nuốt.
            Err(e) => Ok(SimResult::revert(e)),
        }
    }

    fn get_tx_receipt(&self, hash: B256) -> Result<TxReceipt, String> {
        let provider = &self.provider;
        let r = self.runtime.block_on(async move {
            provider
                .get_transaction_receipt(hash)
                .await
                .map_err(|e| e.to_string())
        })?;
        Ok(match r {
            // Chưa có receipt (RPC chưa biết tx) ⇒ KHÔNG kết luận thất bại (§88/§121-122).
            None => TxReceipt::default(),
            Some(rec) => TxReceipt {
                found: true,
                status: Some(if rec.inner.status_or_post_state().coerce_status() {
                    TxStatus::Success
                } else {
                    TxStatus::Reverted
                }),
                block_number: rec.block_number,
            },
        })
    }

    fn estimate_gas(
        &self,
        from: Option<Address>,
        to: Address,
        data: &[u8],
        value: U256,
    ) -> Result<u64, String> {
        let mut tx = TransactionRequest::default()
            .with_to(to)
            .with_input(Bytes::copy_from_slice(data))
            .with_value(value);
        if let Some(f) = from {
            tx = tx.with_from(f);
        }
        let provider = &self.provider;
        self.runtime.block_on(async move {
            provider
                .estimate_gas(tx)
                .block(BlockId::latest())
                .await
                .map_err(|e| e.to_string())
        })
    }
}

// ══════════════════════════ ĐƯỜNG GHI (đúng MỘT cửa) ══════════════════════════

/// Cổng phát THẬT: `eth_sendRawTransaction` qua Alloy. Port `sendRawTransaction` của `client.ts`.
///
/// Đây là **đường DUY NHẤT** có thể đưa tx ra chain. Nó KHÔNG được gọi trực tiếp ở đâu: mọi lời gọi
/// phải đi qua [`crate::chain::writer::send_raw_once`] (cờ "đã CỐ ghi" chống phát lại, §79).
/// Việc tách struct này khỏi [`AlloyChainReader`] là CỐ Ý: bề mặt ĐỌC không mang theo khả năng GHI.
pub struct AlloyRawSender {
    runtime: Runtime,
    provider: DynProvider,
    label: String,
}

impl std::fmt::Debug for AlloyRawSender {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AlloyRawSender")
            .field("label", &self.label)
            .finish()
    }
}

impl AlloyRawSender {
    pub fn new(rpc_url: &str, label: &str) -> Result<Self, StartupError> {
        let url = Url::parse(rpc_url.trim())
            .map_err(|e| StartupError::new("BAD_RPC_URL", format!("RPC URL không hợp lệ: {e}")))?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| StartupError::new("RUNTIME_ERROR", format!("runtime tokio: {e}")))?;
        let provider = DynProvider::new(ProviderBuilder::new().connect_http(url));
        Ok(Self {
            runtime,
            provider,
            label: label.to_string(),
        })
    }
}

impl crate::chain::writer::RawSender for AlloyRawSender {
    fn send_raw_transaction(&self, raw: &[u8]) -> Result<B256, String> {
        let provider = &self.provider;
        let bytes = Bytes::copy_from_slice(raw);
        let pending = self.runtime.block_on(async move {
            provider
                .send_raw_transaction(&bytes)
                .await
                .map_err(|e| e.to_string())
        })?;
        // Hash do node trả về — tx ĐÃ được node nhận; đây là lý do cờ "đã CỐ ghi" phải bật TRƯỚC lời gọi.
        Ok(*pending.tx_hash())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::types::CHAIN_ID_ARBITRUM;
    use crate::chain::writer::{send_raw_once, BroadcastAttempt};

    #[test]
    fn decode_word_dung_do_dai() {
        assert!(decode_word(&[]).is_none());
        assert!(decode_word(&[0u8; 31]).is_none());
        assert_eq!(decode_word(&[0u8; 32]), Some([0u8; 32]));
        // Word dài hơn 32 byte: lấy word ĐẦU (đúng cách đọc output ABI).
        let mut long = vec![0u8; 64];
        long[31] = 7;
        assert_eq!(decode_word(&long).unwrap()[31], 7);
        assert_eq!(decode_word(&long).unwrap()[0], 0);
    }

    #[test]
    fn rpc_url_khong_hop_le_thi_bad_rpc_url() {
        let e = AlloyChainReader::new("khong-phai-url", CHAIN_ID_ARBITRUM, "primary").unwrap_err();
        assert_eq!(e.code, "BAD_RPC_URL");
        let e2 = AlloyRawSender::new("khong-phai-url", "primary").unwrap_err();
        assert_eq!(e2.code, "BAD_RPC_URL");
    }

    /// Endpoint KHÔNG tồn tại: façade ĐỒNG BỘ phải trả `Err`, **không panic**, không treo, không bịa số.
    /// Đây là test chạm thật vào đường `block_on` + ánh xạ lỗi của Alloy mà không cần mạng.
    #[test]
    fn endpoint_khong_ton_tai_tra_err_chu_khong_panic() {
        let r = AlloyChainReader::new("http://127.0.0.1:1", CHAIN_ID_ARBITRUM, "primary").unwrap();
        assert_eq!(r.label(), "primary");
        assert_eq!(r.expected_chain_id(), CHAIN_ID_ARBITRUM);
        assert!(r.get_chain_id().is_err(), "phải trả Err, không bịa chainId");
        assert!(r.call(Address::ZERO, &[]).is_err());
        assert!(
            r.estimate_gas(None, Address::ZERO, &[], U256::ZERO)
                .is_err(),
            "estimateGas trên endpoint chết phải Err"
        );
        // §153: sai/không đọc được chain thì `verify_chain` cũng phải Err.
        assert!(r.verify_chain().is_err());
    }

    #[test]
    fn do_duoc_nhan_provider_va_chain_mong_doi() {
        // Chỉ dựng, KHÔNG gọi mạng — khẳng định bề mặt ĐỌC không mang khả năng GHI.
        let r = AlloyChainReader::new("http://127.0.0.1:1", CHAIN_ID_ARBITRUM, "fallback").unwrap();
        assert_eq!(r.label(), "fallback");
        let d = format!("{r:?}");
        assert!(d.contains("AlloyChainReader"), "{d}");
        assert!(
            !d.contains("http"),
            "Debug không được in URL (có thể chứa API key của RPC): {d}"
        );
    }

    #[test]
    fn cong_phat_that_cung_bi_co_da_co_ghi_chan() {
        // Bản THẬT không thể phát trong test (PRIVATE_KEY TRỐNG + không có tx hợp lệ) — nên ở đây khoá
        // đúng phần KIỂM SOÁT: dùng sender lỗi để chứng minh `AlloyRawSender` cũng đi qua MỘT cửa.
        let sender = AlloyRawSender::new("http://127.0.0.1:1", "primary").unwrap();
        let mut st = BroadcastAttempt::new();
        let e = send_raw_once(&mut st, &sender, &[0x02, 0x01]).unwrap_err();
        assert!(e.contains("BROADCAST_ALREADY_ATTEMPTED"), "{e}");
        assert!(
            st.attempted(),
            "cờ 'đã CỐ ghi' PHẢI bật dù RPC không tới được"
        );
        let e2 = send_raw_once(&mut st, &sender, &[0x02, 0x01]).unwrap_err();
        assert!(e2.contains("đã CỐ phát"), "{e2}");
    }

    /// Chạy TAY, chỉ ĐỌC, cần mạng: `ARGX_LIVE_READ_RPC=https://arb1.arbitrum.io/rpc cargo test -p engine
    /// --lib live_read_only -- --ignored --nocapture`. Bị `#[ignore]` nên `cargo test` thường KHÔNG cần mạng.
    #[test]
    #[ignore = "cần mạng + RPC công khai; chỉ ĐỌC (eth_call/eth_getCode), TUYỆT ĐỐI không ký/phát"]
    fn live_read_only_smoke() {
        let rpc =
            std::env::var("ARGX_LIVE_READ_RPC").expect("đặt ARGX_LIVE_READ_RPC=<rpc công khai>");
        let r = AlloyChainReader::new(&rpc, CHAIN_ID_ARBITRUM, "primary").unwrap();
        let id = r.verify_chain().expect("RPC phải trả đúng chainId 42161");
        assert_eq!(id, CHAIN_ID_ARBITRUM);

        // §E2: bytecode SwapRouter02 = 24.497 byte (kiểm chứng 2026-10-07) — đọc lại trên chain thật.
        let router = alloy::primitives::address!("0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45");
        let code = r.get_code(router).unwrap().expect("router phải có code");
        println!("SwapRouter02 bytecode = {} byte", code.len());
        assert!(
            code.len() > 20_000,
            "bytecode router bất thường: {}",
            code.len()
        );

        // Phí L1 Arbitrum đọc qua precompile ArbGasInfo (chỉ ĐỌC).
        let l1 = crate::chain::gas_l1::read_l1_base_fee_wei(&r).expect("đọc được L1 base fee");
        println!("ArbGasInfo.getL1BaseFeeEstimate = {l1} wei");
        assert!(l1 > U256::ZERO);

        // Route A: Factory.getPool + QuoterV2 cho cả 3 fee tier (KHÔNG API key).
        let usdt0 = alloy::primitives::address!("0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9");
        let weth = alloy::primitives::address!("0x82aF49447D8a07e3bd95BD0d56f35241523fBab1");
        let factory = alloy::primitives::address!("0x1F98431c8aD98523631AE4a59f267346ea31F984");
        let quoter = alloy::primitives::address!("0x61fFE014bA17989E743c5F6cB21bF9697530B21e");
        let specs = [
            crate::chain::types::TokenSpec {
                key: "USDT0".into(),
                address: usdt0,
                decimals: 6,
                symbol: "USDT0".into(),
                tradable: true,
                pricing: crate::chain::types::Pricing::Usd,
            },
            crate::chain::types::TokenSpec {
                key: "WETH".into(),
                address: weth,
                decimals: 18,
                symbol: "WETH".into(),
                tradable: true,
                pricing: crate::chain::types::Pricing::Eth,
            },
        ];
        let tiers = [100u32, 500, 3000];
        let route = crate::uniswap::quoter::LocalRoute {
            reader: &r,
            factory,
            quoter,
            token_in: &specs[0],
            token_out: &specs[1],
            fee_tiers: &tiers,
            amount_in: U256::from(3_700_000u64),
        };
        let set = crate::uniswap::quoter::quote_all_fee_tiers(&route);
        for q in &set.quotes {
            println!(
                "fee {} pool {} amountOut {} gasEstimate {}",
                q.fee, q.pool, q.amount_out, q.gas_estimate
            );
        }
        for rj in &set.rejected {
            println!("fee {} TỪ CHỐI {} ({})", rj.fee, rj.reason, rj.detail);
        }
        assert!(
            !set.quotes.is_empty(),
            "route A phải quote được ít nhất một fee tier: {:?}",
            set.rejected
        );
        assert_eq!(
            set.quotes.len() + set.rejected.len(),
            tiers.len(),
            "mọi fee tier phải có kết luận"
        );
    }
}
