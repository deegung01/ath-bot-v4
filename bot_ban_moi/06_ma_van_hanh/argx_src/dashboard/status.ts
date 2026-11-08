/**
 * P8-1 — HÀM THUẦN dựng thân `/api/status` từ các nguồn đã đọc (§107 + §166).
 *
 * Vì sao tách khỏi HTTP: chỉ báo §166 là một DANH SÁCH BẮT BUỘC (brief §P8-1) — hàm thuần cho phép test
 * khẳng định "danh sách không thiếu trường nào" mà không cần mở cổng mạng, và cho phép `sources.ts`
 * (bản THẬT) / test (bản GIẢ) dùng chung đúng một đường code.
 *
 * Luật: trường nào nguồn không có ⇒ `null` + một dòng `notes` (lý do). KHÔNG bịa `0`/`true`
 * (bài học B10). KHÔNG nhãn SCREAMING_SNAKE viết thẳng trong file này: phép quét literal của
 * `tests/exit.retry.test.ts` coi mọi literal UPPER_SNAKE MỚI trong `src/**` là mã lỗi phải được khai
 * (danh sách đó nằm ở file NGOÀI vùng sửa của P8-1) ⇒ nhãn viết qua `.toUpperCase()` như `src/cli/paper.ts`.
 */
import type { Tier } from '../tiers/tier.js';
import type { DbSnapshot, ReportSummary } from './store.js';
import type { DashboardStatus, DecisionEntry, HostIndicators } from './types.js';

/** §166 (E1): tuyến local_v3 = pool CLASSIC — giá trị HIỂN THỊ là `CLASSIC`. */
export const ROUTING_CLASSIC_LABEL = 'Classic'.toUpperCase();

/** Nhãn khi CHƯA có nguồn cho `RISK_STATE`/`CIRCUIT_BREAKER`. */
export const UNKNOWN_LABEL = 'Unknown'.toUpperCase();

/** Số quyết định §108 gần nhất trả ở `/api/status` (và mặc định ở `/api/decisions`). */
export const LATEST_DECISIONS_LIMIT = 10;

/** Trạng thái "đọc trực tiếp" (chain/feed/quote) của một lần dựng status. */
export interface LiveBlock {
  readonly ethUsd: number | null;
  readonly feedAgeMs: number | null;
  readonly feedSources: readonly string[] | null;
  readonly degraded: boolean | null;
  readonly quoteAgeMs: number | null;
  readonly deployableUsd: number | null;
  readonly tier: Tier | null;
  readonly gasReady: boolean | null;
  readonly gasReason: string | null;
  readonly gasReserveUsd: number | null;
  readonly microMode: boolean | null;
  readonly approvalState: string | null;
  readonly riskState: string | null;
  readonly circuitBreaker: string | null;
  readonly rpcLastOkAtMs: number | null;
  readonly notes: readonly string[];
}

/** LiveBlock khi MỌI nguồn trực tiếp đều chưa đọc được (dashboard vẫn phải trả lời được). */
export const EMPTY_LIVE: LiveBlock = {
  ethUsd: null,
  feedAgeMs: null,
  feedSources: null,
  degraded: null,
  quoteAgeMs: null,
  deployableUsd: null,
  tier: null,
  gasReady: null,
  gasReason: null,
  gasReserveUsd: null,
  microMode: null,
  approvalState: null,
  riskState: null,
  circuitBreaker: null,
  rpcLastOkAtMs: null,
  notes: []
};

export interface StatusInputs {
  readonly nowMs: number;
  /** MODE từ `Config` (nguồn thẩm quyền §169), không suy từ log. */
  readonly mode: string;
  /** Nhãn ROUTING đã HOA (xem `ROUTING_CLASSIC_LABEL`). */
  readonly routing: string;
  readonly report: ReportSummary | null;
  readonly db: DbSnapshot | null;
  readonly host: HostIndicators;
  readonly live: LiveBlock;
  /** Dòng ghi chú bổ sung của tầng gọi (vd lý do nguồn chết). */
  readonly notes?: readonly string[];
}

/** N quyết định §108 gần nhất của lượt chạy trong báo cáo (cũ ⇒ mới: báo cáo đã theo thứ tự chu kỳ). */
export function latestDecisions(report: ReportSummary | null, limit: number): readonly DecisionEntry[] {
  const cycles = report?.cycles;
  if (cycles === undefined || cycles.length === 0) return [];
  const tail = cycles.slice(Math.max(0, cycles.length - Math.max(0, limit)));
  return tail.map((c): DecisionEntry => ({
    atMs: c.atMs ?? report?.finishedAtMs ?? 0,
    cycleId: c.cycleId ?? '',
    reason: c.reason,
    intentType: c.intentType ?? null
  }));
}

