# BÁO CÁO ĐIỀU TRA & THIẾT KẾ KIẾN TRÚC GIAO DIỆN REACT DASHBOARD THƯƠNG MẠI (R2)

**Explorer**: Explorer 2 (Dashboard Commercial UI Explorer)  
**Thời điểm điều tra**: 2026-11-08  
**Thư mục làm việc**: `C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_dashboard_1\`  
**Phạm vi rà soát**: Mã nguồn React Dashboard tại `bot_ban_moi/07_dashboard/` (`src/App.tsx`, `src/Header.tsx`, `src/styles.css`, `src/views/`, `src/components/`, `src/sections/`, `src/chart/`, `package.json`, `vite.config.ts`, `tailwind.config.js`, `mau_thiet_ke/`, backend routes tại `06_ma_van_hanh/api/`).

---

## 1. Observation (Quan sát trực tiếp)

### 1.1 Hiện trạng ngăn xếp công nghệ (Technology Stack)
- **Vite 7.1.0 + React 19.2.0 + TypeScript 5.9.0 + Tailwind CSS 3.4.19**:
  - `package.json` định nghĩa các phụ thuộc tiện ích: `class-variance-authority` (^0.7.1), `clsx` (^2.1.1), `tailwind-merge` (^2.6.1). Không có thư viện icon bên ngoài (không dùng Lucide/Heroicons), hoàn toàn tự đóng gói.
  - `vite.config.ts` (dòng 13–38):
    - Khởi tạo proxy cục bộ `http://127.0.0.1:8787` (hoặc cổng cấu hình qua `ATH_API_PORT` / `ARGX_API_PORT`).
    - Base URL `base: './'` cho phép phục vụ bundle tĩnh từ gốc thư mục bất kỳ.
    - Cổng dev 5173 và preview 4173 đều bắt buộc ràng buộc chặt `127.0.0.1` (không phơi ra LAN).
  - Biểu đồ nến hai tầng (`TradingViewWrapper.tsx` & `InternalChart.tsx`):
    - Tầng 1: Widget nhúng TradingView (`s3.tradingview.com/external-embedding/embed-widget-advanced-chart.js`) chỉ phục vụ mục đích quan sát. Có cơ chế watchdog 6.000 ms (`TV_WATCHDOG_MS`).
    - Tầng 2: Dự phòng offline 100% bằng TradingView Lightweight Charts nạp cục bộ từ `public/vendor/lightweight-charts.standalone.production.js` qua `loadLightweightCharts()`. Không phụ thuộc CDN ngoài.

### 1.2 Đánh giá hiện trạng giao diện & Điểm nghẽn thẩm mỹ (UI/UX Deficiencies)

#### A. Xung đột bảng màu trầm trọng (Theme Incoherence: Light vs Dark)
- Trong `tailwind.config.js` (dòng 15–16) có ghi chú:
  ```js
  // Dashboard chỉ có MỘT chế độ: tối (trading bot không có light mode) — không dùng tiền tố `dark:`.
  ```
- Tuy nhiên, trong `src/styles.css` (dòng 68–86 và 212), giao diện lại bị ép về bảng màu văn phòng sáng xám bợt:
  ```css
  --color-mock-bg: #F3F5F7;           /* nền trang sáng nhợt */
  --color-mock-card: #FFFFFF;         /* thẻ trắng phẳng */
  --color-mock-edge: #DDE2E8;         /* viền xám nhạt */
  --color-mock-text: #14181F;         /* chữ đen đậm */
  color-scheme: light;
  ```
- Đồng thời, khối biểu đồ (`src/styles.css` dòng 163–168 và `src/chart/InternalChart.tsx` dòng 30–42) lại bị ép màu nền tối đen:
  ```css
  --chart-bg: #262624;
  --chart-text: #F5F4EF;
  --chart-line: #3A3733;
  ```
- **Hậu quả trực quan**: Khối biểu đồ màu đen bị "nhét thô bạo" vào giữa trang web toàn màu trắng xám, tạo cảm giác chắp vá, lạc quẻ, hoàn toàn mất tính thẩm mỹ cao cấp của một trạm giao dịch tiền mã hóa chuyên nghiệp.

