# Handoff Report: Exhaustive Mockup Design & UI Architecture Analysis
**Agent**: `explorer_dash_1` (Explorer 1)  
**Date**: 2026-11-07T17:07:00Z  
**Target File**: `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_dash_1\handoff.md`  
**Reference Mockups**:
- `bot_ban_moi/07_dashboard/mau_thiet_ke/tongquan.html` (Tổng quan)
- `bot_ban_moi/07_dashboard/mau_thiet_ke/chi_tiet_swap.html` (Chi tiết swap)

---

## 1. Observation

### 1.1. Reference Mockup Files Inspection

#### A. File 1: `bot_ban_moi/07_dashboard/mau_thiet_ke/tongquan.html` (6,612 bytes, 89 lines)
- **Document Title**: `ARG-X Dashboard — Tổng quan (MOCK tĩnh — nguồn: ảnh thiết kế của chủ dự án)`
- **Typography Imported**:
  - `https://fonts.googleapis.com/css2?family=IBM+Plex+Mono:wght@400;600&family=IBM+Plex+Sans:wght@400;500;600;700&display=swap`
  - Body font: `'IBM Plex Sans', sans-serif`
  - Monospace font: `'IBM Plex Mono', monospace` (used on `.mono`, values `.v`, header brand `.hdr-brand`, decision text)
- **Color Palette & Primitive Values** (`tongquan.html:10-26`):
  - Canvas / Background: `#F3F5F7`
  - Card background: `#FFFFFF`
  - Card border: `1px solid #DDE2E8`
  - Card border-radius: `10px`
  - Text Primary: `#14181F`
  - Text Muted / Labels: `#5B6470`
  - Pills:
    - Neutral pill: background `#EEF1F4`, text `#2A323C`, border-radius `999px`, font-size `13px`, padding `4px 10px`
    - OK pill (`.ok`): background `#DCFCE7`, text `#166534`
    - Warn pill (`.warn`): background `#FEF3C7`, text `#92400E`
    - Bad pill (`.bad`): background `#FEE2E2`, text `#991B1B`
  - Alert Card (Red warning):
    - Background: `#FEE2E2`, border: `1px solid #F5B5B5`, label: `#991B1B`, text: `#7F1D1D`
  - Empty Box (Dashed):
    - Border: `1px dashed #9AA4B0`, border-radius `8px`, padding `32px 16px`, text-align center
  - Buttons:
    - `.btn`: `min-height: 44px; padding: 0 16px; border-radius: 8px; border: 1px solid #14181F; background: #14181F; color: #fff; cursor: pointer; font: inherit; font-size: 14px`
    - `.btn2`: `background: #fff; color: #14181F` (secondary button)
  - Inputs:
    - `min-height: 44px; padding: 0 12px; border: 1px solid #9AA4B0; border-radius: 8px; font: inherit; box-sizing: border-box; flex: 1; min-width: 220px`
