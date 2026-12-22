import { useState, type ReactNode } from 'react';
import { describeFailure, toFailure, updateRuntimeConfig } from '../api';
import type { ConfigSummaryPayload, RuntimeConfigPatch } from '../types';
import { Pill } from './ui';

export interface QuickPresetsCardProps {
  readonly token: string;
  readonly sessionAuth?: boolean;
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
    label: 'Bảo thủ',
    desc: 'Dao động mục tiêu 20%/năm · Kelly 0.25',
    patch: {
      capitalMode: 'AUTO',
      targetVolPct: 20,
      kellyFraction: 0.25,
      maxGasUsd: 0.02
    }
  },
  {
    id: 'standard',
    label: 'Chuẩn (khuyên dùng)',
    desc: 'Dao động mục tiêu 28%/năm · Kelly 0.35',
    patch: {
      capitalMode: 'AUTO',
      targetVolPct: 28,
      kellyFraction: 0.35,
      maxGasUsd: 0.025
    }
  },
  {
    id: 'growth',
    label: 'Tăng trưởng',
    desc: 'Dao động mục tiêu 40%/năm · Kelly 0.50',
    patch: {
      capitalMode: 'AUTO',
      targetVolPct: 40,
      kellyFraction: 0.5,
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
  sessionAuth = false,
  configSummary,
  onApplied
}: QuickPresetsCardProps): ReactNode {
  const connected = token !== '' || sessionAuth;
  const [savingId, setSavingId] = useState<string | null>(null);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);

  const handleSelect = async (preset: PresetDef): Promise<void> => {
    if (!connected) return;
    setSavingId(preset.id);
    setStatusMsg(null);
    const ac = new AbortController();
    try {
      const updated = await updateRuntimeConfig(token, preset.patch, ac.signal);
      setStatusMsg(`Đã kích hoạt cấu hình "${preset.label}".`);
      onApplied(updated);
    } catch (e) {
      setStatusMsg(`Lỗi áp dụng: ${describeFailure(toFailure(e))}`);
    } finally {
      setSavingId(null);
    }
  };

  return (
    <section className="pro-subsection" aria-label="Cấu hình nhanh">
      <div className="flex items-center justify-between gap-2 flex-wrap">
        <h2 className="lbl m-0">Cấu hình nhanh</h2>
        <Pill tone={configSummary ? 'ok' : 'default'}>
          {configSummary
            ? `Dao động mục tiêu ${(configSummary.targetVolPct ?? 28).toFixed(0)}%/năm · Kelly ${(configSummary.kellyFraction ?? 0.35).toFixed(2)}`
            : 'Chưa kết nối'}
        </Pill>
      </div>
      <span className="s m-0">
        Dao động mục tiêu là mức biến động trong năm mà bot hướng tới — không phải mức lỗ tối đa.
      </span>

      <div className="preset-list">
        {PRESETS.map((preset) => {
          const active = matchesPreset(configSummary, preset);
          const busy = savingId === preset.id;
          return (
            <button
              key={preset.id}
              type="button"
              disabled={!connected || savingId !== null}
              onClick={() => void handleSelect(preset)}
              className={`preset-btn${active ? ' is-active' : ''}`}
              aria-pressed={active}
              title={preset.desc}
            >
              <span className="preset-name">{busy ? `Đang áp dụng ${preset.label}…` : preset.label}</span>
              <span className="preset-desc">{preset.desc}</span>
              {active ? <Pill tone="ok">Đang dùng</Pill> : null}
            </button>
          );
        })}
      </div>

      {statusMsg !== null ? (
        <div className="text-[13px] text-[var(--accent)]">{statusMsg}</div>
      ) : !connected ? (
        <div className="text-[13px] text-[var(--text-muted)]">Kết nối API để chuyển nhanh cấu hình.</div>
      ) : null}
    </section>
  );
}
