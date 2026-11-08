# NOTES — P9-RESTYLE-MOCK: dashboard làm lại giao diện theo MẪU MỚI của chủ dự án (01/11/2026)

Task: t_991621e6 · worker: `code` · nguồn sự thật: `build/p9/mock_moi/tongquan.html` + `chi_tiet_swap.html`
+ `build/p9/BRIEF_RESTYLE_MOCK.md`. Lượt UI ⇒ KHÔNG mở vòng review riêng (luật 7.1 `build/p7/BRIEF_TEMPLATE.md`);
chất lượng chốt bằng checklist §6 đo được + ảnh chụp (`_restyle_evidence/`).

## 1. Việc đã làm (file:dòng)

| File | Thay đổi |
|---|---|
| `dashboard/src/styles.css` | VIẾT LẠI (664 dòng): 18 `@font-face` IBM Plex (Sans 400/500/600/700 · Mono 400/600 × latin/latin-ext/vietnamese, đường dẫn `/fonts/plex/*.woff2`) + GIỮ 13 `@font-face` Fira (đường lui); token 3 lớp **đổi GIÁ TRỊ giữ TÊN** — primitive mới `--color-mock-*` (nền `#F3F5F7`, thẻ `#FFF` viền `#DDE2E8`, pill `#EEF1F4/#2A323C`, ok `#DCFCE7/#166534`, warn `#FEF3C7/#92400E`, bad `#FEE2E2/#991B1B`, alert `#F5B5B5/#7F1D1D`, ring `#14181F`); **radius token** `--radius-card:10px / --radius-control:8px / --radius-pill:999px` (bỏ luật `border-radius:0` toàn cục); `.card/.lbl/.pill/.badge(pill)/.btn(.primary,.btn-sm)/.grid3(260|1fr|340)/.kpis/.decision(56px mono, -.02em, lý do 16px/1.55/62ch)/.metric(22px)/.empty(nét đứt)/.alert-card(đỏ)`; bảng kiểu mẫu (th 12px `#5B6470` viền dưới 2px `#DDE2E8`, td 1px `#E6EAEE`, `td.n` phải + mono); GIỮ `.v` (k/v giá trị, `tabular-nums`, ▲/▼/●, `.flash` terracotta-700), `.row/.chips/.sources/.dash` 11 khối `id`, `.trades` đậm độ (ROW_H=24 khớp virtualization), `.tap`≥44px, focus-visible 2px, `prefers-reduced-motion`, `.tv-container` chống xếp chồng |
| `dashboard/tailwind.config.js` | `borderRadius` 0 → token (`sm/DEFAULT/md=control 8px`, `lg/xl=card 10px`, `full=pill 999px`); shadow vẫn `none` |
| `dashboard/src/components/ui.tsx` | thêm `Pill` (tone ok/warn/bad) · `Btn` thêm `kind:'primary'` + `small` (nút phụ 30px + `.tap` lớp phủ ≥44px) |
| `dashboard/src/Header.tsx` | header = 1 `.card` 2 hàng theo mẫu: ARG-X mono 18px + `Dashboard P9-4` + pill `/health` (▲/▼) · `Loopback 127.0.0.1` · `Uptime … giờ` + ghi chú poll; hàng 2: nhãn token + ô password (viền `#9AA4B0`, 44px) + `Áp dụng token` (nút tối) + `Xoá token` (2 bước + Esc, chữ bad) + pill trạng thái token + 401 hiện cạnh ô |
| `dashboard/src/components/StatusPanel.tsx` | cột trái = nhãn `Trạng thái` + 5 thẻ nhỏ MODE · GAS · RISK · EQUITY (sổ ảo) · TIER (`-` + lý do ở `.s`); dải badge + các hàng phụ chuyển xuống `#status` (không mất chỉ báo) |
| `dashboard/src/components/DecisionCard.tsx` | thẻ quyết định padding 24: lbl + pill headline + pill mô phỏng + Đọc lại → **56px mono** → lý do 16px/1.55/62ch → **hàng pill = 8 cổng** (MODE/GAS/TX CHỜ/ALERT/FEED/QUOTE/POOL/KẾ HOẠCH) màu theo trạng thái, lý do API in dòng `.gate-note` (kèm nguồn) → `.s` nguồn/đọc lúc/tuổi/N cổng chặn → `.kpis` 6 thẻ (Notional · Giá impact · Phí pool · Gas USD · Tổng chi phí · PnL ròng dự kiến) |
| `dashboard/src/components/TradesTable.tsx` | cột phải = 3 thẻ: **Giao dịch** (lọc Hôm nay/7 ngày/Tất cả — nút chọn nền tối + Đọc lại; ô rỗng **nét đứt** "Không có dòng nào trong khoảng đang lọc" khi có dữ liệu rỗng, "Chưa có bản đọc" khi chưa đọc) · **Tổng PnL (trong cửa sổ)** (`v-lg` + nguồn `.s`) · **thẻ cảnh báo đỏ** khi ledger không đọc được/thiếu token; bảng + ảo hoá GIỮ NGUYÊN |
| `dashboard/src/App.tsx` | khung `.app` max-width 1440 (padding 16/24/32) + `.grid3` 260\|1fr\|340 (cột giữa: Decision + KPI + thẻ **Biểu đồ nến** 280px + link `#chart`) + footer luật cứng + Chi tiết đầy đủ (11 khối `id`, mỗi khối = `.card`) |
| `dashboard/src/chart/InternalChart.tsx` | `CHART_HEIGHT` 190→280 (đồng bộ `.lwc` 280px — brief "cao 280px") |
| `build/p9/notes_restyle_mock.md` | notes này |

