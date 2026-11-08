/**
 * ABI dùng cho tuyến local (E1-E4). Địa chỉ KHÔNG nằm ở đây — chúng ở config/allowlist.arbitrum.json
 * (Rule 5 / §171: không bao giờ dán địa chỉ vào mã).
 */
import { parseAbi } from 'viem';

/** QuoterV2 — đọc giá. Trả về amountOut + gas ước lượng + số tick đã vượt. */
export const QUOTER_V2_ABI = parseAbi([
  'function quoteExactInputSingle((address tokenIn, address tokenOut, uint256 amountIn, uint24 fee, uint160 sqrtPriceLimitX96) params) returns (uint256 amountOut, uint160 sqrtPriceX96After, uint32 initializedTicksCrossed, uint256 gasEstimate)'
]);

/** Kiểu trả về của QuoterV2 (dùng để GIẢI MÃ OUTPUT của eth_call — dữ liệu này không có selector). */
export const QUOTER_V2_OUTPUTS = [
  { type: 'uint256' }, // amountOut
  { type: 'uint160' }, // sqrtPriceX96After
  { type: 'uint32' },  // initializedTicksCrossed
  { type: 'uint256' }  // gasEstimate
] as const;

/** UniswapV3Factory — tìm pool theo (token0, token1, fee). */
export const V3_FACTORY_ABI = parseAbi([
  'function getPool(address tokenA, address tokenB, uint24 fee) view returns (address pool)'
]);

/** UniswapV3Pool — chỉ đọc những gì cần để quyết định pool có dùng được không. */
export const V3_POOL_ABI = parseAbi([
  'function liquidity() view returns (uint128)',
  'function fee() view returns (uint24)',
  'function token0() view returns (address)',
  'function token1() view returns (address)',
  'function slot0() view returns (uint160 sqrtPriceX96, int24 tick, uint16 observationIndex, uint16 observationCardinality, uint16 observationCardinalityNext, uint8 feeProtocol, bool unlocked)'
]);

/** SwapRouter02 — exactInputSingle (một hop). Selector được test golden-fixture khoá lại. */
export const SWAP_ROUTER_02_ABI = parseAbi([
  'function exactInputSingle((address tokenIn, address tokenOut, uint24 fee, address recipient, uint256 amountIn, uint256 amountOutMinimum, uint160 sqrtPriceLimitX96) params) payable returns (uint256 amountOut)'
]);

export const ERC20_ABI = parseAbi([
  'function approve(address spender, uint256 amount) returns (bool)',
  'function allowance(address owner, address spender) view returns (uint256)',
  'function balanceOf(address owner) view returns (uint256)'
]);

/** Selector mong đợi — hằng số được test khẳng định để không lặng lẽ đổi hàm. */
export const SELECTOR = {
  exactInputSingle: '0x04e45aaf',
  approve: '0x095ea7b3'
} as const;

/** Mã lý do khi một pool/fee tier không dùng được (§108: mọi từ chối có mã). */
export const POOL_REJECT = {
  NO_POOL: 'NO_POOL',
  ZERO_LIQUIDITY: 'ZERO_LIQUIDITY',
  QUOTE_REVERTED: 'QUOTE_REVERTED',
  BAD_AMOUNT: 'BAD_AMOUNT'
} as const;

export const ZERO_ADDRESS = '0x0000000000000000000000000000000000000000' as const;
