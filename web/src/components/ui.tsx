/**
 * P9-4 — Khối dựng sẵn (presentational) dùng chung: khung `section`, hàng nhãn/giá trị, ô giá trị
 * `V` (kèm lý do khi thiếu), băng báo trạng thái nguồn, nút có vùng bấm ≥44px, ghi chú.
 *
 * Luật được mã hoá ở đây (một chỗ, mọi khối dùng chung):
 *  - giá trị thiếu ⇒ `—` + LÝ DO hiện bằng CHỮ (không phụ thuộc hover) và cũng nằm trong `title`;
 *  - `null` KHÔNG bao giờ render thành `0`;
 *  - trạng thái kèm ký hiệu ▲/▼/● (CSS `::before` theo `tone`) + CHỮ do `Value.text` mang;
 *  - số vừa cập nhật nháy nhẹ 180 ms (`FlashV`) — chuyển động có NGHĨA, không animate width/height.
 */

import { useEffect, useRef, useState, type ReactNode } from 'react';

import { describeFailure } from '../api';
import type { Value } from '../format';
import type { Poll } from '../poll';

/* ─────────────────────────── nháy số vừa cập nhật ─────────────────────────── */

/** `true` trong 180 ms kể từ khi `text` ĐỔI (lần render đầu không nháy). */
export function useFlash(text: string): boolean {
  const prev = useRef<string | null>(null);
  const [on, setOn] = useState(false);
  useEffect(() => {
    if (prev.current === null) {
      prev.current = text;
      return undefined;
    }
    if (prev.current === text) return undefined;
    prev.current = text;
    setOn(true);
    const t = window.setTimeout(() => setOn(false), 180);
    return () => window.clearTimeout(t);
  }, [text]);
  return on;
}

/* ─────────────────────────── ô giá trị ─────────────────────────── */

/** Một ô giá trị: chữ + sắc thái + ký hiệu; thiếu thì `—` kèm lý do. `showWhy=false` khi bố cục cha
 * (vd `Row`) tự in lý do thành dòng riêng — tránh in lý do HAI LẦN. */
export function V({ v, flash = false, showWhy = true }: { readonly v: Value; readonly flash?: boolean; readonly showWhy?: boolean }): ReactNode {
  return (
    <span
      className={`v ${v.tone}${flash ? ' flash' : ''}`}
      title={v.title ?? v.reason ?? undefined}
      aria-label={v.reason === null ? v.text : `${v.text} — lý do: ${v.reason}`}
    >
      <span className="num">{v.text}</span>
      {showWhy && v.reason !== null ? <span className="why">{v.reason}</span> : null}
    </span>
  );
}

/** Ô giá trị tự nháy khi số đổi (dùng cho các số "đang chạy": giá, tuổi quote, equity…). */
export function FlashV({ v, showWhy = true }: { readonly v: Value; readonly showWhy?: boolean }): ReactNode {
  const on = useFlash(`${v.text}|${v.tone}`);
  return <V v={v} flash={on} showWhy={showWhy} />;
}

/**
 * Ngưỡng "giá trị dài" của luật bố cục dải nhãn+giá trị+lý do (`styles.css` §LƯỚI Ô): cột hẹp nhất
 * của dải là 320px ⇒ ô giá trị rộng ~161px ≈ 20 ký tự mono 12px (đã tính cả ký hiệu ▲/▼/●) ⇒ giá trị
 * dài hơn không giữ được MỘT dòng trong ô lưới và phải chiếm trọn hàng (`grid-column: 1 / -1`).
 */
const ROW_SPREAD_AT = 20;

