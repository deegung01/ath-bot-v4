import { useEffect, useRef, useState, type ReactNode } from 'react';

import {
  describeFailure,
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
import { BasketAdvisorBanner, SectorTag } from '../components/BasketAdvisor';
import { Skeleton } from '../components/Skeleton';
import { Btn, Notes, Pill, type PillTone } from '../components/ui';
import { utc } from '../format';
import { regimeShort, rotationReasonLabel } from '../labels';
import { pairsForNetwork } from '../pairMeta';
import { type ApiFailure } from '../poll';
import { useBasketAdvisor } from '../useBasketAdvisor';
import type {
  AllocationMode,
  PortfolioPreset,
  RotationConfigSuggestion,
  StrategyPreset,
  V4BacktestPayload,
  V4BacktestRequest,
  V4BacktestTrade,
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
}

/** Nến 1D của xoay vòng — API chặn trên 1825 (~5 năm UTC), warm-up 55 ngày (`ROTATION_MAX_DAILY_BARS`). */
const DAILY_BAR_PRESETS: readonly number[] = [365, 730, 1095, 1825];
const DAILY_BAR_LABELS: Readonly<Record<number, string>> = {
  365: '365 (1 năm)',
  730: '730 (2 năm)',
  1095: '1095 (3 năm)',
  1825: '1825 (5 năm)'
};
const DEFAULT_DAILY_BARS = 1825;
const EQUITY_PRESETS: readonly number[] = [25, 100, 1000, 10000, 100000];
/** Chiến lược của đường xoay vòng 1D (spec §4.2). */
const ROTATION_STRATEGIES: readonly StrategyPreset[] = ['ROTATION_1D', 'DONCHIAN_4H'];
/** Số chân rebalance hiển thị tối đa trong nhật ký (vật lý N6000 / 4GB RAM). */
const MAX_LEGS_SHOWN = 300;
const NO_PRESETS: readonly PortfolioPreset[] = [];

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
  return `$${v.toLocaleString('en-US')}`;
}

function fmtNum(v: number | null | undefined, digits = 2, prefix = '', suffix = ''): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '—';
  const n = cleanZero(v);
  return `${prefix}${n.toFixed(digits)}${suffix}`;
}

function fmtUsd(v: number | null | undefined, digits = 2): string {
  return fmtNum(v, digits, '$');
}

function fmtSignedPct(v: number | null | undefined): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '—';
  const n = cleanZero(v);
  const sign = n > 0 ? '+' : '';
  return `${sign}${n.toFixed(2)}%`;
}

function fmtSignedUsd(v: number | null | undefined): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '—';
  const sign = v > 0 ? '+' : v < 0 ? '-' : '';
  return `${sign}$${Math.abs(v).toFixed(2)}`;
}

function signToneClass(v: number | null | undefined): string {
  if (v === null || v === undefined || !Number.isFinite(v) || v === 0) return '';
  return v > 0 ? 'ok-text' : 'bad-text';
}

/** `2024-03-18` từ mốc ms (hoặc giây) — cho nhật ký rebalance 1D. */
function dayText(ts: number | null | undefined): string {
  if (ts === null || ts === undefined || !Number.isFinite(ts)) return '—';
  return utc(ts > 1e12 ? ts : ts * 1000, '—').text.slice(0, 10);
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
      <SectorTag sector={sector} />
    </button>
  );
}