- **Layout & Structure** (`tongquan.html:28-84`):
  - Max container width: `1440px`, centered (`margin: 0 auto`), padding `16px 24px 32px`, vertical gap `16px`
  - Header: single `.card` containing 2 rows:
    - Row 1: Brand title `ARG-X` (18px mono), version `Dashboard P9-4`, pills: `/health ok`, `Loopback 127.0.0.1`, `Uptime 48,87 giờ`, and poll note `Poll: status/market/ledger 3 s · candles 60 s · alerts 15 s`.
    - Row 2: Label `Token xác thực — chỉ giữ trong bộ nhớ trang, gửi qua header Authorization`, password input, buttons `Áp dụng token` (.btn), `Xoá token` (.btn.btn2), pill `Token đã áp dụng`.
  - Main Grid: 3-column layout `display: grid; grid-template-columns: 260px 1fr 340px; gap: 16px`:
    - **Left Column (`aside.col`, 260px)**:
      - Section title: `.lbl` "Trạng thái"
      - 5 Metric Cards (`.card`):
        1. Mode: value `LIVE` (color `#92400E`), subtitle "Tiền thật đang được dùng"
        2. Gas: value `GAS_READY`, subtitle "Dự trữ gas: $0,06"
        3. Risk: value `UNKNOWN`, subtitle "Circuit breaker chưa xác định"
        4. Equity (sổ ảo): value `—`, subtitle "Chưa có báo cáo lượt chạy"
        5. Tier: value `—`, subtitle "Chưa đọc được (read-only)"
    - **Center Column (`main.col`, 1fr)**:
      - Decision Card (`.card`, padding `24px`):
        - Header: `.lbl` "Quyết định hiện tại" + `.pill.warn` "Không nhận dạng được ý định"
        - Intent: `<h1 class="mono" style="font-size:56px;margin:12px 0;letter-spacing:-.02em">NO_TRADE</h1>`
        - Reason: `<p style="font-size:16px;line-height:1.55;margin:0;max-width:62ch">...`
        - Status Pills: `.pill.ok` (API OK, Feed OK · 2 nguồn, Pool: fee 100) + neutral pills (Quote 4151 / 5000 ms, Lệch feed 0,26 / 100 bps)
        - Source note: `.s` "Nguồn: /api/market · đọc lúc 2026-11-01 04:28:13 UTC · 8,4 s trước · 0 cổng đang chặn"
      - KPI Grid (`.kpis`, `grid-template-columns: repeat(3, 1fr); gap: 12px`):
        1. Notional: `$3,0000`
        2. Giá impact: `1,71 bps`
        3. Phí pool: `1,00 bps`
        4. Gas (USD): `$0,006264`
        5. Tổng chi phí: `70,29 bps`
        6. PnL ròng dự kiến: `—` (subtitle: "Thiếu kế hoạch lưới")
    - **Right Column (`aside.col`, 340px)**:
      - Giao dịch card:
        - Header: `.lbl` "Giao dịch" + Filter buttons: `Hôm nay` (.btn), `7 ngày` (.btn2), `Tất cả` (.btn2)
        - Content: Dashed box ("Không có dòng nào trong khoảng đang lọc" / "Không phải lỗi. Chưa đọc được SQLite nên không xác định được số lệnh.")
      - Tổng PnL card:
        - Label: `.lbl` "Tổng PnL (trong cửa sổ)"
        - Value: `.v` "—"
        - Subtitle: `.s` "Nguồn: paper-summary.json · chu kỳ đóng — · tx đang chờ —"
      - Ledger alert card:
        - Background `#FEE2E2`, border `#F5B5B5`
        - Label: "Ledger không đọc được" (`#991B1B`)
        - Subtitle: "db_unavailable: không mở được argx.db. Kiểm tra đường dẫn DATA_DIR." (`#7F1D1D`)
  - Footer:
    - `<footer class="s" style="padding:0 4px">Dashboard chỉ nói chuyện với 127.0.0.1 · token không vào URL · chỉ đọc, không ký, không phát · mọi con số kèm nguồn + thời điểm; giá trị thiếu hiện “—” kèm lý do.</footer>`

---

#### B. File 2: `bot_ban_moi/07_dashboard/mau_thiet_ke/chi_tiet_swap.html` (4,724 bytes, 76 lines)
- **Document Title**: `ATH Bot Dashboard — Chi tiết (MOCK tĩnh — nguồn: ảnh thiết kế của chủ dự án)`
- **Header**:
  - `<h1>` `Chi tiết một lệnh swap` `<span class="pill warn" style="vertical-align:middle">Chưa mô phỏng</span></h1>` (font-size: 24px)
  - `<span class="src">Mọi số hạng đều có nhãn + nguồn; thiếu thì hiện “—” kèm lý do</span>`
- **Layout & Structure** (`chi_tiet_swap.html:27-71`):
  - Container: max-width 1440px, centered, padding 16px 24px 32px, gap 16px
  - Grid: `display: grid; grid-template-columns: 1.5fr 1fr; gap: 16px`
  - Responsive rule: `@media(max-width:1000px){.grid{grid-template-columns:1fr}}`
