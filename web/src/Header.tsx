/**
 * P9-4 §5 — HEADER: ô "Mã kết nối" (nhãn hiện LUÔN) + chỉ báo `/health` + nhịp poll.
 *
 * Bất biến:
 *  - mã kết nối là `type="password"`, nhãn `<label>` thật (không chỉ placeholder), giữ **trong bộ nhớ JS**;
 *    KHÔNG `localStorage`, KHÔNG query-string, KHÔNG log (xem `api.ts`). Phiên cookie `HttpOnly`
 *    (nếu có) chỉ do backend cấp qua `POST /api/auth/exchange` — JS không đọc/ghi token;
 *  - nút "Ngắt kết nối" **xác nhận 2 bước** (DESIGN_RULES §8) và Esc huỷ bước xác nhận;
 *  - **401 hiện NGAY CẠNH ô nhập** (không dồn lên đầu trang, không nói chung chung);
 *  - chế độ `compact` dùng cho giao diện Đơn giản: luôn có pill kết nối thật + chế độ +
 *    "Dừng khẩn cấp" 2 bước + "Tiếp tục" khi halted + "Khoá API" — KHÔNG render trùng với bản Pro;
 *  - khi CHƯA kết nối (hoặc sai mã) KHÔNG bao giờ hiện pill xanh "API OK".
 */

import { useEffect, useState, type ReactNode } from 'react';

import { describeFailurePlain, postJson, toFailure } from './api';
import { NetworkSelector, type SupportedNetwork } from './components/NetworkSelector';
import { Btn, Pill, useFlash, type PillTone } from './components/ui';
import { isLiveMode, modeLabel as formatModeLabel } from './mode';
import type { ApiFailure, Poll } from './poll';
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
  /** Lỗi/API của `/api/status` (không chỉ `/health`) để trạng thái kết nối phản ánh đúng. */
  readonly statusError?: ApiFailure | null;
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
  readonly proMode?: boolean;
  readonly onProModeChange?: (value: boolean) => void;
  /** Giao diện Đơn giản: thanh an toàn/vận hành gọn, không có NetworkSelector. */
  readonly compact?: boolean;
}

export interface TokenConnectFormProps {
  readonly draft: string;
  readonly onDraft: (value: string) => void;
  readonly onApply: (value: string) => void;
  readonly onClear: () => void;
  readonly applied: boolean;
  readonly unauthorized: string | null;
}

/**
 * Ô nhập "Mã kết nối" dùng chung cho màn mở đầu (first-run) và bảng "Khoá API" của Header.
 * DOM luôn có input `id="token"` `type="password"` (kể cả khi nằm trong `<details>` đóng).
 */
