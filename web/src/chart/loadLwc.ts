/**
 * P9-4 §4 — Nạp thư viện Lightweight Charts TỪ `/vendor` (nhúng sẵn trong repo, KHÔNG CDN).
 *
 * Một promise dùng chung: nhiều lần gọi chỉ chèn MỘT thẻ `<script>`; lỗi mạng/file thiếu ⇒ reject kèm lý do
 * để UI in ra bằng CHỮ (không im lặng, không để biểu đồ trắng).
 */

import { LWC_SCRIPT_PATH } from './tv';
import type { LwcNamespace } from '../lightweight-charts';

export const LWC_LOAD_FAILED = 'LWC_LOAD_FAILED';

let pending: Promise<LwcNamespace> | null = null;

/** Nạp script một lần (idempotent). Ném `Error` với `name = LWC_LOAD_FAILED` khi không nạp được. */
export function loadLightweightCharts(): Promise<LwcNamespace> {
  if (pending !== null) return pending;
  pending = new Promise<LwcNamespace>((resolve, reject) => {
    if (typeof window.LightweightCharts !== 'undefined') {
      resolve(window.LightweightCharts);
      return;
    }
    const script = document.createElement('script');
    script.src = LWC_SCRIPT_PATH;
    script.async = true;
    script.onload = () => {
      const lib = window.LightweightCharts;
      if (lib === undefined) {
        const err = new Error(`tệp ${LWC_SCRIPT_PATH} đã nạp nhưng KHÔNG gán window.LightweightCharts`);
        err.name = LWC_LOAD_FAILED;
        reject(err);
        return;
      }
      resolve(lib);
    };
    script.onerror = () => {
      const err = new Error(`không nạp được ${LWC_SCRIPT_PATH} (file thiếu hoặc bị chặn)`);
      err.name = LWC_LOAD_FAILED;
      reject(err);
    };
    document.head.appendChild(script);
  });
  return pending;
}