- **Left Column (1.5fr)**:
  - Section `.card.wrap`:
    - Label: `<p class="lbl">Mô hình chi phí</p>`
    - 3-Column Table:
      - Header: `Hạng mục` (left), `Giá trị` (right, mono), `Nguồn / cách tính` (left, `.src`)
      - Row 1: `Chiều lệnh` | `USDT0/WETH` | `config/intent (§108)`
      - Row 2: `Lượng vào → ước nhận` | `3 → 0,001322` | `quote (QuoterV2)`
      - Row 3: `Nhận tối thiểu` | `0,001316` | `amountOut × (1 − dung sai)`
      - Row 4: `Phí pool` | `5,00 bps` | `quote (fee tier)`
      - Row 5: `Trượt giá / price impact` | `6,38 bps` | `§61: |chi phí giá so với mid| − nửa phí pool`
      - Row 6: `Phí gas` | `$0,006264` | `chain/gas.ts, đã gồm overhead tx`
      - Row 7: `Dung sai trượt (dùng / trần)` | `50 / 100 bps` | `DEFAULT_SLIPPAGE_BPS / MAX_SLIPPAGE_BPS`
      - Row 8: `requiredTargetBps (cần)` | `135,4 bps` | `strategy/economics.ts`
      - Row 9: `plannedTargetBps (kế hoạch)` | `—` | `Chưa có nến/ATR nên không tính được biên độ lưới`
      - Row 10: `Tổng chi phí vòng lệnh` | `70,29 bps · $0,02108727` | `roundTripCostBps × cỡ lệnh`
- **Right Column (1fr)**:
  - Vertical flex column (`.col`, gap 16px):
    - **Card 1: "Giá từng nguồn" (`.card.wrap`)**:
      - Label: `<p class="lbl">Giá từng nguồn</p>`
      - 4-Column Table:
        - Headers: `Nguồn` (left), `Giá` (right, mono), `Tuổi` (right, mono), `Đo lúc (UTC)` (left, `.src`)
        - Row 1: `OKX` | `2266,755` | `0 ms` | `04:37:04`
        - Row 2: `Kraken` | `2266,850` | `0 ms` | `04:34:05`
      - Footer pills: `<span class="pill ok">Lệch 2 nguồn 0,42 / 100 bps</span><span class="pill ok">Đồng thuận</span>`
    - **Card 2: "Ứng viên theo fee tier" (`.card.wrap`)**:
      - Label: `<p class="lbl">Ứng viên theo fee tier</p>`
      - 3-Column Table:
        - Headers: `Fee` (left), `Bps` (right, mono), `Pool` (left, `.src`)
        - Row 1: `100` | `1,00` | `0x4216…f19C`
        - Row 2: `500 <span class="pill ok">Đã chọn</span>` | `5,00` | `0x641C…c79d`
        - Row 3: `3000` | `30,00` | `0xc828…3cf4`
      - Footer note: `<p class="src">Xếp hạng theo giá trị RÒNG sau gas (netOutRaw), bằng nhau thì fee thấp hơn.</p>`

---

### 1.2. Existing React Application State (`bot_ban_moi/07_dashboard/`)

1. **`package.json`**:
   - Dependencies: `react: ^19.2.0`, `react-dom: ^19.2.0`, `clsx: ^2.1.1`, `tailwind-merge: ^2.6.1`, `class-variance-authority: ^0.7.1`
   - DevDependencies: `tailwindcss: ^3.4.19`, `vite: ^7.1.0`, `typescript: ^5.9.0`, `autoprefixer: ^10.6.1`, `postcss: ^8.5.31`
2. **Current `App.tsx`**:
   - Renders `Header`
   - Renders 3-column grid matching `tongquan.html`:
     - Left: `StatusPanel` (Mode, Gas, Risk, Equity, Tier)
     - Center: `DecisionCard` + KPI cards + `TradingViewWrapper` (Candle chart)
     - Right: `TradesTable` (Filters, virtualized trade rows or empty state, Tổng PnL, Alert card)
   - **PROBLEM OBSERVED**: Below the main grid, `App.tsx` directly renders an entire "appendix" containing 11 sections (`StatusSection`, `LatencySection`, `PoolSection`, `PricesSection`, `VolumeSection`, `LiquiditySection`, `ChartSection`, `SwapSection`, `LedgerSection`, `AlertsSection`, `NotesSection`). This creates a very long, cluttered vertical page.
   - **MISSING COMPONENT**: The dedicated view for `chi_tiet_swap.html` (the 1.5fr : 1fr layout with the concise "Mô hình chi phí", "Giá từng nguồn", and "Ứng viên theo fee tier" cards) is **not** exposed as a first-class screen! Users cannot navigate to the clean "Chi tiết swap" screen shown in `chi_tiet_swap.html`.
