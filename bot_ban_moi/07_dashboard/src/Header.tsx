/**
 * P9-4 §5 — HEADER: ô token (nhãn hiện LUÔN) + chỉ báo `/health` + nhịp poll.
 *
 * Bất biến:
 *  - token là `type="password"`, nhãn `<label>` thật (không chỉ placeholder), giữ **trong bộ nhớ JS**;
 *    KHÔNG `localStorage`, KHÔNG cookie, KHÔNG query-string, KHÔNG log (xem `api.ts`);
 *  - nút "Xoá token" **xác nhận 2 bước** (DESIGN_RULES §8) và Esc huỷ bước xác nhận;
 *  - **401 hiện NGAY CẠNH ô nhập** (không dồn lên đầu trang, không nói chung chung);
 *  - `/health` miễn token ⇒ vẫn thấy được tiến trình API sống hay chết kể cả khi chưa có token.
 */

import { useEffect, useState, type ReactNode } from 'react';

import { describeFailure, postJson } from './api';
import { NetworkSelector, type SupportedNetwork } from './components/NetworkSelector';
import { TelegramWidget } from './components/TelegramWidget';
import { Btn, Pill, useFlash, type PillTone } from './components/ui';
import type { Poll } from './poll';
import type { HealthPayload } from './types';

export type DashboardTab = 'overview' | 'swap' | 'telemetry';

export interface HeaderProps {
  readonly draft: string;
  readonly onDraft: (value: string) => void;
  readonly onApply: (value: string) => void;
  readonly onClear: () => void;
  readonly applied: boolean;
  readonly token?: string;
  readonly onHalted?: () => void;
  /** Lỗi 401 của lần gọi gần nhất (nếu có) — hiện ngay cạnh ô nhập. */
  readonly unauthorized: string | null;
  readonly health: Poll<HealthPayload>;
  readonly visible: boolean;
  readonly activeTab: DashboardTab;
  readonly onTabChange: (tab: DashboardTab) => void;
  /** Thông số đa mạng */
  readonly network?: string | null;
  readonly onSelectNetwork?: (network: SupportedNetwork) => void;
  readonly gasGwei?: number | null;
  readonly priorityFeeMicroLamports?: number | null;
  readonly computeUnits?: number | null;
  readonly gasReserveUsd?: number | null;
  readonly solReserve?: number | null;
  readonly explorer?: string | null;
  readonly tokenIn?: string | null;
  readonly tokenOut?: string | null;
  /** Địa chỉ ví on-chain */
  readonly walletAddress?: string | null;
  readonly nowMs?: number;
}