#### B. Ràng buộc cứng "Không đổ bóng, không bo góc" gây lỗi thời (Brutalist Constraint Legacy)
- Trong `tailwind.config.js` (dòng 8–10, 83–92):
  ```js
  boxShadow: { none: 'none', sm: 'none', DEFAULT: 'none', md: 'none', lg: 'none', xl: 'none' },
  backgroundImage: { none: 'none' }
  ```
- Các thẻ card phẳng lì, viền đơn điệu `#DDE2E8`, không có hiệu ứng độ sâu (depth/elevation), không có acrylic/glassmorphism blur, khiến giao diện trông giống form nhập liệu web thời kỳ 2005 hơn là một algorithmic trading terminal thương mại trị giá cao.

#### C. Khiếm khuyết nghiêm trọng về hiển thị Đa mạng (Arbitrum & Solana Multi-Chain Gap)
- Trên toàn bộ giao diện hiện tại (`Header.tsx`, `App.tsx`, `StatusPanel.tsx`), **hoàn toàn không có badge hay indicator hiển thị mạng đang kết nối** (Arbitrum hay Solana).
- Trong `src/views/SwapDetailView.tsx` (dòng 216–218):
  ```tsx
  <tr>
    <td>Phí L1 (Arbitrum, USD)</td>
    <td className="n">{s.l1FeeUsd !== null ? `$${s.l1FeeUsd.toFixed(8)}` : '—'}</td>
    <td className="src">ArbGasInfo precompile (chỉ ĐỌC)</td>
  </tr>
  ```
  => Bị fix cứng nhãn "Arbitrum" và cơ chế "ArbGasInfo"! Khi bot chạy trên Solana (theo yêu cầu R4), bảng hiển thị này hoàn toàn sai lệch về ngữ cảnh và thuật ngữ.
- Trong `src/explorer.ts` (dòng 28–30):
  ```typescript
  const marker = '/tx/';
  if (!explorer.endsWith(marker)) return null;
  return `${explorer.slice(0, explorer.length - marker.length)}/address/${address}`;
  ```
  => Giả định cứng cấu trúc URL là `/address/` (chuẩn EVM). Trên Solana (Solscan.io), đường dẫn tài khoản ví/token là `/account/<pubkey>`, không phải `/address/`. Điều này sẽ dẫn đến vỡ link explorer khi người dùng bấm vào địa chỉ Solana.
- Thiếu các trường số liệu đặc thù của Solana: Không có vị trí hiển thị Priority Fee (Micro-Lamports), Compute Units (CU) tiêu thụ, mức dự trữ SOL.

#### D. Bố cục, Kiểu chữ & Cấp bậc trực quan (Typography & Visual Hierarchy)
- **Thẻ Quyết định (`DecisionCard.tsx`)**: Chữ `ENTRY` / `EXIT` / `NO_TRADE` đặt kích thước 56px mono phẳng (`styles.css` dòng 390–398). Thiếu khung viền phát sáng (neon dynamic aura), thiếu biểu tượng trực quan (icon), chỉ có một dòng chữ to đơn điệu.
- **Trạng thái Real-time (`StatusBadge.tsx`, `ui.tsx`)**:
  - Chỉ có nhấp nháy 180 ms (`.flash` terracotta `#A8452A`), tạo cảm giác giật cục thay vì chuyển động tinh tế.
  - Chấm trạng thái là hình tròn tĩnh 6px (`.badge-dot`), thiếu nhịp thở radar (pulse animation) để báo hiệu bot đang sống và dữ liệu đang liên tục cập nhật theo thời gian thực.
- **Thanh Header & Token xác thực (`Header.tsx`)**:
  - Dòng 140–205: Trường nhập token dạng password chiếm toàn bộ chiều ngang thanh công cụ với nhãn văn bản dài ngoằng, 3 nút bấm to bản ("Áp dụng token", "Xoá token", "🛑 KILL SWITCH") làm giao diện bị rối mắt và phân tán sự chú ý khỏi các chỉ số thị trường.
- **Các Tab điều hướng (`Header.tsx` dòng 206–235)**:
  - Nút chuyển tab ("Tổng quan", "Chi tiết swap", "Kỹ thuật / Telemetry 10 mục") là các button HTML thường, không có hiệu ứng active glow, không có chỉ báo badge trạng thái.

