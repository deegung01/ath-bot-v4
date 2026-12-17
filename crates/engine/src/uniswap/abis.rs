//! ABI của tuyến local (E1–E4). Port từ `argx/src/uniswap/abis.ts`.
//!
//! Địa chỉ **KHÔNG** nằm ở đây — chúng ở allowlist (Rule 5 / §171: không bao giờ dán địa chỉ vào mã).
//! File này chỉ có kiểu + selector + mã lý do từ chối.
//!
//! Vì sao dùng `sol!` của Alloy thay vì tự ráp byte như bản tạm của P9-2: `sol!` sinh bộ mã hoá theo
//! ĐÚNG chuẩn ABI, và — quan trọng hơn — cho phép **giải mã lại** calldata bằng một đường ĐỘC LẬP với
//! đường mã hoá. §E4 đòi: "trước khi ký, calldata được GIẢI MÃ và kiểm lại với ý định". Nếu giải mã
//! dùng chung mã nguồn với mã hoá thì phép kiểm không bắt được lỗi ghi sai ô (test có răng mất răng).

use alloy::sol;

sol! {
    /// Tham số của `QuoterV2.quoteExactInputSingle` — **thứ tự trường KHÁC** `exactInputSingle`
    /// (`amountIn` đứng thứ 3, `fee` thứ 4). Đổi thứ tự = quote sai chỗ (đọc đúng abis.ts).
    #[derive(Debug)]
    struct QuoteExactInputSingleParams {
        address tokenIn;
        address tokenOut;
        uint256 amountIn;
        uint24 fee;
        uint160 sqrtPriceLimitX96;
    }

    /// `QuoterV2.quoteExactInputSingle` — ĐỌC giá, không cần khoá API (E1).
    /// Trả về `amountOut` + giá sau + số tick vượt + **gas ước lượng (KHÔNG phải chi phí tx thật)**.
    #[derive(Debug)]
    function quoteExactInputSingle(QuoteExactInputSingleParams params)
        returns (uint256 amountOut, uint160 sqrtPriceX96After, uint32 initializedTicksCrossed, uint256 gasEstimate);

    /// `UniswapV3Factory.getPool` — tìm pool theo (tokenA, tokenB, fee). Trả `address(0)` nếu không có.
    #[derive(Debug)]
    function getPool(address tokenA, address tokenB, uint24 fee) external view returns (address pool);

    /// `UniswapV3Pool.liquidity()` — chỉ đọc để quyết định pool có dùng được không.
    #[derive(Debug)]
    function liquidity() external view returns (uint128);

    /// Struct tham số của `SwapRouter02.exactInputSingle` — 7 trường, **KHÔNG** có `deadline`
    /// (khác SwapRouter v2). Đây là struct khoá bởi fixture vàng byte-identical.
    #[derive(Debug)]
    struct ExactInputSingleParams {
        address tokenIn;
        address tokenOut;
        uint24 fee;
        address recipient;
        uint256 amountIn;
        uint256 amountOutMinimum;
        uint160 sqrtPriceLimitX96;
    }

    /// `SwapRouter02.exactInputSingle` — MỘT hop, MỘT selector (E4). `payable` nhưng `value` phải == 0.
    #[derive(Debug)]
    function exactInputSingle(ExactInputSingleParams params) payable returns (uint256 amountOut);

    /// ERC-20 — approve TRỰC TIẾP cho router (E3: KHÔNG Permit2, KHÔNG chữ ký EIP-712 mỗi quote).
    #[derive(Debug)]
    function approve(address spender, uint256 amount) external returns (bool);

    #[derive(Debug)]
    function allowance(address owner, address spender) external view returns (uint256);

    #[derive(Debug)]
    function balanceOf(address owner) external view returns (uint256);

    #[derive(Debug)]
    function decimals() external view returns (uint8);

    #[derive(Debug)]
    function symbol() external view returns (string);
}

/// Selector mong đợi — hằng số được test khẳng định để không lặng lẽ đổi hàm (E4).
pub const SELECTOR_EXACT_INPUT_SINGLE: [u8; 4] = [0x04, 0xe4, 0x5a, 0xaf];
/// `approve(address,uint256)`.
pub const SELECTOR_APPROVE: [u8; 4] = [0x09, 0x5e, 0xa7, 0xb3];

/// Chuỗi selector dạng `0x…` (log/detail đọc được bằng grep), khớp `SELECTOR` của bản TS.
pub const SELECTOR_EXACT_INPUT_SINGLE_HEX: &str = "0x04e45aaf";
pub const SELECTOR_APPROVE_HEX: &str = "0x095ea7b3";

/// Mã lý do khi một pool/fee tier không dùng được (§108: mọi từ chối có mã). Port `POOL_REJECT`.
pub mod pool_reject {
    pub const NO_POOL: &str = "NO_POOL";
    pub const ZERO_LIQUIDITY: &str = "ZERO_LIQUIDITY";
    pub const QUOTE_REVERTED: &str = "QUOTE_REVERTED";
    pub const BAD_AMOUNT: &str = "BAD_AMOUNT";
}

/// Selector không dùng tới nhưng PHẢI tồn tại để test khoá giá trị (đối chiếu `SELECTOR` của TS).
#[cfg(test)]
mod tests {
    use super::*;
    use alloy::sol_types::SolCall;

    #[test]
    fn selector_khop_hang_so_da_khoa_cua_ban_ts() {
        // viem `encodeFunctionData(...).slice(0,10)` cho cùng hai hằng số này (argx/tests/encode.test.ts:14-24).
        let swap = exactInputSingleCall::SELECTOR;
        assert_eq!(
            swap, SELECTOR_EXACT_INPUT_SINGLE,
            "selector exactInputSingle phải là 0x04e45aaf"
        );
        let app = approveCall::SELECTOR;
        assert_eq!(app, SELECTOR_APPROVE, "selector approve phải là 0x095ea7b3");
        assert_eq!(SELECTOR_EXACT_INPUT_SINGLE_HEX, "0x04e45aaf");
        assert_eq!(SELECTOR_APPROVE_HEX, "0x095ea7b3");
    }
}
