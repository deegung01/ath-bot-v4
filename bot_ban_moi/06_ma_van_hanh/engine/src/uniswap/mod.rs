//! Tầng `uniswap` — Route A / E1–E4 (KHÔNG dùng Uniswap API key). Port từ `argx/src/uniswap/**`.
//!
//! | module | nguồn oracle TS | việc |
//! |---|---|---|
//! | [`abis`] | `argx/src/uniswap/abis.ts` | ABI + selector đã khoá (`0x04e45aaf` / `0x095ea7b3`), mã `POOL_REJECT` |
//! | [`encode`] | `argx/src/uniswap/encode.ts` | dựng calldata **byte-identical fixture vàng** (§E4) + giải mã LẠI để kiểm trước khi ký |
//! | [`quoter`] | `argx/src/uniswap/quoter.ts` | Factory `getPool` + QuoterV2 `quoteExactInputSingle`; chọn pool theo **net sau gas** (§61) |
//! | [`simulate`] | `argx/src/uniswap/simulate.ts` | phân loại revert (§108) + bất biến `value == 0` / một selector duy nhất |
//!
//! Bất biến của cả module: **không** ký, **không** phát, **không** đọc `PRIVATE_KEY`. Mọi thứ ở đây là
//! hàm THUẦN hoặc lời gọi ĐỌC qua [`crate::chain::types::ChainReader`] (tiêm được) ⇒ test không cần mạng.

pub mod abis;
pub mod encode;
pub mod quoter;
pub mod simulate;

pub use abis::{SELECTOR_APPROVE, SELECTOR_EXACT_INPUT_SINGLE};
pub use encode::{SwapExpectation, SwapParams, TxRequest, VerifyResult};
