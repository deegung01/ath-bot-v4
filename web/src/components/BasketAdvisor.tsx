/**
 * PAIR SELECTION ADVISOR — khối dựng sẵn dùng chung của màn Kiểm thử lịch sử (`V4SimulatorView`) và
 * Cấu hình Bot (`ServiceCenterView`) theo `.zcode/rotation-spec.md` §2.3:
 *  - nhãn nhóm màu (`Crypto` / `Tech` / `Other`) cạnh mỗi cặp — luôn có CHỮ, màu chỉ là phụ;
 *  - bộ đếm trực tiếp `Crypto: 3 (khuyến nghị 2–3) | Tech: 8 (khuyến nghị 6–8+) | Other: 0`;
 *  - Advisor Banner: điểm `score`, các `recommendations`, nút 1-click "Áp dụng rổ khuyến nghị"
 *    khi `score` là `warning` / `unbalanced`.
 *
 * Dữ liệu đánh giá lấy từ `useBasketAdvisor` (debounce 300 ms với `/evaluate-basket`).
 */

import type { ReactNode } from 'react';

import { describeFailurePlain } from '../api';
import { RECOMMENDED_RANGE, SECTOR_LABEL, SECTOR_ORDER, withinRecommendedRange } from '../basket';
import type { AssetSector, BasketCounts } from '../types';
import type { BasketAdvisorState } from '../useBasketAdvisor';
import { Btn, Pill, type PillTone } from './ui';

/* ─────────────────────────── nhãn nhóm & bộ đếm ─────────────────────────── */

/** Nhãn nhóm màu đặt cạnh mỗi cặp. */
export function SectorTag({
  sector,
  label
}: {
  readonly sector: AssetSector;
  readonly label?: string;
}): ReactNode {
  return <span className={`bsk-tag ${sector}`}>{label ?? SECTOR_LABEL[sector]}</span>;
}

/** Số ngoài khoảng khuyến nghị (Crypto 2–3 · Tech ≥ 6 · Other 0) nổi màu cảnh báo. */
export function BasketCounters({ counts }: { readonly counts: BasketCounts }): ReactNode {
  return (
    <div
      className="bsk-counts"
      role="group"
      aria-label={SECTOR_ORDER.map(
        (sector) => `${SECTOR_LABEL[sector]}: ${counts[sector]} (khuyến nghị ${RECOMMENDED_RANGE[sector]})`
      ).join(', ')}
    >
      {SECTOR_ORDER.map((sector, i) => (
        <span key={sector} className="bsk-count">
          {i > 0 ? (
            <>
              <span className="bsk-count-sep" aria-hidden="true">
                |
              </span>{' '}
            </>
          ) : null}
          {SECTOR_LABEL[sector]}:{' '}
          <b className={withinRecommendedRange(sector, counts[sector]) ? '' : 'warn-text'}>{counts[sector]}</b>{' '}
          <span className="bsk-count-why">(khuyến nghị {RECOMMENDED_RANGE[sector]})</span>
        </span>
      ))}
    </div>
  );
}

/* ─────────────────────────── Advisor Banner ─────────────────────────── */

type BannerScore = 'optimal' | 'warning' | 'unbalanced';

function normalizeScore(score: string): BannerScore {
  return score === 'optimal' || score === 'warning' ? score : 'unbalanced';
}

function scoreTone(score: BannerScore): PillTone {
  if (score === 'optimal') return 'ok';
  if (score === 'warning') return 'warn';
  return 'bad';
}

function scoreLabel(score: BannerScore): string {
  if (score === 'optimal') return 'Cân bằng';
  if (score === 'warning') return 'Cảnh báo';
  return 'Chưa cân bằng';
}

const REC_LEVELS: readonly string[] = ['warning', 'info', 'optimal'];

function levelLabel(level: string): string {
  const raw = level.trim().toLowerCase();
  if (raw === 'warning') return 'Cảnh báo';
  if (raw === 'info') return 'Ghi chú';
  if (raw === 'optimal') return 'Tốt';
  return level;
}

/** Class màu của mức khuyến nghị — chỉ nhận mức đã biết, còn lại trung tính. */
function levelClass(level: string): string {
  const raw = level.trim().toLowerCase();
  return REC_LEVELS.includes(raw) ? raw : 'neutral';
}

