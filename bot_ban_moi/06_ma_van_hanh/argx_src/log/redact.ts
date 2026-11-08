/**
 * Che bí mật khi ghi log (§118, §168, Part H).
 *
 * Nguyên tắc: MẶC ĐỊNH LÀ CHE. Chuỗi 0x + 64 hex bị coi là bí mật (khoá riêng) TRỪ KHI tên trường
 * nằm trong danh sách công khai (txHash, intentId, requestId...). Thà che nhầm còn hơn lộ khoá.
 *
 * P7-O bổ sung 2 lớp:
 *  (a) bí mật NHÚNG TRONG URL (không chỉ query-string): khoá nằm trong ĐƯỜNG DẪN (`/v2/<KEY>`),
 *      userinfo (`scheme://user:pass@host`) — TRỪ hash tx/địa chỉ công khai (0x…) và URL thường;
 *  (b) che MẠNH trường VĂN BẢN TỰ DO (`errorDetail`/`errorMessage`/`stack`) vì chúng có thể nhúng
 *      URL/mã RPC thô ⇒ phòng thủ theo chiều sâu nếu một mẫu nào lọt qua lớp (a).
 */

/** Tên trường chứa bí mật -> luôn che toàn bộ giá trị. */
const SECRET_KEY_RE =
  /(private|secret|mnemonic|seed|passphrase|password|api[_-]?key|authtoken|auth_token|bot[_-]?token|bearer|signature|permitdata|authorization|credential|priv[_-]?key)/i;

/** Tên trường CÔNG KHAI có thể chứa chuỗi 64 hex (tx hash, id...) -> không che. */
const PUBLIC_HASH_KEYS = new Set([
  'txhash', 'tx_hash', 'hash', 'blockhash', 'block_hash', 'parenthash',
  'requestid', 'request_id', 'intentid', 'intent_id', 'cycleid', 'cycle_id',
  'executionid', 'execution_id', 'id', 'quoterequestid'
]);

/**
 * Tên trường VĂN BẢN TỰ DO có thể NHÚNG bí mật (message/stack/mô tả lỗi) ⇒ che MẠNH hơn:
 * ngoài các mẫu nhận dạng, che luôn mọi "token" dài >= 32 ký tự (#M3b — phòng thủ theo chiều sâu).
 * CHỈ áp cho các trường này để KHÔNG che quá tay phần còn lại của log.
 */
const SENSITIVE_TEXT_KEY_RE = /^(errordetail|error_detail|errormessage|error_message|stack)$/i;