3. **Current `styles.css`**:
   - Already contains primitive tokens `--color-mock-*`, `--radius-card: 10px`, `--radius-control: 8px`, `--radius-pill: 999px`.
   - Self-hosts IBM Plex Sans and IBM Plex Mono fonts.
   - Contrast ratios already verified at 20/20 text pairs >= 4.5:1.
   - Build test: `tsc --noEmit && vite build` built in 9.77s cleanly with 0 errors.

---

## 2. Logic Chain

```
[Observation: tongquan.html]
  - 3-column dashboard (Status / Decision + KPIs / Trades + PnL)
  - Designed as the default "Tổng quan" operational control screen

[Observation: chi_tiet_swap.html]
  - 2-column dashboard (1.5fr : 1fr)
  - Left: "Mô hình chi phí" (Cost model table)
  - Right: "Giá từng nguồn" (Price sources) + "Ứng viên theo fee tier" (Pool fee tiers)
  - Designed as the focused "Chi tiết swap" deep-dive screen

[Observation: App.tsx current implementation]
  - Implements the top 3-column grid of tongquan.html
  - Stacks 11 raw telemetry sections vertically underneath in a huge 12-col grid
  - Does NOT implement the clean 2-column layout of chi_tiet_swap.html as a switchable view
  - Has no navigation mechanism between "Tổng quan" and "Chi tiết swap"

[Deduction: Requirements from ORIGINAL_REQUEST.md & DISPATCH.md]
  - Requirement: Redesign React Dashboard according to both tongquan.html and chi_tiet_swap.html
  - Requirement: Maintain all live API connections (127.0.0.1:8787)
  - Requirement: Do NOT discard logic or telemetry

[Synthesis: The Solution Architecture]
  1. Add a clean, responsive Tab Navigation bar in the Header (or immediately sub-header):
     - Tab 1: "Tổng quan" (Default: renders the exact 3-column layout of tongquan.html)
     - Tab 2: "Chi tiết swap" (Renders the exact 2-column layout of chi_tiet_swap.html)
     - Tab 3: "Kỹ thuật / Telemetry 10 mục" (Renders the deep 11 sections so no diagnostic data is lost)
  2. Implement a dedicated component `SwapDetailView.tsx` matching chi_tiet_swap.html:
     - Left: "Mô hình chi phí" table powered by `market.data.swap`
     - Right: "Giá từng nguồn" table powered by `market.data.prices`
     - Right: "Ứng viên theo fee tier" table powered by `market.data.pool`
  3. Provide an intuitive cross-link:
     - In "Tổng quan", clicking "Xem chi tiết swap →" on the DecisionCard / KPI card switches directly to the "Chi tiết swap" tab.
```

---

## 3. Detailed Component & Token Breakdown

### 3.1. Design Tokens & Tailwind CSS Mapping

