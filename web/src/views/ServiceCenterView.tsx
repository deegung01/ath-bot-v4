import { useEffect, useState, type ReactNode } from 'react';

import {
  describeFailurePlain,
  encryptSecrets,
  ENV_API_BASE,
  fetchDiagnostics,
  fetchExecutionReadiness,
  fetchFleetInstances,
  fetchRuntimeConfig,
  fetchServiceInfo,
  getApiBase,
  isAbort,
  setApiBase,
  toFailure,
  updateRuntimeConfig
} from '../api';
import { classifySector, sectorDisplayLabel } from '../basket';
import {
  isSupportedPair,
  type SupportedTradingPair
} from '../components/MarketScannerBar';
import { modeLabel as formatModeLabel } from '../mode';
import { pairsForNetwork } from '../pairMeta';
import { rotationExplanation, rotationModelFrom } from '../rotation';
import { SectorTag } from '../components/BasketAdvisor';
import { Btn, Pill } from '../components/ui';
import type { Poll } from '../poll';
import type {
  ConfigSummaryPayload,
  ExecutionReadinessPayload,
  FleetPayload,
  LicenseStatusPayload,
  RuntimeConfigPatch,
  ServiceInfoPayload,
  V4PortfolioPayload
} from '../types';

export interface ServiceCenterViewProps {
  readonly token: string;
  /** `true` khi đã đăng nhập bằng cookie phiên HttpOnly (không có Bearer token trong RAM). */
  readonly sessionAuth?: boolean;
  readonly license: Poll<LicenseStatusPayload>;
  readonly onRefreshAll: () => void;
  readonly onBack: () => void;
  /** Chế độ Đơn giản: ẩn các khối Cloud/Fleet/Hướng dẫn kỹ thuật. */
  readonly lite?: boolean;
  readonly network?: string | null;
  /** Poll dùng chung `/api/v4/portfolio` — nguồn mô hình xoay vòng thật (không hardcode mạng/rổ). */
  readonly v4Portfolio?: Poll<V4PortfolioPayload>;
}

const SUPABASE_SQL_SNIPPET = `CREATE TABLE IF NOT EXISTS public.pair_states (network TEXT NOT NULL, pair TEXT NOT NULL, state_json JSONB NOT NULL, updated_ms BIGINT NOT NULL, PRIMARY KEY (network, pair));
CREATE TABLE IF NOT EXISTS public.orders (id TEXT PRIMARY KEY, client_order_id TEXT UNIQUE NOT NULL, network TEXT NOT NULL, pair TEXT NOT NULL, side TEXT NOT NULL, status TEXT NOT NULL, amount_in TEXT NOT NULL, min_amount_out TEXT NOT NULL, amount_out TEXT, tx_hash TEXT, fee_tier INTEGER, nonce BIGINT, last_valid_block_height BIGINT, error_code TEXT, error_message TEXT, created_ms BIGINT NOT NULL, updated_ms BIGINT NOT NULL);
CREATE UNIQUE INDEX IF NOT EXISTS idx_orders_active_per_pair ON public.orders (network, pair) WHERE status IN ('CREATED','QUOTED','APPROVED','SIGNED','BROADCAST','CONFIRMING','UNKNOWN');
CREATE TABLE IF NOT EXISTS public.runtime_config (key TEXT PRIMARY KEY, value_json JSONB NOT NULL, updated_ms BIGINT NOT NULL);
CREATE TABLE IF NOT EXISTS public.trades (trade_id TEXT PRIMARY KEY, cycle_id TEXT, intent_id TEXT, tx_hash TEXT, side TEXT NOT NULL, at_ms BIGINT NOT NULL, amount_in TEXT, amount_out TEXT, amount_in_symbol TEXT, amount_out_symbol TEXT, fill_price_usd DOUBLE PRECISION, value_usd DOUBLE PRECISION, pool_fee_bps DOUBLE PRECISION, gas_usd DOUBLE PRECISION, realized_pnl_usd DOUBLE PRECISION, mode TEXT NOT NULL, note TEXT);
CREATE TABLE IF NOT EXISTS public.bot_events (id BIGSERIAL PRIMARY KEY, at_ms BIGINT NOT NULL, event TEXT NOT NULL, payload JSONB NOT NULL DEFAULT '{}'::jsonb);
CREATE TABLE IF NOT EXISTS public.bot_instances (instance_id TEXT PRIMARY KEY, license_key TEXT, name TEXT NOT NULL, deployment_mode TEXT NOT NULL, network TEXT NOT NULL, execution_mode TEXT NOT NULL DEFAULT 'PAPER', last_heartbeat_ms BIGINT, status TEXT NOT NULL DEFAULT 'IDLE', created_at TIMESTAMPTZ NOT NULL DEFAULT NOW());
ALTER TABLE public.pair_states ENABLE ROW LEVEL SECURITY; ALTER TABLE public.orders ENABLE ROW LEVEL SECURITY; ALTER TABLE public.runtime_config ENABLE ROW LEVEL SECURITY; ALTER TABLE public.trades ENABLE ROW LEVEL SECURITY; ALTER TABLE public.bot_events ENABLE ROW LEVEL SECURITY; ALTER TABLE public.bot_instances ENABLE ROW LEVEL SECURITY;`;

function formatApiError(e: unknown): string {
  return describeFailurePlain(toFailure(e));
}

