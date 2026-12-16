/**
 * P9-4 — ĐỊNH DẠNG & SẮC THÁI cho mọi con số của dashboard.
 *
 * Luật của hợp đồng dữ liệu (`types.ts`): giá trị chưa đo được là `null`.
 * Ở đây `null` **luôn** thành `Value` với `text = '—'` VÀ `reason` (lý do) — không nhánh im lặng.
 * Trạng thái KHÔNG chỉ bằng màu: `tone` lái ký hiệu ▲/▼/● (qua CSS) còn CHỮ thì do `text` mang
 * (vd `word(v, 'KHỚP', 'LỖI', …)`), theo DESIGN_RULES §1.
 */

/** Ký tự gạch ngang dài dùng cho MỌI giá trị thiếu (yêu cầu của brief). */
export const EM_DASH = '—';

/** Sắc thái hiển thị: tốt / xấu / cảnh báo / chưa biết. `none` = `●` (chưa biết), KHÔNG phải "xấu". */
export type Tone = 'good' | 'bad' | 'warn' | 'none';

/** Một giá trị đã sẵn sàng để vẽ: chữ + sắc thái + LÝ DO (khi thiếu) + tooltip. */
export interface Value {
  readonly text: string;
  readonly tone: Tone;
  readonly reason: string | null;
  readonly title: string | null;
}

/** Giá trị thiếu: `—` + lý do (bắt buộc có lý do; nếu tầng gọi không nêu thì nói thẳng là không rõ nguồn). */
export function missing(reason: string, title?: string | null): Value {
  return { text: EM_DASH, tone: 'none', reason, title: title ?? reason };
}

export function value(text: string, tone: Tone = 'none', reason: string | null = null, title: string | null = null): Value {
  return { text, tone, reason, title: title ?? reason };
}

/* ─────────────────────────── số ─────────────────────────── */

export interface NumOpts {
  /** Số chữ số thập phân; bỏ trống ⇒ 0 nếu là số nguyên, 4 nếu là số thực. */
  readonly digits?: number;
  readonly suffix?: string;
  readonly prefix?: string;
  /** Lý do in kèm khi giá trị thiếu. */
  readonly reason?: string;
  readonly tone?: Tone;
}

/** Số → `Value`. `null`/`undefined`/`NaN`/`Infinity` ⇒ `—` + lý do (KHÔNG bao giờ thành `0`). */
export function num(v: number | null | undefined, o: NumOpts = {}): Value {
  if (v === null || v === undefined || !Number.isFinite(v)) {
    return missing(o.reason ?? 'chưa đo được (nguồn không trả giá trị này)');
  }
  const digits = o.digits ?? (Number.isInteger(v) ? 0 : 4);
  const body = v.toFixed(digits);
  return value(`${o.prefix ?? ''}${body}${o.suffix ?? ''}`, o.tone ?? 'none');
}

/** Số nguyên có nhãn đơn vị (alerts, cycles, số lệnh…). */
export function int(v: number | null | undefined, reason: string, suffix = ''): Value {
  return num(v, { digits: 0, suffix, reason });
}

/** USD — mặc định 4 chữ số thập phân (micro-lệnh nên 2 chữ số là quá thô); 0 → `$0.0000` là số THẬT. */
export function usd(v: number | null | undefined, reason: string, digits = 4): Value {
  return num(v, { digits, suffix: '', prefix: '$', reason });
}

/** bps (điểm cơ bản) — độ lệch/ngưỡng/chi phí. */
export function bps(v: number | null | undefined, reason: string, digits = 2): Value {
  return num(v, { digits, suffix: ' bps', reason });
}

/** Một giá trị ĐO theo ms (độ trễ kênh). `0` thật không phân biệt được với "chưa đo" ⇒ API trả `null`. */
export function msReading(reading: { readonly ms: number | null; readonly reason: string | null } | null | undefined, label: string): Value {
  if (reading === null || reading === undefined) return missing(`${label}: khối độ trễ chưa trả dữ liệu`);
  if (reading.ms === null) {
    return missing(reading.reason ?? `${label}: chưa đo được (nguồn không nêu lý do)`);
  }
  return num(reading.ms, { digits: 0, suffix: ' ms', tone: reading.ms > 1000 ? 'warn' : 'good' });
}

/** Khoảng thời gian dạng người đọc được: `—` khi chưa có. */
export function duration(v: number | null | undefined, reason: string): Value {
  if (v === null || v === undefined || !Number.isFinite(v)) return missing(reason);
  if (v < 1000) return value(`${Math.round(v)} ms`);
  if (v < 60_000) return value(`${(v / 1000).toFixed(1)} s`);
  if (v < 3_600_000) return value(`${(v / 60_000).toFixed(1)} phút`);
  return value(`${(v / 3_600_000).toFixed(2)} giờ`);
}