#### E. Thiếu hụt tệp Font cục bộ (Asset Missing Warning)
- Trong `src/styles.css` (dòng 31–62) khai báo 18 font `@font-face` trỏ vào `/fonts/plex/*.woff2` và `/fonts/Fira*.woff2`.
- Khi chạy lệnh build, Vite xuất cảnh báo: `30 font files referenced in /fonts/plex/... didn't resolve at build time, it will remain unchanged to be resolved at runtime`.
- Thực tế trong thư mục `public/` chỉ có `public/vendor/`, không có thư mục `public/fonts/`. Trình duyệt đang phải rơi về các font dự phòng hệ thống (`system-ui`, `ui-monospace`).

### 1.3 Kết quả kiểm tra biên dịch độc lập (Verification Tool Commands)
- Lệnh: `npm --prefix "bot_ban_moi/07_dashboard" run typecheck`
  - Kết quả: `tsc --noEmit` hoàn thành với **Exit code 0** (không có lỗi TypeScript).
- Lệnh: `npm --prefix "bot_ban_moi/07_dashboard" run build`
  - Kết quả: `vite build` hoàn thành trong **24.64s** với **Exit code 0**, sinh ra gói tĩnh tại `bot_ban_moi/07_dashboard/dist/`:
    - `dist/index.html`: 1.06 kB (gzip: 0.69 kB)
    - `dist/assets/index-B6L71c8u.css`: 28.99 kB (gzip: 4.84 kB)
    - `dist/assets/index-BP3ogxuL.js`: 354.09 kB (gzip: 108.21 kB)

---

## 2. Logic Chain (Chuỗi suy luận & Phương án thiết kế kiến trúc)

Từ các quan sát thực nghiệm trên, ta xác lập chuỗi suy luận logic để kiến thiết giải pháp tái thiết kế toàn diện Web Dashboard đạt chuẩn thương mại:

```
[Quan sát 1.2.A & 1.2.B: Bảng màu sáng xám bợt mâu thuẫn với biểu đồ tối, cấm bóng đổ làm giao diện thô ráp]
    └──> [Suy luận 1]: Cần chuyển đổi toàn diện sang chuẩn thiết kế "Dark Glassmorphism Pro Terminal"
         (tương tự phong cách Bloomberg Terminal Pro / Hyperliquid / dYdX v4):
         - Nền tối sâu Obsidian (#0B0E14) chống mỏi mắt cho trader chuyên nghiệp.
         - Thẻ nổi Elevated Glass (#121722) kết hợp backdrop-filter blur(12px) và viền phản quang mỏng (rgba(255,255,255,0.08)).
         - Giữ vững 100% token ánh xạ CSS (không phá vỡ class utility hiện tại).

[Quan sát 1.2.C: Không hiển thị mạng đang kết nối; nhãn Arbitrum cố định; explorer URL sai chuẩn Solana]
    └──> [Suy luận 2]: Cần xây dựng Component `NetworkBadge` linh hoạt và trừu tượng hóa tầng mạng:
         - Đọc trường chain/network từ API `/api/status` và `/api/market` (hoặc suy từ token WETH vs SOL, explorer URL).
         - Hiển thị badge động: 
           • Khi chạy Arbitrum: Icon Arbitrum xanh dương + "Arbitrum One (L2)" + Gas (Gwei) + L1 Calldata overhead.
           • Khi chạy Solana: Icon Solana tím gradient + "Solana Mainnet" + Priority Fee (micro-lamports) + Compute Units.
         - Tinh chỉnh `explorer.ts` để phân nhánh thông minh: EVM -> `/address/`, Solana -> `/account/` (hoặc `/address/` tùy domain solscan.io hay explorer.solana.com).

[Quan sát 1.2.D: Quyết định 56px phẳng đơn điệu; nhấp nháy 180ms giật cục; thanh token chiếm chỗ]
    └──> [Suy luận 3]: Nâng cấp trải nghiệm người dùng thương mại (Commercial UX Interactions):
         - Thẻ Hero Decision: Tạo Dynamic Aura Glow tương ứng với Intent (Xanh Neon #00E676 cho ENTRY, Đỏ Crimson #FF3366 cho EXIT, Titan/Amber #F59E0B cho NO_TRADE).
         - Live Heartbeat Pulse: Thay thế chấm tròn tĩnh bằng hiệu ứng sóng radar 1.5s biểu thị luồng poll API 127.0.0.1:8787 luôn tươi mới.
         - Thu gọn Token Vault: Chuyển ô mật khẩu thô thành một cụm điều khiển thu gọn tinh tế "🔑 Dashboard Auth Token: [••••••••] [Áp dụng] [Thu hồi]", có đèn báo trạng thái xanh/đỏ rõ ràng.

[Quan sát 1.1: Bất biến loopback 127.0.0.1:8787, 0 CDN ngoài, token chỉ trong RAM JS, dữ liệu trung thực]
    └──> [Suy luận 4]: Tuyệt đối không thay đổi giao thức API và hợp đồng dữ liệu:
         - Giữ nguyên toàn bộ các endpoint `/health`, `/api/status`, `/api/market`, `/api/candles`, `/api/ledger`, `/api/alerts`, `/api/halt`, `/api/resume`.
         - Dữ liệu thiếu tiếp tục hiển thị `—` kèm lý do giải trình; không bao giờ bịa giá trị `0`.
         - Không đưa thư viện CDN bên ngoài; toàn bộ icon sử dụng SVG inline tự dựng.
```