| Design Token / Element | Mockup Value / Style | Tailwind Utility Equivalent | Current CSS Variable (`styles.css`) |
|---|---|---|---|
| Page Background | `#F3F5F7` | `bg-[#F3F5F7]` or `bg-bg` | `var(--color-bg)` |
| Card Surface | `#FFFFFF` | `bg-white` or `bg-card` | `var(--color-card)` |
| Card Border | `1px solid #DDE2E8` | `border border-[#DDE2E8]` | `var(--panel-edge)` |
| Card Border Radius | `10px` | `rounded-[10px]` or `rounded-card` | `var(--radius-card)` |
| Card Padding | `16px` (24px for decision) | `p-4` (`p-6` for decision) | `var(--space-xl)` (`var(--space-2xl)`) |
| Control Radius | `8px` | `rounded-[8px]` or `rounded-control` | `var(--radius-control)` |
| Pill Radius | `999px` | `rounded-full` | `var(--radius-pill)` |
| Font Sans | `'IBM Plex Sans', sans-serif` | `font-sans` | `var(--font-sans)` |
| Font Mono | `'IBM Plex Mono', monospace` | `font-mono` | `var(--font-mono)` |
| Body Text | `14px`, color `#14181F` | `text-[14px] text-[#14181F]` or `text-fg` | `var(--color-text)` |
| Heading Label (`.lbl`) | `12px`, 600, uppercase, letter-spacing `0.06em`, color `#5B6470` | `text-[12px] font-semibold uppercase tracking-[0.06em] text-[#5B6470]` | `.lbl` |
| Small / Muted Text (`.s`, `.src`) | `13px`, color `#5B6470` | `text-[13px] text-[#5B6470]` or `text-muted-fg` | `.s`, `.src` |
| Primary Number (`.v`) | `22px`, 600, mono, tabular-nums | `text-[22px] font-semibold font-mono tabular-nums` | `.v` |
| Big Decision Intent | `56px`, 600, mono, letter-spacing `-0.02em` | `text-[56px] font-semibold font-mono tracking-[-0.02em]` | `.decision-intent` |
| Primary Button (`.btn`) | min-height 44px, bg `#14181F`, text `#fff`, border `#14181F`, radius 8px | `min-h-[44px] px-4 rounded-[8px] bg-[#14181F] text-white font-medium` | `.btn`, `button.primary` |
| Secondary Button (`.btn2`) | min-height 44px, bg `#fff`, text `#14181F`, border `#14181F`, radius 8px | `min-h-[44px] px-4 rounded-[8px] bg-white text-[#14181F] border border-[#14181F]` | `.btn.btn2`, `button` |
| Sub-button (`.btn-sm`) | min-height 30px, text 12px, tap area >= 44px | `min-h-[30px] px-2.5 text-[12px]` | `button.btn-sm` |
| Text Input | min-height 44px, border `1px solid #9AA4B0`, radius 8px, px 12px | `min-h-[44px] px-3 border border-[#9AA4B0] rounded-[8px]` | `input` |
| Neutral Pill | bg `#EEF1F4`, text `#2A323C`, font-size 13px, px 10px, py 4px | `inline-flex items-center gap-1.5 text-[13px] px-2.5 py-1 rounded-full bg-[#EEF1F4] text-[#2A323C]` | `.pill` |
| OK Pill (`.ok`) | bg `#DCFCE7`, text `#166534` | `bg-[#DCFCE7] text-[#166534]` | `.pill.ok` |
| Warn Pill (`.warn`) | bg `#FEF3C7`, text `#92400E` | `bg-[#FEF3C7] text-[#92400E]` | `.pill.warn` |
| Bad Pill (`.bad`) | bg `#FEE2E2`, text `#991B1B` | `bg-[#FEE2E2] text-[#991B1B]` | `.pill.bad` |
| Alert Card (Red) | bg `#FEE2E2`, border `#F5B5B5`, label `#991B1B`, text `#7F1D1D` | `bg-[#FEE2E2] border border-[#F5B5B5] rounded-[10px] p-4 text-[#7F1D1D]` | `.alert-card` |
| Dashed Box (Empty) | border `1px dashed #9AA4B0`, radius 8px, py 32px, px 16px | `border border-dashed border-[#9AA4B0] rounded-[8px] py-8 px-4 text-center` | `.empty` |
| Table Header (`th`) | 12px, 600, uppercase, tracking `0.05em`, color `#5B6470`, border-b `2px solid #DDE2E8`, p 8px | `text-[12px] font-semibold uppercase tracking-[0.05em] text-[#5B6470] pb-2 border-b-2 border-[#DDE2E8]` | `th` |
| Table Cell (`td`) | 14px, py 10px, px 8px, border-b `1px solid #E6EAEE`, vertical-align top | `text-[14px] py-2.5 px-2 border-b border-[#E6EAEE] align-top` | `td` |
| Table Numeric Cell (`td.n`) | right-aligned, mono, 600, tabular-nums, whitespace-nowrap | `text-right font-mono font-semibold tabular-nums whitespace-nowrap` | `td.n` |

---

### 3.2. Detailed Screen Comparison & View Segregation