export function ServiceCenterView({
  token,
  sessionAuth = false,
  license,
  onRefreshAll,
  onBack,
  lite = false,
  network = null,
  v4Portfolio
}: ServiceCenterViewProps): ReactNode {
  const connected = token !== '' || sessionAuth;
  const [endpointDraft, setEndpointDraft] = useState<string>(() => getApiBase());
  const [endpointMsg, setEndpointMsg] = useState<string | null>(null);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [encrypting, setEncrypting] = useState(false);
  const [securityMsg, setSecurityMsg] = useState<string | null>(null);
  const [securityErr, setSecurityErr] = useState<string | null>(null);

  const [serviceInfo, setServiceInfo] = useState<ServiceInfoPayload | null>(null);
  const [configSummary, setConfigSummary] = useState<ConfigSummaryPayload | null>(null);
  const [configLoading, setConfigLoading] = useState(false);
  const [configError, setConfigError] = useState<string | null>(null);
  const [hotSaving, setHotSaving] = useState(false);
  const [hotMsg, setHotMsg] = useState<string | null>(null);
  /** `null` = chưa tải được cấu hình/chưa biết mạng ⇒ chưa chọn cặp chính (không đoán cứng cặp). */
  const [hotPair, setHotPair] = useState<SupportedTradingPair | null>(null);
  const [hotCapMode, setHotCapMode] = useState<'AUTO' | 'MANUAL'>('AUTO');
  const [hotTargetVol, setHotTargetVol] = useState<number>(28);
  const [hotTargetVolDraft, setHotTargetVolDraft] = useState<string>('28');
  const [hotKelly, setHotKelly] = useState<number>(0.35);
  const [hotKellyDraft, setHotKellyDraft] = useState<string>('0.35');
  const [hotJito, setHotJito] = useState<boolean>(false);
  const [hotSizePct, setHotSizePct] = useState<number>(95);
  const [hotSizePctDraft, setHotSizePctDraft] = useState<string>('95');
  const [hotSlBps, setHotSlBps] = useState<number>(350);
  const [hotSlBpsDraft, setHotSlBpsDraft] = useState<string>('350');
  const [hotTrailActBps, setHotTrailActBps] = useState<number>(400);
  const [hotTrailActBpsDraft, setHotTrailActBpsDraft] = useState<string>('400');
  const [hotTrailDistBps, setHotTrailDistBps] = useState<number>(300);
  const [hotTrailDistBpsDraft, setHotTrailDistBpsDraft] = useState<string>('300');
  const [hotMaxGas, setHotMaxGas] = useState<number>(0.025);
  const [hotMaxGasDraft, setHotMaxGasDraft] = useState<string>('0.025');
  const [readiness, setReadiness] = useState<ExecutionReadinessPayload | null>(null);
  const [readinessLoading, setReadinessLoading] = useState(false);
  const [fleet, setFleet] = useState<FleetPayload | null>(null);
  const [fleetLoading, setFleetLoading] = useState(false);
  const [diagLoading, setDiagLoading] = useState(false);
  const [diagMsg, setDiagMsg] = useState<string | null>(null);

  const copySnippet = async (id: string, text: string): Promise<void> => {
    try {
      await navigator.clipboard.writeText(text);
      setCopiedKey(id);
      window.setTimeout(() => setCopiedKey(null), 2000);
    } catch {
      // clipboard fallback ignored
    }
  };

  const loadFleet = (): void => {
    if (!connected) return;
    setFleetLoading(true);
    const controller = new AbortController();
    fetchFleetInstances(token, controller.signal)
      .then((data) => setFleet(data))
      .catch(() => {})
      .finally(() => setFleetLoading(false));
  };

  useEffect(() => {
    const controller = new AbortController();
    fetchServiceInfo(controller.signal)
      .then((data) => setServiceInfo(data))
      .catch(() => {});
    return () => controller.abort();
  }, [endpointDraft]);

  const clampTargetVol = (n: number): number => Math.min(60, Math.max(5, Math.round(n * 10) / 10));
  const clampKelly = (n: number): number => Math.min(1.0, Math.max(0.05, Math.round(n * 100) / 100));
  const clampSizePct = (n: number): number => Math.min(95, Math.max(5, Math.round(n)));
  const clampSlBps = (n: number): number => Math.min(1500, Math.max(100, Math.round(n)));
  const clampTrailActBps = (n: number): number => Math.min(2000, Math.max(100, Math.round(n)));
  const clampTrailDistBps = (n: number): number => Math.min(1500, Math.max(100, Math.round(n)));
  const clampMaxGas = (n: number): number => Math.min(1.0, Math.max(0.005, Math.round(n * 1000) / 1000));

  const resolveNumericDraft = (raw: string, fallback: number, clamp: (n: number) => number): number => {
    const trimmed = raw.trim();
    if (trimmed === '') return clamp(fallback);
    const parsed = Number(trimmed);
    return Number.isFinite(parsed) && parsed > 0 ? clamp(parsed) : clamp(fallback);
  };

  const commitTargetVol = (raw: string): number => {
    const val = resolveNumericDraft(raw, hotTargetVol, clampTargetVol);
    setHotTargetVol(val);
    setHotTargetVolDraft(String(val));
    return val;
  };
  const commitKelly = (raw: string): number => {
    const val = resolveNumericDraft(raw, hotKelly, clampKelly);
    setHotKelly(val);
    setHotKellyDraft(String(val));
    return val;
  };
  const commitSizePct = (raw: string): number => {
    const val = resolveNumericDraft(raw, hotSizePct, clampSizePct);
    setHotSizePct(val);
    setHotSizePctDraft(String(val));
    return val;
  };
  const commitSlBps = (raw: string): number => {
    const val = resolveNumericDraft(raw, hotSlBps, clampSlBps);
    setHotSlBps(val);
    setHotSlBpsDraft(String(val));
    return val;
  };
  const commitTrailActBps = (raw: string): number => {
    const val = resolveNumericDraft(raw, hotTrailActBps, clampTrailActBps);
    setHotTrailActBps(val);
    setHotTrailActBpsDraft(String(val));
    return val;
  };
  const commitTrailDistBps = (raw: string): number => {
    const val = resolveNumericDraft(raw, hotTrailDistBps, clampTrailDistBps);
    setHotTrailDistBps(val);
    setHotTrailDistBpsDraft(String(val));
    return val;
  };
  const commitMaxGas = (raw: string): number => {
    const val = resolveNumericDraft(raw, hotMaxGas, clampMaxGas);
    setHotMaxGas(val);
    setHotMaxGasDraft(String(val));
    return val;
  };

  const syncHotDraftFromSummary = (data: ConfigSummaryPayload): void => {
    if (typeof data.tradingPair === 'string' && isSupportedPair(data.tradingPair)) {
      const allowedOnNetwork = pairsForNetwork(data.network ?? network ?? '').some((m) => m.pair === data.tradingPair);
      setHotPair(allowedOnNetwork ? data.tradingPair : null);
    }
    if (data.capitalMode === 'AUTO' || data.capitalMode === 'MANUAL') {
      setHotCapMode(data.capitalMode);
    }
    if (typeof data.targetVolPct === 'number' && Number.isFinite(data.targetVolPct)) {
      setHotTargetVol(data.targetVolPct);
      setHotTargetVolDraft(String(data.targetVolPct));
    }
    if (typeof data.kellyFraction === 'number' && Number.isFinite(data.kellyFraction)) {
      setHotKelly(data.kellyFraction);
      setHotKellyDraft(String(data.kellyFraction));
    }
    if (typeof data.solanaJitoEnabled === 'boolean') {
      setHotJito(data.solanaJitoEnabled);
    } else if (typeof data.jitoEnabled === 'boolean') {
      setHotJito(data.jitoEnabled);
    }
    const normalizedPct = data.orderSizePct <= 1 ? data.orderSizePct * 100 : data.orderSizePct;
    if (Number.isFinite(normalizedPct) && normalizedPct >= 5 && normalizedPct <= 95) {
      const rounded = Math.round(normalizedPct);
      setHotSizePct(rounded);
      setHotSizePctDraft(String(rounded));
    }
    if (Number.isFinite(data.hardSlBps)) {
      setHotSlBps(data.hardSlBps);
      setHotSlBpsDraft(String(data.hardSlBps));
    }
    if (Number.isFinite(data.trailActivateBps)) {
      setHotTrailActBps(data.trailActivateBps);
      setHotTrailActBpsDraft(String(data.trailActivateBps));
    }
    if (Number.isFinite(data.trailDistanceBps)) {
      setHotTrailDistBps(data.trailDistanceBps);
      setHotTrailDistBpsDraft(String(data.trailDistanceBps));
    }
    if (Number.isFinite(data.maxGasUsd)) {
      setHotMaxGas(data.maxGasUsd);
      setHotMaxGasDraft(String(data.maxGasUsd));
    }
  };

  const loadConfigSummary = (): void => {
    if (!connected) {
      setConfigSummary(null);
      setConfigError(null);
      return;
    }
    setConfigLoading(true);
    setConfigError(null);
    const controller = new AbortController();
    fetchRuntimeConfig(token, controller.signal)
      .then((data) => {
        setConfigSummary(data);
        syncHotDraftFromSummary(data);
      })
      .catch((e: unknown) => {
        if (!isAbort(e)) setConfigError(formatApiError(e));
      })
      .finally(() => setConfigLoading(false));
  };

  const handleApplyHotConfig = async (): Promise<void> => {
    if (!connected) return;
    if (hotPair === null || effectiveHotPair === null) {
      setHotMsg('Chưa chọn cặp chính — hãy chọn một cặp trong danh sách (hoặc bấm “Đọc lại”) trước khi áp dụng.');
      return;
    }
    setHotSaving(true);
    setHotMsg(null);
    const controller = new AbortController();
    const nextTargetVol = commitTargetVol(hotTargetVolDraft);
    const nextKelly = commitKelly(hotKellyDraft);
    const nextSizePct = commitSizePct(hotSizePctDraft);
    const nextSlBps = commitSlBps(hotSlBpsDraft);
    const nextTrailActBps = commitTrailActBps(hotTrailActBpsDraft);
    const nextTrailDistBps = commitTrailDistBps(hotTrailDistBpsDraft);
    const nextMaxGas = commitMaxGas(hotMaxGasDraft);
    const patch: RuntimeConfigPatch = {
      tradingPair: effectiveHotPair,
      capitalMode: hotCapMode,
      targetVolPct: nextTargetVol,
      kellyFraction: nextKelly,
      solanaJitoEnabled: hotJito,
      orderSizePct: nextSizePct,
      hardSlBps: nextSlBps,
      trailActivateBps: nextTrailActBps,
      trailDistanceBps: nextTrailDistBps,
      maxGasUsd: nextMaxGas
    };
    try {
      const updated = await updateRuntimeConfig(token, patch, controller.signal);
      setConfigSummary(updated);
      syncHotDraftFromSummary(updated);
      setHotMsg('Đã áp dụng & lưu cấu hình — hiệu lực ngay.');
      onRefreshAll();
    } catch (e) {
      setHotMsg(`Lỗi lưu cấu hình nóng: ${formatApiError(e)}`);
    } finally {
      setHotSaving(false);
    }
  };

  const loadReadiness = (): void => {
    if (!connected) {
      setReadiness(null);
      return;
    }
    setReadinessLoading(true);
    const controller = new AbortController();
    fetchExecutionReadiness(token, controller.signal)
      .then((data) => setReadiness(data))
      .catch(() => {})
      .finally(() => setReadinessLoading(false));
  };

  useEffect(() => {
    if (connected) loadFleet();
  }, [token, endpointDraft, connected]);

  useEffect(() => {
    loadReadiness();
  }, [token, endpointDraft, connected]);

  useEffect(() => {
    if (!connected) {
      setConfigSummary(null);
      setConfigError(null);
      return undefined;
    }
    const controller = new AbortController();
    setConfigLoading(true);
    setConfigError(null);
    fetchRuntimeConfig(token, controller.signal)
      .then((data) => {
        setConfigSummary(data);
        syncHotDraftFromSummary(data);
      })
      .catch((e: unknown) => {
        if (!isAbort(e)) setConfigError(formatApiError(e));
      })
      .finally(() => setConfigLoading(false));
    return () => controller.abort();
  }, [token, endpointDraft, connected]);

  // Phase 2.1 — mã hóa tại chỗ secret plaintext trong `.env` (DPAPI) rồi đọc lại config summary.
  const handleEncryptSecrets = async (): Promise<void> => {
    if (encrypting || !connected) return;
    setEncrypting(true);
    setSecurityMsg(null);
    setSecurityErr(null);
    const controller = new AbortController();
    try {
      const result = await encryptSecrets(token, controller.signal);
      const remaining = result.remainingPlaintextKeys ?? [];
      const encrypted = result.encryptedKeys ?? [];
      if (remaining.length > 0) {
        setSecurityErr(
          `Đã khoá ${encrypted.length} khoá nhưng còn ${remaining.join(', ')} chưa khoá được — hãy kiểm tra quyền ghi tệp cấu hình.`
        );
      } else {
        setSecurityMsg(`Đã khoá bảo vệ ${encrypted.length} khoá bí mật bằng tài khoản Windows của máy này.`);
      }
      try {
        const refreshed = await fetchRuntimeConfig(token, controller.signal);
        setConfigSummary(refreshed);
        syncHotDraftFromSummary(refreshed);
      } catch (e) {
        if (!isAbort(e)) {
          setSecurityErr(`Đã mã hóa xong nhưng không đọc lại được cấu hình: ${formatApiError(e)}`);
        }
      }
      onRefreshAll();
    } catch (e) {
      if (!isAbort(e)) {
        setSecurityErr(`Không khoá được khoá bí mật: ${formatApiError(e)}`);
      }
    } finally {
      setEncrypting(false);
    }
  };

  const handleApplyEndpoint = (target: string): void => {
    setApiBase(target);
    setEndpointDraft(target);
    setEndpointMsg(target === '' ? 'Đã chuyển sang Same-Origin (Local Desktop / Mặc định).' : `Đã trỏ API tới ${target}`);
    onRefreshAll();
  };

  const handleDownloadDiagnostics = async (): Promise<void> => {
    setDiagLoading(true);
    setDiagMsg(null);
    const controller = new AbortController();
    try {
      const bundle = await fetchDiagnostics(token, controller.signal);
      const blob = new Blob([JSON.stringify(bundle, null, 2)], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `ath-bot-diagnostics-${Date.now()}.json`;
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
      URL.revokeObjectURL(url);
      setDiagMsg('Đã tải xuống gói chẩn đoán an toàn (0 secret, 0 private key).');
    } catch (e) {
      setDiagMsg(formatApiError(e));
    } finally {
      setDiagLoading(false);
    }
  };

  const lic = license.data;
  const activeTier = lic?.planTier ?? 'FULL';
  const isSolana = String(network ?? configSummary?.network ?? '').toLowerCase().includes('solana');
  const pairOptions = pairsForNetwork(configSummary?.network ?? network ?? '');
  // Phase 2.1 — cờ cảnh báo bảo mật từ /api/config/summary (chỉ tên khoá, không có giá trị secret).
  const security = configSummary?.security ?? null;
  const plaintextDetected =
    configSummary?.plaintextSecretsDetected === true || security?.plaintextSecretsDetected === true;
  const plaintextKeys = security?.plaintextSecretKeys ?? [];
  const serviceRoleInDesktop =
    configSummary?.serviceRoleInDesktop === true || security?.serviceRoleInDesktop === true;

  // Cặp chính đang chọn chỉ dùng để hiển thị/tín hiệu; TOP-1, không chấm điểm rổ trên 1 cặp.
  const effectiveHotPair = hotPair !== null && pairOptions.some((m) => m.pair === hotPair) ? hotPair : null;
  // Mô hình xoay vòng thật từ `/api/v4/portfolio` (rổ tín hiệu, cặp thực thi, mạng, preset).
  const rotationModel = rotationModelFrom(v4Portfolio?.data ?? null, configSummary?.network ?? network ?? null);
  const rotationNote = rotationExplanation(rotationModel);
  const execPairSet = new Set(rotationModel.execPairs.map((p) => p.toUpperCase()));
  const rotationModelReady = rotationModel.execKnown && rotationModel.universe.length > 0;
  const currentBase = getApiBase();
  const healthTarget = `${currentBase === '' ? 'https://<ten-service>.onrender.com' : currentBase}/health`;
  const renderEnvSnippet = [
    'CLOUD_MODE=true',
    'MODE=PAPER',
    'EXECUTION_MODE=PAPER',
    'STRATEGY_VERSION=V4',
    'V4_TARGET_VOL_PCT=28',
    'V4_KELLY_FRACTION=0.35',
    'SOLANA_JITO_ENABLED=false',
    'DASHBOARD_AUTH_TOKEN=<ma-ket-noi-32-ky-tu>',
    'SUPABASE_URL=https://<project>.supabase.co',
    'SUPABASE_SERVICE_ROLE_KEY=<service_role_key>',
    'CORS_ALLOWED_ORIGIN=https://<ten-app-cua-ban>.vercel.app'
  ].join('\n');

  const strategyInfo = (
    <div className="svc-field">
      <span className="svc-field-label">Chiến lược</span>
      <div className="input svc-readonly">Chiến lược cố định: ATH V4 · Xoay vòng đa mã 1D</div>
    </div>
  );

  const targetVolField = (
    <label className="svc-field">
      <span className="svc-field-label">Dao động mục tiêu (%/năm)</span>
      <input
        className="input font-mono"
        type="number"
        min={5}
        max={60}
        step={1}
        value={hotTargetVolDraft}
        onChange={(e) => setHotTargetVolDraft(e.target.value)}
        onBlur={(e) => commitTargetVol(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter') commitTargetVol(e.currentTarget.value);
        }}
      />
    </label>
  );

  const kellyField = (
    <label className="svc-field">
      <span className="svc-field-label">Hệ số Kelly (λK)</span>
      <input
        className="input font-mono"
        type="number"
        min={0.05}
        max={1.0}
        step={0.05}
        value={hotKellyDraft}
        onChange={(e) => setHotKellyDraft(e.target.value)}
        onBlur={(e) => commitKelly(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter') commitKelly(e.currentTarget.value);
        }}
      />
    </label>
  );

  const jitoField = isSolana ? (
    <label className="svc-field">
      <span className="svc-field-label">Solana Jito Bundle</span>
      <select
        className="input"
        value={hotJito ? 'true' : 'false'}
        onChange={(e) => setHotJito(e.target.value === 'true')}
      >
        <option value="false">TẮT (Standard RPC)</option>
        <option value="true">BẬT (Jito MEV Tip)</option>
      </select>
    </label>
  ) : null;

  const capModeField = (
    <label className="svc-field">
      <span className="svc-field-label">Quản lý vốn</span>
      <select
        className="input"
        value={hotCapMode}
        onChange={(e) => setHotCapMode(e.target.value as 'AUTO' | 'MANUAL')}
      >
        <option value="AUTO">Tự động theo rủi ro</option>
        <option value="MANUAL">Tự chọn tỷ lệ</option>
      </select>
    </label>
  );

  const sizeField = (
    <label
      className="svc-field"
      title={
        hotCapMode === 'MANUAL'
          ? 'Tỷ lệ tối đa cho một lệnh khi bạn tự chọn tỷ lệ'
          : 'Trần tối đa cho một lệnh khi Quản lý vốn = Tự động. Tỷ trọng thực tế từng lệnh (vd 0.5% ở Tổng quan Pro) do tín hiệu và dao động quyết định, thường thấp hơn trần này.'
      }
    >
      <span className="svc-field-label">
        {hotCapMode === 'MANUAL' ? 'Cỡ lệnh (%) (5–95)' : 'Trần cỡ lệnh tối đa (AUTO)'}
      </span>
      {hotCapMode === 'MANUAL' ? (
        <input
          className="input"
          type="number"
          min={5}
          max={95}
          value={hotSizePctDraft}
          onChange={(e) => setHotSizePctDraft(e.target.value)}
          onBlur={(e) => commitSizePct(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') commitSizePct(e.currentTarget.value);
          }}
        />
      ) : (
        <div className="input svc-readonly">
          {configSummary?.effectiveOrderSizePct !== undefined
            ? `Tự động · tối đa ${configSummary.effectiveOrderSizePct.toFixed(0)}%`
            : 'Tự động'}
        </div>
      )}
      {hotCapMode === 'AUTO' ? (
        <span className="svc-hint">
          Đây là trần tối đa; tỷ trọng thực tế từng lệnh (vd 0.5% ở Tổng quan Pro) thường thấp hơn tùy tín hiệu.
        </span>
      ) : null}
    </label>
  );

  const pairPickerBlock = (
    <div className="svc-pairs">
      <span className="svc-field-label">Cặp chính (xem biểu đồ/tín hiệu)</span>
      <p className="svc-hint svc-rotation-note">{rotationNote}</p>
      <div className="pair-option-grid" role="group" aria-label="Chọn cặp chính hiển thị">
        {pairOptions.map((m) => {
          const selected = effectiveHotPair === m.pair;
          const watchOnly = rotationModelReady && !execPairSet.has(m.pair.toUpperCase());
          return (
            <button
              key={m.pair}
              type="button"
              onClick={() => {
                if (isSupportedPair(m.pair)) setHotPair(m.pair);
              }}
              className={`pair-option${selected ? ' selected' : ''}${watchOnly ? ' is-watch-only' : ''}`}
              aria-pressed={selected}
              title={
                watchOnly
                  ? `${m.pair} nằm ngoài rổ thực thi hiện tại — chỉ theo dõi/đối soát, không vào lệnh`
                  : `Chọn ${m.pair} làm cặp chính hiển thị`
              }
            >
              <span className="pair-option-dot" style={{ background: m.color }} />
              <span className="pair-option-body">
                <strong>
                  {m.ticker} <SectorTag sector={classifySector(m.pair)} label={sectorDisplayLabel(m.pair)} />
                </strong>
                <span>{m.name}</span>
                {watchOnly ? <span className="pair-watch-only">Chỉ theo dõi</span> : null}
              </span>
              {selected ? <span className="pair-option-check">✓</span> : null}
            </button>
          );
        })}
      </div>
      <span className="svc-hint">
        {effectiveHotPair === null
          ? 'Chưa chọn cặp chính — hãy chọn một cặp (hoặc bấm “Đọc lại” nếu cấu hình chưa tải được).'
          : 'Cặp chính chỉ đổi mã xem trên biểu đồ/tín hiệu — bot vẫn xoay vòng rổ đa mã. Bấm “Áp dụng ngay” để lưu.'}
        {rotationModelReady
          ? ` Danh sách gồm ${pairOptions.length} cặp được phép trên mạng; rổ hiện tại thực thi ${rotationModel.execPairs.length} cặp, các cặp gắn “Chỉ theo dõi” không vào lệnh.`
          : ''}
      </span>
    </div>
  );

  const riskFields = (
    <>
      <label className="svc-field">
        <span className="svc-field-label">Hard SL (bps)</span>
        <input
          className="input"
          type="number"
          min={100}
          max={1500}
          value={hotSlBpsDraft}
          onChange={(e) => setHotSlBpsDraft(e.target.value)}
          onBlur={(e) => commitSlBps(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') commitSlBps(e.currentTarget.value);
          }}
        />
      </label>
      <label className="svc-field">
        <span className="svc-field-label">Trail Activate (bps)</span>
        <input
          className="input"
          type="number"
          min={100}
          max={2000}
          value={hotTrailActBpsDraft}
          onChange={(e) => setHotTrailActBpsDraft(e.target.value)}
          onBlur={(e) => commitTrailActBps(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') commitTrailActBps(e.currentTarget.value);
          }}
        />
      </label>
      <label className="svc-field">
        <span className="svc-field-label">Trail Distance (bps)</span>
        <input
          className="input"
          type="number"
          min={100}
          max={1500}
          value={hotTrailDistBpsDraft}
          onChange={(e) => setHotTrailDistBpsDraft(e.target.value)}
          onBlur={(e) => commitTrailDistBps(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') commitTrailDistBps(e.currentTarget.value);
          }}
        />
      </label>
      <label className="svc-field">
        <span className="svc-field-label">Max Gas (USD)</span>
        <input
          className="input"
          type="number"
          step="0.005"
          min={0.005}
          max={1.0}
          value={hotMaxGasDraft}
          onChange={(e) => setHotMaxGasDraft(e.target.value)}
          onBlur={(e) => commitMaxGas(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') commitMaxGas(e.currentTarget.value);
          }}
        />
      </label>
    </>
  );

  const techLine = configSummary ? (
    <div className="svc-techline">
      Slippage trần: {configSummary.maxSlippageBps} bps · Circuit Breaker: Khoá {configSummary.circuitBreakerLockH}h sau{' '}
      {configSummary.circuitBreakerSlStreak} SL · DB {configSummary.supabaseEnabled ? 'BẬT' : 'TẮT'} · TG{' '}
      {configSummary.telegramEnabled ? 'BẬT' : 'TẮT'}
    </div>
  ) : null;

  const riskSummary = `Hard SL: -${(hotSlBps / 100).toFixed(2)}% · Chandelier Adaptive · Max Gas: $${hotMaxGas.toFixed(3)}`;

  const readinessModeTitle = formatModeLabel(readiness?.mode) ?? readiness?.mode ?? '';
  const readinessPill = (
    <Pill tone={readiness ? (readiness.liveReady ? 'ok' : 'warn') : 'default'}>
      {readiness
        ? readiness.liveReady
          ? 'SẴN SÀNG LIVE'
          : `${readinessModeTitle} · CHƯA MỞ LIVE`
        : 'CHƯA KIỂM TRA'}
    </Pill>
  );

  const readinessBody = readiness ? (
    <>
      <div className="svc-readiness-grid">
        {[
          { k: 'Kết nối máy chủ', ok: readiness.rpcOnline },
          { k: 'Danh sách cặp được phép', ok: readiness.allowlistLoaded },
          { k: 'Địa chỉ ví', ok: readiness.walletConfigured },
          { k: 'Khoá riêng', ok: readiness.privateKeyPresent },
          { k: 'Đã xác nhận LIVE', ok: readiness.liveConfirmOk },
          { k: 'Chưa kích hoạt dừng khẩn cấp', ok: !readiness.killSwitchHalted }
        ].map((item) => (
          <div key={item.k} className="svc-check">
            <span className="svc-check-k">{item.k}</span>
            <Pill tone={item.ok ? 'ok' : 'bad'}>{item.ok ? 'OK' : 'CHƯA'}</Pill>
          </div>
        ))}
      </div>
      {readiness.blockers.length > 0 ? (
        <details className="svc-sec-details">
          <summary>Chi tiết kỹ thuật ({readiness.blockers.length} điểm chặn)</summary>
          <div className="svc-techline">Điểm chặn LIVE: {readiness.blockers.join(' · ')}</div>
        </details>
      ) : null}
    </>
  ) : (
    <div className="svc-hint">
      {!connected
        ? 'Nhập mã kết nối để kiểm tra 6 chốt an toàn trước khi bật LIVE.'
        : 'Đang đọc /api/execution/readiness…'}
    </div>
  );

  const readinessBtn = (
    <Btn kind="normal" small disabled={readinessLoading || !connected} onClick={loadReadiness}>
      {readinessLoading ? 'Đang kiểm tra…' : 'Kiểm tra lại'}
    </Btn>
  );

  return (
    <div className="flex flex-col gap-4 min-w-0">
      <div className="flex items-center justify-between gap-2 flex-wrap">
        <div className="flex items-center gap-3 flex-wrap">
          <h2 className="appendix-title m-0 p-0 border-0">
            {lite ? 'Cài đặt & An toàn' : 'Cài đặt Bot & Kết nối Cloud'}
          </h2>
          <Pill tone="ok">
            {activeTier === 'FULL' ? 'Bản đầy đủ' : activeTier} ·{' '}
            {(() => {
              const dep = lic?.deploymentMode ?? serviceInfo?.deploymentMode ?? 'LOCAL';
              return dep === 'LOCAL' ? 'Máy này' : dep === 'CLOUD' ? 'Đám mây' : dep;
            })()}
          </Pill>
        </div>
        <Btn kind="normal" onClick={onBack}>
          ← Quay lại Tổng quan
        </Btn>
      </div>

      {/* Cảnh báo bảo mật Phase 2.1 — chỉ hiện khi có cờ thật từ config summary */}
      {plaintextDetected || serviceRoleInDesktop ? (
        <div className="flex flex-col gap-2 min-w-0" aria-label="Cảnh báo bảo mật">
          {plaintextDetected ? (
            <section className="svc-banner warn" role="alert">
              <div className="svc-banner-body">
                <span className="svc-banner-title">Thông tin nhạy cảm chưa được bảo vệ</span>
                <p className="svc-banner-text">
                  {plaintextKeys.length > 0 ? `Có ${plaintextKeys.length} ` : 'Có '}
                  khoá bí mật đang lưu dạng chữ thường trên máy. Bấm “Khoá bảo vệ ngay” để khoá lại bằng tài khoản
                  Windows — chỉ máy này mở được.
                </p>
                <details className="svc-sec-details">
                  <summary>Chi tiết kỹ thuật</summary>
                  <p className="svc-banner-text">
                    Phát hiện secret dạng plaintext trong tệp .env
                    {plaintextKeys.length > 0 ? ` (${plaintextKeys.join(', ')})` : ''}. Mã hoá bằng Windows DPAPI để
                    khoá không còn nằm dạng chữ thường trên đĩa.
                  </p>
                </details>
              </div>
              <div className="svc-banner-actions">
                <Btn
                  kind="primary"
                  small
                  disabled={encrypting || !connected}
                  onClick={() => void handleEncryptSecrets()}
                >
                  {encrypting ? 'Đang khoá bảo vệ…' : 'Khoá bảo vệ ngay'}
                </Btn>
              </div>
            </section>
          ) : null}
          {serviceRoleInDesktop ? (
            <section className="svc-banner danger" role="alert">
              <div className="svc-banner-body">
                <span className="svc-banner-title">Cấu hình cloud chưa an toàn cho bản desktop</span>
                <p className="svc-banner-text">
                  Máy đang dùng khoá quản trị Supabase có toàn quyền. Bản desktop chỉ nên dùng khoá công khai kèm quy
                  tắc bảo vệ dữ liệu — hãy xoá khoá quản trị khỏi tệp cấu hình.
                </p>
                <details className="svc-sec-details">
                  <summary>Chi tiết kỹ thuật</summary>
                  <p className="svc-banner-text">
                    SUPABASE_SERVICE_ROLE_KEY bỏ qua Row Level Security (RLS). Desktop chỉ nên dùng
                    SUPABASE_ANON_KEY + RLS — xoá SUPABASE_SERVICE_ROLE_KEY khỏi .env.
                  </p>
                </details>
              </div>
            </section>
          ) : null}
        </div>
      ) : null}

      {securityMsg !== null ? (
        <div className="svc-msg" role="status" aria-live="polite">
          {securityMsg}
        </div>
      ) : null}
      {securityErr !== null ? (
        <p className="msg err m-0" role="alert">
          {securityErr}
        </p>
      ) : null}

      {/* Hàng 1: Kết nối Hybrid (Local <-> Cloud) */}
      {lite ? null : (
      <section className="card flex flex-col gap-3 min-w-0" aria-label="Chuyển đổi Local và Cloud">
        <div className="flex items-center justify-between gap-2 flex-wrap">
          <h3 className="lbl m-0">Kết nối (Local Desktop ↔ Cloud Render)</h3>
          <Pill tone="default">
            {currentBase === '' ? 'Same-Origin' : currentBase}
          </Pill>
        </div>

        <div className="flex items-center gap-2 flex-wrap">
          <Btn
            kind={currentBase === '' || currentBase === 'http://127.0.0.1:8787' ? 'primary' : 'normal'}
            onClick={() => handleApplyEndpoint(ENV_API_BASE === '' ? '' : 'http://127.0.0.1:8787')}
          >
            Local Desktop (127.0.0.1:8787)
          </Btn>
          {ENV_API_BASE !== '' && (
            <Btn
              kind={currentBase === ENV_API_BASE ? 'primary' : 'normal'}
              onClick={() => handleApplyEndpoint(ENV_API_BASE)}
            >
              Cloud Mặc định
            </Btn>
          )}
          <label className="sr-only" htmlFor="cloud-endpoint-input">
            Cloud API URL
          </label>
          <input
            id="cloud-endpoint-input"
            type="url"
            value={endpointDraft}
            onChange={(e) => setEndpointDraft(e.target.value)}
            placeholder="https://ath-bot-api.onrender.com"
            className="flex-1 min-w-[200px] h-8 px-2.5 rounded border border-[var(--border-default)] bg-[var(--bg-input)] text-[var(--text-primary)] font-mono text-xs"
          />
          <Btn kind="normal" onClick={() => handleApplyEndpoint(endpointDraft)}>
            Áp dụng URL
          </Btn>
        </div>
        {endpointMsg && <div className="text-xs text-[var(--accent)]">{endpointMsg}</div>}
      </section>
      )}

      {/* Hàng 2: Cấu hình Bot hợp nhất (Xem & Áp dụng ngay) */}
      <section className="card svc-config flex flex-col gap-3 min-w-0" aria-label="Cấu hình bot">
        <div className="svc-config-head">
          <div className="svc-config-title">
            <h3 className="svc-h3">Cấu hình Bot</h3>
            <Pill tone={configSummary ? 'ok' : !connected ? 'warn' : 'bad'}>
              {configSummary
                ? `${configSummary.network.toUpperCase()} · ${formatModeLabel(configSummary.mode) ?? configSummary.mode} · ${configSummary.tradingPair ?? effectiveHotPair ?? '—'} · Xoay vòng 1D`
                : !connected
                  ? 'CHƯA KẾT NỐI'
                  : 'CHƯA ĐỌC ĐƯỢC'}
            </Pill>
          </div>
          <div className="svc-config-actions">
            <Btn kind="normal" small disabled={configLoading || !connected} onClick={loadConfigSummary}>
              {configLoading ? 'Đang đọc…' : 'Đọc lại'}
            </Btn>
            <Btn
              kind="primary"
              small
              disabled={hotSaving || !connected || effectiveHotPair === null}
              title={effectiveHotPair === null ? 'Chọn cặp chính trước khi áp dụng' : 'Áp dụng cấu hình ngay'}
              onClick={() => void handleApplyHotConfig()}
            >
              {hotSaving ? 'Đang áp dụng…' : 'Áp dụng ngay'}
            </Btn>
          </div>
        </div>

        {configError !== null && (
          <p className="msg err m-0">Không đọc được /api/config/summary: {configError}</p>
        )}

        {lite ? (
          <>
            <div className="svc-grid svc-grid-3">
              {strategyInfo}
              {capModeField}
              {sizeField}
            </div>
            {pairPickerBlock}
            <details className="adv-details">
              <summary>
                <span className="adv-title">Nâng cao</span>
                <span className="adv-hint">Rủi ro, phí &amp; Jito{isSolana ? ' (Solana)' : ''}</span>
              </summary>
              <div className="adv-body">
                <div className="svc-grid svc-grid-2">
                  {targetVolField}
                  {kellyField}
                  {jitoField}
                </div>
                <div className="svc-risk">
                  <div className="svc-field-label">Ngưỡng rủi ro</div>
                  <div className="svc-grid svc-grid-4">{riskFields}</div>
                  {techLine}
                </div>
              </div>
            </details>
          </>
        ) : (
          <>
            <div className="svc-grid svc-grid-4">
              {strategyInfo}
              {targetVolField}
              {kellyField}
              {jitoField}
              {capModeField}
              {sizeField}
            </div>
            {pairPickerBlock}
            <details className="adv-details">
              <summary>
                <span className="adv-title">Ngưỡng rủi ro nâng cao</span>
                <span className="adv-hint">{riskSummary}</span>
              </summary>
              <div className="adv-body">
                <div className="svc-grid svc-grid-4">{riskFields}</div>
                {techLine}
              </div>
            </details>
          </>
        )}

        {hotMsg && (
          <div className="svc-msg" role="status" aria-live="polite">
            {hotMsg}
          </div>
        )}
      </section>

      {/* Hàng 3: Giám sát Từ xa & Hỗ trợ Diagnostics */}
      {lite ? null : (
      <section className="card flex flex-col gap-3 min-w-0" aria-label="Giám sát dàn bot từ xa">
        <div className="flex items-center justify-between gap-2 flex-wrap">
          <div className="flex items-center gap-2 flex-wrap">
            <h3 className="lbl m-0">Giám sát Từ xa (Local + Cloud Fleet)</h3>
            <Pill tone="default">{fleet ? (fleet.source ?? 'local').toUpperCase() : 'CHƯA KẾT NỐI'}</Pill>
          </div>
          <div className="flex items-center gap-2 flex-wrap">
            <Btn kind="normal" small disabled={fleetLoading || !connected} onClick={loadFleet}>
              {fleetLoading ? 'Đang tải…' : 'Làm mới Fleet'}
            </Btn>
            <Btn
              kind="normal"
              small
              disabled={diagLoading || !connected}
              onClick={() => void handleDownloadDiagnostics()}
            >
              {diagLoading ? 'Đang tạo gói…' : 'Tải Diagnostics (.json)'}
            </Btn>
          </div>
        </div>

        <p className="text-xs text-[var(--text-secondary)] m-0">
          Máy Local tự đẩy nhịp tim (chỉ đọc, 0 private key) lên Supabase — mở Web Dashboard trên điện thoại hoặc máy khác vẫn theo dõi được bot Local không cần mở port.
        </p>
        {diagMsg && <div className="text-xs text-[var(--text-primary)]">{diagMsg}</div>}

        {fleet && fleet.instances.length > 0 ? (
          <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-2.5">
            {fleet.instances.map((inst) => (
              <div
                key={inst.instanceId}
                className="p-2.5 rounded border border-[var(--border-subtle)] bg-[var(--bg-elevated)] flex flex-col gap-1 text-xs"
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="font-semibold text-[var(--text-primary)] truncate">{inst.name}</span>
                  <Pill tone={inst.online ? 'ok' : 'bad'}>{inst.online ? 'ONLINE' : 'OFFLINE'}</Pill>
                </div>
                <div className="flex items-center justify-between text-[var(--text-secondary)] font-mono">
                  <span>{inst.deploymentMode} · {inst.network}</span>
                  <span>{inst.executionMode} · {inst.status}</span>
                </div>
              </div>
            ))}
          </div>
        ) : (
          <div className="text-xs text-[var(--text-muted)]">
            {!connected ? 'Nhập mã kết nối ở thanh trên để xem danh sách máy đang chạy.' : 'Chưa có máy nào đồng bộ heartbeat.'}
          </div>
        )}
      </section>
      )}

      {/* Kiểm tra Sẵn sàng LIVE (Execution Readiness) */}
      {lite ? (
        <details className="card svc-fold min-w-0">
          <summary className="svc-fold-summary">
            <span className="svc-h3">Kiểm tra Sẵn sàng LIVE</span>
            {readinessPill}
          </summary>
          <div className="svc-fold-body">
            <div className="svc-fold-actions">{readinessBtn}</div>
            {readinessBody}
          </div>
        </details>
      ) : (
        <section className="card flex flex-col gap-3 min-w-0" aria-label="Kiểm tra sẵn sàng LIVE">
          <div className="flex items-center justify-between gap-2 flex-wrap">
            <div className="flex items-center gap-2 flex-wrap">
              <h3 className="lbl m-0">Kiểm tra Sẵn sàng LIVE (Execution Readiness)</h3>
              {readinessPill}
            </div>
            {readinessBtn}
          </div>
          {readinessBody}
        </section>
      )}

      {/* Hàng 4: Bộ cài đặt Cloud Miễn phí 1-Click (Thu gọn mặc định) */}
      {lite ? null : (
      <details className="card min-w-0">
        <summary className="cursor-pointer font-semibold text-xs text-[var(--text-secondary)] select-none">
          Hướng dẫn Tự cài Cloud Miễn phí 4 Bước (Supabase · Render · UptimeRobot · Vercel — 0đ/tháng)
        </summary>
        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-4 gap-3 mt-3">
          <div className="p-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] flex flex-col justify-between gap-2">
            <div className="flex flex-col gap-1">
              <div className="font-semibold text-sm text-[var(--text-primary)]">1. Supabase Free</div>
              <p className="text-xs text-[var(--text-secondary)] m-0">
                Lưu trạng thái V4 (`pair_states`, `orders`, `runtime_config`) &amp; đồng bộ Local từ xa.
              </p>
            </div>
            <Btn kind="normal" onClick={() => void copySnippet('sql', SUPABASE_SQL_SNIPPET)}>
              {copiedKey === 'sql' ? 'Đã chép SQL!' : 'Chép mẫu SQL'}
            </Btn>
          </div>

          <div className="p-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] flex flex-col justify-between gap-2">
            <div className="flex flex-col gap-1">
              <div className="font-semibold text-sm text-[var(--text-primary)]">2. Render Free</div>
              <p className="text-xs text-[var(--text-secondary)] m-0">
                Chạy backend Rust 24/7 qua <span className="font-mono">render.yaml</span>.
              </p>
            </div>
            <Btn kind="normal" onClick={() => void copySnippet('env', renderEnvSnippet)}>
              {copiedKey === 'env' ? 'Đã chép cấu hình!' : 'Chép cấu hình Render'}
            </Btn>
          </div>

          <div className="p-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] flex flex-col justify-between gap-2">
            <div className="flex flex-col gap-1">
              <div className="font-semibold text-sm text-[var(--text-primary)]">3. UptimeRobot Free</div>
              <p className="text-xs text-[var(--text-secondary)] m-0">
                Ping <span className="font-mono">/health</span> mỗi 5 phút giữ Render chạy liên tục.
              </p>
            </div>
            <Btn kind="normal" onClick={() => void copySnippet('health', healthTarget)}>
              {copiedKey === 'health' ? 'Đã chép link!' : 'Chép link /health'}
            </Btn>
          </div>

          <div className="p-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] flex flex-col justify-between gap-2">
            <div className="flex flex-col gap-1">
              <div className="font-semibold text-sm text-[var(--text-primary)]">4. Vercel Free</div>
              <p className="text-xs text-[var(--text-secondary)] m-0">
                Deploy thư mục <span className="font-mono">web</span> để xem mọi nơi.
              </p>
            </div>
            <Btn kind="normal" onClick={() => void copySnippet('vercel', 'web')}>
              {copiedKey === 'vercel' ? 'Đã chép đường dẫn!' : 'Chép thư mục web'}
            </Btn>
          </div>
        </div>
      </details>
      )}
    </div>
  );
}