export function Header({
  draft,
  onDraft,
  onApply,
  onClear,
  applied,
  token,
  onHalted,
  unauthorized,
  health,
  visible,
  activeTab,
  onTabChange,
  network,
  onSelectNetwork,
  gasGwei,
  priorityFeeMicroLamports,
  computeUnits,
  gasReserveUsd,
  solReserve,
  explorer,
  tokenIn,
  tokenOut,
  walletAddress,
  nowMs
}: HeaderProps): ReactNode {
  const [confirming, setConfirming] = useState(false);
  const [haltConfirming, setHaltConfirming] = useState(false);
  const [haltLoading, setHaltLoading] = useState(false);
  const [haltStatus, setHaltStatus] = useState<string | null>(null);
  const [showToken, setShowToken] = useState(false);
  const [showWallet, setShowWallet] = useState(false);
  const [copiedWallet, setCopiedWallet] = useState(false);
  const [copiedDraft, setCopiedDraft] = useState(false);

  // Tạo token ngẫu nhiên 32-byte (64 ký tự hex) chuẩn mật mã bằng window.crypto
  const handleGenerateToken = (): void => {
    const buffer = new Uint8Array(32);
    window.crypto.getRandomValues(buffer);
    const hex = Array.from(buffer, (b) => b.toString(16).padStart(2, '0')).join('');
    onDraft(hex);
    setShowToken(true);
  };

  const handleCopyDraft = async (val: string): Promise<void> => {
    if (!val) return;
    try {
      await navigator.clipboard.writeText(val);
      setCopiedDraft(true);
      window.setTimeout(() => setCopiedDraft(false), 2000);
    } catch {
      // clipboard fallback
    }
  };

  const maskAddress = (addr: string): string => {
    if (!addr) return '';
    if (addr.length <= 10) return addr;
    return `${addr.slice(0, 6)}••••${addr.slice(-4)}`;
  };

  const handleCopyWallet = async (addr: string): Promise<void> => {
    try {
      await navigator.clipboard.writeText(addr);
      setCopiedWallet(true);
      window.setTimeout(() => setCopiedWallet(false), 2000);
    } catch {
      // clipboard fallback
    }
  };

  // Bước xác nhận tự huỷ sau 6 s hoặc khi Esc (DESIGN_RULES §8: nút nguy hiểm = 2 bước).
  useEffect(() => {
    if (!confirming) return undefined;
    const t = window.setTimeout(() => setConfirming(false), 6000);
    return () => window.clearTimeout(t);
  }, [confirming]);

  useEffect(() => {
    if (!haltConfirming) return undefined;
    const t = window.setTimeout(() => setHaltConfirming(false), 6000);
    return () => window.clearTimeout(t);
  }, [haltConfirming]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent): void => {
      if (e.key === 'Escape') {
        setConfirming(false);
        setHaltConfirming(false);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const handleHalt = async (): Promise<void> => {
    if (!haltConfirming) {
      setHaltConfirming(true);
      return;
    }
    setHaltConfirming(false);
    setHaltLoading(true);
    setHaltStatus(null);
    try {
      const controller = new AbortController();
      const timeoutId = window.setTimeout(() => controller.abort(), 6000);
      await postJson<{ ok: boolean; action: string }>('/api/halt', {
        token: token ?? draft.trim(),
        signal: controller.signal,
      });
      window.clearTimeout(timeoutId);
      setHaltStatus('ĐÃ KÍCH HOẠT DỪNG KHẨN CẤP (HALTED)');
      onHalted?.();
    } catch (err) {
      setHaltStatus(`Lỗi dừng: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setHaltLoading(false);
    }
  };

  const h = health.data;

  /* Hàng pill của mẫu: `/health ok` · `Loopback 127.0.0.1` · `Uptime … giờ`. Mỗi pill VẪN mang ký hiệu
     ▲/▼/● + `title` nêu chi tiết (lỗi, giá trị thô) — màu không phải kênh thông tin duy nhất. */
  const healthTone: PillTone = health.error !== null ? 'bad' : h === null ? 'default' : h.ok ? 'ok' : 'bad';
  const healthText =
    health.error !== null
      ? `▼ /health LỖI — ${describeFailure(health.error)}`
      : h === null
        ? '● /health: chưa đọc được (đang thử lần đầu)'
        : `${h.ok ? '▲' : '▼'} /health ${h.ok ? 'ok' : 'KHÔNG ok'}`;
  const healthHint =
    health.error !== null
      ? describeFailure(health.error)
      : h === null
        ? 'chưa đọc được lần nào'
        : `uptime ${(h.uptimeMs / 1000).toFixed(1)} s (của TIẾN TRÌNH API, không phải bot) · loopback ${h.local ? 'YES (chỉ 127.0.0.1)' : 'NO (KHÔNG đúng kỳ vọng)'}`;
  const loopTone: PillTone = h === null ? 'default' : h.local ? 'ok' : 'bad';
  const loopText = h === null ? '● Loopback — chưa đọc được' : h.local ? 'Loopback 127.0.0.1' : '▼ Loopback KHÔNG đúng kỳ vọng';
  const uptimeText = h === null ? '● Uptime — chưa đọc được' : `Uptime ${(h.uptimeMs / 3_600_000).toFixed(2).replace('.', ',')} giờ`;

  return (
    <header className="card hdr">
      <div className="flex items-center gap-md flex-wrap justify-between min-w-0">
        <div className="flex items-center gap-md flex-wrap min-w-0" role="status" aria-live="polite">
          <div className="flex items-center gap-2">
            <span className="radar-dot" title="Bot loopback 127.0.0.1 thời gian thực đang hoạt động" />
            <strong className="hdr-brand flex items-center gap-1.5">
              <span className="text-[var(--color-neon-cyan)]">ATH</span> BOT
            </strong>
          </div>
          <span className="hdr-tag">Obsidian Pro Terminal</span>
          {/* Bộ chọn đa mạng nghiêm ngặt: ARBITRUM ONE hoặc SOLANA MAINNET (Cấm text tự do) */}
          <NetworkSelector
            currentNetwork={network}
            onSelectNetwork={onSelectNetwork}
            gasGwei={gasGwei}
            priorityFeeMicroLamports={priorityFeeMicroLamports}
            computeUnits={computeUnits}
            gasReserveUsd={gasReserveUsd}
            solReserve={solReserve}
            explorer={explorer}
            tokenIn={tokenIn}
            tokenOut={tokenOut}
          />
          {/* Widget giám sát Telegram Bot 2 chiều thời gian thực */}
          <TelegramWidget token={token} nowMs={nowMs} />
          {/* Huy hiệu địa chỉ ví với tính năng ẩn/hiện và sao chép */}
          {walletAddress ? (
            <div className="wallet-mask-badge" title={`Ví kết nối: ${walletAddress} (Bấm ẩn/hiện hoặc sao chép)`}>
              <span className="text-[11px] text-[var(--color-text-secondary)]">Ví:</span>
              <span className="font-semibold text-white select-all">
                {showWallet ? walletAddress : maskAddress(walletAddress)}
              </span>
              <button
                type="button"
                className="wallet-toggle-btn"
                onClick={() => setShowWallet(!showWallet)}
                title={showWallet ? 'Ẩn địa chỉ ví (chế độ bảo mật)' : 'Hiện địa chỉ ví đầy đủ'}
                aria-label="Ẩn hoặc hiện địa chỉ ví"
              >
                {showWallet ? '🙈' : '👁'}
              </button>
              <button
                type="button"
                className="wallet-toggle-btn"
                onClick={() => void handleCopyWallet(walletAddress)}
                title="Sao chép địa chỉ ví"
                aria-label="Sao chép địa chỉ ví"
              >
                {copiedWallet ? '✓' : '📋'}
              </button>
            </div>
          ) : null}
          <Pill tone={healthTone} title={healthHint}>{healthText}</Pill>
          <Pill tone={loopTone} title={h === null ? 'chưa có bản đọc /health' : `loopback ${h.local ? 'YES (chỉ 127.0.0.1)' : 'NO (KHÔNG đúng kỳ vọng)'}`}>{loopText}</Pill>
          <Pill title={h === null ? 'chưa có bản đọc /health' : `uptime thô: ${h.uptimeMs} ms (tiến trình API)`}>{uptimeText}</Pill>
        </div>
        <span className="s m-0 font-mono text-xs" role="status" aria-live="polite">
          {visible ? '● Poll: 3s realtime' : '⏸ Poll: TẠM DỪNG (tab ẩn)'}
        </span>
      </div>
      <div className="flex items-center gap-sm flex-wrap min-w-0">
        <label className="tok-label" htmlFor="token" title="Token chỉ giữ trong bộ nhớ phiên, gửi qua header Authorization">
          API Token
        </label>
        {/* Nhóm ô nhập Token có nút Ẩn/Hiện và nút Tạo ngẫu nhiên 32-byte */}
        <div className="token-input-group">
          <input
            id="token"
            className="token-input-field"
            type={showToken ? 'text' : 'password'}
            autoComplete="off"
            spellCheck={false}
            value={draft}
            onChange={(e) => onDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') onApply(draft.trim());
              if (e.key === 'Escape') onDraft('');
            }}
            placeholder="Dán DASHBOARD_AUTH_TOKEN..."
            aria-describedby="token-state"
          />
          <button
            type="button"
            className="token-btn-icon"
            onClick={() => setShowToken(!showToken)}
            title={showToken ? 'Ẩn token (bảo mật)' : 'Hiện token'}
            aria-label={showToken ? 'Ẩn token' : 'Hiện token'}
          >
            {showToken ? (
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94"/><path d="M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19"/><line x1="1" y1="1" x2="23" y2="23"/></svg>
            ) : (
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>
            )}
            <span>{showToken ? 'Ẩn' : 'Hiện'}</span>
          </button>
          <button
            type="button"
            className="token-btn-icon"
            onClick={handleGenerateToken}
            title="Tạo token ngẫu nhiên bảo mật 32-byte (64 ký tự hex) bằng window.crypto"
            aria-label="Tạo token ngẫu nhiên"
          >
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><path d="M21 2l-2 2m-7.61 7.61a5.5 5.5 0 1 1-7.778 7.778 5.5 5.5 0 0 1 7.777-7.777zm0 0L15.5 7.5m0 0l3 3L22 7l-3-3m-3.5 3.5L19 4"/></svg>
            <span>Tạo</span>
          </button>
          <button
            type="button"
            className="token-btn-icon"
            onClick={() => handleCopyDraft(draft)}
            disabled={!draft}
            title={copiedDraft ? 'Đã sao chép token nháp!' : 'Sao chép token nháp'}
            aria-label={copiedDraft ? 'Đã sao chép token nháp' : 'Sao chép token nháp'}
          >
            {copiedDraft ? (
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round"><polyline points="20 6 9 17 4 12"/></svg>
            ) : (
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>
            )}
          </button>
        </div>
        <Btn kind="primary" onClick={() => onApply(draft.trim())} title="Gửi token trong header Authorization cho mọi route /api/**" disabled={draft.trim() === ''}>
          Áp dụng
        </Btn>
        <Btn
          kind="danger"
          onClick={() => {
            if (!confirming) {
              setConfirming(true);
              return;
            }
            setConfirming(false);
            onClear();
          }}
          title={confirming ? 'Bấm lần nữa để xoá token khỏi bộ nhớ trang' : 'Xoá token khỏi bộ nhớ (hỏi xác nhận 2 bước)'}
        >
          {confirming ? 'Xác nhận xoá (2/2)' : 'Xoá'}
        </Btn>
        <Btn
          kind="danger"
          disabled={haltLoading}
          onClick={() => {
            void handleHalt();
          }}
          title={haltConfirming ? 'Bấm lần nữa để gửi lệnh DỪNG KHẨN CẤP (/api/halt)' : 'DỪNG KHẨN CẤP toàn bộ bot ngay lập tức (xác nhận 2 bước)'}
        >
          {haltLoading ? 'Đang gửi HALT...' : haltConfirming ? 'XÁC NHẬN HALT (2/2)' : 'Kill Switch'}
        </Btn>
        {haltStatus !== null ? (
          <Pill tone={haltStatus.includes('HALTED') ? 'bad' : 'default'} title={haltStatus}>
            {haltStatus}
          </Pill>
        ) : null}
        <span id="token-state" role="status" aria-live="assertive">
          <Pill
            tone={unauthorized !== null ? 'bad' : applied ? 'ok' : 'default'}
            title={unauthorized ?? (applied ? 'token giữ trong bộ nhớ JS của phiên (KHÔNG localStorage/cookie/URL/log)' : 'dán token rồi bấm “Áp dụng”')}
          >
            {unauthorized !== null
              ? unauthorized
              : applied
                ? 'Đã kết nối token'
                : 'Chưa nạp token'}
          </Pill>
        </span>
        {confirming ? <span className="small warn-text">bấm lại để xoá, Esc huỷ</span> : null}
        {haltConfirming ? <span className="small bad-text">Bấm lại để ngắt bot lập tức, Esc huỷ</span> : null}
      </div>

      <div className="flex items-center gap-sm flex-wrap border-t border-[var(--color-border-subtle)] pt-sm min-w-0" role="tablist" aria-label="Chuyển chế độ xem dashboard">
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'overview'}
          className={`btn${activeTab === 'overview' ? '' : ' btn2'}`}
          onClick={() => onTabChange('overview')}
        >
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><rect x="3" y="3" width="7" height="7"/><rect x="14" y="3" width="7" height="7"/><rect x="14" y="14" width="7" height="7"/><rect x="3" y="14" width="7" height="7"/></svg>
          Tổng quan
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'swap'}
          className={`btn${activeTab === 'swap' ? '' : ' btn2'}`}
          onClick={() => onTabChange('swap')}
        >
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/></svg>
          Chi tiết swap
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'telemetry'}
          className={`btn${activeTab === 'telemetry' ? '' : ' btn2'}`}
          onClick={() => onTabChange('telemetry')}
        >
          <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/></svg>
          Telemetry
        </button>
      </div>
    </header>
  );
}

export interface FlashLabelProps {
  readonly text: string;
}

/** Nhãn nhỏ tự nháy khi chuỗi đổi (nhịp nhìn thấy được của trang). */
export function FlashLabel({ text }: FlashLabelProps): ReactNode {
  const on = useFlash(text);
  return <span className={`small${on ? ' flash' : ''}`}>{text}</span>;
}
