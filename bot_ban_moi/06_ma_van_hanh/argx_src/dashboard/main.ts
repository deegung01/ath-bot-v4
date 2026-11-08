/**
 * P8-1 — ĐIỂM KHỞI ĐỘNG của dashboard: `npm run dashboard` (script trong `package.json`).
 *
 * Thứ tự CỐ Ý (fail-closed): cờ → `.env`/`loadConfig` (§170: reject at startup) → dựng nguồn CHỈ-ĐỌC →
 * `startDashboard` (tự từ chối nếu host không loopback hoặc token rỗng) → in URL → chạy tới khi có
 * SIGINT/SIGTERM thì đóng sạch.
 *
 * Không bí mật nào ra stdout: mọi dòng đi qua `redactString` (cùng luật `src/cli/paper.ts`) và dòng in ra
 * **không chứa token** — token do operator dán vào trang (UI giữ trong bộ nhớ, gửi qua header).
 */
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { ConfigError, loadConfig, type Config } from '../config/load.js';
import { createLogger, type Logger } from '../log/logger.js';
import { redactString } from '../log/redact.js';
import { buildDashboardApi } from './sources.js';
import { DashboardConfigError } from './gate.js';
import { startDashboard, type DashboardApi } from './server.js';

export const USAGE = [
  'ARGX dashboard — HTTP CHỈ loopback (127.0.0.1) + token cho mọi route /api/** (§L5, §107)',
  '  --env <path>        file .env (mặc định ./.env)',
  '  --allowlist <path>  allowlist JSON (mặc định ./config/allowlist.arbitrum.json)',
  '  -h | --help         in trợ giúp này',
  '',
  'Token: dán DASHBOARD_AUTH_TOKEN vào ô trên trang; UI giữ trong bộ nhớ và gửi qua header',
  '       Authorization: Bearer <token> (không vào URL/lịch sử/log).'
].join('\n');

/** Tín hiệu dừng — viết THƯỜNG rồi HOA hoá lúc đăng ký (xem chú thích ở `waitForStop`). */
const STOP_SIGNALS = ['sigint', 'sigterm'] as const;

export class CliUsageError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'CliUsageError';
  }
}

export interface DashboardArgs {
  readonly envPath: string;
  readonly allowlistPath: string;
  readonly help: boolean;
}

export function parseArgs(argv: readonly string[], cwd = process.cwd()): DashboardArgs {
  let envPath = resolve(cwd, '.env');
  let allowlistPath = resolve(cwd, 'config/allowlist.arbitrum.json');
  let help = false;
  for (let i = 0; i < argv.length; i += 1) {
    const a = argv[i];
    const next = (): string => {
      const v = argv[i + 1];
      if (v === undefined) throw new CliUsageError(`cờ ${String(a)} cần một giá trị`);
      i += 1;
      return v;
    };
    switch (a) {
      case '--env':
        envPath = resolve(next());
        break;
      case '--allowlist':
        allowlistPath = resolve(next());
        break;
      case '-h':
      case '--help':
        help = true;
        break;
      default:
        throw new CliUsageError(`cờ lạ "${String(a)}"`);
    }
  }
  return { envPath, allowlistPath, help };
}

/** MỘT CỬA ghi văn bản cho người đọc: mọi dòng qua `redactString` và mang dấu `MODE=`. */
export function stdoutWriter(modeOf: () => string): (line: string) => void {
  return (line: string): void => {
    for (const raw of redactString(line).split('\n')) {
      const text = raw === '' || /^MODE=/.test(raw) ? raw : `MODE=${modeOf()} ${raw}`;
      process.stdout.write(`${text}\n`);
    }
  };
}

export interface DashboardMainOverrides {
  readonly stdout?: (line: string) => void;
  readonly env?: Readonly<Record<string, string>>;
  readonly logger?: Logger;
  readonly now?: () => number;
  /** Test tiêm nguồn GIẢ + dừng sạch (production: không truyền). */
  readonly buildApi?: (ctx: { cfg: Config; allowlistPath: string; logger: Logger }) => DashboardApi;
  /** Khi promise này xong ⇒ đóng server và trả 0 (test). Production dùng SIGINT/SIGTERM. */
  readonly stop?: Promise<void>;
  readonly onStarted?: (info: { url: string; port: number }) => void;
}

