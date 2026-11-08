/**
 * P8-1 — Chỉ báo HOST của dashboard (§107 "Local runtime" + §166 khối v5.1-R3, L1-L9).
 *
 * Nguyên tắc: **chỉ đọc những gì thật sự đọc được từ đĩa**. Trường nào nhân bot chưa có nguồn (vd bộ đếm
 * vi phạm egress) thì trả `null` kèm một dòng `notes` — KHÔNG bịa `0`/`true` cho đủ danh sách
 * (bài học B10: hằng số ma thuật/số liệu không có nguồn là lỗi).
 */
import { readdirSync, statSync, statfsSync } from 'node:fs';
import { join } from 'node:path';
import type { HostIndicators } from './types.js';

export interface HostInputs {
  readonly dataDir: string;
  readonly dbPath: string;
  readonly heartbeatFile: string;
  /**
   * `HEARTBEAT_MAX_AGE_MS` — trần tuổi nhịp tim để coi nhân bot là CÒN SỐNG. Cùng ngưỡng mà watchdog
   * dùng (`src/config/schema.ts`), KHÔNG bịa thêm hằng số mới.
   */
  readonly heartbeatMaxAgeMs: number;
  readonly backupDir: string;
  /** `BACKUP_INTERVAL_HOURS` — `null` khi `.env` không khai ⇒ `nextDueAtMs = null` (không bịa kỳ hạn). */
  readonly backupIntervalHours: number | null;
  readonly watchdogEnabled: boolean;
  readonly nowMs: number;
  readonly startedAtMs: number;
  /** Thời điểm lần đọc chain THÀNH CÔNG gần nhất (nếu có) — KHÔNG phải URL RPC. */
  readonly rpcLastOkAtMs: number | null;
}

export interface HostRead {
  readonly indicators: HostIndicators;
  readonly notes: readonly string[];
}

function fileMtimeMs(path: string): number | null {
  try {
    return statSync(path).mtimeMs;
  } catch {
    return null;
  }
}

function fileSizeBytes(path: string): number | null {
  try {
    const st = statSync(path);
    return st.isFile() ? st.size : null;
  } catch {
    return null;
  }
}

/** % dung lượng CÒN TRỐNG của volume chứa `path` (`statfs`), làm tròn 2 chữ số. null = không đọc được. */
export function diskFreePct(path: string): number | null {
  try {
    const st = statfsSync(path);
    const total = Number(st.blocks) * Number(st.bsize);
    const avail = Number(st.bavail) * Number(st.bsize);
    if (!Number.isFinite(total) || total <= 0 || !Number.isFinite(avail)) return null;
    return Number(((avail / total) * 100).toFixed(2));
  } catch {
    return null;
  }
}

/** File MỚI NHẤT trong `dir` (bản backup gần nhất) — null nếu thư mục trống/không đọc được. */
export function newestFileIn(dir: string): { path: string; sizeBytes: number; mtimeMs: number } | null {
  let names: string[];
  try {
    names = readdirSync(dir);
  } catch {
    return null;
  }
  let best: { path: string; sizeBytes: number; mtimeMs: number } | null = null;
  for (const name of names) {
    const full = join(dir, name);
    try {
      const st = statSync(full);
      if (!st.isFile()) continue;
      if (best === null || st.mtimeMs > best.mtimeMs) {
        best = { path: full, sizeBytes: st.size, mtimeMs: st.mtimeMs };
      }
    } catch {
      /* file biến mất giữa chừng — bỏ qua, không đoán */
    }
  }
  return best;
}

export function readHostIndicators(i: HostInputs): HostRead {
  const notes: string[] = [];
  const heartbeatMtime = fileMtimeMs(i.heartbeatFile);
  if (heartbeatMtime === null) {
    notes.push('heartbeat: chưa có file nhịp tim của nhân bot ⇒ HEARTBEAT_AGE = null');
  }
  const heartbeatAgeMs = heartbeatMtime === null ? null : Math.max(0, Math.round(i.nowMs - heartbeatMtime));
  // W1 (lượt P8-4): SERVICE_RUNNING phải SUY TỪ nhịp tim, không được là hằng `true` (bịa trạng thái:
  // nhân bot chết mà dashboard vẫn báo "RUNNING" — đúng lớp lỗi B10 mà file này tuyên bố tránh).
  const serviceRunning = heartbeatAgeMs === null ? null : heartbeatAgeMs <= i.heartbeatMaxAgeMs;
  if (serviceRunning === null) {
    notes.push(
      'service_running: chưa có file nhịp tim (HEARTBEAT_FILE) ⇒ giá trị = null — dashboard chưa có nguồn trạng thái service'
    );
  }
  const free = diskFreePct(i.dataDir);
  if (free === null) notes.push('disk: không đọc được statfs của DATA_DIR ⇒ DISK_FREE = null');
  const lastBackup = newestFileIn(i.backupDir);
  if (lastBackup === null) notes.push('backup: chưa có bản backup nào trong BACKUP_DIR ⇒ BACKUP = null');
  notes.push('clock_skew: cần giờ máy chủ RPC; dashboard đọc ở P8-2 khi vỏ chạy cùng nhân ⇒ CLOCK_SKEW = null');
  notes.push('watcher/watchdog: nhân bot chưa có file trạng thái watchdog (§107 nợ) ⇒ armed/restarts24h = null');
  notes.push('rpc: nhân bot chưa có chỉ báo failover (§107 nợ) ⇒ primaryUp/fallbackUp = null (chỉ báo lastOkAtMs)');
  notes.push('egress: nhân bot CHƯA có bộ đếm EGRESS_VIOLATION (§107/L4 nợ) ⇒ giá trị = null, không bịa 0');

  const indicators: HostIndicators = {
    serviceRunning,
    uptimeMs: Math.max(0, i.nowMs - i.startedAtMs),
    lastExitCode: null,
    heartbeatAgeMs,
    heartbeatFile: i.heartbeatFile,
    diskFreePct: free,
    dbSizeBytes: fileSizeBytes(i.dbPath),
    walSizeBytes: fileSizeBytes(`${i.dbPath}-wal`),
    clockSkewMs: null,
    watchdog: {
      enabled: i.watchdogEnabled,
      armed: null,
      restarts24h: null,
      note: 'chưa có file trạng thái watchdog trong nhân bot'
    },
    backup: {
      lastOkAtMs: lastBackup === null ? null : lastBackup.mtimeMs,
      lastSizeBytes: lastBackup === null ? null : lastBackup.sizeBytes,
      nextDueAtMs:
        lastBackup === null || i.backupIntervalHours === null
          ? null
          : lastBackup.mtimeMs + i.backupIntervalHours * 3_600_000
    },
    rpc: {
      primaryUp: null,
      fallbackUp: null,
      lastOkAtMs: i.rpcLastOkAtMs,
      note: 'chỉ báo failover chưa có nguồn trong nhân bot'
    },
    egressViolations: null
  };
  return { indicators, notes };
}
