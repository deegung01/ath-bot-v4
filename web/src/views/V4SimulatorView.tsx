import { useEffect, useRef, useState, type ReactNode } from 'react';

import {
  describeFailurePlain,
  fetchV4PortfolioPresets,
  isAbort,
  runV4Backtest,
  toFailure
} from '../api';
import {
  basketKey,
  basketUniverse,
  classifySector,
  findPresetForSelection,
  sameSet,
  SECTOR_LABEL,
  SECTOR_ORDER
} from '../basket';
import { BacktestEquityChart } from '../chart/BacktestEquityChart';
import { BasketAdvisorBanner } from '../components/BasketAdvisor';
import { Skeleton } from '../components/Skeleton';
import { Btn, Notes, Pill, type PillTone } from '../components/ui';
import { regimeShort, rotationReasonLabel } from '../labels';
import { pairsForNetwork } from '../pairMeta';
import type { ApiFailure, Poll } from '../poll';
import { rotationExplanation, rotationModelFrom, shortSymbol } from '../rotation';
import { useBasketAdvisor } from '../useBasketAdvisor';
import type {
  AllocationMode,
  PortfolioPreset,
  RotationConfigSuggestion,
  StrategyPreset,
  V4BacktestPayload,
  V4BacktestRequest,
  V4BacktestTrade,
  V4PortfolioPayload,
  V4PortfolioPresetsPayload,
  V4RotationLeg
} from '../types';

export interface V4SimulatorViewProps {
  readonly token: string;
  /** Phiên cookie HttpOnly (mở bằng trình duyệt ngoài qua one-time auth_code) — vẫn gọi được API. */
  readonly sessionAuth?: boolean;
  readonly onBack: () => void;
  readonly defaultPair?: string | null;
  readonly network?: string | null;
  /** Poll dùng chung `/api/v4/portfolio` — mô hình xoay vòng thật của bot (không hardcode mạng/rổ). */
  readonly v4Portfolio?: Poll<V4PortfolioPayload>;
}

/** Nến 1D của xoay vòng — API chặn trên 1825 (~5 năm UTC), warm-up 55 ngày (`ROTATION_MAX_DAILY_BARS`). */
const DAILY_BAR_PRESETS: readonly number[] = [365, 730, 1095, 1825];
const DAILY_BAR_LABELS: Readonly<Record<number, string>> = {
  365: '365 ngày (1 năm)',
  730: '730 ngày (2 năm)',
  1095: '1095 ngày (3 năm)',
  1825: '1825 ngày (5 năm)'
};
const DEFAULT_DAILY_BARS = 1825;
const EQUITY_PRESETS: readonly number[] = [25, 100, 1000, 10000, 100000];
/** Chiến lược của đường xoay vòng 1D (spec §4.2). */
const ROTATION_STRATEGIES: readonly StrategyPreset[] = ['ROTATION_1D', 'DONCHIAN_4H'];
/** Số chân rebalance hiển thị tối đa trong nhật ký (vật lý N6000 / 4GB RAM). */
const MAX_LEGS_SHOWN = 300;
const NO_PRESETS: readonly PortfolioPreset[] = [];

/** Padding ô bảng lịch sử mua/bán — tránh dính cột “Chi phí” vào “Lý do” (CSS nền đặt 3px). */
const SIM_CELL_STYLE = { padding: '4px 8px', whiteSpace: 'nowrap' } as const;
const SIM_REASON_STYLE = { padding: '4px 8px', minWidth: '170px' } as const;

interface RotationConfig {
  /** Cách phân bổ khai báo bởi preset; backtest xoay vòng luôn gửi `rotation` (xem `buildRotationRequest`). */
  readonly allocationMode: AllocationMode;
  readonly strategyPreset: StrategyPreset;
  readonly rebalanceDays: number;
  readonly topK: number;
  readonly bufferK: number;
  readonly cryptoMaxSlots: number;
  readonly techMaxSlots: number;
  /** Phân số 0.05..1.0 (API `portfolioTargetVol`, V4.2 mặc định 0.28). */
  readonly portfolioTargetVol: number;
  /** Vùng đệm tỷ trọng 0.0..0.5 (API `minWeightDelta`, V4.2 mặc định 0.05 = 5%). */
  readonly minWeightDelta: number;
}

/** Giá trị mặc định V4.2 Adaptive — trùng cấu hình tối ưu (cũng là mặc định của API khi không gửi gì). */
const DEFAULT_ROTATION_CONFIG: RotationConfig = {
  allocationMode: 'rotation',
  strategyPreset: 'ROTATION_1D',
  rebalanceDays: 14,
  topK: 3,
  bufferK: 2,
  cryptoMaxSlots: 1,
  techMaxSlots: 3,
  portfolioTargetVol: 0.28,
  minWeightDelta: 0.05
};

function cleanZero(v: number): number {
  return Math.abs(v) < 0.005 ? 0 : v;
}

/** Phân số (0.28 / 0.05) → chuỗi % gọn (28% / 5%). */
function fracPct(frac: number): string {
  if (!Number.isFinite(frac)) return '—';
  return `${Math.round(frac * 1000) / 10}%`;
}

function fmtCompactUsd(v: number): string {
  return `$${v.toLocaleString('en-US', { maximumFractionDigits: 0 })}`;
}

function fmtNum(v: number | null | undefined, digits = 2, prefix = '', suffix = ''): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '—';
  const n = cleanZero(v);
  return `${prefix}${n.toFixed(digits)}${suffix}`;
}

/** USD luôn có dấu phẩy hàng nghìn + 2 chữ số thập phân ($4,399.84). */
function fmtUsd(v: number | null | undefined, digits = 2): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '—';
  const n = cleanZero(v);
  const abs = Math.abs(n).toLocaleString('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits });
  return `${n < 0 ? '-' : ''}$${abs}`;
}

function fmtSignedPct(v: number | null | undefined): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '—';
  const n = cleanZero(v);
  const sign = n > 0 ? '+' : '';
  return `${sign}${n.toFixed(2)}%`;
}

function fmtSignedUsd(v: number | null | undefined): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '—';
  const n = cleanZero(v);
  const sign = n > 0 ? '+' : n < 0 ? '-' : '';
  const abs = Math.abs(n).toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 });
  return `${sign}$${abs}`;
}

