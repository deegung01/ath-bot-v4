/**
 * Vòng RETRY + BACKOFF + ALERT cho lệnh thoát bảo vệ (PROTECTIVE_EXIT).
 *
 * Spec là thẩm quyền cho file này:
 *  - **Part D, dòng 5128** — hàng `Feed vs quote deviation`: với PROTECTIVE trần được NỚI ("cap x3");
 *    *vượt trần nới ⇒ `retry with backoff + alert, never silently give up`*.
 *  - **§49, dòng 1776** — sau `MAX_REQUOTES_PER_INTENT` lần hỏng: HOLD với ENTRY, **retry có backoff + alert
 *    với PROTECTIVE_EXIT** (⇒ tổng số lần thử = MAX_REQUOTES_PER_INTENT + 1).
 *  - **§89, dòng 2657** — breaker lớp OPERATIONAL: *"PROTECTIVE exits keep retrying with backoff"*.
 *  - **§109/§147/§165 (dòng 3220 "Do NOT retry a broadcast transaction blindly", 3981, 4247)** — **không bao
 *    giờ retry mù một tx đã phát**; có backoff, jitter và trần số lần thử để không thành "request storm".
 *  - **§146 (dòng 3968-3977)** — biên lai `reverted` ⇒ *"classify TX_REVERT / do not blindly retry /
 *    evaluate circuit breaker"*; pipeline trả `TX_REVERTED` và mã này CẤM retry + có chuông ở đây.
 *
 * Bốn bất biến khoá lại bằng test:
 *  1. **Chỉ PROTECTIVE_EXIT** mới có vòng lặp. TRAIL giữ trần đầy đủ và không retry (Part D chỉ cho
 *     PROTECTIVE cột "cap x3 … retry").
 *  2. **Chỉ retry mã lỗi thoáng qua** (quote/giá/thanh khoản/gas). Mã có nghĩa "có thể đã ghi ra chain" hoặc
 *     "thế giới không nhất quán" (UNKNOWN_TX_STATE, PENDING_TX_EXISTS, DUPLICATE_INTENT, BALANCE_MISMATCH,
 *     breaker INTEGRITY…) ⇒ **dừng ngay, không chờ, không thử lại** — retry lúc đó chính là retry mù.
 *     R3: KHÔNG mã nào được nằm ngoài cả hai danh sách (trước đây `PRICE_IMPACT_TOO_HIGH`/`ZERO_LIQUIDITY`
 *     rơi vào vùng mơ hồ ⇒ bỏ cuộc im lặng); test quét thẳng `gates.ts`+`pipeline.ts` để giữ điều đó.
 *  3. **Cạn số lần thử ⇒ LUÔN phát alert** kèm mã cuối cùng. Không có nhánh im lặng nào.
 *  4. **KHÔNG BAO GIỜ thử lại sau khi ĐÃ GHI ra chain** (R2 — §109 dòng 3214, §147 dòng 3981
 *     "do not retry a broadcast transaction blindly"): `AttemptResult.wrote` (lấy từ
 *     `PipelineResult.broadcasts > 0`) bật ⇒ dừng NGAY, không chờ, và alert `critical` để người vận hành
 *     biết lệnh thoát này **đã phần nào ra chain** (tx approve ở bước 12 nằm TRƯỚC mô phỏng bước 17 và cổng
 *     cuối bước 18 — nó LÀ một tx đã phát: nonce mới + gas thật). Chỉ cắt bớt danh sách mã là KHÔNG đủ.
 *
 * Thuần & tất định: đồng hồ, `sleep`, `random`, `alert` đều TIÊM vào (`RetryDeps`) — test không cần chờ thật.
 */
import type { TradeIntent } from '../engine/pipeline.js';
import type { Logger } from '../log/logger.js';

export type AlertLevel = 'warn' | 'critical';

export interface Alert {
  readonly level: AlertLevel;
  readonly code: string;
  readonly message: string;
  readonly atMs: number;
  readonly intentId: string;
  /** Số lần đã THỬ khi phát alert (1-based). */
  readonly attempt: number;
  readonly maxAttempts: number;
  /** Các khoảng trễ đã chờ giữa các lần thử (ms) — bằng chứng "có backoff", không spam. */
  readonly delaysMs: readonly number[];
}

export type AlertSink = (a: Alert) => void;