/* ─────────────────────────── thời gian ─────────────────────────── */

/** ISO UTC đọc được: `2026-10-20 05:31:07`. Mọi thời điểm trên UI đều là UTC và ghi rõ trong nhãn. */
export function utc(ms: number | null | undefined, reason: string): Value {
  if (ms === null || ms === undefined || !Number.isFinite(ms) || ms <= 0) return missing(reason);
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return missing(`${reason} (giá trị thời gian không hợp lệ)`);
  const p = (n: number, w = 2): string => String(n).padStart(w, '0');
  return value(
    `${d.getUTCFullYear()}-${p(d.getUTCMonth() + 1)}-${p(d.getUTCDate())} ${p(d.getUTCHours())}:${p(d.getUTCMinutes())}:${p(d.getUTCSeconds())}`
  );
}

/** Tuổi của một mốc thời gian so với ĐỒNG HỒ MÁY NÀY (mọi con số phải có thời điểm). */
export function ageOf(ms: number | null | undefined, nowMs: number, reason: string): Value {
  if (ms === null || ms === undefined || !Number.isFinite(ms) || ms <= 0) return missing(reason);
  return duration(Math.max(0, nowMs - ms), reason);
}

/* ─────────────────────────── chữ & trạng thái ─────────────────────────── */

/** Chuỗi thô từ API; rỗng/thiếu ⇒ `—` + lý do. */
export function str(v: string | null | undefined, reason: string, tone: Tone = 'none'): Value {
  if (v === null || v === undefined || v === '') return missing(reason);
  return value(v, tone);
}

/** Giới hạn độ dài hiển thị (kèm tooltip giữ nguyên chuỗi gốc). */
export function clipped(v: string, max = 18): Value {
  return value(v.length <= max ? v : `${v.slice(0, max)}…`, 'none', null, v);
}

/** Dạng CHUỖI rút gọn của địa chỉ/hash (không kèm lý do) — dùng khi chuỗi gốc nằm ở `title` của phần tử cha. */
export function shortAddrText(a: string): string {
  return a.length <= 12 ? a : `${a.slice(0, 6)}…${a.slice(-4)}`;
}

/** Địa chỉ (CÔNG KHAI, không phải bí mật): rút gọn để vừa ô, tooltip là chuỗi đầy đủ. */
export function shortAddr(a: string | null | undefined, reason: string): Value {
  if (a === null || a === undefined || a === '') return missing(reason);
  const short = a.length <= 12 ? a : `${a.slice(0, 6)}…${a.slice(-4)}`;
  return value(short, 'none', null, a);
}

/** `true/false/null` → CHỮ (bắt buộc có chữ, màu chỉ là phụ). */
export function word(
  v: boolean | null | undefined,
  yes: string,
  no: string,
  reason: string,
  toneYes: Tone = 'good',
  toneNo: Tone = 'bad'
): Value {
  if (v === null || v === undefined) return missing(reason);
  return value(v ? yes : no, v ? toneYes : toneNo);
}

/** So `v` với `cap`: kèm CHỮ nói còn trong trần hay đã vượt (dùng cho mọi cổng của §61/§49/§68). */
export function againstCap(v: number | null | undefined, cap: number | null | undefined, unit: string, reason: string): { readonly value: Value; readonly verdict: Value } {
  const shown = num(v, { digits: 2, suffix: ` ${unit}`, reason });
  if (v === null || v === undefined || cap === null || cap === undefined || !Number.isFinite(v) || !Number.isFinite(cap)) {
    return { value: shown, verdict: missing(`không so được với trần: ${reason}`) };
  }
  const ok = v <= cap;
  return {
    value: shown,
    verdict: value(ok ? 'TRONG TRẦN' : 'VƯỢT TRẦN', ok ? 'good' : 'bad', null, `${v} ${unit} vs trần ${cap} ${unit}`)
  };
}

/** Dấu của một chênh lệch (bps hoặc USD): giữ DẤU + kèm chữ chiều. */
export function signed(v: number | null | undefined, reason: string, suffix = ' bps', digits = 2): Value {
  if (v === null || v === undefined || !Number.isFinite(v)) return missing(reason);
  const sign = v > 0 ? '+' : v < 0 ? '' : '±';
  return value(`${sign}${v.toFixed(digits)}${suffix}`, v > 0 ? 'warn' : v < 0 ? 'good' : 'none', null, `giá trị thô: ${v}`);
}

/* ─────────────────────────── số nguyên lượng token (raw wei) ─────────────────────────── */