function signToneClass(v: number | null | undefined): string {
  if (v === null || v === undefined || !Number.isFinite(v) || v === 0) return '';
  return v > 0 ? 'ok-text' : 'bad-text';
}

/** `18/12/2026` — dd/mm/yyyy nhất quán với khoảng dữ liệu và màn chính. */
function dayText(ts: number | null | undefined): string {
  if (ts === null || ts === undefined || !Number.isFinite(ts)) return '—';
  const d = new Date(ts > 1e12 ? ts : ts * 1000);
  const p = (n: number): string => String(n).padStart(2, '0');
  return `${p(d.getUTCDate())}/${p(d.getUTCMonth() + 1)}/${d.getUTCFullYear()}`;
}

/** Nhãn nguồn dữ liệu thân thiện cho màn chính (mã kỹ thuật chỉ hiện trong "Chi tiết kỹ thuật"). */
function sourceLabel(raw: string): string {
  switch (raw.trim().toLowerCase()) {
    case 'sqlite_cache':
      return 'bộ nhớ đệm máy';
    case 'sqlite_cache_stale':
      return 'bộ nhớ đệm máy (dữ liệu cũ)';
    case 'okx':
      return 'OKX';
    case 'kraken':
      return 'Kraken';
    case 'yahoo':
    case 'yahoo_finance':
      return 'Yahoo Finance';
    case 'dexscreener':
      return 'DexScreener';
    case 'geckoterminal':
      return 'GeckoTerminal';
    default:
      return raw.trim().replace(/_/g, ' ') || 'nguồn khác';
  }
}

/** `dd/mm/yyyy` (UTC) — khoảng dữ liệu cache dễ đọc. */
function dayVn(ts: number | null | undefined): string {
  if (ts === null || ts === undefined || !Number.isFinite(ts) || ts <= 0) return '—';
  const ms = ts > 1e12 ? ts : ts * 1000;
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return '—';
  const p = (n: number): string => String(n).padStart(2, '0');
  return `${p(d.getUTCDate())}/${p(d.getUTCMonth() + 1)}/${d.getUTCFullYear()}`;
}

function regimePillTone(regime: string): PillTone {
  const r = regime.toUpperCase();
  if (r === 'TREND_UP') return 'ok';
  if (r === 'BEAR_SHIELD') return 'bad';
  if (r === 'VOL_EXPANSION') return 'warn';
  return 'default';
}

function isStrategyPreset(v: string): v is StrategyPreset {
  return v === 'DONCHIAN_4H' || v === 'ROTATION_1D';
}

function isRotationLeg(trade: V4BacktestTrade | V4RotationLeg): trade is V4RotationLeg {
  return 'side' in trade && typeof trade.symbol === 'string';
}

/** Cấu hình xoay vòng lấy từ một rổ cài sẵn; `suggested` (cấu hình gợi ý của Advisor) đè lên khi có. */
function configFromPreset(preset: PortfolioPreset, suggested: RotationConfigSuggestion | null): RotationConfig {
  const caps = preset.sectorCaps;
  return {
    allocationMode: preset.allocationMode === 'equal_weight' ? 'equal_weight' : 'rotation',
    strategyPreset: isStrategyPreset(preset.strategyPreset) ? preset.strategyPreset : 'ROTATION_1D',
    rebalanceDays: suggested?.rebalanceDays ?? preset.rebalanceDays,
    topK: suggested?.topK ?? preset.topK,
    bufferK: suggested?.bufferK ?? preset.bufferK,
    cryptoMaxSlots: suggested?.cryptoMaxSlots ?? caps.crypto ?? 1,
    techMaxSlots: suggested?.techMaxSlots ?? caps.tech ?? 3,
    portfolioTargetVol: suggested?.portfolioTargetVol ?? preset.portfolioTargetVol,
    minWeightDelta:
      suggested?.minWeightDelta ?? preset.minWeightDelta ?? DEFAULT_ROTATION_CONFIG.minWeightDelta
  };
}

/**
 * Thân request backtest rổ (spec §4.2) — gửi đủ 10 trường mới của `BacktestRequest` (camelCase),
 * kèm V4.2 `minWeightDelta` (API nhận cả camelCase/snake_case).
 * `DONCHIAN_4H` chạy đúng backtester Donchian 30/15 + EMA 24/72 + ATR 3.5 (Crypto EW); còn lại
 * đi engine rotation 1D.
 */
function buildRotationRequest(
  pairs: readonly string[],
  cfg: RotationConfig,
  bars: number,
  equityUsd: number,
  presetId: string | null
): V4BacktestRequest {
  const donchian = cfg.strategyPreset === 'DONCHIAN_4H';
  return {
    pairs: [...pairs],
    bars,
    initialCapitalUsd: equityUsd,
    ...(presetId === null ? {} : { preset: presetId }),
    allocationMode: donchian ? 'equal_weight' : 'rotation',
    strategyPreset: cfg.strategyPreset,
    rebalanceDays: cfg.rebalanceDays,
    topK: cfg.topK,
    bufferK: cfg.bufferK,
    cryptoMaxSlots: cfg.cryptoMaxSlots,
    techMaxSlots: cfg.techMaxSlots,
    portfolioTargetVol: cfg.portfolioTargetVol,
    minWeightDelta: cfg.minWeightDelta
  };
}

/** Ô số có bản nháp: chỉ commit khi rời ô / Enter — gõ dở không đổi config, không bắn backtest giữa chừng. */
function NumField({ label, value, min, max, step = 1, onCommit }: {
  readonly label: string;
  readonly value: number;
  readonly min: number;
  readonly max: number;
  readonly step?: number;
  readonly onCommit: (next: number) => void;
}): ReactNode {
  const [draft, setDraft] = useState<string>(String(value));
  useEffect(() => {
    setDraft(String(value));
  }, [value]);
  const commit = (raw: string): void => {
    const parsed = Number(raw);
    if (raw.trim() === '' || !Number.isFinite(parsed)) {
      setDraft(String(value));
      return;
    }
    const clamped = Math.min(max, Math.max(min, parsed));
    setDraft(String(clamped));
    if (clamped !== value) onCommit(clamped);
  };
  return (
    <label className="sim-field">
      <span className="sim-field-label">{label}</span>
      <input
        className="input font-mono"
        type="number"
        min={min}
        max={max}
        step={step}
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={(e) => commit(e.currentTarget.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter') commit(e.currentTarget.value);
        }}
      />
    </label>
  );
}