/** Một hàng nhãn (trái, chữ nhỏ) + giá trị (phải, mono, MỘT dòng); lý do (khi có) là dòng RIÊNG dưới giá trị. */
export function Row({ k, v, flash = false, hint }: { readonly k: string; readonly v: Value; readonly flash?: boolean; readonly hint?: string }): ReactNode {
  // Luật bố cục (vá lỗi "chân bảng #ledger vỡ cột ở 1440"): ô CÓ lý do hoặc ô có giá trị dài hơn
  // một dòng của ô lưới hẹp nhất ⇒ chiếm trọn bề ngang của dải (`.row-spread`), lý do in thành dòng
  // riêng phía dưới — KHÔNG nhét lý do/giá trị dài vào ô lưới nhiều cột, không bóp cột bên cạnh.
  // Ngoài các dải lưới (.chips/.sources/.footer-totals) class này vô hại: `.row` đơn lẻ vẫn là
  // lưới 2 cột nhãn|giá trị như cũ, còn `.why` thành dòng rộng dưới giá trị (dễ đọc hơn).
  const spread = v.reason !== null || v.text.length > ROW_SPREAD_AT;
  return (
    <div className={`row${spread ? ' row-spread' : ''}`}>
      <span className="k" title={hint ?? undefined}>
        {k}
      </span>
      {flash ? <FlashV v={v} showWhy={false} /> : <V v={v} showWhy={false} />}
      {v.reason !== null ? <span className="why">{v.reason}</span> : null}
    </div>
  );
}

/** Hàng nhãn + NỘI DUNG TÙY Ý (ReactNode — vd ô chứa link explorer) — cùng luật spread của `Row`:
 *  `spread` ⇒ chiếm trọn bề ngang của dải; `why` (nếu có) in thành dòng RIÊNG dưới nội dung. */
export function RawRow({ k, children, hint, spread = false, why = null }: {
  readonly k: string;
  readonly children: ReactNode;
  readonly hint?: string;
  readonly spread?: boolean;
  readonly why?: string | null;
}): ReactNode {
  return (
    <div className={`row${spread ? ' row-spread' : ''}`}>
      <span className="k" title={hint ?? undefined}>
        {k}
      </span>
      {children}
      {why !== null ? <span className="why">{why}</span> : null}
    </div>
  );
}

/* ─────────────────────────── khung & băng trạng thái ─────────────────────────── */

export interface SectionProps {
  readonly id: string;
  readonly title: string;
  readonly subtitle?: ReactNode;
  /** Vùng bên phải tiêu đề (nút lọc, nhịp…). */
  readonly right?: ReactNode;
  /** Poll của khối (để hiện hướng dẫn "cần token", lỗi, và đánh dấu số CŨ). */
  readonly poll?: Poll<unknown>;
  readonly what?: string;
  readonly scroll?: boolean;
  readonly children: ReactNode;
}

