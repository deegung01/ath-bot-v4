// probe_fee_tiers_25usd.mjs — CHỈ ĐỌC chain: các fee tier WETH/USDT0 trên Arbitrum có tồn tại không,
// thanh khoản bao nhiêu, và PHÍ VÒNG thật (fee + price impact) cho một lệnh $25 ở từng tier.
// Mục đích: trả lời "có đường rẻ hơn pool 5 bps không" ⇒ có đáng đổi ràng buộc chọn pool hay không.
//   cd build/probe && node probe_fee_tiers_25usd.mjs
import { createPublicClient, http, parseAbi, formatUnits, parseUnits } from 'viem';
import { arbitrum } from 'viem/chains';

const RPC = process.env.ARGX_RPC || 'https://arb1.arbitrum.io/rpc';
const client = createPublicClient({ chain: arbitrum, transport: http(RPC) });
const FACTORY = '0x1F98431c8aD98523631AE4a59f267346ea31F984';
const QUOTER = '0x61fFE014bA17989E743c5F6cB21bF9697530B21e';
const WETH = '0x82aF49447D8a07e3bd95BD0d56f35241523fBab1';
const USDT0 = '0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9';

const ABI_F = parseAbi(['function getPool(address,address,uint24) view returns (address)']);
const ABI_P = parseAbi(['function liquidity() view returns (uint128)', 'function fee() view returns (uint24)']);
const ABI_Q = [{
  name: 'quoteExactInputSingle', type: 'function', stateMutability: 'nonpayable',
  inputs: [{ name: 'params', type: 'tuple', components: [
    { name: 'tokenIn', type: 'address' }, { name: 'tokenOut', type: 'address' },
    { name: 'amountIn', type: 'uint256' }, { name: 'fee', type: 'uint24' },
    { name: 'sqrtPriceLimitX96', type: 'uint160' }] }],
  outputs: [{ name: 'amountOut', type: 'uint256' }, { name: 'sqrtPriceX96After', type: 'uint160' },
    { name: 'initializedTicksCrossed', type: 'uint32' }, { name: 'gasEstimate', type: 'uint256' }]
}];

const q = async (tin, tout, amt, fee) => {
  const r = await client.readContract({ address: QUOTER, abi: ABI_Q, functionName: 'quoteExactInputSingle',
    args: [{ tokenIn: tin, tokenOut: tout, amountIn: amt, fee, sqrtPriceLimitX96: 0n }] });
  return r[0];
};
const fmt = (v, d = 6) => Number(formatUnits(v, d)).toFixed(8);

const IN_USD = 25n * 10n ** 6n;   // 25 USDT0 (6 decimals)
const tiers = [100, 500, 3000, 10000];
console.log(`RPC: ${RPC}\nLệnh đo: $25 (USDT0 → WETH → USDT0) · CHỈ ĐỌC\n`);
const out = [];
for (const fee of tiers) {
  try {
    const pool = await client.readContract({ address: FACTORY, abi: ABI_F, functionName: 'getPool', args: [WETH, USDT0, fee] });
    if (pool === '0x0000000000000000000000000000000000000000') { console.log(`fee ${String(fee).padStart(5)} → KHÔNG có pool`); continue; }
    const [liq, feeOn] = await Promise.all([
      client.readContract({ address: pool, abi: ABI_P, functionName: 'liquidity' }),
      client.readContract({ address: pool, abi: ABI_P, functionName: 'fee' })
    ]);
    // vòng: USDT0 -> WETH -> USDT0
    const wethOut = await q(USDT0, WETH, IN_USD, fee);
    const usdtBack = await q(WETH, USDT0, wethOut, fee);
    const costBps = Number((IN_USD - usdtBack) * 1_000_000n / IN_USD) / 100;   // bps, 2 chữ số thập phân
    console.log(`fee ${String(fee).padStart(5)} (${(fee/1e4).toFixed(2)} bps/chiều) · pool ${pool}`);
    console.log(`        liquidity() = ${liq}  ·  ${IN_USD / 10n ** 6n}$ → ${fmt(wethOut, 18)} WETH → ${fmt(usdtBack)} USDT0`);
    console.log(`        ⇒ PHÍ VÒNG thật (2×fee + impact) = ${costBps.toFixed(2)} bps\n`);
    out.push({ fee, pool, liq: liq.toString(), costBps });
  } catch (e) {
    console.log(`fee ${fee} → LỖI đọc: ${String(e).slice(0, 120)}\n`);
  }
}
if (out.length) {
  const best = out.reduce((a, b) => (a.costBps <= b.costBps ? a : b));
  console.log(`=== RẺ NHẤT cho $25: fee=${best.fee} · phí vòng ${best.costBps.toFixed(2)} bps · pool ${best.pool} · liquidity ${best.liq}`);
  const c500 = out.find(o => o.fee === 500);
  if (c500) console.log(`    so với pool 500 (đang dùng, ${c500.costBps.toFixed(2)} bps) ⇒ tiết kiệm ${(c500.costBps - best.costBps).toFixed(2)} bps/vòng lệnh`);
}