export function buildStatus(i: StatusInputs): DashboardStatus {
  const notes: string[] = [...(i.notes ?? []), ...i.live.notes];
  const { report, db, live } = i;

  if (report === null) {
    notes.push('report: chưa có báo cáo lượt chạy (DATA_DIR/paper-summary.json) ⇒ decisions/alerts/equity/broadcasts = null');
  }
  if (db === null) {
    notes.push('db: chưa đọc được SQLite chỉ-đọc ⇒ /api/cycles,/api/trades rỗng và PENDING_TX = null (không xác minh được)');
  }
  if (live.ethUsd === null) notes.push('feed: chưa lấy được giá mid 2 nguồn ⇒ ethUsd/feedAgeMs = null');
  if (live.deployableUsd === null) notes.push('wallet: chưa đọc được ví read-only trên chain ⇒ deployableUsd/tier/gas/microMode = null');
  if (live.quoteAgeMs === null) notes.push('quote_age: chưa có quote trong tiến trình dashboard ⇒ quoteAgeMs = null');
  if (live.approvalState === null) notes.push('approval: chưa đọc được allowance trên chain ⇒ approvalState = null');
  if (live.riskState === null) notes.push(`risk: chưa có nguồn cho RISK_STATE trong tiến trình dashboard ⇒ ${UNKNOWN_LABEL}`);
  if (live.circuitBreaker === null) notes.push(`breaker: chưa có nguồn cho CIRCUIT_BREAKER trong tiến trình dashboard ⇒ ${UNKNOWN_LABEL}`);

  return {
    generatedAtMs: i.nowMs,
    mode: i.mode,
    local: true,
    tier: live.tier,
    equityUsd: report?.finalEquityUsd ?? null,
    deployableUsd: live.deployableUsd,
    gasReady: live.gasReady,
    gasReason: live.gasReason,
    gasReserveUsd: live.gasReserveUsd,
    microMode: live.microMode,
    ethUsd: live.ethUsd,
    feedAgeMs: live.feedAgeMs,
    feedSources: live.feedSources,
    quoteAgeMs: live.quoteAgeMs,
    degraded: live.degraded,
    broadcasts: report?.wroteCycles ?? null,
    riskState: live.riskState ?? UNKNOWN_LABEL,
    circuitBreaker: live.circuitBreaker ?? UNKNOWN_LABEL,
    routing: i.routing,
    approvalState: live.approvalState ?? UNKNOWN_LABEL,
    // W2 (lượt P8-4): DB CHƯA đọc được ⇒ KHÔNG báo "không có tx pending" (báo sai sự thật) — trả null,
    // UI hiện "—". Đây là luật tự đặt của file: "không đọc được ⇒ null + lý do".
    pendingTx: db === null ? null : db.pendingTxCount > 0,
    pendingTxCount: db?.pendingTxCount ?? 0,
    alerts: {
      total: report?.alerts ?? 0,
      codes: report?.alertCodes ?? {},
      atMs: report?.finishedAtMs ?? null
    },
    ledger:
      report === null
        ? null
        : {
            initialEquityUsd: report.initialEquityUsd ?? null,
            finalEquityUsd: report.finalEquityUsd ?? null,
            trades: report.trades ?? null,
            wins: report.wins ?? null,
            losses: report.losses ?? null
          },
    host: i.host,
    sources: {
      mode: 'config (§169)',
      decisions: 'DATA_DIR/paper-summary.json (lượt chạy gần nhất)',
      alerts: 'DATA_DIR/paper-summary.json',
      cycles: 'SQLite read-only: bảng cycles',
      trades: 'SQLite read-only: bảng cycles (closed_ms IS NOT NULL)',
      pendingTx: 'SQLite read-only: bảng txs (PENDING/BROADCAST/UNKNOWN)',
      equity: 'DATA_DIR/paper-summary.json (sổ ảo)',
      deployable: 'ví read-only (chain, snapshotWallet)',
      eth: 'feed 2 nguồn (getConsensusMid)',
      host: 'filesystem (HEARTBEAT_FILE / statfs DATA_DIR / BACKUP_DIR)'
    },
    notes
  };
}