#### View 1: "Tổng quan" (Overview)
- **Direct Reference**: `bot_ban_moi/07_dashboard/mau_thiet_ke/tongquan.html`
- **Container**: `max-w-[1440px] mx-auto p-4 md:p-6 lg:p-8 flex flex-col gap-4`
- **Sections**:
  1. **Header Component**:
     - System brand: `ATH Bot` (or `ARG-X`) font-mono 18px font-semibold.
     - Subtitle / badge: `Trading Terminal` (or `Dashboard P9-4`).
     - Live badges: `/health ok`, `Loopback 127.0.0.1`, `Uptime XX giờ`.
     - Polling schedule label: `Poll: status/market/ledger 3 s · candles 60 s · alerts 15 s`.
     - Token authentication row: Label, password input, `Áp dụng token` button, `Xoá token` button (2-step confirmation), token status badge, plus Kill Switch (`/api/halt`) button.
  2. **View Navigation Tabs**:
     - `[Tổng quan]` (Active)
     - `[Chi tiết swap]`
     - `[Kỹ thuật / Telemetry]`
  3. **3-Column Grid (`grid grid-cols-1 lg:grid-cols-[260px_1fr_340px] gap-4`)**:
     - **Column 1 (Left 260px)**: `StatusPanel`
       - Section label: `Trạng thái`
       - 5 Metric Cards: `MODE`, `GAS`, `RISK`, `EQUITY (sổ ảo)`, `TIER`.
     - **Column 2 (Center 1fr)**:
       - `DecisionCard`:
         - Header: `Quyết định hiện tại` + Intent Pill + Simulation Pill + "Đọc lại" button.
         - Big Intent: 56px mono font (e.g. `NO_TRADE` in amber, `ENTRY` in green, `EXIT` in red).
         - Reason text: 16px, line-height 1.55, max-width 62ch.
         - Status Gates Pills: 8 decision gates with color coding (API, Feed, Pool, Quote, Deviation, Mode, Gas, Alerts).
         - Source stamp: UTC timestamp, elapsed age, blocker count.
       - Quick Action Link: `[Xem chi tiết mô hình swap →]` (links directly to Chi tiết swap tab).
       - `KPI Grid` (3 columns x 2 rows):
         1. Notional ($)
         2. Giá impact (bps)
         3. Phí pool (bps)
         4. Gas (USD)
         5. Tổng chi phí (bps)
         6. PnL ròng dự kiến (USD)
       - `Biểu đồ nến` (TradingView / Lightweight Chart, height: 280px).
     - **Column 3 (Right 340px)**: `TradesTable`
       - Header: `Giao dịch` + Range buttons (`Hôm nay`, `7 ngày`, `Tất cả`) + "Đọc lại".
       - Trade records: Virtualized list or Dashed Empty Box (`.empty`) when no trades exist.
       - Metric Card: `Tổng PnL (trong cửa sổ)` with 22px mono value and cycle / pending stats.
       - Alert Card: Red warning box if Ledger SQLite cannot be read (`db_unavailable`).
  4. **Footer**:
     - Hard rules: `Dashboard chỉ nói chuyện với 127.0.0.1 · token không vào URL · chỉ đọc, không ký, không phát · mọi con số kèm nguồn + thời điểm; giá trị thiếu hiện “—” kèm lý do.`

---