/**
 * Mã lỗi **THOÁNG QUA** — thử lại có ý nghĩa vì chúng phụ thuộc trạng thái thị trường/chain tại thời điểm gọi.
 * Danh sách này là danh sách TRẮNG: mã không nằm trong đây (kể cả mã chưa biết) KHÔNG được retry.
 *
 * R3 (P7): mọi mã trong từ vựng của `gates.ts`/`pipeline.ts` phải nằm trong danh sách này HOẶC
 * `NEVER_RETRY_CODES` — test "phủ hết từ vựng mã lỗi" quét thẳng hai file nguồn và ĐỎ nếu ai thêm mã mới
 * mà quên phân loại.
 */
export const RETRYABLE_EXIT_CODES: ReadonlySet<string> = new Set([
  'FEED_QUOTE_DEVIATION', // Part D dòng 5128 — lý do tồn tại của cả vòng lặp này
  'STALE_QUOTE', // §49: quote quá tuổi -> re-quote là đúng thuốc
  'QUOTE_ERROR', // quoter trả lỗi tạm thời / amountOut=0 cho lần gọi này
  'NO_POOL', // chưa chọn được pool ở lần này (RPC/độ sâu) -> lượt sau có thể có
  'PRICE_IMPACT_TOO_HIGH', // R3: vượt trần NỚI của PROTECTIVE là trạng thái thị trường TẠM THỜI — re-quote
  'ZERO_LIQUIDITY', // R3: liquidity đọc về 0 (chain/RPC hụt) -> re-quote; thanh khoản thật luôn > 0
  'GAS_STARVED', // hết ETH trả phí: ví có thể vừa được nạp; thoát vị thế vẫn là ưu tiên (Part D)
  'GAS_TOO_EXPENSIVE', // (exit dùng `gasReserveOk` nên lệnh thoát không sinh mã này; giữ cho đường khác)
  'SIMULATION_FAILED', // mô phỏng revert vì trạng thái pool/override tạm thời -> re-quote rồi thử lại
  // ─── B2 (P7): mã do tầng PORT trả về ───
  // `pipeline.ts` chuyển tiếp NGUYÊN VĂN `sim.code` (`src/uniswap/simulate.ts` — `classifyRevert`) vào
  // `reason.code` của lệnh thoát ở bước 17. Trước B2, lớp mã này KHÔNG nằm trong bất kỳ danh sách nào và cũng
  // không bị phép quét nhìn thấy ⇒ lệnh thoát "bỏ cuộc im lặng" (1 lần thử, 0 alert — probe B của review P7).
  // Mô phỏng cục bộ là eth_call: KHÔNG tiêu gas, nên thử lại là rẻ và đúng cho các mã mang tính trạng thái
  // thị trường/tạm thời; hết lượt vẫn luôn có chuông `critical`.
  'EXECUTION_REVERTED', // revert chung chung của router/pool -> re-quote rồi thử lại (cùng họ SIMULATION_FAILED)
  'UNKNOWN_REVERT', // revert KHÔNG nhận diện được: chưa biết nguyên nhân ⇒ retry có trần + hết lượt là có chuông
  'SLIPPAGE_TOO_TIGHT', // "Too little received": giá chạy trong lúc gọi -> re-quote (§49)
  'SQUARE_ROOT_PRICE_LIMIT_REACHED', // pool chạm biên giá (như ZERO_LIQUIDITY: trạng thái thị trường tạm thời)
  'GAS_LIMIT', // ước lượng gas hụt cho lần gọi này -> lượt sau có thể đủ (cùng họ GAS_STARVED)
  'INSUFFICIENT_NATIVE_FOR_GAS', // ví có thể vừa được nạp ETH trả phí (lệnh thoát vẫn là ưu tiên — Part D)
  'QUOTE_REVERTED' // `POOL_REJECT` của quoter (`src/uniswap/abis.ts`): eth_call quoter revert -> gọi lại
]);

/**
 * Mã lỗi **CẤM retry** — nơi khai TƯỜNG MINH mọi mã mà một lần thử có thể trả về mà KHÔNG được thử lại:
 *  (a) "có thể đã ghi ra chain" / "thế giới không nhất quán" (§89 lớp INTEGRITY) ⇒ dừng ngay VÀ rung chuông
 *      (`ALERT_ON_STOP_CODES`);
 *  (b) lỗi CẤU TRÚC / TẤT ĐỊNH (cấu hình sai, calldata sai, thiếu trần…) ⇒ dừng là đủ, không ồn;
 *  (c) mã chỉ sinh ở đường ENTRY/TARGET — khai ở đây để KHÔNG mã nào nằm ngoài mọi danh sách (một mã ở vùng
 *      mơ hồ = một nhánh bỏ cuộc im lặng).
 */
