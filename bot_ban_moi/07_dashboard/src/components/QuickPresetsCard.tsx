import { useState, type ReactNode } from 'react';
import { describeFailure, toFailure, updateRuntimeConfig } from '../api';
import type { ConfigSummaryPayload, RuntimeConfigPatch } from '../types';
import { Pill } from './ui';

export interface QuickPresetsCardProps {
  readonly token: string;
  readonly configSummary: ConfigSummaryPayload | null;
  readonly onApplied: (updated: ConfigSummaryPayload) => void;
}

interface PresetDef {
  readonly id: 'conservative' | 'standard' | 'growth';
  readonly label: string;
  readonly desc: string;
  readonly patch: RuntimeConfigPatch;
}

const PRESETS: readonly PresetDef[] = [
  {
    id: 'conservative',
    label: 'Bảo thủ V4',
    desc: 'V4 · σ* 12% · λK 0.25 · Gas ≤ $0.020',
    patch: {
      strategyVersion: 'V4',
      strategyProfile: 'TREND_ONLY',
      capitalMode: 'AUTO',
      targetVolPct: 12,
      kellyFraction: 0.25,
      maxGasUsd: 0.02
    }
  },
  {
    id: 'standard',
    label: 'Chuẩn V4 (Khuyên dùng)',
    desc: 'V4 · σ* 18% · λK 0.35 · Gas ≤ $0.025',
    patch: {
      strategyVersion: 'V4',
      strategyProfile: 'HYBRID',
      capitalMode: 'AUTO',
      targetVolPct: 18,
      kellyFraction: 0.35,
      maxGasUsd: 0.025
    }
  },
  {
    id: 'growth',
    label: 'Tăng trưởng V4',
    desc: 'V4 · σ* 24% · λK 0.50 · Gas ≤ $0.040',
    patch: {
      strategyVersion: 'V4',
      strategyProfile: 'HYBRID',
      capitalMode: 'AUTO',
      targetVolPct: 24,
      kellyFraction: 0.50,
      maxGasUsd: 0.04
    }
  }
];

function matchesPreset(cfg: ConfigSummaryPayload | null, preset: PresetDef): boolean {
  if (!cfg) return false;
  const p = preset.patch;
  if (p.targetVolPct !== undefined && cfg.targetVolPct !== undefined) {
    if (Math.abs(cfg.targetVolPct - p.targetVolPct) > 0.5) return false;
  } else if (cfg.targetVolPct === undefined) {
    return false;
  }
  if (p.kellyFraction !== undefined && cfg.kellyFraction !== undefined) {
    if (Math.abs(cfg.kellyFraction - p.kellyFraction) > 0.02) return false;
  }
  return true;
}

export function QuickPresetsCard({
  token,
  configSummary,
  onApplied
}: QuickPresetsCardProps): ReactNode {
  const [savingId, setSavingId] = useState<string | null>(null);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);

  const handleSelect = async (preset: PresetDef): Promise<void> => {
    if (token === '') return;
    setSavingId(preset.id);
    setStatusMsg(null);
    const ac = new AbortController();
    try {
      const updated = await updateRuntimeConfig(token, preset.patch, ac.signal);
      setStatusMsg(`Đã kích hoạt cấu hình "${preset.label}" (hiệu lực ngay).`);
      onApplied(updated);
    } catch (e) {
      setStatusMsg(`Lỗi áp dụng: ${describeFailure(toFailure(e))}`);
    } finally {
      setSavingId(null);
    }
  };

  return (
    <section className="card flex flex-col gap-2.5 min-w-0" aria-label="Cấu hình nhanh V4 1-Click">
      <div className="flex items-center justify-between gap-2 flex-wrap">
        <h2 className="lbl m-0">Cấu hình Nhanh V4 (1-Click)</h2>
        <Pill tone={configSummary ? 'ok' : 'default'}>
          {configSummary
            ? `${configSummary.strategyVersion || 'V4'} · σ* ${(configSummary.targetVolPct ?? 18).toFixed(0)}% · λK ${(configSummary.kellyFraction ?? 0.35).toFixed(2)}`
            : 'Chưa nạp token'}
        </Pill>
      </div>

      <div className="flex flex-col gap-2">
        {PRESETS.map((preset) => {
          const active = matchesPreset(configSummary, preset);
          const busy = savingId === preset.id;
          return (
            <button
              key={preset.id}
              type="button"
              disabled={token === '' || savingId !== null}
              onClick={() => void handleSelect(preset)}
              className={`w-full text-left p-2.5 rounded-lg border transition-colors flex flex-col gap-1 min-h-[44px] ${
                active
                  ? 'border-[var(--accent)] bg-[var(--accent-subtle)]'
                  : 'border-[var(--border-subtle)] bg-[var(--bg-elevated)] hover:border-[var(--border-default)]'
              } disabled:opacity-55`}
              aria-pressed={active}
            >
              <div className="flex items-center justify-between gap-2">
                <span className="font-semibold text-xs text-[var(--text-primary)]">
                  {busy ? `Đang áp dụng ${preset.label}…` : preset.label}
                </span>
                {active ? <Pill tone="ok">Đang dùng</Pill> : null}
              </div>
              <span className="text-xs font-mono tabular-nums text-[var(--text-secondary)]">{preset.desc}</span>
            </button>
          );
        })}
      </div>

      {statusMsg !== null ? (
        <div className="text-xs text-[var(--accent)]">{statusMsg}</div>
      ) : token === '' ? (
        <div className="text-xs text-[var(--text-muted)]">Nhập API Token để chuyển nhanh cấu hình.</div>
      ) : null}
    </section>
  );
}