---

## 3. Kiến trúc thiết kế chi tiết phương án nâng cấp (Commercial UI Architecture)

### 3.1 Bảng màu "Cyber Dark Glassmorphism" (Semantic Design Tokens)

Bảng màu mới thay thế trực tiếp vào `src/styles.css` và `tailwind.config.js` mà không làm thay đổi các tên biến biến semantic đã sử dụng trong các component:

| Token Semantic | Giá trị mã màu HEX / RGBA | Vai trò trong giao diện Trading Terminal |
| :--- | :--- | :--- |
| `--color-bg` | `#0B0E14` (Deep Obsidian) | Nền chính của toàn bộ trang web (tối sâu, không phản chiếu) |
| `--color-card` | `rgba(18, 23, 34, 0.85)` | Thẻ kính mờ (`backdrop-filter: blur(12px)`), bề mặt nổi cấp 1 |
| `--color-card-solid` | `#121722` | Bề mặt thẻ cho các trình duyệt không hỗ trợ backdrop-filter |
| `--color-surface-hover`| `#1A2232` | Màu nền khi hover chuột qua các hàng bảng hoặc ô dữ liệu |
| `--panel-edge` | `rgba(255, 255, 255, 0.08)` | Viền kính phản quang siêu mỏng tinh xảo |
| `--panel-edge-glow` | `rgba(0, 242, 254, 0.25)` | Viền phát quang khi hover hoặc khi phần tử đang active |
| `--color-text` | `#F8FAFC` (Slate-50) | Chữ chính: độ sáng cao, tương phản vượt chuẩn WCAG AAA |
| `--color-muted-text` | `#94A3B8` (Slate-400) | Nhãn phụ, tiêu đề cột, đơn vị đo lường |
| `--color-dim-text` | `#64748B` (Slate-500) | Ghi chú kỹ thuật, timestamp, watermark nguồn |
| `--color-buy` / `--up` | `#00E676` (Neon Emerald) | Màu tín hiệu BUY, ENTRY, Lãi ròng, Trạng thái Online |
| `--color-sell` / `--down`| `#FF3366` (Crimson Neon) | Màu tín hiệu SELL, EXIT, Lỗ ròng, Cảnh báo, Kill Switch |
| `--color-wait` / `--warn`| `#F59E0B` (Amber Gold) | Màu tín hiệu NO_TRADE, Chờ xác nhận, Cảnh báo độ lệch |
| `--color-accent` | `#00F2FE` (Cyber Cyan) | Màu thương hiệu chính, nút hành động, tab đang chọn |
| `--color-ring` | `rgba(0, 242, 254, 0.5)` | Vòng sáng focus bàn phím (Focus Ring) |

### 3.2 Bố cục & Thiết kế chi tiết từng thành phần giao diện