## 2. Checklist §6 — số ĐO THẬT

| # | Mục | Kết quả đo |
|---|---|---|
| 1 | `npm run build` | **XANH** — `tsc --noEmit && vite build`, ✓ built in 12.74s (chạy 2 lần: lần 2 sau khi đổi CSS, 10.00s) |
| 2 | `npm run lint` | **0 error / 2 warning** (`react-refresh/only-export-components` ở `ui.tsx:21` — hook `useFlash` xuất từ trước — và `LedgerSection.tsx:24` — file KHÔNG thuộc lượt này) |
| 3 | Nền/khung đúng mẫu | đo qua CDP: `body background = rgb(243,245,247)` = `#F3F5F7` ✓ · pill `border-radius: 999px` ✓ · nhãn `.lbl` 12px/600/uppercase `#5B6470` ✓ (CSS build) |
| 4 | Chữ quyết định | `font-size: 56px`, `letter-spacing: -1.12px` (=-.02em), `font-family: "IBM Plex Mono"` ✓ (đo `getComputedStyle`) |
| 5 | Số mono căn phải | CSS build: `tabular-nums` ×9 · `text-align:right` ×2 (`.v`, `td.n/th.n`) ✓ |
| 6 | Font | `getComputedStyle(document.body).fontFamily` = `"IBM Plex Sans", "Fira Sans", …` ✓; `fetch /fonts/plex/ibm-plex-sans-400-latin.woff2` → **200**, `ibm-plex-mono-600-latin.woff2` → **200**; `document.fonts.check` Sans+Mono = true ✓ |
| 7 | 0 CDN | grep `https?://` trong `dist/assets/*`: chỉ `tradingview.com` + `s3.tradingview.com` (widget đã duyệt) + `w3.org`(namespace SVG — chuỗi tĩnh) + `react.dev/errors` (chuỗi lỗi của React) — 2 nhóm sau **có sẵn trong bản release đã duyệt trước đó** (`dist-release-clean/dashboard/assets/index-DEA4V8FA.js` grep cùng kết quả) ⇒ 0 tài nguyên ngoài mới |
| 8 | Lưới 3 cột 1440×900 | `getComputedStyle(.grid3).gridTemplateColumns = "260px 745px 340px"` (đúng 260 \| 1fr \| 340, viewport 1440) |
| 9 | Không cuộn ngang | `scrollWidth <= innerWidth` tại **375 (375≤375) · 768 (753≤768) · 1024 (1009≤1024) · 1440 (1425≤1440)** ✓ |
| 10 | Trạng thái rỗng | không token/API: mọi số `—` kèm lý do (`"chưa đọc được MODE từ /api/status"`, `"chưa có kế hoạch lệnh (/api/market → swap)"`…), ô rỗng nét đứt hiện đúng chữ mẫu, thẻ cảnh báo đỏ hiện ✓ (ảnh 1440) |