const PATTERNS: readonly (readonly [RegExp, string])[] = [
  [/0x[0-9a-fA-F]{130}/g, '[REDACTED:signature65]'],
  [/\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\b/g, '[REDACTED:jwt]'],
  [/\b\d{8,12}:[A-Za-z0-9_-]{30,}\b/g, '[REDACTED:telegramToken]'],
  [/\b(sk|rnd|pk)[-_][A-Za-z0-9]{16,}\b/g, '[REDACTED:apiKey]'],
  [/\bBearer\s+[A-Za-z0-9._-]{10,}/gi, 'Bearer [REDACTED]'],
  [/\b(?:[a-z]{3,8}\s+){11,23}[a-z]{3,8}\b/g, '[REDACTED:mnemonic]'],

  // ── (a) URL: bí mật NHÚNG (P7-O) ────────────────────────────────────────────
  /**
   * userinfo `scheme://user:pass@host`: bắt buộc có `@` TRƯỚC `/?#` nên KHÔNG ăn `//host/path`;
   * loại `?`/`#` khỏi lớp ký tự nên KHÔNG ăn query `?u=a@b`.
   */
  [/(\/\/)[^\s/?#@]{3,}@/g, '$1[REDACTED]@'],
  /** query: `?api_key=|?key=|?apikey=|?token=…` (mở rộng thêm key/secret/password/signature). */
  [/([?&](?:api[_-]?key|apikey|access[_-]?token|auth[_-]?token|token|key|secret|password|pwd|signature|sig)=)[^&\s#]+/gi, '$1[REDACTED]'],
  /** khoá ngay sau tiền tố phiên bản: `/v2/<KEY>`, `/v3/<KEY>` (Alchemy/Infura…) — dài >= 16, TRỪ 0x…. */
  [/(\/(?:v[0-9]+)\/)(?!0x[0-9a-fA-F])([A-Za-z0-9_\-]{16,})(?![A-Za-z0-9_\-])/gi, '$1[REDACTED:key]'],
  /** path segment là khoá base64 (CÓ chữ HOA lẫn thường) dài >= 32 — slug chữ thường KHÔNG khớp. */
  [/(\/)(?!0x[0-9a-fA-F])(?=[A-Za-z0-9_\-]*[A-Z])(?=[A-Za-z0-9_\-]*[a-z])[A-Za-z0-9_\-]{32,}(?![A-Za-z0-9_\-])/g, '$1[REDACTED:key]'],
  /** path segment HEX dài (Infura v3 = 32 hex…) — TRỪ 40 hex (địa chỉ) & 64 hex (hash tx) là CÔNG KHAI. */
  [/(\/)(?!0x)(?:[0-9a-fA-F]{32,39}|[0-9a-fA-F]{41,63}|[0-9a-fA-F]{65,})(?![0-9a-fA-F])/g, '$1[REDACTED:key]']
];

export const REDACTED = '[REDACTED]';

function isSecretKey(key: string): boolean {
  return SECRET_KEY_RE.test(key);
}

function looksLike64Hex(v: string): boolean {
  return /^0x[0-9a-fA-F]{64}$/.test(v);
}

/** Che trong chuỗi (dùng cho message, URL, stack...). */
export function redactString(input: string): string {
  let out = input;
  for (const [re, rep] of PATTERNS) out = out.replace(re, rep);
  return out;
}

/** "Token"/khoá dài trong VĂN BẢN TỰ DO (mã base64/hex liền một mạch >= 32 ký tự). */
const LONG_TOKEN_RE = /[A-Za-z0-9_+/=-]{32,}/g;

/**
 * Che MẠNH cho VĂN BẢN TỰ DO: các mẫu nhận dạng + mọi token dài >= 32 ký tự.
 * Dùng cho `errorDetail`/`errorMessage`/`stack` (#M3b — phòng thủ theo chiều sâu).
 */
export function redactFreeText(input: string): string {
  return redactString(input).replace(LONG_TOKEN_RE, '[REDACTED:token]');
}

/**
 * Che sâu một giá trị bất kỳ. `keyHint` là tên trường chứa giá trị (nếu có).
 */
export function redactValue(value: unknown, keyHint = '', depth = 0): unknown {
  if (depth > 8) return '[DEPTH_LIMIT]';

  if (isSecretKey(keyHint)) return REDACTED;

  if (typeof value === 'string') {
    const hint = keyHint.toLowerCase();
    if (looksLike64Hex(value) && !PUBLIC_HASH_KEYS.has(hint)) return REDACTED;
    if (SENSITIVE_TEXT_KEY_RE.test(keyHint)) return redactFreeText(value);
    return redactString(value);
  }
  if (typeof value === 'number' || typeof value === 'boolean' || value === null || value === undefined) return value;
  if (typeof value === 'bigint') return value.toString();
  if (Array.isArray(value)) return value.map((v) => redactValue(v, keyHint, depth + 1));
  if (value instanceof Error) {
    return { name: value.name, message: redactFreeText(value.message), stack: redactFreeText(value.stack ?? '') };
  }
  if (typeof value === 'object') {
    const out: Record<string, unknown> = {};
    for (const [k, v] of Object.entries(value as Record<string, unknown>)) {
      out[k] = redactValue(v, k, depth + 1);
    }
    return out;
  }
  return '[UNSERIALIZABLE]';
}

/** Kiểm tra một đối tượng sau khi che có còn sót bí mật đã biết không (dùng trong test). */
export function containsSecret(serialized: string, secrets: readonly string[]): boolean {
  return secrets.some((s) => s.length >= 8 && serialized.includes(s));
}