export const NEVER_RETRY_CODES: ReadonlySet<string> = new Set([
  // (a) có thể đã ghi ra chain / thế giới không nhất quán — §109 dòng 3220, §147 dòng 3981, §89
  'UNKNOWN_TX_STATE',
  'PENDING_TX_EXISTS',
  'DUPLICATE_INTENT',
  'BALANCE_MISMATCH',
  'CIRCUIT_BREAKER_INTEGRITY',
  // F3 (P7 — §147 dòng 3986-3988 "detect pending transaction / reconcile nonce / do not duplicate"): `broadcast`
  // NÉM lỗi (RPC timeout SAU khi đã gửi) ⇒ "tx CÓ THỂ đã ra chain" — pipeline coi như ĐÃ GHI, giữ nonce trong
  // làn. Thử lại = phát một tx MỚI trên cùng nonce ⇒ có thể tạo HAI tx hợp lệ cho một lệnh (đốt tiền, hoặc
  // lệch trạng thái vị thế). Lớp `wrote` (broadcasts > 0) đã chặn trước ở hầu hết đường; mã này là lớp thứ hai
  // cho mọi đường khác của chính mã này.
  'BROADCAST_UNCERTAIN',
  // R3: với PROTECTIVE/TRAIL, `breakerBlocks` chỉ trả true khi breaker là INTEGRITY (§89: "block ALL trading
  // including exits … Do NOT auto-sell", cần operator reset) ⇒ TUYỆT ĐỐI không retry. Lớp OPERATIONAL KHÔNG
  // sinh mã này cho lệnh thoát (exit vẫn chạy ⇒ vòng lặp vẫn retry đúng như §89 dòng 2657 yêu cầu).
  'CIRCUIT_BREAKER',
  // ví không có token mà chiến lược TƯỞNG là đang giữ = lệch tồn kho (họ §89 INTEGRITY) — người phải xem
  'INSUFFICIENT_INVENTORY',
  // P7-G (§87 bước 6 + Rule 4): `inventoryRaw` KHÔNG có khoá cho token vào (tra theo ĐỊA CHỈ lowercase).
  // Đây là lỗi KHOÁ/DANH TÍNH của tầng gọi — KHÔNG được mặc định 0 (mặc định 0 = "ví không có token"
  // ⇒ mọi SELL chết, vị thế không thoát được). Thử lại chỉ lặp y hệt ⇒ cấm retry + rung chuông.
  'INVENTORY_KEY_MISSING',
  // C2 (P7 — §146 dòng 3968-3977: "do not blindly retry"; §109 dòng 3220: "Do NOT retry a broadcast
  // transaction blindly"): swap ĐÃ ra chain và ĐÃ revert. Nonce đã tiêu, gas đã mất, và NGUYÊN NHÂN revert
  // (allowance/slippage/thanh khoản) chưa được sửa ⇒ thử lại chỉ phát thêm một tx MỚI (nonce mới + gas thật).
  // Thuộc họ "có thể đã ghi ra chain": người vận hành phải xem vị thế còn mở + lý do revert.
  'TX_REVERTED',
  'RECEIPT_PORT_MISSING',
  'RECONCILE_PORT_MISSING',
  'GATE_REJECTED', // mã TỔNG HỢP khi cổng từ chối mà không kèm mã: không nhận diện được ⇒ fail-loud
  // (b) lỗi cấu trúc / tất định — cùng đầu vào ⇒ cùng kết quả, retry vô nghĩa
  'MISSING_SIGN_BROADCAST',
  'NOT_AN_EOA',
  'TARGET_NOT_ALLOWED',
  'TOKEN_NOT_ALLOWED',
  'VALUE_NOT_ZERO',
  'INVALID_TX',
  'VERIFY_ENCODED_FAILED',
  'INVALID_INTENT',
  'SLIPPAGE_TOO_HIGH', // R3: cả hai vế đều lấy từ config (DEFAULT_/MAX_SLIPPAGE_BPS) ⇒ lỗi cấu hình
  'SIMULATION_NOT_RUN', // phase 'final' của lệnh thoát luôn có attempted=true ⇒ không chạm; vẫn khai
  'GATE_FAILED', // fallback khi `failed` rỗng (không chạm được) — khai để phủ kín từ vựng
  // R6/§59-§60: chính sách approve — việc của OPERATOR (chạy `cli approve`, nạp thêm vốn, sửa trần), retry
  // không giải quyết được gì và có thể tiêu gas thật.
  'APPROVAL_REQUIRED',
  'APPROVAL_TOO_EXPENSIVE',
  'APPROVAL_CAP_ZERO',
  // B1 (P7 — §60): trần approve NHỎ HƠN lượng của chính lệnh này (§60 chỉ cho re-approve khi vốn tăng, không
  // cho cắt dưới lượng một lệnh đã dựng) — người phải sửa trần/nạp vốn. Từ chối TRƯỚC khi ký/phát nên
  // `wrote=false`; nếu rơi vào đây thì retry chỉ lặp lại y hệt.
  'APPROVAL_CAP_TOO_LOW',
  // B1 lớp 2: approve ĐÃ ra chain nhưng allowance đọc LẠI vẫn thiếu (tx chưa mine / bị thay thế). Thử lại =
  // phát lại approve bằng nonce mới + gas thật (retry mù) trong khi nguyên nhân chưa được xác minh.
  'INSUFFICIENT_ALLOWANCE_AFTER_APPROVE',
  // C1: `approvalGasUnits` < 21 000 (intrinsic gas) ⇒ không thể ký approve hợp lệ — lỗi CẤU HÌNH của operator.
  'APPROVAL_GAS_UNITS_TOO_LOW',
  // B5 (P7 — §58 dòng 1946 "Then wait for confirmation before relying on the new allowance"): tx approve ĐÃ ra
  // chain và biên lai nói **REVERT** — nonce đã tiêu, gas đã mất, allowance KHÔNG được cấp. Thử lại = phát một
  // tx approve MỚI (nonce + gas thật) trong khi nguyên nhân revert chưa được xem xét (§109 dòng 3220,
  // §146 dòng 3975 "do not blindly retry"). Người vận hành phải xem biên lai trước.
  'APPROVAL_REVERTED',
  // B5: đã hỏi biên lai tới HẾT BIÊN mà CHƯA biết kết cục tx approve ⇒ tx **CÓ THỂ đang bay** (nonce bị GIỮ
  // trong làn ⇒ mọi lệnh mới bị `PENDING_TX_EXISTS` chặn, hàng `txs` giữ `PENDING`). Thử lại lúc này chính là
  // "phát lại mù" khi trạng thái chưa rõ — §147 dòng 3986-3988: *"detect pending transaction / reconcile nonce /
  // do not duplicate / resume after state known"*.
  'APPROVE_NOT_CONFIRMED',
  // (c) mã chỉ sinh ở đường ENTRY/TARGET (không thể xuất hiện cho PROTECTIVE_EXIT) — vẫn phân loại tường minh
  'REGIME_BLOCKED',
  'CAPITAL_TOO_LOW',
  'DAILY_LOSS_LIMIT',
  'COOLDOWN',
  'INSUFFICIENT_ECONOMIC_EDGE',
  'EXIT_NOT_READY',
  // ─── B2 (P7): mã của tầng PORT (`src/uniswap/simulate.ts`, `src/uniswap/abis.ts`) — trạng thái ví/chain
  // KHÔNG tự khỏi, thử lại chỉ lặp y hệt trong khi nonce/gas có thể đã tiêu. Người vận hành phải xem ⇒ chuông.
  'INSUFFICIENT_ALLOWANCE_OR_BALANCE', // revert "STF" (Safe Transfer From failed): allowance/số dư thiếu
  'NONCE_ERROR', // lệch nonce = "thế giới không nhất quán" (§89 INTEGRITY: nonce collision) ⇒ không tự thử lại
  'BAD_AMOUNT' // quoter từ chối chính LƯỢNG của lệnh (quá nhỏ/lớn cho pool) — lỗi tất định, không phải tạm thời
]);