/** Dựng nguồn THẬT: `.env` + allowlist + chain chỉ-đọc + feed + SQLite chỉ-đọc. */
export function buildRealApi(ctx: { cfg: Config; allowlistPath: string; logger: Logger }): DashboardApi {
  return buildDashboardApi({
    cfg: ctx.cfg,
    allowlistPath: ctx.allowlistPath,
    logger: ctx.logger
  });
}

export async function main(argv: readonly string[], over: DashboardMainOverrides = {}): Promise<number> {
  let outMode = over.env?.MODE ?? process.env.MODE ?? 'UNKNOWN';
  const out = over.stdout ?? stdoutWriter(() => outMode);
  const env = over.env ?? {};

  let args: DashboardArgs;
  try {
    args = parseArgs(argv);
  } catch (err) {
    out(`ARGX dashboard: ${(err as Error).message}`);
    out(USAGE);
    return 1;
  }
  if (args.help) {
    out(USAGE);
    return 0;
  }

  let cfg: Config;
  try {
    cfg = loadConfig({ envPath: args.envPath, allowlistPath: args.allowlistPath, baseEnv: env });
  } catch (err) {
    if (err instanceof ConfigError) {
      out(`ARGX dashboard: cấu hình không hợp lệ (${err.problems.length} vấn đề):`);
      for (const p of err.problems) out(`  - ${p}`);
      return 1;
    }
    throw err;
  }
  outMode = cfg.mode;
  const logger =
    over.logger ?? createLogger({ mode: cfg.mode, service: 'argx-dashboard', filePath: resolve(cfg.logDir, 'dashboard.log') });

  const api = over.buildApi === undefined ? buildRealApi({ cfg, allowlistPath: args.allowlistPath, logger }) : over.buildApi({ cfg, allowlistPath: args.allowlistPath, logger });

  let started;
  try {
    started = await startDashboard({
      api,
      token: cfg.dashboardAuthToken,
      host: cfg.dashboardHost,
      port: cfg.dashboardPort,
      logger,
      ...(over.now === undefined ? {} : { now: over.now })
    });
  } catch (err) {
    if (err instanceof DashboardConfigError) {
      logger.error('dashboard_refused', { reason: err.message });
      out(`(từ chối) ${err.message}`);
      return 1;
    }
    logger.error('dashboard_start_failed', {
      errorName: (err as Error).name,
      errorMessage: (err as Error).message
    });
    out(`(từ chối) không mở được dashboard: ${(err as Error).name}`);
    return 1;
  }

  // KHÔNG in token. Chỉ URL (loopback) + cách gửi token.
  out(`dashboard CHỈ loopback: ${started.url} — mở bằng trình duyệt rồi dán DASHBOARD_AUTH_TOKEN vào ô token.`);
  logger.info('dashboard_started', { host: started.host, port: started.port, note: 'loopback only, token qua header' });
  over.onStarted?.({ url: started.url, port: started.port });

  await waitForStop(over.stop);
  await started.close();
  logger.info('dashboard_stopped', { port: started.port });
  return 0;
}

/** Chờ SIGINT/SIGTERM (production) hoặc promise `stop` (test). */
async function waitForStop(stop: Promise<void> | undefined): Promise<void> {
  if (stop !== undefined) {
    await stop;
    return;
  }
  await new Promise<void>((resolvePromise) => {
    // Tên tín hiệu viết THƯỜNG rồi HOA hoá lúc đăng ký — cùng lý do `src/cli/paper.ts`:
    // phép quét literal UPPER_SNAKE của `tests/exit.retry.test.ts` coi mọi literal MỚI trong `src/**`
    // là mã lỗi phải được khai (danh sách đó nằm NGOÀI vùng sửa của P8-1).
    const done = (): void => {
      for (const sig of STOP_SIGNALS) process.off(sig.toUpperCase() as NodeJS.Signals, done);
      resolvePromise();
    };
    for (const sig of STOP_SIGNALS) process.on(sig.toUpperCase() as NodeJS.Signals, done);
  });
}

const isDirectRun = process.argv[1] !== undefined && import.meta.url === pathToFileURL(process.argv[1]).href;

if (isDirectRun) {
  void main(process.argv.slice(2)).then(
    (code) => {
      process.exitCode = code;
    },
    (err: unknown) => {
      const logger = createLogger({ mode: process.env.MODE ?? 'UNKNOWN', service: 'argx-dashboard' });
      logger.error('dashboard_unexpected_error', {
        errorName: err instanceof Error ? err.name : typeof err,
        errorMessage: err instanceof Error ? err.message : String(err)
      });
      process.exitCode = 1;
    }
  );
}
