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
  readonly nowMs?: number;
}

/** SVG Icon phi cơ Telegram */
function TelegramPlaneIcon(): ReactNode {
  return (
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg" className="flex-none">
      <path
        d="M22 2L11 13"
        stroke="#00D2FF"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="M22 2L15 22L11 13L2 9L22 2Z"
        fill="rgba(0, 210, 255, 0.2)"
        stroke="#00D2FF"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function TelegramWidget({ token, nowMs }: TelegramWidgetProps): ReactNode {
  const poll = usePoll<TelegramBotStatus>('/api/telegram/status', TELEGRAM_POLL_MS, token ?? '');
  const data = poll.data;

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
  const dotColor = !isEnabled
    ? '#64748B'
    : hasError
      ? '#FF3366'
      : isActive
        ? '#00E676'
        : '#F59E0B';

  const tooltip = !isEnabled
    ? 'Telegram 2-way Bot: Chưa kích hoạt trong .env (TELEGRAM_BOT_TOKEN)'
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
        className="w-2 h-2 rounded-full flex-none"
        style={{
          background: dotColor,
          boxShadow: `0 0 8px ${dotColor}`,
          animation: isEnabled && isActive ? 'radar-pulse 2s cubic-bezier(0.4, 0, 0.6, 1) infinite' : undefined
        }}
      />
      <TelegramPlaneIcon />
      <span className="font-semibold text-white tracking-tight">{username}</span>
      {lastCmd ? (
        <span
          className="text-[11px] px-1.5 py-0.5 rounded font-mono"
          style={{ background: 'rgba(0, 210, 255, 0.15)', color: '#00D2FF' }}
        >
          {lastCmd} {timeAgoText ? `(${timeAgoText})` : ''}
        </span>
      ) : (
        <span className="text-[11px] text-[#94A3B8]">
          {isEnabled ? (isActive ? 'Sẵn sàng' : 'Chờ lệnh') : 'Tắt'}
        </span>
      )}
    </div>
  );
}