/** Chỉ mã trong danh sách trắng mới được thử lại. Mọi thứ khác (kể cả `null`) = dừng. */
export function isRetryableExitCode(code: string | null | undefined): boolean {
  return typeof code === 'string' && RETRYABLE_EXIT_CODES.has(code);
}

/**
 * Dừng sớm vì mã NÀY thì **phải rung chuông**: chúng nghĩa là *"có thể đã ghi ra chain"*, *"thế giới không
 * nhất quán, chờ người sửa"* (§89: lớp INTEGRITY phải alert + cần operator reset), hoặc *"lệnh thoát không
 * gửi được vì lý do con người phải xử lý"* (thiếu approve, cấu hình chặn mọi lệnh thoát…). Các mã không-retry
 * còn lại (VALUE_NOT_ZERO, TARGET_NOT_ALLOWED, INVALID_TX…) là lỗi cấu trúc tất định — dừng là đủ, không ồn.
 *
 * R3: mã ở đây là con của `NEVER_RETRY_CODES` (test khoá bất biến đó) — thêm chuông KHÔNG có nghĩa là retry.
 */
export const ALERT_ON_STOP_CODES: ReadonlySet<string> = new Set([
  'UNKNOWN_TX_STATE',
  'PENDING_TX_EXISTS',
  'DUPLICATE_INTENT',
  'BALANCE_MISMATCH',
  'CIRCUIT_BREAKER_INTEGRITY',
  // F3 (§147 dòng 3986-3988): `broadcast` ném lỗi ⇒ KHÔNG BIẾT tx có ra chain hay không, nonce bị giữ trong
  // làn ⇒ mọi lệnh mới bị `PENDING_TX_EXISTS` chặn. Đây là tình trạng CHỈ NGƯỜI giải quyết được (đối chiếu
  // chain rồi `resync` làn) và là trạng thái chưa hoàn tất của một lệnh thoát ⇒ phải rung chuông.
  'BROADCAST_UNCERTAIN',
  // R3: breaker chỉ chặn được lệnh thoát khi là INTEGRITY (§89) ⇒ lệnh thoát chết mà không ai biết nếu im.
  'CIRCUIT_BREAKER',
  // R3/(review P6 F12): ví thiếu token mà chiến lược tưởng đang giữ = lệch tồn kho — cùng họ BALANCE_MISMATCH.
  'INSUFFICIENT_INVENTORY',
  // P7-G: thiếu KHOÁ tồn kho theo địa chỉ = tầng gọi dựng bản đồ sai §87/Rule 4 ⇒ lệnh thoát KHÔNG gửi
  // được vì lý do con người phải xử lý (sửa wiring); im lặng ở đây nghĩa là vị thế không thoát mà không ai biết.
  'INVENTORY_KEY_MISSING',
  'RECEIPT_PORT_MISSING',
  'RECONCILE_PORT_MISSING',
  // R3/(review P6 F2): cấu hình sai khiến MỌI lệnh thoát đều tắc (SLIPPAGE) hoặc cổng từ chối không rõ mã.
  'SLIPPAGE_TOO_HIGH',
  'GATE_REJECTED',
  // R6/§59-§60: approve là việc của operator (chạy `cli approve`, nạp vốn, sửa trần) — không tự làm được.
  'APPROVAL_REQUIRED',
  'APPROVAL_TOO_EXPENSIVE',
  'APPROVAL_CAP_ZERO',
  // C2 (§146): tx swap đã revert trên chain — vị thế GẦN NHƯ CHẮC CHẮN vẫn mở. Im lặng ở đây nghĩa là bot
  // tưởng đã thoát mà thực tế chưa: phải rung chuông để người xem biên lai + lý do revert.
  'TX_REVERTED',
  // B1: hai mã chặn approve của CHÍNH vòng này (trần §60 quá thấp / allowance không lên sau approve) —
  // người phải sửa trần hoặc xác minh tx approve; chuông để tình trạng "lệnh thoát không gửi được" không im.
  'APPROVAL_CAP_TOO_LOW',
  'INSUFFICIENT_ALLOWANCE_AFTER_APPROVE',
  'APPROVAL_GAS_UNITS_TOO_LOW',
  // B5 (P7): hai mã của bước **CHỜ XÁC NHẬN tx approve** — lệnh thoát KHÔNG gửi được và trạng thái tx approve
  // chưa rõ (revert / chưa biết) ⇒ im lặng nghĩa là vị thế không thoát được mà không ai biết.
  'APPROVAL_REVERTED',
  'APPROVE_NOT_CONFIRMED',
  // B2 (P7): mã của tầng PORT mà lệnh thoát KHÔNG thể tự vượt qua (allowance/số dư thiếu, lệch nonce, quoter
  // từ chối lượng) — im lặng ở đây nghĩa là vị thế không thoát được mà không ai biết.
  'INSUFFICIENT_ALLOWANCE_OR_BALANCE',
  'NONCE_ERROR',
  'BAD_AMOUNT'
]);

