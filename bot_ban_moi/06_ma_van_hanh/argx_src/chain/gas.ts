import type { GasAssessment } from './types.js';

/**
 * Mô hình gas — ĐÃ ĐO THẬT, không phải hằng số đoán.
 *
 * Vì sao file này có nhiều hằng số đến vậy:
 *
 * `QuoterV2.gasEstimate` (94.169 cho pool 0.05%) KHÔNG phải chi phí thật của một tx: nó là gas của lần
 * MÔ PHỎNG lời gọi quote — thiếu **gas nội tại của tx** (21.000), **calldata** (Arbitrum tính gas cho byte
 * calldata) và **overhead của router + transfer ERC-20**. Đo trên 6 tx `SwapRouter02` THẬT trên Arbitrum
 * (`build/probe/probe_l1_fee2.mjs`, 2026-10-11): `gasUsed` = **127.250 – 151.229** ⇒ cao hơn số quote
 * **+35% … +60%**. Vì vậy có `TX_INTRINSIC_GAS_UNITS` + `TX_OVERHEAD_GAS_UNITS`.
 *
 * Thêm nữa, Arbitrum (Nitro) thu **phí L1 data fee** TRẢ THÊM bằng ETH:
 * `phí L1 = receipt.gasUsedForL1 x L1 base fee`. Đo được `gasUsedForL1` ≈ **552** gas/swap. Ở L1 base fee
 * hiện tại (0,0021 gwei) phí này chỉ ~0,04% của phí L2 — nhưng nó tỉ lệ THUẬN với L1 base fee, nên ở mức
 * L1 ~10 gwei (bình thường hơn) nó đã **xấp xỉ hoặc vượt** phí L2. Coi nó bằng 0 là sai; coi nó là hằng số
 * cũng sai — nên nó là một THAM SỐ (`GasParams.l1BaseFeeWei`) do tầng gọi đọc từ chain.
 *
 * Bản trước để `MEASURED_SWAP_GAS_UNITS = 96.318` (số của pool 0.01%) và dán nhãn sai cho các hằng số —
 * xem SPEC_CONFLICTS (mục B11 của review P4): dùng số lớn hơn thì "an toàn" nhưng TÀI LIỆU SAI, và cái sai
 * đó che mất việc thiếu phí L1.
 */

/** `QuoterV2.gasEstimate` cho pool USD₮0/WETH **0.05%** — pool đang dùng (đo 2026-10-07). */
export const QUOTE_GAS_ESTIMATE_0P05 = 94_169n;
/** `QuoterV2.gasEstimate` cho pool **0.01%**: 158.722 gas/swap (+65% — lý do KHÔNG dùng pool đó ở vốn nhỏ). */
export const QUOTE_GAS_ESTIMATE_0P01 = 158_722n;

/** Bí danh tương thích (các bảng §61/§105 dùng số này): mức DỰ TRỮ, xem `RESERVE_SWAP_GAS_UNITS`. */
export const MEASURED_SWAP_GAS_UNITS = 96_318n;

/**
 * Số gas dùng cho các BẢNG DỰ TRỮ/backtest (§22, §61, §105).
 *
 * 96.318 là con số **đã công bố** trong bảng §61 (spec **dòng 2016**, gắn cho pool 0.05% — pool đang dùng)
 * và là con số đứng sau mọi bảng §61/§105 đang lưu hành ⇒ GIỮ NGUYÊN giá trị để tài liệu không lệch.
 *
 * Điểm còn phải đối chiếu (không sửa lẻ ở code): số đo hiện tại của `QuoterV2` cho pool đó là **94.169**
 * (`QUOTE_GAS_ESTIMATE_0P05`) — tức §61 đang dùng một số cao hơn số quote hiện hành. Việc cập nhật số của
 * §61 phải là một lần sửa TÀI LIỆU có chủ ý (kèm đo lại), không phải đổi hằng số trong code.
 *
 * ⚠️ Nhãn "số của pool 0.01%" mà một bản trước gán cho hằng số này là **SAI** (§61 gắn 96.318 cho 0.05%) —
 * bot review `deleg_72488d8e` bắt được; xem `argx/PHASE_REPORT_P6.md` §9 mục R5.
 */
export const RESERVE_SWAP_GAS_UNITS = 96_318n;

/** Gas nội tại của MỌI tx (không phụ thuộc pool) — số quote KHÔNG bao gồm phần này. */
export const TX_INTRINSIC_GAS_UNITS = 21_000n;

/**
 * Overhead thêm của một tx swap thật (calldata + router + transfer) so với số quote.
 * Nguồn: 6 tx `SwapRouter02` thật, `gasUsed` 127.250–151.229 so với quote 94.169 ⇒ chênh **33.000–57.000**.
 * Lấy 45.000 là mức **BẢO THỦ cho DỰ TRỮ** (thiên về an toàn). Cổng kinh tế vẫn dùng số quote THẬT của
 * từng lệnh, không dùng hằng số này.
 */