export interface BasketAdvisorBannerProps {
  readonly advisor: BasketAdvisorState;
  /** Có nút 1-click "Áp dụng rổ khuyến nghị" khi `score` là `warning`/`unbalanced`; `null`/bỏ trống = không có. */
  readonly onApplyRecommended?: (() => void) | null;
  /** Dòng giải thích thêm phía dưới banner. */
  readonly note?: string | null;
}

export function BasketAdvisorBanner({
  advisor,
  onApplyRecommended = null,
  note = null
}: BasketAdvisorBannerProps): ReactNode {
  const { counts, evaluation, error, pending, enabled } = advisor;
  // Bộ đếm: tại chỗ ngay lập tức, nhường chỗ cho `counts` của API khi đã có kết quả khớp rổ hiện tại.
  const shownCounts = evaluation?.counts ?? counts;
  const neutral = (children: ReactNode): ReactNode => (
    <div className="bsk-banner" role="status" aria-live="polite">
      <span className="bsk-banner-title">Tư vấn cấu trúc rổ</span>
      <BasketCounters counts={shownCounts} />
      {children}
      {note !== null ? <span className="s">{note}</span> : null}
    </div>
  );

  if (!enabled) {
    return neutral(
      <span>Cần kết nối API để chấm điểm rổ — bộ đếm nhóm vẫn chạy tại chỗ.</span>
    );
  }

  if (evaluation === null) {
    if (counts.total === 0) {
      return neutral(<span>Chưa chọn mã nào — chọn ít nhất một cặp để Advisor chấm điểm.</span>);
    }
    if (pending || error === null) {
      return neutral(<span>Đang chấm điểm rổ ({counts.total} mã)…</span>);
    }
    return neutral(
      <span className="flex items-center justify-between gap-2 flex-wrap">
        <span>Không chấm được rổ: {describeFailurePlain(error)}</span>
        <Btn small onClick={advisor.refresh}>
          Thử lại
        </Btn>
      </span>
    );
  }

  const score = normalizeScore(evaluation.score);
  const needsFix = score === 'warning' || score === 'unbalanced';
  return (
    <div className={`bsk-banner is-${score}`} role="status" aria-live="polite">
      <div className="bsk-banner-head">
        <span className="bsk-banner-title">Tư vấn cấu trúc rổ</span>
        <Pill tone={scoreTone(score)}>{scoreLabel(score)}</Pill>
      </div>
      <BasketCounters counts={shownCounts} />
      {evaluation.recommendations.length > 0 ? (
        <ul className="bsk-recs">
          {evaluation.recommendations.map((rec) => (
            <li key={rec.code} className="bsk-rec">
              <span className={`bsk-rec-level ${levelClass(rec.level)}`}>{levelLabel(rec.level)}</span>
              <span>{rec.message}</span>
            </li>
          ))}
        </ul>
      ) : (
        <span>
          API không có cảnh báo cụ thể cho rổ này — cấu trúc khuyến nghị là {RECOMMENDED_RANGE.crypto} Crypto +{' '}
          {RECOMMENDED_RANGE.tech} Tech.
        </span>
      )}
      {evaluation.suggestedConfig ? (
        <span className="s">
          Cấu hình gợi ý: giữ tối đa {evaluation.suggestedConfig.topK} mã · giữ thêm vùng đệm{' '}
          {evaluation.suggestedConfig.bufferK} mã · tối đa {evaluation.suggestedConfig.cryptoMaxSlots} mã Crypto ·{' '}
          {evaluation.suggestedConfig.techMaxSlots} mã Tech · điều chỉnh mỗi {evaluation.suggestedConfig.rebalanceDays}{' '}
          ngày · dao động mục tiêu {Math.round(evaluation.suggestedConfig.portfolioTargetVol * 100)}%/năm.
        </span>
      ) : null}
      {note !== null ? <span className="s">{note}</span> : null}
      {needsFix && onApplyRecommended !== null ? (
        <div>
          <Btn kind="primary" small onClick={onApplyRecommended}>
            Áp dụng rổ khuyến nghị
          </Btn>
        </div>
      ) : null}
    </div>
  );
}