export interface RetryPolicy {
  /** TỔNG số lần thử (>= 1). Theo §49: MAX_REQUOTES_PER_INTENT + 1. */
  readonly maxAttempts: number;
  readonly baseDelayMs: number;
  readonly maxDelayMs: number;
  /** 0..1 — biên jitter ĐỐI XỨNG quanh giá trị DANH NGHĨA (§49 "symmetric jitter"): dải [n(1-r), n(1+r)]. */
  readonly jitterRatio: number;
}

/**
 * Dựng chính sách từ config §169. Không hardcode số nào trong module này (bài học B10: hằng số ma thuật
 * không lấy từ config là lỗi).
 */
export function retryPolicyFromConfig(c: {
  readonly maxRequotesPerIntent: number;
  readonly backoffMs: number;
  readonly backoffMaxMs: number;
  readonly jitterPct: number;
}): RetryPolicy {
  const maxAttempts = Math.max(1, Math.floor(c.maxRequotesPerIntent) + 1);
  const baseDelayMs = Math.max(0, Math.floor(c.backoffMs));
  const maxDelayMs = Math.max(baseDelayMs, Math.floor(c.backoffMaxMs));
  const jitterRatio = Math.min(1, Math.max(0, c.jitterPct / 100));
  return { maxAttempts, baseDelayMs, maxDelayMs, jitterRatio };
}