export const TX_OVERHEAD_GAS_UNITS = 45_000n;

/** `receipt.gasUsedForL1` đo được trên tx SwapRouter02 thật (trung vị của 6 tx). */
export const L1_GAS_UNITS_PER_SWAP = 552n;

export interface GasParams {
  readonly nativeEthWei: bigint;
  readonly gasPriceWei: bigint;
  readonly ethUsd: number;
  readonly txCount: number;
  readonly multiplier: number;
  /** Số gas MỘT swap đã đo/được quote. Mặc định: số quote của pool đang dùng. */
  readonly gasUnits?: bigint;
  /** Overhead tx thật (mặc định `TX_OVERHEAD_GAS_UNITS`). Truyền `0n` để tắt (test đối chiếu). */
  readonly txOverheadGasUnits?: bigint;
  /** L1 base fee (wei) đọc từ ArbGasInfo. CÓ mặt thì phí L1 được ĐẾM; thiếu thì ước lượng là CẬN DƯỚI. */
  readonly l1BaseFeeWei?: bigint;
  /** `gasUsedForL1` một swap (mặc định `L1_GAS_UNITS_PER_SWAP`). */
  readonly l1GasUnits?: bigint;
}

/** Chi phí gas L2 của một tx, quy ra USD. */
export function gasPerSwapUsd(gasUnits: bigint, gasPriceWei: bigint, ethUsd: number): number {
  const wei = gasUnits * gasPriceWei;
  return (Number(wei) / 1e18) * ethUsd;
}

/**
 * Phí L1 data fee (Arbitrum Nitro), quy ra USD: `gasUsedForL1 x L1 base fee`.
 * Đây là ETH THẬT phải trả THÊM cho mỗi tx, không phải khoản tượng trưng.
 */
export function l1FeeUsd(l1GasUnits: bigint, l1BaseFeeWei: bigint, ethUsd: number): number {
  const wei = l1GasUnits * l1BaseFeeWei;
  return (Number(wei) / 1e18) * ethUsd;
}

/** Chi phí THẬT của một swap = L2 (quote + overhead) + L1 (khi biết L1 base fee). */
export function swapCostUsd(p: {
  readonly quoteGasUnits: bigint;
  readonly gasPriceWei: bigint;
  readonly ethUsd: number;
  readonly txOverheadGasUnits?: bigint;
  readonly l1BaseFeeWei?: bigint;
  readonly l1GasUnits?: bigint;
}): number {
  const l2 = gasPerSwapUsd(p.quoteGasUnits + (p.txOverheadGasUnits ?? TX_OVERHEAD_GAS_UNITS), p.gasPriceWei, p.ethUsd);
  if (p.l1BaseFeeWei === undefined) return l2;
  return l2 + l1FeeUsd(p.l1GasUnits ?? L1_GAS_UNITS_PER_SWAP, p.l1BaseFeeWei, p.ethUsd);
}

/**
 * Dự trữ gas theo §22: GAS_RESERVE_TX_COUNT x chi phí 1 swap x GAS_RESERVE_MULTIPLIER.
 * Thiếu -> GAS_STARVED: KHÔNG giao dịch, KHÔNG cố đổi token lấy gas (§23, §138).
 *
 * Chi phí 1 swap = **số quote + overhead tx thật** (+ phí L1 khi `l1BaseFeeWei` được truyền).
 * Truyền số: dùng đúng MỘT cách tính (`swapCostUsd`) cho cả dự trữ lẫn báo cáo — không có bản thứ hai.
 */
export function assessGas(p: GasParams): GasAssessment {
  if (p.txCount < 1) throw new Error('GAS_RESERVE_TX_COUNT phải >= 1');
  if (p.multiplier < 1) throw new Error('GAS_RESERVE_MULTIPLIER phải >= 1');
  const perSwap = swapCostUsd({
    quoteGasUnits: p.gasUnits ?? MEASURED_SWAP_GAS_UNITS,
    gasPriceWei: p.gasPriceWei,
    ethUsd: p.ethUsd,
    ...(p.txOverheadGasUnits === undefined ? {} : { txOverheadGasUnits: p.txOverheadGasUnits }),
    ...(p.l1BaseFeeWei === undefined ? {} : { l1BaseFeeWei: p.l1BaseFeeWei }),
    ...(p.l1GasUnits === undefined ? {} : { l1GasUnits: p.l1GasUnits })
  });
  const reserveUsd = perSwap * p.txCount * p.multiplier;
  const haveUsd = (Number(p.nativeEthWei) / 1e18) * p.ethUsd;
  const ready = haveUsd >= reserveUsd;
  return {
    gasPerSwapUsd: perSwap,
    reserveUsd,
    haveUsd,
    ready,
    reason: ready ? null : 'GAS_STARVED'
  };
}
