//! # `engine` — lõi THUẦN của ATH Bot (Rust)
//!
//! Crate này là nơi chứa TOÀN BỘ quyết định của bot (chỗ ra tiền) và **không** tự làm I/O mạng,
//! **không** ký giao dịch, **không** in bí mật. Tầng EVM (Alloy) chỉ được thêm vào ở P9-3.
//!
//! ## Bản đồ module
//!
//! | module | trạng thái | nguồn đối chiếu (oracle TS) | pha |
//! |---|---|---|---|
//! | [`config`] | ✅ P9-0 | `argx/src/config/schema.ts`, `argx/src/dashboard/gate.ts` | P9-0 |
//! | [`db`] | ✅ P9-0 (khung) | `argx/src/db/db.ts` (§87/§120 — schema sẽ port NGUYÊN) | P9-2 |
//! | [`regime`] | ✅ P9-1 | `argx/src/regime/engine.ts` (§31-39, §100/§5148) | P9-1 |
//! | [`features`] | ✅ P9-1 | `argx/src/strategy/features.ts` (§28-39) | P9-1 |
//! | [`grid`] | ✅ P9-1 | `argx/src/strategy/grid.ts` (§28-30) | P9-1 |
//! | [`exits`] | ✅ P9-1 | `argx/src/strategy/exits.ts` (Part D, §85-86, §99, §108) | P9-1 |
//! | [`economics`] | ✅ P9-1 | `argx/src/strategy/economics.ts` (§59/§61/§62/§63/**§65**) | P9-1 |
//! | [`capital`] | ✅ P9-1 | `argx/src/strategy/capital.ts` (§42-44, D11) | P9-1 |
//! | [`tier`] | ✅ P9-1 | `argx/src/tiers/tier.ts` (Part J.2/J.5) + **§C12.2 hướng (A)** | P9-1 |
//! | `gates` (§68), `pipeline` (§128), `breaker` (§89-92), `recovery` (§88/§121-123),
//! | `error_codes` (§108), `gas` (§63), `cycle` (tiêu thụ tier Part J.5/C12.2) | ✅ P9-2 | `argx/src/engine/{gates,pipeline,breaker,recovery}.ts`, `argx/src/executor/exitRetry.ts` | P9-2 |
//! | `chain` (Alloy: QuoterV2 + SwapRouter02) | ⏳ | `argx/src/chain/**` | P9-3 |
//!
//! Ghi chú về "`mod.rs`": Rust 2018+ **không** dùng `mod.rs` ở gốc crate — `lib.rs` CHÍNH LÀ bộ mục lục
//! module; một file `engine/src/mod.rs` không được khai báo `mod` sẽ không bao giờ biên dịch (file chết).
//! Vì vậy 7 module của P9-1 được khai báo ngay dưới đây.
//!
//! ## Bất biến của giai đoạn P9-0
//! - `PRIVATE_KEY` **chỉ được ĐỌC để kiểm tra rỗng**, không bao giờ được trả ra khỏi hàm cấu hình
//!   (xem [`config::RuntimeConfig::private_key_present`]).
//! - Mọi hàm ở đây phải **thuần** để test được không cần mạng/cổng/đồng hồ thật.

pub mod breaker;
pub mod capital;
pub mod chain;
pub mod config;
pub mod cycle;
pub mod cycle_runner;
pub mod db;
pub mod economics;
pub mod error_codes;
pub mod exits;
pub mod features;
pub mod gas;
pub mod gates;
pub mod grid;
pub mod harness_p9_5;
pub mod kill_switch;
pub mod paper_runner;
pub mod pipeline;
pub mod recovery;
pub mod regime;
pub mod tier;
pub mod uniswap;

/// Phiên bản lõi (đi kèm log khởi động; `/health` sẽ dùng ở P9-4).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Địa chỉ EVM (20 byte).
///
/// P9-2 dùng TẠM `String` (chưa có tầng EVM ⇒ chưa có kiểu thật); **P9-3 thay bằng
/// `alloy::primitives::Address`** — kiểu 20 byte có kiểm định dạng ở thời điểm biên dịch, so sánh/`Hash`
/// chuẩn, và `Display` cho dạng EIP-55 checksum. Từ đây, địa chỉ không còn là "chuỗi có thể gõ sai".
pub use alloy::primitives::Address;

#[cfg(all(windows, target_env = "gnu"))]
#[no_mangle]
pub unsafe extern "C" fn nanosleep64(
    req: *const std::ffi::c_void,
    rem: *mut std::ffi::c_void,
) -> std::ffi::c_int {
    extern "C" {
        fn nanosleep(req: *const std::ffi::c_void, rem: *mut std::ffi::c_void) -> std::ffi::c_int;
    }
    nanosleep(req, rem)
}