/**
 * Trễ của lần thử thứ `attemptNo` (1-based; lần ĐẦU không chờ gì). Tăng theo cấp số nhân rồi lấy trần
 * (`nominal`), sau đó rải jitter **ĐỐI XỨNG quanh `nominal`** — `[nominal x (1 - jitterRatio),
 * nominal x (1 + jitterRatio)]` — rồi **KẸP trần `maxDelayMs`**. Tất định khi `random` được tiêm.
 *
 * F5 (P7-I mục 3, §49 dòng 1776 "symmetric jitter"): bản cũ CHỈ rải về phía NGẮN hơn
 * (`[nominal x (1-r), nominal]`) ⇒ kỳ vọng 0,875x nominal (với r = 0,25) — lệch hẳn về phía ít chờ,
 * trái cả chữ "symmetric" lẫn ý nghĩa "spread" của jitter. Bản này có kỳ vọng = `nominal` và KHÔNG
 * bao giờ vượt `maxDelayMs` (kể cả `jitterRatio = 1`).
 */
export function backoffDelayMs(attemptNo: number, policy: RetryPolicy, random: () => number = Math.random): number {
  const exp = policy.baseDelayMs * 2 ** Math.max(0, attemptNo - 1);
  const nominal = Math.min(exp, policy.maxDelayMs);
  if (policy.jitterRatio <= 0) return nominal;
  const lo = nominal * (1 - policy.jitterRatio);
  const hi = nominal * (1 + policy.jitterRatio);
  const jittered = lo + (hi - lo) * random();
  return Math.round(Math.min(jittered, policy.maxDelayMs));
}

/**
 * Phát alert qua KÊNH BÁO ĐỘNG, **không** để lỗi của kênh phá vỡ logic giao dịch.
 *
 * F10 (P7-I mục 5): một `AlertSink` ném (vd ghi log lỗi đĩa/telegram chết) trước đây văng khỏi
 * `retryWithBackoff` ⇒ **mất luôn kết cục** của lệnh thoát (tầng trên không biết chuyện gì đã xảy ra
 * với vị thế). Kênh báo động là best-effort: lỗi được GHI NHẬN (`RetryOutcome.alertFailed`), KHÔNG nuốt
 * im lặng, nhưng KHÔNG thay đổi kết cục giao dịch (§89: lệnh thoát phải chạy tới cùng).
 */
function emitAlert(deps: RetryDeps, a: Alert): boolean {
  try {
    deps.alert(a);
    return true;
  } catch {
    return false;
  }
}

export interface RetryDeps {
  readonly sleep: (ms: number) => Promise<void>;
  readonly now: () => number;
  readonly alert: AlertSink;
  readonly random?: () => number;
}

export interface AttemptResult {
  readonly ok: boolean;
  readonly code: string | null;
  /**
   * R2: lần thử này **ĐÃ PHÁT ít nhất một tx ra chain** (`PipelineResult.broadcasts > 0`) — dù nó thành công
   * hay hỏng. Đây là tín hiệu CẤM retry (§109 dòng 3214 / §147 dòng 3981): một tx đã phát không được phát lại.
   */
  readonly wrote: boolean;
}

export type StopReason = 'ok' | 'non_retryable' | 'exhausted' | 'wrote';

export interface RetryOutcome {
  readonly ok: boolean;
  readonly code: string | null;
  readonly attempts: number;
  readonly delaysMs: readonly number[];
  /** true nếu CÓ alert được phát THÀNH CÔNG (dừng sớm vì mã nguy hiểm, dừng vì ĐÃ GHI, hoặc cạn lượt). */
  readonly alerted: boolean;
  /**
   * F10 (P7-I mục 5): alert ĐÃ ĐƯỢC THỬ nhưng KÊNH BÁO ĐỘNG ném lỗi ⇒ chuông không tới người vận hành.
   * Chỉ xuất hiện khi `true` (để không phá các so sánh `toEqual` cũ). Lỗi kênh KHÔNG làm hỏng kết cục
   * giao dịch — trường này là dấu vết để tầng trên biết mà thử kênh khác.
   */
  readonly alertFailed?: boolean;
  readonly stoppedBy: StopReason;
  /** R2: lần chạy này có tx nào ra chain không (ngoài vòng lặp này KHÔNG được phát lại gì nữa). */
  readonly wrote: boolean;
}