Ảnh: `build/p9/_restyle_evidence/restyle_1440_top.png` (khung nhìn 1440×900: header card + lưới 3 cột + KPI + ô rỗng nét đứt + thẻ đỏ) ·
`restyle_375_top.png` (375: 1 cột, không tràn ngang). Chạy `npx vite preview --port 4173` + CDP.

## 3. Tương phản (đo bằng `python build/p9/_dash_contrast_check.py` — output thật)

- **20/20 cặp CHỮ ĐẠT AA (≥4.5:1)**: text `#14181F` trên bg/card/primary/secondary = 16.28/17.79/16.75/15.70 ·
  muted `#5B6470` = 5.49/6.00/5.64/5.29 · buy `#166534` = 7.13/6.52/6.71 · sell `#991B1B` = 8.31/7.60/7.82 ·
  wait `#92400E` = 7.09/6.49/6.67 · flash `#A8452A` = 5.92/5.41/5.57.
- **Cặp mới của mẫu (tự tính WCAG, script không cover)**: pill thường `#2A323C`/`#EEF1F4` = **11.43:1** ·
  pill ok `#166534`/`#DCFCE7` = **6.49:1** · pill warn `#92400E`/`#FEF3C7` = **6.37:1** · pill bad + nhãn thẻ đỏ
  `#991B1B`/`#FEE2E2` = **6.80:1** · chữ thẻ đỏ `#7F1D1D`/`#FEE2E2` = **8.20:1** · nút chính trắng/`#14181F` = **17.79:1** ·
  nút Xoá token `#991B1B`/trắng = **8.31:1** — TẤT CẢ ĐẠT.