#### Thành phần 1: Header Trạm Giao Dịch Thương Mại (`Header.tsx`)
- **Khối Thương hiệu & Trạng thái Trực tiếp (Left Section)**:
  - Logo "ATH Bot" với font chữ mono hiện đại, biểu tượng trading terminal hình radar nhấp nháy.
  - **Dynamic Network Badge (Huy hiệu Mạng Động)**:
    - Nếu Arbitrum: Badge bo góc sang trọng, icon kim cương Arbitrum xanh dương: `Arbitrum One` + `Gas: ~0.1 Gwei`.
    - Nếu Solana: Badge gradient tím-hồng đặc trưng của Solana: `Solana Mainnet` + `Priority: 1000 µLamports`.
  - **Pill Nhịp tim API Loopback (`127.0.0.1:8787`)**:
    - Chấm radar xanh neon phát sóng (ping animation) hiển thị độ trễ nội bộ (e.g., `Loopback: <1ms · Uptime: 48.8h`).
- **Khối Điều khiển Token Xác thực & Kill Switch (Right Section)**:
  - Rút gọn thanh token thành cụm thanh lịch: `[🔑 Key: •••••••• ] [Áp dụng] [Xóa]`.
  - Nút **🛑 KILL SWITCH** khẩn cấp: Thiết kế dạng nút kính báo động viền đỏ phát quang, khi bấm chuyển sang trạng thái nhấp nháy đỏ cảnh báo yêu cầu bấm lần 2 để ngắt bot lập tức.
- **Thanh Chuyển Tab Chuyên Nghiệp (Tab Navigation)**:
  - 3 tab dạng Pill Button có hiệu ứng ánh sáng ngầm (Underglow Indicator) khi được chọn:
    1. **📊 TỔNG QUAN (Overview)**
    2. **⚡ CHI TIẾT SWAP (Swap Economics)**
    3. **📡 TELEMETRY 10 MỤC (Diagnostic & Host)**

#### Thành phần 2: Tab Tổng Quan (`App.tsx` - Overview Tab)
- **Cột Trái (260px - System Health & Telemetry Panel)**:
  - Nâng cấp `StatusPanel.tsx`: 5 thẻ chỉ số (MODE, GAS, RISK, EQUITY, TIER) được thiết kế lại với phong cách thẻ kính.
  - Thẻ **MODE**: Thể hiện rõ nét `LIVE` (chế độ tiền thật với viền cảnh báo phát sáng vàng cam) hoặc `PAPER` (sổ ảo an toàn với viền xanh cyan dịu).
  - Thẻ **GAS / NETWORK**: Tự động hiển thị mức gas tương ứng của mạng (Dự trữ Gas USD + số liệu Gwei cho Arbitrum; hoặc số dư SOL + Compute Units cho Solana).
  - Thẻ **EQUITY**: Số tiền USD hiển thị to rõ font mono tabular-nums, kèm chỉ báo % thay đổi trong phiên.
- **Cột Giữa (1fr - Hero Decision & Candlestick Terminal)**:
  - Nâng cấp `DecisionCard.tsx`:
    - Khung Hero Card được bao bọc bởi vầng sáng Neon Aura thay đổi động:
      - Khi `ENTRY`: Viền sáng xanh Emerald `#00E676` kèm icon tia sét `⚡ BUY ENTRY`.
      - Khi `EXIT`: Viền sáng đỏ Crimson `#FF3366` kèm icon `🛑 SELL EXIT`.
      - Khi `NO_TRADE`: Viền titan sang trọng `#64748B` hoặc hổ phách `#F59E0B` kèm icon tạm dừng `⏸ NO TRADE`.
    - Ma trận Cổng Quyết Định (Gate Matrix): Biến các pill đơn điệu thành lưới các thẻ vi mô tương tác, tooltip chi tiết lý do từng cổng (Consensus feeds, Pool liquidity, Slippage cap, ATR target).
  - Lưới 6 KPI Thẻ Số (`.kpis`):
    - Hiển thị 6 chỉ số cốt lõi: Cỡ lệnh (Notional), Trượt giá (Price Impact), Phí Pool, Phí Mạng (Gas/Priority), Tổng chi phí vòng (Total Cost), PnL ròng dự kiến (Expected Net PnL).
    - Phối màu tương phản sắc nét: Giá trị dương hiển thị xanh neon, giá trị âm hoặc chi phí cao hiển thị đỏ/hổ phách.
  - Khối Biểu Đồ Nến (`TradingViewWrapper.tsx` & `InternalChart.tsx`):
    - Đồng bộ màu nền của Lightweight Charts khớp 100% với nền tối Obsidian của dashboard (`#0B0E14`), màu nến xanh `#00E676` và nến đỏ `#FF3366`.
    - Thanh điều khiển khung thời gian (1M, 5M, 15M, 1H, 1D) gọn gàng, hiển thị nhãn đối chiếu 2 nguồn OKX + Kraken.