/**
 * Chạy `attempt(n)` tối đa `policy.maxAttempts` lần, chờ `backoffDelayMs` giữa các lần.
 *
 * - Thành công ⇒ trả ngay (`stoppedBy: 'ok'`), KHÔNG alert.
 * - **ĐÃ GHI ra chain** (`wrote === true`, R2) ⇒ **DỪNG NGAY** (`stoppedBy: 'wrote'`): không chờ, không thử
 *   lại, và alert `critical` — người vận hành phải biết lệnh thoát này đã phần nào ra chain mà chưa xong
 *   (§109/§147: không bao giờ retry mù một tx đã phát).
 * - Mã không nằm trong danh sách trắng ⇒ dừng NGAY (không sleep, không thử lại). Nếu là mã nguy hiểm
 *   (`ALERT_ON_STOP_CODES`) thì rung chuông mức `warn` — người vận hành phải biết vị thế đang không thoát được.
 * - Cạn lượt ⇒ rung chuông mức `critical` (`never silently give up`).
 */
export async function retryWithBackoff(
  attempt: (attemptNo: number) => Promise<AttemptResult>,
  policy: RetryPolicy,
  deps: RetryDeps,
  ctx: { readonly intentId: string; readonly label: string }
): Promise<RetryOutcome> {
  const random = deps.random ?? Math.random;
  const delaysMs: number[] = [];
  let last: AttemptResult = { ok: false, code: null, wrote: false };
  let tried = 0;
  let wrote = false;
  // F10: dấu vết "alert ĐÃ THỬ nhưng kênh ném lỗi" (không làm hỏng kết cục giao dịch).
  let alertFailed = false;

  for (let n = 1; n <= policy.maxAttempts; n += 1) {
    tried = n;
    last = await attempt(n);
    wrote = wrote || last.wrote;
    if (last.ok) {
      return { ok: true, code: null, attempts: n, delaysMs, alerted: false, stoppedBy: 'ok', wrote };
    }
    // R2 — §109 dòng 3214 / §147 dòng 3981: "do not retry a broadcast transaction blindly".
    // Lần thử này ĐÃ phát tx (approve hoặc swap) ⇒ thử lại = phát lại bằng nonce mới + gas THẬT.
    // Dừng ngay, KHÔNG chờ, và phải rung chuông `critical` (lệnh thoát đã ra chain một phần mà chưa xong).
    if (wrote) {
      const code = last.code ?? 'GATE_REJECTED';
      const emitted = emitAlert(deps, {
        level: 'critical',
        code,
        message:
          `${ctx.label}: lần thử ${n} ĐÃ PHÁT giao dịch ra chain rồi mới hỏng (${code}) — ` +
          'DỪNG, KHÔNG thử lại (không retry mù tx đã phát); người vận hành phải kiểm trạng thái lệnh thoát này',
        atMs: deps.now(),
        intentId: ctx.intentId,
        attempt: n,
        maxAttempts: policy.maxAttempts,
        delaysMs
      });
      if (!emitted) alertFailed = true;
      return { ok: false, code: last.code, attempts: n, delaysMs, alerted: emitted, stoppedBy: 'wrote', wrote, ...(alertFailed ? { alertFailed: true } : {}) };
    }
    if (!isRetryableExitCode(last.code)) {
      const code = last.code ?? 'GATE_REJECTED';
      const dangerous = ALERT_ON_STOP_CODES.has(code);
      let emitted = false;
      if (dangerous) {
        emitted = emitAlert(deps, {
          level: 'warn',
          code,
          message: `${ctx.label}: dừng ngay (mã cấm retry) — lệnh thoát chưa gửi được, cần người xem`,
          atMs: deps.now(),
          intentId: ctx.intentId,
          attempt: n,
          maxAttempts: policy.maxAttempts,
          delaysMs
        });
        if (!emitted) alertFailed = true;
      }
      return { ok: false, code: last.code, attempts: n, delaysMs, alerted: emitted, stoppedBy: 'non_retryable', wrote, ...(alertFailed ? { alertFailed: true } : {}) };
    }
    if (n === policy.maxAttempts) break;
    const delay = backoffDelayMs(n, policy, random);
    delaysMs.push(delay);
    await deps.sleep(delay);
  }

  const code = last.code ?? 'GATE_REJECTED';
  const emitted = emitAlert(deps, {
    level: 'critical',
    code,
    message:
      `${ctx.label}: đã thử ${tried}/${policy.maxAttempts} lần vẫn không thoát được (${code}) — ` +
      'KHÔNG bỏ im lặng: cần người can thiệp',
    atMs: deps.now(),
    intentId: ctx.intentId,
    attempt: tried,
    maxAttempts: policy.maxAttempts,
    delaysMs
  });
  if (!emitted) alertFailed = true;
  return { ok: false, code: last.code, attempts: tried, delaysMs, alerted: emitted, stoppedBy: 'exhausted', wrote, ...(alertFailed ? { alertFailed: true } : {}) };
}

