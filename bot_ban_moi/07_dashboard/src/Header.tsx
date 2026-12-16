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
import { Btn, Pill, useFlash, type PillTone } from './components/ui';
import type { Poll } from './poll';
import type { HealthPayload } from './types';

export type DashboardTab = 'overview' | 'swap' | 'telemetry' | 'simulator' | 'service';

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
  readonly mode?: string | null;
  readonly strategyVersion?: string | null;
  readonly halted?: boolean;
  readonly licenseTier?: string | null;
  readonly deploymentMode?: string | null;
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
  mode,
  halted
}: HeaderProps): ReactNode {
  const [confirming, setConfirming] = useState(false);
  const [tokenPanelOpen, setTokenPanelOpen] = useState(false);
  const [haltConfirming, setHaltConfirming] = useState(false);
  const [haltLoading, setHaltLoading] = useState(false);
  const [haltStatus, setHaltStatus] = useState<string | null>(null);
  const [resumeConfirming, setResumeConfirming] = useState(false);
  const [resumeLoading, setResumeLoading] = useState(false);
  const [showToken, setShowToken] = useState(false);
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
    if (!resumeConfirming) return undefined;
    const t = window.setTimeout(() => setResumeConfirming(false), 6000);
    return () => window.clearTimeout(t);
  }, [resumeConfirming]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent): void => {
      if (e.key === 'Escape') {
        setConfirming(false);
        setHaltConfirming(false);
        setResumeConfirming(false);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  useEffect(() => {
    if (halted === false) {
      setHaltStatus(null);
    }
  }, [halted]);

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

  const handleResume = async (): Promise<void> => {
    if (!resumeConfirming) {
      setResumeConfirming(true);
      return;
    }
    setResumeConfirming(false);
    setResumeLoading(true);
    setHaltStatus(null);
    try {
      const controller = new AbortController();
      const timeoutId = window.setTimeout(() => controller.abort(), 6000);
      await postJson<{ ok: boolean; action: string }>('/api/resume', {
        token: token ?? draft.trim(),
        signal: controller.signal,
      });
      window.clearTimeout(timeoutId);
      setHaltStatus(null);
      onHalted?.();
    } catch (err) {
      setHaltStatus(`Lỗi tiếp tục: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setResumeLoading(false);
    }
  };

  const h = health.data;
  const modeLabel = (mode && mode.trim() !== '' ? mode : 'PAPER').toUpperCase();
  const modeTone: PillTone = modeLabel === 'LIVE' ? 'warn' : 'default';
  const healthTone: PillTone = health.error !== null ? 'bad' : h === null ? 'default' : h.ok ? 'ok' : 'bad';
  const isHalted = halted === true || (haltStatus !== null && haltStatus.includes('HALTED') && halted !== false);
  const haltError = haltStatus !== null && !haltStatus.includes('HALTED') ? haltStatus : null;
  const healthSummary =
    health.error !== null
      ? `API Lỗi — ${describeFailure(health.error)}`
      : h === null
        ? 'Đang kết nối /health...'
        : `/health OK · ${h.local ? 'Loopback 127.0.0.1' : 'Non-loopback'} · Uptime ${(h.uptimeMs / 3_600_000).toFixed(2)}h · ${visible ? 'Poll 3s' : 'Tab ẩn (tạm dừng)'}`;

  return (
    <>
      <header className="card hdr hdr-bar">
        <div className="flex items-center gap-2 flex-wrap min-w-0" role="status" aria-live="polite">
          <div className="flex items-center gap-2 pr-1">
            <span className="radar-dot" data-paused={!visible ? 'true' : undefined} title={healthSummary} />
            <strong className="hdr-brand">ATH BOT</strong>
          </div>
          <NetworkSelector
            compact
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
          <Pill tone={modeTone} title={`Chế độ vận hành: ${modeLabel}`}>{modeLabel}</Pill>
          <Pill tone={healthTone} title={healthSummary}>
            {health.error !== null ? '/health LỖI' : h === null ? 'Đang nối…' : h.ok ? 'API OK' : 'API LỖI'}
          </Pill>
          {isHalted ? (
            <Pill tone="bad" title="Kill Switch đang kích hoạt (halted = true từ /api/status)">
              HALTED · DỪNG KHẨN CẤP
            </Pill>
          ) : null}
        </div>

        <div className="flex items-center gap-2 flex-wrap min-w-0">
          {applied && unauthorized === null ? (
            <>
              <span id="token-state" role="status" aria-live="polite">
                <Pill tone="ok" title="Token giữ trong bộ nhớ JS của phiên (KHÔNG localStorage/cookie/URL)">
                  Đã kết nối
                </Pill>
              </span>
              <Btn
                kind="normal"
                small
                onClick={() => setTokenPanelOpen((v) => !v)}
                title="Mở bảng đổi hoặc xoá API Token"
              >
                {tokenPanelOpen ? 'Đóng' : 'Khoá / Đổi token'}
              </Btn>
            </>
          ) : (
            <span id="token-state" role="status" aria-live="assertive">
              <Pill tone={unauthorized !== null ? 'bad' : 'warn'}>
                {unauthorized !== null ? '401 · Sai token' : 'Chưa kết nối'}
              </Pill>
            </span>
          )}

          <Btn
            kind="danger"
            disabled={haltLoading}
            onClick={() => {
              void handleHalt();
            }}
            title={haltConfirming ? 'Bấm lần nữa để gửi lệnh DỪNG KHẨN CẤP (/api/halt)' : 'DỪNG KHẨN CẤP toàn bộ bot (2 bước)'}
          >
            {haltLoading ? 'Đang HALT…' : haltConfirming ? 'XÁC NHẬN HALT' : 'Kill Switch'}
          </Btn>

          {isHalted ? (
            <Btn
              kind="primary"
              disabled={resumeLoading}
              onClick={() => {
                void handleResume();
              }}
              title={resumeConfirming ? 'Bấm lần nữa để mở khoá bot (/api/resume)' : 'Tiếp tục vận hành bot (2 bước)'}
            >
              {resumeLoading ? 'Đang mở…' : resumeConfirming ? 'XÁC NHẬN TIẾP TỤC' : 'Tiếp tục (Resume)'}
            </Btn>
          ) : null}

          {haltError !== null ? (
            <Pill tone="bad" title={haltError}>
              {haltError}
            </Pill>
          ) : null}
        </div>
      </header>

      {(!applied || unauthorized !== null || tokenPanelOpen) ? (
        <div
          className="card p-2.5 flex items-center justify-between gap-3 flex-wrap min-w-0"
          role="region"
          aria-label="Kết nối API Token"
        >
          <div className="flex items-center gap-2 flex-wrap min-w-0">
            <label className="text-xs font-semibold text-[var(--text-primary)]" htmlFor="token">
              Kết nối API:
            </label>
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
                  if (e.key === 'Enter') {
                    onApply(draft.trim());
                    setTokenPanelOpen(false);
                  }
                  if (e.key === 'Escape') onDraft('');
                }}
                placeholder="Dán DASHBOARD_AUTH_TOKEN…"
                aria-describedby="token-state"
              />
              <button
                type="button"
                className="token-btn-icon"
                onClick={() => setShowToken(!showToken)}
                title={showToken ? 'Ẩn token (bảo mật)' : 'Hiện token'}
                aria-label={showToken ? 'Ẩn token' : 'Hiện token'}
              >
                <span>{showToken ? 'Ẩn' : 'Hiện'}</span>
              </button>
              <button
                type="button"
                className="token-btn-icon"
                onClick={handleGenerateToken}
                title="Tạo token ngẫu nhiên 32-byte (window.crypto)"
                aria-label="Tạo token ngẫu nhiên"
              >
                <span>Tạo</span>
              </button>
              {draft !== '' ? (
                <button
                  type="button"
                  className="token-btn-icon"
                  onClick={() => void handleCopyDraft(draft)}
                  title={copiedDraft ? 'Đã sao chép token nháp!' : 'Sao chép token nháp'}
                  aria-label={copiedDraft ? 'Đã sao chép token nháp' : 'Sao chép token nháp'}
                >
                  <span>{copiedDraft ? 'OK' : 'Copy'}</span>
                </button>
              ) : null}
            </div>
            <Btn
              kind="primary"
              small
              onClick={() => {
                onApply(draft.trim());
                setTokenPanelOpen(false);
              }}
              disabled={draft.trim() === ''}
            >
              Áp dụng
            </Btn>
            {(applied || confirming) ? (
              <Btn
                kind="normal"
                small
                onClick={() => {
                  if (!confirming) {
                    setConfirming(true);
                    return;
                  }
                  setConfirming(false);
                  setTokenPanelOpen(false);
                  onClear();
                }}
                title={confirming ? 'Bấm lần nữa để xoá token khỏi bộ nhớ' : 'Xoá token khỏi bộ nhớ (2 bước)'}
              >
                {confirming ? 'Xác nhận xoá (2/2)' : 'Ngắt kết nối'}
              </Btn>
            ) : null}
          </div>
          <span className="text-xs text-[var(--text-secondary)]">
            {unauthorized !== null
              ? unauthorized
              : 'Mở ATH-Bot.exe → bấm "Chép API Token" rồi dán vào đây.'}
          </span>
        </div>
      ) : null}

      <nav className="tab-strip" role="tablist" aria-label="Chuyển chế độ xem dashboard">
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'overview'}
          className="tab-item"
          onClick={() => onTabChange('overview')}
        >
          Tổng quan
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'swap'}
          className="tab-item"
          onClick={() => onTabChange('swap')}
        >
          Chi tiết swap
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'telemetry'}
          className="tab-item"
          onClick={() => onTabChange('telemetry')}
        >
          Telemetry
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'simulator'}
          className="tab-item"
          onClick={() => onTabChange('simulator')}
        >
          Mô phỏng V4
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'service'}
          className="tab-item"
          onClick={() => onTabChange('service')}
        >
          Cài đặt &amp; Cloud
        </button>
      </nav>
    </>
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