#### View 2: "Chi tiết swap" (Swap Details)
- **Direct Reference**: `bot_ban_moi/07_dashboard/mau_thiet_ke/chi_tiet_swap.html`
- **Container**: `max-w-[1440px] mx-auto p-4 md:p-6 lg:p-8 flex flex-col gap-4`
- **Sections**:
  1. **Page Header**:
     - Title: `Chi tiết một lệnh swap` + `<Pill tone={simTone}>{simText}</Pill>` (e.g. `Chưa mô phỏng` / `Mô phỏng OK` / `Revert`).
     - Subtitle: `Mọi số hạng đều có nhãn + nguồn; thiếu thì hiện “—” kèm lý do`
     - Quick Action: `[← Quay lại Tổng quan]`
  2. **2-Column Grid (`grid grid-cols-1 lg:grid-cols-[1.5fr_1fr] gap-4`)**:
     - **Column 1 (Left 1.5fr)**:
       - `.card.wrap`:
         - Label: `<p class="lbl">Mô hình chi phí</p>`
         - 3-Column Table:
           - Column 1: `Hạng mục` (left)
           - Column 2: `Giá trị` (right, mono font, tabular-nums)
           - Column 3: `Nguồn / cách tính` (left, muted font)
           - Rows mapped from `market.data.swap`:
             1. **Chiều lệnh**: `s.side` (Source: `config/intent (§108)`)
             2. **Lượng vào → ước nhận**: `${s.amountIn} → ${s.amountOut}` (Source: `quote (QuoterV2)`)
             3. **Nhận tối thiểu**: `s.amountOutMinimum` (Source: `amountOut × (1 − dung sai)`)
             4. **Phí pool**: `${s.poolFeeBps} bps` (Source: `quote (fee tier)`)
             5. **Trượt giá / price impact**: `${s.priceImpactBps} bps` (Source: `§61: |chi phí giá so với mid| − nửa phí pool`)
             6. **Phí gas**: `$${s.gasUsd}` (Source: `chain/gas.ts, đã gồm overhead tx`)
             7. **Dung sai trượt (dùng / trần)**: `${s.slippageBps} / ${s.maxSlippageBps} bps` (Source: `DEFAULT_SLIPPAGE_BPS / MAX_SLIPPAGE_BPS`)
             8. **requiredTargetBps (cần)**: `${s.requiredTargetBps} bps` (Source: `strategy/economics.ts`)
             9. **plannedTargetBps (kế hoạch)**: `${s.plannedTargetBps ?? '—'}` (Source: `s.plannedTargetSource ?? 'Chưa có nến/ATR nên không tính được biên độ lưới'`)
             10. **Tổng chi phí vòng lệnh**: `${s.totalCostBps} bps · $${s.totalCostUsd}` (Source: `roundTripCostBps × cỡ lệnh`)
             - (Optional detail rows preserved for completeness: Decimals vào/ra, Gas units, Phí L1, PnL ròng dự kiến, Mô hình chi phí).
     - **Column 2 (Right 1fr)**:
       - Vertical flex stack (`flex flex-col gap-4`):
         - **Card 1: "Giá từng nguồn" (`.card.wrap`)**:
           - Label: `<p class="lbl">Giá từng nguồn</p>`
           - 4-Column Table:
             - Column 1: `Nguồn`
             - Column 2: `Giá` (right, mono)
             - Column 3: `Tuổi` (right, mono)
             - Column 4: `Đo lúc (UTC)` (left, muted)
             - Rows from `market.data.prices.perSource` (OKX, Kraken, etc.)
           - Footer Pills:
             - Pill 1: `Lệch 2 nguồn ${prices.deviationBps} / ${prices.capBps} bps` (Tone: ok if deviation <= cap else bad)
             - Pill 2: `${prices.agreed ? 'Đồng thuận' : 'Lệch quá trần'}` (Tone: ok / bad)
         - **Card 2: "Ứng viên theo fee tier" (`.card.wrap`)**:
           - Label: `<p class="lbl">Ứng viên theo fee tier</p>`
           - 3-Column Table:
             - Column 1: `Fee` (with `Đã chọn` pill on the chosen candidate)
             - Column 2: `Bps` (right, mono)
             - Column 3: `Pool` (short address with link to block explorer)
             - Rows from `market.data.pool.candidates`
           - Footer note:
             - `Xếp hạng theo giá trị RÒNG sau gas (netOutRaw), bằng nhau thì fee thấp hơn.`

---

#### View 3: "Kỹ thuật / Telemetry 10 mục" (System Telemetry & Specs)
- Kept as a dedicated tab so that **ZERO** diagnostic capability is lost.
- Contains the 11 detailed sections: `StatusSection`, `LatencySection`, `PoolSection`, `PricesSection`, `VolumeSection`, `LiquiditySection`, `ChartSection`, `SwapSection`, `LedgerSection`, `AlertsSection`, `NotesSection`.
- Allows deep links (`#status`, `#latency`, `#pool`, etc.) to continue functioning without cluttering the clean "Tổng quan" or "Chi tiết swap" views.

---

## 4. Caveats