/**
 * Quy chuỗi RAW (đơn vị nhỏ nhất) về số người đọc được theo `decimals`.
 * Cắt bớt (KHÔNG làm tròn) tới `maxFrac` chữ số thập phân để không ai tưởng là số chính xác hơn thực tế.
 * Trả `null` khi không quy được (chuỗi không phải số nguyên thập phân, hoặc thiếu `decimals`).
 */
export function formatUnits(raw: string | null | undefined, decimals: number | null | undefined, maxFrac = 6): string | null {
  if (raw === null || raw === undefined || decimals === null || decimals === undefined) return null;
  const trimmed = raw.trim();
  if (!/^-?\d+$/.test(trimmed)) return null;
  const d = Math.max(0, Math.min(30, Math.trunc(decimals)));
  const negative = trimmed.startsWith('-');
  const digits = (negative ? trimmed.slice(1) : trimmed).replace(/^0+(?=\d)/, '');
  const padded = digits.padStart(d + 1, '0');
  const whole = padded.slice(0, padded.length - d) || '0';
  const fracAll = d === 0 ? '' : padded.slice(padded.length - d);
  const frac = fracAll.replace(/0+$/, '').slice(0, maxFrac);
  return `${negative ? '-' : ''}${whole}${frac.length > 0 ? `.${frac}` : ''}`;
}

/** Lượng token: ưu tiên số đã quy theo `decimals`, tooltip giữ chuỗi RAW (không che số liệu). */
export function amount(raw: string | null | undefined, decimals: number | null | undefined, reason: string): Value {
  if (raw === null || raw === undefined || raw === '') return missing(reason);
  const scaled = formatUnits(raw, decimals, 6);
  if (scaled === null) {
    return value(raw, 'none', null, `RAW (không quy được theo decimals=${decimals === null || decimals === undefined ? '?' : decimals}): ${raw}`);
  }
  return value(scaled, 'none', null, `RAW: ${raw} · decimals: ${decimals === null || decimals === undefined ? '?' : decimals}`);
}

/** Số nguyên thô (wei, liquidity(), gas units) — in NGUYÊN VĂN, không rút gọn để còn kiểm chứng được. */
export function rawInt(raw: string | null | undefined, reason: string): Value {
  if (raw === null || raw === undefined || raw === '') return missing(reason);
  return value(raw, 'none', null, raw);
}

/**
 * So hai chuỗi số nguyên thô (`a ≤ b`) KHÔNG dùng dấu phẩy động (wei vượt 2^53).
 * Trả `null` khi thiếu dữ liệu hoặc chuỗi không phải số nguyên ⇒ UI nói "chưa đủ số để so".
 */
export function lteRaw(a: string | null | undefined, b: string | null | undefined): boolean | null {
  if (a === null || a === undefined || b === null || b === undefined) return null;
  if (!/^\d+$/.test(a) || !/^\d+$/.test(b)) return null;
  return BigInt(a) <= BigInt(b);
}

/* ─────────────────────────── gộp lý do thiếu ─────────────────────────── */

/** Gộp nhiều danh sách `notes` (nhiều khối) thành một danh sách DUY NHẤT, bỏ trùng, giữ thứ tự. */
export function mergeNotes(groups: readonly (readonly string[] | null | undefined)[]): string[] {
  const out: string[] = [];
  const seen = new Set<string>();
  for (const g of groups) {
    if (g === null || g === undefined) continue;
    for (const n of g) {
      const t = n.trim();
      if (t === '' || seen.has(t)) continue;
      seen.add(t);
      out.push(t);
    }
  }
  return out;
}

/** Bảng mã alert → chuỗi `MÃ×n` (đọc nhanh, không cần hover). */
export function codesText(codes: Readonly<Record<string, number>> | null | undefined, reason: string): Value {
  if (codes === null || codes === undefined) return missing(reason);
  const entries = Object.entries(codes);
  if (entries.length === 0) return value('(không có mã nào)', 'none');
  return value(entries.map(([k, n]) => `${k}×${n}`).join(' · '));
}

/** Làm sạch chuỗi RPC host (bỏ scheme, userinfo, path, query, fragment để không bao giờ lộ API key). */
export function safeRpcHost(raw: string | null | undefined): string {
  if (raw === null || raw === undefined) return EM_DASH;
  let s = raw.trim();
  if (s === '') return EM_DASH;
  const schemeIdx = s.indexOf('://');
  if (schemeIdx !== -1) s = s.slice(schemeIdx + 3);
  const atIdx = s.lastIndexOf('@');
  if (atIdx !== -1) s = s.slice(atIdx + 1);
  const cut = s.search(/[/?#]/);
  if (cut !== -1) s = s.slice(0, cut);
  s = s.trim();
  return s === '' ? EM_DASH : s;
}