- **2 cặp ĐỎ có chủ ý (lệch mẫu, KHÔNG phải chữ)**: `--panel-edge #DDE2E8` trên thẻ/trang = **1.30:1 / 1.19:1** —
  đây là **GIÁ TRỊ MẪU bắt buộc** (brief §3: `--panel-edge (viền thẻ) = #DDE2E8`; mock `.card{border:1px solid #DDE2E8}`).
  Script được hiệu chuẩn cho luật cũ shell9 (viền khung ≥3:1 #86847D) nên báo đỏ. Mẫu mới THẮNG (brief §4).
  Thẻ vẫn nhận diện được bằng nền trắng + bo 10px + bố cục; mọi cặp CHỮ/VIỀN tương tác (nút, ô nhập `#9AA4B0`
  2.53:1 trên trắng — viền ô nhập của mẫu, ô nhập có nền trắng + viền đậm hơn khi focus 2px `#14181F`) đều ≥3:1 trừ viền trang trí của mẫu.
- Chart tối giữ nguyên bảng `--chart-*` đã duyệt: text 13.77 · muted 7.41 · up 6.00 · down 4.87 (đều ≥4.5 trên `#262624`).

## 4. Bất biến — bằng chứng grep (chạy trên `src/` + `dist/assets/`)

- **0 CDN**: mục 2 dòng trên — chỉ tradingview là host ngoài được TẢI; không font/thư viện ngoài mới.
- **Token**: `localStorage/sessionStorage/document.cookie` trong `src/` = 2 hit, cả hai là **chữ trong chú thích/
  title "KHÔNG localStorage"** (`api.ts:6`, `Header.tsx:6,122`) — token vẫn chỉ nằm trong state + header `Authorization`;
  nút Xoá token giữ xác nhận 2 bước + Esc.
- **Chỉ ĐỌC**: `INSERT INTO / DELETE FROM / UPDATE … SET` trong `src/` = **0**.
- **11 khối `id`**: `#status #latency #pool #prices #volume #liquidity #chart #swap #ledger #alerts #notes` —
  đủ cả (Section id=), deep link vẫn chạy; mọi nhãn §166 giữ nguyên trong các Section (không sửa file section nào
  ngoài CSS class kế thừa); ký hiệu ▲/▼/● + `tabular-nums` + số căn phải giữ nguyên (CSS build đếm ở bảng trên).
- **Khả dụng**: `:focus-visible` 2px `#14181F` (không `outline:none`); vùng bấm ≥44px (nút 44px; `.btn-sm` 30px +
  lớp phủ `.tap` ±7px = ≥44px); `prefers-reduced-motion` tắt mọi animation/transition; 0 emoji làm icon; không cuộn
  ngang 375/768/1024/1440 (mục 9); `index.html` `color-scheme: light` giữ nguyên.

## 5. Lệch mẫu CÓ CHỦ Ý / không chắc (bắt buộc nêu)

1. **KHÔNG bỏ khối/chỉ báo nào.** Các chỉ báo của panel cũ (LOCAL, tuổi quote/feed, giá ETH, broadcasts, egress,
   đĩa, notes nguồn) chuyển khỏi panel 1 nhưng vẫn đầy đủ ở khối `#status` (`StatusSection.tsx` không bị sửa).
   Cổ quyết định (8 gate) chuyển thành **hàng pill** trong thẻ quyết định + dòng lý do `.gate-note` — vẫn hiện
   luôn bằng chữ, không giấu trong hover.
2. **Viền thẻ `#DDE2E8` 1.19–1.30:1** — giá trị mẫu, vi phạm ngưỡng 3:1 của script cũ (giải thích ở §3). Đổi lại
   nếu chủ dự án muốn: 1 dòng token `--panel-edge`.
3. **Nút "Đọc lại" nhỏ (30px + lớp phủ ≥44px)** cạnh nhãn Trạng thái/Quyết định/Giao dịch — KHÔNG có trong mock
   (mock không vẽ nút đọc lại); giữ để không mất chức năng. Bộ lọc Hôm nay/7 ngày/Tất cả giữ cả nút "Đọc lại" thứ 4.
4. **Nút Xoá token** = trắng (đúng mẫu `.btn2`) nhưng **chữ + viền đỏ `#991B1B`** để không nhầm nút thường (mẫu
   thuần trắng); khi confirming thì nút vẫn danger — 2 bước + Esc giữ nguyên.
5. **Bảng giao dịch (`.trades`) giữ đậm độ cũ** (padding 2/4px, font 12px mono, ROW_H=24) — bảng kiểu mẫu
   (padding 10/8, 14px) áp cho các bảng chi tiết. Lý do: bảng 8 cột nằm trong cột 340px + phép ảo hoá khớp
   ROW_H; đổi padding phải đổi `ROW_H` cùng lúc (đã ghi chú trong cả 2 file).
6. **Khối biểu đồ vẫn tối `#262624`** giữa trang sáng — mẫu không vẽ biểu đồ; giữ bảng màu chart đã duyệt ở
   P9-shell9 (nếu chủ dự án muốn chart sáng sẽ là lượt khác).
7. **footer + "Chi tiết đầy đủ"**: footer là 1 dòng `.s` đúng luật; khối chi tiết bọc `.card` **theo từng khối**
   (mỗi `section` = thẻ) thay vì 1 thẻ lớn bao ngoài — đọc lại §1.2.4 chọn cách này cho khớp style mẫu và tránh
   viền lồng viền; mọi `id` + bảng kiểu mẫu đúng yêu cầu.
8. `mock_moi/*.html` dùng Google Fonts link — CHỈ để xem mẫu; dashboard build **không** thêm `@import`/link nào
   (đã grep chứng minh ở §2 mục 7).

## 6. Dọn dẹp

- Không sửa file ngoài vùng cho phép (grep `git status` không khả dụng vì dự án KHÔNG phải git repo — đã đối
  chiếu bằng danh sách file ở §1; `argx/ engine/ api/ shell/ dist-release*/ .env mock_moi brief` không bị đụng).
- Script tạm (`_restyle_contrast_extra.py`, `_restyle_invariants.py`, CSS/TSX phần ghép) nằm trong scratch của
  Hermes, ngoài repo, tự dọn theo lịch scratch.
- Chưa tự đóng gói `dist-release*` — chờ orchestrator tự xác minh rồi chạy `package.sh`.

## 7. VÁ bố cục (task `t_52cddfde`) — chân bảng `#ledger` vỡ cột ở 1440

Lỗi gốc: câu LÝ DO dài ở chân bảng `#ledger` bị nhét vào ô lưới hẹp ⇒ tràn/chồng nhãn, cột lệch.
Sửa GỐC bằng luật cho cả lớp dải "nhãn + giá trị + lý do" (`dashboard/src/styles.css`):

- `styles.css:464` — `.row > .why { grid-column: 1 / -1; }`: lý do là item lưới RIÊNG, chiếm trọn
  bề ngang, nằm DƯỚI giá trị — hết bị bóp vào cột giá trị hẹp.
- `styles.css:486–497` — dải `.chips` / `.sources` / `.footer-totals`: lưới
  `repeat(auto-fill, minmax(min(100%, 320px), 1fr))` — cột không bao giờ hẹp hơn 320px
  (ô giá trị ≥ ~161px, đủ ~20 ký tự mono 12px/1 dòng); `auto-fill` tự co 4→3→2→1 cột theo bề rộng,
  thay mọi media-query cũ của các dải này.
- `styles.css:499–507` — ô có lý do/giá trị dài (`.row-spread`, do `Row` gắn) chiếm TRỌN hàng trong
  lưới (`1 / -1`: nhãn trái + giá trị phải cùng dòng, lý do xuống dòng RIÊNG); ngoài lưới (thẻ hẹp
  span-3: #latency #pool #prices #volume #liquidity #alerts…) xếp NHÃN TRÊN GIỊ (1 cột) — vá lớp
  lỗi cùng loại ở các thẻ span-3.
- `styles.css:508–509` — `.sources > .row` luôn chiếm trọn hàng (giá trị là câu mô tả dài).

Giữ nguyên: mọi `id` khối + nhãn §166 + ▲/▼/● + `tabular-nums` + quy tắc "thiếu số ⇒ `—` + lý do";
không đổi giao diện 3 cột / header / pill.

Đã rà CÙNG LỚP LỖI ở 1440×900 · 1366×768 · 1024×768 (quét full page):
`_restyle_evidence/sweep_1440_full.png` · `sweep_1366_full.png` · `sweep_1024_full.png` ·
`sweep2_1440_full.png` (chụp lại sau build cuối) — không còn chỗ chữ tràn/chồng/lệch cột.

Ảnh trước/sau (API thật, token mắt): trước `new_1440_d_swap.png` (y≈620–760: vỡ cột) →
sau `fix_1440_ledger.png` (chân bảng sổ lệnh: TỔNG PnL + nguồn PnL mỗi giá trị 1 dòng căn phải,
lý do dòng riêng) · `fix_1440_swap.png` (khối chi tiết swap: "nhãn tối thiểu ≤ ước nhận: —" 1 dòng)
· `fix_1366_top.png` (1366: lưới 3 cột + pill nguyên vẹn).

Gate (MẮT tự chạy, 16:14): `cd dashboard && npm run build` — tsc --noEmit sạch, vite
`✓ built in 21.76s` (CSS 34.24 kB); `npm run lint` — 0 errors, 2 warnings
`react-refresh/only-export-components` (cảnh báo DX dev-only, có từ trước, không phải lỗi bố cục).
Worker `code` treo sau 15:43 (heartbeat dừng, messages đứng) — MẮT nghiệm thu + chép ảnh +
hoàn tất task thay.