/** Một cặp/mã trong danh sách chọn: chấm màu nhóm + tên + nhãn nhóm (Crypto/Tech/Other) có chữ. */
function SymbolChip({ symbol, ticker, selected, onToggle }: {
  readonly symbol: string;
  readonly ticker: string;
  readonly selected: boolean;
  readonly onToggle: () => void;
}): ReactNode {
  const sector = classifySector(symbol);
  return (
    <button
      type="button"
      className="tap bsk-chip"
      aria-pressed={selected}
      onClick={onToggle}
      title={selected ? `Bỏ chọn ${symbol}` : `Chọn thêm ${symbol}`}
    >
      <span className={`bsk-dot ${sector}`} aria-hidden="true" />
      <span className="bsk-chip-name">{ticker}</span>
    </button>
  );
}

export function V4SimulatorView({ token, sessionAuth = false, onBack, network = null, v4Portfolio }: V4SimulatorViewProps): ReactNode {
  const connected = token !== '' || sessionAuth;
  const authKey = token !== '' ? token : sessionAuth ? 'cookie-session' : '';
  const rotationModel = rotationModelFrom(v4Portfolio?.data ?? null, network);
  const rotationNote = rotationExplanation(rotationModel, false);
  // Rổ cài sẵn (GET /api/v4/portfolio/presets) — nguồn duy nhất cho 3 nút preset và rổ khuyến nghị.
  const [presets, setPresets] = useState<{ token: string; data: V4PortfolioPresetsPayload } | null>(null);
  const [presetsFailure, setPresetsFailure] = useState<{ token: string; failure: ApiFailure } | null>(null);
  const [presetsTick, setPresetsTick] = useState(0);
  const presetsReady = presets !== null && presets.token === authKey;
  const presetsError = presetsFailure !== null && presetsFailure.token === authKey ? presetsFailure.failure : null;
  const presetsLoading = connected && !presetsReady && presetsError === null;
  /** 404/405 = server chạy bản chưa có API xoay vòng. */
  const rotationApiMissing = presetsError !== null && (presetsError.status === 404 || presetsError.status === 405);
  const presetList: readonly PortfolioPreset[] = presetsReady ? presets.data.presets : NO_PRESETS;
  const defaultPresetId = presetsReady ? presets.data.default : null;
  const recommendedPreset =
    presetList.find((p) => p.id === defaultPresetId) ?? presetList.find((p) => p.recommended) ?? null;
  const universe = basketUniverse(presetList);

  // Rổ xoay vòng 1D (Crypto + Tech) — danh sách chọn duy nhất.
  const [rotationSel, setRotationSel] = useState<string[]>([]);
  const selectedPairs: readonly string[] = rotationSel;
  const selectedPairsRef = useRef<readonly string[]>(selectedPairs);
  selectedPairsRef.current = selectedPairs;

  // Historical Backtest state
  const [bars1d, setBars1d] = useState<number>(DEFAULT_DAILY_BARS);
  const [btEquity, setBtEquity] = useState<number>(1000);
  const [btEquityDraft, setBtEquityDraft] = useState<string>('1000');
  const [rotConfig, setRotConfig] = useState<RotationConfig>(DEFAULT_ROTATION_CONFIG);
  const [btData, setBtData] = useState<V4BacktestPayload | null>(null);
  /** Khoá rổ của lần chạy gần nhất — để báo "rổ đã đổi" mà KHÔNG tự chạy lại. */
  const [btRunKey, setBtRunKey] = useState<string | null>(null);
  const [btLoading, setBtLoading] = useState<boolean>(false);
  const [btError, setBtError] = useState<ApiFailure | null>(null);
  const [reloadTick, setReloadTick] = useState<number>(0);
  /** Tăng khi áp preset / khởi tạo rổ — những lúc người dùng rõ ràng muốn chạy ngay. */
  const [presetRunTick, setPresetRunTick] = useState<number>(0);

  const commitBtEquity = (raw: string): void => {
    const parsed = Number(raw);
    if (Number.isFinite(parsed) && parsed >= 1) {
      const rounded = Math.round(parsed * 100) / 100;
      setBtEquity(rounded);
      setBtEquityDraft(String(rounded));
    } else {
      setBtEquityDraft(String(btEquity));
    }
  };

  useEffect(() => {
    if (!connected) return undefined;
    const ac = new AbortController();
    setPresetsFailure((prev) => (prev !== null && prev.token === authKey ? null : prev));
    fetchV4PortfolioPresets(token, ac.signal)
      .then((data): void => {
        setPresets({ token: authKey, data });
      })
      .catch((e: unknown): void => {
        if (isAbort(e)) return;
        setPresetsFailure({ token: authKey, failure: toFailure(e) });
      });
    return () => ac.abort();
  }, [authKey, connected, token, presetsTick]);

  // Khởi tạo rổ xoay vòng MỘT lần cho mỗi token: mặc định là rổ khuyến nghị (spec §2.3).
  const rotationInitRef = useRef<string | null>(null);
  const rotationSelRef = useRef<readonly string[]>(rotationSel);
  rotationSelRef.current = rotationSel;
  useEffect(() => {
    if (rotationInitRef.current === authKey || presetsLoading) return;
    rotationInitRef.current = authKey;
    const recommended = recommendedPreset !== null ? recommendedPreset.pairs.filter((p) => universe.includes(p)) : [];
    if (recommendedPreset !== null && recommended.length > 0) {
      setRotationSel(recommended);
      setRotConfig(configFromPreset(recommendedPreset, null));
    } else if (rotationSelRef.current.length === 0) {
      // Chưa có rổ khuyến nghị (mất token / API lỗi): chọn mã đầu để danh sách không trống, không phá rổ đã dựng.
      setRotationSel(universe.slice(0, 1));
    }
    if (connected) setPresetRunTick((t) => t + 1);
  }, [authKey, connected, presetsLoading, recommendedPreset, universe]);

  useEffect(() => {
    if (!connected) {
      setBtData(null);
      setBtError(null);
      setBtLoading(false);
      return undefined;
    }
    if (presetsLoading || selectedPairsRef.current.length === 0) {
      setBtLoading(false);
      return undefined;
    }
    const ac = new AbortController();
    setBtLoading(true);
    setBtError(null);
    const timer = window.setTimeout(() => {
      // Danh sách MỚI NHẤT tại thời điểm chạy (đọc qua ref). Mỗi cặp đổi là một rổ mới nên bật/tắt
      // từng cặp KHÔNG tự chạy (tránh dồn nhiều lần tải nến 1D trên máy 4GB RAM) — có nút chạy lại.
      const pairsToRun = selectedPairsRef.current;
      const request: V4BacktestRequest = buildRotationRequest(
        pairsToRun,
        rotConfig,
        bars1d,
        btEquity,
        findPresetForSelection(presetList, pairsToRun)?.id ?? null
      );
      setBtRunKey(basketKey(pairsToRun));
      runV4Backtest(token, request, ac.signal)
        .then((res) => {
          setBtData(res);
          setBtLoading(false);
        })
        .catch((e: unknown) => {
          if (isAbort(e)) return;
          setBtError(toFailure(e));
          setBtLoading(false);
        });
    }, 400);
    return () => {
      window.clearTimeout(timer);
      ac.abort();
    };
  }, [authKey, connected, token, presetsLoading, bars1d, btEquity, rotConfig, presetList, presetRunTick, reloadTick]);

  const metrics = btData?.metrics ?? null;
  const rotationLegs = btData !== null ? btData.trades.filter(isRotationLeg) : [];
  const loadedBars = btData?.candlesLoaded ?? btData?.bars ?? bars1d;
  const warmupReq = btData?.warmupRequired ?? 505;
  const resultBarUnit = btData?.strategyPreset === 'DONCHIAN_4H' ? 'nến 4H' : 'ngày';
  const btInsufficientWarmup = btData !== null && (btData.warmupReady === false || loadedBars < warmupReq);
  const rotationResultPreset =
    btData !== null && btData.preset !== null && btData.preset !== undefined
      ? (presetList.find((p) => p.id === btData.preset) ?? null)
      : null;

  // Khoảng dữ liệu thực tế (backend trả dataStartMs/dataEndMs + firstEquityTs/lastEquityTs; fallback đường vốn).
  const equityFirstTs = btData?.equityCurve[0]?.ts ?? null;
  const equityLastTs =
    btData !== null && btData.equityCurve.length > 0
      ? (btData.equityCurve[btData.equityCurve.length - 1]?.ts ?? null)
      : null;
  const dataStartMs = btData?.dataStartMs ?? equityFirstTs;
  const dataEndMs = btData?.dataEndMs ?? equityLastTs;
  const firstEquityTs = btData?.firstEquityTs ?? equityFirstTs;
  const lastEquityTs = btData?.lastEquityTs ?? equityLastTs;
  const costBpsPerSide = btData?.config?.costBpsPerSide ?? 10;
  const costPctPerSide = `${(costBpsPerSide / 100).toFixed(2)}%`;
  const appliedTopK = btData?.config?.topK ?? rotConfig.topK;
  const appliedBufferK = btData?.config?.bufferK ?? rotConfig.bufferK;
  const appliedCryptoSlots = btData?.config?.cryptoMaxSlots ?? rotConfig.cryptoMaxSlots;
  const appliedTechSlots = btData?.config?.techMaxSlots ?? rotConfig.techMaxSlots;
  const appliedTargetVol = btData?.config?.portfolioTargetVol ?? rotConfig.portfolioTargetVol;
  const appliedRebalanceDays = btData?.config?.rebalanceDays ?? rotConfig.rebalanceDays;

  const availablePairs: readonly string[] = universe;
  const tickerOf = (p: string): string =>
    pairsForNetwork(network).find((m) => m.pair === p)?.ticker ?? shortSymbol(p);

  // Luật chọn: luôn giữ ≥ 1 cặp; thêm cặp giữ thứ tự danh sách để cặp mới không nhảy lên cuối.
  const togglePair = (p: string): void => {
    setRotationSel((prev) =>
      prev.includes(p) ? (prev.length === 1 ? prev : prev.filter((x) => x !== p)) : universe.filter((x) => x === p || prev.includes(x)),
    );
  };
  const toggleAllPairs = (): void => {
    setRotationSel((prev) => (prev.length === universe.length ? universe.slice(0, 1) : [...universe]));
  };

  // Pair Selection Advisor: đếm tại chỗ + POST /evaluate-basket (debounce 300 ms) khi danh sách đổi.
  const advisor = useBasketAdvisor(token, selectedPairs, sessionAuth);

  const applyPreset = (preset: PortfolioPreset, suggested: RotationConfigSuggestion | null = null): void => {
    const pairs = preset.pairs.filter((p) => universe.includes(p));
    if (pairs.length === 0) return;
    setRotationSel(pairs);
    setRotConfig(configFromPreset(preset, suggested));
    setPresetRunTick((t) => t + 1);
  };
  /** 1-click về đúng rổ khuyến nghị (`CRYPTO_TECH_CORE`) kèm cấu hình gợi ý của Advisor. */
  const applyRecommendedBasket = (): void => {
    if (recommendedPreset === null) return;
    applyPreset(recommendedPreset, advisor.evaluation?.suggestedConfig ?? null);
  };

  // Bật/tắt từng cặp KHÔNG tự chạy lại ⇒ nói rõ kết quả đang cũ.
  const basketChanged = btRunKey !== null && btRunKey !== basketKey(rotationSel);

  const metricBox = (label: string, value: ReactNode, valueClass: string, hint: ReactNode): ReactNode => (
    <div className="metric">
      <div className="metric-label">{label}</div>
      <div className={`metric-value ${valueClass}`}>{value}</div>
      <div className="metric-hint">{hint}</div>
    </div>
  );

  return (
    <div className="sim-page">
      {/* Header & Controls */}
      <div className="sim-head">
        <div className="min-w-0">
          <h2 className="sim-title">Kiểm thử lịch sử</h2>
          <p className="sim-desc">Mô phỏng rổ đa mã (nghiên cứu). {rotationNote}</p>
          <p className="sim-desc">
            {rotConfig.strategyPreset === 'DONCHIAN_4H'
              ? 'Cách chạy: Donchian 4H mua khi giá vượt đỉnh 30 phiên và thoát khi giá phá đáy 15 phiên, chỉ dùng cho nhóm Crypto.'
              : `Cách chạy: cứ mỗi ${rotConfig.rebalanceDays} ngày, hệ thống xếp hạng các mã theo xu hướng và giữ tối đa ${rotConfig.topK} mã mạnh nhất (tối đa ${rotConfig.cryptoMaxSlots} Crypto, ${rotConfig.techMaxSlots} Tech), phần còn lại là tiền mặt.`}{' '}
            Kết quả đã trừ phí và trượt giá {costPctPerSide} mỗi chiều; đây là mô phỏng trên dữ liệu quá khứ, không phát
            lệnh thật.
          </p>
        </div>
        <div className="sim-head-actions">
          <Btn
            kind="primary"
            small
            disabled={btLoading || !connected || rotationSel.length === 0}
            onClick={() => setReloadTick((t) => t + 1)}
            title={!connected ? 'Cần kết nối API trước khi chạy kiểm thử' : 'Chạy lại mô phỏng với cấu hình hiện tại'}
          >
            {btLoading ? 'Đang chạy…' : 'Chạy kiểm thử'}
          </Btn>
          <Btn small onClick={onBack}>
            ← Quay lại Tổng quan
          </Btn>
        </div>
      </div>

      {/* Historical Backtest Section */}
      <section className="card flex flex-col gap-3 min-w-0" aria-label="Kết quả kiểm thử lịch sử">
        <div className="sim-section-head">
          <div className="sim-section-title">
            <h3 className="sim-h3">Kết quả kiểm thử</h3>
            {btData !== null ? (
              <Pill tone={btInsufficientWarmup ? 'warn' : 'ok'}>
                {btData.pair} · {loadedBars.toLocaleString('vi-VN')}{' '}
                {btData.timeframe === '4H' ? 'nến 4 giờ' : 'nến ngày'}
              </Pill>
            ) : null}
            {btData !== null ? (
              <Pill tone="default">
                {btData.strategyPreset === 'DONCHIAN_4H' ? 'Donchian 4H' : 'Xoay vòng 1D'}
                {rotationResultPreset !== null ? ` · ${rotationResultPreset.name}` : ''}
              </Pill>
            ) : null}
          </div>
          {btData?.degraded ? <Pill tone="warn">Chỉ còn 1 nguồn dữ liệu</Pill> : null}
        </div>

        {/* Parameters */}
        <div className="sim-params">
          {presetsError !== null ? (
            <div className={`msg ${rotationApiMissing ? 'warn' : 'err'} flex items-center justify-between gap-2 flex-wrap`}>
              <span title={describeFailurePlain(presetsError)}>
                {rotationApiMissing
                  ? `Máy chủ này chưa hỗ trợ rổ cài sẵn (mã lỗi ${presetsError.status}).`
                  : 'Không tải được rổ cài sẵn — kiểm tra kết nối rồi thử lại.'}
              </span>
              <Btn small onClick={() => setPresetsTick((t) => t + 1)}>
                Thử lại
              </Btn>
            </div>
          ) : null}

          {/* Thanh preset nhanh — đầu khu vực chọn cặp (nhãn lấy từ API) */}
          <div className="bsk-presets" role="group" aria-label="Rổ cài sẵn">
            {presetsLoading ? (
              <span className="s">Đang tải rổ cài sẵn…</span>
            ) : presetList.length === 0 ? (
              <span className="s">Chưa có rổ cài sẵn.</span>
            ) : null}
            {presetList.map((preset) => {
              const active = sameSet(preset.pairs, rotationSel);
              return (
                <button
                  key={preset.id}
                  type="button"
                  className={`tap bsk-preset${active ? ' is-active' : ''}${preset.recommended ? ' is-recommended' : ''}`}
                  aria-pressed={active}
                  onClick={() => applyPreset(preset)}
                  title={preset.summary}
                >
                  <span className="bsk-preset-name">{preset.name}</span>
                  {preset.recommended ? <span className="bsk-preset-flag">Mặc định</span> : null}
                </button>
              );
            })}
          </div>

          {/* Advisor Banner — ngay phía trên danh sách cặp */}
          <BasketAdvisorBanner
            advisor={advisor}
            onApplyRecommended={recommendedPreset !== null ? applyRecommendedBasket : null}
          />

          {/* Danh sách cặp */}
          <div className="sim-param-row">
            <div className="flex items-center justify-between gap-2 flex-wrap w-full">
              <span className="sim-field-label">Rổ kiểm thử ({selectedPairs.length}/{availablePairs.length})</span>
              <Btn small onClick={toggleAllPairs}>
                {selectedPairs.length === availablePairs.length ? 'Chỉ giữ mã đầu' : 'Chọn tất cả'}
              </Btn>
            </div>
            <div className="bsk-groups">
              {SECTOR_ORDER.map((sector) => {
                const group = universe.filter((s) => classifySector(s) === sector);
                if (group.length === 0) return null;
                return (
                  <div key={sector} className="bsk-group">
                    <span className={`bsk-group-label ${sector}`}>{SECTOR_LABEL[sector]}</span>
                    <div className="filters" role="group" aria-label={`Mã nhóm ${SECTOR_LABEL[sector]}`}>
                      {group.map((p) => (
                        <SymbolChip
                          key={p}
                          symbol={p}
                          ticker={tickerOf(p)}
                          selected={rotationSel.includes(p)}
                          onToggle={() => togglePair(p)}
                        />
                      ))}
                    </div>
                  </div>
                );
              })}
            </div>
            <span className="s m-0">
              Đang kiểm thử {rotationSel.length} mã —{' '}
              {rotConfig.strategyPreset === 'DONCHIAN_4H'
                ? 'Donchian 4H chỉ dùng nhóm Crypto'
                : `mỗi ${rotConfig.rebalanceDays} ngày giữ tối đa ${rotConfig.topK} mã (tối đa ${rotConfig.cryptoMaxSlots} Crypto, ${rotConfig.techMaxSlots} Tech)`}
              .
            </span>
            {basketChanged ? (
              <span className="msg warn" role="status">
                Rổ đã đổi sau lần chạy gần nhất — bấm “Chạy kiểm thử” để chạy lại.
              </span>
            ) : null}
          </div>

          <div className="sim-param-grid">
            <label className="sim-field">
              <span className="sim-field-label">Khoảng thời gian mô phỏng</span>
              <select className="input" value={bars1d} onChange={(e) => setBars1d(Number(e.target.value))}>
                {DAILY_BAR_PRESETS.map((n) => (
                  <option key={n} value={n}>
                    {DAILY_BAR_LABELS[n] ?? `${n} ngày`}
                  </option>
                ))}
              </select>
            </label>

            <label className="sim-field">
              <span className="sim-field-label">Vốn mô phỏng (USD)</span>
              <input
                id="bt-equity-input"
                type="number"
                min={1}
                step="any"
                list="bt-equity-presets"
                value={btEquityDraft}
                onChange={(e) => setBtEquityDraft(e.target.value)}
                onBlur={() => commitBtEquity(btEquityDraft)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') commitBtEquity(btEquityDraft);
                }}
                className="input font-mono"
                title="Nhập số vốn mô phỏng (USD) hoặc chọn nhanh trong danh sách rồi nhấn Enter"
              />
              <datalist id="bt-equity-presets">
                {EQUITY_PRESETS.map((amt) => (
                  <option key={amt} value={amt} label={fmtCompactUsd(amt)} />
                ))}
              </datalist>
            </label>

          </div>

          {/* Cấu hình nâng cao + toàn bộ ghi chú kỹ thuật — mặc định đóng để màn chính chỉ còn tiếng Việt dễ hiểu */}
          <details className="adv-details">
            <summary>
              <span className="adv-title">Chi tiết kỹ thuật</span>
              <span className="adv-hint">
                Cấu hình xoay vòng 1D · điều chỉnh mỗi {rotConfig.rebalanceDays} ngày · giữ tối đa {rotConfig.topK} mã ·
                dao động mục tiêu {fracPct(rotConfig.portfolioTargetVol)}/năm
              </span>
            </summary>
            <div className="adv-body">
              <div className="sim-param-grid">
                <label className="sim-field">
                  <span className="sim-field-label">Chiến lược</span>
                  <select
                    id="strategyPreset"
                    name="strategyPreset"
                    className="input"
                    value={rotConfig.strategyPreset}
                    onChange={(e) => {
                      const next = e.target.value;
                      if (isStrategyPreset(next)) setRotConfig((c) => ({ ...c, strategyPreset: next }));
                    }}
                  >
                    {ROTATION_STRATEGIES.map((s) => (
                      <option key={s} value={s}>
                        {s === 'ROTATION_1D' ? 'Xoay vòng 1D' : 'Donchian 4H (chỉ Crypto)'}
                      </option>
                    ))}
                  </select>
                </label>
                <NumField
                  label="Chu kỳ điều chỉnh (ngày)"
                  value={rotConfig.rebalanceDays}
                  min={1}
                  max={90}
                  onCommit={(v) => setRotConfig((c) => ({ ...c, rebalanceDays: v }))}
                />
                <NumField
                  label="Số mã nắm giữ tối đa"
                  value={rotConfig.topK}
                  min={1}
                  max={10}
                  onCommit={(v) => setRotConfig((c) => ({ ...c, topK: v }))}
                />
                <NumField
                  label="Vùng đệm giữ mã"
                  value={rotConfig.bufferK}
                  min={0}
                  max={10}
                  onCommit={(v) => setRotConfig((c) => ({ ...c, bufferK: v }))}
                />
                <NumField
                  label="Tối đa mã Crypto"
                  value={rotConfig.cryptoMaxSlots}
                  min={0}
                  max={10}
                  onCommit={(v) => setRotConfig((c) => ({ ...c, cryptoMaxSlots: v }))}
                />
                <NumField
                  label="Tối đa mã Tech"
                  value={rotConfig.techMaxSlots}
                  min={0}
                  max={10}
                  onCommit={(v) => setRotConfig((c) => ({ ...c, techMaxSlots: v }))}
                />
                <NumField
                  label="Mục tiêu dao động (%/năm)"
                  value={Math.round(rotConfig.portfolioTargetVol * 100)}
                  min={5}
                  max={100}
                  onCommit={(v) => setRotConfig((c) => ({ ...c, portfolioTargetVol: v / 100 }))}
                />
                <NumField
                  label="Ngưỡng bỏ qua điều chỉnh nhỏ (%)"
                  value={Math.round(rotConfig.minWeightDelta * 1000) / 10}
                  min={0}
                  max={50}
                  step={1}
                  onCommit={(v) => setRotConfig((c) => ({ ...c, minWeightDelta: v / 100 }))}
                />
              </div>
              <span className="s">
                V4.2 Adaptive (tên kỹ thuật của chiến lược V4 hiện tại): rebalance {rotConfig.rebalanceDays} ngày · top K {rotConfig.topK} · buffer {rotConfig.bufferK} ·
                Crypto ≤{rotConfig.cryptoMaxSlots} slot · Tech ≤{rotConfig.techMaxSlots} slot · σ*{' '}
                {fracPct(rotConfig.portfolioTargetVol)} · min Δ {fracPct(rotConfig.minWeightDelta)} (bỏ qua chỉnh tỷ
                trọng ≤ vùng đệm; thoát về 0 luôn thực thi ngay).
              </span>
              <span className="s">
                Cách phân bổ của preset: {rotConfig.allocationMode === 'rotation' ? 'xoay vòng (rotation)' : 'chia đều (equal_weight)'} ·
                giới hạn API: rebalance 1–90 ngày, top K 1–10, buffer 0–10, trần slot 0–10, σ* 5–100%, vùng đệm 0–50%.
              </span>
              {rotConfig.strategyPreset === 'DONCHIAN_4H' ? (
                <span className="s">
                  Donchian 4H: breakout 30/15 + EMA 24/72 + ATR 3.5 (Crypto EW, nến 4H OKX); ngày chọn được quy đổi ×6
                  nến 4H.
                </span>
              ) : null}
              <span className="s">
                API: POST /api/v4/backtest (equityCurve, yearlyReturns, trades/rebalances) · GET
                /api/v4/portfolio/presets · POST /api/v4/portfolio/evaluate-basket · nến 1D từ OKX + Yahoo (cache SQLite) ·
                biểu đồ dùng Lightweight Charts cục bộ (/vendor, không CDN).
              </span>
              {btData !== null ? (
                <span className="s">
                  Dữ liệu: {btData.symbols?.join(', ') || btData.pair} · {loadedBars} {resultBarUnit} · warm-up {warmupReq}{' '}
                  {resultBarUnit} · nguồn {(btData.sources ?? []).join(' + ') || '—'}
                  {btData.config !== undefined
                    ? ` · config echo: topK=${appliedTopK}, bufferK=${appliedBufferK}, rebalanceDays=${appliedRebalanceDays}, cryptoMaxSlots=${appliedCryptoSlots}, techMaxSlots=${appliedTechSlots}, portfolioTargetVol=${appliedTargetVol}, minWeightDelta=${btData.config.minWeightDelta ?? rotConfig.minWeightDelta}, costBpsPerSide=${costBpsPerSide}`
                    : ''}
                  .
                </span>
              ) : null}
              {btData?.notes && btData.notes.length > 0 ? (
                <Notes label="Ghi chú kỹ thuật từ API" items={btData.notes} />
              ) : null}
            </div>
          </details>
          {rotConfig.strategyPreset === 'DONCHIAN_4H' ? (
            <p className="msg warn" role="status">
              <b>Donchian 4H</b> chỉ áp dụng cho mã Crypto — bỏ chọn các mã Tech/Other trước khi chạy.
            </p>
          ) : null}
        </div>

        {!connected ? (
          <p className="msg warn">
            Cần kết nối API trước khi chạy kiểm thử.
          </p>
        ) : null}

        {btError !== null ? (
          <div className="msg err flex items-center justify-between gap-2 flex-wrap">
            <span>Không chạy được kiểm thử: {describeFailurePlain(btError)}</span>
            <Btn small onClick={() => setReloadTick((t) => t + 1)}>
              Thử lại
            </Btn>
          </div>
        ) : null}

        {btLoading && btData === null ? (
          <Skeleton rows={4} label="Đang chạy kiểm thử…" />
        ) : null}

        {presetsLoading ? (
          <Skeleton rows={2} label="Đang tải rổ cài sẵn…" />
        ) : null}

        {btInsufficientWarmup && btData !== null ? (
          <p className="msg warn">
            Dữ liệu chưa đủ {warmupReq} {resultBarUnit} để chiến lược hoạt động ổn định (hiện có {loadedBars}{' '}
            {resultBarUnit}) — hãy chọn khoảng thời gian dài hơn.
          </p>
        ) : null}

        {metrics !== null && btData !== null ? (
          <>
            <div className="flex flex-col gap-1 min-w-0">
              <p className="s m-0">
                Giai đoạn dữ liệu: {dayVn(dataStartMs)} → {dayVn(dataEndMs)} · cập nhật mới nhất{' '}
                {dayVn(lastEquityTs ?? dataEndMs)}
                {(btData.sources ?? []).length > 0 ? ` · Nguồn: ${(btData.sources ?? []).map(sourceLabel).join(' + ')}` : ''}
                {btData.symbols !== undefined && btData.symbols.length > 0 ? ` · ${btData.symbols.length} mã` : ''}
              </p>
              {firstEquityTs !== null && dataStartMs !== null && firstEquityTs > dataStartMs ? (
                <p className="s m-0">
                  Đường vốn bắt đầu từ {dayVn(firstEquityTs)} sau {warmupReq} {resultBarUnit} khởi động — đường vốn được
                  gộp theo ngày nên ít điểm hơn tổng số {resultBarUnit} dữ liệu.
                </p>
              ) : null}
              <p className="s m-0">
                Mốc tham chiếu chuẩn (chạy ngoại tuyến trên bộ dữ liệu cố định 20/12/2021 → 18/12/2026: $4,316.33 ·
                +331.63% · sụt giảm tối đa 15.66% · Sharpe 1.527) có thể khác kết quả ở đây vì dữ liệu thị trường cập nhật
                theo thời gian.
              </p>
            </div>

            <p className="msg warn" role="note">
              Kết quả quá khứ không đảm bảo tương lai; đây là mô phỏng, không phải lời khuyên đầu tư.
            </p>

            <div className="sim-metrics">
              {metricBox('Tài sản cuối kỳ', fmtUsd(metrics.finalUsd), '', <>Vốn gốc {fmtUsd(metrics.initialUsd)}</>)}
              {metricBox(
                'Lợi nhuận năm',
                fmtSignedPct(metrics.aprPct),
                signToneClass(metrics.aprPct),
                <>
                  Tổng: {fmtSignedPct(metrics.totalReturnPct)} · Mua &amp; giữ: {fmtSignedPct(metrics.buyHoldReturnPct)}
                </>
              )}
              {metricBox(
                'Mức sụt giảm tối đa',
                cleanZero(metrics.maxDdPct) === 0 ? '0.00%' : fmtNum(metrics.maxDdPct, 2, '-', '%'),
                cleanZero(metrics.maxDdPct) > 0 ? 'bad-text' : '',
                'Sụt giảm lớn nhất từ đỉnh xuống đáy'
              )}
              {metricBox(
                'Điểm ổn định',
                fmtNum(metrics.sharpe, 2),
                signToneClass(metrics.sharpe),
                'Sharpe — lợi nhuận điều chỉnh theo dao động'
              )}
              {metricBox(
                'Điểm bù sụt giảm',
                fmtNum(metrics.calmar, 2),
                signToneClass(metrics.calmar),
                'Calmar — lợi nhuận điều chỉnh theo mức sụt giảm tối đa'
              )}
              {metricBox('Số kỳ điều chỉnh', fmtNum(metrics.rebalanceCount ?? 0, 0), '', `${metrics.tradesCount} lượt mua/bán`)}
              {metricBox(
                'Giới hạn nhóm',
                `Crypto ≤${appliedCryptoSlots} · Tech ≤${appliedTechSlots}`,
                '',
                `Tối đa ${appliedTopK} mã · vùng đệm ${appliedBufferK} mã`
              )}
              {metricBox(
                'Dao động mục tiêu',
                `${fracPct(appliedTargetVol)}/năm`,
                '',
                'Mức biến động danh mục hướng tới — không phải mức lỗ tối đa'
              )}
              {metricBox(
                'Tổng phí & trượt giá',
                fmtUsd(metrics.feesPaidUsd),
                '',
                `${costPctPerSide} mỗi chiều · điều chỉnh mỗi ${appliedRebalanceDays} ngày`
              )}
            </div>

            {/* Lợi nhuận theo từng năm — payload xoay vòng 1D có `yearlyReturns` (spec §4.2). */}
            {btData.yearlyReturns !== undefined && btData.yearlyReturns.length > 0 ? (
              <div className="flex flex-col gap-2 min-w-0">
                <div className="flex items-center justify-between gap-2 flex-wrap">
                  <h4 className="sim-h4 m-0">Lợi nhuận theo từng năm</h4>
                  <span className="s">Tính theo năm dương lịch</span>
                </div>
                <div className="bsk-years" role="list" aria-label="Lợi nhuận theo từng năm">
                  {btData.yearlyReturns.map((y) => (
                    <span key={y.year} className="bsk-year" role="listitem">
                      <b>{y.year}</b>
                      <span className={signToneClass(y.returnPct)}>{fmtSignedPct(y.returnPct)}</span>
                    </span>
                  ))}
                </div>
              </div>
            ) : null}

            <div className="pt-1 min-w-0">
              <BacktestEquityChart
                points={btData.equityCurve}
                pair={btData.pair}
                label={btData.strategyPreset === 'DONCHIAN_4H' ? 'Donchian 4H' : 'Xoay vòng 1D'}
                buyHoldLabel="Rổ Mua & giữ"
                pointLabel={btData.timeframe ?? '1D'}
                showDrawdown
                rangeStartMs={dataStartMs}
              />
            </div>

            {/* Regime Attribution Table */}
            {btData.regimeAttribution.length > 0 ? (
              <div className="flex flex-col gap-2 min-w-0">
                <div className="flex items-center justify-between gap-2 flex-wrap">
                  <h4 className="sim-h4 m-0">Phân bổ lợi nhuận theo trạng thái thị trường</h4>
                  <span className="s">4 trạng thái thị trường</span>
                </div>
                <div className="vscroll">
                  <table>
                    <thead>
                      <tr>
                        <th>Trạng thái</th>
                        <th className="n">Số lệnh</th>
                        <th className="n">Tỷ lệ thắng</th>
                        <th className="n">Lợi nhuận TB</th>
                        <th className="n">Lãi ròng (USD)</th>
                      </tr>
                    </thead>
                    <tbody>
                      {btData.regimeAttribution.map((ra) => (
                        <tr key={ra.regime}>
                          <td>
                            <Pill tone={regimePillTone(ra.regime)}>{regimeShort(ra.regime)}</Pill>
                          </td>
                          <td className="n">{ra.trades}</td>
                          <td className="n">{fmtNum(ra.winRatePct, 1, '', '%')}</td>
                          <td className={`n ${signToneClass(ra.avgReturnPct)}`}>{fmtSignedPct(ra.avgReturnPct)}</td>
                          <td className={`n ${signToneClass(ra.netPnlUsd)}`}>{fmtSignedUsd(ra.netPnlUsd)}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            ) : null}

            {/* Lịch sử điều chỉnh danh mục */}
            <div className="flex flex-col gap-2 min-w-0">
              <div className="flex items-center justify-between gap-2 flex-wrap">
                <h4 className="sim-h4 m-0">Lịch sử điều chỉnh danh mục ({rotationLegs.length} lượt)</h4>
                <span className="s">
                  {fmtNum(metrics.rebalanceCount ?? 0, 0)} kỳ điều chỉnh · hiển thị{' '}
                  {Math.min(MAX_LEGS_SHOWN, rotationLegs.length)} lượt gần nhất
                </span>
              </div>
              {rotationLegs.length === 0 ? (
                <div className="empty">
                  <p className="empty-title">Không có lượt mua/bán nào trong cửa sổ này</p>
                  <p className="s m-0">
                    {btInsufficientWarmup
                      ? `Dữ liệu chưa đủ ${warmupReq} ${resultBarUnit} để chiến lược bắt đầu (hiện có ${loadedBars} ${resultBarUnit}).`
                      : 'Không mã nào đạt điều kiện vào lệnh — danh mục giữ tiền mặt.'}
                  </p>
                </div>
              ) : (
                <div className="vscroll sim-trade-scroll" style={{ maxHeight: '320px' }}>
                  <table className="sim-trade-table" style={{ minWidth: '860px', width: '100%' }}>
                    <thead>
                      <tr>
                        <th style={SIM_CELL_STYLE} title="Ngày UTC">Ngày</th>
                        <th style={SIM_CELL_STYLE}>Mã</th>
                        <th style={SIM_CELL_STYLE}>Mua/Bán</th>
                        <th className="n" style={SIM_CELL_STYLE}>Giá trị (USD)</th>
                        <th className="n" style={SIM_CELL_STYLE}>Tỷ trọng thay đổi</th>
                        <th className="n" style={SIM_CELL_STYLE}>Chi phí (USD)</th>
                        <th style={SIM_REASON_STYLE}>Lý do</th>
                      </tr>
                    </thead>
                    <tbody>
                      {rotationLegs
                        .slice(-MAX_LEGS_SHOWN)
                        .reverse()
                        .map((leg, i) => {
                          const isBuy = leg.side.toUpperCase() === 'BUY';
                          const ticker = tickerOf(leg.symbol);
                          return (
                            <tr key={`${leg.entryTime}-${leg.symbol}-${leg.side}-${i}`}>
                              <td className="mono" style={SIM_CELL_STYLE}>{dayText(leg.entryTime)}</td>
                              <td className="mono" style={SIM_CELL_STYLE} title={leg.symbol}>
                                {ticker}
                              </td>
                              <td style={SIM_CELL_STYLE}>
                                <span className={`side ${isBuy ? 'side-buy' : 'side-exit'}`}>{isBuy ? 'MUA' : 'BÁN'}</span>
                              </td>
                              <td className="n" style={SIM_CELL_STYLE}>{fmtUsd(leg.notionalUsd)}</td>
                              <td className={`n ${signToneClass(leg.weightDelta)}`} style={SIM_CELL_STYLE}>
                                {fmtSignedPct(leg.weightDelta * 100)}
                              </td>
                              <td className="n" style={SIM_CELL_STYLE}>
                                {fmtUsd(leg.costUsd ?? leg.feeUsd, 3)}
                              </td>
                              <td style={SIM_REASON_STYLE}>
                                <span className="side" title={leg.reason}>
                                  {rotationReasonLabel(leg.reason)}
                                </span>
                              </td>
                            </tr>
                          );
                        })}
                    </tbody>
                  </table>
                </div>
              )}
            </div>
          </>
        ) : null}
      </section>
    </div>
  );
}