- **Cột Phải (340px - Live Ledger & PnL Monitor)**:
  - Nâng cấp `TradesTable.tsx`:
    - Bảng ảo hoá cuộn mượt mà 60fps (`useVirtualRows`).
    - Các badge loại lệnh `BUY` / `SELL` / `EXIT` phân màu rõ rệt.
    - Cột PnL hiển thị dạng pill phát sáng (`+ $12.50` xanh lá, `- $3.20` đỏ).
    - Tx Hash được định dạng link thông minh ra explorer tương ứng của Arbitrum hoặc Solana.
    - Thẻ Tổng PnL: Khối hiển thị số lớn có nền gradient nhẹ tôn vinh kết quả lợi nhuận.

#### Thành phần 3: Tab Chi Tiết Swap (`SwapDetailView.tsx`)
- Tái cấu trúc bảng mô hình chi phí dạng HTML thô thành **Ma Trận Phân Tích Kinh Tế Swap 4 Nhóm**:
  1. **Thông Số Lệnh (Order Specs)**: Chiều lệnh, Lượng vào, Ước nhận, Nhận tối thiểu, Decimals token.
  2. **Tác Động Thị Trường & Phí Pool (Market Impact)**: Phí pool theo tier, Trượt giá thực tế (Price Impact), Dung sai trượt so với trần.
  3. **Chi Phí Mạng Linh Hoạt Đa Mạng (Network Execution Cost)**:
     - Trên Arbitrum: Phí Gas L2 + Phí L1 Calldata qua ArbGasInfo.
     - Trên Solana: Phí cơ sở (5.000 lamports) + Priority Fee (micro-lamports) + Compute Units.
  4. **Chỉ Tiêu Lợi Nhuận & Hòa Vốn (Hurdle & Targets)**: Ngưỡng yêu cầu (`requiredTargetBps`), Kế hoạch lưới (`plannedTargetBps`), Tổng chi phí vòng lệnh, PnL ròng dự kiến.
- **Thanh Thanh Khoản Phân Bổ (Visual Cost Breakdown Bar)**:
  - Một thanh stacked bar trực quan hiển thị tỷ lệ % cấu thành chi phí (Phí Pool % vs Phí Gas % vs Trượt giá %).
- **Thẻ So Sánh Giá 2 Nguồn & Ứng Viên Fee Tier**:
  - So sánh trực quan bảng giá OKX vs Kraken và mức lệch so với trần (Deviation vs Cap).
  - Bảng Fee Tier làm nổi bật rõ ràng tier được hệ thống lựa chọn (`ĐÃ CHỌN`), kèm lý do xếp hạng theo giá trị ròng `netOutRaw`.

#### Thành phần 4: Tab Kỹ Thuật & Telemetry (`activeTab === 'telemetry'`)
- Nâng cấp 11 section hiện có (`Status`, `Latency`, `Pool`, `Prices`, `Volume`, `Liquidity`, `Chart`, `Swap`, `Ledger`, `Alerts`, `Notes`):
  - Nhóm lại thành các cụm thẻ kính có khả năng thu gọn / mở rộng (collapsible accordions/cards).
  - Thanh đo độ trễ (Latency Meters) trực quan hóa độ trễ từng kênh (RPC, OKX, Kraken, Quoter) theo dạng progress bar có màu sắc cảnh báo (<100ms xanh, 100-300ms vàng, >300ms đỏ).
  - Host Health Monitor: Biểu đồ thanh đo dung lượng đĩa trống, kích thước DB SQLite, nhịp tim watchdog.

---

## 4. Danh sách thành phần & Phương án đề xuất thay đổi mã nguồn (Proposed Changes Index)

