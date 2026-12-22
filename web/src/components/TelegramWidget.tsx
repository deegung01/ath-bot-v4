/**
 * TelegramWidget — Widget giám sát kết nối Telegram Bot 2 chiều cục bộ.
 *
 * Tính năng:
 *  - Thăm dò `GET /api/telegram/status` độc lập qua hook `usePoll`.
 *  - Chấm radar thời gian thực (xanh: đang hoạt động, vàng: đang chờ, đỏ: lỗi kết nối).
 *  - Hiển thị username bot (@username) và lệnh nhận gần nhất (/status, /help, /ping...).
 *  - Tooltip chi tiết: Chat ID, số lượt poll, phản hồi gần nhất.
 */

import { type ReactNode } from 'react';

import { TELEGRAM_POLL_MS, usePoll } from '../poll';
import type { TelegramBotStatus } from '../types';

export interface TelegramWidgetProps {
  readonly token?: string;
  /** `true` khi đăng nhập bằng cookie phiên HttpOnly (không có Bearer token trong RAM). */
  readonly sessionAuth?: boolean;
  readonly nowMs?: number;
}

/** SVG Icon phi cơ Telegram */
function TelegramPlaneIcon(): ReactNode {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg" className="flex-none">
      <path
        d="M22 2L11 13"
        stroke="var(--color-accent)"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="M22 2L15 22L11 13L2 9L22 2Z"
        fill="var(--accent-subtle)"
        stroke="var(--color-accent)"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function TelegramWidget({ token, sessionAuth = false, nowMs }: TelegramWidgetProps): ReactNode {
  const poll = usePoll<TelegramBotStatus>('/api/telegram/status', TELEGRAM_POLL_MS, token ?? '', { sessionAuth });
  const data = poll.data;
  const pollFailed = poll.error !== null;
  const loadingData = data === null && !pollFailed;

  // Trạng thái bot
  const isEnabled = data?.enabled ?? false;
  const isActive = data?.active ?? false;
  const hasError = data?.error !== null && data?.error !== undefined && data.error !== '';
  const username = data?.botUsername ? `@${data.botUsername}` : '@ATHBot';
  const lastCmd = data?.lastQuery ?? null;

  // Tính thời gian cách đây
  let timeAgoText = '';
  if (data?.lastQueryAtMs && nowMs) {
    const diffSec = Math.max(0, Math.floor((nowMs - data.lastQueryAtMs) / 1000));
    if (diffSec < 60) {
      timeAgoText = `${diffSec}s trước`;
    } else if (diffSec < 3600) {
      timeAgoText = `${Math.floor(diffSec / 60)}m trước`;
    } else {
      timeAgoText = `${Math.floor(diffSec / 3600)}h trước`;
    }
  }

  // Sắc thái chấm trạng thái
  const dotColor = pollFailed
    ? 'var(--color-trading-red)'
    : !isEnabled
      ? 'var(--color-text-dim)'
      : hasError
        ? 'var(--color-trading-red)'
        : isActive
          ? 'var(--color-trading-green)'
          : 'var(--color-warning-amber)';

  const tooltip = pollFailed
    ? `Không đọc được trạng thái Telegram: ${poll.error?.status === 0 ? 'không kết nối được máy chủ' : 'máy chủ trả lỗi'}`
    : loadingData
      ? 'Đang kiểm tra trạng thái Telegram…'
      : !isEnabled
        ? 'Telegram 2-way Bot: chưa bật trên máy này'
        : hasError
          ? `Telegram Bot Lỗi: ${data?.error}`
          : `Telegram 2-way Bot: ${username} · Chat ID: ${data?.chatId ?? '—'} · Poll: ${data?.pollCount ?? 0} · Phản hồi: ${data?.lastReply ?? '—'}`;

  return (
    <div
      className="telegram-badge cursor-pointer"
      title={tooltip}
      role="status"
      aria-label="Trạng thái Telegram Bot"
      onClick={() => poll.refresh()}
    >
      <span
        className="w-1.5 h-1.5 rounded-full flex-none"
        style={{
          background: dotColor
        }}
      />
      <TelegramPlaneIcon />
      <span className="font-semibold text-[var(--color-text-primary)] tracking-tight">{username}</span>
      {lastCmd ? (
        <span
          className="text-xs px-1.5 py-0.5 rounded font-mono bg-[var(--color-bg-subtle)] text-[var(--color-accent)] border border-[var(--color-border-subtle)]"
        >
          {lastCmd} {timeAgoText ? `(${timeAgoText})` : ''}
        </span>
      ) : (
        <span className="text-xs text-[var(--color-text-dim)]">
          {pollFailed
            ? 'Lỗi kết nối'
            : loadingData
              ? 'Đang kiểm tra…'
              : isEnabled
                ? isActive
                  ? 'Sẵn sàng'
                  : 'Chờ lệnh'
                : 'Tắt'}
        </span>
      )}
    </div>
  );
}