1. **No External Network Requests**: The dashboard must operate in a strictly isolated local environment (loopback `127.0.0.1` only). No CDN fonts (`fonts.googleapis.com`) or scripts may be added. All fonts are self-hosted via `@font-face` from `/fonts/plex/`.
2. **Chart Visualization**: `tongquan.html` did not include a candle chart in the raw HTML mockup, but `TradingViewWrapper` (with internal lightweight chart fallback) is already implemented in `App.tsx` and connected to `/api/candles`. Keeping the candle chart cleanly housed inside the center column below KPIs in "Tổng quan" preserves critical charting functionality without breaking mockup aesthetics.
3. **Data Completeness & Graceful Fallback**: When API fields are `null` (e.g. before initial trade, or when SQLite db is uninitialized), values must display `—` alongside their verbatim error/reason string (as codified in `format.ts`). Numbers must never be fabricated as `0`.
4. **Responsive Breakpoints**: At viewports `< 1000px`, both mockups specify that the grids collapse to `1fr` (`.grid { grid-template-columns: 1fr; }`). The implementation must preserve horizontal overflow immunity (`scrollWidth <= innerWidth` across 375px, 768px, 1024px, 1440px).

---

## 5. Conclusion & Recommendations

1. **Architecture Recommendation**:
   - Refactor `App.tsx` to introduce a view state: `activeView: 'tongquan' | 'swap' | 'telemetry'`.
   - Create a dedicated component: `src/views/SwapDetailView.tsx` implementing the exact 2-column layout from `chi_tiet_swap.html`.
   - Update `src/views/OverviewView.tsx` (or inside `App.tsx`) to cleanly render `tongquan.html` without dumping the 11 raw telemetry sections underneath.
   - Maintain the telemetry sections inside a `TelemetryView.tsx` (or tab) to satisfy requirement R1 ("duy trì toàn bộ dữ liệu thực tế kết nối từ API/loopback 127.0.0.1:8787").
   - Add clean tab navigation buttons in `Header.tsx` (styled matching `.btn` and `.btn2`):
     - `[Tổng quan]`
     - `[Chi tiết swap]`
     - `[Kỹ thuật / 10 mục]`
2. **Design Language Fidelity**:
   - All styling conforms 100% to the tokens already in `styles.css` and `tailwind.config.js`.
   - Monospace typography hierarchy, exact hex color codes, pill styles, alert cards, dashed empty state boxes, and 2-column/3-column layouts match `tongquan.html` and `chi_tiet_swap.html` line-for-line.
3. **Downstream Implementation Scope**:
   - Create `src/views/SwapDetailView.tsx` (Clean 2-column view matching `chi_tiet_swap.html`).
   - Wire tab switching into `Header.tsx` and `App.tsx`.
   - Run typecheck and production build to produce `dist/`.
   - Synchronize `dist/` into `release/ATH-Bot/dashboard/` and repackage `release/ATH-Bot-v1.0.0-windows-x64.zip`.

---

## 6. Verification Method

To verify these findings and validate any subsequent implementation:

1. **Typecheck & Build Command**:
   ```powershell
   cd "c:\Users\Admin\Documents\local bot trade\bot_ban_moi\07_dashboard"
   npm run typecheck
   npm run build
   ```
   *Expected*: `tsc --noEmit` exits with 0 errors, `vite build` produces static bundle in `dist/`.

2. **File & DOM Inspection**:
   - Inspect `mau_thiet_ke/tongquan.html` vs rendered "Tổng quan" view:
     - 3-column layout: 260px (aside) | 1fr (main) | 340px (aside).
     - Heading brand: 18px mono.
     - Decision text: 56px mono with negative letter-spacing (`-0.02em`).
     - 6 KPI cards in 3x2 grid.
     - 5 metric cards in left status panel.
   - Inspect `mau_thiet_ke/chi_tiet_swap.html` vs rendered "Chi tiết swap" view:
     - 2-column layout: 1.5fr (left) | 1fr (right).
     - Left: "Mô hình chi phí" table (3 columns: Hạng mục | Giá trị | Nguồn / cách tính).
     - Right: "Giá từng nguồn" table (4 columns: Nguồn | Giá | Tuổi | Đo lúc UTC) with footer pills.
     - Right: "Ứng viên theo fee tier" table (3 columns: Fee | Bps | Pool) with "Đã chọn" badge.

3. **Runtime & Loopback Test**:
   - Launch loopback mock or `ATH-Bot.exe` serving `127.0.0.1:8787`.
   - Open browser at `http://127.0.0.1:8787` (or preview port).
   - Verify zero console errors, smooth tab switching, and accurate real-time polling updates.