/** Khối = `section` neo bằng `id` (DASHBOARD_SPEC: một trang, không router). */
export function Section({ id, title, subtitle, right, poll, what = 'khối này', scroll = false, children }: SectionProps): ReactNode {
  const enabled = poll === undefined ? true : poll.enabled;
  const err = poll?.error ?? null;
  const stale = err !== null && poll?.data !== null && poll?.data !== undefined;
  return (
    <section id={id}>
      <header className="sect-head">
        <h2>{title}</h2>
        <span className="grow" />
        {right ?? null}
      </header>
      {subtitle !== undefined ? <p className="sub">{subtitle}</p> : null}
      {poll !== undefined && !enabled ? (
        <p className="msg warn">
          cần token — dán DASHBOARD_AUTH_TOKEN vào ô ở đầu trang rồi bấm “Áp dụng”: mọi route /api/** sẽ trả 401 khi thiếu
          token, nên {what} chưa đọc được.
        </p>
      ) : null}
      {enabled && err !== null ? (
        <p className={stale ? 'msg warn' : 'msg err'}>
          {stale ? `nguồn đang LỖI (số dưới đây là lần đọc CŨ, không phải số mới): ${describeFailure(err)}` : `không đọc được ${what}: ${describeFailure(err)}`}
        </p>
      ) : null}
      <div className={`sect-body${scroll ? ' scroll' : ''}${stale ? ' stale' : ''}`}>{children}</div>
    </section>
  );
}

/** Dòng thời điểm của khối: `generatedAtMs` + tuổi + nguồn. Mọi con số phải có nguồn + thời điểm. */
export function Stamp({ label, atMs, nowMs, source }: { readonly label: string; readonly atMs: number | null; readonly nowMs: number; readonly source?: string }): ReactNode {
  if (atMs === null) {
    return (
      <p className="small">
        {label}: chưa có mốc thời gian (chưa đọc được lần nào){source === undefined ? '' : ` · nguồn: ${source}`}
      </p>
    );
  }
  return (
    <p className="small">
      {label}: {new Date(atMs).toISOString().replace('T', ' ').slice(0, 19)} UTC · cách đây {Math.max(0, nowMs - atMs)} ms
      {source === undefined ? '' : ` · nguồn: ${source}`}
    </p>
  );
}

/** Ghi chú: hiện LUÔN (không cần hover) — dùng cho lý do của các giá trị `null`. */
export function Notes({ label, items, id }: { readonly label: string; readonly items: readonly string[]; readonly id?: string }): ReactNode {
  return (
    <div className="notes" id={id}>
      <div className="notes-label">{label}</div>
      {items.length === 0 ? <div className="small">(không có ghi chú — mọi nguồn của khối này đọc được)</div> : <ul>{items.map((n, i) => <li key={`${i}-${n.slice(0, 24)}`}>{n}</li>)}</ul>}
    </div>
  );
}

/* ─────────────────────────── nút ─────────────────────────── */

export interface BtnProps {
  readonly children: ReactNode;
  readonly onClick: () => void;
  readonly disabled?: boolean;
  readonly title?: string;
  readonly ariaLabel?: string;
  readonly pressed?: boolean;
  readonly role?: 'tab';
  readonly selected?: boolean;
  /** `normal` = trắng (mẫu `.btn2`) · `primary` = nền tối #14181F (mẫu `.btn`) · `danger` = trắng + chữ bad. */
  readonly kind?: 'normal' | 'primary' | 'danger';
  /** Nút PHỤ nhỏ cạnh nhãn (Đọc lại): cao 30px, `.tap` vẫn mở vùng bấm ≥44px. */
  readonly small?: boolean;
}

/** Nút: vùng bấm ≥44×44px nhờ lớp `.tap` (mở rộng vùng bấm, KHÔNG làm thô layout) + `aria-label`/`title`. */
export function Btn({ children, onClick, disabled = false, title, ariaLabel, pressed, role, selected, kind = 'normal', small = false }: BtnProps): ReactNode {
  const cls = [
    'tap',
    kind === 'danger' ? 'danger' : '',
    kind === 'primary' ? 'primary' : '',
    small ? 'btn-sm' : ''
  ].filter(Boolean).join(' ');
  return (
    <button
      type="button"
      role={role}
      className={cls}
      onClick={onClick}
      disabled={disabled}
      title={title}
      aria-label={ariaLabel ?? (typeof children === 'string' ? children : title)}
      aria-pressed={role === 'tab' || pressed === undefined ? undefined : pressed}
      aria-selected={role === 'tab' ? selected : undefined}
    >
      {children}
    </button>
  );
}

/* ─────────────────────────── pill (mẫu mới 01/11/2026) ─────────────────────────── */

export type PillTone = 'default' | 'ok' | 'warn' | 'bad';

export interface PillProps {
  readonly children: ReactNode;
  /** `ok`/`warn`/`bad` = pill màu của mẫu; `default` = pill trung tính #EEF1F4. */
  readonly tone?: PillTone;
  /** Chuỗi giải thích đầy đủ (lý do/nguồn) — hiện qua `title`, chữ pill vẫn gọn. */
  readonly title?: string | null;
}

/** Pill bo 999px của mẫu mới (`build/p9/mock_moi/*.html` §1.1): thông tin trạng thái ngắn, CHỮ + màu. */
export function Pill({ children, tone = 'default', title }: PillProps): ReactNode {
  return (
    <span className={`pill${tone === 'default' ? '' : ` ${tone}`}`} title={title ?? undefined}>
      {children}
    </span>
  );
}