| Đường dẫn tệp mục tiêu | Loại thay đổi đề xuất | Mô tả chi tiết nội dung thay đổi |
| :--- | :--- | :--- |
| `bot_ban_moi/07_dashboard/src/styles.css` | Tái thiết kế CSS Token & Theme | Thay toàn bộ token sáng `#F3F5F7` sang Cyber Dark `#0B0E14`; thêm các biến glassmorphism, aura glow, pulse radar, thanh cuộn tối |
| `bot_ban_moi/07_dashboard/tailwind.config.js` | Cấu hình Theme | Mở khóa `boxShadow`, `backgroundImage`, cập nhật border-radius mượt mà (card: 12px, control: 8px), bảng màu dark trading |
| `bot_ban_moi/07_dashboard/src/Header.tsx` | Nâng cấp Component | Bổ sung `NetworkBadge` (Arbitrum/Solana), `LivePulseIndicator`, thu gọn `TokenBar`, tái thiết kế tab pills |
| `bot_ban_moi/07_dashboard/src/components/NetworkBadge.tsx` | **Tạo mới Component** | Hiển thị huy hiệu mạng đang chạy (Arbitrum L2 / Solana), icon mạng, gas/priority fee thời gian thực |
| `bot_ban_moi/07_dashboard/src/components/DecisionCard.tsx` | Nâng cấp Component | Khung hào quang phát sáng (Intent Glow Frame), icon trực quan, ma trận chip cổng quyết định tinh xảo |
| `bot_ban_moi/07_dashboard/src/components/StatusPanel.tsx` | Nâng cấp Component | Giao diện thẻ kính dark surface cho 5 thẻ chỉ số, hiển thị linh hoạt gas Arbitrum vs Solana |
| `bot_ban_moi/07_dashboard/src/components/TradesTable.tsx` | Nâng cấp Component | Giao diện bảng tối sang trọng, pill PnL phát sáng, tự động link explorer chuẩn EVM/Solana |
| `bot_ban_moi/07_dashboard/src/components/TradingViewWrapper.tsx` | Nâng cấp Component | Khung dark viền phản quang, đồng bộ theme với Lightweight Charts |
| `bot_ban_moi/07_dashboard/src/chart/InternalChart.tsx` | Cập nhật Tham số | Đồng bộ bảng màu nến và nền nạp từ token `--chart-bg: #0B0E14`, `--chart-line: #1E293B` |
| `bot_ban_moi/07_dashboard/src/views/SwapDetailView.tsx` | Tái cấu trúc View | Phân 4 nhóm ma trận chi phí, thanh stacked bar chi phí, hiển thị linh hoạt phí L1 Arbitrum vs Priority Fee Solana |
| `bot_ban_moi/07_dashboard/src/explorer.ts` | Sửa logic URL | Phân nhánh URL explorer thông minh giữa EVM (`/address/`) và Solana (`/account/`) |
| `bot_ban_moi/07_dashboard/src/components/StatusBadge.tsx` | Nâng cấp Component | Thêm nhịp thở radar pulse động cho trạng thái online/pending |
| `bot_ban_moi/07_dashboard/src/components/MetricCard.tsx` | Nâng cấp Component | Hiệu ứng viền phát quang theo trạng thái cảnh báo, typography mono sắc sảo |

---

## 5. Caveats (Khu vực chưa khảo sát, Giả định & Điểm lưu ý)

1. **Phụ thuộc vào dữ liệu do backend cung cấp**:
   - Dashboard hoạt động như một máy khách thuần túy chỉ-đọc (read-only loopback consumer). Để hiển thị huy hiệu mạng Arbitrum vs Solana chính xác 100%, backend Rust/Go cần cung cấp trường nhận diện mạng trong phản hồi `/api/status` (ví dụ `network: "arbitrum" | "solana"` hoặc qua `tier`/`symbols`). Trường hợp backend chưa bổ sung trường này, dashboard sẽ tạm thời suy luận tự động từ cặp giao dịch (`tokenIn/tokenOut` là `WETH` hay `SOL`) hoặc từ URL `explorer` do `/api/ledger` trả về.