export function TokenConnectForm({
  draft,
  onDraft,
  onApply,
  onClear,
  applied,
  unauthorized
}: TokenConnectFormProps): ReactNode {
  const [confirming, setConfirming] = useState(false);
  const [showToken, setShowToken] = useState(false);
  const [copiedDraft, setCopiedDraft] = useState(false);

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
    const onKey = (e: KeyboardEvent): void => {
      if (e.key === 'Escape') setConfirming(false);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  return (
    <div
      className="card p-2.5 flex items-center justify-between gap-3 flex-wrap min-w-0 token-connect-form"
      role="region"
      aria-label="Kết nối bằng mã kết nối"
    >
      <div className="flex items-center gap-2 flex-wrap min-w-0">
        <label className="text-xs font-semibold text-[var(--text-primary)]" htmlFor="token">
          Mã kết nối:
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
              }
              if (e.key === 'Escape') onDraft('');
            }}
            placeholder="Dán mã kết nối từ ATH-Bot.exe…"
            aria-describedby="token-state"
          />
          <button
            type="button"
            className="token-btn-icon"
            onClick={() => setShowToken(!showToken)}
            title={showToken ? 'Ẩn mã kết nối' : 'Hiện mã kết nối'}
            aria-label={showToken ? 'Ẩn mã kết nối' : 'Hiện mã kết nối'}
          >
            <span>{showToken ? 'Ẩn' : 'Hiện'}</span>
          </button>
          {draft !== '' ? (
            <button
              type="button"
              className="token-btn-icon"
              onClick={() => void handleCopyDraft(draft)}
              title={copiedDraft ? 'Đã sao chép mã kết nối!' : 'Sao chép mã kết nối'}
              aria-label={copiedDraft ? 'Đã sao chép mã kết nối' : 'Sao chép mã kết nối'}
            >
              <span>{copiedDraft ? 'OK' : 'Chép'}</span>
            </button>
          ) : null}
        </div>
        <Btn
          kind="primary"
          small
          onClick={() => onApply(draft.trim())}
          disabled={draft.trim() === ''}
        >
          Áp dụng
        </Btn>
        {applied || confirming ? (
          <Btn
            kind="normal"
            small
            onClick={() => {
              if (!confirming) {
                setConfirming(true);
                return;
              }
              setConfirming(false);
              onClear();
            }}
            title={confirming ? 'Bấm lần nữa để xoá mã kết nối khỏi bộ nhớ' : 'Ngắt kết nối và xoá mã kết nối khỏi bộ nhớ (2 bước)'}
          >
            {confirming ? 'Xác nhận ngắt (2/2)' : 'Ngắt kết nối'}
          </Btn>
        ) : null}
      </div>
      <span className="text-xs text-[var(--text-secondary)]">
        {unauthorized !== null
          ? unauthorized
          : 'Mở ATH-Bot.exe → bấm “Mở Dashboard” để tự kết nối (hoặc bấm “Chép mã kết nối” rồi dán vào đây).'}
      </span>
    </div>
  );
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
  statusError = null,
  health,
  visible,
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
  halted,
  proMode = false,
  onProModeChange,
  compact = false
}: HeaderProps): ReactNode {
  const [tokenPanelOpen, setTokenPanelOpen] = useState(false);
  const [haltConfirming, setHaltConfirming] = useState(false);
  const [haltLoading, setHaltLoading] = useState(false);
  const [haltStatus, setHaltStatus] = useState<string | null>(null);
  const [resumeConfirming, setResumeConfirming] = useState(false);
  const [resumeLoading, setResumeLoading] = useState(false);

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
      setHaltStatus(`Không dừng được bot: ${describeFailurePlain(toFailure(err))}`);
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
      setHaltStatus(`Không tiếp tục được bot: ${describeFailurePlain(toFailure(err))}`);
    } finally {
      setResumeLoading(false);
    }
  };

  const h = health.data;
  const rawMode = (mode ?? '').trim().toUpperCase();
  const modeTitle = formatModeLabel(rawMode);
  const connected = applied && unauthorized === null;
  const isHalted = halted === true || (haltStatus !== null && haltStatus.includes('HALTED') && halted !== false);
  const haltError = haltStatus !== null && !haltStatus.includes('HALTED') ? haltStatus : null;
  const statusSummary =
    statusError !== null ? ` · trạng thái bot: ${describeFailurePlain(statusError)}` : '';
  const healthSummary =
    health.error !== null
      ? `Mất kết nối máy chủ: ${describeFailurePlain(health.error)}${statusSummary}`
      : h === null
        ? `Đang kết nối /health...${statusSummary}`
        : `/health OK · ${h.local ? 'Loopback 127.0.0.1' : 'Non-loopback'} · Uptime ${(h.uptimeMs / 3_600_000).toFixed(2)}h · ${visible ? 'Poll 3s' : 'Tab ẩn (tạm dừng)'}${statusSummary}`;
  const apiFailed = health.error !== null || statusError !== null;
  // Trạng thái kết nối THẬT: gộp auth + /health + /api/status, không hiện "API OK" xanh khi chưa xác thực.
  const connectionTone: PillTone =
    unauthorized !== null
      ? 'bad'
      : !applied
        ? 'warn'
        : apiFailed
          ? 'bad'
          : h === null
            ? 'default'
            : h.ok
              ? 'ok'
              : 'bad';
  const connectionText =
    unauthorized !== null
      ? '401 · Sai mã kết nối'
      : !applied
        ? 'Chưa kết nối'
        : apiFailed
          ? 'Mất kết nối'
          : h === null
            ? 'Đang kết nối…'
            : h.ok
              ? 'Đã kết nối'
              : 'Mất kết nối';

  return (
    <>
      <header className={`card hdr hdr-bar${compact ? ' hdr-compact' : ''}`}>
        <div className="flex items-center gap-2 flex-wrap min-w-0" role="status" aria-live="polite">
          <span
            className="radar-dot"
            data-state={unauthorized !== null || apiFailed ? 'bad' : !applied ? 'warn' : h?.ok ? 'ok' : 'warn'}
            data-paused={!visible ? 'true' : undefined}
            title={healthSummary}
          />
          {proMode ? (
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
          ) : null}
          <Pill
            tone={isLiveMode(rawMode) ? 'warn' : 'default'}
            title={
              modeTitle === null
                ? 'Chưa đọc được chế độ vận hành'
                : `Chế độ vận hành: ${modeTitle}`
            }
          >
            {modeTitle ?? 'Chế độ: —'}
          </Pill>
          <span id="token-state">
            <Pill tone={connectionTone} title={healthSummary}>
              {connectionText}
            </Pill>
          </span>
          {isHalted ? (
            <Pill tone="bad" title="Kill Switch đang kích hoạt (halted = true từ /api/status)">
              ĐANG DỪNG KHẨN CẤP
            </Pill>
          ) : null}
        </div>

        <div className="flex items-center gap-2 flex-wrap min-w-0">
          {onProModeChange ? (
            <span className="v5-mobile-pro-toggle">
              <Btn kind="normal" small onClick={() => onProModeChange(!proMode)}>
                {proMode ? '← Giao diện Đơn giản' : 'Mở Nâng cao (Pro)'}
              </Btn>
            </span>
          ) : null}
          {connected ? (
            <Btn
              kind="normal"
              small
              onClick={() => setTokenPanelOpen((v) => !v)}
              title="Đổi hoặc ngắt kết nối bằng mã kết nối"
            >
              {tokenPanelOpen ? 'Đóng' : 'Mã kết nối'}
            </Btn>
          ) : null}
          <Btn
            kind="danger"
            disabled={haltLoading || !connected}
            onClick={() => {
              void handleHalt();
            }}
            title={
              !connected
                ? 'Cần xác thực bằng mã kết nối đúng để dùng Dừng khẩn cấp'
                : haltConfirming
                  ? 'Bấm lần nữa để gửi lệnh DỪNG KHẨN CẤP (/api/halt)'
                  : 'DỪNG KHẨN CẤP toàn bộ bot (2 bước)'
            }
          >
            {haltLoading ? 'Đang HALT…' : haltConfirming ? 'XÁC NHẬN HALT' : 'Dừng khẩn cấp'}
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
              {resumeLoading ? 'Đang mở…' : resumeConfirming ? 'XÁC NHẬN TIẾP TỤC' : 'Tiếp tục'}
            </Btn>
          ) : null}

          {haltError !== null ? (
            <Pill tone="bad" title={haltError}>
              {haltError}
            </Pill>
          ) : null}
        </div>
      </header>

      {!applied || unauthorized !== null || tokenPanelOpen ? (
        <TokenConnectForm
          draft={draft}
          onDraft={onDraft}
          onApply={(value) => {
            onApply(value);
            setTokenPanelOpen(false);
          }}
          onClear={() => {
            setTokenPanelOpen(false);
            onClear();
          }}
          applied={applied}
          unauthorized={unauthorized}
        />
      ) : null}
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