export interface GateVerdict {
  readonly ok: boolean;
  readonly reason?: string;
  /**
   * R2: cổng này đã GHI ra chain chưa (chuyển tiếp `PipelineResult.broadcasts > 0`) — vòng retry dùng để
   * KHÔNG BAO GIỜ thử lại sau khi đã phát.
   */
  readonly wrote?: boolean;
}

export type IntentGateFn = (intent: TradeIntent) => Promise<GateVerdict>;

/**
 * `intentId` của lần thử thứ `attemptNo`. §87 bắt `intent_id` là UNIQUE để chống chạy trùng — nên một lần
 * **re-quote là một intent MỚI**, không phải chạy lại intent cũ (chạy lại intent cũ sẽ bị `DUPLICATE_INTENT`,
 * và đó là hành vi đúng).
 */
export function retryIntentId(baseIntentId: string, attemptNo: number): string {
  return attemptNo <= 1 ? baseIntentId : `${baseIntentId}#r${attemptNo}`;
}

/**
 * Bọc một cổng intent bằng vòng retry/backoff/alert **chỉ cho PROTECTIVE_EXIT**.
 * Intent khác đi thẳng một lần (không đổi hành vi của ENTRY/TARGET/TRAIL).
 *
 * Lưu ý an toàn (R2): vòng lặp này nằm TRƯỚC bước ký/phát của **swap**, nhưng **tx approve phát ở bước 12**
 * lại nằm TRƯỚC mô phỏng (bước 17) và cổng cuối (bước 18) — nên chỉ dựa vào danh sách mã lỗi là KHÔNG đủ để
 * ngăn "retry mù". Vì vậy cổng trả cờ `wrote` (từ `PipelineResult.broadcasts > 0`) và `retryWithBackoff`
 * dừng NGAY khi `wrote === true` (§109 dòng 3214 / §147 dòng 3981).
 */
export function protectiveExitGate(gate: IntentGateFn, policy: RetryPolicy, deps: RetryDeps): IntentGateFn {
  return async (intent: TradeIntent): Promise<GateVerdict> => {
    if (intent.type !== 'PROTECTIVE_EXIT') {
      return gate(intent);
    }
    const out = await retryWithBackoff(
      async (n) => {
        const v = await gate({ ...intent, intentId: retryIntentId(intent.intentId, n) });
        // `exactOptionalPropertyTypes`: chỉ gắn `wrote` khi nó THỰC SỰ true (không truyền `undefined`).
        return { ok: v.ok, code: v.ok ? null : (v.reason ?? 'GATE_REJECTED'), wrote: v.wrote === true };
      },
      policy,
      deps,
      { intentId: intent.intentId, label: 'PROTECTIVE_EXIT' }
    );
    if (out.ok) return out.wrote ? { ok: true, wrote: true } : { ok: true };
    // Dừng vì ĐÃ GHI (hoặc vì mã cấm retry / cạn lượt): trả MÃ GỐC, kèm cờ `wrote` để tầng trên biết mà dừng.
    return out.wrote
      ? { ok: false, reason: out.code ?? 'GATE_REJECTED', wrote: true }
      : { ok: false, reason: out.code ?? 'GATE_REJECTED' };
  };
}

/** `sleep` thật (§165 cần chờ thật giữa các lần thử; test tiêm bản giả để chạy tức thì). */
export const realSleep = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));

/** Alert mặc định: đẩy vào logger (§167-168 đã che bí mật) — `critical` = `error`, còn lại = `warn`. */
export function loggerAlertSink(logger: Logger): AlertSink {
  return (a) => {
    const fields = {
      alert: a.code,
      intentId: a.intentId,
      attempt: a.attempt,
      maxAttempts: a.maxAttempts,
      delaysMs: a.delaysMs,
      detail: a.message
    };
    if (a.level === 'critical') logger.error('exit_retry_alert', fields);
    else logger.warn('exit_retry_alert', fields);
  };
}
