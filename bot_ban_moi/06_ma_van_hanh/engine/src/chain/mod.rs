//! Tầng `chain` — cổng ĐỌC/ghi chain bằng Alloy. Port `argx/src/chain/**` + `argx/src/engine/signer.ts`.
//!
//! | module | nguồn oracle TS | việc |
//! |---|---|---|
//! | [`types`] | `chain/types.ts` | kiểu + cổng `ChainReader` (ĐỒNG BỘ — xem doc của file đó) |
//! | [`mock`] | `tests/helpers/mockReader.ts` | bản giả cho test, không cần mạng |
//! | [`nonce`] | `chain/nonce.ts` | làn nonce đơn luồng (§77) — đọc `pending`, không tự replace |
//! | [`wallet`] | `chain/wallet.ts` | chặn ví hợp đồng / EIP-7702, `assertSignerMatches` (§Part F) |
//! | [`signer`] | `engine/signer.ts` | ký EIP-1559 cục bộ bằng Alloy + §129 (không sửa tx sau khi ký) |
//! | [`gas_l1`] | `chain/gas.ts` + `dashboard/market.ts` | `eth_estimateGas` + phí L1 Arbitrum qua ArbGasInfo |
//! | [`allowlist`] | `config/allowlist.arbitrum.json` | đích phát PHẢI nằm trong allowlist (Part G / Rule 5) |
//! | [`writer`] | §78/§79 + `pipeline.ts` | MỘT cửa ghi duy nhất + cờ "đã CỐ ghi" ⇒ cấm retry |
//! | [`alloy_reader`] | `chain/client.ts` | bản THẬT: Alloy `Provider`/`RawSender` sau façade ĐỒNG BỘ |
//! | [`bootstrap`] | *(mới ở P9-3)* | điểm KHỞI ĐỘNG: thi hành "chưa LIVE ⇒ PRIVATE_KEY TRỐNG" + verify chain |

pub mod allowlist;
pub mod alloy_reader;
pub mod arbitrum_exec;
pub mod bootstrap;
pub mod failover;
pub mod gas_l1;
pub mod mock;
pub mod nonce;
pub mod signer;
pub mod solana;
pub mod types;
pub mod wallet;
pub mod writer;

pub use failover::{
    is_retryable_rpc_error, resolve_rpc_endpoints, rpc_host_only, sanitize_rpc_error,
    FailoverChainReader, FailoverSlot, FailoverTelemetry, RpcEndpointConfig,
    RpcEndpointTelemetry, DEFAULT_RECOVERY_COOLDOWN,
};
pub use types::{Address, BlockTag, ChainReader, StartupError, TokenSpec, TxReceipt, U256};