2. **Đảm bảo không đưa thêm phụ thuộc NPM nặng**:
   - Đề xuất không cài thêm thư viện icon nặng (như `lucide-react` kích thước lớn) để giữ tốc độ build Vite cực nhanh (< 25s) và kích thước bundle gọn gàng. Toàn bộ icon (Arbitrum diamond, Solana gradient waves, radar pulse, lock, alert shield) nên được định nghĩa dưới dạng các component SVG nội bộ tinh gọn.
3. **Cơ chế dự phòng phông chữ (Font Fallback)**:
   - Vì thư mục `public/fonts/` hiện chưa chứa các tệp font woff2, mã nguồn nâng cấp cần định nghĩa chuỗi font-family ưu tiên các font hệ thống chất lượng cao chuyên cho trading: `'JetBrains Mono', 'Fira Code', 'Cascadia Code', ui-monospace` cho số liệu và `'Inter', -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto` cho chữ hiển thị.

---

## 6. Conclusion (Kết luận thẩm định)

1. **Hiện trạng**: Dashboard React hiện tại hoạt động ổn định về mặt kỹ thuật, logic xử lý dữ liệu và kết nối loopback chặt chẽ, không có lỗi biên dịch TypeScript. Tuy nhiên, về mặt thị giác và trải nghiệm người dùng, giao diện mang nặng tính chất bản mẫu nội bộ (prototype), tone màu sáng xám xung đột với biểu đồ tối, thiếu hoàn toàn khả năng nhận diện đa mạng (Solana bị bỏ quên), và chưa đạt tiêu chuẩn thương mại chuyên nghiệp theo yêu cầu R2.
2. **Tính khả thi của phương án nâng cấp**: Phương án tái thiết kế theo phong cách **Cyber Dark Glassmorphism Trading Terminal** kết hợp **Dynamic Multi-Network Badges** là hoàn toàn khả thi, không gây xung đột với bất kỳ hợp đồng dữ liệu nào của backend API `127.0.0.1:8787`, giữ nguyên 100% các bất biến bảo mật (token chỉ lưu trong RAM, không CDN ngoài, trung thực với dữ liệu thiếu).
3. **Sẵn sàng triển khai**: Báo cáo này cung cấp đầy đủ thông số màu sắc, cấu trúc component và danh mục sửa đổi chi tiết, sẵn sàng làm cơ sở cho Worker bắt tay vào thực thi mã nguồn ngay lập tức.

---

## 7. Verification Method (Phương pháp kiểm chứng độc lập)

Bất kỳ kiểm định viên hoặc hệ thống nào cũng có thể kiểm chứng độc lập báo cáo này theo các bước sau:

1. **Kiểm tra biên dịch mã nguồn**:
   ```powershell
   npm --prefix "bot_ban_moi/07_dashboard" run typecheck
   npm --prefix "bot_ban_moi/07_dashboard" run build
   ```
   *Yêu cầu*: Cả hai lệnh phải kết thúc với exit code 0, tạo thư mục `bot_ban_moi/07_dashboard/dist/` chứa `index.html` và các bundle assets.

2. **Kiểm tra tính toàn vẹn của kết nối Loopback**:
   - Khởi chạy backend API Rust tại cổng 8787 (`cargo run -p api`).
   - Mở preview dashboard:
     ```powershell
     npm --prefix "bot_ban_moi/07_dashboard" run preview
     ```
   - Truy cập `http://127.0.0.1:4173/`, nhập token xác thực từ `.env`, kiểm tra:
     - Header hiển thị `/health ok`, `Loopback 127.0.0.1`.
     - Dữ liệu các tab "Tổng quan", "Chi tiết swap", "Telemetry" cập nhật trơn tru mỗi 3 giây.
     - Lệnh khẩn cấp `🛑 KILL SWITCH` kích hoạt thành công POST `/api/halt`.

3. **Điều kiện vô hiệu hóa báo cáo (Invalidation Conditions)**:
   - Nếu phương án nâng cấp đòi hỏi phải cài đặt thư viện bên ngoài phụ thuộc CDN hoặc phá vỡ cấu hình loopback `127.0.0.1`.
   - Nếu việc đổi giao diện làm sai lệch các số liệu tính toán chi phí swap, trượt giá hoặc thay thế giá trị thiếu bằng số `0` giả mạo.
