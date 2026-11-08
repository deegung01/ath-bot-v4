import { appendFileSync, mkdirSync } from 'node:fs';
import { dirname } from 'node:path';
import { redactValue } from './redact.js';

export type Level = 'debug' | 'info' | 'warn' | 'error';

const LEVEL_ORDER: Readonly<Record<Level, number>> = { debug: 10, info: 20, warn: 30, error: 40 };

export interface LoggerOptions {
  readonly level?: Level;
  /** MODE được đóng vào MỌI dòng log (§134: mode stamped on every log line). */
  readonly mode?: string;
  readonly service?: string;
  readonly filePath?: string;
  readonly now?: () => number;
  readonly sink?: (line: string) => void;
}

type Fields = Readonly<Record<string, unknown>>;

export class Logger {
  private readonly level: Level;
  private readonly bindings: Fields;
  private readonly now: () => number;
  private readonly sink: (line: string) => void;

  constructor(opts: LoggerOptions = {}, bindings: Fields = {}) {
    this.level = opts.level ?? 'info';
    this.now = opts.now ?? (() => Date.now());
    this.bindings = {
      service: opts.service ?? 'argx',
      mode: opts.mode ?? 'UNKNOWN',
      ...bindings
    };
    if (opts.sink) {
      this.sink = opts.sink;
    } else {
      const file = opts.filePath;
      if (file) {
        try {
          mkdirSync(dirname(file), { recursive: true });
        } catch {
          /* thư mục log không tạo được -> chỉ ghi ra stdout */
        }
      }
      this.sink = (line) => {
        process.stdout.write(line + '\n');
        if (file) {
          try {
            appendFileSync(file, line + '\n');
          } catch {
            /* ghi file lỗi không được làm chết bot */
          }
        }
      };
    }
  }

  child(extra: Fields): Logger {
    const c = new Logger({ level: this.level, now: this.now, sink: this.sink }, { ...this.bindings, ...extra });
    return c;
  }

  enabled(level: Level): boolean {
    return LEVEL_ORDER[level] >= LEVEL_ORDER[this.level];
  }

  log(level: Level, event: string, fields: Fields = {}): void {
    if (!this.enabled(level)) return;
    const record: Record<string, unknown> = {
      ts: new Date(this.now()).toISOString(),
      level,
      event,
      ...this.bindings,
      ...(redactValue(fields) as Record<string, unknown>)
    };
    let line: string;
    try {
      line = JSON.stringify(record);
    } catch {
      line = JSON.stringify({ ts: record['ts'], level, event, serializeError: true });
    }
    this.sink(line);
  }

  debug(event: string, fields?: Fields): void {
    this.log('debug', event, fields);
  }
  info(event: string, fields?: Fields): void {
    this.log('info', event, fields);
  }
  warn(event: string, fields?: Fields): void {
    this.log('warn', event, fields);
  }
  error(event: string, fields?: Fields): void {
    this.log('error', event, fields);
  }
}

export function createLogger(opts: LoggerOptions = {}): Logger {
  return new Logger(opts);
}