export function V4SimulatorView({ token, sessionAuth = false, onBack, network = null }: V4SimulatorViewProps): ReactNode {
  const connected = token !== '' || sessionAuth;
  const authKey = token !== '' ? token : sessionAuth ? 'cookie-session' : '';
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
  const btInsufficientWarmup = btData !== null && (btData.warmupReady === false || loadedBars < warmupReq);
  const rotationResultPreset =
    btData !== null && btData.preset !== null && btData.preset !== undefined
      ? (presetList.find((p) => p.id === btData.preset) ?? null)
      : null;

  const availablePairs: readonly string[] = universe;
  const tickerOf = (p: string): string =>
    pairsForNetwork(network).find((m) => m.pair === p)?.ticker ?? p.replace('-USDT', '');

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
          <p className="sim-desc">
            Mô phỏng chiến lược trên nến đã đóng: xoay vòng 1D đa tài sản Crypto + Tech (tối đa 5 năm) — lợi nhuận,
            drawdown và hiệu suất từng giai đoạn, từng năm.
          </p>
        </div>
        <div className="sim-head-actions">
          <Btn
            kind="primary"
            small
            disabled={btLoading || !connected || rotationSel.length === 0}
            onClick={() => setReloadTick((t) => t + 1)}
            title={!connected ? 'Cần đăng nhập (token hoặc phiên cookie) trước khi chạy backtest' : 'Gọi POST /api/v4/backtest'}
          >
            {btLoading ? 'Đang chạy…' : 'Chạy kiểm thử'}
          </Btn>
          <Btn small onClick={onBack}>
            ← Quay lại Tổng quan
          </Btn>
        </div>
      </div>

      {/* Historical Backtest Section */}
      <section className="card flex flex-col gap-3 min-w-0" aria-label="Kết quả Backtest lịch sử">
        <div className="sim-section-head">
          <div className="sim-section-title">
            <h3 className="sim-h3">Kết quả kiểm thử</h3>
            {btData !== null ? (
              <Pill tone={btInsufficientWarmup ? 'warn' : 'ok'}>
                {btData.pair} · {loadedBars} nến {btData.timeframe ?? '1D'} · {btData.sources?.join(' + ') || 'SQLite/Feeds'}
              </Pill>
            ) : null}
            {btData !== null ? (
              <Pill tone="default">
                {btData.strategyPreset === 'DONCHIAN_4H' ? 'Donchian 4H' : 'Xoay vòng 1D'}
                {rotationResultPreset !== null ? ` · ${rotationResultPreset.name}` : ''}
              </Pill>
            ) : null}
          </div>
          {btData?.degraded ? <Pill tone="warn">DEGRADED (1 nguồn)</Pill> : null}
        </div>

        {/* Parameters */}
        <div className="sim-params">
          {presetsError !== null ? (
            <div className={`msg ${rotationApiMissing ? 'warn' : 'err'} flex items-center justify-between gap-2 flex-wrap`}>
              <span>
                {rotationApiMissing
                  ? `Server này chưa có API xoay vòng (GET /api/v4/portfolio/presets trả ${presetsError.status}).`
                  : `Không tải được rổ cài sẵn (/api/v4/portfolio/presets): ${describeFailure(presetsError)}`}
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
              <span className="s">Chưa có rổ cài sẵn từ API.</span>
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
                {selectedPairs.length === availablePairs.length ? 'Chỉ giữ cặp đầu' : 'Chọn tất cả'}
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
              Đang kiểm thử {rotationSel.length} mã — xoay vòng 1D nắm tối đa top K = {rotConfig.topK} mã mỗi kỳ,
              rebalance {rotConfig.rebalanceDays} ngày · min Δ {fracPct(rotConfig.minWeightDelta)}.
            </span>
            {basketChanged ? (
              <span className="msg warn" role="status">
                Rổ đã đổi sau lần chạy gần nhất — bấm “Chạy kiểm thử” để chạy lại.
              </span>
            ) : null}
          </div>

          <div className="sim-param-grid">
            <label className="sim-field">
              <span className="sim-field-label">Số nến 1D</span>
              <select className="input" value={bars1d} onChange={(e) => setBars1d(Number(e.target.value))}>
                {DAILY_BAR_PRESETS.map((n) => (
                  <option key={n} value={n}>
                    {DAILY_BAR_LABELS[n] ?? `${n} nến`}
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

          {/* Cấu hình xoay vòng 1D (V4.2) — tóm tắt luôn hiện, ô số chỉ commit khi rời ô */}
          <details className="adv-details">
            <summary>
              <span className="adv-title">Cấu hình xoay vòng 1D</span>
              <span className="adv-hint">
                rebalance {rotConfig.rebalanceDays} ngày · top K {rotConfig.topK} · buffer {rotConfig.bufferK} · Crypto
                ≤{rotConfig.cryptoMaxSlots} slot · Tech ≤{rotConfig.techMaxSlots} slot · σ*{' '}
                {fracPct(rotConfig.portfolioTargetVol)} · min Δ {fracPct(rotConfig.minWeightDelta)}
              </span>
            </summary>
            <div className="adv-body">
              <div className="sim-param-grid">
                <label className="sim-field">
                  <span className="sim-field-label">Chiến lược</span>
                  <select
                    className="input"
                    value={rotConfig.strategyPreset}
                    onChange={(e) => {
                      const next = e.target.value;
                      if (isStrategyPreset(next)) setRotConfig((c) => ({ ...c, strategyPreset: next }));
                    }}
                  >
                    {ROTATION_STRATEGIES.map((s) => (
                      <option key={s} value={s}>
                        {s === 'ROTATION_1D' ? 'Xoay vòng 1D (Rotation)' : 'Chỉ Crypto — Donchian 4H'}
                      </option>
                    ))}
                  </select>
                </label>
                <NumField
                  label="Chu kỳ rebalance (ngày)"
                  value={rotConfig.rebalanceDays}
                  min={1}
                  max={90}
                  onCommit={(v) => setRotConfig((c) => ({ ...c, rebalanceDays: v }))}
                />
                <NumField
                  label="Top K (số mã nắm giữ)"
                  value={rotConfig.topK}
                  min={1}
                  max={10}
                  onCommit={(v) => setRotConfig((c) => ({ ...c, topK: v }))}
                />
                <NumField
                  label="Buffer K (vùng đệm)"
                  value={rotConfig.bufferK}
                  min={0}
                  max={10}
                  onCommit={(v) => setRotConfig((c) => ({ ...c, bufferK: v }))}
                />
                <NumField
                  label="Trần slot Crypto"
                  value={rotConfig.cryptoMaxSlots}
                  min={0}
                  max={10}
                  onCommit={(v) => setRotConfig((c) => ({ ...c, cryptoMaxSlots: v }))}
                />
                <NumField
                  label="Trần slot Tech"
                  value={rotConfig.techMaxSlots}
                  min={0}
                  max={10}
                  onCommit={(v) => setRotConfig((c) => ({ ...c, techMaxSlots: v }))}
                />
                <NumField
                  label="σ* danh mục (%)"
                  value={Math.round(rotConfig.portfolioTargetVol * 100)}
                  min={5}
                  max={100}
                  onCommit={(v) => setRotConfig((c) => ({ ...c, portfolioTargetVol: v / 100 }))}
                />
                <NumField
                  label="Vùng đệm tỷ trọng (%)"
                  value={Math.round(rotConfig.minWeightDelta * 1000) / 10}
                  min={0}
                  max={50}
                  step={1}
                  onCommit={(v) => setRotConfig((c) => ({ ...c, minWeightDelta: v / 100 }))}
                />
              </div>
              <span className="s">
                V4.2 Adaptive: rebalance {rotConfig.rebalanceDays} ngày · top K {rotConfig.topK} · buffer {rotConfig.bufferK} ·
                Crypto ≤{rotConfig.cryptoMaxSlots} slot · Tech ≤{rotConfig.techMaxSlots} slot · σ*{' '}
                {fracPct(rotConfig.portfolioTargetVol)} · min Δ {fracPct(rotConfig.minWeightDelta)} (bỏ qua chỉnh tỷ
                trọng ≤ vùng đệm; thoát về 0 luôn thực thi ngay).
              </span>
              <span className="s">
                Cách phân bổ của preset: {rotConfig.allocationMode === 'rotation' ? 'xoay vòng (rotation)' : 'chia đều (equal_weight)'} ·
                giới hạn API: rebalance 1–90 ngày, top K 1–10, buffer 0–10, trần slot 0–10, σ* 5–100%, vùng đệm 0–50%.
              </span>
            </div>
          </details>
          {rotConfig.strategyPreset === 'DONCHIAN_4H' ? (
            <p className="msg warn" role="status">
              <b>Chỉ Crypto — Donchian 4H</b>: breakout 30/15 + EMA 24/72 + ATR 3.5 (Crypto EW, nến 4H OKX).
              Rổ chỉ được chứa mã Crypto; ngày chọn được quy đổi ×6 nến 4H.
            </p>
          ) : null}
        </div>

        {!connected ? (
          <p className="msg warn">
            Cần đăng nhập — dán DASHBOARD_AUTH_TOKEN ở đầu trang hoặc mở bằng mã đăng nhập một lần để chạy POST /api/v4/backtest.
          </p>
        ) : null}

        {btError !== null ? (
          <div className="msg err flex items-center justify-between gap-2 flex-wrap">
            <span>Không chạy được backtest: {describeFailure(btError)}</span>
            <Btn small onClick={() => setReloadTick((t) => t + 1)}>
              Thử lại
            </Btn>
          </div>
        ) : null}

        {btLoading && btData === null ? (
          <Skeleton rows={4} label="Đang chạy backtest (/api/v4/backtest)…" />
        ) : null}

        {presetsLoading ? (
          <Skeleton rows={2} label="Đang tải rổ cài sẵn (/api/v4/portfolio/presets)…" />
        ) : null}

        {btInsufficientWarmup && btData !== null ? (
          <p className="msg warn">
            Chưa đủ {warmupReq} ngày UTC đồng bộ warm-up (hiện có {loadedBars} ngày) — tăng “Số nến 1D” để xoay vòng có dữ liệu.
          </p>
        ) : null}

        {btData?.notes && btData.notes.length > 0 ? <Notes label="Ghi chú từ API Backtest" items={btData.notes} /> : null}

        {metrics !== null && btData !== null ? (
          <>
            <div className="sim-metrics">
              {metricBox('Tài sản cuối kỳ', fmtUsd(metrics.finalUsd), '', <>Vốn gốc {fmtUsd(metrics.initialUsd)}</>)}
              {metricBox(
                'Lợi nhuận năm (APR)',
                fmtSignedPct(metrics.aprPct),
                signToneClass(metrics.aprPct),
                <>
                  Tổng: {fmtSignedPct(metrics.totalReturnPct)} · B&amp;H {fmtSignedPct(metrics.buyHoldReturnPct)}
                </>
              )}
              {metricBox(
                'Mức sụt giảm tối đa',
                cleanZero(metrics.maxDdPct) === 0 ? '0.00%' : fmtNum(metrics.maxDdPct, 2, '-', '%'),
                cleanZero(metrics.maxDdPct) > 0 ? 'bad-text' : '',
                'Sụt giảm đỉnh-đáy tối đa'
              )}
              {metricBox(
                'Hiệu suất rủi ro',
                `${fmtNum(metrics.calmar, 2)} / ${fmtNum(metrics.sharpe, 2)}`,
                signToneClass(metrics.calmar),
                'Hiệu suất điều chỉnh rủi ro'
              )}
              {metricBox('Kỳ rebalance', fmtNum(metrics.rebalanceCount, 0), '', `${metrics.tradesCount} chân lệnh`)}
              {metricBox(
                'Trần slot nhóm',
                `C ≤${fmtNum(btData.config?.cryptoMaxSlots, 0)} · T ≤${fmtNum(btData.config?.techMaxSlots, 0)}`,
                '',
                `top K ${fmtNum(btData.config?.topK, 0)} · buffer ${fmtNum(btData.config?.bufferK, 0)} · API đã áp dụng`
              )}
              {metricBox(
                'Đích biến động danh mục',
                btData.config?.portfolioTargetVol === undefined
                  ? '—'
                  : fracPct(btData.config.portfolioTargetVol),
                '',
                `σ* (vol-target) · rebalance ${fmtNum(btData.config?.rebalanceDays, 0)} ngày${
                  btData.config?.minWeightDelta === undefined
                    ? ''
                    : ` · min Δ ${fracPct(btData.config.minWeightDelta)}`
                }`
              )}
              {metricBox(
                'Phí & Trượt giá',
                fmtUsd(metrics.feesPaidUsd),
                '',
                `${fmtNum(btData.config?.costBpsPerSide, 0)} bps/lượt`
              )}
            </div>

            {/* Lợi nhuận theo từng năm — payload xoay vòng 1D có `yearlyReturns` (spec §4.2). */}
            {btData.yearlyReturns !== undefined && btData.yearlyReturns.length > 0 ? (
              <div className="flex flex-col gap-2 min-w-0">
                <div className="flex items-center justify-between gap-2 flex-wrap">
                  <h4 className="sim-h4 m-0">Lợi nhuận theo từng năm (UTC)</h4>
                  <span className="s">Do API /api/v4/backtest trả về (yearlyReturns)</span>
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

            {/* Nhật ký rebalance xoay vòng 1D */}
            <div className="flex flex-col gap-2 min-w-0">
              <div className="flex items-center justify-between gap-2 flex-wrap">
                <h4 className="sim-h4 m-0">Nhật ký rebalance xoay vòng 1D ({rotationLegs.length} chân)</h4>
                <span className="s">
                  {fmtNum(metrics.rebalanceCount, 0)} kỳ rebalance · hiện {Math.min(MAX_LEGS_SHOWN, rotationLegs.length)} chân gần nhất
                </span>
              </div>
              {rotationLegs.length === 0 ? (
                <div className="empty">
                  <p className="empty-title">Không có chân rebalance nào trong cửa sổ này</p>
                  <p className="s m-0">
                    {btInsufficientWarmup
                      ? `Số ngày nạp (${loadedBars}) nhỏ hơn ngưỡng warm-up ${warmupReq} ngày.`
                      : 'Không mã nào vượt Cash Shield (close > EMA50) và ngưỡng RS — danh mục giữ tiền mặt.'}
                  </p>
                </div>
              ) : (
                <div className="vscroll sim-trade-scroll" style={{ maxHeight: '320px' }}>
                  <table className="sim-trade-table">
                    <thead>
                      <tr>
                        <th title="Ngày UTC">Ngày</th>
                        <th>Mã</th>
                        <th>Chiều</th>
                        <th className="n">Danh nghĩa</th>
                        <th className="n">Δ tỷ trọng</th>
                        <th className="n">Phí + trượt giá</th>
                        <th>Lý do</th>
                      </tr>
                    </thead>
                    <tbody>
                      {rotationLegs
                        .slice(-MAX_LEGS_SHOWN)
                        .reverse()
                        .map((leg, i) => (
                          <tr key={`${leg.entryTime}-${leg.symbol}-${leg.side}-${i}`}>
                            <td className="mono">{dayText(leg.entryTime)}</td>
                            <td className="mono">
                              {tickerOf(leg.symbol)} <span className="src">{leg.symbol}</span>
                            </td>
                            <td>
                              <span className={`side ${leg.side.toUpperCase() === 'BUY' ? 'side-buy' : 'side-exit'}`}>{leg.side}</span>
                            </td>
                            <td className="n">{fmtUsd(leg.notionalUsd)}</td>
                            <td className={`n ${signToneClass(leg.weightDelta)}`}>{fmtSignedPct(leg.weightDelta * 100)}</td>
                            <td className="n">{fmtUsd(leg.costUsd ?? leg.feeUsd, 3)}</td>
                            <td>
                              <span className="side" title={leg.reason}>
                                {rotationReasonLabel(leg.reason)}
                              </span>
                            </td>
                          </tr>
                        ))}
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
