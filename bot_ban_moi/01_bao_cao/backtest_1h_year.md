# BACKTEST REPORT — ATH BOT trên 1 năm nến 1H (OKX 1H)

- **Dataset**: `C:/Users/Admin/Documents/local bot trade/build/p9/fixtures/candles_year_1h.json` — sha256 `031a37ed7a3c2af53a6976b46cfdc763ec08ab6466c5ed7fce65cec859aedfc3` (khớp ghim `ARGX_BT_EXPECT_SHA256` của lượt chạy này), source okx ETH-USDT `history-candles` **`bar=1H`**, **timeframe 1H**, 8760 nến ĐÃ ĐÓNG (closed_only), từ 2025-11-01T16:00:00Z đến 2026-11-01T15:00:00Z (UTC).
- **Đối chiếu 2 nguồn** (meta của fixture): kraken `https://api.kraken.com/0/public/OHLC?pair=ETHUSDT&interval=60` — khớp 720 bucket trên phần trùng nhau, lệch |close| trung bình 2.60 bps · max 24.67 bps (khớp theo bucket 3600000 ms).
- **Đường chạy**: mỗi chu kỳ đi ĐÚNG mã sẽ trade LIVE — `compute_features` + `classify_regime` → `cycle_runner::run_cycle` (regime gate §32-39 → lưới §28-30 → vốn §42-44 → cổng kinh tế §61 → trigger mức MUA §28) → `Pipeline` ở MODE=PAPER (cổng tiêm, **0 ký / 0 phát**, khẳng định `broadcasts == 0` tại mọi intent) → `apply_fill` khớp tại **giá CLOSE** của nến quyết định (cùng quy ước sổ ảo P9-5). KHÔNG mạng, KHÔNG ký, KHÔNG phát.
- **Cấu hình hiện hành** (`argx/.env`, CHỈ ĐỌC, parse bằng `engine::config::parse_env`): MODE=PAPER · KILL_SWITCH=false · MIN_ORDER_USD=3.00 · MIN_VIABLE_CAPITAL_USD=3.00 · LIVE_NOTIONAL_CAP_USD=25.00 · MIN_NET_PROFIT_BPS=30.00 · COST_SAFETY_MULT=1.50 · EXIT_COST_MARGIN_BPS=10.00 · GRID_ATR_MULT=0.80 · MIN_SPACING_BPS=110.00 · MAX_SPACING_BPS=400.00 · RECENTER 2.50·60.00ph · STOP 2.50·300.00·800.00 bps · MAX_HOLD_HOURS=96.00h · TRAIL 2.50 · RISK 300.00/500.00/1200.00/1800.00/3·12.00h.
- **Chi phí tất định** (thay quote/gas thật vì dataset đóng băng — cùng họ tham số harness P9-5 đã so vi sai với oracle TS): ETH=2400 USD, gas 20 gwei, quote 96 318 units, pool fee 500 (5 bps), impact 1 bps, approval 46 000 units amortize theo SETUP_AMORTIZATION_TRADES; entry_quote_cost = 1 + 5/2 = 3.5 bps. Gas bps tuyến tính theo giá ETH → sai số vài bps trên `required_target_bps`, không đổi kết luận.
- **Warm-up**: chu kỳ 0–399 (< 400 nến đóng, §100/§5148) ⇒ HOLD `DATA_INSUFFICIENT` — quyết định ĐÚNG của engine, không phải lỗi backtest. Từ chu kỳ 399 (nến thứ 400 — 2025-11-18T07:00:00Z UTC) tới hết kỳ là **8361 chu kỳ CÓ QUYẾT ĐỊNH** (≈ 348 ngày dữ liệu 1H) — chỉ phần này mới đo được hành vi bot; đề bài "1 năm khung 1H" = 8760 nến (348 ngày × 24) — 400 nến đầu bị nuốt vào warm-up (khớp `warmup_note` của fixture).

## 1. Trả lời nhanh

**Có ENTRY ở các kịch bản vốn đủ sàn**; kịch bản dưới sàn bị cổng vốn chặn TOÀN BỘ kỳ. Tóm tắt:

- **V0.25 — vốn 0.25 USD**: 0 lệnh — chặn chính: cổng VỐN `CAPITAL_TOO_LOW` (§42-44: vốn < MIN_ORDER_USD).
- **V3.25 — vốn 3.25 USD**: 33 ENTRY / 33 EXIT (20 win / 13 loss) — PnL gộp trung bình -69.63 bps/lệnh · **PnL ròng trung bình -115.76 bps/lệnh — TỔNG RÒNG -1.2415 USD (-38.20% so với vốn; gross: -0.7468 USD / -22.98%)** · MaxDD NET 5025.40 bps / 1.7117 USD (gross: 4066.03 bps / 1.3934 USD) · vốn cuối NET 2.0085 USD (gross: 2.5032 USD).
- **V4 — vốn 4 USD**: 181 ENTRY / 180 EXIT (123 win / 57 loss) — PnL gộp trung bình 3.82 bps/lệnh · **PnL ròng trung bình -36.85 bps/lệnh — TỔNG RÒNG -2.6439 USD (-66.10% so với vốn; gross: 0.2904 USD / 7.26%)** · MaxDD NET 8227.31 bps / 3.7460 USD (gross: 5731.81 bps / 2.7252 USD) · vốn cuối NET 1.3561 USD (gross: 4.2904 USD) · **1 vị thế VẪN MỞ cuối kỳ** (nến dữ liệu hết trước khi có tín hiệu thoát — vốn cuối là mark-to-market theo close cuối, trừ phí ENTRY đã trừ tại fill).
- **V25 — vốn 25 USD**: 205 ENTRY / 204 EXIT (148 win / 56 loss) — PnL gộp trung bình 14.31 bps/lệnh · **PnL ròng trung bình -6.47 bps/lệnh — TỔNG RÒNG -3.2174 USD (-12.87% so với vốn; gross: 7.3975 USD / 29.59%)** · MaxDD NET 5051.72 bps / 14.6065 USD (gross: 4342.78 bps / 13.3073 USD) · vốn cuối NET 21.7826 USD (gross: 32.3975 USD) · **1 vị thế VẪN MỞ cuối kỳ** (nến dữ liệu hết trước khi có tín hiệu thoát — vốn cuối là mark-to-market theo close cuối, trừ phí ENTRY đã trừ tại fill).
- **V100 — vốn 100 USD**: 205 ENTRY / 204 EXIT (148 win / 56 loss) — PnL gộp trung bình 14.31 bps/lệnh · **PnL ròng trung bình -6.47 bps/lệnh — TỔNG RÒNG -3.2174 USD (-3.22% so với vốn; gross: 7.3975 USD / 7.40%)** · MaxDD NET 1405.63 bps / 14.6065 USD (gross: 1259.66 bps / 13.3073 USD) · vốn cuối NET 96.7826 USD (gross: 107.3975 USD) · **1 vị thế VẪN MỞ cuối kỳ** (nến dữ liệu hết trước khi có tín hiệu thoát — vốn cuối là mark-to-market theo close cuối, trừ phí ENTRY đã trừ tại fill).
- **WHAT-IF — vốn 100 / trần lệnh 100 USD (KHÔNG phải config hiện hành)**: 205 ENTRY / 204 EXIT (148 win / 56 loss) — PnL gộp trung bình 14.31 bps/lệnh · **PnL ròng trung bình -3.63 bps/lệnh — TỔNG RÒNG -7.0611 USD (-7.06% so với vốn; gross: 29.5900 USD / 29.59%)** · MaxDD NET 4949.60 bps / 57.7159 USD (gross: 4342.78 bps / 53.2292 USD) · vốn cuối NET 92.9389 USD (gross: 129.5900 USD) · **1 vị thế VẪN MỞ cuối kỳ** (nến dữ liệu hết trước khi có tín hiệu thoát — vốn cuối là mark-to-market theo close cuối, trừ phí ENTRY đã trừ tại fill).

## 2. Tổng hợp theo kịch bản vốn (MỌI số "% so với vốn" là NET — gross ghi rõ trong tên cột)

| Kịch bản | Vốn USD | Cỡ lệnh sẽ dùng | required bps | ENTRY | EXIT | Win | Loss | Win rate | PnL gộp USD (gross) | PnL gộp bps/lệnh | PnL ròng bps/lệnh | pnl_net_usd_total | % so vốn (NET) | final_equity_net_usd | final_equity_gross_usd | max_dd_net_bps | max_dd_net_usd | max_dd_gross_bps |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| V0.25 — vốn 0.25 USD | 0.25 | 3.00 | 102.84 | 0 | 0 | 0 | 0 | — | 0.0000 | 0.00 | 0.00 | 0.0000 | 0.00 | 0.2500 | 0.2500 | 0.00 | 0.0000 | 0.00 |
| V3.25 — vốn 3.25 USD | 3.25 | 3.25 | 99.20 | 33 | 33 | 20 | 13 | 60.6% | -0.7468 | -69.63 | -115.76 | -1.2415 | -38.20 | 2.0085 | 2.5032 | 5025.40 | 1.7117 | 4066.03 |
| V4 — vốn 4 USD | 4.00 | 4.00 | 91.00 | 181 | 180 | 123 | 57 | 68.3% | 0.2748 | 3.82 | -36.85 | -2.6439 | -66.10 | 1.3561 | 4.2904 | 8227.31 | 3.7460 | 5731.81 |
| V25 — vốn 25 USD | 25.00 | 25.00 | 61.18 | 205 | 204 | 148 | 56 | 72.5% | 7.3001 | 14.31 | -6.47 | -3.2174 | -12.87 | 21.7826 | 32.3975 | 5051.72 | 14.6065 | 4342.78 |
| V100 — vốn 100 USD | 100.00 | 25.00 | 61.18 | 205 | 204 | 148 | 56 | 72.5% | 7.3001 | 14.31 | -6.47 | -3.2174 | -3.22 | 96.7826 | 107.3975 | 1405.63 | 14.6065 | 1259.66 |
| WHAT-IF — vốn 100 / trần lệnh 100 USD (KHÔNG phải config hiện hành) | 100.00 | 100.00 | 56.92 | 205 | 204 | 148 | 56 | 72.5% | 29.2003 | 14.31 | -3.63 | -7.0611 | -7.06 | 92.9389 | 129.5900 | 4949.60 | 57.7159 | 4342.78 |

Ghi chú: `Cỡ lệnh sẽ dùng` = min(max(min(vốn, trần), MIN_ORDER), trần) — với vốn dưới sàn, cổng vốn §42-44 chặn TRƯỚC cổng kinh tế nên mã lý do là `CAPITAL_TOO_LOW`; `required bps` khi đó là what-if tính tại sàn lệnh (cùng quy ước bảng chi phí của api: notional = MIN_ORDER_USD). `pnl_net_usd_total` = final_equity_net − vốn trên đường vốn NET (phí §61 trừ TẠI FILL, gồm cả vị thế đang mở theo close cuối); gross chỉ để đối chiếu.

**Dòng WHAT-IF** (`WHAT-IF(100/100)`): chỉ truyền tham số trần lệnh **100.00 USD** vào HARNESS cho riêng dòng đó — `argx/.env` KHÔNG bị sửa (LIVE_NOTIONAL_CAP_USD hiện hành vẫn 25.00). Mục đích (đề bài mục 4): trả lời câu hỏi *"nếu cho phép lệnh to hơn — vốn 100.00 không bị kẹp ở trần 25.00 — thì cổng kinh tế §61 mở/đóng thế nào"* (required bps giảm theo cỡ lệnh vì chi phí vòng tính theo bps nhỏ dần khi notional lớn). Đây là WHAT-IF, KHÔNG phải config hiện hành.

**Trả lời thẳng — "vốn 100.00 đô thì sao?"** (V25 → V100, trần `.env` giữ 25.00 USD):

- **KHÔNG ĐỔI** — `LIVE_NOTIONAL_CAP_USD=25.00` kẹp cỡ lệnh ở **25.00 USD** (`min(max(min(vốn, trần), MIN_ORDER), trần)`), nên lưới/BUY LEVEL, required (**61.18 bps**), số lệnh (**205 ENTRY / 204 EXIT**, cùng NGÀY vào/ra), win rate (**72.5%**) và PnL ròng (**-6.47 bps/lệnh**) đều GIỐNG HẾT V25 — thêm vốn KHÔNG mua thêm lệnh, phần vốn dư chỉ nằm chờ (PnL gộp tổng vẫn 7.3001 USD).

- **ĐỔI** — chỉ quy mô % trên nền vốn lớn: MaxDD NET 5051.72 bps → 1405.63 bps (gross: 4342.78 → 1259.66 bps; MaxDD NET USD 14.6065 → 14.6065 USD), vốn cuối NET 21.7826 → 96.7826 USD (gross: 32.3975 → 107.3975 USD).

- Muốn **lệnh to hơn** thì phải nâng TRẦN (không phải thêm vốn): dòng WHAT-IF trần 100.00 USD cho required giảm 61.18 → 56.92 bps và mọi số PnL/MaxDD tính trên lệnh 100.00 USD (xem dòng WHAT-IF ở bảng trên).

## 2b. PHÍ ĂN BAO NHIÊU — gross vs round-trip vs net (mỗi lệnh)

Ba số CẠNH NHAU trên cùng một lệnh: **gross bps** (biên độ giá bot bắt được) − **round-trip bps** (chi phí §61: phí pool + impact + gas chiều vào/ra + khấu hao approval, tại notional của lệnh — `economics.rs`) = **net bps**. Net > 0 mới là bot THẮNG được phí.

| Kịch bản | Lệnh đã đóng | gross bps/lệnh | round-trip bps/lệnh | net bps/lệnh | Σ phí đã trừ USD (mọi fill) | Σ PnL ròng USD (lệnh đã đóng) | Kết luận |
|---|---|---|---|---|---|---|---|
| V0.25 | 0 | — | — | — | 0.0000 | -0.0000 | — (không có lệnh) |
| V3.25 | 33 | -69.63 | 46.13 | -115.76 | 0.4947 | -1.2415 | **THUA phí** (net ≤ 0) |
| V4 | 180 | 3.82 | 40.67 | -36.85 | 2.9344 | -2.6533 | **THUA phí** (net ≤ 0) |
| V25 | 204 | 14.31 | 20.79 | -6.47 | 10.6149 | -3.3013 | **THUA phí** (net ≤ 0) |
| V100 | 204 | 14.31 | 20.79 | -6.47 | 10.6149 | -3.3013 | **THUA phí** (net ≤ 0) |
| WHAT-IF(100/100) | 204 | 14.31 | 17.95 | -3.63 | 36.6512 | -7.4110 | **THUA phí** (net ≤ 0) |

`Σ phí đã trừ USD (mọi fill)` gồm cả phí ENTRY của vị thế VẪN MỞ cuối kỳ (phí EXIT của lệnh đó chưa phát sinh — 0 USD); chênh lệch gross−net của vốn cuối ĐÚNG bằng số này.
- **Đọc nhanh (V25)**: gross 14.31 bps/lệnh vs round-trip 20.79 bps/lệnh ⇒ net -6.47 bps/lệnh — bot **THUA phí** trung bình 6.47 bps/lệnh; trên 204 lệnh đã đóng Σ PnL ròng -3.3013 USD; vốn cuối NET 21.7826 USD (-12.87% so với vốn; gross 32.3975 USD) — chênh gross−net 10.6149 USD ĐÚNG bằng Σ phí đã trừ tại fill.

## 3. Kịch bản chính — V0.25 — vốn 0.25 USD

### 3.1 Mọi ENTRY

_Không có lệnh ENTRY nào trong toàn kỳ._

### 3.2 Mọi EXIT

_Không có lệnh THOÁT nào (không có vị thế nào được mở)._

### 3.3 Histogram lý do §108 toàn kỳ (8760 chu kỳ)

```
CAPITAL_TOO_LOW × 8343 · DATA_INSUFFICIENT × 399 · REGIME_BLOCKED × 18
```

### 3.5 V3.25 — vốn 3.25 USD — required 99.20 bps (đối chiếu cổng kinh tế §61)

Mọi ENTRY:

| # | Chu kỳ (i) | Thời điểm (UTC) | Giá vào | Loại | Lý do §108 | orderUsd | BUY LEVEL | spacing bps | required bps | Regime | pipeline |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | c399 | 2025-11-18T07:00:00Z | 3024.33 | ENTRY | ENTRY_READY | 3.25 | 3124.45 | 137.99 | 99.20 | sideways | true |
| 2 | c431 | 2025-11-19T15:00:00Z | 2973.32 | ENTRY | ENTRY_READY | 3.25 | 3072.15 | 124.08 | 99.20 | sideways | true |
| 3 | c458 | 2025-11-20T18:00:00Z | 2813.52 | ENTRY | ENTRY_READY | 3.25 | 3016.76 | 135.27 | 99.20 | sideways | true |
| 4 | c462 | 2025-11-20T22:00:00Z | 2886.46 | ENTRY | ENTRY_READY | 3.25 | 3008.39 | 132.58 | 99.20 | sideways | true |
| 5 | c472 | 2025-11-21T08:00:00Z | 2738.25 | ENTRY | ENTRY_READY | 3.25 | 2982.43 | 157.74 | 99.20 | sideways | true |
| 6 | c1104 | 2025-12-17T16:00:00Z | 2864.27 | ENTRY | ENTRY_READY | 3.25 | 2956.20 | 121.22 | 99.20 | sideways | true |
| 7 | c1947 | 2026-01-21T19:00:00Z | 3055.45 | ENTRY | ENTRY_READY | 3.25 | 3163.96 | 124.14 | 99.20 | sideways | true |
| 8 | c2162 | 2026-01-30T18:00:00Z | 2741.09 | ENTRY | ENTRY_READY | 3.25 | 2900.96 | 121.30 | 99.20 | sideways | true |
| 9 | c2197 | 2026-02-01T05:00:00Z | 2430.91 | ENTRY | ENTRY_READY | 3.25 | 2704.28 | 137.51 | 99.20 | sideways | true |
| 10 | c2209 | 2026-02-01T17:00:00Z | 2314.63 | ENTRY | ENTRY_READY | 3.25 | 2678.85 | 153.28 | 99.20 | sideways | true |
| 11 | c2211 | 2026-02-01T19:00:00Z | 2320.62 | ENTRY | ENTRY_READY | 3.25 | 2668.53 | 159.07 | 99.20 | sideways | true |
| 12 | c2232 | 2026-02-02T16:00:00Z | 2358.99 | ENTRY | ENTRY_READY | 3.25 | 2424.19 | 177.92 | 99.20 | sideways | true |
| 13 | c2255 | 2026-02-03T15:00:00Z | 2303.32 | ENTRY | ENTRY_READY | 3.25 | 2334.35 | 133.94 | 99.20 | sideways | true |
| 14 | c2259 | 2026-02-03T19:00:00Z | 2205.75 | ENTRY | ENTRY_READY | 3.25 | 2310.42 | 180.99 | 99.20 | sideways | true |
| 15 | c2261 | 2026-02-03T21:00:00Z | 2283.99 | ENTRY | ENTRY_READY | 3.25 | 2305.65 | 201.67 | 99.20 | sideways | true |
| 16 | c2279 | 2026-02-04T15:00:00Z | 2151.96 | ENTRY | ENTRY_READY | 3.25 | 2276.61 | 160.60 | 99.20 | sideways | true |
| 17 | c2284 | 2026-02-04T20:00:00Z | 2172.25 | ENTRY | ENTRY_READY | 3.25 | 2258.98 | 182.30 | 99.20 | sideways | true |
| 18 | c2304 | 2026-02-05T16:00:00Z | 1998.70 | ENTRY | ENTRY_READY | 3.25 | 2215.12 | 218.38 | 99.20 | sideways | true |
| 19 | c2312 | 2026-02-06T00:00:00Z | 1870.90 | ENTRY | ENTRY_READY | 3.25 | 2177.85 | 292.26 | 99.20 | sideways | true |
| 20 | c2314 | 2026-02-06T02:00:00Z | 1907.60 | ENTRY | ENTRY_READY | 3.25 | 2178.17 | 283.74 | 99.20 | sideways | true |
| 21 | c2327 | 2026-02-06T15:00:00Z | 1980.66 | ENTRY | ENTRY_READY | 3.25 | 2117.58 | 207.64 | 99.20 | sideways | true |
| 22 | c2329 | 2026-02-06T17:00:00Z | 2067.41 | ENTRY | ENTRY_READY | 3.25 | 2117.36 | 208.68 | 99.20 | sideways | true |
| 23 | c2414 | 2026-02-10T06:00:00Z | 2009.40 | ENTRY | ENTRY_READY | 3.25 | 2039.20 | 125.80 | 99.20 | sideways | true |
| 24 | c2426 | 2026-02-10T18:00:00Z | 2009.36 | ENTRY | ENTRY_READY | 3.25 | 2040.64 | 118.70 | 99.20 | sideways | true |
| 25 | c2448 | 2026-02-11T16:00:00Z | 1915.32 | ENTRY | ENTRY_READY | 3.25 | 2045.75 | 122.20 | 99.20 | sideways | true |
| 26 | c2451 | 2026-02-11T19:00:00Z | 1952.29 | ENTRY | ENTRY_READY | 3.25 | 2040.88 | 119.78 | 99.20 | sideways | true |
| 27 | c2884 | 2026-03-01T20:00:00Z | 1913.92 | ENTRY | ENTRY_READY | 3.25 | 1940.25 | 127.13 | 99.20 | sideways | true |
| 28 | c5144 | 2026-06-04T00:00:00Z | 1793.90 | ENTRY | ENTRY_READY | 3.25 | 1958.35 | 121.20 | 99.20 | sideways | true |
| 29 | c5173 | 2026-06-05T05:00:00Z | 1684.36 | ENTRY | ENTRY_READY | 3.25 | 1846.78 | 126.52 | 99.20 | sideways | true |
| 30 | c5183 | 2026-06-05T15:00:00Z | 1582.99 | ENTRY | ENTRY_READY | 3.25 | 1806.57 | 155.92 | 99.20 | sideways | true |
| 31 | c5185 | 2026-06-05T17:00:00Z | 1594.05 | ENTRY | ENTRY_READY | 3.25 | 1800.88 | 164.05 | 99.20 | sideways | true |
| 32 | c5661 | 2026-06-25T13:00:00Z | 1538.06 | ENTRY | ENTRY_READY | 3.25 | 1652.46 | 118.59 | 99.20 | sideways | true |
| 33 | c5663 | 2026-06-25T15:00:00Z | 1569.99 | ENTRY | ENTRY_READY | 3.25 | 1648.63 | 129.56 | 99.20 | sideways | true |

Mọi EXIT:

| # | Vào tại c | Thời điểm vào (UTC) | Giá vào | orderUsd | Thoát tại c | Thời điểm thoát (UTC) | Giá thoát | Lý do thoát §108 | Giữ (nến) | PnL gộp bps | PnL gộp USD | PnL ròng bps | PnL ròng USD |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | c399 | 2025-11-18T07:00:00Z | 3024.33 | 3.25 | c407 | 2025-11-18T15:00:00Z | 3106.83 | TARGET_HIT | 8 | 272.79 | 0.0887 | 226.66 | 0.0737 |
| 2 | c431 | 2025-11-19T15:00:00Z | 2973.32 | 3.25 | c457 | 2025-11-20T17:00:00Z | 2833.85 | STOP_ATR | 26 | -469.07 | -0.1524 | -515.20 | -0.1674 |
| 3 | c458 | 2025-11-20T18:00:00Z | 2813.52 | 3.25 | c461 | 2025-11-20T21:00:00Z | 2879.87 | TARGET_HIT | 3 | 235.83 | 0.0766 | 189.70 | 0.0617 |
| 4 | c462 | 2025-11-20T22:00:00Z | 2886.46 | 3.25 | c471 | 2025-11-21T07:00:00Z | 2720.56 | STOP_ATR | 9 | -574.75 | -0.1868 | -620.88 | -0.2018 |
| 5 | c472 | 2025-11-21T08:00:00Z | 2738.25 | 3.25 | c510 | 2025-11-22T22:00:00Z | 2789.42 | TARGET_HIT | 38 | 186.87 | 0.0607 | 140.74 | 0.0457 |
| 6 | c1104 | 2025-12-17T16:00:00Z | 2864.27 | 3.25 | c1200 | 2025-12-21T16:00:00Z | 2986.13 | TIME_STOP | 96 | 425.45 | 0.1383 | 379.32 | 0.1233 |
| 7 | c1947 | 2026-01-21T19:00:00Z | 3055.45 | 3.25 | c1966 | 2026-01-22T14:00:00Z | 2940.88 | STOP_ATR | 19 | -374.97 | -0.1219 | -421.10 | -0.1369 |
| 8 | c2162 | 2026-01-30T18:00:00Z | 2741.09 | 3.25 | c2176 | 2026-01-31T08:00:00Z | 2644.05 | STOP_ATR | 14 | -354.02 | -0.1151 | -400.15 | -0.1300 |
| 9 | c2197 | 2026-02-01T05:00:00Z | 2430.91 | 3.25 | c2208 | 2026-02-01T16:00:00Z | 2304.40 | STOP_ATR | 11 | -520.42 | -0.1691 | -566.55 | -0.1841 |
| 10 | c2209 | 2026-02-01T17:00:00Z | 2314.63 | 3.25 | c2210 | 2026-02-01T18:00:00Z | 2351.20 | TARGET_HIT | 1 | 158.00 | 0.0513 | 111.86 | 0.0364 |
| 11 | c2211 | 2026-02-01T19:00:00Z | 2320.62 | 3.25 | c2231 | 2026-02-02T15:00:00Z | 2372.66 | TARGET_HIT | 20 | 224.25 | 0.0729 | 178.12 | 0.0579 |
| 12 | c2232 | 2026-02-02T16:00:00Z | 2358.99 | 3.25 | c2254 | 2026-02-03T14:00:00Z | 2257.17 | STOP_ATR | 22 | -431.63 | -0.1403 | -477.76 | -0.1553 |
| 13 | c2255 | 2026-02-03T15:00:00Z | 2303.32 | 3.25 | c2258 | 2026-02-03T18:00:00Z | 2120.66 | STOP_ATR | 3 | -793.03 | -0.2577 | -839.16 | -0.2727 |
| 14 | c2259 | 2026-02-03T19:00:00Z | 2205.75 | 3.25 | c2260 | 2026-02-03T20:00:00Z | 2299.56 | TARGET_HIT | 1 | 425.30 | 0.1382 | 379.17 | 0.1232 |
| 15 | c2261 | 2026-02-03T21:00:00Z | 2283.99 | 3.25 | c2278 | 2026-02-04T14:00:00Z | 2172.06 | STOP_ATR | 17 | -490.06 | -0.1593 | -536.19 | -0.1743 |
| 16 | c2279 | 2026-02-04T15:00:00Z | 2151.96 | 3.25 | c2283 | 2026-02-04T19:00:00Z | 2188.46 | TARGET_HIT | 4 | 169.61 | 0.0551 | 123.48 | 0.0401 |
| 17 | c2284 | 2026-02-04T20:00:00Z | 2172.25 | 3.25 | c2303 | 2026-02-05T15:00:00Z | 1961.00 | STOP_ATR | 19 | -972.49 | -0.3161 | -1018.62 | -0.3311 |
| 18 | c2304 | 2026-02-05T16:00:00Z | 1998.70 | 3.25 | c2311 | 2026-02-05T23:00:00Z | 1826.71 | STOP_ATR | 7 | -860.51 | -0.2797 | -906.64 | -0.2947 |
| 19 | c2312 | 2026-02-06T00:00:00Z | 1870.90 | 3.25 | c2313 | 2026-02-06T01:00:00Z | 1932.10 | TARGET_HIT | 1 | 327.12 | 0.1063 | 280.99 | 0.0913 |
| 20 | c2314 | 2026-02-06T02:00:00Z | 1907.60 | 3.25 | c2326 | 2026-02-06T14:00:00Z | 1979.00 | TARGET_HIT | 12 | 374.29 | 0.1216 | 328.16 | 0.1067 |
| 21 | c2327 | 2026-02-06T15:00:00Z | 1980.66 | 3.25 | c2328 | 2026-02-06T16:00:00Z | 2036.31 | TARGET_HIT | 1 | 280.97 | 0.0913 | 234.84 | 0.0763 |
| 22 | c2329 | 2026-02-06T17:00:00Z | 2067.41 | 3.25 | c2368 | 2026-02-08T08:00:00Z | 2115.80 | TARGET_HIT | 39 | 234.06 | 0.0761 | 187.93 | 0.0611 |
| 23 | c2414 | 2026-02-10T06:00:00Z | 2009.40 | 3.25 | c2425 | 2026-02-10T17:00:00Z | 2040.51 | TARGET_HIT | 11 | 154.82 | 0.0503 | 108.69 | 0.0353 |
| 24 | c2426 | 2026-02-10T18:00:00Z | 2009.36 | 3.25 | c2441 | 2026-02-11T09:00:00Z | 1946.96 | STOP_ATR | 15 | -310.55 | -0.1009 | -356.68 | -0.1159 |
| 25 | c2448 | 2026-02-11T16:00:00Z | 1915.32 | 3.25 | c2450 | 2026-02-11T18:00:00Z | 1944.17 | TARGET_HIT | 2 | 150.63 | 0.0490 | 104.50 | 0.0340 |
| 26 | c2451 | 2026-02-11T19:00:00Z | 1952.29 | 3.25 | c2465 | 2026-02-12T09:00:00Z | 1982.36 | TARGET_HIT | 14 | 154.02 | 0.0501 | 107.89 | 0.0351 |
| 27 | c2884 | 2026-03-01T20:00:00Z | 1913.92 | 3.25 | c2887 | 2026-03-01T23:00:00Z | 1939.68 | TARGET_HIT | 3 | 134.59 | 0.0437 | 88.46 | 0.0288 |
| 28 | c5144 | 2026-06-04T00:00:00Z | 1793.90 | 3.25 | c5170 | 2026-06-05T02:00:00Z | 1730.38 | STOP_ATR | 26 | -354.09 | -0.1151 | -400.22 | -0.1301 |
| 29 | c5173 | 2026-06-05T05:00:00Z | 1684.36 | 3.25 | c5182 | 2026-06-05T14:00:00Z | 1600.49 | STOP_ATR | 9 | -497.93 | -0.1618 | -544.06 | -0.1768 |
| 30 | c5183 | 2026-06-05T15:00:00Z | 1582.99 | 3.25 | c5184 | 2026-06-05T16:00:00Z | 1608.40 | TARGET_HIT | 1 | 160.52 | 0.0522 | 114.39 | 0.0372 |
| 31 | c5185 | 2026-06-05T17:00:00Z | 1594.05 | 3.25 | c5224 | 2026-06-07T08:00:00Z | 1641.62 | TARGET_HIT | 39 | 298.42 | 0.0970 | 252.29 | 0.0820 |
| 32 | c5661 | 2026-06-25T13:00:00Z | 1538.06 | 3.25 | c5662 | 2026-06-25T14:00:00Z | 1568.34 | TARGET_HIT | 1 | 196.87 | 0.0640 | 150.74 | 0.0490 |
| 33 | c5663 | 2026-06-25T15:00:00Z | 1569.99 | 3.25 | c5709 | 2026-06-27T13:00:00Z | 1592.17 | TARGET_HIT | 46 | 141.27 | 0.0459 | 95.14 | 0.0309 |

Intent bị pipeline từ chối:

- c412: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 118 bps
- c413: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 116 bps
- c414: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 113 bps
- c415: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c416: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c417: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c418: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c419: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c420: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c421: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 111 bps
- c422: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c423: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c424: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c425: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c426: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c427: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c428: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c429: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c430: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c439: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 133 bps, kế hoạch 124 bps
- c440: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 133 bps, kế hoạch 124 bps
- c441: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 133 bps, kế hoạch 124 bps
- c442: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 133 bps, kế hoạch 124 bps
- c443: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 133 bps, kế hoạch 124 bps
- c444: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 133 bps, kế hoạch 124 bps
- c445: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 133 bps, kế hoạch 124 bps
- c446: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 133 bps, kế hoạch 124 bps
- c447: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 133 bps, kế hoạch 124 bps
- c448: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 133 bps, kế hoạch 124 bps
- c449: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 133 bps, kế hoạch 124 bps
- c450: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 133 bps, kế hoạch 124 bps
- c451: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 133 bps, kế hoạch 124 bps
- c452: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 133 bps, kế hoạch 124 bps
- c511: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c512: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c704: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c705: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c706: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c707: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c708: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c709: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c710: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c711: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c712: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c713: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c714: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c715: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c716: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c717: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c718: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c719: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c720: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c721: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c722: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c723: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c724: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c725: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c726: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c727: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c728: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c729: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c730: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c731: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c732: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c733: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c734: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c735: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c736: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c737: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c738: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c739: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c740: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c741: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c742: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c748: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c818: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c820: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 111 bps
- c821: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c823: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c824: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c832: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c862: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c983: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c984: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c985: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c986: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c987: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c988: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c989: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c990: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c991: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c992: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c993: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c994: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c995: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c996: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c997: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c998: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c999: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1000: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1001: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1002: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1003: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1004: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1005: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1006: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1007: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1008: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1009: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1010: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1011: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1012: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1013: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1014: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1015: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1016: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1017: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1018: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1019: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1020: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1021: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1022: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1023: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1024: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1025: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1026: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1027: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1028: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1029: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1030: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1031: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1033: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1036: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1037: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1038: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1039: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1040: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1054: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1055: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1056: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1057: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1058: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1059: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1060: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1061: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1062: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1063: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1064: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1065: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1066: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1067: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1068: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1069: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1070: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1071: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1072: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1073: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1074: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1075: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1076: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1077: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1078: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1079: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1080: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1081: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1082: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1083: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1084: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1085: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1086: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1087: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1088: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1089: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1090: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1091: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1092: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1093: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1094: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1095: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1096: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1097: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1098: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1099: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1100: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1101: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1102: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1103: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1125: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1126: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1127: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1128: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1139: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1140: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1141: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1142: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1143: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1144: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1145: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1146: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1147: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1148: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1149: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1150: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1151: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1152: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1153: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1154: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1155: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1156: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1157: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1158: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1159: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1160: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1161: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1162: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1163: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1164: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1165: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1166: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1167: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1168: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1169: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1170: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1171: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1172: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1173: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1174: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1175: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1176: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1177: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1178: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1179: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1180: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1181: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1182: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1183: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1184: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1185: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1186: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1187: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1188: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1189: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1190: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1191: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1192: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1193: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1194: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1195: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1196: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1197: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1198: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1199: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 130 bps, kế hoạch 121 bps
- c1245: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1246: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1247: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1249: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1251: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1258: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1259: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1260: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1261: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1262: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1263: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1264: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1265: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1266: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1267: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1268: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1269: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1270: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1271: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1272: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1273: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1274: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1275: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1276: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1280: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1284: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1285: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1286: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1288: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1289: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1290: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1291: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1292: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1293: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1302: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1303: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1304: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1305: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1318: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1319: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1320: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1321: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1322: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1323: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1325: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1327: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1328: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1329: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1330: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1332: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1334: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1622: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1623: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1624: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1625: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1626: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1627: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1628: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1629: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1630: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1631: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1632: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1633: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1634: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1635: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1636: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1637: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1638: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1639: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1640: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1641: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1642: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1643: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1644: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1645: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1646: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1647: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1648: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1649: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1650: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1651: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1652: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1653: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1654: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1655: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1656: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1657: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1658: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1659: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1660: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1661: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1662: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1663: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1664: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1665: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1666: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1667: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1668: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1669: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1670: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1671: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1672: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1823: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1880: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1881: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1882: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1883: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1884: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1885: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1886: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1887: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1888: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1889: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1890: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1891: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1892: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1893: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1894: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1895: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1896: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1897: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1898: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1899: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1900: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1901: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1902: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1903: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1904: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1905: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1906: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1907: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1908: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1909: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1910: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1911: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1912: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1913: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1914: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1915: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1916: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1917: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1918: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1919: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1920: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1921: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1922: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1923: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1924: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1925: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1926: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1931: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1932: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1933: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1934: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1935: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1936: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1937: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1938: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1939: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1940: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1941: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1942: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1943: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1944: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1945: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1946: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1967: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1968: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1969: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1970: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1971: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1972: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1973: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1974: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1975: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1976: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1977: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1978: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1979: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1981: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1982: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1983: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1984: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1985: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1986: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1987: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1988: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1989: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1990: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1991: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1992: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1995: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1996: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1997: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1998: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1999: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2000: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2001: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2002: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2003: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2004: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2005: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2006: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2040: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2041: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2042: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2043: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2044: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2045: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2046: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2047: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2048: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2049: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2050: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2051: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2052: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2053: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2054: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2055: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2056: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2057: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2058: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2059: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2060: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2061: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2062: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2063: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2064: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2065: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2067: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2068: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2072: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2080: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2081: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2082: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2083: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2084: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2085: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2086: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2134: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2135: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2136: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2137: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2138: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2139: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2140: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2141: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2142: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2143: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2144: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2145: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2146: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 111 bps
- c2147: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2148: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2149: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2150: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2151: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2152: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2153: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2154: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2155: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2156: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2157: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2158: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2159: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2160: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2161: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2177: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2178: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2179: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2180: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2181: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2182: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 112 bps
- c2183: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 111 bps
- c2369: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 112 bps
- c2370: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 112 bps
- c2371: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 114 bps
- c2372: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 111 bps
- c2373: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2374: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2375: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2393: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2394: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 113 bps
- c2395: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2396: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2397: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2442: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2443: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2444: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2445: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2446: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2447: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 116 bps
- c2466: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2467: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2468: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2469: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2470: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2471: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2472: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2473: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2474: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2475: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2476: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2477: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2478: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2479: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2480: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2481: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2482: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2483: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2484: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2485: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2486: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2487: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2546: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2547: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2548: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2549: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2551: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2553: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2554: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2555: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2557: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2558: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2567: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2586: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2590: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2593: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2618: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2619: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2620: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2621: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2622: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2623: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2624: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2625: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2626: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2633: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2634: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2635: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2636: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2637: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2638: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2639: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2640: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2641: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2642: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2643: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2644: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2645: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2646: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2647: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2648: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2649: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2650: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2651: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2652: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2653: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2654: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2655: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2656: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2657: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2658: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2659: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2660: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2661: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2662: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2663: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2665: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2667: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2672: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2673: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2674: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2675: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2676: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2677: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2678: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2679: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2713: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2714: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2715: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2716: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2720: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2721: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2722: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2723: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2724: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2725: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2726: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2727: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2728: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2729: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2730: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2731: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2732: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2733: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2734: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2735: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2736: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2737: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2738: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2739: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2740: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2741: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2742: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2743: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2744: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2745: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2746: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2747: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2748: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2749: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2750: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2751: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2752: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2753: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2754: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2755: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2756: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2757: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2758: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2759: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2760: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2761: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2762: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2763: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2764: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2765: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2766: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2767: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2768: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2769: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2770: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2773: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2774: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2775: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2846: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2847: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2848: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2849: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2850: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2851: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2852: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2854: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2855: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2895: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 118 bps
- c2900: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2901: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2998: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c2999: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3000: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3001: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3002: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3003: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3004: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3005: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3006: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3007: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3008: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3009: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3010: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3011: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3012: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3013: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3014: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3015: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3016: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3017: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3018: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3019: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3020: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3021: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3022: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3023: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3024: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3025: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3026: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3027: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3028: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3029: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3030: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3031: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3032: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3033: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3034: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3035: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3036: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3037: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3038: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3039: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3040: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3041: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3042: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3043: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3044: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3045: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3046: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3047: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3048: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3049: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3050: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3052: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3053: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3054: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3055: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3056: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3057: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3058: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3284: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3285: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3286: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3287: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3288: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3289: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3290: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3291: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3292: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3293: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3294: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3295: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3296: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3297: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3298: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3299: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3300: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3301: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3302: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3303: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3304: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3305: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3306: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3307: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3308: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3309: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3310: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3311: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3312: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3313: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3314: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3315: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3316: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3317: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3318: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3319: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3320: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3321: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3322: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3323: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3324: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3325: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3326: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3327: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3328: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3329: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3330: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3331: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3332: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3333: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3334: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3335: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3336: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3337: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3338: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3339: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3340: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3341: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3342: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3343: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3344: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3345: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3346: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3347: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3348: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3349: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3350: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3358: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3360: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3361: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3362: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3363: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3367: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3368: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3369: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3370: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3371: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3372: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3373: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3374: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3375: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3376: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3377: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3378: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3379: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3380: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3381: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3382: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3383: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3384: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3385: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3386: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3387: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3388: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3389: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3390: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3391: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3392: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3393: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3394: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3395: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3396: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3397: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3398: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3399: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3400: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3401: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3402: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3432: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3433: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3434: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3435: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3469: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3470: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3471: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3472: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3473: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3474: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3475: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3476: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3477: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3478: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3479: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3480: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3481: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3482: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3483: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3484: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3485: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3486: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3487: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3488: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3489: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3490: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3491: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3492: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3493: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3494: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3495: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3496: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3497: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3498: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3499: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3500: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3501: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3502: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3503: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3504: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3505: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3506: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3507: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3508: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3509: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3510: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3511: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3512: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3513: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3514: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3515: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3516: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3517: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3518: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3519: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3520: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3521: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3522: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3523: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3524: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3525: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3526: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3527: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3528: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3529: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3530: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3531: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3532: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3533: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3534: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3535: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3536: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3537: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3538: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3539: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3540: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3541: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3542: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3543: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3544: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3545: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3546: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3548: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3549: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3550: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3551: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3552: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3558: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3559: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3643: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3644: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3716: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3882: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3884: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3885: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3886: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3887: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3888: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3889: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3890: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3891: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3894: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3895: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3897: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3898: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3899: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3903: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3904: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3905: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3906: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c3907: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4047: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4048: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4049: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4050: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4056: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4057: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4058: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4059: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4060: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4061: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4062: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4063: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4064: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4065: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4066: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4067: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4068: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4069: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4070: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4071: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4072: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4073: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4074: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4075: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4076: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4077: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4078: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4079: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4080: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4081: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4086: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4087: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4089: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4090: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4091: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4092: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4093: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4094: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4095: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4099: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4100: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4101: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4102: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4103: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4104: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4105: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4106: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4107: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4108: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4109: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4110: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4247: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4248: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4249: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4250: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4251: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4252: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4253: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4258: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4259: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4260: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4261: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4262: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4263: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4264: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4265: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4266: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4267: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4268: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4269: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4270: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4271: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4272: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4273: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4277: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4278: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4279: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4280: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4281: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4282: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4295: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4296: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4297: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4298: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4299: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4300: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4301: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4302: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4303: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4304: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4305: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4306: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4307: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4308: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4309: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4310: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4311: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4312: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4313: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4314: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4315: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4316: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4317: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4318: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4320: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4321: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4322: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4323: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4324: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4325: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4326: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4327: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4328: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4472: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4473: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4474: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4475: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4476: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4477: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4481: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4482: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4483: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4484: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4485: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4486: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4487: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4488: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4489: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4490: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4491: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4492: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4493: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4494: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4495: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4496: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4497: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4498: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4499: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4500: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4501: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4502: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4503: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4504: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4505: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4506: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4507: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4508: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4509: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4510: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4511: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4512: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4513: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4514: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4515: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4516: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4517: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4518: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4519: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4520: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4600: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4602: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4603: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4604: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4605: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4606: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4607: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4608: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4609: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4610: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4611: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4612: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4613: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4614: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4615: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4616: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4617: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4628: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4629: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4630: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4631: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4632: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4633: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4634: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4635: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4636: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4637: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4638: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4639: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4640: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4641: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4642: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4643: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4644: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4645: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4646: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4647: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4648: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4649: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4650: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4651: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4652: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4653: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4654: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4663: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4664: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4668: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4669: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4670: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4671: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4672: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4673: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4674: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4675: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4676: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4677: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4678: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4679: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4680: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4681: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4682: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4683: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4684: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4685: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4686: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4687: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4688: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4689: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4690: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4691: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4692: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4693: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4694: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4695: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4696: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4697: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4698: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4699: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4700: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4701: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4702: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4703: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4704: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4705: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4706: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4707: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4708: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4709: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4710: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4711: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4712: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4713: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4714: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4715: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4716: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4717: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4718: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4719: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4720: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4721: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4722: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4723: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4724: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4725: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4726: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4727: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4728: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4729: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4730: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4731: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4732: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4733: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4734: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4735: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4736: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4737: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4738: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4739: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4740: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4741: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4742: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4743: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4744: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4745: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4746: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4747: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4748: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4749: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4750: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4751: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4752: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4753: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4754: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4755: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4756: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4757: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4758: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4759: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4760: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4761: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4762: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4763: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4764: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4765: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4766: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4767: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4768: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4769: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4770: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4771: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4772: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4773: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4774: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4775: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4776: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4777: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4778: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4779: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4780: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4781: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4782: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4783: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4784: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4786: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4787: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4788: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4850: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4851: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4852: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4853: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4854: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4855: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4856: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4857: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4858: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4859: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4860: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4861: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4862: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4863: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4864: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4865: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4866: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4867: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4868: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4869: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4870: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4871: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4872: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4873: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4874: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4875: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4893: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4894: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4895: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4900: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4901: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4902: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4905: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4906: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4907: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4928: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4929: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4944: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4945: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4946: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4947: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4948: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4949: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4950: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4951: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4952: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4953: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4954: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4955: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4956: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4957: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4958: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4959: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4960: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4961: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4962: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4963: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4964: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4965: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4966: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4967: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4968: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4969: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4970: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4971: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4972: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4973: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4974: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4975: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4976: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4977: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4978: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4979: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4980: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4981: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4982: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4983: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4984: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4985: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4986: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4987: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4988: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4989: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4990: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4991: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4992: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4993: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4994: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4995: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4996: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4997: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4998: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c4999: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5000: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5001: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5002: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5003: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5004: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5005: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5006: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5007: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5008: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5009: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5010: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5011: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5012: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5013: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5014: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5015: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5016: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5017: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5018: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5019: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5020: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5021: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5073: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5077: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5078: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5079: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5080: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5081: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5082: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5083: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5084: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5085: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5086: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5087: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5088: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5089: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5090: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5093: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5097: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5101: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5102: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5103: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5104: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5105: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5106: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5107: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5108: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5109: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5110: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5111: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5112: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5113: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5114: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5115: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5116: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5117: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5118: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5119: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5120: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5121: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5122: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5123: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5125: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5126: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5127: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5128: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5129: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5130: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5131: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5132: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5133: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5134: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5135: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5136: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5137: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5138: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5139: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5140: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5141: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 116 bps
- c5142: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 118 bps
- c5143: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 116 bps
- c5171: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5172: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5225: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5226: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5227: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5228: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5229: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5235: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5475: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5477: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5478: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5483: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5484: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5485: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5486: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5491: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5493: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5494: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5495: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5496: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5497: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5498: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5499: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5500: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5501: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5502: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5503: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5504: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5505: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5506: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5507: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5508: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5509: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5510: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5511: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5512: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5513: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5514: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5515: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5516: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5517: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5518: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5519: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5520: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5521: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5522: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5523: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5524: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5525: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5526: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5527: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5528: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5529: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5530: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5531: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5532: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5536: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5575: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5606: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5607: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5608: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5609: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5610: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5611: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5612: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5613: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5614: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5615: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5616: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5617: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5618: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5619: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5620: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5621: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5622: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5623: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5624: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5625: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5626: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5627: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5628: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5629: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5630: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5631: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5632: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5633: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5634: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5635: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5636: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5637: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5638: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5639: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5640: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5641: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5642: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5643: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5644: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5645: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5646: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5647: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5648: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5649: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5650: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5651: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5652: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5653: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5654: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5655: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5656: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5657: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5658: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5659: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5660: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5739: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5741: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5742: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5780: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5782: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5783: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5963: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5966: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5968: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5969: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5970: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5971: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5972: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5973: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5974: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5975: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5976: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5977: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5978: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5979: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5980: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5981: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5982: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5983: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5984: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5985: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5986: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5987: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5988: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5989: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5994: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5995: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5996: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5997: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5998: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c5999: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6000: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6001: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6002: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6003: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6004: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6005: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6006: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6092: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6093: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6096: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6097: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6098: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6099: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6100: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6101: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6102: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6181: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6182: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6183: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6184: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6185: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6186: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6187: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6188: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6189: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6190: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6191: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6192: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6193: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6195: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6196: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6197: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6198: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6199: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6200: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6201: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6202: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6203: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6204: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6205: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6206: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6207: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6209: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6210: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6211: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6212: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6213: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6214: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6215: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6216: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6337: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6338: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6339: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6341: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6342: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6343: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6344: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6345: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6346: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6347: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6348: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6349: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6354: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6355: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6356: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6357: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6358: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6359: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6360: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6361: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6362: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6363: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6364: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6365: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6366: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6367: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6368: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6369: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6370: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6371: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6372: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6373: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6374: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6375: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6376: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6377: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6378: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6379: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6380: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6381: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6382: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6383: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6384: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6525: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6526: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6527: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6528: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6529: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6530: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6531: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6532: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6533: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6534: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6535: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6536: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6537: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6538: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6539: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6540: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6541: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6542: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6543: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6544: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6545: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6546: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6547: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6548: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6549: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6550: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6551: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6552: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6553: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6554: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6555: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6556: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6557: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6558: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6559: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6560: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6561: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6571: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6572: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6573: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6574: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6588: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6590: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6591: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6592: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6593: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6594: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6595: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6596: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6608: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6766: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6767: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6768: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6769: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6770: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6771: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6772: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6773: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6774: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6775: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6776: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6777: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6778: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6779: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6780: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6781: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6782: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6783: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6784: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6785: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6786: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6787: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6788: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6789: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6790: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6791: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6792: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6793: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6794: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6795: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6796: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6797: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6798: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6799: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6800: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6801: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6802: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6803: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6804: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6805: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6806: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6807: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6808: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c6818: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7202: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7203: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7204: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7205: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7210: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7211: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7212: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7213: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7214: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7215: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7216: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7217: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7218: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7219: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7220: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7221: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7255: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7256: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7257: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7258: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7259: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7260: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7261: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7262: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7263: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7264: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7265: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7267: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7269: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7292: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7293: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7296: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7297: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7298: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7299: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7300: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7301: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7302: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7303: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7304: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7305: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7306: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7307: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7308: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7309: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7310: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7311: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7312: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7313: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7314: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7315: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7316: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7317: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7318: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7319: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7320: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7321: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7322: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7323: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7324: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7325: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7326: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7327: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7328: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7329: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7330: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7331: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7332: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7333: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7334: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7335: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7336: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7337: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7338: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7493: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7494: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7507: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7508: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7509: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7510: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7511: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7512: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7515: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7516: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7517: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7518: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7519: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7520: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7521: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7522: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7523: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7524: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7530: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7531: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7578: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7622: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7623: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7624: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7625: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7626: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7627: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7628: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7629: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7630: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7631: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7632: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7633: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7634: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7635: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7636: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7637: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7638: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7639: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7640: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7641: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7642: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7643: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7644: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7645: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7646: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7647: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7648: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7649: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7650: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7651: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7652: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7653: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7654: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7655: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7656: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7657: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7658: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7659: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7660: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7661: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7662: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7663: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7664: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7665: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7666: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7667: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7668: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7669: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7670: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7671: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7672: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7673: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7674: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7675: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7823: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7824: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7841: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7842: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7843: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7844: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7846: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7929: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7930: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7931: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7932: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7933: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7934: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7935: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7936: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7937: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7938: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7954: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c7982: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8145: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8146: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8147: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8148: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8149: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8150: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8151: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8152: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8153: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8154: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8155: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8156: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8157: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8158: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8159: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8160: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8161: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8162: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8163: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8164: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8165: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8166: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8167: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8168: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8169: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8170: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8171: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8172: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8173: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8174: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8175: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8176: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8177: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8178: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8179: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8180: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8181: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8182: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8183: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8184: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8185: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8186: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8187: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8188: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8189: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8190: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8191: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8192: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8193: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8194: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8195: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8196: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8197: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8198: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8199: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8200: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8201: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8202: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8203: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8204: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8205: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8206: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8207: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8208: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8209: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8210: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8211: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8212: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8213: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8214: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8215: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8216: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8217: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8218: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8219: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8220: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8221: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8222: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8223: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8224: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8225: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8226: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8227: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8228: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8286: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8287: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8288: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8289: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8325: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8326: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8327: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8328: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8329: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8330: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8331: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8332: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8333: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8334: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8335: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8336: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8337: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8338: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8339: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8340: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8341: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8342: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8343: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8344: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8345: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8346: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8347: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8348: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8349: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8350: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8351: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8352: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8353: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8354: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8355: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8356: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8357: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8358: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8359: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8360: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8361: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8362: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8363: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8364: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8365: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8366: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8367: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8368: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8375: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8376: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8377: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8378: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8379: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8380: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8381: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8382: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8383: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8384: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8385: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8386: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8387: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8400: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8405: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8406: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8407: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8408: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8409: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8421: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8422: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8423: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8424: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8425: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8426: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8427: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8428: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8429: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8430: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8445: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8447: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8448: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8449: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8450: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8451: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8452: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8453: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8454: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8455: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8456: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8457: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8458: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8461: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8462: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8464: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8465: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8466: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8467: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8520: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8521: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8522: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8523: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8524: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8525: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8526: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8527: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8528: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8529: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8532: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8547: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8550: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8551: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8552: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8553: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8554: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8555: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8556: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8557: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8558: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8559: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8560: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8561: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8562: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8563: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8564: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8565: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8566: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8567: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8568: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8569: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8570: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8571: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8572: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8573: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8574: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8575: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8576: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8577: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8578: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8579: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8580: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8581: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8582: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8583: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8584: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8585: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8586: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8587: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8588: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8589: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8590: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8591: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8592: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8593: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8594: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8595: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8596: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8597: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8598: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8599: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8600: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8601: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8602: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8603: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8604: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8605: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8606: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8607: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8608: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8609: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8610: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8611: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8612: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8613: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8614: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8615: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8616: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8617: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8618: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8619: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8620: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8621: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8622: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8623: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8625: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8626: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8627: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8628: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8629: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8630: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8631: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8632: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8633: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8634: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8635: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8637: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8673: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8674: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8675: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8676: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8677: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8678: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8679: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8680: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8681: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8684: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8692: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8693: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8694: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8695: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8696: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8697: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 112 bps
- c8698: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 112 bps
- c8699: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8700: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8701: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8702: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8703: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8704: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8705: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8706: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8707: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8708: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8709: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8710: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8711: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8712: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8713: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8714: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8715: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8716: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8717: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8718: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8719: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8720: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8721: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8722: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8723: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8724: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8725: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8726: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8727: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8728: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8729: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8730: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8731: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8732: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8733: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8734: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8735: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8736: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8737: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8738: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c8739: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps

### 3.5 V4 — vốn 4 USD — required 91.00 bps (đối chiếu cổng kinh tế §61)

Mọi ENTRY:

| # | Chu kỳ (i) | Thời điểm (UTC) | Giá vào | Loại | Lý do §108 | orderUsd | BUY LEVEL | spacing bps | required bps | Regime | pipeline |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | c399 | 2025-11-18T07:00:00Z | 3024.33 | ENTRY | ENTRY_READY | 4.00 | 3124.45 | 137.99 | 91.00 | sideways | true |
| 2 | c412 | 2025-11-18T20:00:00Z | 3122.92 | ENTRY | ENTRY_READY | 4.00 | 3130.85 | 117.54 | 91.00 | sideways | true |
| 3 | c432 | 2025-11-19T16:00:00Z | 2950.25 | ENTRY | ENTRY_READY | 4.00 | 3067.38 | 125.89 | 91.00 | sideways | true |
| 4 | c438 | 2025-11-19T22:00:00Z | 2984.70 | ENTRY | ENTRY_READY | 4.00 | 3065.55 | 131.85 | 91.00 | sideways | true |
| 5 | c440 | 2025-11-20T00:00:00Z | 3019.20 | ENTRY | ENTRY_READY | 4.00 | 3066.60 | 128.45 | 91.00 | sideways | true |
| 6 | c457 | 2025-11-20T17:00:00Z | 2833.85 | ENTRY | ENTRY_READY | 4.00 | 3018.00 | 132.68 | 91.00 | sideways | true |
| 7 | c462 | 2025-11-20T22:00:00Z | 2886.46 | ENTRY | ENTRY_READY | 4.00 | 3008.39 | 132.58 | 91.00 | sideways | true |
| 8 | c472 | 2025-11-21T08:00:00Z | 2738.25 | ENTRY | ENTRY_READY | 4.00 | 2982.43 | 157.74 | 91.00 | sideways | true |
| 9 | c511 | 2025-11-22T23:00:00Z | 2770.18 | ENTRY | ENTRY_READY | 4.00 | 2803.00 | 110.00 | 91.00 | sideways | true |
| 10 | c704 | 2025-12-01T00:00:00Z | 2836.78 | ENTRY | ENTRY_READY | 4.00 | 2989.47 | 110.00 | 91.00 | sideways | true |
| 11 | c720 | 2025-12-01T16:00:00Z | 2731.97 | ENTRY | ENTRY_READY | 4.00 | 2975.61 | 110.00 | 91.00 | sideways | true |
| 12 | c860 | 2025-12-07T12:00:00Z | 3048.92 | ENTRY | ENTRY_READY | 4.00 | 3055.48 | 110.00 | 91.00 | sideways | true |
| 13 | c863 | 2025-12-07T15:00:00Z | 3026.96 | ENTRY | ENTRY_READY | 4.00 | 3055.48 | 110.00 | 91.00 | sideways | true |
| 14 | c983 | 2025-12-12T15:00:00Z | 3071.22 | ENTRY | ENTRY_READY | 4.00 | 3205.13 | 110.00 | 91.00 | sideways | true |
| 15 | c1058 | 2025-12-15T18:00:00Z | 2938.12 | ENTRY | ENTRY_READY | 4.00 | 3076.62 | 110.00 | 91.00 | sideways | true |
| 16 | c1107 | 2025-12-17T19:00:00Z | 2820.73 | ENTRY | ENTRY_READY | 4.00 | 2927.00 | 121.80 | 91.00 | sideways | true |
| 17 | c1123 | 2025-12-18T11:00:00Z | 2858.76 | ENTRY | ENTRY_READY | 4.00 | 2914.12 | 110.00 | 91.00 | sideways | true |
| 18 | c1245 | 2025-12-23T13:00:00Z | 2941.91 | ENTRY | ENTRY_READY | 4.00 | 2946.98 | 110.00 | 91.00 | sideways | true |
| 19 | c1622 | 2026-01-08T06:00:00Z | 3105.34 | ENTRY | ENTRY_READY | 4.00 | 3134.95 | 110.00 | 91.00 | sideways | true |
| 20 | c1823 | 2026-01-16T15:00:00Z | 3264.51 | ENTRY | ENTRY_READY | 4.00 | 3267.27 | 110.00 | 91.00 | sideways | true |
| 21 | c1911 | 2026-01-20T07:00:00Z | 3123.46 | ENTRY | ENTRY_READY | 4.00 | 3258.09 | 110.00 | 91.00 | sideways | true |
| 22 | c1921 | 2026-01-20T17:00:00Z | 2999.80 | ENTRY | ENTRY_READY | 4.00 | 3255.58 | 110.00 | 91.00 | sideways | true |
| 23 | c1945 | 2026-01-21T17:00:00Z | 2904.01 | ENTRY | ENTRY_READY | 4.00 | 3172.04 | 110.00 | 91.00 | sideways | true |
| 24 | c2042 | 2026-01-25T18:00:00Z | 2848.12 | ENTRY | ENTRY_READY | 4.00 | 2924.41 | 110.00 | 91.00 | sideways | true |
| 25 | c2139 | 2026-01-29T19:00:00Z | 2797.50 | ENTRY | ENTRY_READY | 4.00 | 2904.24 | 110.00 | 91.00 | sideways | true |
| 26 | c2165 | 2026-01-30T21:00:00Z | 2704.72 | ENTRY | ENTRY_READY | 4.00 | 2899.40 | 126.67 | 91.00 | sideways | true |
| 27 | c2183 | 2026-01-31T15:00:00Z | 2534.34 | ENTRY | ENTRY_READY | 4.00 | 2798.82 | 110.70 | 91.00 | sideways | true |
| 28 | c2197 | 2026-02-01T05:00:00Z | 2430.91 | ENTRY | ENTRY_READY | 4.00 | 2704.28 | 137.51 | 91.00 | sideways | true |
| 29 | c2209 | 2026-02-01T17:00:00Z | 2314.63 | ENTRY | ENTRY_READY | 4.00 | 2678.85 | 153.28 | 91.00 | sideways | true |
| 30 | c2211 | 2026-02-01T19:00:00Z | 2320.62 | ENTRY | ENTRY_READY | 4.00 | 2668.53 | 159.07 | 91.00 | sideways | true |
| 31 | c2232 | 2026-02-02T16:00:00Z | 2358.99 | ENTRY | ENTRY_READY | 4.00 | 2424.19 | 177.92 | 91.00 | sideways | true |
| 32 | c2255 | 2026-02-03T15:00:00Z | 2303.32 | ENTRY | ENTRY_READY | 4.00 | 2334.35 | 133.94 | 91.00 | sideways | true |
| 33 | c2259 | 2026-02-03T19:00:00Z | 2205.75 | ENTRY | ENTRY_READY | 4.00 | 2310.42 | 180.99 | 91.00 | sideways | true |
| 34 | c2261 | 2026-02-03T21:00:00Z | 2283.99 | ENTRY | ENTRY_READY | 4.00 | 2305.65 | 201.67 | 91.00 | sideways | true |
| 35 | c2279 | 2026-02-04T15:00:00Z | 2151.96 | ENTRY | ENTRY_READY | 4.00 | 2276.61 | 160.60 | 91.00 | sideways | true |
| 36 | c2284 | 2026-02-04T20:00:00Z | 2172.25 | ENTRY | ENTRY_READY | 4.00 | 2258.98 | 182.30 | 91.00 | sideways | true |
| 37 | c2304 | 2026-02-05T16:00:00Z | 1998.70 | ENTRY | ENTRY_READY | 4.00 | 2215.12 | 218.38 | 91.00 | sideways | true |
| 38 | c2312 | 2026-02-06T00:00:00Z | 1870.90 | ENTRY | ENTRY_READY | 4.00 | 2177.85 | 292.26 | 91.00 | sideways | true |
| 39 | c2314 | 2026-02-06T02:00:00Z | 1907.60 | ENTRY | ENTRY_READY | 4.00 | 2178.17 | 283.74 | 91.00 | sideways | true |
| 40 | c2327 | 2026-02-06T15:00:00Z | 1980.66 | ENTRY | ENTRY_READY | 4.00 | 2117.58 | 207.64 | 91.00 | sideways | true |
| 41 | c2329 | 2026-02-06T17:00:00Z | 2067.41 | ENTRY | ENTRY_READY | 4.00 | 2117.36 | 208.68 | 91.00 | sideways | true |
| 42 | c2369 | 2026-02-08T09:00:00Z | 2100.40 | ENTRY | ENTRY_READY | 4.00 | 2138.01 | 111.64 | 91.00 | sideways | true |
| 43 | c2372 | 2026-02-08T12:00:00Z | 2131.43 | ENTRY | ENTRY_READY | 4.00 | 2138.06 | 111.38 | 91.00 | sideways | true |
| 44 | c2394 | 2026-02-09T10:00:00Z | 2022.76 | ENTRY | ENTRY_READY | 4.00 | 2039.48 | 112.98 | 91.00 | sideways | true |
| 45 | c2414 | 2026-02-10T06:00:00Z | 2009.40 | ENTRY | ENTRY_READY | 4.00 | 2036.86 | 125.80 | 91.00 | sideways | true |
| 46 | c2426 | 2026-02-10T18:00:00Z | 2009.36 | ENTRY | ENTRY_READY | 4.00 | 2038.31 | 118.70 | 91.00 | sideways | true |
| 47 | c2442 | 2026-02-11T10:00:00Z | 1939.53 | ENTRY | ENTRY_READY | 4.00 | 2048.24 | 110.00 | 91.00 | sideways | true |
| 48 | c2454 | 2026-02-11T22:00:00Z | 1951.29 | ENTRY | ENTRY_READY | 4.00 | 2027.49 | 118.72 | 91.00 | sideways | true |
| 49 | c2463 | 2026-02-12T07:00:00Z | 1967.89 | ENTRY | ENTRY_READY | 4.00 | 2001.56 | 110.00 | 91.00 | sideways | true |
| 50 | c2467 | 2026-02-12T11:00:00Z | 1989.02 | ENTRY | ENTRY_READY | 4.00 | 2001.56 | 110.00 | 91.00 | sideways | true |
| 51 | c2473 | 2026-02-12T17:00:00Z | 1910.51 | ENTRY | ENTRY_READY | 4.00 | 1992.61 | 110.00 | 91.00 | sideways | true |
| 52 | c2479 | 2026-02-12T23:00:00Z | 1947.94 | ENTRY | ENTRY_READY | 4.00 | 1986.90 | 110.00 | 91.00 | sideways | true |
| 53 | c2546 | 2026-02-15T18:00:00Z | 1959.77 | ENTRY | ENTRY_READY | 4.00 | 1968.22 | 110.00 | 91.00 | sideways | true |
| 54 | c2567 | 2026-02-16T15:00:00Z | 1956.61 | ENTRY | ENTRY_READY | 4.00 | 1968.22 | 110.00 | 91.00 | sideways | true |
| 55 | c2586 | 2026-02-17T10:00:00Z | 1967.02 | ENTRY | ENTRY_READY | 4.00 | 1968.22 | 110.00 | 91.00 | sideways | true |
| 56 | c2590 | 2026-02-17T14:00:00Z | 1948.61 | ENTRY | ENTRY_READY | 4.00 | 1968.22 | 110.00 | 91.00 | sideways | true |
| 57 | c2593 | 2026-02-17T17:00:00Z | 1966.41 | ENTRY | ENTRY_READY | 4.00 | 1968.22 | 110.00 | 91.00 | sideways | true |
| 58 | c2618 | 2026-02-18T18:00:00Z | 1952.78 | ENTRY | ENTRY_READY | 4.00 | 1968.22 | 110.00 | 91.00 | sideways | true |
| 59 | c2633 | 2026-02-19T09:00:00Z | 1963.90 | ENTRY | ENTRY_READY | 4.00 | 1968.22 | 110.00 | 91.00 | sideways | true |
| 60 | c2713 | 2026-02-22T17:00:00Z | 1940.44 | ENTRY | ENTRY_READY | 4.00 | 1945.30 | 110.00 | 91.00 | sideways | true |
| 61 | c2722 | 2026-02-23T02:00:00Z | 1863.30 | ENTRY | ENTRY_READY | 4.00 | 1941.97 | 110.00 | 91.00 | sideways | true |
| 62 | c2728 | 2026-02-23T08:00:00Z | 1880.56 | ENTRY | ENTRY_READY | 4.00 | 1938.97 | 110.00 | 91.00 | sideways | true |
| 63 | c2730 | 2026-02-23T10:00:00Z | 1913.75 | ENTRY | ENTRY_READY | 4.00 | 1938.13 | 110.00 | 91.00 | sideways | true |
| 64 | c2746 | 2026-02-24T02:00:00Z | 1843.56 | ENTRY | ENTRY_READY | 4.00 | 1938.13 | 110.00 | 91.00 | sideways | true |
| 65 | c2770 | 2026-02-25T02:00:00Z | 1920.86 | ENTRY | ENTRY_READY | 4.00 | 1938.13 | 110.00 | 91.00 | sideways | true |
| 66 | c2846 | 2026-02-28T06:00:00Z | 1842.86 | ENTRY | ENTRY_READY | 4.00 | 1939.63 | 110.00 | 91.00 | sideways | true |
| 67 | c2848 | 2026-02-28T08:00:00Z | 1852.64 | ENTRY | ENTRY_READY | 4.00 | 1939.63 | 110.00 | 91.00 | sideways | true |
| 68 | c2854 | 2026-02-28T14:00:00Z | 1887.81 | ENTRY | ENTRY_READY | 4.00 | 1939.63 | 110.00 | 91.00 | sideways | true |
| 69 | c2884 | 2026-03-01T20:00:00Z | 1913.92 | ENTRY | ENTRY_READY | 4.00 | 1936.31 | 127.13 | 91.00 | sideways | true |
| 70 | c2900 | 2026-03-02T12:00:00Z | 1938.50 | ENTRY | ENTRY_READY | 4.00 | 1939.63 | 110.00 | 91.00 | sideways | true |
| 71 | c2998 | 2026-03-06T14:00:00Z | 1981.66 | ENTRY | ENTRY_READY | 4.00 | 2016.04 | 110.00 | 91.00 | sideways | true |
| 72 | c3062 | 2026-03-09T06:00:00Z | 1985.15 | ENTRY | ENTRY_READY | 4.00 | 2016.04 | 110.00 | 91.00 | sideways | true |
| 73 | c3074 | 2026-03-09T18:00:00Z | 2011.84 | ENTRY | ENTRY_READY | 4.00 | 2016.04 | 110.00 | 91.00 | sideways | true |
| 74 | c3109 | 2026-03-11T05:00:00Z | 2014.64 | ENTRY | ENTRY_READY | 4.00 | 2016.04 | 110.00 | 91.00 | sideways | true |
| 75 | c3284 | 2026-03-18T12:00:00Z | 2237.51 | ENTRY | ENTRY_READY | 4.00 | 2246.78 | 110.00 | 91.00 | sideways | true |
| 76 | c3304 | 2026-03-19T08:00:00Z | 2160.63 | ENTRY | ENTRY_READY | 4.00 | 2250.78 | 110.00 | 91.00 | sideways | true |
| 77 | c3306 | 2026-03-19T10:00:00Z | 2172.73 | ENTRY | ENTRY_READY | 4.00 | 2250.78 | 110.00 | 91.00 | sideways | true |
| 78 | c3368 | 2026-03-22T00:00:00Z | 2087.55 | ENTRY | ENTRY_READY | 4.00 | 2130.28 | 110.00 | 91.00 | sideways | true |
| 79 | c3372 | 2026-03-22T04:00:00Z | 2119.24 | ENTRY | ENTRY_READY | 4.00 | 2130.28 | 110.00 | 91.00 | sideways | true |
| 80 | c3390 | 2026-03-22T22:00:00Z | 2062.74 | ENTRY | ENTRY_READY | 4.00 | 2121.75 | 110.00 | 91.00 | sideways | true |
| 81 | c3433 | 2026-03-24T17:00:00Z | 2109.58 | ENTRY | ENTRY_READY | 4.00 | 2121.75 | 110.00 | 91.00 | sideways | true |
| 82 | c3469 | 2026-03-26T05:00:00Z | 2120.10 | ENTRY | ENTRY_READY | 4.00 | 2121.75 | 110.00 | 91.00 | sideways | true |
| 83 | c3482 | 2026-03-26T18:00:00Z | 2047.07 | ENTRY | ENTRY_READY | 4.00 | 2122.05 | 110.00 | 91.00 | sideways | true |
| 84 | c3490 | 2026-03-27T02:00:00Z | 2068.02 | ENTRY | ENTRY_READY | 4.00 | 2122.05 | 110.00 | 91.00 | sideways | true |
| 85 | c3499 | 2026-03-27T11:00:00Z | 1991.53 | ENTRY | ENTRY_READY | 4.00 | 2122.05 | 110.00 | 91.00 | sideways | true |
| 86 | c3526 | 2026-03-28T14:00:00Z | 2020.91 | ENTRY | ENTRY_READY | 4.00 | 2049.40 | 110.00 | 91.00 | sideways | true |
| 87 | c3565 | 2026-03-30T05:00:00Z | 2047.91 | ENTRY | ENTRY_READY | 4.00 | 2049.40 | 110.00 | 91.00 | sideways | true |
| 88 | c3577 | 2026-03-30T17:00:00Z | 2041.86 | ENTRY | ENTRY_READY | 4.00 | 2049.40 | 110.00 | 91.00 | sideways | true |
| 89 | c3592 | 2026-03-31T08:00:00Z | 2039.87 | ENTRY | ENTRY_READY | 4.00 | 2049.40 | 110.00 | 91.00 | sideways | true |
| 90 | c3598 | 2026-03-31T14:00:00Z | 2045.90 | ENTRY | ENTRY_READY | 4.00 | 2049.40 | 110.00 | 91.00 | sideways | true |
| 91 | c3643 | 2026-04-02T11:00:00Z | 2033.20 | ENTRY | ENTRY_READY | 4.00 | 2036.36 | 110.00 | 91.00 | sideways | true |
| 92 | c3716 | 2026-04-05T12:00:00Z | 2028.60 | ENTRY | ENTRY_READY | 4.00 | 2032.61 | 110.00 | 91.00 | sideways | true |
| 93 | c3882 | 2026-04-12T10:00:00Z | 2201.73 | ENTRY | ENTRY_READY | 4.00 | 2203.85 | 110.00 | 91.00 | sideways | true |
| 94 | c4047 | 2026-04-19T07:00:00Z | 2316.10 | ENTRY | ENTRY_READY | 4.00 | 2320.50 | 110.00 | 91.00 | sideways | true |
| 95 | c4247 | 2026-04-27T15:00:00Z | 2275.08 | ENTRY | ENTRY_READY | 4.00 | 2293.68 | 110.00 | 91.00 | sideways | true |
| 96 | c4258 | 2026-04-28T02:00:00Z | 2288.88 | ENTRY | ENTRY_READY | 4.00 | 2293.68 | 110.00 | 91.00 | sideways | true |
| 97 | c4295 | 2026-04-29T15:00:00Z | 2272.88 | ENTRY | ENTRY_READY | 4.00 | 2288.68 | 110.00 | 91.00 | sideways | true |
| 98 | c4348 | 2026-05-01T20:00:00Z | 2284.78 | ENTRY | ENTRY_READY | 4.00 | 2288.68 | 110.00 | 91.00 | sideways | true |
| 99 | c4472 | 2026-05-07T00:00:00Z | 2329.91 | ENTRY | ENTRY_READY | 4.00 | 2333.78 | 110.00 | 91.00 | sideways | true |
| 100 | c4564 | 2026-05-10T20:00:00Z | 2328.72 | ENTRY | ENTRY_READY | 4.00 | 2333.78 | 110.00 | 91.00 | sideways | true |
| 101 | c4571 | 2026-05-11T03:00:00Z | 2330.53 | ENTRY | ENTRY_READY | 4.00 | 2333.78 | 110.00 | 91.00 | sideways | true |
| 102 | c4632 | 2026-05-13T16:00:00Z | 2250.91 | ENTRY | ENTRY_READY | 4.00 | 2301.42 | 110.00 | 91.00 | sideways | true |
| 103 | c4655 | 2026-05-14T15:00:00Z | 2298.39 | ENTRY | ENTRY_READY | 4.00 | 2301.42 | 110.00 | 91.00 | sideways | true |
| 104 | c4678 | 2026-05-15T14:00:00Z | 2213.31 | ENTRY | ENTRY_READY | 4.00 | 2258.02 | 110.00 | 91.00 | sideways | true |
| 105 | c4736 | 2026-05-18T00:00:00Z | 2115.59 | ENTRY | ENTRY_READY | 4.00 | 2198.63 | 110.00 | 91.00 | sideways | true |
| 106 | c4749 | 2026-05-18T13:00:00Z | 2130.98 | ENTRY | ENTRY_READY | 4.00 | 2167.92 | 110.00 | 91.00 | sideways | true |
| 107 | c4850 | 2026-05-22T18:00:00Z | 2100.14 | ENTRY | ENTRY_READY | 4.00 | 2105.99 | 110.00 | 91.00 | sideways | true |
| 108 | c4864 | 2026-05-23T08:00:00Z | 2030.56 | ENTRY | ENTRY_READY | 4.00 | 2101.66 | 110.00 | 91.00 | sideways | true |
| 109 | c4871 | 2026-05-23T15:00:00Z | 2060.23 | ENTRY | ENTRY_READY | 4.00 | 2101.66 | 110.00 | 91.00 | sideways | true |
| 110 | c4894 | 2026-05-24T14:00:00Z | 2098.34 | ENTRY | ENTRY_READY | 4.00 | 2101.66 | 110.00 | 91.00 | sideways | true |
| 111 | c4928 | 2026-05-26T00:00:00Z | 2097.67 | ENTRY | ENTRY_READY | 4.00 | 2101.66 | 110.00 | 91.00 | sideways | true |
| 112 | c4943 | 2026-05-26T15:00:00Z | 2087.61 | ENTRY | ENTRY_READY | 4.00 | 2101.66 | 110.00 | 91.00 | sideways | true |
| 113 | c4974 | 2026-05-27T22:00:00Z | 2025.78 | ENTRY | ENTRY_READY | 4.00 | 2076.20 | 110.00 | 91.00 | sideways | true |
| 114 | c5078 | 2026-06-01T06:00:00Z | 1987.97 | ENTRY | ENTRY_READY | 4.00 | 1992.79 | 110.00 | 91.00 | sideways | true |
| 115 | c5112 | 2026-06-02T16:00:00Z | 1920.73 | ENTRY | ENTRY_READY | 4.00 | 1988.72 | 110.00 | 91.00 | sideways | true |
| 116 | c5123 | 2026-06-03T03:00:00Z | 1828.18 | ENTRY | ENTRY_READY | 4.00 | 1982.24 | 110.00 | 91.00 | sideways | true |
| 117 | c5125 | 2026-06-03T05:00:00Z | 1873.47 | ENTRY | ENTRY_READY | 4.00 | 1979.80 | 110.00 | 91.00 | sideways | true |
| 118 | c5140 | 2026-06-03T20:00:00Z | 1781.37 | ENTRY | ENTRY_READY | 4.00 | 1963.02 | 110.00 | 91.00 | sideways | true |
| 119 | c5142 | 2026-06-03T22:00:00Z | 1829.00 | ENTRY | ENTRY_READY | 4.00 | 1960.79 | 117.91 | 91.00 | sideways | true |
| 120 | c5155 | 2026-06-04T11:00:00Z | 1751.77 | ENTRY | ENTRY_READY | 4.00 | 1944.77 | 129.32 | 91.00 | sideways | true |
| 121 | c5157 | 2026-06-04T13:00:00Z | 1785.72 | ENTRY | ENTRY_READY | 4.00 | 1929.28 | 132.67 | 91.00 | sideways | true |
| 122 | c5174 | 2026-06-05T06:00:00Z | 1656.50 | ENTRY | ENTRY_READY | 4.00 | 1841.66 | 142.68 | 91.00 | sideways | true |
| 123 | c5178 | 2026-06-05T10:00:00Z | 1676.66 | ENTRY | ENTRY_READY | 4.00 | 1834.00 | 136.78 | 91.00 | sideways | true |
| 124 | c5184 | 2026-06-05T16:00:00Z | 1608.40 | ENTRY | ENTRY_READY | 4.00 | 1802.46 | 165.56 | 91.00 | sideways | true |
| 125 | c5197 | 2026-06-06T05:00:00Z | 1566.57 | ENTRY | ENTRY_READY | 4.00 | 1748.34 | 177.80 | 91.00 | sideways | true |
| 126 | c5220 | 2026-06-07T04:00:00Z | 1596.81 | ENTRY | ENTRY_READY | 4.00 | 1688.41 | 110.00 | 91.00 | sideways | true |
| 127 | c5224 | 2026-06-07T08:00:00Z | 1641.62 | ENTRY | ENTRY_READY | 4.00 | 1652.04 | 110.00 | 91.00 | sideways | true |
| 128 | c5278 | 2026-06-09T14:00:00Z | 1645.99 | ENTRY | ENTRY_READY | 4.00 | 1652.04 | 110.00 | 91.00 | sideways | true |
| 129 | c5324 | 2026-06-11T12:00:00Z | 1651.55 | ENTRY | ENTRY_READY | 4.00 | 1652.04 | 110.00 | 91.00 | sideways | true |
| 130 | c5475 | 2026-06-17T19:00:00Z | 1734.78 | ENTRY | ENTRY_READY | 4.00 | 1745.87 | 110.00 | 91.00 | sideways | true |
| 131 | c5483 | 2026-06-18T03:00:00Z | 1744.24 | ENTRY | ENTRY_READY | 4.00 | 1745.87 | 110.00 | 91.00 | sideways | true |
| 132 | c5496 | 2026-06-18T16:00:00Z | 1686.99 | ENTRY | ENTRY_READY | 4.00 | 1747.65 | 110.00 | 91.00 | sideways | true |
| 133 | c5501 | 2026-06-18T21:00:00Z | 1708.38 | ENTRY | ENTRY_READY | 4.00 | 1747.65 | 110.00 | 91.00 | sideways | true |
| 134 | c5541 | 2026-06-20T13:00:00Z | 1717.46 | ENTRY | ENTRY_READY | 4.00 | 1721.07 | 110.00 | 91.00 | sideways | true |
| 135 | c5573 | 2026-06-21T21:00:00Z | 1718.51 | ENTRY | ENTRY_READY | 4.00 | 1721.07 | 110.00 | 91.00 | sideways | true |
| 136 | c5606 | 2026-06-23T06:00:00Z | 1692.28 | ENTRY | ENTRY_READY | 4.00 | 1707.24 | 110.00 | 91.00 | sideways | true |
| 137 | c5640 | 2026-06-24T16:00:00Z | 1589.83 | ENTRY | ENTRY_READY | 4.00 | 1708.22 | 110.00 | 91.00 | sideways | true |
| 138 | c5645 | 2026-06-24T21:00:00Z | 1621.18 | ENTRY | ENTRY_READY | 4.00 | 1706.39 | 110.00 | 91.00 | sideways | true |
| 139 | c5654 | 2026-06-25T06:00:00Z | 1653.85 | ENTRY | ENTRY_READY | 4.00 | 1669.15 | 110.00 | 91.00 | sideways | true |
| 140 | c5662 | 2026-06-25T14:00:00Z | 1568.34 | ENTRY | ENTRY_READY | 4.00 | 1650.11 | 128.20 | 91.00 | sideways | true |
| 141 | c5739 | 2026-06-28T19:00:00Z | 1564.69 | ENTRY | ENTRY_READY | 4.00 | 1567.01 | 110.00 | 91.00 | sideways | true |
| 142 | c5780 | 2026-06-30T12:00:00Z | 1552.91 | ENTRY | ENTRY_READY | 4.00 | 1567.01 | 110.00 | 91.00 | sideways | true |
| 143 | c5963 | 2026-07-08T03:00:00Z | 1751.78 | ENTRY | ENTRY_READY | 4.00 | 1753.02 | 110.00 | 91.00 | sideways | true |
| 144 | c6092 | 2026-07-13T12:00:00Z | 1772.29 | ENTRY | ENTRY_READY | 4.00 | 1775.89 | 110.00 | 91.00 | sideways | true |
| 145 | c6181 | 2026-07-17T05:00:00Z | 1823.90 | ENTRY | ENTRY_READY | 4.00 | 1853.92 | 110.00 | 91.00 | sideways | true |
| 146 | c6195 | 2026-07-17T19:00:00Z | 1843.92 | ENTRY | ENTRY_READY | 4.00 | 1853.92 | 110.00 | 91.00 | sideways | true |
| 147 | c6254 | 2026-07-20T06:00:00Z | 1849.62 | ENTRY | ENTRY_READY | 4.00 | 1853.92 | 110.00 | 91.00 | sideways | true |
| 148 | c6337 | 2026-07-23T17:00:00Z | 1878.42 | ENTRY | ENTRY_READY | 4.00 | 1883.89 | 110.00 | 91.00 | sideways | true |
| 149 | c6525 | 2026-07-31T13:00:00Z | 1867.30 | ENTRY | ENTRY_READY | 4.00 | 1875.48 | 110.00 | 91.00 | sideways | true |
| 150 | c6584 | 2026-08-03T00:00:00Z | 1873.83 | ENTRY | ENTRY_READY | 4.00 | 1875.48 | 110.00 | 91.00 | sideways | true |
| 151 | c6766 | 2026-08-10T14:00:00Z | 1893.64 | ENTRY | ENTRY_READY | 4.00 | 1893.89 | 110.00 | 91.00 | sideways | true |
| 152 | c6818 | 2026-08-12T18:00:00Z | 1885.62 | ENTRY | ENTRY_READY | 4.00 | 1886.81 | 110.00 | 91.00 | sideways | true |
| 153 | c7202 | 2026-08-28T18:00:00Z | 2428.86 | ENTRY | ENTRY_READY | 4.00 | 2441.10 | 110.00 | 91.00 | sideways | true |
| 154 | c7255 | 2026-08-30T23:00:00Z | 2416.81 | ENTRY | ENTRY_READY | 4.00 | 2446.66 | 110.00 | 91.00 | sideways | true |
| 155 | c7265 | 2026-08-31T09:00:00Z | 2446.53 | ENTRY | ENTRY_READY | 4.00 | 2446.66 | 110.00 | 91.00 | sideways | true |
| 156 | c7293 | 2026-09-01T13:00:00Z | 2444.00 | ENTRY | ENTRY_READY | 4.00 | 2446.66 | 110.00 | 91.00 | sideways | true |
| 157 | c7493 | 2026-09-09T21:00:00Z | 2461.86 | ENTRY | ENTRY_READY | 4.00 | 2463.33 | 110.00 | 91.00 | sideways | true |
| 158 | c7578 | 2026-09-13T10:00:00Z | 2472.68 | ENTRY | ENTRY_READY | 4.00 | 2472.95 | 110.00 | 91.00 | sideways | true |
| 159 | c7622 | 2026-09-15T06:00:00Z | 2485.92 | ENTRY | ENTRY_READY | 4.00 | 2486.19 | 110.00 | 91.00 | sideways | true |
| 160 | c7631 | 2026-09-15T15:00:00Z | 2424.68 | ENTRY | ENTRY_READY | 4.00 | 2487.00 | 110.00 | 91.00 | sideways | true |
| 161 | c7823 | 2026-09-23T15:00:00Z | 2656.47 | ENTRY | ENTRY_READY | 4.00 | 2663.24 | 110.00 | 91.00 | sideways | true |
| 162 | c7929 | 2026-09-28T01:00:00Z | 2657.14 | ENTRY | ENTRY_READY | 4.00 | 2663.24 | 110.00 | 91.00 | sideways | true |
| 163 | c8145 | 2026-10-07T01:00:00Z | 2657.64 | ENTRY | ENTRY_READY | 4.00 | 2670.65 | 110.00 | 91.00 | sideways | true |
| 164 | c8157 | 2026-10-07T13:00:00Z | 2569.57 | ENTRY | ENTRY_READY | 4.00 | 2670.65 | 110.00 | 91.00 | sideways | true |
| 165 | c8184 | 2026-10-08T16:00:00Z | 2416.43 | ENTRY | ENTRY_READY | 4.00 | 2668.28 | 110.00 | 91.00 | sideways | true |
| 166 | c8187 | 2026-10-08T19:00:00Z | 2464.57 | ENTRY | ENTRY_READY | 4.00 | 2667.31 | 110.00 | 91.00 | sideways | true |
| 167 | c8196 | 2026-10-09T04:00:00Z | 2487.11 | ENTRY | ENTRY_READY | 4.00 | 2586.25 | 110.00 | 91.00 | sideways | true |
| 168 | c8286 | 2026-10-12T22:00:00Z | 2466.62 | ENTRY | ENTRY_READY | 4.00 | 2475.27 | 110.00 | 91.00 | sideways | true |
| 169 | c8325 | 2026-10-14T13:00:00Z | 2452.70 | ENTRY | ENTRY_READY | 4.00 | 2483.57 | 110.00 | 91.00 | sideways | true |
| 170 | c8340 | 2026-10-15T04:00:00Z | 2383.47 | ENTRY | ENTRY_READY | 4.00 | 2481.24 | 110.00 | 91.00 | sideways | true |
| 171 | c8352 | 2026-10-15T16:00:00Z | 2434.63 | ENTRY | ENTRY_READY | 4.00 | 2480.30 | 110.00 | 91.00 | sideways | true |
| 172 | c8358 | 2026-10-15T22:00:00Z | 2455.99 | ENTRY | ENTRY_READY | 4.00 | 2480.30 | 110.00 | 91.00 | sideways | true |
| 173 | c8406 | 2026-10-17T22:00:00Z | 2393.39 | ENTRY | ENTRY_READY | 4.00 | 2405.38 | 110.00 | 91.00 | sideways | true |
| 174 | c8421 | 2026-10-18T13:00:00Z | 2396.18 | ENTRY | ENTRY_READY | 4.00 | 2396.94 | 110.00 | 91.00 | sideways | true |
| 175 | c8447 | 2026-10-19T15:00:00Z | 2394.44 | ENTRY | ENTRY_READY | 4.00 | 2396.94 | 110.00 | 91.00 | sideways | true |
| 176 | c8520 | 2026-10-22T16:00:00Z | 2380.46 | ENTRY | ENTRY_READY | 4.00 | 2395.49 | 110.00 | 91.00 | sideways | true |
| 177 | c8532 | 2026-10-23T04:00:00Z | 2394.14 | ENTRY | ENTRY_READY | 4.00 | 2395.49 | 110.00 | 91.00 | sideways | true |
| 178 | c8568 | 2026-10-24T16:00:00Z | 2318.19 | ENTRY | ENTRY_READY | 4.00 | 2382.22 | 110.00 | 91.00 | sideways | true |
| 179 | c8573 | 2026-10-24T21:00:00Z | 2340.08 | ENTRY | ENTRY_READY | 4.00 | 2378.92 | 110.00 | 91.00 | sideways | true |
| 180 | c8581 | 2026-10-25T05:00:00Z | 2353.48 | ENTRY | ENTRY_READY | 4.00 | 2373.87 | 110.00 | 91.00 | sideways | true |
| 181 | c8692 | 2026-10-29T20:00:00Z | 2258.05 | ENTRY | ENTRY_READY | 4.00 | 2303.84 | 110.00 | 91.00 | sideways | true |

Mọi EXIT:

| # | Vào tại c | Thời điểm vào (UTC) | Giá vào | orderUsd | Thoát tại c | Thời điểm thoát (UTC) | Giá thoát | Lý do thoát §108 | Giữ (nến) | PnL gộp bps | PnL gộp USD | PnL ròng bps | PnL ròng USD |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | c399 | 2025-11-18T07:00:00Z | 3024.33 | 4.00 | c407 | 2025-11-18T15:00:00Z | 3106.83 | TARGET_HIT | 8 | 272.79 | 0.1091 | 232.12 | 0.0928 |
| 2 | c412 | 2025-11-18T20:00:00Z | 3122.92 | 4.00 | c431 | 2025-11-19T15:00:00Z | 2973.32 | STOP_ATR | 19 | -479.04 | -0.1916 | -519.71 | -0.2079 |
| 3 | c432 | 2025-11-19T16:00:00Z | 2950.25 | 4.00 | c437 | 2025-11-19T21:00:00Z | 2991.65 | TARGET_HIT | 5 | 140.33 | 0.0561 | 99.66 | 0.0399 |
| 4 | c438 | 2025-11-19T22:00:00Z | 2984.70 | 4.00 | c439 | 2025-11-19T23:00:00Z | 3025.71 | TARGET_HIT | 1 | 137.40 | 0.0550 | 96.73 | 0.0387 |
| 5 | c440 | 2025-11-20T00:00:00Z | 3019.20 | 4.00 | c456 | 2025-11-20T16:00:00Z | 2862.66 | STOP_ATR | 16 | -518.48 | -0.2074 | -559.15 | -0.2237 |
| 6 | c457 | 2025-11-20T17:00:00Z | 2833.85 | 4.00 | c461 | 2025-11-20T21:00:00Z | 2879.87 | TARGET_HIT | 4 | 162.39 | 0.0650 | 121.73 | 0.0487 |
| 7 | c462 | 2025-11-20T22:00:00Z | 2886.46 | 4.00 | c471 | 2025-11-21T07:00:00Z | 2720.56 | STOP_ATR | 9 | -574.75 | -0.2299 | -615.42 | -0.2462 |
| 8 | c472 | 2025-11-21T08:00:00Z | 2738.25 | 4.00 | c510 | 2025-11-22T22:00:00Z | 2789.42 | TARGET_HIT | 38 | 186.87 | 0.0747 | 146.20 | 0.0585 |
| 9 | c511 | 2025-11-22T23:00:00Z | 2770.18 | 4.00 | c607 | 2025-11-26T23:00:00Z | 3026.50 | TIME_STOP | 96 | 925.28 | 0.3701 | 884.61 | 0.3538 |
| 10 | c704 | 2025-12-01T00:00:00Z | 2836.78 | 4.00 | c719 | 2025-12-01T15:00:00Z | 2745.78 | STOP_ATR | 15 | -320.79 | -0.1283 | -361.45 | -0.1446 |
| 11 | c720 | 2025-12-01T16:00:00Z | 2731.97 | 4.00 | c816 | 2025-12-05T16:00:00Z | 3033.02 | TIME_STOP | 96 | 1101.95 | 0.4408 | 1061.28 | 0.4245 |
| 12 | c860 | 2025-12-07T12:00:00Z | 3048.92 | 4.00 | c862 | 2025-12-07T14:00:00Z | 2942.75 | STOP_ATR | 2 | -348.22 | -0.1393 | -388.89 | -0.1556 |
| 13 | c863 | 2025-12-07T15:00:00Z | 3026.96 | 4.00 | c959 | 2025-12-11T15:00:00Z | 3179.11 | TIME_STOP | 96 | 502.65 | 0.2011 | 461.98 | 0.1848 |
| 14 | c983 | 2025-12-12T15:00:00Z | 3071.22 | 4.00 | c1057 | 2025-12-15T17:00:00Z | 2937.56 | STOP_ATR | 74 | -435.20 | -0.1741 | -475.87 | -0.1903 |
| 15 | c1058 | 2025-12-15T18:00:00Z | 2938.12 | 4.00 | c1106 | 2025-12-17T18:00:00Z | 2814.00 | STOP_ATR | 48 | -422.45 | -0.1690 | -463.12 | -0.1852 |
| 16 | c1107 | 2025-12-17T19:00:00Z | 2820.73 | 4.00 | c1122 | 2025-12-18T10:00:00Z | 2859.59 | TARGET_HIT | 15 | 137.77 | 0.0551 | 97.10 | 0.0388 |
| 17 | c1123 | 2025-12-18T11:00:00Z | 2858.76 | 4.00 | c1219 | 2025-12-22T11:00:00Z | 3049.15 | TIME_STOP | 96 | 665.99 | 0.2664 | 625.32 | 0.2501 |
| 18 | c1245 | 2025-12-23T13:00:00Z | 2941.91 | 4.00 | c1341 | 2025-12-27T13:00:00Z | 2929.85 | TIME_STOP | 96 | -40.99 | -0.0164 | -81.66 | -0.0327 |
| 19 | c1622 | 2026-01-08T06:00:00Z | 3105.34 | 4.00 | c1718 | 2026-01-12T06:00:00Z | 3154.86 | TIME_STOP | 96 | 159.47 | 0.0638 | 118.80 | 0.0475 |
| 20 | c1823 | 2026-01-16T15:00:00Z | 3264.51 | 4.00 | c1910 | 2026-01-20T06:00:00Z | 3117.06 | STOP_ATR | 87 | -451.68 | -0.1807 | -492.34 | -0.1969 |
| 21 | c1911 | 2026-01-20T07:00:00Z | 3123.46 | 4.00 | c1920 | 2026-01-20T16:00:00Z | 3009.33 | STOP_ATR | 9 | -365.40 | -0.1462 | -406.06 | -0.1624 |
| 22 | c1921 | 2026-01-20T17:00:00Z | 2999.80 | 4.00 | c1944 | 2026-01-21T16:00:00Z | 2891.87 | STOP_ATR | 23 | -359.79 | -0.1439 | -400.46 | -0.1602 |
| 23 | c1945 | 2026-01-21T17:00:00Z | 2904.01 | 4.00 | c2041 | 2026-01-25T17:00:00Z | 2884.27 | TIME_STOP | 96 | -67.97 | -0.0272 | -108.64 | -0.0435 |
| 24 | c2042 | 2026-01-25T18:00:00Z | 2848.12 | 4.00 | c2138 | 2026-01-29T18:00:00Z | 2764.14 | TIME_STOP | 96 | -294.86 | -0.1179 | -335.53 | -0.1342 |
| 25 | c2139 | 2026-01-29T19:00:00Z | 2797.50 | 4.00 | c2164 | 2026-01-30T20:00:00Z | 2680.61 | STOP_ATR | 25 | -417.84 | -0.1671 | -458.51 | -0.1834 |
| 26 | c2165 | 2026-01-30T21:00:00Z | 2704.72 | 4.00 | c2182 | 2026-01-31T14:00:00Z | 2538.91 | STOP_ATR | 17 | -613.04 | -0.2452 | -653.71 | -0.2615 |
| 27 | c2183 | 2026-01-31T15:00:00Z | 2534.34 | 4.00 | c2185 | 2026-01-31T17:00:00Z | 2403.05 | STOP_ATR | 2 | -518.04 | -0.2072 | -558.71 | -0.2235 |
| 28 | c2197 | 2026-02-01T05:00:00Z | 2430.91 | 4.00 | c2208 | 2026-02-01T16:00:00Z | 2304.40 | STOP_ATR | 11 | -520.42 | -0.2082 | -561.09 | -0.2244 |
| 29 | c2209 | 2026-02-01T17:00:00Z | 2314.63 | 4.00 | c2210 | 2026-02-01T18:00:00Z | 2351.20 | TARGET_HIT | 1 | 158.00 | 0.0632 | 117.33 | 0.0469 |
| 30 | c2211 | 2026-02-01T19:00:00Z | 2320.62 | 4.00 | c2231 | 2026-02-02T15:00:00Z | 2372.66 | TARGET_HIT | 20 | 224.25 | 0.0897 | 183.58 | 0.0734 |
| 31 | c2232 | 2026-02-02T16:00:00Z | 2358.99 | 4.00 | c2254 | 2026-02-03T14:00:00Z | 2257.17 | STOP_ATR | 22 | -431.63 | -0.1727 | -472.29 | -0.1889 |
| 32 | c2255 | 2026-02-03T15:00:00Z | 2303.32 | 4.00 | c2258 | 2026-02-03T18:00:00Z | 2120.66 | STOP_ATR | 3 | -793.03 | -0.3172 | -833.70 | -0.3335 |
| 33 | c2259 | 2026-02-03T19:00:00Z | 2205.75 | 4.00 | c2260 | 2026-02-03T20:00:00Z | 2299.56 | TARGET_HIT | 1 | 425.30 | 0.1701 | 384.63 | 0.1539 |
| 34 | c2261 | 2026-02-03T21:00:00Z | 2283.99 | 4.00 | c2278 | 2026-02-04T14:00:00Z | 2172.06 | STOP_ATR | 17 | -490.06 | -0.1960 | -530.73 | -0.2123 |
| 35 | c2279 | 2026-02-04T15:00:00Z | 2151.96 | 4.00 | c2283 | 2026-02-04T19:00:00Z | 2188.46 | TARGET_HIT | 4 | 169.61 | 0.0678 | 128.94 | 0.0516 |
| 36 | c2284 | 2026-02-04T20:00:00Z | 2172.25 | 4.00 | c2303 | 2026-02-05T15:00:00Z | 1961.00 | STOP_ATR | 19 | -972.49 | -0.3890 | -1013.16 | -0.4053 |
| 37 | c2304 | 2026-02-05T16:00:00Z | 1998.70 | 4.00 | c2311 | 2026-02-05T23:00:00Z | 1826.71 | STOP_ATR | 7 | -860.51 | -0.3442 | -901.18 | -0.3605 |
| 38 | c2312 | 2026-02-06T00:00:00Z | 1870.90 | 4.00 | c2313 | 2026-02-06T01:00:00Z | 1932.10 | TARGET_HIT | 1 | 327.12 | 0.1308 | 286.45 | 0.1146 |
| 39 | c2314 | 2026-02-06T02:00:00Z | 1907.60 | 4.00 | c2326 | 2026-02-06T14:00:00Z | 1979.00 | TARGET_HIT | 12 | 374.29 | 0.1497 | 333.62 | 0.1334 |
| 40 | c2327 | 2026-02-06T15:00:00Z | 1980.66 | 4.00 | c2328 | 2026-02-06T16:00:00Z | 2036.31 | TARGET_HIT | 1 | 280.97 | 0.1124 | 240.30 | 0.0961 |
| 41 | c2329 | 2026-02-06T17:00:00Z | 2067.41 | 4.00 | c2368 | 2026-02-08T08:00:00Z | 2115.80 | TARGET_HIT | 39 | 234.06 | 0.0936 | 193.39 | 0.0774 |
| 42 | c2369 | 2026-02-08T09:00:00Z | 2100.40 | 4.00 | c2371 | 2026-02-08T11:00:00Z | 2132.15 | TARGET_HIT | 2 | 151.16 | 0.0605 | 110.49 | 0.0442 |
| 43 | c2372 | 2026-02-08T12:00:00Z | 2131.43 | 4.00 | c2392 | 2026-02-09T08:00:00Z | 2050.04 | STOP_ATR | 20 | -381.86 | -0.1527 | -422.52 | -0.1690 |
| 44 | c2394 | 2026-02-09T10:00:00Z | 2022.76 | 4.00 | c2399 | 2026-02-09T15:00:00Z | 2061.70 | TARGET_HIT | 5 | 192.51 | 0.0770 | 151.84 | 0.0607 |
| 45 | c2414 | 2026-02-10T06:00:00Z | 2009.40 | 4.00 | c2425 | 2026-02-10T17:00:00Z | 2040.51 | TARGET_HIT | 11 | 154.82 | 0.0619 | 114.15 | 0.0457 |
| 46 | c2426 | 2026-02-10T18:00:00Z | 2009.36 | 4.00 | c2441 | 2026-02-11T09:00:00Z | 1946.96 | STOP_ATR | 15 | -310.55 | -0.1242 | -351.21 | -0.1405 |
| 47 | c2442 | 2026-02-11T10:00:00Z | 1939.53 | 4.00 | c2453 | 2026-02-11T21:00:00Z | 1970.34 | TARGET_HIT | 11 | 158.85 | 0.0635 | 118.18 | 0.0473 |
| 48 | c2454 | 2026-02-11T22:00:00Z | 1951.29 | 4.00 | c2462 | 2026-02-12T06:00:00Z | 1975.19 | TARGET_HIT | 8 | 122.48 | 0.0490 | 81.81 | 0.0327 |
| 49 | c2463 | 2026-02-12T07:00:00Z | 1967.89 | 4.00 | c2466 | 2026-02-12T10:00:00Z | 1994.00 | TARGET_HIT | 3 | 132.68 | 0.0531 | 92.01 | 0.0368 |
| 50 | c2467 | 2026-02-12T11:00:00Z | 1989.02 | 4.00 | c2472 | 2026-02-12T16:00:00Z | 1908.92 | STOP_ATR | 5 | -402.71 | -0.1611 | -443.38 | -0.1774 |
| 51 | c2473 | 2026-02-12T17:00:00Z | 1910.51 | 4.00 | c2478 | 2026-02-12T22:00:00Z | 1943.00 | TARGET_HIT | 5 | 170.06 | 0.0680 | 129.39 | 0.0518 |
| 52 | c2479 | 2026-02-12T23:00:00Z | 1947.94 | 4.00 | c2493 | 2026-02-13T13:00:00Z | 1970.57 | TARGET_HIT | 14 | 116.17 | 0.0465 | 75.51 | 0.0302 |
| 53 | c2546 | 2026-02-15T18:00:00Z | 1959.77 | 4.00 | c2561 | 2026-02-16T09:00:00Z | 1987.74 | TARGET_HIT | 15 | 142.72 | 0.0571 | 102.05 | 0.0408 |
| 54 | c2567 | 2026-02-16T15:00:00Z | 1956.61 | 4.00 | c2569 | 2026-02-16T17:00:00Z | 1978.91 | TARGET_HIT | 2 | 113.97 | 0.0456 | 73.30 | 0.0293 |
| 55 | c2586 | 2026-02-17T10:00:00Z | 1967.02 | 4.00 | c2589 | 2026-02-17T13:00:00Z | 1990.55 | TARGET_HIT | 3 | 119.62 | 0.0478 | 78.95 | 0.0316 |
| 56 | c2590 | 2026-02-17T14:00:00Z | 1948.61 | 4.00 | c2592 | 2026-02-17T16:00:00Z | 1980.51 | TARGET_HIT | 2 | 163.71 | 0.0655 | 123.04 | 0.0492 |
| 57 | c2593 | 2026-02-17T17:00:00Z | 1966.41 | 4.00 | c2594 | 2026-02-17T18:00:00Z | 1998.67 | TARGET_HIT | 1 | 164.06 | 0.0656 | 123.39 | 0.0494 |
| 58 | c2618 | 2026-02-18T18:00:00Z | 1952.78 | 4.00 | c2630 | 2026-02-19T06:00:00Z | 1983.10 | TARGET_HIT | 12 | 155.27 | 0.0621 | 114.60 | 0.0458 |
| 59 | c2633 | 2026-02-19T09:00:00Z | 1963.90 | 4.00 | c2686 | 2026-02-21T14:00:00Z | 1987.40 | TARGET_HIT | 53 | 119.66 | 0.0479 | 78.99 | 0.0316 |
| 60 | c2713 | 2026-02-22T17:00:00Z | 1940.44 | 4.00 | c2721 | 2026-02-23T01:00:00Z | 1856.54 | STOP_ATR | 8 | -432.38 | -0.1730 | -473.04 | -0.1892 |
| 61 | c2722 | 2026-02-23T02:00:00Z | 1863.30 | 4.00 | c2727 | 2026-02-23T07:00:00Z | 1885.26 | TARGET_HIT | 5 | 117.86 | 0.0471 | 77.19 | 0.0309 |
| 62 | c2728 | 2026-02-23T08:00:00Z | 1880.56 | 4.00 | c2729 | 2026-02-23T09:00:00Z | 1918.01 | TARGET_HIT | 1 | 199.14 | 0.0797 | 158.47 | 0.0634 |
| 63 | c2730 | 2026-02-23T10:00:00Z | 1913.75 | 4.00 | c2745 | 2026-02-24T01:00:00Z | 1840.65 | STOP_ATR | 15 | -381.97 | -0.1528 | -422.64 | -0.1691 |
| 64 | c2746 | 2026-02-24T02:00:00Z | 1843.56 | 4.00 | c2769 | 2026-02-25T01:00:00Z | 1918.35 | TARGET_HIT | 23 | 405.68 | 0.1623 | 365.01 | 0.1460 |
| 65 | c2770 | 2026-02-25T02:00:00Z | 1920.86 | 4.00 | c2780 | 2026-02-25T12:00:00Z | 1953.55 | TARGET_HIT | 10 | 170.18 | 0.0681 | 129.52 | 0.0518 |
| 66 | c2846 | 2026-02-28T06:00:00Z | 1842.86 | 4.00 | c2847 | 2026-02-28T07:00:00Z | 1866.72 | TARGET_HIT | 1 | 129.47 | 0.0518 | 88.80 | 0.0355 |
| 67 | c2848 | 2026-02-28T08:00:00Z | 1852.64 | 4.00 | c2853 | 2026-02-28T13:00:00Z | 1905.69 | TARGET_HIT | 5 | 286.35 | 0.1145 | 245.68 | 0.0983 |
| 68 | c2854 | 2026-02-28T14:00:00Z | 1887.81 | 4.00 | c2858 | 2026-02-28T18:00:00Z | 1936.02 | TARGET_HIT | 4 | 255.38 | 0.1022 | 214.71 | 0.0859 |
| 69 | c2884 | 2026-03-01T20:00:00Z | 1913.92 | 4.00 | c2887 | 2026-03-01T23:00:00Z | 1939.68 | TARGET_HIT | 3 | 134.59 | 0.0538 | 93.92 | 0.0376 |
| 70 | c2900 | 2026-03-02T12:00:00Z | 1938.50 | 4.00 | c2902 | 2026-03-02T14:00:00Z | 1979.75 | TARGET_HIT | 2 | 212.79 | 0.0851 | 172.13 | 0.0689 |
| 71 | c2998 | 2026-03-06T14:00:00Z | 1981.66 | 4.00 | c3061 | 2026-03-09T05:00:00Z | 2011.04 | TARGET_HIT | 63 | 148.26 | 0.0593 | 107.59 | 0.0430 |
| 72 | c3062 | 2026-03-09T06:00:00Z | 1985.15 | 4.00 | c3069 | 2026-03-09T13:00:00Z | 2017.86 | TARGET_HIT | 7 | 164.77 | 0.0659 | 124.11 | 0.0496 |
| 73 | c3074 | 2026-03-09T18:00:00Z | 2011.84 | 4.00 | c3082 | 2026-03-10T02:00:00Z | 2042.31 | TARGET_HIT | 8 | 151.45 | 0.0606 | 110.79 | 0.0443 |
| 74 | c3109 | 2026-03-11T05:00:00Z | 2014.64 | 4.00 | c3117 | 2026-03-11T13:00:00Z | 2050.99 | TARGET_HIT | 8 | 180.43 | 0.0722 | 139.76 | 0.0559 |
| 75 | c3284 | 2026-03-18T12:00:00Z | 2237.51 | 4.00 | c3303 | 2026-03-19T07:00:00Z | 2166.68 | STOP_ATR | 19 | -316.56 | -0.1266 | -357.23 | -0.1429 |
| 76 | c3304 | 2026-03-19T08:00:00Z | 2160.63 | 4.00 | c3305 | 2026-03-19T09:00:00Z | 2189.54 | TARGET_HIT | 1 | 133.80 | 0.0535 | 93.14 | 0.0373 |
| 77 | c3306 | 2026-03-19T10:00:00Z | 2172.73 | 4.00 | c3367 | 2026-03-21T23:00:00Z | 2084.70 | STOP_ATR | 61 | -405.16 | -0.1621 | -445.83 | -0.1783 |
| 78 | c3368 | 2026-03-22T00:00:00Z | 2087.55 | 4.00 | c3371 | 2026-03-22T03:00:00Z | 2113.84 | TARGET_HIT | 3 | 125.94 | 0.0504 | 85.27 | 0.0341 |
| 79 | c3372 | 2026-03-22T04:00:00Z | 2119.24 | 4.00 | c3389 | 2026-03-22T21:00:00Z | 2045.97 | STOP_ATR | 17 | -345.74 | -0.1383 | -386.41 | -0.1546 |
| 80 | c3390 | 2026-03-22T22:00:00Z | 2062.74 | 4.00 | c3403 | 2026-03-23T11:00:00Z | 2134.92 | TARGET_HIT | 13 | 349.92 | 0.1400 | 309.25 | 0.1237 |
| 81 | c3433 | 2026-03-24T17:00:00Z | 2109.58 | 4.00 | c3436 | 2026-03-24T20:00:00Z | 2148.82 | TARGET_HIT | 3 | 186.01 | 0.0744 | 145.34 | 0.0581 |
| 82 | c3469 | 2026-03-26T05:00:00Z | 2120.10 | 4.00 | c3481 | 2026-03-26T17:00:00Z | 2049.45 | STOP_ATR | 12 | -333.24 | -0.1333 | -373.91 | -0.1496 |
| 83 | c3482 | 2026-03-26T18:00:00Z | 2047.07 | 4.00 | c3489 | 2026-03-27T01:00:00Z | 2074.26 | TARGET_HIT | 7 | 132.82 | 0.0531 | 92.16 | 0.0369 |
| 84 | c3490 | 2026-03-27T02:00:00Z | 2068.02 | 4.00 | c3498 | 2026-03-27T10:00:00Z | 1991.27 | STOP_ATR | 8 | -371.13 | -0.1485 | -411.80 | -0.1647 |
| 85 | c3499 | 2026-03-27T11:00:00Z | 1991.53 | 4.00 | c3525 | 2026-03-28T13:00:00Z | 2026.59 | TARGET_HIT | 26 | 176.05 | 0.0704 | 135.38 | 0.0542 |
| 86 | c3526 | 2026-03-28T14:00:00Z | 2020.91 | 4.00 | c3564 | 2026-03-30T04:00:00Z | 2048.55 | TARGET_HIT | 38 | 136.77 | 0.0547 | 96.10 | 0.0384 |
| 87 | c3565 | 2026-03-30T05:00:00Z | 2047.91 | 4.00 | c3571 | 2026-03-30T11:00:00Z | 2071.55 | TARGET_HIT | 6 | 115.43 | 0.0462 | 74.77 | 0.0299 |
| 88 | c3577 | 2026-03-30T17:00:00Z | 2041.86 | 4.00 | c3585 | 2026-03-31T01:00:00Z | 2073.22 | TARGET_HIT | 8 | 153.59 | 0.0614 | 112.92 | 0.0452 |
| 89 | c3592 | 2026-03-31T08:00:00Z | 2039.87 | 4.00 | c3597 | 2026-03-31T13:00:00Z | 2075.07 | TARGET_HIT | 5 | 172.56 | 0.0690 | 131.89 | 0.0528 |
| 90 | c3598 | 2026-03-31T14:00:00Z | 2045.90 | 4.00 | c3600 | 2026-03-31T16:00:00Z | 2091.86 | TARGET_HIT | 2 | 224.64 | 0.0899 | 183.98 | 0.0736 |
| 91 | c3643 | 2026-04-02T11:00:00Z | 2033.20 | 4.00 | c3646 | 2026-04-02T14:00:00Z | 2063.77 | TARGET_HIT | 3 | 150.35 | 0.0601 | 109.69 | 0.0439 |
| 92 | c3716 | 2026-04-05T12:00:00Z | 2028.60 | 4.00 | c3719 | 2026-04-05T15:00:00Z | 2053.84 | TARGET_HIT | 3 | 124.42 | 0.0498 | 83.75 | 0.0335 |
| 93 | c3882 | 2026-04-12T10:00:00Z | 2201.73 | 4.00 | c3910 | 2026-04-13T14:00:00Z | 2234.09 | TARGET_HIT | 28 | 146.98 | 0.0588 | 106.31 | 0.0425 |
| 94 | c4047 | 2026-04-19T07:00:00Z | 2316.10 | 4.00 | c4114 | 2026-04-22T02:00:00Z | 2370.48 | TARGET_HIT | 67 | 234.79 | 0.0939 | 194.12 | 0.0776 |
| 95 | c4247 | 2026-04-27T15:00:00Z | 2275.08 | 4.00 | c4255 | 2026-04-27T23:00:00Z | 2303.74 | TARGET_HIT | 8 | 125.97 | 0.0504 | 85.31 | 0.0341 |
| 96 | c4258 | 2026-04-28T02:00:00Z | 2288.88 | 4.00 | c4284 | 2026-04-29T04:00:00Z | 2327.26 | TARGET_HIT | 26 | 167.68 | 0.0671 | 127.01 | 0.0508 |
| 97 | c4295 | 2026-04-29T15:00:00Z | 2272.88 | 4.00 | c4340 | 2026-05-01T12:00:00Z | 2301.03 | TARGET_HIT | 45 | 123.85 | 0.0495 | 83.18 | 0.0333 |
| 98 | c4348 | 2026-05-01T20:00:00Z | 2284.78 | 4.00 | c4371 | 2026-05-02T19:00:00Z | 2311.50 | TARGET_HIT | 23 | 116.95 | 0.0468 | 76.28 | 0.0305 |
| 99 | c4472 | 2026-05-07T00:00:00Z | 2329.91 | 4.00 | c4561 | 2026-05-10T17:00:00Z | 2364.09 | TARGET_HIT | 89 | 146.70 | 0.0587 | 106.03 | 0.0424 |
| 100 | c4564 | 2026-05-10T20:00:00Z | 2328.72 | 4.00 | c4566 | 2026-05-10T22:00:00Z | 2374.17 | TARGET_HIT | 2 | 195.17 | 0.0781 | 154.50 | 0.0618 |
| 101 | c4571 | 2026-05-11T03:00:00Z | 2330.53 | 4.00 | c4631 | 2026-05-13T15:00:00Z | 2236.68 | STOP_ATR | 60 | -402.70 | -0.1611 | -443.37 | -0.1773 |
| 102 | c4632 | 2026-05-13T16:00:00Z | 2250.91 | 4.00 | c4654 | 2026-05-14T14:00:00Z | 2286.80 | TARGET_HIT | 22 | 159.45 | 0.0638 | 118.78 | 0.0475 |
| 103 | c4655 | 2026-05-14T15:00:00Z | 2298.39 | 4.00 | c4677 | 2026-05-15T13:00:00Z | 2213.87 | STOP_ATR | 22 | -367.74 | -0.1471 | -408.40 | -0.1634 |
| 104 | c4678 | 2026-05-15T14:00:00Z | 2213.31 | 4.00 | c4735 | 2026-05-17T23:00:00Z | 2130.75 | STOP_ATR | 57 | -373.02 | -0.1492 | -413.68 | -0.1655 |
| 105 | c4736 | 2026-05-18T00:00:00Z | 2115.59 | 4.00 | c4748 | 2026-05-18T12:00:00Z | 2151.15 | TARGET_HIT | 12 | 168.09 | 0.0672 | 127.42 | 0.0510 |
| 106 | c4749 | 2026-05-18T13:00:00Z | 2130.98 | 4.00 | c4845 | 2026-05-22T13:00:00Z | 2130.12 | TIME_STOP | 96 | -4.04 | -0.0016 | -44.70 | -0.0179 |
| 107 | c4850 | 2026-05-22T18:00:00Z | 2100.14 | 4.00 | c4863 | 2026-05-23T07:00:00Z | 2028.79 | STOP_ATR | 13 | -339.74 | -0.1359 | -380.41 | -0.1522 |
| 108 | c4864 | 2026-05-23T08:00:00Z | 2030.56 | 4.00 | c4870 | 2026-05-23T14:00:00Z | 2061.30 | TARGET_HIT | 6 | 151.39 | 0.0606 | 110.72 | 0.0443 |
| 109 | c4871 | 2026-05-23T15:00:00Z | 2060.23 | 4.00 | c4876 | 2026-05-23T20:00:00Z | 2146.20 | TARGET_HIT | 5 | 417.28 | 0.1669 | 376.62 | 0.1506 |
| 110 | c4894 | 2026-05-24T14:00:00Z | 2098.34 | 4.00 | c4918 | 2026-05-25T14:00:00Z | 2128.53 | TARGET_HIT | 24 | 143.88 | 0.0576 | 103.21 | 0.0413 |
| 111 | c4928 | 2026-05-26T00:00:00Z | 2097.67 | 4.00 | c4938 | 2026-05-26T10:00:00Z | 2127.59 | TARGET_HIT | 10 | 142.63 | 0.0571 | 101.97 | 0.0408 |
| 112 | c4943 | 2026-05-26T15:00:00Z | 2087.61 | 4.00 | c4973 | 2026-05-27T21:00:00Z | 2021.43 | STOP_ATR | 30 | -317.01 | -0.1268 | -357.68 | -0.1431 |
| 113 | c4974 | 2026-05-27T22:00:00Z | 2025.78 | 4.00 | c5070 | 2026-05-31T22:00:00Z | 2012.58 | TIME_STOP | 96 | -65.16 | -0.0261 | -105.83 | -0.0423 |
| 114 | c5078 | 2026-06-01T06:00:00Z | 1987.97 | 4.00 | c5111 | 2026-06-02T15:00:00Z | 1915.11 | STOP_ATR | 33 | -366.50 | -0.1466 | -407.17 | -0.1629 |
| 115 | c5112 | 2026-06-02T16:00:00Z | 1920.73 | 4.00 | c5122 | 2026-06-03T02:00:00Z | 1854.24 | STOP_ATR | 10 | -346.17 | -0.1385 | -386.84 | -0.1547 |
| 116 | c5123 | 2026-06-03T03:00:00Z | 1828.18 | 4.00 | c5124 | 2026-06-03T04:00:00Z | 1850.70 | TARGET_HIT | 1 | 123.18 | 0.0493 | 82.51 | 0.0330 |
| 117 | c5125 | 2026-06-03T05:00:00Z | 1873.47 | 4.00 | c5139 | 2026-06-03T19:00:00Z | 1803.53 | STOP_ATR | 14 | -373.32 | -0.1493 | -413.99 | -0.1656 |
| 118 | c5140 | 2026-06-03T20:00:00Z | 1781.37 | 4.00 | c5141 | 2026-06-03T21:00:00Z | 1850.28 | TARGET_HIT | 1 | 386.84 | 0.1547 | 346.17 | 0.1385 |
| 119 | c5142 | 2026-06-03T22:00:00Z | 1829.00 | 4.00 | c5154 | 2026-06-04T10:00:00Z | 1737.12 | STOP_ATR | 12 | -502.35 | -0.2009 | -543.02 | -0.2172 |
| 120 | c5155 | 2026-06-04T11:00:00Z | 1751.77 | 4.00 | c5156 | 2026-06-04T12:00:00Z | 1778.03 | TARGET_HIT | 1 | 149.91 | 0.0600 | 109.24 | 0.0437 |
| 121 | c5157 | 2026-06-04T13:00:00Z | 1785.72 | 4.00 | c5173 | 2026-06-05T05:00:00Z | 1684.36 | STOP_ATR | 16 | -567.61 | -0.2270 | -608.28 | -0.2433 |
| 122 | c5174 | 2026-06-05T06:00:00Z | 1656.50 | 4.00 | c5177 | 2026-06-05T09:00:00Z | 1682.72 | TARGET_HIT | 3 | 158.29 | 0.0633 | 117.62 | 0.0470 |
| 123 | c5178 | 2026-06-05T10:00:00Z | 1676.66 | 4.00 | c5183 | 2026-06-05T15:00:00Z | 1582.99 | STOP_ATR | 5 | -558.67 | -0.2235 | -599.34 | -0.2397 |
| 124 | c5184 | 2026-06-05T16:00:00Z | 1608.40 | 4.00 | c5196 | 2026-06-06T04:00:00Z | 1522.34 | STOP_ATR | 12 | -535.07 | -0.2140 | -575.73 | -0.2303 |
| 125 | c5197 | 2026-06-06T05:00:00Z | 1566.57 | 4.00 | c5219 | 2026-06-07T03:00:00Z | 1594.88 | TARGET_HIT | 22 | 180.71 | 0.0723 | 140.04 | 0.0560 |
| 126 | c5220 | 2026-06-07T04:00:00Z | 1596.81 | 4.00 | c5223 | 2026-06-07T07:00:00Z | 1615.38 | TARGET_HIT | 3 | 116.29 | 0.0465 | 75.63 | 0.0303 |
| 127 | c5224 | 2026-06-07T08:00:00Z | 1641.62 | 4.00 | c5238 | 2026-06-07T22:00:00Z | 1672.59 | TARGET_HIT | 14 | 188.66 | 0.0755 | 147.99 | 0.0592 |
| 128 | c5278 | 2026-06-09T14:00:00Z | 1645.99 | 4.00 | c5323 | 2026-06-11T11:00:00Z | 1666.79 | TARGET_HIT | 45 | 126.37 | 0.0505 | 85.70 | 0.0343 |
| 129 | c5324 | 2026-06-11T12:00:00Z | 1651.55 | 4.00 | c5329 | 2026-06-11T17:00:00Z | 1688.80 | TARGET_HIT | 5 | 225.55 | 0.0902 | 184.88 | 0.0740 |
| 130 | c5475 | 2026-06-17T19:00:00Z | 1734.78 | 4.00 | c5481 | 2026-06-18T01:00:00Z | 1755.05 | TARGET_HIT | 6 | 116.84 | 0.0467 | 76.18 | 0.0305 |
| 131 | c5483 | 2026-06-18T03:00:00Z | 1744.24 | 4.00 | c5495 | 2026-06-18T15:00:00Z | 1682.34 | STOP_ATR | 12 | -354.88 | -0.1420 | -395.55 | -0.1582 |
| 132 | c5496 | 2026-06-18T16:00:00Z | 1686.99 | 4.00 | c5500 | 2026-06-18T20:00:00Z | 1710.58 | TARGET_HIT | 4 | 139.83 | 0.0559 | 99.17 | 0.0397 |
| 133 | c5501 | 2026-06-18T21:00:00Z | 1708.38 | 4.00 | c5534 | 2026-06-20T06:00:00Z | 1727.77 | TARGET_HIT | 33 | 113.50 | 0.0454 | 72.83 | 0.0291 |
| 134 | c5541 | 2026-06-20T13:00:00Z | 1717.46 | 4.00 | c5543 | 2026-06-20T15:00:00Z | 1740.71 | TARGET_HIT | 2 | 135.37 | 0.0541 | 94.71 | 0.0379 |
| 135 | c5573 | 2026-06-21T21:00:00Z | 1718.51 | 4.00 | c5577 | 2026-06-22T01:00:00Z | 1743.81 | TARGET_HIT | 4 | 147.22 | 0.0589 | 106.55 | 0.0426 |
| 136 | c5606 | 2026-06-23T06:00:00Z | 1692.28 | 4.00 | c5639 | 2026-06-24T15:00:00Z | 1618.33 | STOP_ATR | 33 | -436.98 | -0.1748 | -477.65 | -0.1911 |
| 137 | c5640 | 2026-06-24T16:00:00Z | 1589.83 | 4.00 | c5644 | 2026-06-24T20:00:00Z | 1613.71 | TARGET_HIT | 4 | 150.20 | 0.0601 | 109.54 | 0.0438 |
| 138 | c5645 | 2026-06-24T21:00:00Z | 1621.18 | 4.00 | c5653 | 2026-06-25T05:00:00Z | 1645.81 | TARGET_HIT | 8 | 151.93 | 0.0608 | 111.26 | 0.0445 |
| 139 | c5654 | 2026-06-25T06:00:00Z | 1653.85 | 4.00 | c5661 | 2026-06-25T13:00:00Z | 1538.06 | STOP_ATR | 7 | -700.12 | -0.2800 | -740.79 | -0.2963 |
| 140 | c5662 | 2026-06-25T14:00:00Z | 1568.34 | 4.00 | c5709 | 2026-06-27T13:00:00Z | 1592.17 | TARGET_HIT | 47 | 151.94 | 0.0608 | 111.28 | 0.0445 |
| 141 | c5739 | 2026-06-28T19:00:00Z | 1564.69 | 4.00 | c5747 | 2026-06-29T03:00:00Z | 1584.81 | TARGET_HIT | 8 | 128.59 | 0.0514 | 87.92 | 0.0352 |
| 142 | c5780 | 2026-06-30T12:00:00Z | 1552.91 | 4.00 | c5784 | 2026-06-30T16:00:00Z | 1572.56 | TARGET_HIT | 4 | 126.54 | 0.0506 | 85.87 | 0.0343 |
| 143 | c5963 | 2026-07-08T03:00:00Z | 1751.78 | 4.00 | c6010 | 2026-07-10T02:00:00Z | 1772.81 | TARGET_HIT | 47 | 120.05 | 0.0480 | 79.38 | 0.0318 |
| 144 | c6092 | 2026-07-13T12:00:00Z | 1772.29 | 4.00 | c6114 | 2026-07-14T10:00:00Z | 1800.15 | TARGET_HIT | 22 | 157.20 | 0.0629 | 116.53 | 0.0466 |
| 145 | c6181 | 2026-07-17T05:00:00Z | 1823.90 | 4.00 | c6194 | 2026-07-17T18:00:00Z | 1847.01 | TARGET_HIT | 13 | 126.71 | 0.0507 | 86.04 | 0.0344 |
| 146 | c6195 | 2026-07-17T19:00:00Z | 1843.92 | 4.00 | c6226 | 2026-07-19T02:00:00Z | 1871.42 | TARGET_HIT | 31 | 149.14 | 0.0597 | 108.47 | 0.0434 |
| 147 | c6254 | 2026-07-20T06:00:00Z | 1849.62 | 4.00 | c6259 | 2026-07-20T11:00:00Z | 1893.22 | TARGET_HIT | 5 | 235.72 | 0.0943 | 195.06 | 0.0780 |
| 148 | c6337 | 2026-07-23T17:00:00Z | 1878.42 | 4.00 | c6407 | 2026-07-26T15:00:00Z | 1914.49 | TARGET_HIT | 70 | 192.02 | 0.0768 | 151.35 | 0.0605 |
| 149 | c6525 | 2026-07-31T13:00:00Z | 1867.30 | 4.00 | c6581 | 2026-08-02T21:00:00Z | 1890.52 | TARGET_HIT | 56 | 124.35 | 0.0497 | 83.68 | 0.0335 |
| 150 | c6584 | 2026-08-03T00:00:00Z | 1873.83 | 4.00 | c6648 | 2026-08-05T16:00:00Z | 1895.81 | TARGET_HIT | 64 | 117.30 | 0.0469 | 76.63 | 0.0307 |
| 151 | c6766 | 2026-08-10T14:00:00Z | 1893.64 | 4.00 | c6811 | 2026-08-12T11:00:00Z | 1915.72 | TARGET_HIT | 45 | 116.60 | 0.0466 | 75.93 | 0.0304 |
| 152 | c6818 | 2026-08-12T18:00:00Z | 1885.62 | 4.00 | c6914 | 2026-08-16T18:00:00Z | 1885.59 | TIME_STOP | 96 | -0.16 | -0.0001 | -40.83 | -0.0163 |
| 153 | c7202 | 2026-08-28T18:00:00Z | 2428.86 | 4.00 | c7231 | 2026-08-29T23:00:00Z | 2457.51 | TARGET_HIT | 29 | 117.96 | 0.0472 | 77.29 | 0.0309 |
| 154 | c7255 | 2026-08-30T23:00:00Z | 2416.81 | 4.00 | c7264 | 2026-08-31T08:00:00Z | 2446.27 | TARGET_HIT | 9 | 121.90 | 0.0488 | 81.23 | 0.0325 |
| 155 | c7265 | 2026-08-31T09:00:00Z | 2446.53 | 4.00 | c7273 | 2026-08-31T17:00:00Z | 2475.31 | TARGET_HIT | 8 | 117.64 | 0.0471 | 76.97 | 0.0308 |
| 156 | c7293 | 2026-09-01T13:00:00Z | 2444.00 | 4.00 | c7342 | 2026-09-03T14:00:00Z | 2489.31 | TARGET_HIT | 49 | 185.39 | 0.0742 | 144.72 | 0.0579 |
| 157 | c7493 | 2026-09-09T21:00:00Z | 2461.86 | 4.00 | c7532 | 2026-09-11T12:00:00Z | 2511.29 | TARGET_HIT | 39 | 200.78 | 0.0803 | 160.11 | 0.0640 |
| 158 | c7578 | 2026-09-13T10:00:00Z | 2472.68 | 4.00 | c7584 | 2026-09-13T16:00:00Z | 2504.87 | TARGET_HIT | 6 | 130.18 | 0.0521 | 89.51 | 0.0358 |
| 159 | c7622 | 2026-09-15T06:00:00Z | 2485.92 | 4.00 | c7630 | 2026-09-15T14:00:00Z | 2408.13 | STOP_ATR | 8 | -312.92 | -0.1252 | -353.59 | -0.1414 |
| 160 | c7631 | 2026-09-15T15:00:00Z | 2424.68 | 4.00 | c7676 | 2026-09-17T12:00:00Z | 2459.98 | TARGET_HIT | 45 | 145.59 | 0.0582 | 104.92 | 0.0420 |
| 161 | c7823 | 2026-09-23T15:00:00Z | 2656.47 | 4.00 | c7919 | 2026-09-27T15:00:00Z | 2690.29 | TIME_STOP | 96 | 127.31 | 0.0509 | 86.64 | 0.0347 |
| 162 | c7929 | 2026-09-28T01:00:00Z | 2657.14 | 4.00 | c8025 | 2026-10-02T01:00:00Z | 2715.78 | TIME_STOP | 96 | 220.69 | 0.0883 | 180.02 | 0.0720 |
| 163 | c8145 | 2026-10-07T01:00:00Z | 2657.64 | 4.00 | c8156 | 2026-10-07T12:00:00Z | 2573.09 | STOP_ATR | 11 | -318.14 | -0.1273 | -358.81 | -0.1435 |
| 164 | c8157 | 2026-10-07T13:00:00Z | 2569.57 | 4.00 | c8183 | 2026-10-08T15:00:00Z | 2435.63 | STOP_ATR | 26 | -521.25 | -0.2085 | -561.92 | -0.2248 |
| 165 | c8184 | 2026-10-08T16:00:00Z | 2416.43 | 4.00 | c8186 | 2026-10-08T18:00:00Z | 2447.25 | TARGET_HIT | 2 | 127.54 | 0.0510 | 86.88 | 0.0348 |
| 166 | c8187 | 2026-10-08T19:00:00Z | 2464.57 | 4.00 | c8195 | 2026-10-09T03:00:00Z | 2493.37 | TARGET_HIT | 8 | 116.86 | 0.0467 | 76.19 | 0.0305 |
| 167 | c8196 | 2026-10-09T04:00:00Z | 2487.11 | 4.00 | c8255 | 2026-10-11T15:00:00Z | 2535.91 | TARGET_HIT | 59 | 196.21 | 0.0785 | 155.54 | 0.0622 |
| 168 | c8286 | 2026-10-12T22:00:00Z | 2466.62 | 4.00 | c8291 | 2026-10-13T03:00:00Z | 2509.09 | TARGET_HIT | 5 | 172.18 | 0.0689 | 131.51 | 0.0526 |
| 169 | c8325 | 2026-10-14T13:00:00Z | 2452.70 | 4.00 | c8339 | 2026-10-15T03:00:00Z | 2360.25 | STOP_ATR | 14 | -376.93 | -0.1508 | -417.60 | -0.1670 |
| 170 | c8340 | 2026-10-15T04:00:00Z | 2383.47 | 4.00 | c8351 | 2026-10-15T15:00:00Z | 2440.81 | TARGET_HIT | 11 | 240.57 | 0.0962 | 199.91 | 0.0800 |
| 171 | c8352 | 2026-10-15T16:00:00Z | 2434.63 | 4.00 | c8357 | 2026-10-15T21:00:00Z | 2461.76 | TARGET_HIT | 5 | 111.43 | 0.0446 | 70.77 | 0.0283 |
| 172 | c8358 | 2026-10-15T22:00:00Z | 2455.99 | 4.00 | c8405 | 2026-10-17T21:00:00Z | 2381.25 | STOP_ATR | 47 | -304.32 | -0.1217 | -344.99 | -0.1380 |
| 173 | c8406 | 2026-10-17T22:00:00Z | 2393.39 | 4.00 | c8411 | 2026-10-18T03:00:00Z | 2425.43 | TARGET_HIT | 5 | 133.87 | 0.0535 | 93.20 | 0.0373 |
| 174 | c8421 | 2026-10-18T13:00:00Z | 2396.18 | 4.00 | c8433 | 2026-10-19T01:00:00Z | 2424.29 | TARGET_HIT | 12 | 117.31 | 0.0469 | 76.64 | 0.0307 |
| 175 | c8447 | 2026-10-19T15:00:00Z | 2394.44 | 4.00 | c8470 | 2026-10-20T14:00:00Z | 2472.45 | TARGET_HIT | 23 | 325.80 | 0.1303 | 285.13 | 0.1141 |
| 176 | c8520 | 2026-10-22T16:00:00Z | 2380.46 | 4.00 | c8530 | 2026-10-23T02:00:00Z | 2416.08 | TARGET_HIT | 10 | 149.63 | 0.0599 | 108.97 | 0.0436 |
| 177 | c8532 | 2026-10-23T04:00:00Z | 2394.14 | 4.00 | c8567 | 2026-10-24T15:00:00Z | 2306.73 | STOP_ATR | 35 | -365.10 | -0.1460 | -405.77 | -0.1623 |
| 178 | c8568 | 2026-10-24T16:00:00Z | 2318.19 | 4.00 | c8572 | 2026-10-24T20:00:00Z | 2347.15 | TARGET_HIT | 4 | 124.93 | 0.0500 | 84.26 | 0.0337 |
| 179 | c8573 | 2026-10-24T21:00:00Z | 2340.08 | 4.00 | c8580 | 2026-10-25T04:00:00Z | 2368.11 | TARGET_HIT | 7 | 119.78 | 0.0479 | 79.11 | 0.0316 |
| 180 | c8581 | 2026-10-25T05:00:00Z | 2353.48 | 4.00 | c8677 | 2026-10-29T05:00:00Z | 2323.09 | TIME_STOP | 96 | -129.13 | -0.0517 | -169.80 | -0.0679 |

Intent bị pipeline từ chối:

- c513: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c514: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c515: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c516: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c517: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c518: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c520: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c521: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c522: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c523: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c524: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c525: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c526: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c527: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c530: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c531: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c532: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c533: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c534: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c535: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c537: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c538: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c539: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c540: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c541: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c542: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c543: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c544: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c547: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c548: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c549: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c550: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c551: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c552: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c553: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c554: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c555: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c556: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c557: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c558: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c559: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c560: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c561: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c562: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c563: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c564: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c565: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c566: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c567: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c568: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c569: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c570: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c571: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c572: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c573: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c574: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c575: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c576: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c577: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c578: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c579: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c580: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c581: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c582: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c583: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c584: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c585: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c586: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c587: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c588: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c589: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c590: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c591: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c592: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c593: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c594: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c595: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c596: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c597: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c598: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c599: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c600: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c601: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c602: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c603: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c604: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c605: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c606: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 114 bps, kế hoạch 110 bps
- c725: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c726: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c727: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c728: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c729: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c730: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c731: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c732: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c733: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c734: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c735: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c736: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c737: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c738: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c739: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c740: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c741: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c742: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c743: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c744: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c745: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c746: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c747: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c748: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c749: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c750: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c751: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c752: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c753: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c754: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c755: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c756: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c757: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c758: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c759: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c760: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c761: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c762: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c763: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c764: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c765: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c766: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c767: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c768: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c769: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c770: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c771: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c772: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c773: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c774: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c775: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c776: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c777: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c778: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c779: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c780: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c781: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c782: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c783: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c784: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c785: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c786: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c787: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c788: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c789: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c790: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c791: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c792: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c793: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c794: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c795: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c796: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c797: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c798: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c799: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c800: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c801: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c802: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c803: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c804: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c805: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c806: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c807: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c808: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c809: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c810: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c811: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c812: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c813: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c814: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c815: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 113 bps, kế hoạch 110 bps
- c865: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c866: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c867: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c868: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c869: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c872: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c873: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c874: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c875: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c876: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c877: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c878: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c879: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c880: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c881: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c882: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c883: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c884: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c885: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c886: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c887: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c888: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c889: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c890: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c891: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c892: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c893: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c894: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c895: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c896: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c897: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c898: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c899: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c900: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c901: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c902: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c903: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c904: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c905: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c906: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c907: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c908: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c909: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c910: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c911: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c912: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c913: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c914: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c915: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c916: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c917: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c918: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c919: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c920: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c921: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c922: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c923: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c924: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c925: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c926: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c927: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c928: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c929: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c930: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c931: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c932: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c933: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c934: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c935: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c936: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c937: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c938: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c939: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c940: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c941: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c942: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c943: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c944: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c945: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c946: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c947: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c948: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c949: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c950: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c951: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c952: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c953: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c954: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c955: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c956: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c957: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c958: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 120 bps, kế hoạch 110 bps
- c1000: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1001: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1002: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1003: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1004: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1005: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1006: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1007: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1008: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1011: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1013: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1014: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1015: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1016: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1017: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1018: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1019: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1020: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1021: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1022: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1023: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1024: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1025: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1026: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1041: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1042: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1043: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1044: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1045: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1046: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1047: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1048: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1049: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1050: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1051: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1052: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1053: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1102: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1125: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1126: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1127: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1128: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1139: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1140: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1141: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1142: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1143: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1144: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1145: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1146: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1147: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1148: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1149: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1150: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1151: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1152: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1153: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1154: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1155: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1156: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1157: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1158: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1159: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1160: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1161: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1162: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1163: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1164: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1165: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1166: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1167: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1168: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1169: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1170: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1171: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1172: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1173: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1174: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1175: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1176: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1177: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1178: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1179: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1180: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1181: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1182: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1183: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1184: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1185: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1186: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1187: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1188: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1189: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1190: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1191: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1192: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1193: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1194: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1195: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1196: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1197: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1198: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1199: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1200: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1201: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1202: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1203: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1204: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1205: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1206: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1207: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1208: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1209: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1210: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1211: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1212: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1213: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1214: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1215: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1216: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1217: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1218: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c1310: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1317: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c1714: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1715: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1716: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1717: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 121 bps, kế hoạch 110 bps
- c1843: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1844: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1845: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1846: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1847: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1848: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1849: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1850: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1851: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1852: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1853: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1854: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1855: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1856: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1857: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1858: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1859: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1860: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1861: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1862: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1863: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1864: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1865: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1866: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1867: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1868: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1869: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1870: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1871: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1872: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1873: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1874: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1875: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1876: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1877: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1878: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 125 bps, kế hoạch 110 bps
- c1947: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1948: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1949: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1950: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1951: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1952: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1953: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1954: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1955: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1956: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1957: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1958: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1959: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1960: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1961: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1962: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1963: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1964: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1965: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1966: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1967: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1968: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1969: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1970: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1971: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1972: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1973: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1974: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1975: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1976: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1977: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1978: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1979: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1980: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1981: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1982: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1983: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1987: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1991: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1992: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1993: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1994: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1995: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1996: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1997: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1998: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c1999: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2000: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2001: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2002: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2003: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2004: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2005: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2006: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2007: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2008: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2009: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2010: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2011: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2012: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2013: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2014: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2015: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2016: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2017: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2018: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2019: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2020: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2021: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2022: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2023: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2024: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2025: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2026: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2027: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2028: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2029: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2030: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2031: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2034: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2035: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2036: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2037: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 117 bps, kế hoạch 110 bps
- c2049: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2054: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2055: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2056: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2057: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2058: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2059: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2060: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2061: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2062: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2063: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2064: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2065: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2066: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2067: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2068: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2069: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2070: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2071: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2072: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2073: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2074: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2075: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2076: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2077: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2078: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2079: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2080: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2081: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2082: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2083: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2084: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2085: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2086: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2087: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2088: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2089: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2090: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2091: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2092: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2093: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2094: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2095: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2096: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2097: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2098: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2099: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2100: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2101: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2102: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2103: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2104: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2105: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2106: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2107: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2108: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2109: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2110: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2111: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2112: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2113: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2114: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2115: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2116: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2117: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2118: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2119: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2120: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2121: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2122: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2123: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2124: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2125: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2126: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2127: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2128: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2129: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2130: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2131: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2132: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c2133: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 116 bps, kế hoạch 110 bps
- c7830: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7838: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7839: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7848: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7850: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7851: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7852: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7853: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7855: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7856: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7857: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7864: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7865: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7866: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7867: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7868: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7869: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7870: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7871: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7874: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7875: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7878: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7879: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7880: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7881: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7882: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7883: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7884: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7885: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7887: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7888: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7890: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7891: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7892: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7893: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7894: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7895: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7896: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7897: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7901: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7902: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7903: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7904: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7905: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7906: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7907: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7908: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7909: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7910: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7911: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7912: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7913: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7914: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7915: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7916: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7917: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7918: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7940: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7941: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7944: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7945: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7946: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7950: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7951: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7958: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7959: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7960: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7961: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7962: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7963: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7964: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7965: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7966: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7970: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7971: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7972: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7985: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7986: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7987: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7988: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7989: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7992: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c7998: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8001: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8002: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8003: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8004: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8005: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8006: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8008: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8009: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8010: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8011: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8012: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8013: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8014: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8017: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8018: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8019: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8020: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8021: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8022: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8023: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps
- c8024: runner=TARGET_HIT · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 112 bps, kế hoạch 110 bps

### 3.5 V25 — vốn 25 USD — required 61.18 bps (đối chiếu cổng kinh tế §61)

Mọi ENTRY:

| # | Chu kỳ (i) | Thời điểm (UTC) | Giá vào | Loại | Lý do §108 | orderUsd | BUY LEVEL | spacing bps | required bps | Regime | pipeline |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | c399 | 2025-11-18T07:00:00Z | 3024.33 | ENTRY | ENTRY_READY | 25.00 | 3124.45 | 137.99 | 61.18 | sideways | true |
| 2 | c412 | 2025-11-18T20:00:00Z | 3122.92 | ENTRY | ENTRY_READY | 25.00 | 3130.85 | 117.54 | 61.18 | sideways | true |
| 3 | c432 | 2025-11-19T16:00:00Z | 2950.25 | ENTRY | ENTRY_READY | 25.00 | 3067.38 | 125.89 | 61.18 | sideways | true |
| 4 | c438 | 2025-11-19T22:00:00Z | 2984.70 | ENTRY | ENTRY_READY | 25.00 | 3065.55 | 131.85 | 61.18 | sideways | true |
| 5 | c440 | 2025-11-20T00:00:00Z | 3019.20 | ENTRY | ENTRY_READY | 25.00 | 3066.60 | 128.45 | 61.18 | sideways | true |
| 6 | c457 | 2025-11-20T17:00:00Z | 2833.85 | ENTRY | ENTRY_READY | 25.00 | 3018.00 | 132.68 | 61.18 | sideways | true |
| 7 | c462 | 2025-11-20T22:00:00Z | 2886.46 | ENTRY | ENTRY_READY | 25.00 | 3008.39 | 132.58 | 61.18 | sideways | true |
| 8 | c472 | 2025-11-21T08:00:00Z | 2738.25 | ENTRY | ENTRY_READY | 25.00 | 2982.43 | 157.74 | 61.18 | sideways | true |
| 9 | c511 | 2025-11-22T23:00:00Z | 2770.18 | ENTRY | ENTRY_READY | 25.00 | 2803.00 | 110.00 | 61.18 | sideways | true |
| 10 | c519 | 2025-11-23T07:00:00Z | 2793.95 | ENTRY | ENTRY_READY | 25.00 | 2803.00 | 110.00 | 61.18 | sideways | true |
| 11 | c528 | 2025-11-23T16:00:00Z | 2800.39 | ENTRY | ENTRY_READY | 25.00 | 2803.00 | 110.00 | 61.18 | sideways | true |
| 12 | c535 | 2025-11-23T23:00:00Z | 2802.19 | ENTRY | ENTRY_READY | 25.00 | 2803.00 | 110.00 | 61.18 | sideways | true |
| 13 | c545 | 2025-11-24T09:00:00Z | 2797.61 | ENTRY | ENTRY_READY | 25.00 | 2803.00 | 110.00 | 61.18 | sideways | true |
| 14 | c704 | 2025-12-01T00:00:00Z | 2836.78 | ENTRY | ENTRY_READY | 25.00 | 2989.47 | 110.00 | 61.18 | sideways | true |
| 15 | c720 | 2025-12-01T16:00:00Z | 2731.97 | ENTRY | ENTRY_READY | 25.00 | 2975.61 | 110.00 | 61.18 | sideways | true |
| 16 | c726 | 2025-12-01T22:00:00Z | 2797.15 | ENTRY | ENTRY_READY | 25.00 | 2971.94 | 110.00 | 61.18 | sideways | true |
| 17 | c742 | 2025-12-02T14:00:00Z | 2895.00 | ENTRY | ENTRY_READY | 25.00 | 2961.77 | 110.00 | 61.18 | sideways | true |
| 18 | c818 | 2025-12-05T18:00:00Z | 3007.40 | ENTRY | ENTRY_READY | 25.00 | 3026.33 | 110.00 | 61.18 | sideways | true |
| 19 | c862 | 2025-12-07T14:00:00Z | 2942.75 | ENTRY | ENTRY_READY | 25.00 | 3053.65 | 110.00 | 61.18 | sideways | true |
| 20 | c864 | 2025-12-07T16:00:00Z | 3040.05 | ENTRY | ENTRY_READY | 25.00 | 3053.65 | 110.00 | 61.18 | sideways | true |
| 21 | c870 | 2025-12-07T22:00:00Z | 3033.21 | ENTRY | ENTRY_READY | 25.00 | 3053.65 | 110.00 | 61.18 | sideways | true |
| 22 | c983 | 2025-12-12T15:00:00Z | 3071.22 | ENTRY | ENTRY_READY | 25.00 | 3205.13 | 110.00 | 61.18 | sideways | true |
| 23 | c1001 | 2025-12-13T09:00:00Z | 3118.19 | ENTRY | ENTRY_READY | 25.00 | 3205.13 | 110.00 | 61.18 | sideways | true |
| 24 | c1054 | 2025-12-15T14:00:00Z | 3049.01 | ENTRY | ENTRY_READY | 25.00 | 3078.94 | 110.00 | 61.18 | sideways | true |
| 25 | c1058 | 2025-12-15T18:00:00Z | 2938.12 | ENTRY | ENTRY_READY | 25.00 | 3076.62 | 110.00 | 61.18 | sideways | true |
| 26 | c1103 | 2025-12-17T15:00:00Z | 2904.87 | ENTRY | ENTRY_READY | 25.00 | 2970.53 | 110.00 | 61.18 | sideways | true |
| 27 | c1126 | 2025-12-18T14:00:00Z | 2950.44 | ENTRY | ENTRY_READY | 25.00 | 2970.53 | 110.00 | 61.18 | sideways | true |
| 28 | c1131 | 2025-12-18T19:00:00Z | 2782.20 | ENTRY | ENTRY_READY | 25.00 | 2905.56 | 129.05 | 61.18 | sideways | true |
| 29 | c1134 | 2025-12-18T22:00:00Z | 2829.64 | ENTRY | ENTRY_READY | 25.00 | 2904.19 | 121.52 | 61.18 | sideways | true |
| 30 | c1245 | 2025-12-23T13:00:00Z | 2941.91 | ENTRY | ENTRY_READY | 25.00 | 2946.98 | 110.00 | 61.18 | sideways | true |
| 31 | c1318 | 2025-12-26T14:00:00Z | 2917.48 | ENTRY | ENTRY_READY | 25.00 | 2918.25 | 110.00 | 61.18 | sideways | true |
| 32 | c1622 | 2026-01-08T06:00:00Z | 3105.34 | ENTRY | ENTRY_READY | 25.00 | 3134.95 | 110.00 | 61.18 | sideways | true |
| 33 | c1823 | 2026-01-16T15:00:00Z | 3264.51 | ENTRY | ENTRY_READY | 25.00 | 3267.27 | 110.00 | 61.18 | sideways | true |
| 34 | c1880 | 2026-01-19T00:00:00Z | 3212.46 | ENTRY | ENTRY_READY | 25.00 | 3273.18 | 110.00 | 61.18 | sideways | true |
| 35 | c1913 | 2026-01-20T09:00:00Z | 3094.36 | ENTRY | ENTRY_READY | 25.00 | 3257.15 | 110.00 | 61.18 | sideways | true |
| 36 | c1922 | 2026-01-20T18:00:00Z | 2992.02 | ENTRY | ENTRY_READY | 25.00 | 3255.58 | 110.00 | 61.18 | sideways | true |
| 37 | c1945 | 2026-01-21T17:00:00Z | 2904.01 | ENTRY | ENTRY_READY | 25.00 | 3172.04 | 110.00 | 61.18 | sideways | true |
| 38 | c1948 | 2026-01-21T20:00:00Z | 3032.09 | ENTRY | ENTRY_READY | 25.00 | 3158.94 | 126.43 | 61.18 | sideways | true |
| 39 | c1967 | 2026-01-22T15:00:00Z | 2942.24 | ENTRY | ENTRY_READY | 25.00 | 3006.83 | 110.00 | 61.18 | sideways | true |
| 40 | c1981 | 2026-01-23T05:00:00Z | 2968.64 | ENTRY | ENTRY_READY | 25.00 | 2972.75 | 110.00 | 61.18 | sideways | true |
| 41 | c2043 | 2026-01-25T19:00:00Z | 2813.00 | ENTRY | ENTRY_READY | 25.00 | 2924.04 | 110.00 | 61.18 | sideways | true |
| 42 | c2050 | 2026-01-26T02:00:00Z | 2865.97 | ENTRY | ENTRY_READY | 25.00 | 2921.05 | 110.00 | 61.18 | sideways | true |
| 43 | c2056 | 2026-01-26T08:00:00Z | 2912.29 | ENTRY | ENTRY_READY | 25.00 | 2921.05 | 110.00 | 61.18 | sideways | true |
| 44 | c2081 | 2026-01-27T09:00:00Z | 2908.01 | ENTRY | ENTRY_READY | 25.00 | 2921.05 | 110.00 | 61.18 | sideways | true |
| 45 | c2134 | 2026-01-29T14:00:00Z | 2876.45 | ENTRY | ENTRY_READY | 25.00 | 2904.24 | 110.00 | 61.18 | sideways | true |
| 46 | c2139 | 2026-01-29T19:00:00Z | 2797.50 | ENTRY | ENTRY_READY | 25.00 | 2904.24 | 110.00 | 61.18 | sideways | true |
| 47 | c2165 | 2026-01-30T21:00:00Z | 2704.72 | ENTRY | ENTRY_READY | 25.00 | 2899.40 | 126.67 | 61.18 | sideways | true |
| 48 | c2183 | 2026-01-31T15:00:00Z | 2534.34 | ENTRY | ENTRY_READY | 25.00 | 2798.82 | 110.70 | 61.18 | sideways | true |
| 49 | c2197 | 2026-02-01T05:00:00Z | 2430.91 | ENTRY | ENTRY_READY | 25.00 | 2704.28 | 137.51 | 61.18 | sideways | true |
| 50 | c2209 | 2026-02-01T17:00:00Z | 2314.63 | ENTRY | ENTRY_READY | 25.00 | 2678.85 | 153.28 | 61.18 | sideways | true |
| 51 | c2211 | 2026-02-01T19:00:00Z | 2320.62 | ENTRY | ENTRY_READY | 25.00 | 2668.53 | 159.07 | 61.18 | sideways | true |
| 52 | c2232 | 2026-02-02T16:00:00Z | 2358.99 | ENTRY | ENTRY_READY | 25.00 | 2424.19 | 177.92 | 61.18 | sideways | true |
| 53 | c2255 | 2026-02-03T15:00:00Z | 2303.32 | ENTRY | ENTRY_READY | 25.00 | 2334.35 | 133.94 | 61.18 | sideways | true |
| 54 | c2259 | 2026-02-03T19:00:00Z | 2205.75 | ENTRY | ENTRY_READY | 25.00 | 2310.42 | 180.99 | 61.18 | sideways | true |
| 55 | c2261 | 2026-02-03T21:00:00Z | 2283.99 | ENTRY | ENTRY_READY | 25.00 | 2305.65 | 201.67 | 61.18 | sideways | true |
| 56 | c2279 | 2026-02-04T15:00:00Z | 2151.96 | ENTRY | ENTRY_READY | 25.00 | 2276.61 | 160.60 | 61.18 | sideways | true |
| 57 | c2284 | 2026-02-04T20:00:00Z | 2172.25 | ENTRY | ENTRY_READY | 25.00 | 2258.98 | 182.30 | 61.18 | sideways | true |
| 58 | c2304 | 2026-02-05T16:00:00Z | 1998.70 | ENTRY | ENTRY_READY | 25.00 | 2215.12 | 218.38 | 61.18 | sideways | true |
| 59 | c2312 | 2026-02-06T00:00:00Z | 1870.90 | ENTRY | ENTRY_READY | 25.00 | 2177.85 | 292.26 | 61.18 | sideways | true |
| 60 | c2314 | 2026-02-06T02:00:00Z | 1907.60 | ENTRY | ENTRY_READY | 25.00 | 2178.17 | 283.74 | 61.18 | sideways | true |
| 61 | c2327 | 2026-02-06T15:00:00Z | 1980.66 | ENTRY | ENTRY_READY | 25.00 | 2117.58 | 207.64 | 61.18 | sideways | true |
| 62 | c2329 | 2026-02-06T17:00:00Z | 2067.41 | ENTRY | ENTRY_READY | 25.00 | 2117.36 | 208.68 | 61.18 | sideways | true |
| 63 | c2369 | 2026-02-08T09:00:00Z | 2100.40 | ENTRY | ENTRY_READY | 25.00 | 2138.01 | 111.64 | 61.18 | sideways | true |
| 64 | c2372 | 2026-02-08T12:00:00Z | 2131.43 | ENTRY | ENTRY_READY | 25.00 | 2138.06 | 111.38 | 61.18 | sideways | true |
| 65 | c2394 | 2026-02-09T10:00:00Z | 2022.76 | ENTRY | ENTRY_READY | 25.00 | 2039.48 | 112.98 | 61.18 | sideways | true |
| 66 | c2414 | 2026-02-10T06:00:00Z | 2009.40 | ENTRY | ENTRY_READY | 25.00 | 2036.86 | 125.80 | 61.18 | sideways | true |
| 67 | c2426 | 2026-02-10T18:00:00Z | 2009.36 | ENTRY | ENTRY_READY | 25.00 | 2038.31 | 118.70 | 61.18 | sideways | true |
| 68 | c2442 | 2026-02-11T10:00:00Z | 1939.53 | ENTRY | ENTRY_READY | 25.00 | 2048.24 | 110.00 | 61.18 | sideways | true |
| 69 | c2454 | 2026-02-11T22:00:00Z | 1951.29 | ENTRY | ENTRY_READY | 25.00 | 2027.49 | 118.72 | 61.18 | sideways | true |
| 70 | c2463 | 2026-02-12T07:00:00Z | 1967.89 | ENTRY | ENTRY_READY | 25.00 | 2001.56 | 110.00 | 61.18 | sideways | true |
| 71 | c2467 | 2026-02-12T11:00:00Z | 1989.02 | ENTRY | ENTRY_READY | 25.00 | 2001.56 | 110.00 | 61.18 | sideways | true |
| 72 | c2473 | 2026-02-12T17:00:00Z | 1910.51 | ENTRY | ENTRY_READY | 25.00 | 1992.61 | 110.00 | 61.18 | sideways | true |
| 73 | c2479 | 2026-02-12T23:00:00Z | 1947.94 | ENTRY | ENTRY_READY | 25.00 | 1986.90 | 110.00 | 61.18 | sideways | true |
| 74 | c2546 | 2026-02-15T18:00:00Z | 1959.77 | ENTRY | ENTRY_READY | 25.00 | 1968.22 | 110.00 | 61.18 | sideways | true |
| 75 | c2567 | 2026-02-16T15:00:00Z | 1956.61 | ENTRY | ENTRY_READY | 25.00 | 1968.22 | 110.00 | 61.18 | sideways | true |
| 76 | c2586 | 2026-02-17T10:00:00Z | 1967.02 | ENTRY | ENTRY_READY | 25.00 | 1968.22 | 110.00 | 61.18 | sideways | true |
| 77 | c2590 | 2026-02-17T14:00:00Z | 1948.61 | ENTRY | ENTRY_READY | 25.00 | 1968.22 | 110.00 | 61.18 | sideways | true |
| 78 | c2593 | 2026-02-17T17:00:00Z | 1966.41 | ENTRY | ENTRY_READY | 25.00 | 1968.22 | 110.00 | 61.18 | sideways | true |
| 79 | c2618 | 2026-02-18T18:00:00Z | 1952.78 | ENTRY | ENTRY_READY | 25.00 | 1968.22 | 110.00 | 61.18 | sideways | true |
| 80 | c2633 | 2026-02-19T09:00:00Z | 1963.90 | ENTRY | ENTRY_READY | 25.00 | 1968.22 | 110.00 | 61.18 | sideways | true |
| 81 | c2713 | 2026-02-22T17:00:00Z | 1940.44 | ENTRY | ENTRY_READY | 25.00 | 1945.30 | 110.00 | 61.18 | sideways | true |
| 82 | c2722 | 2026-02-23T02:00:00Z | 1863.30 | ENTRY | ENTRY_READY | 25.00 | 1941.97 | 110.00 | 61.18 | sideways | true |
| 83 | c2728 | 2026-02-23T08:00:00Z | 1880.56 | ENTRY | ENTRY_READY | 25.00 | 1938.97 | 110.00 | 61.18 | sideways | true |
| 84 | c2730 | 2026-02-23T10:00:00Z | 1913.75 | ENTRY | ENTRY_READY | 25.00 | 1938.13 | 110.00 | 61.18 | sideways | true |
| 85 | c2746 | 2026-02-24T02:00:00Z | 1843.56 | ENTRY | ENTRY_READY | 25.00 | 1938.13 | 110.00 | 61.18 | sideways | true |
| 86 | c2770 | 2026-02-25T02:00:00Z | 1920.86 | ENTRY | ENTRY_READY | 25.00 | 1938.13 | 110.00 | 61.18 | sideways | true |
| 87 | c2846 | 2026-02-28T06:00:00Z | 1842.86 | ENTRY | ENTRY_READY | 25.00 | 1939.63 | 110.00 | 61.18 | sideways | true |
| 88 | c2848 | 2026-02-28T08:00:00Z | 1852.64 | ENTRY | ENTRY_READY | 25.00 | 1939.63 | 110.00 | 61.18 | sideways | true |
| 89 | c2854 | 2026-02-28T14:00:00Z | 1887.81 | ENTRY | ENTRY_READY | 25.00 | 1939.63 | 110.00 | 61.18 | sideways | true |
| 90 | c2884 | 2026-03-01T20:00:00Z | 1913.92 | ENTRY | ENTRY_READY | 25.00 | 1936.31 | 127.13 | 61.18 | sideways | true |
| 91 | c2900 | 2026-03-02T12:00:00Z | 1938.50 | ENTRY | ENTRY_READY | 25.00 | 1939.63 | 110.00 | 61.18 | sideways | true |
| 92 | c2998 | 2026-03-06T14:00:00Z | 1981.66 | ENTRY | ENTRY_READY | 25.00 | 2016.04 | 110.00 | 61.18 | sideways | true |
| 93 | c3062 | 2026-03-09T06:00:00Z | 1985.15 | ENTRY | ENTRY_READY | 25.00 | 2016.04 | 110.00 | 61.18 | sideways | true |
| 94 | c3074 | 2026-03-09T18:00:00Z | 2011.84 | ENTRY | ENTRY_READY | 25.00 | 2016.04 | 110.00 | 61.18 | sideways | true |
| 95 | c3109 | 2026-03-11T05:00:00Z | 2014.64 | ENTRY | ENTRY_READY | 25.00 | 2016.04 | 110.00 | 61.18 | sideways | true |
| 96 | c3284 | 2026-03-18T12:00:00Z | 2237.51 | ENTRY | ENTRY_READY | 25.00 | 2246.78 | 110.00 | 61.18 | sideways | true |
| 97 | c3304 | 2026-03-19T08:00:00Z | 2160.63 | ENTRY | ENTRY_READY | 25.00 | 2250.78 | 110.00 | 61.18 | sideways | true |
| 98 | c3306 | 2026-03-19T10:00:00Z | 2172.73 | ENTRY | ENTRY_READY | 25.00 | 2250.78 | 110.00 | 61.18 | sideways | true |
| 99 | c3368 | 2026-03-22T00:00:00Z | 2087.55 | ENTRY | ENTRY_READY | 25.00 | 2130.28 | 110.00 | 61.18 | sideways | true |
| 100 | c3372 | 2026-03-22T04:00:00Z | 2119.24 | ENTRY | ENTRY_READY | 25.00 | 2130.28 | 110.00 | 61.18 | sideways | true |
| 101 | c3390 | 2026-03-22T22:00:00Z | 2062.74 | ENTRY | ENTRY_READY | 25.00 | 2121.75 | 110.00 | 61.18 | sideways | true |
| 102 | c3433 | 2026-03-24T17:00:00Z | 2109.58 | ENTRY | ENTRY_READY | 25.00 | 2121.75 | 110.00 | 61.18 | sideways | true |
| 103 | c3469 | 2026-03-26T05:00:00Z | 2120.10 | ENTRY | ENTRY_READY | 25.00 | 2121.75 | 110.00 | 61.18 | sideways | true |
| 104 | c3482 | 2026-03-26T18:00:00Z | 2047.07 | ENTRY | ENTRY_READY | 25.00 | 2122.05 | 110.00 | 61.18 | sideways | true |
| 105 | c3490 | 2026-03-27T02:00:00Z | 2068.02 | ENTRY | ENTRY_READY | 25.00 | 2122.05 | 110.00 | 61.18 | sideways | true |
| 106 | c3499 | 2026-03-27T11:00:00Z | 1991.53 | ENTRY | ENTRY_READY | 25.00 | 2122.05 | 110.00 | 61.18 | sideways | true |
| 107 | c3526 | 2026-03-28T14:00:00Z | 2020.91 | ENTRY | ENTRY_READY | 25.00 | 2049.40 | 110.00 | 61.18 | sideways | true |
| 108 | c3565 | 2026-03-30T05:00:00Z | 2047.91 | ENTRY | ENTRY_READY | 25.00 | 2049.40 | 110.00 | 61.18 | sideways | true |
| 109 | c3577 | 2026-03-30T17:00:00Z | 2041.86 | ENTRY | ENTRY_READY | 25.00 | 2049.40 | 110.00 | 61.18 | sideways | true |
| 110 | c3592 | 2026-03-31T08:00:00Z | 2039.87 | ENTRY | ENTRY_READY | 25.00 | 2049.40 | 110.00 | 61.18 | sideways | true |
| 111 | c3598 | 2026-03-31T14:00:00Z | 2045.90 | ENTRY | ENTRY_READY | 25.00 | 2049.40 | 110.00 | 61.18 | sideways | true |
| 112 | c3643 | 2026-04-02T11:00:00Z | 2033.20 | ENTRY | ENTRY_READY | 25.00 | 2036.36 | 110.00 | 61.18 | sideways | true |
| 113 | c3716 | 2026-04-05T12:00:00Z | 2028.60 | ENTRY | ENTRY_READY | 25.00 | 2032.61 | 110.00 | 61.18 | sideways | true |
| 114 | c3882 | 2026-04-12T10:00:00Z | 2201.73 | ENTRY | ENTRY_READY | 25.00 | 2203.85 | 110.00 | 61.18 | sideways | true |
| 115 | c4047 | 2026-04-19T07:00:00Z | 2316.10 | ENTRY | ENTRY_READY | 25.00 | 2320.50 | 110.00 | 61.18 | sideways | true |
| 116 | c4247 | 2026-04-27T15:00:00Z | 2275.08 | ENTRY | ENTRY_READY | 25.00 | 2293.68 | 110.00 | 61.18 | sideways | true |
| 117 | c4258 | 2026-04-28T02:00:00Z | 2288.88 | ENTRY | ENTRY_READY | 25.00 | 2293.68 | 110.00 | 61.18 | sideways | true |
| 118 | c4295 | 2026-04-29T15:00:00Z | 2272.88 | ENTRY | ENTRY_READY | 25.00 | 2288.68 | 110.00 | 61.18 | sideways | true |
| 119 | c4348 | 2026-05-01T20:00:00Z | 2284.78 | ENTRY | ENTRY_READY | 25.00 | 2288.68 | 110.00 | 61.18 | sideways | true |
| 120 | c4472 | 2026-05-07T00:00:00Z | 2329.91 | ENTRY | ENTRY_READY | 25.00 | 2333.78 | 110.00 | 61.18 | sideways | true |
| 121 | c4564 | 2026-05-10T20:00:00Z | 2328.72 | ENTRY | ENTRY_READY | 25.00 | 2333.78 | 110.00 | 61.18 | sideways | true |
| 122 | c4571 | 2026-05-11T03:00:00Z | 2330.53 | ENTRY | ENTRY_READY | 25.00 | 2333.78 | 110.00 | 61.18 | sideways | true |
| 123 | c4632 | 2026-05-13T16:00:00Z | 2250.91 | ENTRY | ENTRY_READY | 25.00 | 2301.42 | 110.00 | 61.18 | sideways | true |
| 124 | c4655 | 2026-05-14T15:00:00Z | 2298.39 | ENTRY | ENTRY_READY | 25.00 | 2301.42 | 110.00 | 61.18 | sideways | true |
| 125 | c4678 | 2026-05-15T14:00:00Z | 2213.31 | ENTRY | ENTRY_READY | 25.00 | 2258.02 | 110.00 | 61.18 | sideways | true |
| 126 | c4736 | 2026-05-18T00:00:00Z | 2115.59 | ENTRY | ENTRY_READY | 25.00 | 2198.63 | 110.00 | 61.18 | sideways | true |
| 127 | c4749 | 2026-05-18T13:00:00Z | 2130.98 | ENTRY | ENTRY_READY | 25.00 | 2167.92 | 110.00 | 61.18 | sideways | true |
| 128 | c4850 | 2026-05-22T18:00:00Z | 2100.14 | ENTRY | ENTRY_READY | 25.00 | 2105.99 | 110.00 | 61.18 | sideways | true |
| 129 | c4864 | 2026-05-23T08:00:00Z | 2030.56 | ENTRY | ENTRY_READY | 25.00 | 2101.66 | 110.00 | 61.18 | sideways | true |
| 130 | c4871 | 2026-05-23T15:00:00Z | 2060.23 | ENTRY | ENTRY_READY | 25.00 | 2101.66 | 110.00 | 61.18 | sideways | true |
| 131 | c4894 | 2026-05-24T14:00:00Z | 2098.34 | ENTRY | ENTRY_READY | 25.00 | 2101.66 | 110.00 | 61.18 | sideways | true |
| 132 | c4928 | 2026-05-26T00:00:00Z | 2097.67 | ENTRY | ENTRY_READY | 25.00 | 2101.66 | 110.00 | 61.18 | sideways | true |
| 133 | c4943 | 2026-05-26T15:00:00Z | 2087.61 | ENTRY | ENTRY_READY | 25.00 | 2101.66 | 110.00 | 61.18 | sideways | true |
| 134 | c4974 | 2026-05-27T22:00:00Z | 2025.78 | ENTRY | ENTRY_READY | 25.00 | 2076.20 | 110.00 | 61.18 | sideways | true |
| 135 | c5078 | 2026-06-01T06:00:00Z | 1987.97 | ENTRY | ENTRY_READY | 25.00 | 1992.79 | 110.00 | 61.18 | sideways | true |
| 136 | c5112 | 2026-06-02T16:00:00Z | 1920.73 | ENTRY | ENTRY_READY | 25.00 | 1988.72 | 110.00 | 61.18 | sideways | true |
| 137 | c5123 | 2026-06-03T03:00:00Z | 1828.18 | ENTRY | ENTRY_READY | 25.00 | 1982.24 | 110.00 | 61.18 | sideways | true |
| 138 | c5125 | 2026-06-03T05:00:00Z | 1873.47 | ENTRY | ENTRY_READY | 25.00 | 1979.80 | 110.00 | 61.18 | sideways | true |
| 139 | c5140 | 2026-06-03T20:00:00Z | 1781.37 | ENTRY | ENTRY_READY | 25.00 | 1963.02 | 110.00 | 61.18 | sideways | true |
| 140 | c5142 | 2026-06-03T22:00:00Z | 1829.00 | ENTRY | ENTRY_READY | 25.00 | 1960.79 | 117.91 | 61.18 | sideways | true |
| 141 | c5155 | 2026-06-04T11:00:00Z | 1751.77 | ENTRY | ENTRY_READY | 25.00 | 1944.77 | 129.32 | 61.18 | sideways | true |
| 142 | c5157 | 2026-06-04T13:00:00Z | 1785.72 | ENTRY | ENTRY_READY | 25.00 | 1929.28 | 132.67 | 61.18 | sideways | true |
| 143 | c5174 | 2026-06-05T06:00:00Z | 1656.50 | ENTRY | ENTRY_READY | 25.00 | 1841.66 | 142.68 | 61.18 | sideways | true |
| 144 | c5178 | 2026-06-05T10:00:00Z | 1676.66 | ENTRY | ENTRY_READY | 25.00 | 1834.00 | 136.78 | 61.18 | sideways | true |
| 145 | c5184 | 2026-06-05T16:00:00Z | 1608.40 | ENTRY | ENTRY_READY | 25.00 | 1802.46 | 165.56 | 61.18 | sideways | true |
| 146 | c5197 | 2026-06-06T05:00:00Z | 1566.57 | ENTRY | ENTRY_READY | 25.00 | 1748.34 | 177.80 | 61.18 | sideways | true |
| 147 | c5220 | 2026-06-07T04:00:00Z | 1596.81 | ENTRY | ENTRY_READY | 25.00 | 1688.41 | 110.00 | 61.18 | sideways | true |
| 148 | c5224 | 2026-06-07T08:00:00Z | 1641.62 | ENTRY | ENTRY_READY | 25.00 | 1652.04 | 110.00 | 61.18 | sideways | true |
| 149 | c5278 | 2026-06-09T14:00:00Z | 1645.99 | ENTRY | ENTRY_READY | 25.00 | 1652.04 | 110.00 | 61.18 | sideways | true |
| 150 | c5324 | 2026-06-11T12:00:00Z | 1651.55 | ENTRY | ENTRY_READY | 25.00 | 1652.04 | 110.00 | 61.18 | sideways | true |
| 151 | c5475 | 2026-06-17T19:00:00Z | 1734.78 | ENTRY | ENTRY_READY | 25.00 | 1745.87 | 110.00 | 61.18 | sideways | true |
| 152 | c5483 | 2026-06-18T03:00:00Z | 1744.24 | ENTRY | ENTRY_READY | 25.00 | 1745.87 | 110.00 | 61.18 | sideways | true |
| 153 | c5496 | 2026-06-18T16:00:00Z | 1686.99 | ENTRY | ENTRY_READY | 25.00 | 1747.65 | 110.00 | 61.18 | sideways | true |
| 154 | c5501 | 2026-06-18T21:00:00Z | 1708.38 | ENTRY | ENTRY_READY | 25.00 | 1747.65 | 110.00 | 61.18 | sideways | true |
| 155 | c5541 | 2026-06-20T13:00:00Z | 1717.46 | ENTRY | ENTRY_READY | 25.00 | 1721.07 | 110.00 | 61.18 | sideways | true |
| 156 | c5573 | 2026-06-21T21:00:00Z | 1718.51 | ENTRY | ENTRY_READY | 25.00 | 1721.07 | 110.00 | 61.18 | sideways | true |
| 157 | c5606 | 2026-06-23T06:00:00Z | 1692.28 | ENTRY | ENTRY_READY | 25.00 | 1707.24 | 110.00 | 61.18 | sideways | true |
| 158 | c5640 | 2026-06-24T16:00:00Z | 1589.83 | ENTRY | ENTRY_READY | 25.00 | 1708.22 | 110.00 | 61.18 | sideways | true |
| 159 | c5645 | 2026-06-24T21:00:00Z | 1621.18 | ENTRY | ENTRY_READY | 25.00 | 1706.39 | 110.00 | 61.18 | sideways | true |
| 160 | c5654 | 2026-06-25T06:00:00Z | 1653.85 | ENTRY | ENTRY_READY | 25.00 | 1669.15 | 110.00 | 61.18 | sideways | true |
| 161 | c5662 | 2026-06-25T14:00:00Z | 1568.34 | ENTRY | ENTRY_READY | 25.00 | 1650.11 | 128.20 | 61.18 | sideways | true |
| 162 | c5739 | 2026-06-28T19:00:00Z | 1564.69 | ENTRY | ENTRY_READY | 25.00 | 1567.01 | 110.00 | 61.18 | sideways | true |
| 163 | c5780 | 2026-06-30T12:00:00Z | 1552.91 | ENTRY | ENTRY_READY | 25.00 | 1567.01 | 110.00 | 61.18 | sideways | true |
| 164 | c5963 | 2026-07-08T03:00:00Z | 1751.78 | ENTRY | ENTRY_READY | 25.00 | 1753.02 | 110.00 | 61.18 | sideways | true |
| 165 | c6092 | 2026-07-13T12:00:00Z | 1772.29 | ENTRY | ENTRY_READY | 25.00 | 1775.89 | 110.00 | 61.18 | sideways | true |
| 166 | c6181 | 2026-07-17T05:00:00Z | 1823.90 | ENTRY | ENTRY_READY | 25.00 | 1853.92 | 110.00 | 61.18 | sideways | true |
| 167 | c6195 | 2026-07-17T19:00:00Z | 1843.92 | ENTRY | ENTRY_READY | 25.00 | 1853.92 | 110.00 | 61.18 | sideways | true |
| 168 | c6254 | 2026-07-20T06:00:00Z | 1849.62 | ENTRY | ENTRY_READY | 25.00 | 1853.92 | 110.00 | 61.18 | sideways | true |
| 169 | c6337 | 2026-07-23T17:00:00Z | 1878.42 | ENTRY | ENTRY_READY | 25.00 | 1883.89 | 110.00 | 61.18 | sideways | true |
| 170 | c6525 | 2026-07-31T13:00:00Z | 1867.30 | ENTRY | ENTRY_READY | 25.00 | 1875.48 | 110.00 | 61.18 | sideways | true |
| 171 | c6584 | 2026-08-03T00:00:00Z | 1873.83 | ENTRY | ENTRY_READY | 25.00 | 1875.48 | 110.00 | 61.18 | sideways | true |
| 172 | c6766 | 2026-08-10T14:00:00Z | 1893.64 | ENTRY | ENTRY_READY | 25.00 | 1893.89 | 110.00 | 61.18 | sideways | true |
| 173 | c6818 | 2026-08-12T18:00:00Z | 1885.62 | ENTRY | ENTRY_READY | 25.00 | 1886.81 | 110.00 | 61.18 | sideways | true |
| 174 | c7202 | 2026-08-28T18:00:00Z | 2428.86 | ENTRY | ENTRY_READY | 25.00 | 2441.10 | 110.00 | 61.18 | sideways | true |
| 175 | c7255 | 2026-08-30T23:00:00Z | 2416.81 | ENTRY | ENTRY_READY | 25.00 | 2446.66 | 110.00 | 61.18 | sideways | true |
| 176 | c7265 | 2026-08-31T09:00:00Z | 2446.53 | ENTRY | ENTRY_READY | 25.00 | 2446.66 | 110.00 | 61.18 | sideways | true |
| 177 | c7293 | 2026-09-01T13:00:00Z | 2444.00 | ENTRY | ENTRY_READY | 25.00 | 2446.66 | 110.00 | 61.18 | sideways | true |
| 178 | c7493 | 2026-09-09T21:00:00Z | 2461.86 | ENTRY | ENTRY_READY | 25.00 | 2463.33 | 110.00 | 61.18 | sideways | true |
| 179 | c7578 | 2026-09-13T10:00:00Z | 2472.68 | ENTRY | ENTRY_READY | 25.00 | 2472.95 | 110.00 | 61.18 | sideways | true |
| 180 | c7622 | 2026-09-15T06:00:00Z | 2485.92 | ENTRY | ENTRY_READY | 25.00 | 2486.19 | 110.00 | 61.18 | sideways | true |
| 181 | c7631 | 2026-09-15T15:00:00Z | 2424.68 | ENTRY | ENTRY_READY | 25.00 | 2487.00 | 110.00 | 61.18 | sideways | true |
| 182 | c7823 | 2026-09-23T15:00:00Z | 2656.47 | ENTRY | ENTRY_READY | 25.00 | 2663.24 | 110.00 | 61.18 | sideways | true |
| 183 | c7841 | 2026-09-24T09:00:00Z | 2642.41 | ENTRY | ENTRY_READY | 25.00 | 2663.24 | 110.00 | 61.18 | sideways | true |
| 184 | c7929 | 2026-09-28T01:00:00Z | 2657.14 | ENTRY | ENTRY_READY | 25.00 | 2663.24 | 110.00 | 61.18 | sideways | true |
| 185 | c7954 | 2026-09-29T02:00:00Z | 2657.78 | ENTRY | ENTRY_READY | 25.00 | 2663.24 | 110.00 | 61.18 | sideways | true |
| 186 | c7982 | 2026-09-30T06:00:00Z | 2662.08 | ENTRY | ENTRY_READY | 25.00 | 2663.24 | 110.00 | 61.18 | sideways | true |
| 187 | c8145 | 2026-10-07T01:00:00Z | 2657.64 | ENTRY | ENTRY_READY | 25.00 | 2670.65 | 110.00 | 61.18 | sideways | true |
| 188 | c8157 | 2026-10-07T13:00:00Z | 2569.57 | ENTRY | ENTRY_READY | 25.00 | 2670.65 | 110.00 | 61.18 | sideways | true |
| 189 | c8184 | 2026-10-08T16:00:00Z | 2416.43 | ENTRY | ENTRY_READY | 25.00 | 2668.28 | 110.00 | 61.18 | sideways | true |
| 190 | c8187 | 2026-10-08T19:00:00Z | 2464.57 | ENTRY | ENTRY_READY | 25.00 | 2667.31 | 110.00 | 61.18 | sideways | true |
| 191 | c8196 | 2026-10-09T04:00:00Z | 2487.11 | ENTRY | ENTRY_READY | 25.00 | 2586.25 | 110.00 | 61.18 | sideways | true |
| 192 | c8286 | 2026-10-12T22:00:00Z | 2466.62 | ENTRY | ENTRY_READY | 25.00 | 2475.27 | 110.00 | 61.18 | sideways | true |
| 193 | c8325 | 2026-10-14T13:00:00Z | 2452.70 | ENTRY | ENTRY_READY | 25.00 | 2483.57 | 110.00 | 61.18 | sideways | true |
| 194 | c8340 | 2026-10-15T04:00:00Z | 2383.47 | ENTRY | ENTRY_READY | 25.00 | 2481.24 | 110.00 | 61.18 | sideways | true |
| 195 | c8352 | 2026-10-15T16:00:00Z | 2434.63 | ENTRY | ENTRY_READY | 25.00 | 2480.30 | 110.00 | 61.18 | sideways | true |
| 196 | c8358 | 2026-10-15T22:00:00Z | 2455.99 | ENTRY | ENTRY_READY | 25.00 | 2480.30 | 110.00 | 61.18 | sideways | true |
| 197 | c8406 | 2026-10-17T22:00:00Z | 2393.39 | ENTRY | ENTRY_READY | 25.00 | 2405.38 | 110.00 | 61.18 | sideways | true |
| 198 | c8421 | 2026-10-18T13:00:00Z | 2396.18 | ENTRY | ENTRY_READY | 25.00 | 2396.94 | 110.00 | 61.18 | sideways | true |
| 199 | c8447 | 2026-10-19T15:00:00Z | 2394.44 | ENTRY | ENTRY_READY | 25.00 | 2396.94 | 110.00 | 61.18 | sideways | true |
| 200 | c8520 | 2026-10-22T16:00:00Z | 2380.46 | ENTRY | ENTRY_READY | 25.00 | 2395.49 | 110.00 | 61.18 | sideways | true |
| 201 | c8532 | 2026-10-23T04:00:00Z | 2394.14 | ENTRY | ENTRY_READY | 25.00 | 2395.49 | 110.00 | 61.18 | sideways | true |
| 202 | c8568 | 2026-10-24T16:00:00Z | 2318.19 | ENTRY | ENTRY_READY | 25.00 | 2382.22 | 110.00 | 61.18 | sideways | true |
| 203 | c8573 | 2026-10-24T21:00:00Z | 2340.08 | ENTRY | ENTRY_READY | 25.00 | 2378.92 | 110.00 | 61.18 | sideways | true |
| 204 | c8581 | 2026-10-25T05:00:00Z | 2353.48 | ENTRY | ENTRY_READY | 25.00 | 2373.87 | 110.00 | 61.18 | sideways | true |
| 205 | c8692 | 2026-10-29T20:00:00Z | 2258.05 | ENTRY | ENTRY_READY | 25.00 | 2303.84 | 110.00 | 61.18 | sideways | true |

Mọi EXIT:

| # | Vào tại c | Thời điểm vào (UTC) | Giá vào | orderUsd | Thoát tại c | Thời điểm thoát (UTC) | Giá thoát | Lý do thoát §108 | Giữ (nến) | PnL gộp bps | PnL gộp USD | PnL ròng bps | PnL ròng USD |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | c399 | 2025-11-18T07:00:00Z | 3024.33 | 25.00 | c407 | 2025-11-18T15:00:00Z | 3106.83 | TARGET_HIT | 8 | 272.79 | 0.6820 | 252.00 | 0.6300 |
| 2 | c412 | 2025-11-18T20:00:00Z | 3122.92 | 25.00 | c431 | 2025-11-19T15:00:00Z | 2973.32 | STOP_ATR | 19 | -479.04 | -1.1976 | -499.83 | -1.2496 |
| 3 | c432 | 2025-11-19T16:00:00Z | 2950.25 | 25.00 | c437 | 2025-11-19T21:00:00Z | 2991.65 | TARGET_HIT | 5 | 140.33 | 0.3508 | 119.54 | 0.2989 |
| 4 | c438 | 2025-11-19T22:00:00Z | 2984.70 | 25.00 | c439 | 2025-11-19T23:00:00Z | 3025.71 | TARGET_HIT | 1 | 137.40 | 0.3435 | 116.61 | 0.2915 |
| 5 | c440 | 2025-11-20T00:00:00Z | 3019.20 | 25.00 | c456 | 2025-11-20T16:00:00Z | 2862.66 | STOP_ATR | 16 | -518.48 | -1.2962 | -539.27 | -1.3482 |
| 6 | c457 | 2025-11-20T17:00:00Z | 2833.85 | 25.00 | c461 | 2025-11-20T21:00:00Z | 2879.87 | TARGET_HIT | 4 | 162.39 | 0.4060 | 141.61 | 0.3540 |
| 7 | c462 | 2025-11-20T22:00:00Z | 2886.46 | 25.00 | c471 | 2025-11-21T07:00:00Z | 2720.56 | STOP_ATR | 9 | -574.75 | -1.4369 | -595.54 | -1.4888 |
| 8 | c472 | 2025-11-21T08:00:00Z | 2738.25 | 25.00 | c510 | 2025-11-22T22:00:00Z | 2789.42 | TARGET_HIT | 38 | 186.87 | 0.4672 | 166.08 | 0.4152 |
| 9 | c511 | 2025-11-22T23:00:00Z | 2770.18 | 25.00 | c513 | 2025-11-23T01:00:00Z | 2808.79 | TARGET_HIT | 2 | 139.38 | 0.3484 | 118.59 | 0.2965 |
| 10 | c519 | 2025-11-23T07:00:00Z | 2793.95 | 25.00 | c524 | 2025-11-23T12:00:00Z | 2835.13 | TARGET_HIT | 5 | 147.39 | 0.3685 | 126.60 | 0.3165 |
| 11 | c528 | 2025-11-23T16:00:00Z | 2800.39 | 25.00 | c533 | 2025-11-23T21:00:00Z | 2841.61 | TARGET_HIT | 5 | 147.19 | 0.3680 | 126.41 | 0.3160 |
| 12 | c535 | 2025-11-23T23:00:00Z | 2802.19 | 25.00 | c538 | 2025-11-24T02:00:00Z | 2840.60 | TARGET_HIT | 3 | 137.07 | 0.3427 | 116.28 | 0.2907 |
| 13 | c545 | 2025-11-24T09:00:00Z | 2797.61 | 25.00 | c550 | 2025-11-24T14:00:00Z | 2832.31 | TARGET_HIT | 5 | 124.03 | 0.3101 | 103.25 | 0.2581 |
| 14 | c704 | 2025-12-01T00:00:00Z | 2836.78 | 25.00 | c719 | 2025-12-01T15:00:00Z | 2745.78 | STOP_ATR | 15 | -320.79 | -0.8020 | -341.57 | -0.8539 |
| 15 | c720 | 2025-12-01T16:00:00Z | 2731.97 | 25.00 | c725 | 2025-12-01T21:00:00Z | 2791.64 | TARGET_HIT | 5 | 218.41 | 0.5460 | 197.63 | 0.4941 |
| 16 | c726 | 2025-12-01T22:00:00Z | 2797.15 | 25.00 | c741 | 2025-12-02T13:00:00Z | 2844.49 | TARGET_HIT | 15 | 169.24 | 0.4231 | 148.46 | 0.3711 |
| 17 | c742 | 2025-12-02T14:00:00Z | 2895.00 | 25.00 | c743 | 2025-12-02T15:00:00Z | 3006.22 | TARGET_HIT | 1 | 384.18 | 0.9604 | 363.39 | 0.9085 |
| 18 | c818 | 2025-12-05T18:00:00Z | 3007.40 | 25.00 | c838 | 2025-12-06T14:00:00Z | 3055.23 | TARGET_HIT | 20 | 159.04 | 0.3976 | 138.25 | 0.3456 |
| 19 | c862 | 2025-12-07T14:00:00Z | 2942.75 | 25.00 | c863 | 2025-12-07T15:00:00Z | 3026.96 | TARGET_HIT | 1 | 286.16 | 0.7154 | 265.37 | 0.6634 |
| 20 | c864 | 2025-12-07T16:00:00Z | 3040.05 | 25.00 | c865 | 2025-12-07T17:00:00Z | 3113.05 | TARGET_HIT | 1 | 240.13 | 0.6003 | 219.34 | 0.5484 |
| 21 | c870 | 2025-12-07T22:00:00Z | 3033.21 | 25.00 | c873 | 2025-12-08T01:00:00Z | 3098.22 | TARGET_HIT | 3 | 214.33 | 0.5358 | 193.54 | 0.4839 |
| 22 | c983 | 2025-12-12T15:00:00Z | 3071.22 | 25.00 | c1000 | 2025-12-13T08:00:00Z | 3116.27 | TARGET_HIT | 17 | 146.68 | 0.3667 | 125.90 | 0.3147 |
| 23 | c1001 | 2025-12-13T09:00:00Z | 3118.19 | 25.00 | c1049 | 2025-12-15T09:00:00Z | 3153.50 | TARGET_HIT | 48 | 113.24 | 0.2831 | 92.45 | 0.2311 |
| 24 | c1054 | 2025-12-15T14:00:00Z | 3049.01 | 25.00 | c1057 | 2025-12-15T17:00:00Z | 2937.56 | STOP_ATR | 3 | -365.53 | -0.9138 | -386.32 | -0.9658 |
| 25 | c1058 | 2025-12-15T18:00:00Z | 2938.12 | 25.00 | c1102 | 2025-12-17T14:00:00Z | 2995.66 | TARGET_HIT | 44 | 195.84 | 0.4896 | 175.05 | 0.4376 |
| 26 | c1103 | 2025-12-17T15:00:00Z | 2904.87 | 25.00 | c1125 | 2025-12-18T13:00:00Z | 2964.04 | TARGET_HIT | 22 | 203.69 | 0.5092 | 182.91 | 0.4573 |
| 27 | c1126 | 2025-12-18T14:00:00Z | 2950.44 | 25.00 | c1130 | 2025-12-18T18:00:00Z | 2827.75 | STOP_ATR | 4 | -415.84 | -1.0396 | -436.62 | -1.0916 |
| 28 | c1131 | 2025-12-18T19:00:00Z | 2782.20 | 25.00 | c1133 | 2025-12-18T21:00:00Z | 2829.94 | TARGET_HIT | 2 | 171.59 | 0.4290 | 150.80 | 0.3770 |
| 29 | c1134 | 2025-12-18T22:00:00Z | 2829.64 | 25.00 | c1139 | 2025-12-19T03:00:00Z | 2908.82 | TARGET_HIT | 5 | 279.82 | 0.6996 | 259.04 | 0.6476 |
| 30 | c1245 | 2025-12-23T13:00:00Z | 2941.91 | 25.00 | c1310 | 2025-12-26T06:00:00Z | 2976.54 | TARGET_HIT | 65 | 117.71 | 0.2943 | 96.93 | 0.2423 |
| 31 | c1318 | 2025-12-26T14:00:00Z | 2917.48 | 25.00 | c1374 | 2025-12-28T22:00:00Z | 2950.28 | TARGET_HIT | 56 | 112.43 | 0.2811 | 91.64 | 0.2291 |
| 32 | c1622 | 2026-01-08T06:00:00Z | 3105.34 | 25.00 | c1714 | 2026-01-12T02:00:00Z | 3157.70 | TARGET_HIT | 92 | 168.61 | 0.4215 | 147.83 | 0.3696 |
| 33 | c1823 | 2026-01-16T15:00:00Z | 3264.51 | 25.00 | c1843 | 2026-01-17T11:00:00Z | 3302.51 | TARGET_HIT | 20 | 116.40 | 0.2910 | 95.62 | 0.2390 |
| 34 | c1880 | 2026-01-19T00:00:00Z | 3212.46 | 25.00 | c1912 | 2026-01-20T08:00:00Z | 3106.87 | STOP_ATR | 32 | -328.69 | -0.8217 | -349.48 | -0.8737 |
| 35 | c1913 | 2026-01-20T09:00:00Z | 3094.36 | 25.00 | c1921 | 2026-01-20T17:00:00Z | 2999.80 | STOP_ATR | 8 | -305.59 | -0.7640 | -326.38 | -0.8159 |
| 36 | c1922 | 2026-01-20T18:00:00Z | 2992.02 | 25.00 | c1944 | 2026-01-21T16:00:00Z | 2891.87 | STOP_ATR | 22 | -334.72 | -0.8368 | -355.51 | -0.8888 |
| 37 | c1945 | 2026-01-21T17:00:00Z | 2904.01 | 25.00 | c1947 | 2026-01-21T19:00:00Z | 3055.45 | TARGET_HIT | 2 | 521.49 | 1.3037 | 500.70 | 1.2517 |
| 38 | c1948 | 2026-01-21T20:00:00Z | 3032.09 | 25.00 | c1966 | 2026-01-22T14:00:00Z | 2940.88 | STOP_ATR | 18 | -300.82 | -0.7520 | -321.60 | -0.8040 |
| 39 | c1967 | 2026-01-22T15:00:00Z | 2942.24 | 25.00 | c1980 | 2026-01-23T04:00:00Z | 2978.10 | TARGET_HIT | 13 | 121.88 | 0.3047 | 101.09 | 0.2527 |
| 40 | c1981 | 2026-01-23T05:00:00Z | 2968.64 | 25.00 | c2042 | 2026-01-25T18:00:00Z | 2848.12 | STOP_ATR | 61 | -405.98 | -1.0149 | -426.76 | -1.0669 |
| 41 | c2043 | 2026-01-25T19:00:00Z | 2813.00 | 25.00 | c2049 | 2026-01-26T01:00:00Z | 2882.65 | TARGET_HIT | 6 | 247.60 | 0.6190 | 226.81 | 0.5670 |
| 42 | c2050 | 2026-01-26T02:00:00Z | 2865.97 | 25.00 | c2055 | 2026-01-26T07:00:00Z | 2904.26 | TARGET_HIT | 5 | 133.60 | 0.3340 | 112.82 | 0.2820 |
| 43 | c2056 | 2026-01-26T08:00:00Z | 2912.29 | 25.00 | c2074 | 2026-01-27T02:00:00Z | 2945.21 | TARGET_HIT | 18 | 113.04 | 0.2826 | 92.25 | 0.2306 |
| 44 | c2081 | 2026-01-27T09:00:00Z | 2908.01 | 25.00 | c2088 | 2026-01-27T16:00:00Z | 2990.78 | TARGET_HIT | 7 | 284.63 | 0.7116 | 263.84 | 0.6596 |
| 45 | c2134 | 2026-01-29T14:00:00Z | 2876.45 | 25.00 | c2138 | 2026-01-29T18:00:00Z | 2764.14 | STOP_ATR | 4 | -390.45 | -0.9761 | -411.23 | -1.0281 |
| 46 | c2139 | 2026-01-29T19:00:00Z | 2797.50 | 25.00 | c2164 | 2026-01-30T20:00:00Z | 2680.61 | STOP_ATR | 25 | -417.84 | -1.0446 | -438.62 | -1.0966 |
| 47 | c2165 | 2026-01-30T21:00:00Z | 2704.72 | 25.00 | c2182 | 2026-01-31T14:00:00Z | 2538.91 | STOP_ATR | 17 | -613.04 | -1.5326 | -633.83 | -1.5846 |
| 48 | c2183 | 2026-01-31T15:00:00Z | 2534.34 | 25.00 | c2185 | 2026-01-31T17:00:00Z | 2403.05 | STOP_ATR | 2 | -518.04 | -1.2951 | -538.83 | -1.3471 |
| 49 | c2197 | 2026-02-01T05:00:00Z | 2430.91 | 25.00 | c2208 | 2026-02-01T16:00:00Z | 2304.40 | STOP_ATR | 11 | -520.42 | -1.3011 | -541.21 | -1.3530 |
| 50 | c2209 | 2026-02-01T17:00:00Z | 2314.63 | 25.00 | c2210 | 2026-02-01T18:00:00Z | 2351.20 | TARGET_HIT | 1 | 158.00 | 0.3950 | 137.21 | 0.3430 |
| 51 | c2211 | 2026-02-01T19:00:00Z | 2320.62 | 25.00 | c2231 | 2026-02-02T15:00:00Z | 2372.66 | TARGET_HIT | 20 | 224.25 | 0.5606 | 203.46 | 0.5087 |
| 52 | c2232 | 2026-02-02T16:00:00Z | 2358.99 | 25.00 | c2254 | 2026-02-03T14:00:00Z | 2257.17 | STOP_ATR | 22 | -431.63 | -1.0791 | -452.41 | -1.1310 |
| 53 | c2255 | 2026-02-03T15:00:00Z | 2303.32 | 25.00 | c2258 | 2026-02-03T18:00:00Z | 2120.66 | STOP_ATR | 3 | -793.03 | -1.9826 | -813.82 | -2.0345 |
| 54 | c2259 | 2026-02-03T19:00:00Z | 2205.75 | 25.00 | c2260 | 2026-02-03T20:00:00Z | 2299.56 | TARGET_HIT | 1 | 425.30 | 1.0632 | 404.51 | 1.0113 |
| 55 | c2261 | 2026-02-03T21:00:00Z | 2283.99 | 25.00 | c2278 | 2026-02-04T14:00:00Z | 2172.06 | STOP_ATR | 17 | -490.06 | -1.2252 | -510.85 | -1.2771 |
| 56 | c2279 | 2026-02-04T15:00:00Z | 2151.96 | 25.00 | c2283 | 2026-02-04T19:00:00Z | 2188.46 | TARGET_HIT | 4 | 169.61 | 0.4240 | 148.83 | 0.3721 |
| 57 | c2284 | 2026-02-04T20:00:00Z | 2172.25 | 25.00 | c2303 | 2026-02-05T15:00:00Z | 1961.00 | STOP_ATR | 19 | -972.49 | -2.4312 | -993.28 | -2.4832 |
| 58 | c2304 | 2026-02-05T16:00:00Z | 1998.70 | 25.00 | c2311 | 2026-02-05T23:00:00Z | 1826.71 | STOP_ATR | 7 | -860.51 | -2.1513 | -881.30 | -2.2032 |
| 59 | c2312 | 2026-02-06T00:00:00Z | 1870.90 | 25.00 | c2313 | 2026-02-06T01:00:00Z | 1932.10 | TARGET_HIT | 1 | 327.12 | 0.8178 | 306.33 | 0.7658 |
| 60 | c2314 | 2026-02-06T02:00:00Z | 1907.60 | 25.00 | c2326 | 2026-02-06T14:00:00Z | 1979.00 | TARGET_HIT | 12 | 374.29 | 0.9357 | 353.51 | 0.8838 |
| 61 | c2327 | 2026-02-06T15:00:00Z | 1980.66 | 25.00 | c2328 | 2026-02-06T16:00:00Z | 2036.31 | TARGET_HIT | 1 | 280.97 | 0.7024 | 260.18 | 0.6505 |
| 62 | c2329 | 2026-02-06T17:00:00Z | 2067.41 | 25.00 | c2368 | 2026-02-08T08:00:00Z | 2115.80 | TARGET_HIT | 39 | 234.06 | 0.5852 | 213.27 | 0.5332 |
| 63 | c2369 | 2026-02-08T09:00:00Z | 2100.40 | 25.00 | c2371 | 2026-02-08T11:00:00Z | 2132.15 | TARGET_HIT | 2 | 151.16 | 0.3779 | 130.37 | 0.3259 |
| 64 | c2372 | 2026-02-08T12:00:00Z | 2131.43 | 25.00 | c2392 | 2026-02-09T08:00:00Z | 2050.04 | STOP_ATR | 20 | -381.86 | -0.9546 | -402.64 | -1.0066 |
| 65 | c2394 | 2026-02-09T10:00:00Z | 2022.76 | 25.00 | c2399 | 2026-02-09T15:00:00Z | 2061.70 | TARGET_HIT | 5 | 192.51 | 0.4813 | 171.72 | 0.4293 |
| 66 | c2414 | 2026-02-10T06:00:00Z | 2009.40 | 25.00 | c2425 | 2026-02-10T17:00:00Z | 2040.51 | TARGET_HIT | 11 | 154.82 | 0.3871 | 134.04 | 0.3351 |
| 67 | c2426 | 2026-02-10T18:00:00Z | 2009.36 | 25.00 | c2441 | 2026-02-11T09:00:00Z | 1946.96 | STOP_ATR | 15 | -310.55 | -0.7764 | -331.33 | -0.8283 |
| 68 | c2442 | 2026-02-11T10:00:00Z | 1939.53 | 25.00 | c2453 | 2026-02-11T21:00:00Z | 1970.34 | TARGET_HIT | 11 | 158.85 | 0.3971 | 138.07 | 0.3452 |
| 69 | c2454 | 2026-02-11T22:00:00Z | 1951.29 | 25.00 | c2462 | 2026-02-12T06:00:00Z | 1975.19 | TARGET_HIT | 8 | 122.48 | 0.3062 | 101.70 | 0.2542 |
| 70 | c2463 | 2026-02-12T07:00:00Z | 1967.89 | 25.00 | c2466 | 2026-02-12T10:00:00Z | 1994.00 | TARGET_HIT | 3 | 132.68 | 0.3317 | 111.89 | 0.2797 |
| 71 | c2467 | 2026-02-12T11:00:00Z | 1989.02 | 25.00 | c2472 | 2026-02-12T16:00:00Z | 1908.92 | STOP_ATR | 5 | -402.71 | -1.0068 | -423.50 | -1.0587 |
| 72 | c2473 | 2026-02-12T17:00:00Z | 1910.51 | 25.00 | c2478 | 2026-02-12T22:00:00Z | 1943.00 | TARGET_HIT | 5 | 170.06 | 0.4251 | 149.27 | 0.3732 |
| 73 | c2479 | 2026-02-12T23:00:00Z | 1947.94 | 25.00 | c2493 | 2026-02-13T13:00:00Z | 1970.57 | TARGET_HIT | 14 | 116.17 | 0.2904 | 95.39 | 0.2385 |
| 74 | c2546 | 2026-02-15T18:00:00Z | 1959.77 | 25.00 | c2561 | 2026-02-16T09:00:00Z | 1987.74 | TARGET_HIT | 15 | 142.72 | 0.3568 | 121.93 | 0.3048 |
| 75 | c2567 | 2026-02-16T15:00:00Z | 1956.61 | 25.00 | c2569 | 2026-02-16T17:00:00Z | 1978.91 | TARGET_HIT | 2 | 113.97 | 0.2849 | 93.19 | 0.2330 |
| 76 | c2586 | 2026-02-17T10:00:00Z | 1967.02 | 25.00 | c2589 | 2026-02-17T13:00:00Z | 1990.55 | TARGET_HIT | 3 | 119.62 | 0.2991 | 98.84 | 0.2471 |
| 77 | c2590 | 2026-02-17T14:00:00Z | 1948.61 | 25.00 | c2592 | 2026-02-17T16:00:00Z | 1980.51 | TARGET_HIT | 2 | 163.71 | 0.4093 | 142.92 | 0.3573 |
| 78 | c2593 | 2026-02-17T17:00:00Z | 1966.41 | 25.00 | c2594 | 2026-02-17T18:00:00Z | 1998.67 | TARGET_HIT | 1 | 164.06 | 0.4101 | 143.27 | 0.3582 |
| 79 | c2618 | 2026-02-18T18:00:00Z | 1952.78 | 25.00 | c2630 | 2026-02-19T06:00:00Z | 1983.10 | TARGET_HIT | 12 | 155.27 | 0.3882 | 134.48 | 0.3362 |
| 80 | c2633 | 2026-02-19T09:00:00Z | 1963.90 | 25.00 | c2686 | 2026-02-21T14:00:00Z | 1987.40 | TARGET_HIT | 53 | 119.66 | 0.2991 | 98.87 | 0.2472 |
| 81 | c2713 | 2026-02-22T17:00:00Z | 1940.44 | 25.00 | c2721 | 2026-02-23T01:00:00Z | 1856.54 | STOP_ATR | 8 | -432.38 | -1.0809 | -453.16 | -1.1329 |
| 82 | c2722 | 2026-02-23T02:00:00Z | 1863.30 | 25.00 | c2727 | 2026-02-23T07:00:00Z | 1885.26 | TARGET_HIT | 5 | 117.86 | 0.2946 | 97.07 | 0.2427 |
| 83 | c2728 | 2026-02-23T08:00:00Z | 1880.56 | 25.00 | c2729 | 2026-02-23T09:00:00Z | 1918.01 | TARGET_HIT | 1 | 199.14 | 0.4979 | 178.36 | 0.4459 |
| 84 | c2730 | 2026-02-23T10:00:00Z | 1913.75 | 25.00 | c2745 | 2026-02-24T01:00:00Z | 1840.65 | STOP_ATR | 15 | -381.97 | -0.9549 | -402.76 | -1.0069 |
| 85 | c2746 | 2026-02-24T02:00:00Z | 1843.56 | 25.00 | c2769 | 2026-02-25T01:00:00Z | 1918.35 | TARGET_HIT | 23 | 405.68 | 1.0142 | 384.90 | 0.9622 |
| 86 | c2770 | 2026-02-25T02:00:00Z | 1920.86 | 25.00 | c2780 | 2026-02-25T12:00:00Z | 1953.55 | TARGET_HIT | 10 | 170.18 | 0.4255 | 149.40 | 0.3735 |
| 87 | c2846 | 2026-02-28T06:00:00Z | 1842.86 | 25.00 | c2847 | 2026-02-28T07:00:00Z | 1866.72 | TARGET_HIT | 1 | 129.47 | 0.3237 | 108.69 | 0.2717 |
| 88 | c2848 | 2026-02-28T08:00:00Z | 1852.64 | 25.00 | c2853 | 2026-02-28T13:00:00Z | 1905.69 | TARGET_HIT | 5 | 286.35 | 0.7159 | 265.56 | 0.6639 |
| 89 | c2854 | 2026-02-28T14:00:00Z | 1887.81 | 25.00 | c2858 | 2026-02-28T18:00:00Z | 1936.02 | TARGET_HIT | 4 | 255.38 | 0.6384 | 234.59 | 0.5865 |
| 90 | c2884 | 2026-03-01T20:00:00Z | 1913.92 | 25.00 | c2887 | 2026-03-01T23:00:00Z | 1939.68 | TARGET_HIT | 3 | 134.59 | 0.3365 | 113.81 | 0.2845 |
| 91 | c2900 | 2026-03-02T12:00:00Z | 1938.50 | 25.00 | c2902 | 2026-03-02T14:00:00Z | 1979.75 | TARGET_HIT | 2 | 212.79 | 0.5320 | 192.01 | 0.4800 |
| 92 | c2998 | 2026-03-06T14:00:00Z | 1981.66 | 25.00 | c3061 | 2026-03-09T05:00:00Z | 2011.04 | TARGET_HIT | 63 | 148.26 | 0.3706 | 127.47 | 0.3187 |
| 93 | c3062 | 2026-03-09T06:00:00Z | 1985.15 | 25.00 | c3069 | 2026-03-09T13:00:00Z | 2017.86 | TARGET_HIT | 7 | 164.77 | 0.4119 | 143.99 | 0.3600 |
| 94 | c3074 | 2026-03-09T18:00:00Z | 2011.84 | 25.00 | c3082 | 2026-03-10T02:00:00Z | 2042.31 | TARGET_HIT | 8 | 151.45 | 0.3786 | 130.67 | 0.3267 |
| 95 | c3109 | 2026-03-11T05:00:00Z | 2014.64 | 25.00 | c3117 | 2026-03-11T13:00:00Z | 2050.99 | TARGET_HIT | 8 | 180.43 | 0.4511 | 159.64 | 0.3991 |
| 96 | c3284 | 2026-03-18T12:00:00Z | 2237.51 | 25.00 | c3303 | 2026-03-19T07:00:00Z | 2166.68 | STOP_ATR | 19 | -316.56 | -0.7914 | -337.34 | -0.8434 |
| 97 | c3304 | 2026-03-19T08:00:00Z | 2160.63 | 25.00 | c3305 | 2026-03-19T09:00:00Z | 2189.54 | TARGET_HIT | 1 | 133.80 | 0.3345 | 113.02 | 0.2825 |
| 98 | c3306 | 2026-03-19T10:00:00Z | 2172.73 | 25.00 | c3367 | 2026-03-21T23:00:00Z | 2084.70 | STOP_ATR | 61 | -405.16 | -1.0129 | -425.95 | -1.0649 |
| 99 | c3368 | 2026-03-22T00:00:00Z | 2087.55 | 25.00 | c3371 | 2026-03-22T03:00:00Z | 2113.84 | TARGET_HIT | 3 | 125.94 | 0.3148 | 105.15 | 0.2629 |
| 100 | c3372 | 2026-03-22T04:00:00Z | 2119.24 | 25.00 | c3389 | 2026-03-22T21:00:00Z | 2045.97 | STOP_ATR | 17 | -345.74 | -0.8643 | -366.52 | -0.9163 |
| 101 | c3390 | 2026-03-22T22:00:00Z | 2062.74 | 25.00 | c3403 | 2026-03-23T11:00:00Z | 2134.92 | TARGET_HIT | 13 | 349.92 | 0.8748 | 329.14 | 0.8228 |
| 102 | c3433 | 2026-03-24T17:00:00Z | 2109.58 | 25.00 | c3436 | 2026-03-24T20:00:00Z | 2148.82 | TARGET_HIT | 3 | 186.01 | 0.4650 | 165.22 | 0.4131 |
| 103 | c3469 | 2026-03-26T05:00:00Z | 2120.10 | 25.00 | c3481 | 2026-03-26T17:00:00Z | 2049.45 | STOP_ATR | 12 | -333.24 | -0.8331 | -354.03 | -0.8851 |
| 104 | c3482 | 2026-03-26T18:00:00Z | 2047.07 | 25.00 | c3489 | 2026-03-27T01:00:00Z | 2074.26 | TARGET_HIT | 7 | 132.82 | 0.3321 | 112.04 | 0.2801 |
| 105 | c3490 | 2026-03-27T02:00:00Z | 2068.02 | 25.00 | c3498 | 2026-03-27T10:00:00Z | 1991.27 | STOP_ATR | 8 | -371.13 | -0.9278 | -391.91 | -0.9798 |
| 106 | c3499 | 2026-03-27T11:00:00Z | 1991.53 | 25.00 | c3525 | 2026-03-28T13:00:00Z | 2026.59 | TARGET_HIT | 26 | 176.05 | 0.4401 | 155.26 | 0.3881 |
| 107 | c3526 | 2026-03-28T14:00:00Z | 2020.91 | 25.00 | c3564 | 2026-03-30T04:00:00Z | 2048.55 | TARGET_HIT | 38 | 136.77 | 0.3419 | 115.98 | 0.2900 |
| 108 | c3565 | 2026-03-30T05:00:00Z | 2047.91 | 25.00 | c3571 | 2026-03-30T11:00:00Z | 2071.55 | TARGET_HIT | 6 | 115.43 | 0.2886 | 94.65 | 0.2366 |
| 109 | c3577 | 2026-03-30T17:00:00Z | 2041.86 | 25.00 | c3585 | 2026-03-31T01:00:00Z | 2073.22 | TARGET_HIT | 8 | 153.59 | 0.3840 | 132.80 | 0.3320 |
| 110 | c3592 | 2026-03-31T08:00:00Z | 2039.87 | 25.00 | c3597 | 2026-03-31T13:00:00Z | 2075.07 | TARGET_HIT | 5 | 172.56 | 0.4314 | 151.77 | 0.3794 |
| 111 | c3598 | 2026-03-31T14:00:00Z | 2045.90 | 25.00 | c3600 | 2026-03-31T16:00:00Z | 2091.86 | TARGET_HIT | 2 | 224.64 | 0.5616 | 203.86 | 0.5096 |
| 112 | c3643 | 2026-04-02T11:00:00Z | 2033.20 | 25.00 | c3646 | 2026-04-02T14:00:00Z | 2063.77 | TARGET_HIT | 3 | 150.35 | 0.3759 | 129.57 | 0.3239 |
| 113 | c3716 | 2026-04-05T12:00:00Z | 2028.60 | 25.00 | c3719 | 2026-04-05T15:00:00Z | 2053.84 | TARGET_HIT | 3 | 124.42 | 0.3111 | 103.63 | 0.2591 |
| 114 | c3882 | 2026-04-12T10:00:00Z | 2201.73 | 25.00 | c3910 | 2026-04-13T14:00:00Z | 2234.09 | TARGET_HIT | 28 | 146.98 | 0.3674 | 126.19 | 0.3155 |
| 115 | c4047 | 2026-04-19T07:00:00Z | 2316.10 | 25.00 | c4114 | 2026-04-22T02:00:00Z | 2370.48 | TARGET_HIT | 67 | 234.79 | 0.5870 | 214.00 | 0.5350 |
| 116 | c4247 | 2026-04-27T15:00:00Z | 2275.08 | 25.00 | c4255 | 2026-04-27T23:00:00Z | 2303.74 | TARGET_HIT | 8 | 125.97 | 0.3149 | 105.19 | 0.2630 |
| 117 | c4258 | 2026-04-28T02:00:00Z | 2288.88 | 25.00 | c4284 | 2026-04-29T04:00:00Z | 2327.26 | TARGET_HIT | 26 | 167.68 | 0.4192 | 146.89 | 0.3672 |
| 118 | c4295 | 2026-04-29T15:00:00Z | 2272.88 | 25.00 | c4340 | 2026-05-01T12:00:00Z | 2301.03 | TARGET_HIT | 45 | 123.85 | 0.3096 | 103.06 | 0.2577 |
| 119 | c4348 | 2026-05-01T20:00:00Z | 2284.78 | 25.00 | c4371 | 2026-05-02T19:00:00Z | 2311.50 | TARGET_HIT | 23 | 116.95 | 0.2924 | 96.16 | 0.2404 |
| 120 | c4472 | 2026-05-07T00:00:00Z | 2329.91 | 25.00 | c4561 | 2026-05-10T17:00:00Z | 2364.09 | TARGET_HIT | 89 | 146.70 | 0.3668 | 125.91 | 0.3148 |
| 121 | c4564 | 2026-05-10T20:00:00Z | 2328.72 | 25.00 | c4566 | 2026-05-10T22:00:00Z | 2374.17 | TARGET_HIT | 2 | 195.17 | 0.4879 | 174.38 | 0.4360 |
| 122 | c4571 | 2026-05-11T03:00:00Z | 2330.53 | 25.00 | c4631 | 2026-05-13T15:00:00Z | 2236.68 | STOP_ATR | 60 | -402.70 | -1.0067 | -423.49 | -1.0587 |
| 123 | c4632 | 2026-05-13T16:00:00Z | 2250.91 | 25.00 | c4654 | 2026-05-14T14:00:00Z | 2286.80 | TARGET_HIT | 22 | 159.45 | 0.3986 | 138.66 | 0.3466 |
| 124 | c4655 | 2026-05-14T15:00:00Z | 2298.39 | 25.00 | c4677 | 2026-05-15T13:00:00Z | 2213.87 | STOP_ATR | 22 | -367.74 | -0.9193 | -388.52 | -0.9713 |
| 125 | c4678 | 2026-05-15T14:00:00Z | 2213.31 | 25.00 | c4735 | 2026-05-17T23:00:00Z | 2130.75 | STOP_ATR | 57 | -373.02 | -0.9325 | -393.80 | -0.9845 |
| 126 | c4736 | 2026-05-18T00:00:00Z | 2115.59 | 25.00 | c4748 | 2026-05-18T12:00:00Z | 2151.15 | TARGET_HIT | 12 | 168.09 | 0.4202 | 147.30 | 0.3682 |
| 127 | c4749 | 2026-05-18T13:00:00Z | 2130.98 | 25.00 | c4845 | 2026-05-22T13:00:00Z | 2130.12 | TIME_STOP | 96 | -4.04 | -0.0101 | -24.82 | -0.0621 |
| 128 | c4850 | 2026-05-22T18:00:00Z | 2100.14 | 25.00 | c4863 | 2026-05-23T07:00:00Z | 2028.79 | STOP_ATR | 13 | -339.74 | -0.8493 | -360.53 | -0.9013 |
| 129 | c4864 | 2026-05-23T08:00:00Z | 2030.56 | 25.00 | c4870 | 2026-05-23T14:00:00Z | 2061.30 | TARGET_HIT | 6 | 151.39 | 0.3785 | 130.60 | 0.3265 |
| 130 | c4871 | 2026-05-23T15:00:00Z | 2060.23 | 25.00 | c4876 | 2026-05-23T20:00:00Z | 2146.20 | TARGET_HIT | 5 | 417.28 | 1.0432 | 396.50 | 0.9912 |
| 131 | c4894 | 2026-05-24T14:00:00Z | 2098.34 | 25.00 | c4918 | 2026-05-25T14:00:00Z | 2128.53 | TARGET_HIT | 24 | 143.88 | 0.3597 | 123.09 | 0.3077 |
| 132 | c4928 | 2026-05-26T00:00:00Z | 2097.67 | 25.00 | c4938 | 2026-05-26T10:00:00Z | 2127.59 | TARGET_HIT | 10 | 142.63 | 0.3566 | 121.85 | 0.3046 |
| 133 | c4943 | 2026-05-26T15:00:00Z | 2087.61 | 25.00 | c4973 | 2026-05-27T21:00:00Z | 2021.43 | STOP_ATR | 30 | -317.01 | -0.7925 | -337.80 | -0.8445 |
| 134 | c4974 | 2026-05-27T22:00:00Z | 2025.78 | 25.00 | c5070 | 2026-05-31T22:00:00Z | 2012.58 | TIME_STOP | 96 | -65.16 | -0.1629 | -85.95 | -0.2149 |
| 135 | c5078 | 2026-06-01T06:00:00Z | 1987.97 | 25.00 | c5111 | 2026-06-02T15:00:00Z | 1915.11 | STOP_ATR | 33 | -366.50 | -0.9163 | -387.29 | -0.9682 |
| 136 | c5112 | 2026-06-02T16:00:00Z | 1920.73 | 25.00 | c5122 | 2026-06-03T02:00:00Z | 1854.24 | STOP_ATR | 10 | -346.17 | -0.8654 | -366.96 | -0.9174 |
| 137 | c5123 | 2026-06-03T03:00:00Z | 1828.18 | 25.00 | c5124 | 2026-06-03T04:00:00Z | 1850.70 | TARGET_HIT | 1 | 123.18 | 0.3080 | 102.40 | 0.2560 |
| 138 | c5125 | 2026-06-03T05:00:00Z | 1873.47 | 25.00 | c5139 | 2026-06-03T19:00:00Z | 1803.53 | STOP_ATR | 14 | -373.32 | -0.9333 | -394.10 | -0.9853 |
| 139 | c5140 | 2026-06-03T20:00:00Z | 1781.37 | 25.00 | c5141 | 2026-06-03T21:00:00Z | 1850.28 | TARGET_HIT | 1 | 386.84 | 0.9671 | 366.05 | 0.9151 |
| 140 | c5142 | 2026-06-03T22:00:00Z | 1829.00 | 25.00 | c5154 | 2026-06-04T10:00:00Z | 1737.12 | STOP_ATR | 12 | -502.35 | -1.2559 | -523.14 | -1.3078 |
| 141 | c5155 | 2026-06-04T11:00:00Z | 1751.77 | 25.00 | c5156 | 2026-06-04T12:00:00Z | 1778.03 | TARGET_HIT | 1 | 149.91 | 0.3748 | 129.12 | 0.3228 |
| 142 | c5157 | 2026-06-04T13:00:00Z | 1785.72 | 25.00 | c5173 | 2026-06-05T05:00:00Z | 1684.36 | STOP_ATR | 16 | -567.61 | -1.4190 | -588.40 | -1.4710 |
| 143 | c5174 | 2026-06-05T06:00:00Z | 1656.50 | 25.00 | c5177 | 2026-06-05T09:00:00Z | 1682.72 | TARGET_HIT | 3 | 158.29 | 0.3957 | 137.50 | 0.3437 |
| 144 | c5178 | 2026-06-05T10:00:00Z | 1676.66 | 25.00 | c5183 | 2026-06-05T15:00:00Z | 1582.99 | STOP_ATR | 5 | -558.67 | -1.3967 | -579.46 | -1.4486 |
| 145 | c5184 | 2026-06-05T16:00:00Z | 1608.40 | 25.00 | c5196 | 2026-06-06T04:00:00Z | 1522.34 | STOP_ATR | 12 | -535.07 | -1.3377 | -555.85 | -1.3896 |
| 146 | c5197 | 2026-06-06T05:00:00Z | 1566.57 | 25.00 | c5219 | 2026-06-07T03:00:00Z | 1594.88 | TARGET_HIT | 22 | 180.71 | 0.4518 | 159.93 | 0.3998 |
| 147 | c5220 | 2026-06-07T04:00:00Z | 1596.81 | 25.00 | c5223 | 2026-06-07T07:00:00Z | 1615.38 | TARGET_HIT | 3 | 116.29 | 0.2907 | 95.51 | 0.2388 |
| 148 | c5224 | 2026-06-07T08:00:00Z | 1641.62 | 25.00 | c5238 | 2026-06-07T22:00:00Z | 1672.59 | TARGET_HIT | 14 | 188.66 | 0.4716 | 167.87 | 0.4197 |
| 149 | c5278 | 2026-06-09T14:00:00Z | 1645.99 | 25.00 | c5323 | 2026-06-11T11:00:00Z | 1666.79 | TARGET_HIT | 45 | 126.37 | 0.3159 | 105.58 | 0.2640 |
| 150 | c5324 | 2026-06-11T12:00:00Z | 1651.55 | 25.00 | c5329 | 2026-06-11T17:00:00Z | 1688.80 | TARGET_HIT | 5 | 225.55 | 0.5639 | 204.76 | 0.5119 |
| 151 | c5475 | 2026-06-17T19:00:00Z | 1734.78 | 25.00 | c5481 | 2026-06-18T01:00:00Z | 1755.05 | TARGET_HIT | 6 | 116.84 | 0.2921 | 96.06 | 0.2401 |
| 152 | c5483 | 2026-06-18T03:00:00Z | 1744.24 | 25.00 | c5495 | 2026-06-18T15:00:00Z | 1682.34 | STOP_ATR | 12 | -354.88 | -0.8872 | -375.67 | -0.9392 |
| 153 | c5496 | 2026-06-18T16:00:00Z | 1686.99 | 25.00 | c5500 | 2026-06-18T20:00:00Z | 1710.58 | TARGET_HIT | 4 | 139.83 | 0.3496 | 119.05 | 0.2976 |
| 154 | c5501 | 2026-06-18T21:00:00Z | 1708.38 | 25.00 | c5534 | 2026-06-20T06:00:00Z | 1727.77 | TARGET_HIT | 33 | 113.50 | 0.2837 | 92.71 | 0.2318 |
| 155 | c5541 | 2026-06-20T13:00:00Z | 1717.46 | 25.00 | c5543 | 2026-06-20T15:00:00Z | 1740.71 | TARGET_HIT | 2 | 135.37 | 0.3384 | 114.59 | 0.2865 |
| 156 | c5573 | 2026-06-21T21:00:00Z | 1718.51 | 25.00 | c5577 | 2026-06-22T01:00:00Z | 1743.81 | TARGET_HIT | 4 | 147.22 | 0.3681 | 126.43 | 0.3161 |
| 157 | c5606 | 2026-06-23T06:00:00Z | 1692.28 | 25.00 | c5639 | 2026-06-24T15:00:00Z | 1618.33 | STOP_ATR | 33 | -436.98 | -1.0925 | -457.77 | -1.1444 |
| 158 | c5640 | 2026-06-24T16:00:00Z | 1589.83 | 25.00 | c5644 | 2026-06-24T20:00:00Z | 1613.71 | TARGET_HIT | 4 | 150.20 | 0.3755 | 129.42 | 0.3235 |
| 159 | c5645 | 2026-06-24T21:00:00Z | 1621.18 | 25.00 | c5653 | 2026-06-25T05:00:00Z | 1645.81 | TARGET_HIT | 8 | 151.93 | 0.3798 | 131.14 | 0.3278 |
| 160 | c5654 | 2026-06-25T06:00:00Z | 1653.85 | 25.00 | c5661 | 2026-06-25T13:00:00Z | 1538.06 | STOP_ATR | 7 | -700.12 | -1.7503 | -720.91 | -1.8023 |
| 161 | c5662 | 2026-06-25T14:00:00Z | 1568.34 | 25.00 | c5709 | 2026-06-27T13:00:00Z | 1592.17 | TARGET_HIT | 47 | 151.94 | 0.3799 | 131.16 | 0.3279 |
| 162 | c5739 | 2026-06-28T19:00:00Z | 1564.69 | 25.00 | c5747 | 2026-06-29T03:00:00Z | 1584.81 | TARGET_HIT | 8 | 128.59 | 0.3215 | 107.80 | 0.2695 |
| 163 | c5780 | 2026-06-30T12:00:00Z | 1552.91 | 25.00 | c5784 | 2026-06-30T16:00:00Z | 1572.56 | TARGET_HIT | 4 | 126.54 | 0.3163 | 105.75 | 0.2644 |
| 164 | c5963 | 2026-07-08T03:00:00Z | 1751.78 | 25.00 | c6010 | 2026-07-10T02:00:00Z | 1772.81 | TARGET_HIT | 47 | 120.05 | 0.3001 | 99.26 | 0.2482 |
| 165 | c6092 | 2026-07-13T12:00:00Z | 1772.29 | 25.00 | c6114 | 2026-07-14T10:00:00Z | 1800.15 | TARGET_HIT | 22 | 157.20 | 0.3930 | 136.41 | 0.3410 |
| 166 | c6181 | 2026-07-17T05:00:00Z | 1823.90 | 25.00 | c6194 | 2026-07-17T18:00:00Z | 1847.01 | TARGET_HIT | 13 | 126.71 | 0.3168 | 105.92 | 0.2648 |
| 167 | c6195 | 2026-07-17T19:00:00Z | 1843.92 | 25.00 | c6226 | 2026-07-19T02:00:00Z | 1871.42 | TARGET_HIT | 31 | 149.14 | 0.3728 | 128.35 | 0.3209 |
| 168 | c6254 | 2026-07-20T06:00:00Z | 1849.62 | 25.00 | c6259 | 2026-07-20T11:00:00Z | 1893.22 | TARGET_HIT | 5 | 235.72 | 0.5893 | 214.94 | 0.5373 |
| 169 | c6337 | 2026-07-23T17:00:00Z | 1878.42 | 25.00 | c6407 | 2026-07-26T15:00:00Z | 1914.49 | TARGET_HIT | 70 | 192.02 | 0.4801 | 171.24 | 0.4281 |
| 170 | c6525 | 2026-07-31T13:00:00Z | 1867.30 | 25.00 | c6581 | 2026-08-02T21:00:00Z | 1890.52 | TARGET_HIT | 56 | 124.35 | 0.3109 | 103.56 | 0.2589 |
| 171 | c6584 | 2026-08-03T00:00:00Z | 1873.83 | 25.00 | c6648 | 2026-08-05T16:00:00Z | 1895.81 | TARGET_HIT | 64 | 117.30 | 0.2932 | 96.51 | 0.2413 |
| 172 | c6766 | 2026-08-10T14:00:00Z | 1893.64 | 25.00 | c6811 | 2026-08-12T11:00:00Z | 1915.72 | TARGET_HIT | 45 | 116.60 | 0.2915 | 95.81 | 0.2395 |
| 173 | c6818 | 2026-08-12T18:00:00Z | 1885.62 | 25.00 | c6914 | 2026-08-16T18:00:00Z | 1885.59 | TIME_STOP | 96 | -0.16 | -0.0004 | -20.95 | -0.0524 |
| 174 | c7202 | 2026-08-28T18:00:00Z | 2428.86 | 25.00 | c7231 | 2026-08-29T23:00:00Z | 2457.51 | TARGET_HIT | 29 | 117.96 | 0.2949 | 97.17 | 0.2429 |
| 175 | c7255 | 2026-08-30T23:00:00Z | 2416.81 | 25.00 | c7264 | 2026-08-31T08:00:00Z | 2446.27 | TARGET_HIT | 9 | 121.90 | 0.3047 | 101.11 | 0.2528 |
| 176 | c7265 | 2026-08-31T09:00:00Z | 2446.53 | 25.00 | c7273 | 2026-08-31T17:00:00Z | 2475.31 | TARGET_HIT | 8 | 117.64 | 0.2941 | 96.85 | 0.2421 |
| 177 | c7293 | 2026-09-01T13:00:00Z | 2444.00 | 25.00 | c7342 | 2026-09-03T14:00:00Z | 2489.31 | TARGET_HIT | 49 | 185.39 | 0.4635 | 164.61 | 0.4115 |
| 178 | c7493 | 2026-09-09T21:00:00Z | 2461.86 | 25.00 | c7532 | 2026-09-11T12:00:00Z | 2511.29 | TARGET_HIT | 39 | 200.78 | 0.5020 | 180.00 | 0.4500 |
| 179 | c7578 | 2026-09-13T10:00:00Z | 2472.68 | 25.00 | c7584 | 2026-09-13T16:00:00Z | 2504.87 | TARGET_HIT | 6 | 130.18 | 0.3255 | 109.40 | 0.2735 |
| 180 | c7622 | 2026-09-15T06:00:00Z | 2485.92 | 25.00 | c7630 | 2026-09-15T14:00:00Z | 2408.13 | STOP_ATR | 8 | -312.92 | -0.7823 | -333.71 | -0.8343 |
| 181 | c7631 | 2026-09-15T15:00:00Z | 2424.68 | 25.00 | c7676 | 2026-09-17T12:00:00Z | 2459.98 | TARGET_HIT | 45 | 145.59 | 0.3640 | 124.80 | 0.3120 |
| 182 | c7823 | 2026-09-23T15:00:00Z | 2656.47 | 25.00 | c7830 | 2026-09-23T22:00:00Z | 2690.32 | TARGET_HIT | 7 | 127.42 | 0.3186 | 106.64 | 0.2666 |
| 183 | c7841 | 2026-09-24T09:00:00Z | 2642.41 | 25.00 | c7847 | 2026-09-24T15:00:00Z | 2683.44 | TARGET_HIT | 6 | 155.27 | 0.3882 | 134.49 | 0.3362 |
| 184 | c7929 | 2026-09-28T01:00:00Z | 2657.14 | 25.00 | c7940 | 2026-09-28T12:00:00Z | 2690.95 | TARGET_HIT | 11 | 127.24 | 0.3181 | 106.46 | 0.2661 |
| 185 | c7954 | 2026-09-29T02:00:00Z | 2657.78 | 25.00 | c7958 | 2026-09-29T06:00:00Z | 2706.91 | TARGET_HIT | 4 | 184.85 | 0.4621 | 164.07 | 0.4102 |
| 186 | c7982 | 2026-09-30T06:00:00Z | 2662.08 | 25.00 | c7986 | 2026-09-30T10:00:00Z | 2695.48 | TARGET_HIT | 4 | 125.47 | 0.3137 | 104.68 | 0.2617 |
| 187 | c8145 | 2026-10-07T01:00:00Z | 2657.64 | 25.00 | c8156 | 2026-10-07T12:00:00Z | 2573.09 | STOP_ATR | 11 | -318.14 | -0.7953 | -338.93 | -0.8473 |
| 188 | c8157 | 2026-10-07T13:00:00Z | 2569.57 | 25.00 | c8183 | 2026-10-08T15:00:00Z | 2435.63 | STOP_ATR | 26 | -521.25 | -1.3031 | -542.04 | -1.3551 |
| 189 | c8184 | 2026-10-08T16:00:00Z | 2416.43 | 25.00 | c8186 | 2026-10-08T18:00:00Z | 2447.25 | TARGET_HIT | 2 | 127.54 | 0.3189 | 106.76 | 0.2669 |
| 190 | c8187 | 2026-10-08T19:00:00Z | 2464.57 | 25.00 | c8195 | 2026-10-09T03:00:00Z | 2493.37 | TARGET_HIT | 8 | 116.86 | 0.2921 | 96.07 | 0.2402 |
| 191 | c8196 | 2026-10-09T04:00:00Z | 2487.11 | 25.00 | c8255 | 2026-10-11T15:00:00Z | 2535.91 | TARGET_HIT | 59 | 196.21 | 0.4905 | 175.42 | 0.4386 |
| 192 | c8286 | 2026-10-12T22:00:00Z | 2466.62 | 25.00 | c8291 | 2026-10-13T03:00:00Z | 2509.09 | TARGET_HIT | 5 | 172.18 | 0.4304 | 151.39 | 0.3785 |
| 193 | c8325 | 2026-10-14T13:00:00Z | 2452.70 | 25.00 | c8339 | 2026-10-15T03:00:00Z | 2360.25 | STOP_ATR | 14 | -376.93 | -0.9423 | -397.72 | -0.9943 |
| 194 | c8340 | 2026-10-15T04:00:00Z | 2383.47 | 25.00 | c8351 | 2026-10-15T15:00:00Z | 2440.81 | TARGET_HIT | 11 | 240.57 | 0.6014 | 219.79 | 0.5495 |
| 195 | c8352 | 2026-10-15T16:00:00Z | 2434.63 | 25.00 | c8357 | 2026-10-15T21:00:00Z | 2461.76 | TARGET_HIT | 5 | 111.43 | 0.2786 | 90.65 | 0.2266 |
| 196 | c8358 | 2026-10-15T22:00:00Z | 2455.99 | 25.00 | c8405 | 2026-10-17T21:00:00Z | 2381.25 | STOP_ATR | 47 | -304.32 | -0.7608 | -325.10 | -0.8128 |
| 197 | c8406 | 2026-10-17T22:00:00Z | 2393.39 | 25.00 | c8411 | 2026-10-18T03:00:00Z | 2425.43 | TARGET_HIT | 5 | 133.87 | 0.3347 | 113.08 | 0.2827 |
| 198 | c8421 | 2026-10-18T13:00:00Z | 2396.18 | 25.00 | c8433 | 2026-10-19T01:00:00Z | 2424.29 | TARGET_HIT | 12 | 117.31 | 0.2933 | 96.52 | 0.2413 |
| 199 | c8447 | 2026-10-19T15:00:00Z | 2394.44 | 25.00 | c8470 | 2026-10-20T14:00:00Z | 2472.45 | TARGET_HIT | 23 | 325.80 | 0.8145 | 305.01 | 0.7625 |
| 200 | c8520 | 2026-10-22T16:00:00Z | 2380.46 | 25.00 | c8530 | 2026-10-23T02:00:00Z | 2416.08 | TARGET_HIT | 10 | 149.63 | 0.3741 | 128.85 | 0.3221 |
| 201 | c8532 | 2026-10-23T04:00:00Z | 2394.14 | 25.00 | c8567 | 2026-10-24T15:00:00Z | 2306.73 | STOP_ATR | 35 | -365.10 | -0.9127 | -385.89 | -0.9647 |
| 202 | c8568 | 2026-10-24T16:00:00Z | 2318.19 | 25.00 | c8572 | 2026-10-24T20:00:00Z | 2347.15 | TARGET_HIT | 4 | 124.93 | 0.3123 | 104.14 | 0.2603 |
| 203 | c8573 | 2026-10-24T21:00:00Z | 2340.08 | 25.00 | c8580 | 2026-10-25T04:00:00Z | 2368.11 | TARGET_HIT | 7 | 119.78 | 0.2995 | 99.00 | 0.2475 |
| 204 | c8581 | 2026-10-25T05:00:00Z | 2353.48 | 25.00 | c8677 | 2026-10-29T05:00:00Z | 2323.09 | TIME_STOP | 96 | -129.13 | -0.3228 | -149.91 | -0.3748 |

### 3.5 V100 — vốn 100 USD — required 61.18 bps (đối chiếu cổng kinh tế §61)

Mọi ENTRY:

| # | Chu kỳ (i) | Thời điểm (UTC) | Giá vào | Loại | Lý do §108 | orderUsd | BUY LEVEL | spacing bps | required bps | Regime | pipeline |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | c399 | 2025-11-18T07:00:00Z | 3024.33 | ENTRY | ENTRY_READY | 25.00 | 3124.45 | 137.99 | 61.18 | sideways | true |
| 2 | c412 | 2025-11-18T20:00:00Z | 3122.92 | ENTRY | ENTRY_READY | 25.00 | 3130.85 | 117.54 | 61.18 | sideways | true |
| 3 | c432 | 2025-11-19T16:00:00Z | 2950.25 | ENTRY | ENTRY_READY | 25.00 | 3067.38 | 125.89 | 61.18 | sideways | true |
| 4 | c438 | 2025-11-19T22:00:00Z | 2984.70 | ENTRY | ENTRY_READY | 25.00 | 3065.55 | 131.85 | 61.18 | sideways | true |
| 5 | c440 | 2025-11-20T00:00:00Z | 3019.20 | ENTRY | ENTRY_READY | 25.00 | 3066.60 | 128.45 | 61.18 | sideways | true |
| 6 | c457 | 2025-11-20T17:00:00Z | 2833.85 | ENTRY | ENTRY_READY | 25.00 | 3018.00 | 132.68 | 61.18 | sideways | true |
| 7 | c462 | 2025-11-20T22:00:00Z | 2886.46 | ENTRY | ENTRY_READY | 25.00 | 3008.39 | 132.58 | 61.18 | sideways | true |
| 8 | c472 | 2025-11-21T08:00:00Z | 2738.25 | ENTRY | ENTRY_READY | 25.00 | 2982.43 | 157.74 | 61.18 | sideways | true |
| 9 | c511 | 2025-11-22T23:00:00Z | 2770.18 | ENTRY | ENTRY_READY | 25.00 | 2803.00 | 110.00 | 61.18 | sideways | true |
| 10 | c519 | 2025-11-23T07:00:00Z | 2793.95 | ENTRY | ENTRY_READY | 25.00 | 2803.00 | 110.00 | 61.18 | sideways | true |
| 11 | c528 | 2025-11-23T16:00:00Z | 2800.39 | ENTRY | ENTRY_READY | 25.00 | 2803.00 | 110.00 | 61.18 | sideways | true |
| 12 | c535 | 2025-11-23T23:00:00Z | 2802.19 | ENTRY | ENTRY_READY | 25.00 | 2803.00 | 110.00 | 61.18 | sideways | true |
| 13 | c545 | 2025-11-24T09:00:00Z | 2797.61 | ENTRY | ENTRY_READY | 25.00 | 2803.00 | 110.00 | 61.18 | sideways | true |
| 14 | c704 | 2025-12-01T00:00:00Z | 2836.78 | ENTRY | ENTRY_READY | 25.00 | 2989.47 | 110.00 | 61.18 | sideways | true |
| 15 | c720 | 2025-12-01T16:00:00Z | 2731.97 | ENTRY | ENTRY_READY | 25.00 | 2975.61 | 110.00 | 61.18 | sideways | true |
| 16 | c726 | 2025-12-01T22:00:00Z | 2797.15 | ENTRY | ENTRY_READY | 25.00 | 2971.94 | 110.00 | 61.18 | sideways | true |
| 17 | c742 | 2025-12-02T14:00:00Z | 2895.00 | ENTRY | ENTRY_READY | 25.00 | 2961.77 | 110.00 | 61.18 | sideways | true |
| 18 | c818 | 2025-12-05T18:00:00Z | 3007.40 | ENTRY | ENTRY_READY | 25.00 | 3026.33 | 110.00 | 61.18 | sideways | true |
| 19 | c862 | 2025-12-07T14:00:00Z | 2942.75 | ENTRY | ENTRY_READY | 25.00 | 3053.65 | 110.00 | 61.18 | sideways | true |
| 20 | c864 | 2025-12-07T16:00:00Z | 3040.05 | ENTRY | ENTRY_READY | 25.00 | 3053.65 | 110.00 | 61.18 | sideways | true |
| 21 | c870 | 2025-12-07T22:00:00Z | 3033.21 | ENTRY | ENTRY_READY | 25.00 | 3053.65 | 110.00 | 61.18 | sideways | true |
| 22 | c983 | 2025-12-12T15:00:00Z | 3071.22 | ENTRY | ENTRY_READY | 25.00 | 3205.13 | 110.00 | 61.18 | sideways | true |
| 23 | c1001 | 2025-12-13T09:00:00Z | 3118.19 | ENTRY | ENTRY_READY | 25.00 | 3205.13 | 110.00 | 61.18 | sideways | true |
| 24 | c1054 | 2025-12-15T14:00:00Z | 3049.01 | ENTRY | ENTRY_READY | 25.00 | 3078.94 | 110.00 | 61.18 | sideways | true |
| 25 | c1058 | 2025-12-15T18:00:00Z | 2938.12 | ENTRY | ENTRY_READY | 25.00 | 3076.62 | 110.00 | 61.18 | sideways | true |
| 26 | c1103 | 2025-12-17T15:00:00Z | 2904.87 | ENTRY | ENTRY_READY | 25.00 | 2970.53 | 110.00 | 61.18 | sideways | true |
| 27 | c1126 | 2025-12-18T14:00:00Z | 2950.44 | ENTRY | ENTRY_READY | 25.00 | 2970.53 | 110.00 | 61.18 | sideways | true |
| 28 | c1131 | 2025-12-18T19:00:00Z | 2782.20 | ENTRY | ENTRY_READY | 25.00 | 2905.56 | 129.05 | 61.18 | sideways | true |
| 29 | c1134 | 2025-12-18T22:00:00Z | 2829.64 | ENTRY | ENTRY_READY | 25.00 | 2904.19 | 121.52 | 61.18 | sideways | true |
| 30 | c1245 | 2025-12-23T13:00:00Z | 2941.91 | ENTRY | ENTRY_READY | 25.00 | 2946.98 | 110.00 | 61.18 | sideways | true |
| 31 | c1318 | 2025-12-26T14:00:00Z | 2917.48 | ENTRY | ENTRY_READY | 25.00 | 2918.25 | 110.00 | 61.18 | sideways | true |
| 32 | c1622 | 2026-01-08T06:00:00Z | 3105.34 | ENTRY | ENTRY_READY | 25.00 | 3134.95 | 110.00 | 61.18 | sideways | true |
| 33 | c1823 | 2026-01-16T15:00:00Z | 3264.51 | ENTRY | ENTRY_READY | 25.00 | 3267.27 | 110.00 | 61.18 | sideways | true |
| 34 | c1880 | 2026-01-19T00:00:00Z | 3212.46 | ENTRY | ENTRY_READY | 25.00 | 3273.18 | 110.00 | 61.18 | sideways | true |
| 35 | c1913 | 2026-01-20T09:00:00Z | 3094.36 | ENTRY | ENTRY_READY | 25.00 | 3257.15 | 110.00 | 61.18 | sideways | true |
| 36 | c1922 | 2026-01-20T18:00:00Z | 2992.02 | ENTRY | ENTRY_READY | 25.00 | 3255.58 | 110.00 | 61.18 | sideways | true |
| 37 | c1945 | 2026-01-21T17:00:00Z | 2904.01 | ENTRY | ENTRY_READY | 25.00 | 3172.04 | 110.00 | 61.18 | sideways | true |
| 38 | c1948 | 2026-01-21T20:00:00Z | 3032.09 | ENTRY | ENTRY_READY | 25.00 | 3158.94 | 126.43 | 61.18 | sideways | true |
| 39 | c1967 | 2026-01-22T15:00:00Z | 2942.24 | ENTRY | ENTRY_READY | 25.00 | 3006.83 | 110.00 | 61.18 | sideways | true |
| 40 | c1981 | 2026-01-23T05:00:00Z | 2968.64 | ENTRY | ENTRY_READY | 25.00 | 2972.75 | 110.00 | 61.18 | sideways | true |
| 41 | c2043 | 2026-01-25T19:00:00Z | 2813.00 | ENTRY | ENTRY_READY | 25.00 | 2924.04 | 110.00 | 61.18 | sideways | true |
| 42 | c2050 | 2026-01-26T02:00:00Z | 2865.97 | ENTRY | ENTRY_READY | 25.00 | 2921.05 | 110.00 | 61.18 | sideways | true |
| 43 | c2056 | 2026-01-26T08:00:00Z | 2912.29 | ENTRY | ENTRY_READY | 25.00 | 2921.05 | 110.00 | 61.18 | sideways | true |
| 44 | c2081 | 2026-01-27T09:00:00Z | 2908.01 | ENTRY | ENTRY_READY | 25.00 | 2921.05 | 110.00 | 61.18 | sideways | true |
| 45 | c2134 | 2026-01-29T14:00:00Z | 2876.45 | ENTRY | ENTRY_READY | 25.00 | 2904.24 | 110.00 | 61.18 | sideways | true |
| 46 | c2139 | 2026-01-29T19:00:00Z | 2797.50 | ENTRY | ENTRY_READY | 25.00 | 2904.24 | 110.00 | 61.18 | sideways | true |
| 47 | c2165 | 2026-01-30T21:00:00Z | 2704.72 | ENTRY | ENTRY_READY | 25.00 | 2899.40 | 126.67 | 61.18 | sideways | true |
| 48 | c2183 | 2026-01-31T15:00:00Z | 2534.34 | ENTRY | ENTRY_READY | 25.00 | 2798.82 | 110.70 | 61.18 | sideways | true |
| 49 | c2197 | 2026-02-01T05:00:00Z | 2430.91 | ENTRY | ENTRY_READY | 25.00 | 2704.28 | 137.51 | 61.18 | sideways | true |
| 50 | c2209 | 2026-02-01T17:00:00Z | 2314.63 | ENTRY | ENTRY_READY | 25.00 | 2678.85 | 153.28 | 61.18 | sideways | true |
| 51 | c2211 | 2026-02-01T19:00:00Z | 2320.62 | ENTRY | ENTRY_READY | 25.00 | 2668.53 | 159.07 | 61.18 | sideways | true |
| 52 | c2232 | 2026-02-02T16:00:00Z | 2358.99 | ENTRY | ENTRY_READY | 25.00 | 2424.19 | 177.92 | 61.18 | sideways | true |
| 53 | c2255 | 2026-02-03T15:00:00Z | 2303.32 | ENTRY | ENTRY_READY | 25.00 | 2334.35 | 133.94 | 61.18 | sideways | true |
| 54 | c2259 | 2026-02-03T19:00:00Z | 2205.75 | ENTRY | ENTRY_READY | 25.00 | 2310.42 | 180.99 | 61.18 | sideways | true |
| 55 | c2261 | 2026-02-03T21:00:00Z | 2283.99 | ENTRY | ENTRY_READY | 25.00 | 2305.65 | 201.67 | 61.18 | sideways | true |
| 56 | c2279 | 2026-02-04T15:00:00Z | 2151.96 | ENTRY | ENTRY_READY | 25.00 | 2276.61 | 160.60 | 61.18 | sideways | true |
| 57 | c2284 | 2026-02-04T20:00:00Z | 2172.25 | ENTRY | ENTRY_READY | 25.00 | 2258.98 | 182.30 | 61.18 | sideways | true |
| 58 | c2304 | 2026-02-05T16:00:00Z | 1998.70 | ENTRY | ENTRY_READY | 25.00 | 2215.12 | 218.38 | 61.18 | sideways | true |
| 59 | c2312 | 2026-02-06T00:00:00Z | 1870.90 | ENTRY | ENTRY_READY | 25.00 | 2177.85 | 292.26 | 61.18 | sideways | true |
| 60 | c2314 | 2026-02-06T02:00:00Z | 1907.60 | ENTRY | ENTRY_READY | 25.00 | 2178.17 | 283.74 | 61.18 | sideways | true |
| 61 | c2327 | 2026-02-06T15:00:00Z | 1980.66 | ENTRY | ENTRY_READY | 25.00 | 2117.58 | 207.64 | 61.18 | sideways | true |
| 62 | c2329 | 2026-02-06T17:00:00Z | 2067.41 | ENTRY | ENTRY_READY | 25.00 | 2117.36 | 208.68 | 61.18 | sideways | true |
| 63 | c2369 | 2026-02-08T09:00:00Z | 2100.40 | ENTRY | ENTRY_READY | 25.00 | 2138.01 | 111.64 | 61.18 | sideways | true |
| 64 | c2372 | 2026-02-08T12:00:00Z | 2131.43 | ENTRY | ENTRY_READY | 25.00 | 2138.06 | 111.38 | 61.18 | sideways | true |
| 65 | c2394 | 2026-02-09T10:00:00Z | 2022.76 | ENTRY | ENTRY_READY | 25.00 | 2039.48 | 112.98 | 61.18 | sideways | true |
| 66 | c2414 | 2026-02-10T06:00:00Z | 2009.40 | ENTRY | ENTRY_READY | 25.00 | 2036.86 | 125.80 | 61.18 | sideways | true |
| 67 | c2426 | 2026-02-10T18:00:00Z | 2009.36 | ENTRY | ENTRY_READY | 25.00 | 2038.31 | 118.70 | 61.18 | sideways | true |
| 68 | c2442 | 2026-02-11T10:00:00Z | 1939.53 | ENTRY | ENTRY_READY | 25.00 | 2048.24 | 110.00 | 61.18 | sideways | true |
| 69 | c2454 | 2026-02-11T22:00:00Z | 1951.29 | ENTRY | ENTRY_READY | 25.00 | 2027.49 | 118.72 | 61.18 | sideways | true |
| 70 | c2463 | 2026-02-12T07:00:00Z | 1967.89 | ENTRY | ENTRY_READY | 25.00 | 2001.56 | 110.00 | 61.18 | sideways | true |
| 71 | c2467 | 2026-02-12T11:00:00Z | 1989.02 | ENTRY | ENTRY_READY | 25.00 | 2001.56 | 110.00 | 61.18 | sideways | true |
| 72 | c2473 | 2026-02-12T17:00:00Z | 1910.51 | ENTRY | ENTRY_READY | 25.00 | 1992.61 | 110.00 | 61.18 | sideways | true |
| 73 | c2479 | 2026-02-12T23:00:00Z | 1947.94 | ENTRY | ENTRY_READY | 25.00 | 1986.90 | 110.00 | 61.18 | sideways | true |
| 74 | c2546 | 2026-02-15T18:00:00Z | 1959.77 | ENTRY | ENTRY_READY | 25.00 | 1968.22 | 110.00 | 61.18 | sideways | true |
| 75 | c2567 | 2026-02-16T15:00:00Z | 1956.61 | ENTRY | ENTRY_READY | 25.00 | 1968.22 | 110.00 | 61.18 | sideways | true |
| 76 | c2586 | 2026-02-17T10:00:00Z | 1967.02 | ENTRY | ENTRY_READY | 25.00 | 1968.22 | 110.00 | 61.18 | sideways | true |
| 77 | c2590 | 2026-02-17T14:00:00Z | 1948.61 | ENTRY | ENTRY_READY | 25.00 | 1968.22 | 110.00 | 61.18 | sideways | true |
| 78 | c2593 | 2026-02-17T17:00:00Z | 1966.41 | ENTRY | ENTRY_READY | 25.00 | 1968.22 | 110.00 | 61.18 | sideways | true |
| 79 | c2618 | 2026-02-18T18:00:00Z | 1952.78 | ENTRY | ENTRY_READY | 25.00 | 1968.22 | 110.00 | 61.18 | sideways | true |
| 80 | c2633 | 2026-02-19T09:00:00Z | 1963.90 | ENTRY | ENTRY_READY | 25.00 | 1968.22 | 110.00 | 61.18 | sideways | true |
| 81 | c2713 | 2026-02-22T17:00:00Z | 1940.44 | ENTRY | ENTRY_READY | 25.00 | 1945.30 | 110.00 | 61.18 | sideways | true |
| 82 | c2722 | 2026-02-23T02:00:00Z | 1863.30 | ENTRY | ENTRY_READY | 25.00 | 1941.97 | 110.00 | 61.18 | sideways | true |
| 83 | c2728 | 2026-02-23T08:00:00Z | 1880.56 | ENTRY | ENTRY_READY | 25.00 | 1938.97 | 110.00 | 61.18 | sideways | true |
| 84 | c2730 | 2026-02-23T10:00:00Z | 1913.75 | ENTRY | ENTRY_READY | 25.00 | 1938.13 | 110.00 | 61.18 | sideways | true |
| 85 | c2746 | 2026-02-24T02:00:00Z | 1843.56 | ENTRY | ENTRY_READY | 25.00 | 1938.13 | 110.00 | 61.18 | sideways | true |
| 86 | c2770 | 2026-02-25T02:00:00Z | 1920.86 | ENTRY | ENTRY_READY | 25.00 | 1938.13 | 110.00 | 61.18 | sideways | true |
| 87 | c2846 | 2026-02-28T06:00:00Z | 1842.86 | ENTRY | ENTRY_READY | 25.00 | 1939.63 | 110.00 | 61.18 | sideways | true |
| 88 | c2848 | 2026-02-28T08:00:00Z | 1852.64 | ENTRY | ENTRY_READY | 25.00 | 1939.63 | 110.00 | 61.18 | sideways | true |
| 89 | c2854 | 2026-02-28T14:00:00Z | 1887.81 | ENTRY | ENTRY_READY | 25.00 | 1939.63 | 110.00 | 61.18 | sideways | true |
| 90 | c2884 | 2026-03-01T20:00:00Z | 1913.92 | ENTRY | ENTRY_READY | 25.00 | 1936.31 | 127.13 | 61.18 | sideways | true |
| 91 | c2900 | 2026-03-02T12:00:00Z | 1938.50 | ENTRY | ENTRY_READY | 25.00 | 1939.63 | 110.00 | 61.18 | sideways | true |
| 92 | c2998 | 2026-03-06T14:00:00Z | 1981.66 | ENTRY | ENTRY_READY | 25.00 | 2016.04 | 110.00 | 61.18 | sideways | true |
| 93 | c3062 | 2026-03-09T06:00:00Z | 1985.15 | ENTRY | ENTRY_READY | 25.00 | 2016.04 | 110.00 | 61.18 | sideways | true |
| 94 | c3074 | 2026-03-09T18:00:00Z | 2011.84 | ENTRY | ENTRY_READY | 25.00 | 2016.04 | 110.00 | 61.18 | sideways | true |
| 95 | c3109 | 2026-03-11T05:00:00Z | 2014.64 | ENTRY | ENTRY_READY | 25.00 | 2016.04 | 110.00 | 61.18 | sideways | true |
| 96 | c3284 | 2026-03-18T12:00:00Z | 2237.51 | ENTRY | ENTRY_READY | 25.00 | 2246.78 | 110.00 | 61.18 | sideways | true |
| 97 | c3304 | 2026-03-19T08:00:00Z | 2160.63 | ENTRY | ENTRY_READY | 25.00 | 2250.78 | 110.00 | 61.18 | sideways | true |
| 98 | c3306 | 2026-03-19T10:00:00Z | 2172.73 | ENTRY | ENTRY_READY | 25.00 | 2250.78 | 110.00 | 61.18 | sideways | true |
| 99 | c3368 | 2026-03-22T00:00:00Z | 2087.55 | ENTRY | ENTRY_READY | 25.00 | 2130.28 | 110.00 | 61.18 | sideways | true |
| 100 | c3372 | 2026-03-22T04:00:00Z | 2119.24 | ENTRY | ENTRY_READY | 25.00 | 2130.28 | 110.00 | 61.18 | sideways | true |
| 101 | c3390 | 2026-03-22T22:00:00Z | 2062.74 | ENTRY | ENTRY_READY | 25.00 | 2121.75 | 110.00 | 61.18 | sideways | true |
| 102 | c3433 | 2026-03-24T17:00:00Z | 2109.58 | ENTRY | ENTRY_READY | 25.00 | 2121.75 | 110.00 | 61.18 | sideways | true |
| 103 | c3469 | 2026-03-26T05:00:00Z | 2120.10 | ENTRY | ENTRY_READY | 25.00 | 2121.75 | 110.00 | 61.18 | sideways | true |
| 104 | c3482 | 2026-03-26T18:00:00Z | 2047.07 | ENTRY | ENTRY_READY | 25.00 | 2122.05 | 110.00 | 61.18 | sideways | true |
| 105 | c3490 | 2026-03-27T02:00:00Z | 2068.02 | ENTRY | ENTRY_READY | 25.00 | 2122.05 | 110.00 | 61.18 | sideways | true |
| 106 | c3499 | 2026-03-27T11:00:00Z | 1991.53 | ENTRY | ENTRY_READY | 25.00 | 2122.05 | 110.00 | 61.18 | sideways | true |
| 107 | c3526 | 2026-03-28T14:00:00Z | 2020.91 | ENTRY | ENTRY_READY | 25.00 | 2049.40 | 110.00 | 61.18 | sideways | true |
| 108 | c3565 | 2026-03-30T05:00:00Z | 2047.91 | ENTRY | ENTRY_READY | 25.00 | 2049.40 | 110.00 | 61.18 | sideways | true |
| 109 | c3577 | 2026-03-30T17:00:00Z | 2041.86 | ENTRY | ENTRY_READY | 25.00 | 2049.40 | 110.00 | 61.18 | sideways | true |
| 110 | c3592 | 2026-03-31T08:00:00Z | 2039.87 | ENTRY | ENTRY_READY | 25.00 | 2049.40 | 110.00 | 61.18 | sideways | true |
| 111 | c3598 | 2026-03-31T14:00:00Z | 2045.90 | ENTRY | ENTRY_READY | 25.00 | 2049.40 | 110.00 | 61.18 | sideways | true |
| 112 | c3643 | 2026-04-02T11:00:00Z | 2033.20 | ENTRY | ENTRY_READY | 25.00 | 2036.36 | 110.00 | 61.18 | sideways | true |
| 113 | c3716 | 2026-04-05T12:00:00Z | 2028.60 | ENTRY | ENTRY_READY | 25.00 | 2032.61 | 110.00 | 61.18 | sideways | true |
| 114 | c3882 | 2026-04-12T10:00:00Z | 2201.73 | ENTRY | ENTRY_READY | 25.00 | 2203.85 | 110.00 | 61.18 | sideways | true |
| 115 | c4047 | 2026-04-19T07:00:00Z | 2316.10 | ENTRY | ENTRY_READY | 25.00 | 2320.50 | 110.00 | 61.18 | sideways | true |
| 116 | c4247 | 2026-04-27T15:00:00Z | 2275.08 | ENTRY | ENTRY_READY | 25.00 | 2293.68 | 110.00 | 61.18 | sideways | true |
| 117 | c4258 | 2026-04-28T02:00:00Z | 2288.88 | ENTRY | ENTRY_READY | 25.00 | 2293.68 | 110.00 | 61.18 | sideways | true |
| 118 | c4295 | 2026-04-29T15:00:00Z | 2272.88 | ENTRY | ENTRY_READY | 25.00 | 2288.68 | 110.00 | 61.18 | sideways | true |
| 119 | c4348 | 2026-05-01T20:00:00Z | 2284.78 | ENTRY | ENTRY_READY | 25.00 | 2288.68 | 110.00 | 61.18 | sideways | true |
| 120 | c4472 | 2026-05-07T00:00:00Z | 2329.91 | ENTRY | ENTRY_READY | 25.00 | 2333.78 | 110.00 | 61.18 | sideways | true |
| 121 | c4564 | 2026-05-10T20:00:00Z | 2328.72 | ENTRY | ENTRY_READY | 25.00 | 2333.78 | 110.00 | 61.18 | sideways | true |
| 122 | c4571 | 2026-05-11T03:00:00Z | 2330.53 | ENTRY | ENTRY_READY | 25.00 | 2333.78 | 110.00 | 61.18 | sideways | true |
| 123 | c4632 | 2026-05-13T16:00:00Z | 2250.91 | ENTRY | ENTRY_READY | 25.00 | 2301.42 | 110.00 | 61.18 | sideways | true |
| 124 | c4655 | 2026-05-14T15:00:00Z | 2298.39 | ENTRY | ENTRY_READY | 25.00 | 2301.42 | 110.00 | 61.18 | sideways | true |
| 125 | c4678 | 2026-05-15T14:00:00Z | 2213.31 | ENTRY | ENTRY_READY | 25.00 | 2258.02 | 110.00 | 61.18 | sideways | true |
| 126 | c4736 | 2026-05-18T00:00:00Z | 2115.59 | ENTRY | ENTRY_READY | 25.00 | 2198.63 | 110.00 | 61.18 | sideways | true |
| 127 | c4749 | 2026-05-18T13:00:00Z | 2130.98 | ENTRY | ENTRY_READY | 25.00 | 2167.92 | 110.00 | 61.18 | sideways | true |
| 128 | c4850 | 2026-05-22T18:00:00Z | 2100.14 | ENTRY | ENTRY_READY | 25.00 | 2105.99 | 110.00 | 61.18 | sideways | true |
| 129 | c4864 | 2026-05-23T08:00:00Z | 2030.56 | ENTRY | ENTRY_READY | 25.00 | 2101.66 | 110.00 | 61.18 | sideways | true |
| 130 | c4871 | 2026-05-23T15:00:00Z | 2060.23 | ENTRY | ENTRY_READY | 25.00 | 2101.66 | 110.00 | 61.18 | sideways | true |
| 131 | c4894 | 2026-05-24T14:00:00Z | 2098.34 | ENTRY | ENTRY_READY | 25.00 | 2101.66 | 110.00 | 61.18 | sideways | true |
| 132 | c4928 | 2026-05-26T00:00:00Z | 2097.67 | ENTRY | ENTRY_READY | 25.00 | 2101.66 | 110.00 | 61.18 | sideways | true |
| 133 | c4943 | 2026-05-26T15:00:00Z | 2087.61 | ENTRY | ENTRY_READY | 25.00 | 2101.66 | 110.00 | 61.18 | sideways | true |
| 134 | c4974 | 2026-05-27T22:00:00Z | 2025.78 | ENTRY | ENTRY_READY | 25.00 | 2076.20 | 110.00 | 61.18 | sideways | true |
| 135 | c5078 | 2026-06-01T06:00:00Z | 1987.97 | ENTRY | ENTRY_READY | 25.00 | 1992.79 | 110.00 | 61.18 | sideways | true |
| 136 | c5112 | 2026-06-02T16:00:00Z | 1920.73 | ENTRY | ENTRY_READY | 25.00 | 1988.72 | 110.00 | 61.18 | sideways | true |
| 137 | c5123 | 2026-06-03T03:00:00Z | 1828.18 | ENTRY | ENTRY_READY | 25.00 | 1982.24 | 110.00 | 61.18 | sideways | true |
| 138 | c5125 | 2026-06-03T05:00:00Z | 1873.47 | ENTRY | ENTRY_READY | 25.00 | 1979.80 | 110.00 | 61.18 | sideways | true |
| 139 | c5140 | 2026-06-03T20:00:00Z | 1781.37 | ENTRY | ENTRY_READY | 25.00 | 1963.02 | 110.00 | 61.18 | sideways | true |
| 140 | c5142 | 2026-06-03T22:00:00Z | 1829.00 | ENTRY | ENTRY_READY | 25.00 | 1960.79 | 117.91 | 61.18 | sideways | true |
| 141 | c5155 | 2026-06-04T11:00:00Z | 1751.77 | ENTRY | ENTRY_READY | 25.00 | 1944.77 | 129.32 | 61.18 | sideways | true |
| 142 | c5157 | 2026-06-04T13:00:00Z | 1785.72 | ENTRY | ENTRY_READY | 25.00 | 1929.28 | 132.67 | 61.18 | sideways | true |
| 143 | c5174 | 2026-06-05T06:00:00Z | 1656.50 | ENTRY | ENTRY_READY | 25.00 | 1841.66 | 142.68 | 61.18 | sideways | true |
| 144 | c5178 | 2026-06-05T10:00:00Z | 1676.66 | ENTRY | ENTRY_READY | 25.00 | 1834.00 | 136.78 | 61.18 | sideways | true |
| 145 | c5184 | 2026-06-05T16:00:00Z | 1608.40 | ENTRY | ENTRY_READY | 25.00 | 1802.46 | 165.56 | 61.18 | sideways | true |
| 146 | c5197 | 2026-06-06T05:00:00Z | 1566.57 | ENTRY | ENTRY_READY | 25.00 | 1748.34 | 177.80 | 61.18 | sideways | true |
| 147 | c5220 | 2026-06-07T04:00:00Z | 1596.81 | ENTRY | ENTRY_READY | 25.00 | 1688.41 | 110.00 | 61.18 | sideways | true |
| 148 | c5224 | 2026-06-07T08:00:00Z | 1641.62 | ENTRY | ENTRY_READY | 25.00 | 1652.04 | 110.00 | 61.18 | sideways | true |
| 149 | c5278 | 2026-06-09T14:00:00Z | 1645.99 | ENTRY | ENTRY_READY | 25.00 | 1652.04 | 110.00 | 61.18 | sideways | true |
| 150 | c5324 | 2026-06-11T12:00:00Z | 1651.55 | ENTRY | ENTRY_READY | 25.00 | 1652.04 | 110.00 | 61.18 | sideways | true |
| 151 | c5475 | 2026-06-17T19:00:00Z | 1734.78 | ENTRY | ENTRY_READY | 25.00 | 1745.87 | 110.00 | 61.18 | sideways | true |
| 152 | c5483 | 2026-06-18T03:00:00Z | 1744.24 | ENTRY | ENTRY_READY | 25.00 | 1745.87 | 110.00 | 61.18 | sideways | true |
| 153 | c5496 | 2026-06-18T16:00:00Z | 1686.99 | ENTRY | ENTRY_READY | 25.00 | 1747.65 | 110.00 | 61.18 | sideways | true |
| 154 | c5501 | 2026-06-18T21:00:00Z | 1708.38 | ENTRY | ENTRY_READY | 25.00 | 1747.65 | 110.00 | 61.18 | sideways | true |
| 155 | c5541 | 2026-06-20T13:00:00Z | 1717.46 | ENTRY | ENTRY_READY | 25.00 | 1721.07 | 110.00 | 61.18 | sideways | true |
| 156 | c5573 | 2026-06-21T21:00:00Z | 1718.51 | ENTRY | ENTRY_READY | 25.00 | 1721.07 | 110.00 | 61.18 | sideways | true |
| 157 | c5606 | 2026-06-23T06:00:00Z | 1692.28 | ENTRY | ENTRY_READY | 25.00 | 1707.24 | 110.00 | 61.18 | sideways | true |
| 158 | c5640 | 2026-06-24T16:00:00Z | 1589.83 | ENTRY | ENTRY_READY | 25.00 | 1708.22 | 110.00 | 61.18 | sideways | true |
| 159 | c5645 | 2026-06-24T21:00:00Z | 1621.18 | ENTRY | ENTRY_READY | 25.00 | 1706.39 | 110.00 | 61.18 | sideways | true |
| 160 | c5654 | 2026-06-25T06:00:00Z | 1653.85 | ENTRY | ENTRY_READY | 25.00 | 1669.15 | 110.00 | 61.18 | sideways | true |
| 161 | c5662 | 2026-06-25T14:00:00Z | 1568.34 | ENTRY | ENTRY_READY | 25.00 | 1650.11 | 128.20 | 61.18 | sideways | true |
| 162 | c5739 | 2026-06-28T19:00:00Z | 1564.69 | ENTRY | ENTRY_READY | 25.00 | 1567.01 | 110.00 | 61.18 | sideways | true |
| 163 | c5780 | 2026-06-30T12:00:00Z | 1552.91 | ENTRY | ENTRY_READY | 25.00 | 1567.01 | 110.00 | 61.18 | sideways | true |
| 164 | c5963 | 2026-07-08T03:00:00Z | 1751.78 | ENTRY | ENTRY_READY | 25.00 | 1753.02 | 110.00 | 61.18 | sideways | true |
| 165 | c6092 | 2026-07-13T12:00:00Z | 1772.29 | ENTRY | ENTRY_READY | 25.00 | 1775.89 | 110.00 | 61.18 | sideways | true |
| 166 | c6181 | 2026-07-17T05:00:00Z | 1823.90 | ENTRY | ENTRY_READY | 25.00 | 1853.92 | 110.00 | 61.18 | sideways | true |
| 167 | c6195 | 2026-07-17T19:00:00Z | 1843.92 | ENTRY | ENTRY_READY | 25.00 | 1853.92 | 110.00 | 61.18 | sideways | true |
| 168 | c6254 | 2026-07-20T06:00:00Z | 1849.62 | ENTRY | ENTRY_READY | 25.00 | 1853.92 | 110.00 | 61.18 | sideways | true |
| 169 | c6337 | 2026-07-23T17:00:00Z | 1878.42 | ENTRY | ENTRY_READY | 25.00 | 1883.89 | 110.00 | 61.18 | sideways | true |
| 170 | c6525 | 2026-07-31T13:00:00Z | 1867.30 | ENTRY | ENTRY_READY | 25.00 | 1875.48 | 110.00 | 61.18 | sideways | true |
| 171 | c6584 | 2026-08-03T00:00:00Z | 1873.83 | ENTRY | ENTRY_READY | 25.00 | 1875.48 | 110.00 | 61.18 | sideways | true |
| 172 | c6766 | 2026-08-10T14:00:00Z | 1893.64 | ENTRY | ENTRY_READY | 25.00 | 1893.89 | 110.00 | 61.18 | sideways | true |
| 173 | c6818 | 2026-08-12T18:00:00Z | 1885.62 | ENTRY | ENTRY_READY | 25.00 | 1886.81 | 110.00 | 61.18 | sideways | true |
| 174 | c7202 | 2026-08-28T18:00:00Z | 2428.86 | ENTRY | ENTRY_READY | 25.00 | 2441.10 | 110.00 | 61.18 | sideways | true |
| 175 | c7255 | 2026-08-30T23:00:00Z | 2416.81 | ENTRY | ENTRY_READY | 25.00 | 2446.66 | 110.00 | 61.18 | sideways | true |
| 176 | c7265 | 2026-08-31T09:00:00Z | 2446.53 | ENTRY | ENTRY_READY | 25.00 | 2446.66 | 110.00 | 61.18 | sideways | true |
| 177 | c7293 | 2026-09-01T13:00:00Z | 2444.00 | ENTRY | ENTRY_READY | 25.00 | 2446.66 | 110.00 | 61.18 | sideways | true |
| 178 | c7493 | 2026-09-09T21:00:00Z | 2461.86 | ENTRY | ENTRY_READY | 25.00 | 2463.33 | 110.00 | 61.18 | sideways | true |
| 179 | c7578 | 2026-09-13T10:00:00Z | 2472.68 | ENTRY | ENTRY_READY | 25.00 | 2472.95 | 110.00 | 61.18 | sideways | true |
| 180 | c7622 | 2026-09-15T06:00:00Z | 2485.92 | ENTRY | ENTRY_READY | 25.00 | 2486.19 | 110.00 | 61.18 | sideways | true |
| 181 | c7631 | 2026-09-15T15:00:00Z | 2424.68 | ENTRY | ENTRY_READY | 25.00 | 2487.00 | 110.00 | 61.18 | sideways | true |
| 182 | c7823 | 2026-09-23T15:00:00Z | 2656.47 | ENTRY | ENTRY_READY | 25.00 | 2663.24 | 110.00 | 61.18 | sideways | true |
| 183 | c7841 | 2026-09-24T09:00:00Z | 2642.41 | ENTRY | ENTRY_READY | 25.00 | 2663.24 | 110.00 | 61.18 | sideways | true |
| 184 | c7929 | 2026-09-28T01:00:00Z | 2657.14 | ENTRY | ENTRY_READY | 25.00 | 2663.24 | 110.00 | 61.18 | sideways | true |
| 185 | c7954 | 2026-09-29T02:00:00Z | 2657.78 | ENTRY | ENTRY_READY | 25.00 | 2663.24 | 110.00 | 61.18 | sideways | true |
| 186 | c7982 | 2026-09-30T06:00:00Z | 2662.08 | ENTRY | ENTRY_READY | 25.00 | 2663.24 | 110.00 | 61.18 | sideways | true |
| 187 | c8145 | 2026-10-07T01:00:00Z | 2657.64 | ENTRY | ENTRY_READY | 25.00 | 2670.65 | 110.00 | 61.18 | sideways | true |
| 188 | c8157 | 2026-10-07T13:00:00Z | 2569.57 | ENTRY | ENTRY_READY | 25.00 | 2670.65 | 110.00 | 61.18 | sideways | true |
| 189 | c8184 | 2026-10-08T16:00:00Z | 2416.43 | ENTRY | ENTRY_READY | 25.00 | 2668.28 | 110.00 | 61.18 | sideways | true |
| 190 | c8187 | 2026-10-08T19:00:00Z | 2464.57 | ENTRY | ENTRY_READY | 25.00 | 2667.31 | 110.00 | 61.18 | sideways | true |
| 191 | c8196 | 2026-10-09T04:00:00Z | 2487.11 | ENTRY | ENTRY_READY | 25.00 | 2586.25 | 110.00 | 61.18 | sideways | true |
| 192 | c8286 | 2026-10-12T22:00:00Z | 2466.62 | ENTRY | ENTRY_READY | 25.00 | 2475.27 | 110.00 | 61.18 | sideways | true |
| 193 | c8325 | 2026-10-14T13:00:00Z | 2452.70 | ENTRY | ENTRY_READY | 25.00 | 2483.57 | 110.00 | 61.18 | sideways | true |
| 194 | c8340 | 2026-10-15T04:00:00Z | 2383.47 | ENTRY | ENTRY_READY | 25.00 | 2481.24 | 110.00 | 61.18 | sideways | true |
| 195 | c8352 | 2026-10-15T16:00:00Z | 2434.63 | ENTRY | ENTRY_READY | 25.00 | 2480.30 | 110.00 | 61.18 | sideways | true |
| 196 | c8358 | 2026-10-15T22:00:00Z | 2455.99 | ENTRY | ENTRY_READY | 25.00 | 2480.30 | 110.00 | 61.18 | sideways | true |
| 197 | c8406 | 2026-10-17T22:00:00Z | 2393.39 | ENTRY | ENTRY_READY | 25.00 | 2405.38 | 110.00 | 61.18 | sideways | true |
| 198 | c8421 | 2026-10-18T13:00:00Z | 2396.18 | ENTRY | ENTRY_READY | 25.00 | 2396.94 | 110.00 | 61.18 | sideways | true |
| 199 | c8447 | 2026-10-19T15:00:00Z | 2394.44 | ENTRY | ENTRY_READY | 25.00 | 2396.94 | 110.00 | 61.18 | sideways | true |
| 200 | c8520 | 2026-10-22T16:00:00Z | 2380.46 | ENTRY | ENTRY_READY | 25.00 | 2395.49 | 110.00 | 61.18 | sideways | true |
| 201 | c8532 | 2026-10-23T04:00:00Z | 2394.14 | ENTRY | ENTRY_READY | 25.00 | 2395.49 | 110.00 | 61.18 | sideways | true |
| 202 | c8568 | 2026-10-24T16:00:00Z | 2318.19 | ENTRY | ENTRY_READY | 25.00 | 2382.22 | 110.00 | 61.18 | sideways | true |
| 203 | c8573 | 2026-10-24T21:00:00Z | 2340.08 | ENTRY | ENTRY_READY | 25.00 | 2378.92 | 110.00 | 61.18 | sideways | true |
| 204 | c8581 | 2026-10-25T05:00:00Z | 2353.48 | ENTRY | ENTRY_READY | 25.00 | 2373.87 | 110.00 | 61.18 | sideways | true |
| 205 | c8692 | 2026-10-29T20:00:00Z | 2258.05 | ENTRY | ENTRY_READY | 25.00 | 2303.84 | 110.00 | 61.18 | sideways | true |

Mọi EXIT:

| # | Vào tại c | Thời điểm vào (UTC) | Giá vào | orderUsd | Thoát tại c | Thời điểm thoát (UTC) | Giá thoát | Lý do thoát §108 | Giữ (nến) | PnL gộp bps | PnL gộp USD | PnL ròng bps | PnL ròng USD |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | c399 | 2025-11-18T07:00:00Z | 3024.33 | 25.00 | c407 | 2025-11-18T15:00:00Z | 3106.83 | TARGET_HIT | 8 | 272.79 | 0.6820 | 252.00 | 0.6300 |
| 2 | c412 | 2025-11-18T20:00:00Z | 3122.92 | 25.00 | c431 | 2025-11-19T15:00:00Z | 2973.32 | STOP_ATR | 19 | -479.04 | -1.1976 | -499.83 | -1.2496 |
| 3 | c432 | 2025-11-19T16:00:00Z | 2950.25 | 25.00 | c437 | 2025-11-19T21:00:00Z | 2991.65 | TARGET_HIT | 5 | 140.33 | 0.3508 | 119.54 | 0.2989 |
| 4 | c438 | 2025-11-19T22:00:00Z | 2984.70 | 25.00 | c439 | 2025-11-19T23:00:00Z | 3025.71 | TARGET_HIT | 1 | 137.40 | 0.3435 | 116.61 | 0.2915 |
| 5 | c440 | 2025-11-20T00:00:00Z | 3019.20 | 25.00 | c456 | 2025-11-20T16:00:00Z | 2862.66 | STOP_ATR | 16 | -518.48 | -1.2962 | -539.27 | -1.3482 |
| 6 | c457 | 2025-11-20T17:00:00Z | 2833.85 | 25.00 | c461 | 2025-11-20T21:00:00Z | 2879.87 | TARGET_HIT | 4 | 162.39 | 0.4060 | 141.61 | 0.3540 |
| 7 | c462 | 2025-11-20T22:00:00Z | 2886.46 | 25.00 | c471 | 2025-11-21T07:00:00Z | 2720.56 | STOP_ATR | 9 | -574.75 | -1.4369 | -595.54 | -1.4888 |
| 8 | c472 | 2025-11-21T08:00:00Z | 2738.25 | 25.00 | c510 | 2025-11-22T22:00:00Z | 2789.42 | TARGET_HIT | 38 | 186.87 | 0.4672 | 166.08 | 0.4152 |
| 9 | c511 | 2025-11-22T23:00:00Z | 2770.18 | 25.00 | c513 | 2025-11-23T01:00:00Z | 2808.79 | TARGET_HIT | 2 | 139.38 | 0.3484 | 118.59 | 0.2965 |
| 10 | c519 | 2025-11-23T07:00:00Z | 2793.95 | 25.00 | c524 | 2025-11-23T12:00:00Z | 2835.13 | TARGET_HIT | 5 | 147.39 | 0.3685 | 126.60 | 0.3165 |
| 11 | c528 | 2025-11-23T16:00:00Z | 2800.39 | 25.00 | c533 | 2025-11-23T21:00:00Z | 2841.61 | TARGET_HIT | 5 | 147.19 | 0.3680 | 126.41 | 0.3160 |
| 12 | c535 | 2025-11-23T23:00:00Z | 2802.19 | 25.00 | c538 | 2025-11-24T02:00:00Z | 2840.60 | TARGET_HIT | 3 | 137.07 | 0.3427 | 116.28 | 0.2907 |
| 13 | c545 | 2025-11-24T09:00:00Z | 2797.61 | 25.00 | c550 | 2025-11-24T14:00:00Z | 2832.31 | TARGET_HIT | 5 | 124.03 | 0.3101 | 103.25 | 0.2581 |
| 14 | c704 | 2025-12-01T00:00:00Z | 2836.78 | 25.00 | c719 | 2025-12-01T15:00:00Z | 2745.78 | STOP_ATR | 15 | -320.79 | -0.8020 | -341.57 | -0.8539 |
| 15 | c720 | 2025-12-01T16:00:00Z | 2731.97 | 25.00 | c725 | 2025-12-01T21:00:00Z | 2791.64 | TARGET_HIT | 5 | 218.41 | 0.5460 | 197.63 | 0.4941 |
| 16 | c726 | 2025-12-01T22:00:00Z | 2797.15 | 25.00 | c741 | 2025-12-02T13:00:00Z | 2844.49 | TARGET_HIT | 15 | 169.24 | 0.4231 | 148.46 | 0.3711 |
| 17 | c742 | 2025-12-02T14:00:00Z | 2895.00 | 25.00 | c743 | 2025-12-02T15:00:00Z | 3006.22 | TARGET_HIT | 1 | 384.18 | 0.9604 | 363.39 | 0.9085 |
| 18 | c818 | 2025-12-05T18:00:00Z | 3007.40 | 25.00 | c838 | 2025-12-06T14:00:00Z | 3055.23 | TARGET_HIT | 20 | 159.04 | 0.3976 | 138.25 | 0.3456 |
| 19 | c862 | 2025-12-07T14:00:00Z | 2942.75 | 25.00 | c863 | 2025-12-07T15:00:00Z | 3026.96 | TARGET_HIT | 1 | 286.16 | 0.7154 | 265.37 | 0.6634 |
| 20 | c864 | 2025-12-07T16:00:00Z | 3040.05 | 25.00 | c865 | 2025-12-07T17:00:00Z | 3113.05 | TARGET_HIT | 1 | 240.13 | 0.6003 | 219.34 | 0.5484 |
| 21 | c870 | 2025-12-07T22:00:00Z | 3033.21 | 25.00 | c873 | 2025-12-08T01:00:00Z | 3098.22 | TARGET_HIT | 3 | 214.33 | 0.5358 | 193.54 | 0.4839 |
| 22 | c983 | 2025-12-12T15:00:00Z | 3071.22 | 25.00 | c1000 | 2025-12-13T08:00:00Z | 3116.27 | TARGET_HIT | 17 | 146.68 | 0.3667 | 125.90 | 0.3147 |
| 23 | c1001 | 2025-12-13T09:00:00Z | 3118.19 | 25.00 | c1049 | 2025-12-15T09:00:00Z | 3153.50 | TARGET_HIT | 48 | 113.24 | 0.2831 | 92.45 | 0.2311 |
| 24 | c1054 | 2025-12-15T14:00:00Z | 3049.01 | 25.00 | c1057 | 2025-12-15T17:00:00Z | 2937.56 | STOP_ATR | 3 | -365.53 | -0.9138 | -386.32 | -0.9658 |
| 25 | c1058 | 2025-12-15T18:00:00Z | 2938.12 | 25.00 | c1102 | 2025-12-17T14:00:00Z | 2995.66 | TARGET_HIT | 44 | 195.84 | 0.4896 | 175.05 | 0.4376 |
| 26 | c1103 | 2025-12-17T15:00:00Z | 2904.87 | 25.00 | c1125 | 2025-12-18T13:00:00Z | 2964.04 | TARGET_HIT | 22 | 203.69 | 0.5092 | 182.91 | 0.4573 |
| 27 | c1126 | 2025-12-18T14:00:00Z | 2950.44 | 25.00 | c1130 | 2025-12-18T18:00:00Z | 2827.75 | STOP_ATR | 4 | -415.84 | -1.0396 | -436.62 | -1.0916 |
| 28 | c1131 | 2025-12-18T19:00:00Z | 2782.20 | 25.00 | c1133 | 2025-12-18T21:00:00Z | 2829.94 | TARGET_HIT | 2 | 171.59 | 0.4290 | 150.80 | 0.3770 |
| 29 | c1134 | 2025-12-18T22:00:00Z | 2829.64 | 25.00 | c1139 | 2025-12-19T03:00:00Z | 2908.82 | TARGET_HIT | 5 | 279.82 | 0.6996 | 259.04 | 0.6476 |
| 30 | c1245 | 2025-12-23T13:00:00Z | 2941.91 | 25.00 | c1310 | 2025-12-26T06:00:00Z | 2976.54 | TARGET_HIT | 65 | 117.71 | 0.2943 | 96.93 | 0.2423 |
| 31 | c1318 | 2025-12-26T14:00:00Z | 2917.48 | 25.00 | c1374 | 2025-12-28T22:00:00Z | 2950.28 | TARGET_HIT | 56 | 112.43 | 0.2811 | 91.64 | 0.2291 |
| 32 | c1622 | 2026-01-08T06:00:00Z | 3105.34 | 25.00 | c1714 | 2026-01-12T02:00:00Z | 3157.70 | TARGET_HIT | 92 | 168.61 | 0.4215 | 147.83 | 0.3696 |
| 33 | c1823 | 2026-01-16T15:00:00Z | 3264.51 | 25.00 | c1843 | 2026-01-17T11:00:00Z | 3302.51 | TARGET_HIT | 20 | 116.40 | 0.2910 | 95.62 | 0.2390 |
| 34 | c1880 | 2026-01-19T00:00:00Z | 3212.46 | 25.00 | c1912 | 2026-01-20T08:00:00Z | 3106.87 | STOP_ATR | 32 | -328.69 | -0.8217 | -349.48 | -0.8737 |
| 35 | c1913 | 2026-01-20T09:00:00Z | 3094.36 | 25.00 | c1921 | 2026-01-20T17:00:00Z | 2999.80 | STOP_ATR | 8 | -305.59 | -0.7640 | -326.38 | -0.8159 |
| 36 | c1922 | 2026-01-20T18:00:00Z | 2992.02 | 25.00 | c1944 | 2026-01-21T16:00:00Z | 2891.87 | STOP_ATR | 22 | -334.72 | -0.8368 | -355.51 | -0.8888 |
| 37 | c1945 | 2026-01-21T17:00:00Z | 2904.01 | 25.00 | c1947 | 2026-01-21T19:00:00Z | 3055.45 | TARGET_HIT | 2 | 521.49 | 1.3037 | 500.70 | 1.2517 |
| 38 | c1948 | 2026-01-21T20:00:00Z | 3032.09 | 25.00 | c1966 | 2026-01-22T14:00:00Z | 2940.88 | STOP_ATR | 18 | -300.82 | -0.7520 | -321.60 | -0.8040 |
| 39 | c1967 | 2026-01-22T15:00:00Z | 2942.24 | 25.00 | c1980 | 2026-01-23T04:00:00Z | 2978.10 | TARGET_HIT | 13 | 121.88 | 0.3047 | 101.09 | 0.2527 |
| 40 | c1981 | 2026-01-23T05:00:00Z | 2968.64 | 25.00 | c2042 | 2026-01-25T18:00:00Z | 2848.12 | STOP_ATR | 61 | -405.98 | -1.0149 | -426.76 | -1.0669 |
| 41 | c2043 | 2026-01-25T19:00:00Z | 2813.00 | 25.00 | c2049 | 2026-01-26T01:00:00Z | 2882.65 | TARGET_HIT | 6 | 247.60 | 0.6190 | 226.81 | 0.5670 |
| 42 | c2050 | 2026-01-26T02:00:00Z | 2865.97 | 25.00 | c2055 | 2026-01-26T07:00:00Z | 2904.26 | TARGET_HIT | 5 | 133.60 | 0.3340 | 112.82 | 0.2820 |
| 43 | c2056 | 2026-01-26T08:00:00Z | 2912.29 | 25.00 | c2074 | 2026-01-27T02:00:00Z | 2945.21 | TARGET_HIT | 18 | 113.04 | 0.2826 | 92.25 | 0.2306 |
| 44 | c2081 | 2026-01-27T09:00:00Z | 2908.01 | 25.00 | c2088 | 2026-01-27T16:00:00Z | 2990.78 | TARGET_HIT | 7 | 284.63 | 0.7116 | 263.84 | 0.6596 |
| 45 | c2134 | 2026-01-29T14:00:00Z | 2876.45 | 25.00 | c2138 | 2026-01-29T18:00:00Z | 2764.14 | STOP_ATR | 4 | -390.45 | -0.9761 | -411.23 | -1.0281 |
| 46 | c2139 | 2026-01-29T19:00:00Z | 2797.50 | 25.00 | c2164 | 2026-01-30T20:00:00Z | 2680.61 | STOP_ATR | 25 | -417.84 | -1.0446 | -438.62 | -1.0966 |
| 47 | c2165 | 2026-01-30T21:00:00Z | 2704.72 | 25.00 | c2182 | 2026-01-31T14:00:00Z | 2538.91 | STOP_ATR | 17 | -613.04 | -1.5326 | -633.83 | -1.5846 |
| 48 | c2183 | 2026-01-31T15:00:00Z | 2534.34 | 25.00 | c2185 | 2026-01-31T17:00:00Z | 2403.05 | STOP_ATR | 2 | -518.04 | -1.2951 | -538.83 | -1.3471 |
| 49 | c2197 | 2026-02-01T05:00:00Z | 2430.91 | 25.00 | c2208 | 2026-02-01T16:00:00Z | 2304.40 | STOP_ATR | 11 | -520.42 | -1.3011 | -541.21 | -1.3530 |
| 50 | c2209 | 2026-02-01T17:00:00Z | 2314.63 | 25.00 | c2210 | 2026-02-01T18:00:00Z | 2351.20 | TARGET_HIT | 1 | 158.00 | 0.3950 | 137.21 | 0.3430 |
| 51 | c2211 | 2026-02-01T19:00:00Z | 2320.62 | 25.00 | c2231 | 2026-02-02T15:00:00Z | 2372.66 | TARGET_HIT | 20 | 224.25 | 0.5606 | 203.46 | 0.5087 |
| 52 | c2232 | 2026-02-02T16:00:00Z | 2358.99 | 25.00 | c2254 | 2026-02-03T14:00:00Z | 2257.17 | STOP_ATR | 22 | -431.63 | -1.0791 | -452.41 | -1.1310 |
| 53 | c2255 | 2026-02-03T15:00:00Z | 2303.32 | 25.00 | c2258 | 2026-02-03T18:00:00Z | 2120.66 | STOP_ATR | 3 | -793.03 | -1.9826 | -813.82 | -2.0345 |
| 54 | c2259 | 2026-02-03T19:00:00Z | 2205.75 | 25.00 | c2260 | 2026-02-03T20:00:00Z | 2299.56 | TARGET_HIT | 1 | 425.30 | 1.0632 | 404.51 | 1.0113 |
| 55 | c2261 | 2026-02-03T21:00:00Z | 2283.99 | 25.00 | c2278 | 2026-02-04T14:00:00Z | 2172.06 | STOP_ATR | 17 | -490.06 | -1.2252 | -510.85 | -1.2771 |
| 56 | c2279 | 2026-02-04T15:00:00Z | 2151.96 | 25.00 | c2283 | 2026-02-04T19:00:00Z | 2188.46 | TARGET_HIT | 4 | 169.61 | 0.4240 | 148.83 | 0.3721 |
| 57 | c2284 | 2026-02-04T20:00:00Z | 2172.25 | 25.00 | c2303 | 2026-02-05T15:00:00Z | 1961.00 | STOP_ATR | 19 | -972.49 | -2.4312 | -993.28 | -2.4832 |
| 58 | c2304 | 2026-02-05T16:00:00Z | 1998.70 | 25.00 | c2311 | 2026-02-05T23:00:00Z | 1826.71 | STOP_ATR | 7 | -860.51 | -2.1513 | -881.30 | -2.2032 |
| 59 | c2312 | 2026-02-06T00:00:00Z | 1870.90 | 25.00 | c2313 | 2026-02-06T01:00:00Z | 1932.10 | TARGET_HIT | 1 | 327.12 | 0.8178 | 306.33 | 0.7658 |
| 60 | c2314 | 2026-02-06T02:00:00Z | 1907.60 | 25.00 | c2326 | 2026-02-06T14:00:00Z | 1979.00 | TARGET_HIT | 12 | 374.29 | 0.9357 | 353.51 | 0.8838 |
| 61 | c2327 | 2026-02-06T15:00:00Z | 1980.66 | 25.00 | c2328 | 2026-02-06T16:00:00Z | 2036.31 | TARGET_HIT | 1 | 280.97 | 0.7024 | 260.18 | 0.6505 |
| 62 | c2329 | 2026-02-06T17:00:00Z | 2067.41 | 25.00 | c2368 | 2026-02-08T08:00:00Z | 2115.80 | TARGET_HIT | 39 | 234.06 | 0.5852 | 213.27 | 0.5332 |
| 63 | c2369 | 2026-02-08T09:00:00Z | 2100.40 | 25.00 | c2371 | 2026-02-08T11:00:00Z | 2132.15 | TARGET_HIT | 2 | 151.16 | 0.3779 | 130.37 | 0.3259 |
| 64 | c2372 | 2026-02-08T12:00:00Z | 2131.43 | 25.00 | c2392 | 2026-02-09T08:00:00Z | 2050.04 | STOP_ATR | 20 | -381.86 | -0.9546 | -402.64 | -1.0066 |
| 65 | c2394 | 2026-02-09T10:00:00Z | 2022.76 | 25.00 | c2399 | 2026-02-09T15:00:00Z | 2061.70 | TARGET_HIT | 5 | 192.51 | 0.4813 | 171.72 | 0.4293 |
| 66 | c2414 | 2026-02-10T06:00:00Z | 2009.40 | 25.00 | c2425 | 2026-02-10T17:00:00Z | 2040.51 | TARGET_HIT | 11 | 154.82 | 0.3871 | 134.04 | 0.3351 |
| 67 | c2426 | 2026-02-10T18:00:00Z | 2009.36 | 25.00 | c2441 | 2026-02-11T09:00:00Z | 1946.96 | STOP_ATR | 15 | -310.55 | -0.7764 | -331.33 | -0.8283 |
| 68 | c2442 | 2026-02-11T10:00:00Z | 1939.53 | 25.00 | c2453 | 2026-02-11T21:00:00Z | 1970.34 | TARGET_HIT | 11 | 158.85 | 0.3971 | 138.07 | 0.3452 |
| 69 | c2454 | 2026-02-11T22:00:00Z | 1951.29 | 25.00 | c2462 | 2026-02-12T06:00:00Z | 1975.19 | TARGET_HIT | 8 | 122.48 | 0.3062 | 101.70 | 0.2542 |
| 70 | c2463 | 2026-02-12T07:00:00Z | 1967.89 | 25.00 | c2466 | 2026-02-12T10:00:00Z | 1994.00 | TARGET_HIT | 3 | 132.68 | 0.3317 | 111.89 | 0.2797 |
| 71 | c2467 | 2026-02-12T11:00:00Z | 1989.02 | 25.00 | c2472 | 2026-02-12T16:00:00Z | 1908.92 | STOP_ATR | 5 | -402.71 | -1.0068 | -423.50 | -1.0587 |
| 72 | c2473 | 2026-02-12T17:00:00Z | 1910.51 | 25.00 | c2478 | 2026-02-12T22:00:00Z | 1943.00 | TARGET_HIT | 5 | 170.06 | 0.4251 | 149.27 | 0.3732 |
| 73 | c2479 | 2026-02-12T23:00:00Z | 1947.94 | 25.00 | c2493 | 2026-02-13T13:00:00Z | 1970.57 | TARGET_HIT | 14 | 116.17 | 0.2904 | 95.39 | 0.2385 |
| 74 | c2546 | 2026-02-15T18:00:00Z | 1959.77 | 25.00 | c2561 | 2026-02-16T09:00:00Z | 1987.74 | TARGET_HIT | 15 | 142.72 | 0.3568 | 121.93 | 0.3048 |
| 75 | c2567 | 2026-02-16T15:00:00Z | 1956.61 | 25.00 | c2569 | 2026-02-16T17:00:00Z | 1978.91 | TARGET_HIT | 2 | 113.97 | 0.2849 | 93.19 | 0.2330 |
| 76 | c2586 | 2026-02-17T10:00:00Z | 1967.02 | 25.00 | c2589 | 2026-02-17T13:00:00Z | 1990.55 | TARGET_HIT | 3 | 119.62 | 0.2991 | 98.84 | 0.2471 |
| 77 | c2590 | 2026-02-17T14:00:00Z | 1948.61 | 25.00 | c2592 | 2026-02-17T16:00:00Z | 1980.51 | TARGET_HIT | 2 | 163.71 | 0.4093 | 142.92 | 0.3573 |
| 78 | c2593 | 2026-02-17T17:00:00Z | 1966.41 | 25.00 | c2594 | 2026-02-17T18:00:00Z | 1998.67 | TARGET_HIT | 1 | 164.06 | 0.4101 | 143.27 | 0.3582 |
| 79 | c2618 | 2026-02-18T18:00:00Z | 1952.78 | 25.00 | c2630 | 2026-02-19T06:00:00Z | 1983.10 | TARGET_HIT | 12 | 155.27 | 0.3882 | 134.48 | 0.3362 |
| 80 | c2633 | 2026-02-19T09:00:00Z | 1963.90 | 25.00 | c2686 | 2026-02-21T14:00:00Z | 1987.40 | TARGET_HIT | 53 | 119.66 | 0.2991 | 98.87 | 0.2472 |
| 81 | c2713 | 2026-02-22T17:00:00Z | 1940.44 | 25.00 | c2721 | 2026-02-23T01:00:00Z | 1856.54 | STOP_ATR | 8 | -432.38 | -1.0809 | -453.16 | -1.1329 |
| 82 | c2722 | 2026-02-23T02:00:00Z | 1863.30 | 25.00 | c2727 | 2026-02-23T07:00:00Z | 1885.26 | TARGET_HIT | 5 | 117.86 | 0.2946 | 97.07 | 0.2427 |
| 83 | c2728 | 2026-02-23T08:00:00Z | 1880.56 | 25.00 | c2729 | 2026-02-23T09:00:00Z | 1918.01 | TARGET_HIT | 1 | 199.14 | 0.4979 | 178.36 | 0.4459 |
| 84 | c2730 | 2026-02-23T10:00:00Z | 1913.75 | 25.00 | c2745 | 2026-02-24T01:00:00Z | 1840.65 | STOP_ATR | 15 | -381.97 | -0.9549 | -402.76 | -1.0069 |
| 85 | c2746 | 2026-02-24T02:00:00Z | 1843.56 | 25.00 | c2769 | 2026-02-25T01:00:00Z | 1918.35 | TARGET_HIT | 23 | 405.68 | 1.0142 | 384.90 | 0.9622 |
| 86 | c2770 | 2026-02-25T02:00:00Z | 1920.86 | 25.00 | c2780 | 2026-02-25T12:00:00Z | 1953.55 | TARGET_HIT | 10 | 170.18 | 0.4255 | 149.40 | 0.3735 |
| 87 | c2846 | 2026-02-28T06:00:00Z | 1842.86 | 25.00 | c2847 | 2026-02-28T07:00:00Z | 1866.72 | TARGET_HIT | 1 | 129.47 | 0.3237 | 108.69 | 0.2717 |
| 88 | c2848 | 2026-02-28T08:00:00Z | 1852.64 | 25.00 | c2853 | 2026-02-28T13:00:00Z | 1905.69 | TARGET_HIT | 5 | 286.35 | 0.7159 | 265.56 | 0.6639 |
| 89 | c2854 | 2026-02-28T14:00:00Z | 1887.81 | 25.00 | c2858 | 2026-02-28T18:00:00Z | 1936.02 | TARGET_HIT | 4 | 255.38 | 0.6384 | 234.59 | 0.5865 |
| 90 | c2884 | 2026-03-01T20:00:00Z | 1913.92 | 25.00 | c2887 | 2026-03-01T23:00:00Z | 1939.68 | TARGET_HIT | 3 | 134.59 | 0.3365 | 113.81 | 0.2845 |
| 91 | c2900 | 2026-03-02T12:00:00Z | 1938.50 | 25.00 | c2902 | 2026-03-02T14:00:00Z | 1979.75 | TARGET_HIT | 2 | 212.79 | 0.5320 | 192.01 | 0.4800 |
| 92 | c2998 | 2026-03-06T14:00:00Z | 1981.66 | 25.00 | c3061 | 2026-03-09T05:00:00Z | 2011.04 | TARGET_HIT | 63 | 148.26 | 0.3706 | 127.47 | 0.3187 |
| 93 | c3062 | 2026-03-09T06:00:00Z | 1985.15 | 25.00 | c3069 | 2026-03-09T13:00:00Z | 2017.86 | TARGET_HIT | 7 | 164.77 | 0.4119 | 143.99 | 0.3600 |
| 94 | c3074 | 2026-03-09T18:00:00Z | 2011.84 | 25.00 | c3082 | 2026-03-10T02:00:00Z | 2042.31 | TARGET_HIT | 8 | 151.45 | 0.3786 | 130.67 | 0.3267 |
| 95 | c3109 | 2026-03-11T05:00:00Z | 2014.64 | 25.00 | c3117 | 2026-03-11T13:00:00Z | 2050.99 | TARGET_HIT | 8 | 180.43 | 0.4511 | 159.64 | 0.3991 |
| 96 | c3284 | 2026-03-18T12:00:00Z | 2237.51 | 25.00 | c3303 | 2026-03-19T07:00:00Z | 2166.68 | STOP_ATR | 19 | -316.56 | -0.7914 | -337.34 | -0.8434 |
| 97 | c3304 | 2026-03-19T08:00:00Z | 2160.63 | 25.00 | c3305 | 2026-03-19T09:00:00Z | 2189.54 | TARGET_HIT | 1 | 133.80 | 0.3345 | 113.02 | 0.2825 |
| 98 | c3306 | 2026-03-19T10:00:00Z | 2172.73 | 25.00 | c3367 | 2026-03-21T23:00:00Z | 2084.70 | STOP_ATR | 61 | -405.16 | -1.0129 | -425.95 | -1.0649 |
| 99 | c3368 | 2026-03-22T00:00:00Z | 2087.55 | 25.00 | c3371 | 2026-03-22T03:00:00Z | 2113.84 | TARGET_HIT | 3 | 125.94 | 0.3148 | 105.15 | 0.2629 |
| 100 | c3372 | 2026-03-22T04:00:00Z | 2119.24 | 25.00 | c3389 | 2026-03-22T21:00:00Z | 2045.97 | STOP_ATR | 17 | -345.74 | -0.8643 | -366.52 | -0.9163 |
| 101 | c3390 | 2026-03-22T22:00:00Z | 2062.74 | 25.00 | c3403 | 2026-03-23T11:00:00Z | 2134.92 | TARGET_HIT | 13 | 349.92 | 0.8748 | 329.14 | 0.8228 |
| 102 | c3433 | 2026-03-24T17:00:00Z | 2109.58 | 25.00 | c3436 | 2026-03-24T20:00:00Z | 2148.82 | TARGET_HIT | 3 | 186.01 | 0.4650 | 165.22 | 0.4131 |
| 103 | c3469 | 2026-03-26T05:00:00Z | 2120.10 | 25.00 | c3481 | 2026-03-26T17:00:00Z | 2049.45 | STOP_ATR | 12 | -333.24 | -0.8331 | -354.03 | -0.8851 |
| 104 | c3482 | 2026-03-26T18:00:00Z | 2047.07 | 25.00 | c3489 | 2026-03-27T01:00:00Z | 2074.26 | TARGET_HIT | 7 | 132.82 | 0.3321 | 112.04 | 0.2801 |
| 105 | c3490 | 2026-03-27T02:00:00Z | 2068.02 | 25.00 | c3498 | 2026-03-27T10:00:00Z | 1991.27 | STOP_ATR | 8 | -371.13 | -0.9278 | -391.91 | -0.9798 |
| 106 | c3499 | 2026-03-27T11:00:00Z | 1991.53 | 25.00 | c3525 | 2026-03-28T13:00:00Z | 2026.59 | TARGET_HIT | 26 | 176.05 | 0.4401 | 155.26 | 0.3881 |
| 107 | c3526 | 2026-03-28T14:00:00Z | 2020.91 | 25.00 | c3564 | 2026-03-30T04:00:00Z | 2048.55 | TARGET_HIT | 38 | 136.77 | 0.3419 | 115.98 | 0.2900 |
| 108 | c3565 | 2026-03-30T05:00:00Z | 2047.91 | 25.00 | c3571 | 2026-03-30T11:00:00Z | 2071.55 | TARGET_HIT | 6 | 115.43 | 0.2886 | 94.65 | 0.2366 |
| 109 | c3577 | 2026-03-30T17:00:00Z | 2041.86 | 25.00 | c3585 | 2026-03-31T01:00:00Z | 2073.22 | TARGET_HIT | 8 | 153.59 | 0.3840 | 132.80 | 0.3320 |
| 110 | c3592 | 2026-03-31T08:00:00Z | 2039.87 | 25.00 | c3597 | 2026-03-31T13:00:00Z | 2075.07 | TARGET_HIT | 5 | 172.56 | 0.4314 | 151.77 | 0.3794 |
| 111 | c3598 | 2026-03-31T14:00:00Z | 2045.90 | 25.00 | c3600 | 2026-03-31T16:00:00Z | 2091.86 | TARGET_HIT | 2 | 224.64 | 0.5616 | 203.86 | 0.5096 |
| 112 | c3643 | 2026-04-02T11:00:00Z | 2033.20 | 25.00 | c3646 | 2026-04-02T14:00:00Z | 2063.77 | TARGET_HIT | 3 | 150.35 | 0.3759 | 129.57 | 0.3239 |
| 113 | c3716 | 2026-04-05T12:00:00Z | 2028.60 | 25.00 | c3719 | 2026-04-05T15:00:00Z | 2053.84 | TARGET_HIT | 3 | 124.42 | 0.3111 | 103.63 | 0.2591 |
| 114 | c3882 | 2026-04-12T10:00:00Z | 2201.73 | 25.00 | c3910 | 2026-04-13T14:00:00Z | 2234.09 | TARGET_HIT | 28 | 146.98 | 0.3674 | 126.19 | 0.3155 |
| 115 | c4047 | 2026-04-19T07:00:00Z | 2316.10 | 25.00 | c4114 | 2026-04-22T02:00:00Z | 2370.48 | TARGET_HIT | 67 | 234.79 | 0.5870 | 214.00 | 0.5350 |
| 116 | c4247 | 2026-04-27T15:00:00Z | 2275.08 | 25.00 | c4255 | 2026-04-27T23:00:00Z | 2303.74 | TARGET_HIT | 8 | 125.97 | 0.3149 | 105.19 | 0.2630 |
| 117 | c4258 | 2026-04-28T02:00:00Z | 2288.88 | 25.00 | c4284 | 2026-04-29T04:00:00Z | 2327.26 | TARGET_HIT | 26 | 167.68 | 0.4192 | 146.89 | 0.3672 |
| 118 | c4295 | 2026-04-29T15:00:00Z | 2272.88 | 25.00 | c4340 | 2026-05-01T12:00:00Z | 2301.03 | TARGET_HIT | 45 | 123.85 | 0.3096 | 103.06 | 0.2577 |
| 119 | c4348 | 2026-05-01T20:00:00Z | 2284.78 | 25.00 | c4371 | 2026-05-02T19:00:00Z | 2311.50 | TARGET_HIT | 23 | 116.95 | 0.2924 | 96.16 | 0.2404 |
| 120 | c4472 | 2026-05-07T00:00:00Z | 2329.91 | 25.00 | c4561 | 2026-05-10T17:00:00Z | 2364.09 | TARGET_HIT | 89 | 146.70 | 0.3668 | 125.91 | 0.3148 |
| 121 | c4564 | 2026-05-10T20:00:00Z | 2328.72 | 25.00 | c4566 | 2026-05-10T22:00:00Z | 2374.17 | TARGET_HIT | 2 | 195.17 | 0.4879 | 174.38 | 0.4360 |
| 122 | c4571 | 2026-05-11T03:00:00Z | 2330.53 | 25.00 | c4631 | 2026-05-13T15:00:00Z | 2236.68 | STOP_ATR | 60 | -402.70 | -1.0067 | -423.49 | -1.0587 |
| 123 | c4632 | 2026-05-13T16:00:00Z | 2250.91 | 25.00 | c4654 | 2026-05-14T14:00:00Z | 2286.80 | TARGET_HIT | 22 | 159.45 | 0.3986 | 138.66 | 0.3466 |
| 124 | c4655 | 2026-05-14T15:00:00Z | 2298.39 | 25.00 | c4677 | 2026-05-15T13:00:00Z | 2213.87 | STOP_ATR | 22 | -367.74 | -0.9193 | -388.52 | -0.9713 |
| 125 | c4678 | 2026-05-15T14:00:00Z | 2213.31 | 25.00 | c4735 | 2026-05-17T23:00:00Z | 2130.75 | STOP_ATR | 57 | -373.02 | -0.9325 | -393.80 | -0.9845 |
| 126 | c4736 | 2026-05-18T00:00:00Z | 2115.59 | 25.00 | c4748 | 2026-05-18T12:00:00Z | 2151.15 | TARGET_HIT | 12 | 168.09 | 0.4202 | 147.30 | 0.3682 |
| 127 | c4749 | 2026-05-18T13:00:00Z | 2130.98 | 25.00 | c4845 | 2026-05-22T13:00:00Z | 2130.12 | TIME_STOP | 96 | -4.04 | -0.0101 | -24.82 | -0.0621 |
| 128 | c4850 | 2026-05-22T18:00:00Z | 2100.14 | 25.00 | c4863 | 2026-05-23T07:00:00Z | 2028.79 | STOP_ATR | 13 | -339.74 | -0.8493 | -360.53 | -0.9013 |
| 129 | c4864 | 2026-05-23T08:00:00Z | 2030.56 | 25.00 | c4870 | 2026-05-23T14:00:00Z | 2061.30 | TARGET_HIT | 6 | 151.39 | 0.3785 | 130.60 | 0.3265 |
| 130 | c4871 | 2026-05-23T15:00:00Z | 2060.23 | 25.00 | c4876 | 2026-05-23T20:00:00Z | 2146.20 | TARGET_HIT | 5 | 417.28 | 1.0432 | 396.50 | 0.9912 |
| 131 | c4894 | 2026-05-24T14:00:00Z | 2098.34 | 25.00 | c4918 | 2026-05-25T14:00:00Z | 2128.53 | TARGET_HIT | 24 | 143.88 | 0.3597 | 123.09 | 0.3077 |
| 132 | c4928 | 2026-05-26T00:00:00Z | 2097.67 | 25.00 | c4938 | 2026-05-26T10:00:00Z | 2127.59 | TARGET_HIT | 10 | 142.63 | 0.3566 | 121.85 | 0.3046 |
| 133 | c4943 | 2026-05-26T15:00:00Z | 2087.61 | 25.00 | c4973 | 2026-05-27T21:00:00Z | 2021.43 | STOP_ATR | 30 | -317.01 | -0.7925 | -337.80 | -0.8445 |
| 134 | c4974 | 2026-05-27T22:00:00Z | 2025.78 | 25.00 | c5070 | 2026-05-31T22:00:00Z | 2012.58 | TIME_STOP | 96 | -65.16 | -0.1629 | -85.95 | -0.2149 |
| 135 | c5078 | 2026-06-01T06:00:00Z | 1987.97 | 25.00 | c5111 | 2026-06-02T15:00:00Z | 1915.11 | STOP_ATR | 33 | -366.50 | -0.9163 | -387.29 | -0.9682 |
| 136 | c5112 | 2026-06-02T16:00:00Z | 1920.73 | 25.00 | c5122 | 2026-06-03T02:00:00Z | 1854.24 | STOP_ATR | 10 | -346.17 | -0.8654 | -366.96 | -0.9174 |
| 137 | c5123 | 2026-06-03T03:00:00Z | 1828.18 | 25.00 | c5124 | 2026-06-03T04:00:00Z | 1850.70 | TARGET_HIT | 1 | 123.18 | 0.3080 | 102.40 | 0.2560 |
| 138 | c5125 | 2026-06-03T05:00:00Z | 1873.47 | 25.00 | c5139 | 2026-06-03T19:00:00Z | 1803.53 | STOP_ATR | 14 | -373.32 | -0.9333 | -394.10 | -0.9853 |
| 139 | c5140 | 2026-06-03T20:00:00Z | 1781.37 | 25.00 | c5141 | 2026-06-03T21:00:00Z | 1850.28 | TARGET_HIT | 1 | 386.84 | 0.9671 | 366.05 | 0.9151 |
| 140 | c5142 | 2026-06-03T22:00:00Z | 1829.00 | 25.00 | c5154 | 2026-06-04T10:00:00Z | 1737.12 | STOP_ATR | 12 | -502.35 | -1.2559 | -523.14 | -1.3078 |
| 141 | c5155 | 2026-06-04T11:00:00Z | 1751.77 | 25.00 | c5156 | 2026-06-04T12:00:00Z | 1778.03 | TARGET_HIT | 1 | 149.91 | 0.3748 | 129.12 | 0.3228 |
| 142 | c5157 | 2026-06-04T13:00:00Z | 1785.72 | 25.00 | c5173 | 2026-06-05T05:00:00Z | 1684.36 | STOP_ATR | 16 | -567.61 | -1.4190 | -588.40 | -1.4710 |
| 143 | c5174 | 2026-06-05T06:00:00Z | 1656.50 | 25.00 | c5177 | 2026-06-05T09:00:00Z | 1682.72 | TARGET_HIT | 3 | 158.29 | 0.3957 | 137.50 | 0.3437 |
| 144 | c5178 | 2026-06-05T10:00:00Z | 1676.66 | 25.00 | c5183 | 2026-06-05T15:00:00Z | 1582.99 | STOP_ATR | 5 | -558.67 | -1.3967 | -579.46 | -1.4486 |
| 145 | c5184 | 2026-06-05T16:00:00Z | 1608.40 | 25.00 | c5196 | 2026-06-06T04:00:00Z | 1522.34 | STOP_ATR | 12 | -535.07 | -1.3377 | -555.85 | -1.3896 |
| 146 | c5197 | 2026-06-06T05:00:00Z | 1566.57 | 25.00 | c5219 | 2026-06-07T03:00:00Z | 1594.88 | TARGET_HIT | 22 | 180.71 | 0.4518 | 159.93 | 0.3998 |
| 147 | c5220 | 2026-06-07T04:00:00Z | 1596.81 | 25.00 | c5223 | 2026-06-07T07:00:00Z | 1615.38 | TARGET_HIT | 3 | 116.29 | 0.2907 | 95.51 | 0.2388 |
| 148 | c5224 | 2026-06-07T08:00:00Z | 1641.62 | 25.00 | c5238 | 2026-06-07T22:00:00Z | 1672.59 | TARGET_HIT | 14 | 188.66 | 0.4716 | 167.87 | 0.4197 |
| 149 | c5278 | 2026-06-09T14:00:00Z | 1645.99 | 25.00 | c5323 | 2026-06-11T11:00:00Z | 1666.79 | TARGET_HIT | 45 | 126.37 | 0.3159 | 105.58 | 0.2640 |
| 150 | c5324 | 2026-06-11T12:00:00Z | 1651.55 | 25.00 | c5329 | 2026-06-11T17:00:00Z | 1688.80 | TARGET_HIT | 5 | 225.55 | 0.5639 | 204.76 | 0.5119 |
| 151 | c5475 | 2026-06-17T19:00:00Z | 1734.78 | 25.00 | c5481 | 2026-06-18T01:00:00Z | 1755.05 | TARGET_HIT | 6 | 116.84 | 0.2921 | 96.06 | 0.2401 |
| 152 | c5483 | 2026-06-18T03:00:00Z | 1744.24 | 25.00 | c5495 | 2026-06-18T15:00:00Z | 1682.34 | STOP_ATR | 12 | -354.88 | -0.8872 | -375.67 | -0.9392 |
| 153 | c5496 | 2026-06-18T16:00:00Z | 1686.99 | 25.00 | c5500 | 2026-06-18T20:00:00Z | 1710.58 | TARGET_HIT | 4 | 139.83 | 0.3496 | 119.05 | 0.2976 |
| 154 | c5501 | 2026-06-18T21:00:00Z | 1708.38 | 25.00 | c5534 | 2026-06-20T06:00:00Z | 1727.77 | TARGET_HIT | 33 | 113.50 | 0.2837 | 92.71 | 0.2318 |
| 155 | c5541 | 2026-06-20T13:00:00Z | 1717.46 | 25.00 | c5543 | 2026-06-20T15:00:00Z | 1740.71 | TARGET_HIT | 2 | 135.37 | 0.3384 | 114.59 | 0.2865 |
| 156 | c5573 | 2026-06-21T21:00:00Z | 1718.51 | 25.00 | c5577 | 2026-06-22T01:00:00Z | 1743.81 | TARGET_HIT | 4 | 147.22 | 0.3681 | 126.43 | 0.3161 |
| 157 | c5606 | 2026-06-23T06:00:00Z | 1692.28 | 25.00 | c5639 | 2026-06-24T15:00:00Z | 1618.33 | STOP_ATR | 33 | -436.98 | -1.0925 | -457.77 | -1.1444 |
| 158 | c5640 | 2026-06-24T16:00:00Z | 1589.83 | 25.00 | c5644 | 2026-06-24T20:00:00Z | 1613.71 | TARGET_HIT | 4 | 150.20 | 0.3755 | 129.42 | 0.3235 |
| 159 | c5645 | 2026-06-24T21:00:00Z | 1621.18 | 25.00 | c5653 | 2026-06-25T05:00:00Z | 1645.81 | TARGET_HIT | 8 | 151.93 | 0.3798 | 131.14 | 0.3278 |
| 160 | c5654 | 2026-06-25T06:00:00Z | 1653.85 | 25.00 | c5661 | 2026-06-25T13:00:00Z | 1538.06 | STOP_ATR | 7 | -700.12 | -1.7503 | -720.91 | -1.8023 |
| 161 | c5662 | 2026-06-25T14:00:00Z | 1568.34 | 25.00 | c5709 | 2026-06-27T13:00:00Z | 1592.17 | TARGET_HIT | 47 | 151.94 | 0.3799 | 131.16 | 0.3279 |
| 162 | c5739 | 2026-06-28T19:00:00Z | 1564.69 | 25.00 | c5747 | 2026-06-29T03:00:00Z | 1584.81 | TARGET_HIT | 8 | 128.59 | 0.3215 | 107.80 | 0.2695 |
| 163 | c5780 | 2026-06-30T12:00:00Z | 1552.91 | 25.00 | c5784 | 2026-06-30T16:00:00Z | 1572.56 | TARGET_HIT | 4 | 126.54 | 0.3163 | 105.75 | 0.2644 |
| 164 | c5963 | 2026-07-08T03:00:00Z | 1751.78 | 25.00 | c6010 | 2026-07-10T02:00:00Z | 1772.81 | TARGET_HIT | 47 | 120.05 | 0.3001 | 99.26 | 0.2482 |
| 165 | c6092 | 2026-07-13T12:00:00Z | 1772.29 | 25.00 | c6114 | 2026-07-14T10:00:00Z | 1800.15 | TARGET_HIT | 22 | 157.20 | 0.3930 | 136.41 | 0.3410 |
| 166 | c6181 | 2026-07-17T05:00:00Z | 1823.90 | 25.00 | c6194 | 2026-07-17T18:00:00Z | 1847.01 | TARGET_HIT | 13 | 126.71 | 0.3168 | 105.92 | 0.2648 |
| 167 | c6195 | 2026-07-17T19:00:00Z | 1843.92 | 25.00 | c6226 | 2026-07-19T02:00:00Z | 1871.42 | TARGET_HIT | 31 | 149.14 | 0.3728 | 128.35 | 0.3209 |
| 168 | c6254 | 2026-07-20T06:00:00Z | 1849.62 | 25.00 | c6259 | 2026-07-20T11:00:00Z | 1893.22 | TARGET_HIT | 5 | 235.72 | 0.5893 | 214.94 | 0.5373 |
| 169 | c6337 | 2026-07-23T17:00:00Z | 1878.42 | 25.00 | c6407 | 2026-07-26T15:00:00Z | 1914.49 | TARGET_HIT | 70 | 192.02 | 0.4801 | 171.24 | 0.4281 |
| 170 | c6525 | 2026-07-31T13:00:00Z | 1867.30 | 25.00 | c6581 | 2026-08-02T21:00:00Z | 1890.52 | TARGET_HIT | 56 | 124.35 | 0.3109 | 103.56 | 0.2589 |
| 171 | c6584 | 2026-08-03T00:00:00Z | 1873.83 | 25.00 | c6648 | 2026-08-05T16:00:00Z | 1895.81 | TARGET_HIT | 64 | 117.30 | 0.2932 | 96.51 | 0.2413 |
| 172 | c6766 | 2026-08-10T14:00:00Z | 1893.64 | 25.00 | c6811 | 2026-08-12T11:00:00Z | 1915.72 | TARGET_HIT | 45 | 116.60 | 0.2915 | 95.81 | 0.2395 |
| 173 | c6818 | 2026-08-12T18:00:00Z | 1885.62 | 25.00 | c6914 | 2026-08-16T18:00:00Z | 1885.59 | TIME_STOP | 96 | -0.16 | -0.0004 | -20.95 | -0.0524 |
| 174 | c7202 | 2026-08-28T18:00:00Z | 2428.86 | 25.00 | c7231 | 2026-08-29T23:00:00Z | 2457.51 | TARGET_HIT | 29 | 117.96 | 0.2949 | 97.17 | 0.2429 |
| 175 | c7255 | 2026-08-30T23:00:00Z | 2416.81 | 25.00 | c7264 | 2026-08-31T08:00:00Z | 2446.27 | TARGET_HIT | 9 | 121.90 | 0.3047 | 101.11 | 0.2528 |
| 176 | c7265 | 2026-08-31T09:00:00Z | 2446.53 | 25.00 | c7273 | 2026-08-31T17:00:00Z | 2475.31 | TARGET_HIT | 8 | 117.64 | 0.2941 | 96.85 | 0.2421 |
| 177 | c7293 | 2026-09-01T13:00:00Z | 2444.00 | 25.00 | c7342 | 2026-09-03T14:00:00Z | 2489.31 | TARGET_HIT | 49 | 185.39 | 0.4635 | 164.61 | 0.4115 |
| 178 | c7493 | 2026-09-09T21:00:00Z | 2461.86 | 25.00 | c7532 | 2026-09-11T12:00:00Z | 2511.29 | TARGET_HIT | 39 | 200.78 | 0.5020 | 180.00 | 0.4500 |
| 179 | c7578 | 2026-09-13T10:00:00Z | 2472.68 | 25.00 | c7584 | 2026-09-13T16:00:00Z | 2504.87 | TARGET_HIT | 6 | 130.18 | 0.3255 | 109.40 | 0.2735 |
| 180 | c7622 | 2026-09-15T06:00:00Z | 2485.92 | 25.00 | c7630 | 2026-09-15T14:00:00Z | 2408.13 | STOP_ATR | 8 | -312.92 | -0.7823 | -333.71 | -0.8343 |
| 181 | c7631 | 2026-09-15T15:00:00Z | 2424.68 | 25.00 | c7676 | 2026-09-17T12:00:00Z | 2459.98 | TARGET_HIT | 45 | 145.59 | 0.3640 | 124.80 | 0.3120 |
| 182 | c7823 | 2026-09-23T15:00:00Z | 2656.47 | 25.00 | c7830 | 2026-09-23T22:00:00Z | 2690.32 | TARGET_HIT | 7 | 127.42 | 0.3186 | 106.64 | 0.2666 |
| 183 | c7841 | 2026-09-24T09:00:00Z | 2642.41 | 25.00 | c7847 | 2026-09-24T15:00:00Z | 2683.44 | TARGET_HIT | 6 | 155.27 | 0.3882 | 134.49 | 0.3362 |
| 184 | c7929 | 2026-09-28T01:00:00Z | 2657.14 | 25.00 | c7940 | 2026-09-28T12:00:00Z | 2690.95 | TARGET_HIT | 11 | 127.24 | 0.3181 | 106.46 | 0.2661 |
| 185 | c7954 | 2026-09-29T02:00:00Z | 2657.78 | 25.00 | c7958 | 2026-09-29T06:00:00Z | 2706.91 | TARGET_HIT | 4 | 184.85 | 0.4621 | 164.07 | 0.4102 |
| 186 | c7982 | 2026-09-30T06:00:00Z | 2662.08 | 25.00 | c7986 | 2026-09-30T10:00:00Z | 2695.48 | TARGET_HIT | 4 | 125.47 | 0.3137 | 104.68 | 0.2617 |
| 187 | c8145 | 2026-10-07T01:00:00Z | 2657.64 | 25.00 | c8156 | 2026-10-07T12:00:00Z | 2573.09 | STOP_ATR | 11 | -318.14 | -0.7953 | -338.93 | -0.8473 |
| 188 | c8157 | 2026-10-07T13:00:00Z | 2569.57 | 25.00 | c8183 | 2026-10-08T15:00:00Z | 2435.63 | STOP_ATR | 26 | -521.25 | -1.3031 | -542.04 | -1.3551 |
| 189 | c8184 | 2026-10-08T16:00:00Z | 2416.43 | 25.00 | c8186 | 2026-10-08T18:00:00Z | 2447.25 | TARGET_HIT | 2 | 127.54 | 0.3189 | 106.76 | 0.2669 |
| 190 | c8187 | 2026-10-08T19:00:00Z | 2464.57 | 25.00 | c8195 | 2026-10-09T03:00:00Z | 2493.37 | TARGET_HIT | 8 | 116.86 | 0.2921 | 96.07 | 0.2402 |
| 191 | c8196 | 2026-10-09T04:00:00Z | 2487.11 | 25.00 | c8255 | 2026-10-11T15:00:00Z | 2535.91 | TARGET_HIT | 59 | 196.21 | 0.4905 | 175.42 | 0.4386 |
| 192 | c8286 | 2026-10-12T22:00:00Z | 2466.62 | 25.00 | c8291 | 2026-10-13T03:00:00Z | 2509.09 | TARGET_HIT | 5 | 172.18 | 0.4304 | 151.39 | 0.3785 |
| 193 | c8325 | 2026-10-14T13:00:00Z | 2452.70 | 25.00 | c8339 | 2026-10-15T03:00:00Z | 2360.25 | STOP_ATR | 14 | -376.93 | -0.9423 | -397.72 | -0.9943 |
| 194 | c8340 | 2026-10-15T04:00:00Z | 2383.47 | 25.00 | c8351 | 2026-10-15T15:00:00Z | 2440.81 | TARGET_HIT | 11 | 240.57 | 0.6014 | 219.79 | 0.5495 |
| 195 | c8352 | 2026-10-15T16:00:00Z | 2434.63 | 25.00 | c8357 | 2026-10-15T21:00:00Z | 2461.76 | TARGET_HIT | 5 | 111.43 | 0.2786 | 90.65 | 0.2266 |
| 196 | c8358 | 2026-10-15T22:00:00Z | 2455.99 | 25.00 | c8405 | 2026-10-17T21:00:00Z | 2381.25 | STOP_ATR | 47 | -304.32 | -0.7608 | -325.10 | -0.8128 |
| 197 | c8406 | 2026-10-17T22:00:00Z | 2393.39 | 25.00 | c8411 | 2026-10-18T03:00:00Z | 2425.43 | TARGET_HIT | 5 | 133.87 | 0.3347 | 113.08 | 0.2827 |
| 198 | c8421 | 2026-10-18T13:00:00Z | 2396.18 | 25.00 | c8433 | 2026-10-19T01:00:00Z | 2424.29 | TARGET_HIT | 12 | 117.31 | 0.2933 | 96.52 | 0.2413 |
| 199 | c8447 | 2026-10-19T15:00:00Z | 2394.44 | 25.00 | c8470 | 2026-10-20T14:00:00Z | 2472.45 | TARGET_HIT | 23 | 325.80 | 0.8145 | 305.01 | 0.7625 |
| 200 | c8520 | 2026-10-22T16:00:00Z | 2380.46 | 25.00 | c8530 | 2026-10-23T02:00:00Z | 2416.08 | TARGET_HIT | 10 | 149.63 | 0.3741 | 128.85 | 0.3221 |
| 201 | c8532 | 2026-10-23T04:00:00Z | 2394.14 | 25.00 | c8567 | 2026-10-24T15:00:00Z | 2306.73 | STOP_ATR | 35 | -365.10 | -0.9127 | -385.89 | -0.9647 |
| 202 | c8568 | 2026-10-24T16:00:00Z | 2318.19 | 25.00 | c8572 | 2026-10-24T20:00:00Z | 2347.15 | TARGET_HIT | 4 | 124.93 | 0.3123 | 104.14 | 0.2603 |
| 203 | c8573 | 2026-10-24T21:00:00Z | 2340.08 | 25.00 | c8580 | 2026-10-25T04:00:00Z | 2368.11 | TARGET_HIT | 7 | 119.78 | 0.2995 | 99.00 | 0.2475 |
| 204 | c8581 | 2026-10-25T05:00:00Z | 2353.48 | 25.00 | c8677 | 2026-10-29T05:00:00Z | 2323.09 | TIME_STOP | 96 | -129.13 | -0.3228 | -149.91 | -0.3748 |

### 3.5 WHAT-IF — vốn 100 / trần lệnh 100 USD (KHÔNG phải config hiện hành) — required 56.92 bps (đối chiếu cổng kinh tế §61)

Mọi ENTRY:

| # | Chu kỳ (i) | Thời điểm (UTC) | Giá vào | Loại | Lý do §108 | orderUsd | BUY LEVEL | spacing bps | required bps | Regime | pipeline |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | c399 | 2025-11-18T07:00:00Z | 3024.33 | ENTRY | ENTRY_READY | 100.00 | 3124.45 | 137.99 | 56.92 | sideways | true |
| 2 | c412 | 2025-11-18T20:00:00Z | 3122.92 | ENTRY | ENTRY_READY | 100.00 | 3130.85 | 117.54 | 56.92 | sideways | true |
| 3 | c432 | 2025-11-19T16:00:00Z | 2950.25 | ENTRY | ENTRY_READY | 100.00 | 3067.38 | 125.89 | 56.92 | sideways | true |
| 4 | c438 | 2025-11-19T22:00:00Z | 2984.70 | ENTRY | ENTRY_READY | 100.00 | 3065.55 | 131.85 | 56.92 | sideways | true |
| 5 | c440 | 2025-11-20T00:00:00Z | 3019.20 | ENTRY | ENTRY_READY | 100.00 | 3066.60 | 128.45 | 56.92 | sideways | true |
| 6 | c457 | 2025-11-20T17:00:00Z | 2833.85 | ENTRY | ENTRY_READY | 100.00 | 3018.00 | 132.68 | 56.92 | sideways | true |
| 7 | c462 | 2025-11-20T22:00:00Z | 2886.46 | ENTRY | ENTRY_READY | 100.00 | 3008.39 | 132.58 | 56.92 | sideways | true |
| 8 | c472 | 2025-11-21T08:00:00Z | 2738.25 | ENTRY | ENTRY_READY | 100.00 | 2982.43 | 157.74 | 56.92 | sideways | true |
| 9 | c511 | 2025-11-22T23:00:00Z | 2770.18 | ENTRY | ENTRY_READY | 100.00 | 2803.00 | 110.00 | 56.92 | sideways | true |
| 10 | c519 | 2025-11-23T07:00:00Z | 2793.95 | ENTRY | ENTRY_READY | 100.00 | 2803.00 | 110.00 | 56.92 | sideways | true |
| 11 | c528 | 2025-11-23T16:00:00Z | 2800.39 | ENTRY | ENTRY_READY | 100.00 | 2803.00 | 110.00 | 56.92 | sideways | true |
| 12 | c535 | 2025-11-23T23:00:00Z | 2802.19 | ENTRY | ENTRY_READY | 100.00 | 2803.00 | 110.00 | 56.92 | sideways | true |
| 13 | c545 | 2025-11-24T09:00:00Z | 2797.61 | ENTRY | ENTRY_READY | 100.00 | 2803.00 | 110.00 | 56.92 | sideways | true |
| 14 | c704 | 2025-12-01T00:00:00Z | 2836.78 | ENTRY | ENTRY_READY | 100.00 | 2989.47 | 110.00 | 56.92 | sideways | true |
| 15 | c720 | 2025-12-01T16:00:00Z | 2731.97 | ENTRY | ENTRY_READY | 100.00 | 2975.61 | 110.00 | 56.92 | sideways | true |
| 16 | c726 | 2025-12-01T22:00:00Z | 2797.15 | ENTRY | ENTRY_READY | 100.00 | 2971.94 | 110.00 | 56.92 | sideways | true |
| 17 | c742 | 2025-12-02T14:00:00Z | 2895.00 | ENTRY | ENTRY_READY | 100.00 | 2961.77 | 110.00 | 56.92 | sideways | true |
| 18 | c818 | 2025-12-05T18:00:00Z | 3007.40 | ENTRY | ENTRY_READY | 100.00 | 3026.33 | 110.00 | 56.92 | sideways | true |
| 19 | c862 | 2025-12-07T14:00:00Z | 2942.75 | ENTRY | ENTRY_READY | 100.00 | 3053.65 | 110.00 | 56.92 | sideways | true |
| 20 | c864 | 2025-12-07T16:00:00Z | 3040.05 | ENTRY | ENTRY_READY | 100.00 | 3053.65 | 110.00 | 56.92 | sideways | true |
| 21 | c870 | 2025-12-07T22:00:00Z | 3033.21 | ENTRY | ENTRY_READY | 100.00 | 3053.65 | 110.00 | 56.92 | sideways | true |
| 22 | c983 | 2025-12-12T15:00:00Z | 3071.22 | ENTRY | ENTRY_READY | 100.00 | 3205.13 | 110.00 | 56.92 | sideways | true |
| 23 | c1001 | 2025-12-13T09:00:00Z | 3118.19 | ENTRY | ENTRY_READY | 100.00 | 3205.13 | 110.00 | 56.92 | sideways | true |
| 24 | c1054 | 2025-12-15T14:00:00Z | 3049.01 | ENTRY | ENTRY_READY | 100.00 | 3078.94 | 110.00 | 56.92 | sideways | true |
| 25 | c1058 | 2025-12-15T18:00:00Z | 2938.12 | ENTRY | ENTRY_READY | 100.00 | 3076.62 | 110.00 | 56.92 | sideways | true |
| 26 | c1103 | 2025-12-17T15:00:00Z | 2904.87 | ENTRY | ENTRY_READY | 100.00 | 2970.53 | 110.00 | 56.92 | sideways | true |
| 27 | c1126 | 2025-12-18T14:00:00Z | 2950.44 | ENTRY | ENTRY_READY | 100.00 | 2970.53 | 110.00 | 56.92 | sideways | true |
| 28 | c1131 | 2025-12-18T19:00:00Z | 2782.20 | ENTRY | ENTRY_READY | 100.00 | 2905.56 | 129.05 | 56.92 | sideways | true |
| 29 | c1134 | 2025-12-18T22:00:00Z | 2829.64 | ENTRY | ENTRY_READY | 100.00 | 2904.19 | 121.52 | 56.92 | sideways | true |
| 30 | c1245 | 2025-12-23T13:00:00Z | 2941.91 | ENTRY | ENTRY_READY | 100.00 | 2946.98 | 110.00 | 56.92 | sideways | true |
| 31 | c1318 | 2025-12-26T14:00:00Z | 2917.48 | ENTRY | ENTRY_READY | 100.00 | 2918.25 | 110.00 | 56.92 | sideways | true |
| 32 | c1622 | 2026-01-08T06:00:00Z | 3105.34 | ENTRY | ENTRY_READY | 100.00 | 3134.95 | 110.00 | 56.92 | sideways | true |
| 33 | c1823 | 2026-01-16T15:00:00Z | 3264.51 | ENTRY | ENTRY_READY | 100.00 | 3267.27 | 110.00 | 56.92 | sideways | true |
| 34 | c1880 | 2026-01-19T00:00:00Z | 3212.46 | ENTRY | ENTRY_READY | 100.00 | 3273.18 | 110.00 | 56.92 | sideways | true |
| 35 | c1913 | 2026-01-20T09:00:00Z | 3094.36 | ENTRY | ENTRY_READY | 100.00 | 3257.15 | 110.00 | 56.92 | sideways | true |
| 36 | c1922 | 2026-01-20T18:00:00Z | 2992.02 | ENTRY | ENTRY_READY | 100.00 | 3255.58 | 110.00 | 56.92 | sideways | true |
| 37 | c1945 | 2026-01-21T17:00:00Z | 2904.01 | ENTRY | ENTRY_READY | 100.00 | 3172.04 | 110.00 | 56.92 | sideways | true |
| 38 | c1948 | 2026-01-21T20:00:00Z | 3032.09 | ENTRY | ENTRY_READY | 100.00 | 3158.94 | 126.43 | 56.92 | sideways | true |
| 39 | c1967 | 2026-01-22T15:00:00Z | 2942.24 | ENTRY | ENTRY_READY | 100.00 | 3006.83 | 110.00 | 56.92 | sideways | true |
| 40 | c1981 | 2026-01-23T05:00:00Z | 2968.64 | ENTRY | ENTRY_READY | 100.00 | 2972.75 | 110.00 | 56.92 | sideways | true |
| 41 | c2043 | 2026-01-25T19:00:00Z | 2813.00 | ENTRY | ENTRY_READY | 100.00 | 2924.04 | 110.00 | 56.92 | sideways | true |
| 42 | c2050 | 2026-01-26T02:00:00Z | 2865.97 | ENTRY | ENTRY_READY | 100.00 | 2921.05 | 110.00 | 56.92 | sideways | true |
| 43 | c2056 | 2026-01-26T08:00:00Z | 2912.29 | ENTRY | ENTRY_READY | 100.00 | 2921.05 | 110.00 | 56.92 | sideways | true |
| 44 | c2081 | 2026-01-27T09:00:00Z | 2908.01 | ENTRY | ENTRY_READY | 100.00 | 2921.05 | 110.00 | 56.92 | sideways | true |
| 45 | c2134 | 2026-01-29T14:00:00Z | 2876.45 | ENTRY | ENTRY_READY | 100.00 | 2904.24 | 110.00 | 56.92 | sideways | true |
| 46 | c2139 | 2026-01-29T19:00:00Z | 2797.50 | ENTRY | ENTRY_READY | 100.00 | 2904.24 | 110.00 | 56.92 | sideways | true |
| 47 | c2165 | 2026-01-30T21:00:00Z | 2704.72 | ENTRY | ENTRY_READY | 100.00 | 2899.40 | 126.67 | 56.92 | sideways | true |
| 48 | c2183 | 2026-01-31T15:00:00Z | 2534.34 | ENTRY | ENTRY_READY | 100.00 | 2798.82 | 110.70 | 56.92 | sideways | true |
| 49 | c2197 | 2026-02-01T05:00:00Z | 2430.91 | ENTRY | ENTRY_READY | 100.00 | 2704.28 | 137.51 | 56.92 | sideways | true |
| 50 | c2209 | 2026-02-01T17:00:00Z | 2314.63 | ENTRY | ENTRY_READY | 100.00 | 2678.85 | 153.28 | 56.92 | sideways | true |
| 51 | c2211 | 2026-02-01T19:00:00Z | 2320.62 | ENTRY | ENTRY_READY | 100.00 | 2668.53 | 159.07 | 56.92 | sideways | true |
| 52 | c2232 | 2026-02-02T16:00:00Z | 2358.99 | ENTRY | ENTRY_READY | 100.00 | 2424.19 | 177.92 | 56.92 | sideways | true |
| 53 | c2255 | 2026-02-03T15:00:00Z | 2303.32 | ENTRY | ENTRY_READY | 100.00 | 2334.35 | 133.94 | 56.92 | sideways | true |
| 54 | c2259 | 2026-02-03T19:00:00Z | 2205.75 | ENTRY | ENTRY_READY | 100.00 | 2310.42 | 180.99 | 56.92 | sideways | true |
| 55 | c2261 | 2026-02-03T21:00:00Z | 2283.99 | ENTRY | ENTRY_READY | 100.00 | 2305.65 | 201.67 | 56.92 | sideways | true |
| 56 | c2279 | 2026-02-04T15:00:00Z | 2151.96 | ENTRY | ENTRY_READY | 100.00 | 2276.61 | 160.60 | 56.92 | sideways | true |
| 57 | c2284 | 2026-02-04T20:00:00Z | 2172.25 | ENTRY | ENTRY_READY | 100.00 | 2258.98 | 182.30 | 56.92 | sideways | true |
| 58 | c2304 | 2026-02-05T16:00:00Z | 1998.70 | ENTRY | ENTRY_READY | 100.00 | 2215.12 | 218.38 | 56.92 | sideways | true |
| 59 | c2312 | 2026-02-06T00:00:00Z | 1870.90 | ENTRY | ENTRY_READY | 100.00 | 2177.85 | 292.26 | 56.92 | sideways | true |
| 60 | c2314 | 2026-02-06T02:00:00Z | 1907.60 | ENTRY | ENTRY_READY | 100.00 | 2178.17 | 283.74 | 56.92 | sideways | true |
| 61 | c2327 | 2026-02-06T15:00:00Z | 1980.66 | ENTRY | ENTRY_READY | 100.00 | 2117.58 | 207.64 | 56.92 | sideways | true |
| 62 | c2329 | 2026-02-06T17:00:00Z | 2067.41 | ENTRY | ENTRY_READY | 100.00 | 2117.36 | 208.68 | 56.92 | sideways | true |
| 63 | c2369 | 2026-02-08T09:00:00Z | 2100.40 | ENTRY | ENTRY_READY | 100.00 | 2138.01 | 111.64 | 56.92 | sideways | true |
| 64 | c2372 | 2026-02-08T12:00:00Z | 2131.43 | ENTRY | ENTRY_READY | 100.00 | 2138.06 | 111.38 | 56.92 | sideways | true |
| 65 | c2394 | 2026-02-09T10:00:00Z | 2022.76 | ENTRY | ENTRY_READY | 100.00 | 2039.48 | 112.98 | 56.92 | sideways | true |
| 66 | c2414 | 2026-02-10T06:00:00Z | 2009.40 | ENTRY | ENTRY_READY | 100.00 | 2036.86 | 125.80 | 56.92 | sideways | true |
| 67 | c2426 | 2026-02-10T18:00:00Z | 2009.36 | ENTRY | ENTRY_READY | 100.00 | 2038.31 | 118.70 | 56.92 | sideways | true |
| 68 | c2442 | 2026-02-11T10:00:00Z | 1939.53 | ENTRY | ENTRY_READY | 100.00 | 2048.24 | 110.00 | 56.92 | sideways | true |
| 69 | c2454 | 2026-02-11T22:00:00Z | 1951.29 | ENTRY | ENTRY_READY | 100.00 | 2027.49 | 118.72 | 56.92 | sideways | true |
| 70 | c2463 | 2026-02-12T07:00:00Z | 1967.89 | ENTRY | ENTRY_READY | 100.00 | 2001.56 | 110.00 | 56.92 | sideways | true |
| 71 | c2467 | 2026-02-12T11:00:00Z | 1989.02 | ENTRY | ENTRY_READY | 100.00 | 2001.56 | 110.00 | 56.92 | sideways | true |
| 72 | c2473 | 2026-02-12T17:00:00Z | 1910.51 | ENTRY | ENTRY_READY | 100.00 | 1992.61 | 110.00 | 56.92 | sideways | true |
| 73 | c2479 | 2026-02-12T23:00:00Z | 1947.94 | ENTRY | ENTRY_READY | 100.00 | 1986.90 | 110.00 | 56.92 | sideways | true |
| 74 | c2546 | 2026-02-15T18:00:00Z | 1959.77 | ENTRY | ENTRY_READY | 100.00 | 1968.22 | 110.00 | 56.92 | sideways | true |
| 75 | c2567 | 2026-02-16T15:00:00Z | 1956.61 | ENTRY | ENTRY_READY | 100.00 | 1968.22 | 110.00 | 56.92 | sideways | true |
| 76 | c2586 | 2026-02-17T10:00:00Z | 1967.02 | ENTRY | ENTRY_READY | 100.00 | 1968.22 | 110.00 | 56.92 | sideways | true |
| 77 | c2590 | 2026-02-17T14:00:00Z | 1948.61 | ENTRY | ENTRY_READY | 100.00 | 1968.22 | 110.00 | 56.92 | sideways | true |
| 78 | c2593 | 2026-02-17T17:00:00Z | 1966.41 | ENTRY | ENTRY_READY | 100.00 | 1968.22 | 110.00 | 56.92 | sideways | true |
| 79 | c2618 | 2026-02-18T18:00:00Z | 1952.78 | ENTRY | ENTRY_READY | 100.00 | 1968.22 | 110.00 | 56.92 | sideways | true |
| 80 | c2633 | 2026-02-19T09:00:00Z | 1963.90 | ENTRY | ENTRY_READY | 100.00 | 1968.22 | 110.00 | 56.92 | sideways | true |
| 81 | c2713 | 2026-02-22T17:00:00Z | 1940.44 | ENTRY | ENTRY_READY | 100.00 | 1945.30 | 110.00 | 56.92 | sideways | true |
| 82 | c2722 | 2026-02-23T02:00:00Z | 1863.30 | ENTRY | ENTRY_READY | 100.00 | 1941.97 | 110.00 | 56.92 | sideways | true |
| 83 | c2728 | 2026-02-23T08:00:00Z | 1880.56 | ENTRY | ENTRY_READY | 100.00 | 1938.97 | 110.00 | 56.92 | sideways | true |
| 84 | c2730 | 2026-02-23T10:00:00Z | 1913.75 | ENTRY | ENTRY_READY | 100.00 | 1938.13 | 110.00 | 56.92 | sideways | true |
| 85 | c2746 | 2026-02-24T02:00:00Z | 1843.56 | ENTRY | ENTRY_READY | 100.00 | 1938.13 | 110.00 | 56.92 | sideways | true |
| 86 | c2770 | 2026-02-25T02:00:00Z | 1920.86 | ENTRY | ENTRY_READY | 100.00 | 1938.13 | 110.00 | 56.92 | sideways | true |
| 87 | c2846 | 2026-02-28T06:00:00Z | 1842.86 | ENTRY | ENTRY_READY | 100.00 | 1939.63 | 110.00 | 56.92 | sideways | true |
| 88 | c2848 | 2026-02-28T08:00:00Z | 1852.64 | ENTRY | ENTRY_READY | 100.00 | 1939.63 | 110.00 | 56.92 | sideways | true |
| 89 | c2854 | 2026-02-28T14:00:00Z | 1887.81 | ENTRY | ENTRY_READY | 100.00 | 1939.63 | 110.00 | 56.92 | sideways | true |
| 90 | c2884 | 2026-03-01T20:00:00Z | 1913.92 | ENTRY | ENTRY_READY | 100.00 | 1936.31 | 127.13 | 56.92 | sideways | true |
| 91 | c2900 | 2026-03-02T12:00:00Z | 1938.50 | ENTRY | ENTRY_READY | 100.00 | 1939.63 | 110.00 | 56.92 | sideways | true |
| 92 | c2998 | 2026-03-06T14:00:00Z | 1981.66 | ENTRY | ENTRY_READY | 100.00 | 2016.04 | 110.00 | 56.92 | sideways | true |
| 93 | c3062 | 2026-03-09T06:00:00Z | 1985.15 | ENTRY | ENTRY_READY | 100.00 | 2016.04 | 110.00 | 56.92 | sideways | true |
| 94 | c3074 | 2026-03-09T18:00:00Z | 2011.84 | ENTRY | ENTRY_READY | 100.00 | 2016.04 | 110.00 | 56.92 | sideways | true |
| 95 | c3109 | 2026-03-11T05:00:00Z | 2014.64 | ENTRY | ENTRY_READY | 100.00 | 2016.04 | 110.00 | 56.92 | sideways | true |
| 96 | c3284 | 2026-03-18T12:00:00Z | 2237.51 | ENTRY | ENTRY_READY | 100.00 | 2246.78 | 110.00 | 56.92 | sideways | true |
| 97 | c3304 | 2026-03-19T08:00:00Z | 2160.63 | ENTRY | ENTRY_READY | 100.00 | 2250.78 | 110.00 | 56.92 | sideways | true |
| 98 | c3306 | 2026-03-19T10:00:00Z | 2172.73 | ENTRY | ENTRY_READY | 100.00 | 2250.78 | 110.00 | 56.92 | sideways | true |
| 99 | c3368 | 2026-03-22T00:00:00Z | 2087.55 | ENTRY | ENTRY_READY | 100.00 | 2130.28 | 110.00 | 56.92 | sideways | true |
| 100 | c3372 | 2026-03-22T04:00:00Z | 2119.24 | ENTRY | ENTRY_READY | 100.00 | 2130.28 | 110.00 | 56.92 | sideways | true |
| 101 | c3390 | 2026-03-22T22:00:00Z | 2062.74 | ENTRY | ENTRY_READY | 100.00 | 2121.75 | 110.00 | 56.92 | sideways | true |
| 102 | c3433 | 2026-03-24T17:00:00Z | 2109.58 | ENTRY | ENTRY_READY | 100.00 | 2121.75 | 110.00 | 56.92 | sideways | true |
| 103 | c3469 | 2026-03-26T05:00:00Z | 2120.10 | ENTRY | ENTRY_READY | 100.00 | 2121.75 | 110.00 | 56.92 | sideways | true |
| 104 | c3482 | 2026-03-26T18:00:00Z | 2047.07 | ENTRY | ENTRY_READY | 100.00 | 2122.05 | 110.00 | 56.92 | sideways | true |
| 105 | c3490 | 2026-03-27T02:00:00Z | 2068.02 | ENTRY | ENTRY_READY | 100.00 | 2122.05 | 110.00 | 56.92 | sideways | true |
| 106 | c3499 | 2026-03-27T11:00:00Z | 1991.53 | ENTRY | ENTRY_READY | 100.00 | 2122.05 | 110.00 | 56.92 | sideways | true |
| 107 | c3526 | 2026-03-28T14:00:00Z | 2020.91 | ENTRY | ENTRY_READY | 100.00 | 2049.40 | 110.00 | 56.92 | sideways | true |
| 108 | c3565 | 2026-03-30T05:00:00Z | 2047.91 | ENTRY | ENTRY_READY | 100.00 | 2049.40 | 110.00 | 56.92 | sideways | true |
| 109 | c3577 | 2026-03-30T17:00:00Z | 2041.86 | ENTRY | ENTRY_READY | 100.00 | 2049.40 | 110.00 | 56.92 | sideways | true |
| 110 | c3592 | 2026-03-31T08:00:00Z | 2039.87 | ENTRY | ENTRY_READY | 100.00 | 2049.40 | 110.00 | 56.92 | sideways | true |
| 111 | c3598 | 2026-03-31T14:00:00Z | 2045.90 | ENTRY | ENTRY_READY | 100.00 | 2049.40 | 110.00 | 56.92 | sideways | true |
| 112 | c3643 | 2026-04-02T11:00:00Z | 2033.20 | ENTRY | ENTRY_READY | 100.00 | 2036.36 | 110.00 | 56.92 | sideways | true |
| 113 | c3716 | 2026-04-05T12:00:00Z | 2028.60 | ENTRY | ENTRY_READY | 100.00 | 2032.61 | 110.00 | 56.92 | sideways | true |
| 114 | c3882 | 2026-04-12T10:00:00Z | 2201.73 | ENTRY | ENTRY_READY | 100.00 | 2203.85 | 110.00 | 56.92 | sideways | true |
| 115 | c4047 | 2026-04-19T07:00:00Z | 2316.10 | ENTRY | ENTRY_READY | 100.00 | 2320.50 | 110.00 | 56.92 | sideways | true |
| 116 | c4247 | 2026-04-27T15:00:00Z | 2275.08 | ENTRY | ENTRY_READY | 100.00 | 2293.68 | 110.00 | 56.92 | sideways | true |
| 117 | c4258 | 2026-04-28T02:00:00Z | 2288.88 | ENTRY | ENTRY_READY | 100.00 | 2293.68 | 110.00 | 56.92 | sideways | true |
| 118 | c4295 | 2026-04-29T15:00:00Z | 2272.88 | ENTRY | ENTRY_READY | 100.00 | 2288.68 | 110.00 | 56.92 | sideways | true |
| 119 | c4348 | 2026-05-01T20:00:00Z | 2284.78 | ENTRY | ENTRY_READY | 100.00 | 2288.68 | 110.00 | 56.92 | sideways | true |
| 120 | c4472 | 2026-05-07T00:00:00Z | 2329.91 | ENTRY | ENTRY_READY | 100.00 | 2333.78 | 110.00 | 56.92 | sideways | true |
| 121 | c4564 | 2026-05-10T20:00:00Z | 2328.72 | ENTRY | ENTRY_READY | 100.00 | 2333.78 | 110.00 | 56.92 | sideways | true |
| 122 | c4571 | 2026-05-11T03:00:00Z | 2330.53 | ENTRY | ENTRY_READY | 100.00 | 2333.78 | 110.00 | 56.92 | sideways | true |
| 123 | c4632 | 2026-05-13T16:00:00Z | 2250.91 | ENTRY | ENTRY_READY | 100.00 | 2301.42 | 110.00 | 56.92 | sideways | true |
| 124 | c4655 | 2026-05-14T15:00:00Z | 2298.39 | ENTRY | ENTRY_READY | 100.00 | 2301.42 | 110.00 | 56.92 | sideways | true |
| 125 | c4678 | 2026-05-15T14:00:00Z | 2213.31 | ENTRY | ENTRY_READY | 100.00 | 2258.02 | 110.00 | 56.92 | sideways | true |
| 126 | c4736 | 2026-05-18T00:00:00Z | 2115.59 | ENTRY | ENTRY_READY | 100.00 | 2198.63 | 110.00 | 56.92 | sideways | true |
| 127 | c4749 | 2026-05-18T13:00:00Z | 2130.98 | ENTRY | ENTRY_READY | 100.00 | 2167.92 | 110.00 | 56.92 | sideways | true |
| 128 | c4850 | 2026-05-22T18:00:00Z | 2100.14 | ENTRY | ENTRY_READY | 100.00 | 2105.99 | 110.00 | 56.92 | sideways | true |
| 129 | c4864 | 2026-05-23T08:00:00Z | 2030.56 | ENTRY | ENTRY_READY | 100.00 | 2101.66 | 110.00 | 56.92 | sideways | true |
| 130 | c4871 | 2026-05-23T15:00:00Z | 2060.23 | ENTRY | ENTRY_READY | 100.00 | 2101.66 | 110.00 | 56.92 | sideways | true |
| 131 | c4894 | 2026-05-24T14:00:00Z | 2098.34 | ENTRY | ENTRY_READY | 100.00 | 2101.66 | 110.00 | 56.92 | sideways | true |
| 132 | c4928 | 2026-05-26T00:00:00Z | 2097.67 | ENTRY | ENTRY_READY | 100.00 | 2101.66 | 110.00 | 56.92 | sideways | true |
| 133 | c4943 | 2026-05-26T15:00:00Z | 2087.61 | ENTRY | ENTRY_READY | 100.00 | 2101.66 | 110.00 | 56.92 | sideways | true |
| 134 | c4974 | 2026-05-27T22:00:00Z | 2025.78 | ENTRY | ENTRY_READY | 100.00 | 2076.20 | 110.00 | 56.92 | sideways | true |
| 135 | c5078 | 2026-06-01T06:00:00Z | 1987.97 | ENTRY | ENTRY_READY | 100.00 | 1992.79 | 110.00 | 56.92 | sideways | true |
| 136 | c5112 | 2026-06-02T16:00:00Z | 1920.73 | ENTRY | ENTRY_READY | 100.00 | 1988.72 | 110.00 | 56.92 | sideways | true |
| 137 | c5123 | 2026-06-03T03:00:00Z | 1828.18 | ENTRY | ENTRY_READY | 100.00 | 1982.24 | 110.00 | 56.92 | sideways | true |
| 138 | c5125 | 2026-06-03T05:00:00Z | 1873.47 | ENTRY | ENTRY_READY | 100.00 | 1979.80 | 110.00 | 56.92 | sideways | true |
| 139 | c5140 | 2026-06-03T20:00:00Z | 1781.37 | ENTRY | ENTRY_READY | 100.00 | 1963.02 | 110.00 | 56.92 | sideways | true |
| 140 | c5142 | 2026-06-03T22:00:00Z | 1829.00 | ENTRY | ENTRY_READY | 100.00 | 1960.79 | 117.91 | 56.92 | sideways | true |
| 141 | c5155 | 2026-06-04T11:00:00Z | 1751.77 | ENTRY | ENTRY_READY | 100.00 | 1944.77 | 129.32 | 56.92 | sideways | true |
| 142 | c5157 | 2026-06-04T13:00:00Z | 1785.72 | ENTRY | ENTRY_READY | 100.00 | 1929.28 | 132.67 | 56.92 | sideways | true |
| 143 | c5174 | 2026-06-05T06:00:00Z | 1656.50 | ENTRY | ENTRY_READY | 100.00 | 1841.66 | 142.68 | 56.92 | sideways | true |
| 144 | c5178 | 2026-06-05T10:00:00Z | 1676.66 | ENTRY | ENTRY_READY | 100.00 | 1834.00 | 136.78 | 56.92 | sideways | true |
| 145 | c5184 | 2026-06-05T16:00:00Z | 1608.40 | ENTRY | ENTRY_READY | 100.00 | 1802.46 | 165.56 | 56.92 | sideways | true |
| 146 | c5197 | 2026-06-06T05:00:00Z | 1566.57 | ENTRY | ENTRY_READY | 100.00 | 1748.34 | 177.80 | 56.92 | sideways | true |
| 147 | c5220 | 2026-06-07T04:00:00Z | 1596.81 | ENTRY | ENTRY_READY | 100.00 | 1688.41 | 110.00 | 56.92 | sideways | true |
| 148 | c5224 | 2026-06-07T08:00:00Z | 1641.62 | ENTRY | ENTRY_READY | 100.00 | 1652.04 | 110.00 | 56.92 | sideways | true |
| 149 | c5278 | 2026-06-09T14:00:00Z | 1645.99 | ENTRY | ENTRY_READY | 100.00 | 1652.04 | 110.00 | 56.92 | sideways | true |
| 150 | c5324 | 2026-06-11T12:00:00Z | 1651.55 | ENTRY | ENTRY_READY | 100.00 | 1652.04 | 110.00 | 56.92 | sideways | true |
| 151 | c5475 | 2026-06-17T19:00:00Z | 1734.78 | ENTRY | ENTRY_READY | 100.00 | 1745.87 | 110.00 | 56.92 | sideways | true |
| 152 | c5483 | 2026-06-18T03:00:00Z | 1744.24 | ENTRY | ENTRY_READY | 100.00 | 1745.87 | 110.00 | 56.92 | sideways | true |
| 153 | c5496 | 2026-06-18T16:00:00Z | 1686.99 | ENTRY | ENTRY_READY | 100.00 | 1747.65 | 110.00 | 56.92 | sideways | true |
| 154 | c5501 | 2026-06-18T21:00:00Z | 1708.38 | ENTRY | ENTRY_READY | 100.00 | 1747.65 | 110.00 | 56.92 | sideways | true |
| 155 | c5541 | 2026-06-20T13:00:00Z | 1717.46 | ENTRY | ENTRY_READY | 100.00 | 1721.07 | 110.00 | 56.92 | sideways | true |
| 156 | c5573 | 2026-06-21T21:00:00Z | 1718.51 | ENTRY | ENTRY_READY | 100.00 | 1721.07 | 110.00 | 56.92 | sideways | true |
| 157 | c5606 | 2026-06-23T06:00:00Z | 1692.28 | ENTRY | ENTRY_READY | 100.00 | 1707.24 | 110.00 | 56.92 | sideways | true |
| 158 | c5640 | 2026-06-24T16:00:00Z | 1589.83 | ENTRY | ENTRY_READY | 100.00 | 1708.22 | 110.00 | 56.92 | sideways | true |
| 159 | c5645 | 2026-06-24T21:00:00Z | 1621.18 | ENTRY | ENTRY_READY | 100.00 | 1706.39 | 110.00 | 56.92 | sideways | true |
| 160 | c5654 | 2026-06-25T06:00:00Z | 1653.85 | ENTRY | ENTRY_READY | 100.00 | 1669.15 | 110.00 | 56.92 | sideways | true |
| 161 | c5662 | 2026-06-25T14:00:00Z | 1568.34 | ENTRY | ENTRY_READY | 100.00 | 1650.11 | 128.20 | 56.92 | sideways | true |
| 162 | c5739 | 2026-06-28T19:00:00Z | 1564.69 | ENTRY | ENTRY_READY | 100.00 | 1567.01 | 110.00 | 56.92 | sideways | true |
| 163 | c5780 | 2026-06-30T12:00:00Z | 1552.91 | ENTRY | ENTRY_READY | 100.00 | 1567.01 | 110.00 | 56.92 | sideways | true |
| 164 | c5963 | 2026-07-08T03:00:00Z | 1751.78 | ENTRY | ENTRY_READY | 100.00 | 1753.02 | 110.00 | 56.92 | sideways | true |
| 165 | c6092 | 2026-07-13T12:00:00Z | 1772.29 | ENTRY | ENTRY_READY | 100.00 | 1775.89 | 110.00 | 56.92 | sideways | true |
| 166 | c6181 | 2026-07-17T05:00:00Z | 1823.90 | ENTRY | ENTRY_READY | 100.00 | 1853.92 | 110.00 | 56.92 | sideways | true |
| 167 | c6195 | 2026-07-17T19:00:00Z | 1843.92 | ENTRY | ENTRY_READY | 100.00 | 1853.92 | 110.00 | 56.92 | sideways | true |
| 168 | c6254 | 2026-07-20T06:00:00Z | 1849.62 | ENTRY | ENTRY_READY | 100.00 | 1853.92 | 110.00 | 56.92 | sideways | true |
| 169 | c6337 | 2026-07-23T17:00:00Z | 1878.42 | ENTRY | ENTRY_READY | 100.00 | 1883.89 | 110.00 | 56.92 | sideways | true |
| 170 | c6525 | 2026-07-31T13:00:00Z | 1867.30 | ENTRY | ENTRY_READY | 100.00 | 1875.48 | 110.00 | 56.92 | sideways | true |
| 171 | c6584 | 2026-08-03T00:00:00Z | 1873.83 | ENTRY | ENTRY_READY | 100.00 | 1875.48 | 110.00 | 56.92 | sideways | true |
| 172 | c6766 | 2026-08-10T14:00:00Z | 1893.64 | ENTRY | ENTRY_READY | 100.00 | 1893.89 | 110.00 | 56.92 | sideways | true |
| 173 | c6818 | 2026-08-12T18:00:00Z | 1885.62 | ENTRY | ENTRY_READY | 100.00 | 1886.81 | 110.00 | 56.92 | sideways | true |
| 174 | c7202 | 2026-08-28T18:00:00Z | 2428.86 | ENTRY | ENTRY_READY | 100.00 | 2441.10 | 110.00 | 56.92 | sideways | true |
| 175 | c7255 | 2026-08-30T23:00:00Z | 2416.81 | ENTRY | ENTRY_READY | 100.00 | 2446.66 | 110.00 | 56.92 | sideways | true |
| 176 | c7265 | 2026-08-31T09:00:00Z | 2446.53 | ENTRY | ENTRY_READY | 100.00 | 2446.66 | 110.00 | 56.92 | sideways | true |
| 177 | c7293 | 2026-09-01T13:00:00Z | 2444.00 | ENTRY | ENTRY_READY | 100.00 | 2446.66 | 110.00 | 56.92 | sideways | true |
| 178 | c7493 | 2026-09-09T21:00:00Z | 2461.86 | ENTRY | ENTRY_READY | 100.00 | 2463.33 | 110.00 | 56.92 | sideways | true |
| 179 | c7578 | 2026-09-13T10:00:00Z | 2472.68 | ENTRY | ENTRY_READY | 100.00 | 2472.95 | 110.00 | 56.92 | sideways | true |
| 180 | c7622 | 2026-09-15T06:00:00Z | 2485.92 | ENTRY | ENTRY_READY | 100.00 | 2486.19 | 110.00 | 56.92 | sideways | true |
| 181 | c7631 | 2026-09-15T15:00:00Z | 2424.68 | ENTRY | ENTRY_READY | 100.00 | 2487.00 | 110.00 | 56.92 | sideways | true |
| 182 | c7823 | 2026-09-23T15:00:00Z | 2656.47 | ENTRY | ENTRY_READY | 100.00 | 2663.24 | 110.00 | 56.92 | sideways | true |
| 183 | c7841 | 2026-09-24T09:00:00Z | 2642.41 | ENTRY | ENTRY_READY | 100.00 | 2663.24 | 110.00 | 56.92 | sideways | true |
| 184 | c7929 | 2026-09-28T01:00:00Z | 2657.14 | ENTRY | ENTRY_READY | 100.00 | 2663.24 | 110.00 | 56.92 | sideways | true |
| 185 | c7954 | 2026-09-29T02:00:00Z | 2657.78 | ENTRY | ENTRY_READY | 100.00 | 2663.24 | 110.00 | 56.92 | sideways | true |
| 186 | c7982 | 2026-09-30T06:00:00Z | 2662.08 | ENTRY | ENTRY_READY | 100.00 | 2663.24 | 110.00 | 56.92 | sideways | true |
| 187 | c8145 | 2026-10-07T01:00:00Z | 2657.64 | ENTRY | ENTRY_READY | 100.00 | 2670.65 | 110.00 | 56.92 | sideways | true |
| 188 | c8157 | 2026-10-07T13:00:00Z | 2569.57 | ENTRY | ENTRY_READY | 100.00 | 2670.65 | 110.00 | 56.92 | sideways | true |
| 189 | c8184 | 2026-10-08T16:00:00Z | 2416.43 | ENTRY | ENTRY_READY | 100.00 | 2668.28 | 110.00 | 56.92 | sideways | true |
| 190 | c8187 | 2026-10-08T19:00:00Z | 2464.57 | ENTRY | ENTRY_READY | 100.00 | 2667.31 | 110.00 | 56.92 | sideways | true |
| 191 | c8196 | 2026-10-09T04:00:00Z | 2487.11 | ENTRY | ENTRY_READY | 100.00 | 2586.25 | 110.00 | 56.92 | sideways | true |
| 192 | c8286 | 2026-10-12T22:00:00Z | 2466.62 | ENTRY | ENTRY_READY | 100.00 | 2475.27 | 110.00 | 56.92 | sideways | true |
| 193 | c8325 | 2026-10-14T13:00:00Z | 2452.70 | ENTRY | ENTRY_READY | 100.00 | 2483.57 | 110.00 | 56.92 | sideways | true |
| 194 | c8340 | 2026-10-15T04:00:00Z | 2383.47 | ENTRY | ENTRY_READY | 100.00 | 2481.24 | 110.00 | 56.92 | sideways | true |
| 195 | c8352 | 2026-10-15T16:00:00Z | 2434.63 | ENTRY | ENTRY_READY | 100.00 | 2480.30 | 110.00 | 56.92 | sideways | true |
| 196 | c8358 | 2026-10-15T22:00:00Z | 2455.99 | ENTRY | ENTRY_READY | 100.00 | 2480.30 | 110.00 | 56.92 | sideways | true |
| 197 | c8406 | 2026-10-17T22:00:00Z | 2393.39 | ENTRY | ENTRY_READY | 100.00 | 2405.38 | 110.00 | 56.92 | sideways | true |
| 198 | c8421 | 2026-10-18T13:00:00Z | 2396.18 | ENTRY | ENTRY_READY | 100.00 | 2396.94 | 110.00 | 56.92 | sideways | true |
| 199 | c8447 | 2026-10-19T15:00:00Z | 2394.44 | ENTRY | ENTRY_READY | 100.00 | 2396.94 | 110.00 | 56.92 | sideways | true |
| 200 | c8520 | 2026-10-22T16:00:00Z | 2380.46 | ENTRY | ENTRY_READY | 100.00 | 2395.49 | 110.00 | 56.92 | sideways | true |
| 201 | c8532 | 2026-10-23T04:00:00Z | 2394.14 | ENTRY | ENTRY_READY | 100.00 | 2395.49 | 110.00 | 56.92 | sideways | true |
| 202 | c8568 | 2026-10-24T16:00:00Z | 2318.19 | ENTRY | ENTRY_READY | 100.00 | 2382.22 | 110.00 | 56.92 | sideways | true |
| 203 | c8573 | 2026-10-24T21:00:00Z | 2340.08 | ENTRY | ENTRY_READY | 100.00 | 2378.92 | 110.00 | 56.92 | sideways | true |
| 204 | c8581 | 2026-10-25T05:00:00Z | 2353.48 | ENTRY | ENTRY_READY | 100.00 | 2373.87 | 110.00 | 56.92 | sideways | true |
| 205 | c8692 | 2026-10-29T20:00:00Z | 2258.05 | ENTRY | ENTRY_READY | 100.00 | 2303.84 | 110.00 | 56.92 | sideways | true |

Mọi EXIT:

| # | Vào tại c | Thời điểm vào (UTC) | Giá vào | orderUsd | Thoát tại c | Thời điểm thoát (UTC) | Giá thoát | Lý do thoát §108 | Giữ (nến) | PnL gộp bps | PnL gộp USD | PnL ròng bps | PnL ròng USD |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | c399 | 2025-11-18T07:00:00Z | 3024.33 | 100.00 | c407 | 2025-11-18T15:00:00Z | 3106.83 | TARGET_HIT | 8 | 272.79 | 2.7279 | 254.84 | 2.5484 |
| 2 | c412 | 2025-11-18T20:00:00Z | 3122.92 | 100.00 | c431 | 2025-11-19T15:00:00Z | 2973.32 | STOP_ATR | 19 | -479.04 | -4.7904 | -496.99 | -4.9699 |
| 3 | c432 | 2025-11-19T16:00:00Z | 2950.25 | 100.00 | c437 | 2025-11-19T21:00:00Z | 2991.65 | TARGET_HIT | 5 | 140.33 | 1.4033 | 122.38 | 1.2238 |
| 4 | c438 | 2025-11-19T22:00:00Z | 2984.70 | 100.00 | c439 | 2025-11-19T23:00:00Z | 3025.71 | TARGET_HIT | 1 | 137.40 | 1.3740 | 119.45 | 1.1945 |
| 5 | c440 | 2025-11-20T00:00:00Z | 3019.20 | 100.00 | c456 | 2025-11-20T16:00:00Z | 2862.66 | STOP_ATR | 16 | -518.48 | -5.1848 | -536.43 | -5.3643 |
| 6 | c457 | 2025-11-20T17:00:00Z | 2833.85 | 100.00 | c461 | 2025-11-20T21:00:00Z | 2879.87 | TARGET_HIT | 4 | 162.39 | 1.6239 | 144.45 | 1.4445 |
| 7 | c462 | 2025-11-20T22:00:00Z | 2886.46 | 100.00 | c471 | 2025-11-21T07:00:00Z | 2720.56 | STOP_ATR | 9 | -574.75 | -5.7475 | -592.70 | -5.9270 |
| 8 | c472 | 2025-11-21T08:00:00Z | 2738.25 | 100.00 | c510 | 2025-11-22T22:00:00Z | 2789.42 | TARGET_HIT | 38 | 186.87 | 1.8687 | 168.92 | 1.6892 |
| 9 | c511 | 2025-11-22T23:00:00Z | 2770.18 | 100.00 | c513 | 2025-11-23T01:00:00Z | 2808.79 | TARGET_HIT | 2 | 139.38 | 1.3938 | 121.43 | 1.2143 |
| 10 | c519 | 2025-11-23T07:00:00Z | 2793.95 | 100.00 | c524 | 2025-11-23T12:00:00Z | 2835.13 | TARGET_HIT | 5 | 147.39 | 1.4739 | 129.44 | 1.2944 |
| 11 | c528 | 2025-11-23T16:00:00Z | 2800.39 | 100.00 | c533 | 2025-11-23T21:00:00Z | 2841.61 | TARGET_HIT | 5 | 147.19 | 1.4719 | 129.25 | 1.2925 |
| 12 | c535 | 2025-11-23T23:00:00Z | 2802.19 | 100.00 | c538 | 2025-11-24T02:00:00Z | 2840.60 | TARGET_HIT | 3 | 137.07 | 1.3707 | 119.12 | 1.1912 |
| 13 | c545 | 2025-11-24T09:00:00Z | 2797.61 | 100.00 | c550 | 2025-11-24T14:00:00Z | 2832.31 | TARGET_HIT | 5 | 124.03 | 1.2403 | 106.09 | 1.0609 |
| 14 | c704 | 2025-12-01T00:00:00Z | 2836.78 | 100.00 | c719 | 2025-12-01T15:00:00Z | 2745.78 | STOP_ATR | 15 | -320.79 | -3.2079 | -338.73 | -3.3873 |
| 15 | c720 | 2025-12-01T16:00:00Z | 2731.97 | 100.00 | c725 | 2025-12-01T21:00:00Z | 2791.64 | TARGET_HIT | 5 | 218.41 | 2.1841 | 200.47 | 2.0047 |
| 16 | c726 | 2025-12-01T22:00:00Z | 2797.15 | 100.00 | c741 | 2025-12-02T13:00:00Z | 2844.49 | TARGET_HIT | 15 | 169.24 | 1.6924 | 151.30 | 1.5130 |
| 17 | c742 | 2025-12-02T14:00:00Z | 2895.00 | 100.00 | c743 | 2025-12-02T15:00:00Z | 3006.22 | TARGET_HIT | 1 | 384.18 | 3.8418 | 366.23 | 3.6623 |
| 18 | c818 | 2025-12-05T18:00:00Z | 3007.40 | 100.00 | c838 | 2025-12-06T14:00:00Z | 3055.23 | TARGET_HIT | 20 | 159.04 | 1.5904 | 141.09 | 1.4109 |
| 19 | c862 | 2025-12-07T14:00:00Z | 2942.75 | 100.00 | c863 | 2025-12-07T15:00:00Z | 3026.96 | TARGET_HIT | 1 | 286.16 | 2.8616 | 268.21 | 2.6821 |
| 20 | c864 | 2025-12-07T16:00:00Z | 3040.05 | 100.00 | c865 | 2025-12-07T17:00:00Z | 3113.05 | TARGET_HIT | 1 | 240.13 | 2.4013 | 222.18 | 2.2218 |
| 21 | c870 | 2025-12-07T22:00:00Z | 3033.21 | 100.00 | c873 | 2025-12-08T01:00:00Z | 3098.22 | TARGET_HIT | 3 | 214.33 | 2.1433 | 196.38 | 1.9638 |
| 22 | c983 | 2025-12-12T15:00:00Z | 3071.22 | 100.00 | c1000 | 2025-12-13T08:00:00Z | 3116.27 | TARGET_HIT | 17 | 146.68 | 1.4668 | 128.74 | 1.2874 |
| 23 | c1001 | 2025-12-13T09:00:00Z | 3118.19 | 100.00 | c1049 | 2025-12-15T09:00:00Z | 3153.50 | TARGET_HIT | 48 | 113.24 | 1.1324 | 95.29 | 0.9529 |
| 24 | c1054 | 2025-12-15T14:00:00Z | 3049.01 | 100.00 | c1057 | 2025-12-15T17:00:00Z | 2937.56 | STOP_ATR | 3 | -365.53 | -3.6553 | -383.48 | -3.8348 |
| 25 | c1058 | 2025-12-15T18:00:00Z | 2938.12 | 100.00 | c1102 | 2025-12-17T14:00:00Z | 2995.66 | TARGET_HIT | 44 | 195.84 | 1.9584 | 177.89 | 1.7789 |
| 26 | c1103 | 2025-12-17T15:00:00Z | 2904.87 | 100.00 | c1125 | 2025-12-18T13:00:00Z | 2964.04 | TARGET_HIT | 22 | 203.69 | 2.0369 | 185.75 | 1.8575 |
| 27 | c1126 | 2025-12-18T14:00:00Z | 2950.44 | 100.00 | c1130 | 2025-12-18T18:00:00Z | 2827.75 | STOP_ATR | 4 | -415.84 | -4.1584 | -433.78 | -4.3378 |
| 28 | c1131 | 2025-12-18T19:00:00Z | 2782.20 | 100.00 | c1133 | 2025-12-18T21:00:00Z | 2829.94 | TARGET_HIT | 2 | 171.59 | 1.7159 | 153.64 | 1.5364 |
| 29 | c1134 | 2025-12-18T22:00:00Z | 2829.64 | 100.00 | c1139 | 2025-12-19T03:00:00Z | 2908.82 | TARGET_HIT | 5 | 279.82 | 2.7982 | 261.88 | 2.6188 |
| 30 | c1245 | 2025-12-23T13:00:00Z | 2941.91 | 100.00 | c1310 | 2025-12-26T06:00:00Z | 2976.54 | TARGET_HIT | 65 | 117.71 | 1.1771 | 99.77 | 0.9977 |
| 31 | c1318 | 2025-12-26T14:00:00Z | 2917.48 | 100.00 | c1374 | 2025-12-28T22:00:00Z | 2950.28 | TARGET_HIT | 56 | 112.43 | 1.1243 | 94.48 | 0.9448 |
| 32 | c1622 | 2026-01-08T06:00:00Z | 3105.34 | 100.00 | c1714 | 2026-01-12T02:00:00Z | 3157.70 | TARGET_HIT | 92 | 168.61 | 1.6861 | 150.67 | 1.5067 |
| 33 | c1823 | 2026-01-16T15:00:00Z | 3264.51 | 100.00 | c1843 | 2026-01-17T11:00:00Z | 3302.51 | TARGET_HIT | 20 | 116.40 | 1.1640 | 98.46 | 0.9846 |
| 34 | c1880 | 2026-01-19T00:00:00Z | 3212.46 | 100.00 | c1912 | 2026-01-20T08:00:00Z | 3106.87 | STOP_ATR | 32 | -328.69 | -3.2869 | -346.64 | -3.4664 |
| 35 | c1913 | 2026-01-20T09:00:00Z | 3094.36 | 100.00 | c1921 | 2026-01-20T17:00:00Z | 2999.80 | STOP_ATR | 8 | -305.59 | -3.0559 | -323.53 | -3.2353 |
| 36 | c1922 | 2026-01-20T18:00:00Z | 2992.02 | 100.00 | c1944 | 2026-01-21T16:00:00Z | 2891.87 | STOP_ATR | 22 | -334.72 | -3.3472 | -352.67 | -3.5267 |
| 37 | c1945 | 2026-01-21T17:00:00Z | 2904.01 | 100.00 | c1947 | 2026-01-21T19:00:00Z | 3055.45 | TARGET_HIT | 2 | 521.49 | 5.2149 | 503.54 | 5.0354 |
| 38 | c1948 | 2026-01-21T20:00:00Z | 3032.09 | 100.00 | c1966 | 2026-01-22T14:00:00Z | 2940.88 | STOP_ATR | 18 | -300.82 | -3.0082 | -318.76 | -3.1876 |
| 39 | c1967 | 2026-01-22T15:00:00Z | 2942.24 | 100.00 | c1980 | 2026-01-23T04:00:00Z | 2978.10 | TARGET_HIT | 13 | 121.88 | 1.2188 | 103.93 | 1.0393 |
| 40 | c1981 | 2026-01-23T05:00:00Z | 2968.64 | 100.00 | c2042 | 2026-01-25T18:00:00Z | 2848.12 | STOP_ATR | 61 | -405.98 | -4.0598 | -423.92 | -4.2392 |
| 41 | c2043 | 2026-01-25T19:00:00Z | 2813.00 | 100.00 | c2049 | 2026-01-26T01:00:00Z | 2882.65 | TARGET_HIT | 6 | 247.60 | 2.4760 | 229.65 | 2.2965 |
| 42 | c2050 | 2026-01-26T02:00:00Z | 2865.97 | 100.00 | c2055 | 2026-01-26T07:00:00Z | 2904.26 | TARGET_HIT | 5 | 133.60 | 1.3360 | 115.66 | 1.1566 |
| 43 | c2056 | 2026-01-26T08:00:00Z | 2912.29 | 100.00 | c2074 | 2026-01-27T02:00:00Z | 2945.21 | TARGET_HIT | 18 | 113.04 | 1.1304 | 95.09 | 0.9509 |
| 44 | c2081 | 2026-01-27T09:00:00Z | 2908.01 | 100.00 | c2088 | 2026-01-27T16:00:00Z | 2990.78 | TARGET_HIT | 7 | 284.63 | 2.8463 | 266.68 | 2.6668 |
| 45 | c2134 | 2026-01-29T14:00:00Z | 2876.45 | 100.00 | c2138 | 2026-01-29T18:00:00Z | 2764.14 | STOP_ATR | 4 | -390.45 | -3.9045 | -408.39 | -4.0839 |
| 46 | c2139 | 2026-01-29T19:00:00Z | 2797.50 | 100.00 | c2164 | 2026-01-30T20:00:00Z | 2680.61 | STOP_ATR | 25 | -417.84 | -4.1784 | -435.78 | -4.3578 |
| 47 | c2165 | 2026-01-30T21:00:00Z | 2704.72 | 100.00 | c2182 | 2026-01-31T14:00:00Z | 2538.91 | STOP_ATR | 17 | -613.04 | -6.1304 | -630.99 | -6.3099 |
| 48 | c2183 | 2026-01-31T15:00:00Z | 2534.34 | 100.00 | c2185 | 2026-01-31T17:00:00Z | 2403.05 | STOP_ATR | 2 | -518.04 | -5.1804 | -535.99 | -5.3599 |
| 49 | c2197 | 2026-02-01T05:00:00Z | 2430.91 | 100.00 | c2208 | 2026-02-01T16:00:00Z | 2304.40 | STOP_ATR | 11 | -520.42 | -5.2042 | -538.37 | -5.3837 |
| 50 | c2209 | 2026-02-01T17:00:00Z | 2314.63 | 100.00 | c2210 | 2026-02-01T18:00:00Z | 2351.20 | TARGET_HIT | 1 | 158.00 | 1.5800 | 140.05 | 1.4005 |
| 51 | c2211 | 2026-02-01T19:00:00Z | 2320.62 | 100.00 | c2231 | 2026-02-02T15:00:00Z | 2372.66 | TARGET_HIT | 20 | 224.25 | 2.2425 | 206.30 | 2.0630 |
| 52 | c2232 | 2026-02-02T16:00:00Z | 2358.99 | 100.00 | c2254 | 2026-02-03T14:00:00Z | 2257.17 | STOP_ATR | 22 | -431.63 | -4.3163 | -449.57 | -4.4957 |
| 53 | c2255 | 2026-02-03T15:00:00Z | 2303.32 | 100.00 | c2258 | 2026-02-03T18:00:00Z | 2120.66 | STOP_ATR | 3 | -793.03 | -7.9303 | -810.98 | -8.1098 |
| 54 | c2259 | 2026-02-03T19:00:00Z | 2205.75 | 100.00 | c2260 | 2026-02-03T20:00:00Z | 2299.56 | TARGET_HIT | 1 | 425.30 | 4.2530 | 407.35 | 4.0735 |
| 55 | c2261 | 2026-02-03T21:00:00Z | 2283.99 | 100.00 | c2278 | 2026-02-04T14:00:00Z | 2172.06 | STOP_ATR | 17 | -490.06 | -4.9006 | -508.01 | -5.0801 |
| 56 | c2279 | 2026-02-04T15:00:00Z | 2151.96 | 100.00 | c2283 | 2026-02-04T19:00:00Z | 2188.46 | TARGET_HIT | 4 | 169.61 | 1.6961 | 151.67 | 1.5167 |
| 57 | c2284 | 2026-02-04T20:00:00Z | 2172.25 | 100.00 | c2303 | 2026-02-05T15:00:00Z | 1961.00 | STOP_ATR | 19 | -972.49 | -9.7249 | -990.44 | -9.9044 |
| 58 | c2304 | 2026-02-05T16:00:00Z | 1998.70 | 100.00 | c2311 | 2026-02-05T23:00:00Z | 1826.71 | STOP_ATR | 7 | -860.51 | -8.6051 | -878.46 | -8.7846 |
| 59 | c2312 | 2026-02-06T00:00:00Z | 1870.90 | 100.00 | c2313 | 2026-02-06T01:00:00Z | 1932.10 | TARGET_HIT | 1 | 327.12 | 3.2712 | 309.17 | 3.0917 |
| 60 | c2314 | 2026-02-06T02:00:00Z | 1907.60 | 100.00 | c2326 | 2026-02-06T14:00:00Z | 1979.00 | TARGET_HIT | 12 | 374.29 | 3.7429 | 356.35 | 3.5635 |
| 61 | c2327 | 2026-02-06T15:00:00Z | 1980.66 | 100.00 | c2328 | 2026-02-06T16:00:00Z | 2036.31 | TARGET_HIT | 1 | 280.97 | 2.8097 | 263.02 | 2.6302 |
| 62 | c2329 | 2026-02-06T17:00:00Z | 2067.41 | 100.00 | c2368 | 2026-02-08T08:00:00Z | 2115.80 | TARGET_HIT | 39 | 234.06 | 2.3406 | 216.11 | 2.1611 |
| 63 | c2369 | 2026-02-08T09:00:00Z | 2100.40 | 100.00 | c2371 | 2026-02-08T11:00:00Z | 2132.15 | TARGET_HIT | 2 | 151.16 | 1.5116 | 133.21 | 1.3321 |
| 64 | c2372 | 2026-02-08T12:00:00Z | 2131.43 | 100.00 | c2392 | 2026-02-09T08:00:00Z | 2050.04 | STOP_ATR | 20 | -381.86 | -3.8186 | -399.80 | -3.9980 |
| 65 | c2394 | 2026-02-09T10:00:00Z | 2022.76 | 100.00 | c2399 | 2026-02-09T15:00:00Z | 2061.70 | TARGET_HIT | 5 | 192.51 | 1.9251 | 174.56 | 1.7456 |
| 66 | c2414 | 2026-02-10T06:00:00Z | 2009.40 | 100.00 | c2425 | 2026-02-10T17:00:00Z | 2040.51 | TARGET_HIT | 11 | 154.82 | 1.5482 | 136.88 | 1.3688 |
| 67 | c2426 | 2026-02-10T18:00:00Z | 2009.36 | 100.00 | c2441 | 2026-02-11T09:00:00Z | 1946.96 | STOP_ATR | 15 | -310.55 | -3.1055 | -328.49 | -3.2849 |
| 68 | c2442 | 2026-02-11T10:00:00Z | 1939.53 | 100.00 | c2453 | 2026-02-11T21:00:00Z | 1970.34 | TARGET_HIT | 11 | 158.85 | 1.5885 | 140.91 | 1.4091 |
| 69 | c2454 | 2026-02-11T22:00:00Z | 1951.29 | 100.00 | c2462 | 2026-02-12T06:00:00Z | 1975.19 | TARGET_HIT | 8 | 122.48 | 1.2248 | 104.54 | 1.0454 |
| 70 | c2463 | 2026-02-12T07:00:00Z | 1967.89 | 100.00 | c2466 | 2026-02-12T10:00:00Z | 1994.00 | TARGET_HIT | 3 | 132.68 | 1.3268 | 114.73 | 1.1473 |
| 71 | c2467 | 2026-02-12T11:00:00Z | 1989.02 | 100.00 | c2472 | 2026-02-12T16:00:00Z | 1908.92 | STOP_ATR | 5 | -402.71 | -4.0271 | -420.66 | -4.2066 |
| 72 | c2473 | 2026-02-12T17:00:00Z | 1910.51 | 100.00 | c2478 | 2026-02-12T22:00:00Z | 1943.00 | TARGET_HIT | 5 | 170.06 | 1.7006 | 152.11 | 1.5211 |
| 73 | c2479 | 2026-02-12T23:00:00Z | 1947.94 | 100.00 | c2493 | 2026-02-13T13:00:00Z | 1970.57 | TARGET_HIT | 14 | 116.17 | 1.1617 | 98.23 | 0.9823 |
| 74 | c2546 | 2026-02-15T18:00:00Z | 1959.77 | 100.00 | c2561 | 2026-02-16T09:00:00Z | 1987.74 | TARGET_HIT | 15 | 142.72 | 1.4272 | 124.77 | 1.2477 |
| 75 | c2567 | 2026-02-16T15:00:00Z | 1956.61 | 100.00 | c2569 | 2026-02-16T17:00:00Z | 1978.91 | TARGET_HIT | 2 | 113.97 | 1.1397 | 96.03 | 0.9603 |
| 76 | c2586 | 2026-02-17T10:00:00Z | 1967.02 | 100.00 | c2589 | 2026-02-17T13:00:00Z | 1990.55 | TARGET_HIT | 3 | 119.62 | 1.1962 | 101.68 | 1.0168 |
| 77 | c2590 | 2026-02-17T14:00:00Z | 1948.61 | 100.00 | c2592 | 2026-02-17T16:00:00Z | 1980.51 | TARGET_HIT | 2 | 163.71 | 1.6371 | 145.76 | 1.4576 |
| 78 | c2593 | 2026-02-17T17:00:00Z | 1966.41 | 100.00 | c2594 | 2026-02-17T18:00:00Z | 1998.67 | TARGET_HIT | 1 | 164.06 | 1.6406 | 146.11 | 1.4611 |
| 79 | c2618 | 2026-02-18T18:00:00Z | 1952.78 | 100.00 | c2630 | 2026-02-19T06:00:00Z | 1983.10 | TARGET_HIT | 12 | 155.27 | 1.5527 | 137.32 | 1.3732 |
| 80 | c2633 | 2026-02-19T09:00:00Z | 1963.90 | 100.00 | c2686 | 2026-02-21T14:00:00Z | 1987.40 | TARGET_HIT | 53 | 119.66 | 1.1966 | 101.71 | 1.0171 |
| 81 | c2713 | 2026-02-22T17:00:00Z | 1940.44 | 100.00 | c2721 | 2026-02-23T01:00:00Z | 1856.54 | STOP_ATR | 8 | -432.38 | -4.3238 | -450.32 | -4.5032 |
| 82 | c2722 | 2026-02-23T02:00:00Z | 1863.30 | 100.00 | c2727 | 2026-02-23T07:00:00Z | 1885.26 | TARGET_HIT | 5 | 117.86 | 1.1786 | 99.91 | 0.9991 |
| 83 | c2728 | 2026-02-23T08:00:00Z | 1880.56 | 100.00 | c2729 | 2026-02-23T09:00:00Z | 1918.01 | TARGET_HIT | 1 | 199.14 | 1.9914 | 181.20 | 1.8120 |
| 84 | c2730 | 2026-02-23T10:00:00Z | 1913.75 | 100.00 | c2745 | 2026-02-24T01:00:00Z | 1840.65 | STOP_ATR | 15 | -381.97 | -3.8197 | -399.92 | -3.9992 |
| 85 | c2746 | 2026-02-24T02:00:00Z | 1843.56 | 100.00 | c2769 | 2026-02-25T01:00:00Z | 1918.35 | TARGET_HIT | 23 | 405.68 | 4.0568 | 387.74 | 3.8774 |
| 86 | c2770 | 2026-02-25T02:00:00Z | 1920.86 | 100.00 | c2780 | 2026-02-25T12:00:00Z | 1953.55 | TARGET_HIT | 10 | 170.18 | 1.7018 | 152.24 | 1.5224 |
| 87 | c2846 | 2026-02-28T06:00:00Z | 1842.86 | 100.00 | c2847 | 2026-02-28T07:00:00Z | 1866.72 | TARGET_HIT | 1 | 129.47 | 1.2947 | 111.53 | 1.1153 |
| 88 | c2848 | 2026-02-28T08:00:00Z | 1852.64 | 100.00 | c2853 | 2026-02-28T13:00:00Z | 1905.69 | TARGET_HIT | 5 | 286.35 | 2.8635 | 268.40 | 2.6840 |
| 89 | c2854 | 2026-02-28T14:00:00Z | 1887.81 | 100.00 | c2858 | 2026-02-28T18:00:00Z | 1936.02 | TARGET_HIT | 4 | 255.38 | 2.5538 | 237.43 | 2.3743 |
| 90 | c2884 | 2026-03-01T20:00:00Z | 1913.92 | 100.00 | c2887 | 2026-03-01T23:00:00Z | 1939.68 | TARGET_HIT | 3 | 134.59 | 1.3459 | 116.65 | 1.1665 |
| 91 | c2900 | 2026-03-02T12:00:00Z | 1938.50 | 100.00 | c2902 | 2026-03-02T14:00:00Z | 1979.75 | TARGET_HIT | 2 | 212.79 | 2.1279 | 194.85 | 1.9485 |
| 92 | c2998 | 2026-03-06T14:00:00Z | 1981.66 | 100.00 | c3061 | 2026-03-09T05:00:00Z | 2011.04 | TARGET_HIT | 63 | 148.26 | 1.4826 | 130.31 | 1.3031 |
| 93 | c3062 | 2026-03-09T06:00:00Z | 1985.15 | 100.00 | c3069 | 2026-03-09T13:00:00Z | 2017.86 | TARGET_HIT | 7 | 164.77 | 1.6477 | 146.83 | 1.4683 |
| 94 | c3074 | 2026-03-09T18:00:00Z | 2011.84 | 100.00 | c3082 | 2026-03-10T02:00:00Z | 2042.31 | TARGET_HIT | 8 | 151.45 | 1.5145 | 133.51 | 1.3351 |
| 95 | c3109 | 2026-03-11T05:00:00Z | 2014.64 | 100.00 | c3117 | 2026-03-11T13:00:00Z | 2050.99 | TARGET_HIT | 8 | 180.43 | 1.8043 | 162.48 | 1.6248 |
| 96 | c3284 | 2026-03-18T12:00:00Z | 2237.51 | 100.00 | c3303 | 2026-03-19T07:00:00Z | 2166.68 | STOP_ATR | 19 | -316.56 | -3.1656 | -334.50 | -3.3450 |
| 97 | c3304 | 2026-03-19T08:00:00Z | 2160.63 | 100.00 | c3305 | 2026-03-19T09:00:00Z | 2189.54 | TARGET_HIT | 1 | 133.80 | 1.3380 | 115.86 | 1.1586 |
| 98 | c3306 | 2026-03-19T10:00:00Z | 2172.73 | 100.00 | c3367 | 2026-03-21T23:00:00Z | 2084.70 | STOP_ATR | 61 | -405.16 | -4.0516 | -423.11 | -4.2311 |
| 99 | c3368 | 2026-03-22T00:00:00Z | 2087.55 | 100.00 | c3371 | 2026-03-22T03:00:00Z | 2113.84 | TARGET_HIT | 3 | 125.94 | 1.2594 | 107.99 | 1.0799 |
| 100 | c3372 | 2026-03-22T04:00:00Z | 2119.24 | 100.00 | c3389 | 2026-03-22T21:00:00Z | 2045.97 | STOP_ATR | 17 | -345.74 | -3.4574 | -363.68 | -3.6368 |
| 101 | c3390 | 2026-03-22T22:00:00Z | 2062.74 | 100.00 | c3403 | 2026-03-23T11:00:00Z | 2134.92 | TARGET_HIT | 13 | 349.92 | 3.4992 | 331.98 | 3.3198 |
| 102 | c3433 | 2026-03-24T17:00:00Z | 2109.58 | 100.00 | c3436 | 2026-03-24T20:00:00Z | 2148.82 | TARGET_HIT | 3 | 186.01 | 1.8601 | 168.06 | 1.6806 |
| 103 | c3469 | 2026-03-26T05:00:00Z | 2120.10 | 100.00 | c3481 | 2026-03-26T17:00:00Z | 2049.45 | STOP_ATR | 12 | -333.24 | -3.3324 | -351.19 | -3.5119 |
| 104 | c3482 | 2026-03-26T18:00:00Z | 2047.07 | 100.00 | c3489 | 2026-03-27T01:00:00Z | 2074.26 | TARGET_HIT | 7 | 132.82 | 1.3282 | 114.88 | 1.1488 |
| 105 | c3490 | 2026-03-27T02:00:00Z | 2068.02 | 100.00 | c3498 | 2026-03-27T10:00:00Z | 1991.27 | STOP_ATR | 8 | -371.13 | -3.7113 | -389.07 | -3.8907 |
| 106 | c3499 | 2026-03-27T11:00:00Z | 1991.53 | 100.00 | c3525 | 2026-03-28T13:00:00Z | 2026.59 | TARGET_HIT | 26 | 176.05 | 1.7605 | 158.10 | 1.5810 |
| 107 | c3526 | 2026-03-28T14:00:00Z | 2020.91 | 100.00 | c3564 | 2026-03-30T04:00:00Z | 2048.55 | TARGET_HIT | 38 | 136.77 | 1.3677 | 118.82 | 1.1882 |
| 108 | c3565 | 2026-03-30T05:00:00Z | 2047.91 | 100.00 | c3571 | 2026-03-30T11:00:00Z | 2071.55 | TARGET_HIT | 6 | 115.43 | 1.1543 | 97.49 | 0.9749 |
| 109 | c3577 | 2026-03-30T17:00:00Z | 2041.86 | 100.00 | c3585 | 2026-03-31T01:00:00Z | 2073.22 | TARGET_HIT | 8 | 153.59 | 1.5359 | 135.64 | 1.3564 |
| 110 | c3592 | 2026-03-31T08:00:00Z | 2039.87 | 100.00 | c3597 | 2026-03-31T13:00:00Z | 2075.07 | TARGET_HIT | 5 | 172.56 | 1.7256 | 154.61 | 1.5461 |
| 111 | c3598 | 2026-03-31T14:00:00Z | 2045.90 | 100.00 | c3600 | 2026-03-31T16:00:00Z | 2091.86 | TARGET_HIT | 2 | 224.64 | 2.2464 | 206.70 | 2.0670 |
| 112 | c3643 | 2026-04-02T11:00:00Z | 2033.20 | 100.00 | c3646 | 2026-04-02T14:00:00Z | 2063.77 | TARGET_HIT | 3 | 150.35 | 1.5035 | 132.41 | 1.3241 |
| 113 | c3716 | 2026-04-05T12:00:00Z | 2028.60 | 100.00 | c3719 | 2026-04-05T15:00:00Z | 2053.84 | TARGET_HIT | 3 | 124.42 | 1.2442 | 106.47 | 1.0647 |
| 114 | c3882 | 2026-04-12T10:00:00Z | 2201.73 | 100.00 | c3910 | 2026-04-13T14:00:00Z | 2234.09 | TARGET_HIT | 28 | 146.98 | 1.4698 | 129.03 | 1.2903 |
| 115 | c4047 | 2026-04-19T07:00:00Z | 2316.10 | 100.00 | c4114 | 2026-04-22T02:00:00Z | 2370.48 | TARGET_HIT | 67 | 234.79 | 2.3479 | 216.84 | 2.1684 |
| 116 | c4247 | 2026-04-27T15:00:00Z | 2275.08 | 100.00 | c4255 | 2026-04-27T23:00:00Z | 2303.74 | TARGET_HIT | 8 | 125.97 | 1.2597 | 108.03 | 1.0803 |
| 117 | c4258 | 2026-04-28T02:00:00Z | 2288.88 | 100.00 | c4284 | 2026-04-29T04:00:00Z | 2327.26 | TARGET_HIT | 26 | 167.68 | 1.6768 | 149.73 | 1.4973 |
| 118 | c4295 | 2026-04-29T15:00:00Z | 2272.88 | 100.00 | c4340 | 2026-05-01T12:00:00Z | 2301.03 | TARGET_HIT | 45 | 123.85 | 1.2385 | 105.90 | 1.0590 |
| 119 | c4348 | 2026-05-01T20:00:00Z | 2284.78 | 100.00 | c4371 | 2026-05-02T19:00:00Z | 2311.50 | TARGET_HIT | 23 | 116.95 | 1.1695 | 99.00 | 0.9900 |
| 120 | c4472 | 2026-05-07T00:00:00Z | 2329.91 | 100.00 | c4561 | 2026-05-10T17:00:00Z | 2364.09 | TARGET_HIT | 89 | 146.70 | 1.4670 | 128.75 | 1.2875 |
| 121 | c4564 | 2026-05-10T20:00:00Z | 2328.72 | 100.00 | c4566 | 2026-05-10T22:00:00Z | 2374.17 | TARGET_HIT | 2 | 195.17 | 1.9517 | 177.22 | 1.7722 |
| 122 | c4571 | 2026-05-11T03:00:00Z | 2330.53 | 100.00 | c4631 | 2026-05-13T15:00:00Z | 2236.68 | STOP_ATR | 60 | -402.70 | -4.0270 | -420.64 | -4.2064 |
| 123 | c4632 | 2026-05-13T16:00:00Z | 2250.91 | 100.00 | c4654 | 2026-05-14T14:00:00Z | 2286.80 | TARGET_HIT | 22 | 159.45 | 1.5945 | 141.50 | 1.4150 |
| 124 | c4655 | 2026-05-14T15:00:00Z | 2298.39 | 100.00 | c4677 | 2026-05-15T13:00:00Z | 2213.87 | STOP_ATR | 22 | -367.74 | -3.6774 | -385.68 | -3.8568 |
| 125 | c4678 | 2026-05-15T14:00:00Z | 2213.31 | 100.00 | c4735 | 2026-05-17T23:00:00Z | 2130.75 | STOP_ATR | 57 | -373.02 | -3.7302 | -390.96 | -3.9096 |
| 126 | c4736 | 2026-05-18T00:00:00Z | 2115.59 | 100.00 | c4748 | 2026-05-18T12:00:00Z | 2151.15 | TARGET_HIT | 12 | 168.09 | 1.6809 | 150.14 | 1.5014 |
| 127 | c4749 | 2026-05-18T13:00:00Z | 2130.98 | 100.00 | c4845 | 2026-05-22T13:00:00Z | 2130.12 | TIME_STOP | 96 | -4.04 | -0.0404 | -21.98 | -0.2198 |
| 128 | c4850 | 2026-05-22T18:00:00Z | 2100.14 | 100.00 | c4863 | 2026-05-23T07:00:00Z | 2028.79 | STOP_ATR | 13 | -339.74 | -3.3974 | -357.69 | -3.5769 |
| 129 | c4864 | 2026-05-23T08:00:00Z | 2030.56 | 100.00 | c4870 | 2026-05-23T14:00:00Z | 2061.30 | TARGET_HIT | 6 | 151.39 | 1.5139 | 133.44 | 1.3344 |
| 130 | c4871 | 2026-05-23T15:00:00Z | 2060.23 | 100.00 | c4876 | 2026-05-23T20:00:00Z | 2146.20 | TARGET_HIT | 5 | 417.28 | 4.1728 | 399.34 | 3.9934 |
| 131 | c4894 | 2026-05-24T14:00:00Z | 2098.34 | 100.00 | c4918 | 2026-05-25T14:00:00Z | 2128.53 | TARGET_HIT | 24 | 143.88 | 1.4388 | 125.93 | 1.2593 |
| 132 | c4928 | 2026-05-26T00:00:00Z | 2097.67 | 100.00 | c4938 | 2026-05-26T10:00:00Z | 2127.59 | TARGET_HIT | 10 | 142.63 | 1.4263 | 124.69 | 1.2469 |
| 133 | c4943 | 2026-05-26T15:00:00Z | 2087.61 | 100.00 | c4973 | 2026-05-27T21:00:00Z | 2021.43 | STOP_ATR | 30 | -317.01 | -3.1701 | -334.96 | -3.3496 |
| 134 | c4974 | 2026-05-27T22:00:00Z | 2025.78 | 100.00 | c5070 | 2026-05-31T22:00:00Z | 2012.58 | TIME_STOP | 96 | -65.16 | -0.6516 | -83.11 | -0.8311 |
| 135 | c5078 | 2026-06-01T06:00:00Z | 1987.97 | 100.00 | c5111 | 2026-06-02T15:00:00Z | 1915.11 | STOP_ATR | 33 | -366.50 | -3.6650 | -384.45 | -3.8445 |
| 136 | c5112 | 2026-06-02T16:00:00Z | 1920.73 | 100.00 | c5122 | 2026-06-03T02:00:00Z | 1854.24 | STOP_ATR | 10 | -346.17 | -3.4617 | -364.12 | -3.6412 |
| 137 | c5123 | 2026-06-03T03:00:00Z | 1828.18 | 100.00 | c5124 | 2026-06-03T04:00:00Z | 1850.70 | TARGET_HIT | 1 | 123.18 | 1.2318 | 105.24 | 1.0524 |
| 138 | c5125 | 2026-06-03T05:00:00Z | 1873.47 | 100.00 | c5139 | 2026-06-03T19:00:00Z | 1803.53 | STOP_ATR | 14 | -373.32 | -3.7332 | -391.26 | -3.9126 |
| 139 | c5140 | 2026-06-03T20:00:00Z | 1781.37 | 100.00 | c5141 | 2026-06-03T21:00:00Z | 1850.28 | TARGET_HIT | 1 | 386.84 | 3.8684 | 368.89 | 3.6889 |
| 140 | c5142 | 2026-06-03T22:00:00Z | 1829.00 | 100.00 | c5154 | 2026-06-04T10:00:00Z | 1737.12 | STOP_ATR | 12 | -502.35 | -5.0235 | -520.30 | -5.2030 |
| 141 | c5155 | 2026-06-04T11:00:00Z | 1751.77 | 100.00 | c5156 | 2026-06-04T12:00:00Z | 1778.03 | TARGET_HIT | 1 | 149.91 | 1.4991 | 131.96 | 1.3196 |
| 142 | c5157 | 2026-06-04T13:00:00Z | 1785.72 | 100.00 | c5173 | 2026-06-05T05:00:00Z | 1684.36 | STOP_ATR | 16 | -567.61 | -5.6761 | -585.56 | -5.8556 |
| 143 | c5174 | 2026-06-05T06:00:00Z | 1656.50 | 100.00 | c5177 | 2026-06-05T09:00:00Z | 1682.72 | TARGET_HIT | 3 | 158.29 | 1.5829 | 140.34 | 1.4034 |
| 144 | c5178 | 2026-06-05T10:00:00Z | 1676.66 | 100.00 | c5183 | 2026-06-05T15:00:00Z | 1582.99 | STOP_ATR | 5 | -558.67 | -5.5867 | -576.62 | -5.7662 |
| 145 | c5184 | 2026-06-05T16:00:00Z | 1608.40 | 100.00 | c5196 | 2026-06-06T04:00:00Z | 1522.34 | STOP_ATR | 12 | -535.07 | -5.3507 | -553.01 | -5.5301 |
| 146 | c5197 | 2026-06-06T05:00:00Z | 1566.57 | 100.00 | c5219 | 2026-06-07T03:00:00Z | 1594.88 | TARGET_HIT | 22 | 180.71 | 1.8071 | 162.77 | 1.6277 |
| 147 | c5220 | 2026-06-07T04:00:00Z | 1596.81 | 100.00 | c5223 | 2026-06-07T07:00:00Z | 1615.38 | TARGET_HIT | 3 | 116.29 | 1.1629 | 98.35 | 0.9835 |
| 148 | c5224 | 2026-06-07T08:00:00Z | 1641.62 | 100.00 | c5238 | 2026-06-07T22:00:00Z | 1672.59 | TARGET_HIT | 14 | 188.66 | 1.8866 | 170.71 | 1.7071 |
| 149 | c5278 | 2026-06-09T14:00:00Z | 1645.99 | 100.00 | c5323 | 2026-06-11T11:00:00Z | 1666.79 | TARGET_HIT | 45 | 126.37 | 1.2637 | 108.42 | 1.0842 |
| 150 | c5324 | 2026-06-11T12:00:00Z | 1651.55 | 100.00 | c5329 | 2026-06-11T17:00:00Z | 1688.80 | TARGET_HIT | 5 | 225.55 | 2.2555 | 207.60 | 2.0760 |
| 151 | c5475 | 2026-06-17T19:00:00Z | 1734.78 | 100.00 | c5481 | 2026-06-18T01:00:00Z | 1755.05 | TARGET_HIT | 6 | 116.84 | 1.1684 | 98.90 | 0.9890 |
| 152 | c5483 | 2026-06-18T03:00:00Z | 1744.24 | 100.00 | c5495 | 2026-06-18T15:00:00Z | 1682.34 | STOP_ATR | 12 | -354.88 | -3.5488 | -372.83 | -3.7283 |
| 153 | c5496 | 2026-06-18T16:00:00Z | 1686.99 | 100.00 | c5500 | 2026-06-18T20:00:00Z | 1710.58 | TARGET_HIT | 4 | 139.83 | 1.3983 | 121.89 | 1.2189 |
| 154 | c5501 | 2026-06-18T21:00:00Z | 1708.38 | 100.00 | c5534 | 2026-06-20T06:00:00Z | 1727.77 | TARGET_HIT | 33 | 113.50 | 1.1350 | 95.55 | 0.9555 |
| 155 | c5541 | 2026-06-20T13:00:00Z | 1717.46 | 100.00 | c5543 | 2026-06-20T15:00:00Z | 1740.71 | TARGET_HIT | 2 | 135.37 | 1.3537 | 117.43 | 1.1743 |
| 156 | c5573 | 2026-06-21T21:00:00Z | 1718.51 | 100.00 | c5577 | 2026-06-22T01:00:00Z | 1743.81 | TARGET_HIT | 4 | 147.22 | 1.4722 | 129.27 | 1.2927 |
| 157 | c5606 | 2026-06-23T06:00:00Z | 1692.28 | 100.00 | c5639 | 2026-06-24T15:00:00Z | 1618.33 | STOP_ATR | 33 | -436.98 | -4.3698 | -454.93 | -4.5493 |
| 158 | c5640 | 2026-06-24T16:00:00Z | 1589.83 | 100.00 | c5644 | 2026-06-24T20:00:00Z | 1613.71 | TARGET_HIT | 4 | 150.20 | 1.5020 | 132.26 | 1.3226 |
| 159 | c5645 | 2026-06-24T21:00:00Z | 1621.18 | 100.00 | c5653 | 2026-06-25T05:00:00Z | 1645.81 | TARGET_HIT | 8 | 151.93 | 1.5193 | 133.98 | 1.3398 |
| 160 | c5654 | 2026-06-25T06:00:00Z | 1653.85 | 100.00 | c5661 | 2026-06-25T13:00:00Z | 1538.06 | STOP_ATR | 7 | -700.12 | -7.0012 | -718.07 | -7.1807 |
| 161 | c5662 | 2026-06-25T14:00:00Z | 1568.34 | 100.00 | c5709 | 2026-06-27T13:00:00Z | 1592.17 | TARGET_HIT | 47 | 151.94 | 1.5194 | 134.00 | 1.3400 |
| 162 | c5739 | 2026-06-28T19:00:00Z | 1564.69 | 100.00 | c5747 | 2026-06-29T03:00:00Z | 1584.81 | TARGET_HIT | 8 | 128.59 | 1.2859 | 110.64 | 1.1064 |
| 163 | c5780 | 2026-06-30T12:00:00Z | 1552.91 | 100.00 | c5784 | 2026-06-30T16:00:00Z | 1572.56 | TARGET_HIT | 4 | 126.54 | 1.2654 | 108.59 | 1.0859 |
| 164 | c5963 | 2026-07-08T03:00:00Z | 1751.78 | 100.00 | c6010 | 2026-07-10T02:00:00Z | 1772.81 | TARGET_HIT | 47 | 120.05 | 1.2005 | 102.10 | 1.0210 |
| 165 | c6092 | 2026-07-13T12:00:00Z | 1772.29 | 100.00 | c6114 | 2026-07-14T10:00:00Z | 1800.15 | TARGET_HIT | 22 | 157.20 | 1.5720 | 139.25 | 1.3925 |
| 166 | c6181 | 2026-07-17T05:00:00Z | 1823.90 | 100.00 | c6194 | 2026-07-17T18:00:00Z | 1847.01 | TARGET_HIT | 13 | 126.71 | 1.2671 | 108.76 | 1.0876 |
| 167 | c6195 | 2026-07-17T19:00:00Z | 1843.92 | 100.00 | c6226 | 2026-07-19T02:00:00Z | 1871.42 | TARGET_HIT | 31 | 149.14 | 1.4914 | 131.19 | 1.3119 |
| 168 | c6254 | 2026-07-20T06:00:00Z | 1849.62 | 100.00 | c6259 | 2026-07-20T11:00:00Z | 1893.22 | TARGET_HIT | 5 | 235.72 | 2.3572 | 217.78 | 2.1778 |
| 169 | c6337 | 2026-07-23T17:00:00Z | 1878.42 | 100.00 | c6407 | 2026-07-26T15:00:00Z | 1914.49 | TARGET_HIT | 70 | 192.02 | 1.9202 | 174.08 | 1.7408 |
| 170 | c6525 | 2026-07-31T13:00:00Z | 1867.30 | 100.00 | c6581 | 2026-08-02T21:00:00Z | 1890.52 | TARGET_HIT | 56 | 124.35 | 1.2435 | 106.40 | 1.0640 |
| 171 | c6584 | 2026-08-03T00:00:00Z | 1873.83 | 100.00 | c6648 | 2026-08-05T16:00:00Z | 1895.81 | TARGET_HIT | 64 | 117.30 | 1.1730 | 99.35 | 0.9935 |
| 172 | c6766 | 2026-08-10T14:00:00Z | 1893.64 | 100.00 | c6811 | 2026-08-12T11:00:00Z | 1915.72 | TARGET_HIT | 45 | 116.60 | 1.1660 | 98.65 | 0.9865 |
| 173 | c6818 | 2026-08-12T18:00:00Z | 1885.62 | 100.00 | c6914 | 2026-08-16T18:00:00Z | 1885.59 | TIME_STOP | 96 | -0.16 | -0.0016 | -18.11 | -0.1811 |
| 174 | c7202 | 2026-08-28T18:00:00Z | 2428.86 | 100.00 | c7231 | 2026-08-29T23:00:00Z | 2457.51 | TARGET_HIT | 29 | 117.96 | 1.1796 | 100.01 | 1.0001 |
| 175 | c7255 | 2026-08-30T23:00:00Z | 2416.81 | 100.00 | c7264 | 2026-08-31T08:00:00Z | 2446.27 | TARGET_HIT | 9 | 121.90 | 1.2190 | 103.95 | 1.0395 |
| 176 | c7265 | 2026-08-31T09:00:00Z | 2446.53 | 100.00 | c7273 | 2026-08-31T17:00:00Z | 2475.31 | TARGET_HIT | 8 | 117.64 | 1.1764 | 99.69 | 0.9969 |
| 177 | c7293 | 2026-09-01T13:00:00Z | 2444.00 | 100.00 | c7342 | 2026-09-03T14:00:00Z | 2489.31 | TARGET_HIT | 49 | 185.39 | 1.8539 | 167.45 | 1.6745 |
| 178 | c7493 | 2026-09-09T21:00:00Z | 2461.86 | 100.00 | c7532 | 2026-09-11T12:00:00Z | 2511.29 | TARGET_HIT | 39 | 200.78 | 2.0078 | 182.84 | 1.8284 |
| 179 | c7578 | 2026-09-13T10:00:00Z | 2472.68 | 100.00 | c7584 | 2026-09-13T16:00:00Z | 2504.87 | TARGET_HIT | 6 | 130.18 | 1.3018 | 112.24 | 1.1224 |
| 180 | c7622 | 2026-09-15T06:00:00Z | 2485.92 | 100.00 | c7630 | 2026-09-15T14:00:00Z | 2408.13 | STOP_ATR | 8 | -312.92 | -3.1292 | -330.87 | -3.3087 |
| 181 | c7631 | 2026-09-15T15:00:00Z | 2424.68 | 100.00 | c7676 | 2026-09-17T12:00:00Z | 2459.98 | TARGET_HIT | 45 | 145.59 | 1.4559 | 127.64 | 1.2764 |
| 182 | c7823 | 2026-09-23T15:00:00Z | 2656.47 | 100.00 | c7830 | 2026-09-23T22:00:00Z | 2690.32 | TARGET_HIT | 7 | 127.42 | 1.2742 | 109.48 | 1.0948 |
| 183 | c7841 | 2026-09-24T09:00:00Z | 2642.41 | 100.00 | c7847 | 2026-09-24T15:00:00Z | 2683.44 | TARGET_HIT | 6 | 155.27 | 1.5527 | 137.33 | 1.3733 |
| 184 | c7929 | 2026-09-28T01:00:00Z | 2657.14 | 100.00 | c7940 | 2026-09-28T12:00:00Z | 2690.95 | TARGET_HIT | 11 | 127.24 | 1.2724 | 109.30 | 1.0930 |
| 185 | c7954 | 2026-09-29T02:00:00Z | 2657.78 | 100.00 | c7958 | 2026-09-29T06:00:00Z | 2706.91 | TARGET_HIT | 4 | 184.85 | 1.8485 | 166.91 | 1.6691 |
| 186 | c7982 | 2026-09-30T06:00:00Z | 2662.08 | 100.00 | c7986 | 2026-09-30T10:00:00Z | 2695.48 | TARGET_HIT | 4 | 125.47 | 1.2547 | 107.52 | 1.0752 |
| 187 | c8145 | 2026-10-07T01:00:00Z | 2657.64 | 100.00 | c8156 | 2026-10-07T12:00:00Z | 2573.09 | STOP_ATR | 11 | -318.14 | -3.1814 | -336.09 | -3.3609 |
| 188 | c8157 | 2026-10-07T13:00:00Z | 2569.57 | 100.00 | c8183 | 2026-10-08T15:00:00Z | 2435.63 | STOP_ATR | 26 | -521.25 | -5.2125 | -539.20 | -5.3920 |
| 189 | c8184 | 2026-10-08T16:00:00Z | 2416.43 | 100.00 | c8186 | 2026-10-08T18:00:00Z | 2447.25 | TARGET_HIT | 2 | 127.54 | 1.2754 | 109.60 | 1.0960 |
| 190 | c8187 | 2026-10-08T19:00:00Z | 2464.57 | 100.00 | c8195 | 2026-10-09T03:00:00Z | 2493.37 | TARGET_HIT | 8 | 116.86 | 1.1686 | 98.91 | 0.9891 |
| 191 | c8196 | 2026-10-09T04:00:00Z | 2487.11 | 100.00 | c8255 | 2026-10-11T15:00:00Z | 2535.91 | TARGET_HIT | 59 | 196.21 | 1.9621 | 178.26 | 1.7826 |
| 192 | c8286 | 2026-10-12T22:00:00Z | 2466.62 | 100.00 | c8291 | 2026-10-13T03:00:00Z | 2509.09 | TARGET_HIT | 5 | 172.18 | 1.7218 | 154.23 | 1.5423 |
| 193 | c8325 | 2026-10-14T13:00:00Z | 2452.70 | 100.00 | c8339 | 2026-10-15T03:00:00Z | 2360.25 | STOP_ATR | 14 | -376.93 | -3.7693 | -394.88 | -3.9488 |
| 194 | c8340 | 2026-10-15T04:00:00Z | 2383.47 | 100.00 | c8351 | 2026-10-15T15:00:00Z | 2440.81 | TARGET_HIT | 11 | 240.57 | 2.4057 | 222.63 | 2.2263 |
| 195 | c8352 | 2026-10-15T16:00:00Z | 2434.63 | 100.00 | c8357 | 2026-10-15T21:00:00Z | 2461.76 | TARGET_HIT | 5 | 111.43 | 1.1143 | 93.49 | 0.9349 |
| 196 | c8358 | 2026-10-15T22:00:00Z | 2455.99 | 100.00 | c8405 | 2026-10-17T21:00:00Z | 2381.25 | STOP_ATR | 47 | -304.32 | -3.0432 | -322.26 | -3.2226 |
| 197 | c8406 | 2026-10-17T22:00:00Z | 2393.39 | 100.00 | c8411 | 2026-10-18T03:00:00Z | 2425.43 | TARGET_HIT | 5 | 133.87 | 1.3387 | 115.92 | 1.1592 |
| 198 | c8421 | 2026-10-18T13:00:00Z | 2396.18 | 100.00 | c8433 | 2026-10-19T01:00:00Z | 2424.29 | TARGET_HIT | 12 | 117.31 | 1.1731 | 99.36 | 0.9936 |
| 199 | c8447 | 2026-10-19T15:00:00Z | 2394.44 | 100.00 | c8470 | 2026-10-20T14:00:00Z | 2472.45 | TARGET_HIT | 23 | 325.80 | 3.2580 | 307.85 | 3.0785 |
| 200 | c8520 | 2026-10-22T16:00:00Z | 2380.46 | 100.00 | c8530 | 2026-10-23T02:00:00Z | 2416.08 | TARGET_HIT | 10 | 149.63 | 1.4963 | 131.69 | 1.3169 |
| 201 | c8532 | 2026-10-23T04:00:00Z | 2394.14 | 100.00 | c8567 | 2026-10-24T15:00:00Z | 2306.73 | STOP_ATR | 35 | -365.10 | -3.6510 | -383.05 | -3.8305 |
| 202 | c8568 | 2026-10-24T16:00:00Z | 2318.19 | 100.00 | c8572 | 2026-10-24T20:00:00Z | 2347.15 | TARGET_HIT | 4 | 124.93 | 1.2493 | 106.98 | 1.0698 |
| 203 | c8573 | 2026-10-24T21:00:00Z | 2340.08 | 100.00 | c8580 | 2026-10-25T04:00:00Z | 2368.11 | TARGET_HIT | 7 | 119.78 | 1.1978 | 101.84 | 1.0184 |
| 204 | c8581 | 2026-10-25T05:00:00Z | 2353.48 | 100.00 | c8677 | 2026-10-29T05:00:00Z | 2323.09 | TIME_STOP | 96 | -129.13 | -1.2913 | -147.07 | -1.4707 |

## 4. ĐIỂM VÀO ĐẸP — Top 5 đoạn giá rơi sâu nhất (theo close)

_Chia chuỗi giá thành các "chân dip" (đoạn giá dưới đỉnh, kết thúc khi close lập đỉnh mới); xếp theo độ sâu peak→bottom. Dip nằm trong warm-up (chu kỳ 0–398) không thể trade theo thiết kế._

| # | Đỉnh | Đáy | Độ sâu | Thời lượng (nến) | Bot bắt? (V0.25 / V3.25 / V4 / V25 / V100 / WHAT-IF(100/100)) |
|---|---|---|---|---|---|
| 1 | c12 @ 3908.54 | c5196 @ 1522.34 | 6105.09 bps | 8748 | ❌ / ✅ / ✅ / ✅ / ✅ / ✅ |
| 2 | c0 @ 3892.23 | c1 @ 3865.95 | 67.52 bps | 12 | ❌ / ❌ / ❌ / ❌ / ❌ / ❌ |

### Dip 1 — đỉnh c12 @ 3908.54 → đáy c5196 @ 1522.34 (rơi 6105.09 bps)

- **V0.25 — vốn 0.25 USD**: LỠ. Tại đáy: reason `CAPITAL_TOO_LOW` · regime `sideways` · vị thế `FLAT` · spacing 170.99 bps vs required 102.84 bps · BUY LEVEL tại đáy 1752.44 — giá 1522.34 (giá ĐÃ TỪNG chạm DƯỚI mức MUA trong đoạn — gần nhất lệch -1647.66 bps ⇒ grid CÓ nằm đúng chỗ, chặn nằm ở cổng TRƯỚC trigger) · lý do cả đoạn dip: CAPITAL_TOO_LOW × 8343 · DATA_INSUFFICIENT × 387 · REGIME_BLOCKED × 18.
- **V3.25 — vốn 3.25 USD**: ĐÃ BẮT (entry trong đoạn dip).
- **V4 — vốn 4 USD**: ĐÃ BẮT (entry trong đoạn dip).
- **V25 — vốn 25 USD**: ĐÃ BẮT (entry trong đoạn dip).
- **V100 — vốn 100 USD**: ĐÃ BẮT (entry trong đoạn dip).
- **WHAT-IF — vốn 100 / trần lệnh 100 USD (KHÔNG phải config hiện hành)**: ĐÃ BẮT (entry trong đoạn dip).

### Dip 2 — đỉnh c0 @ 3892.23 → đáy c1 @ 3865.95 (rơi 67.52 bps)

- Đáy nằm trong giai đoạn khởi động (c1 < 400 nến đóng) ⇒ engine ở trạng thái `DATA_INSUFFICIENT` — KHÔNG giao dịch theo thiết kế (§100).

## 5. Biên độ thật của thị trường trong kỳ vs required_target_bps

- **Spacing lưới thực tế** (ATR% × 0.80 kẹp [110.00, 400.00] bps): p50 = 110.00 bps · p90 = 110.00 bps · max = 292.26 bps · 7762 / 8343 chu kỳ có lưới dừng ở SÀN 110.00 bps (ATR 1H là biên độ nến chu kỳ 1H — tỷ lệ này cho biết lưới có bị kẹp ở sàn hay không).
- **ATR% (1H)**: p50 = 0.7677 % · p90 = 1.2799 % · max = 3.6533 % (chỉ tính sau warm-up).
- **Biên độ rơi lớn nhất của giá trong kỳ**: 6105.09 bps (dip sâu nhất, §4) — lớn hơn spacing lưới nhưng spaced lưới là ĐIỀU KIỆN VÀO (spacing ≥ required), không phải biên độ đo được sau khi rơi.
- **So required từng kịch bản với spacing thực tế**:
  - V0.25 — vốn 0.25 USD — required 102.84 bps vs spacing max 292.26 bps ⇒ cách nhau 189.43 bps (spacing PHẢI ≥ required mới được ENTRY — §61).
  - V3.25 — vốn 3.25 USD — required 99.20 bps vs spacing max 292.26 bps ⇒ cách nhau 193.07 bps (spacing PHẢI ≥ required mới được ENTRY — §61).
  - V4 — vốn 4 USD — required 91.00 bps vs spacing max 292.26 bps ⇒ cách nhau 201.26 bps (spacing PHẢI ≥ required mới được ENTRY — §61).
  - V25 — vốn 25 USD — required 61.18 bps vs spacing max 292.26 bps ⇒ cách nhau 231.08 bps (spacing PHẢI ≥ required mới được ENTRY — §61).
  - V100 — vốn 100 USD — required 61.18 bps vs spacing max 292.26 bps ⇒ cách nhau 231.08 bps (spacing PHẢI ≥ required mới được ENTRY — §61).
  - WHAT-IF — vốn 100 / trần lệnh 100 USD (KHÔNG phải config hiện hành) — required 56.92 bps vs spacing max 292.26 bps ⇒ cách nhau 235.34 bps (spacing PHẢI ≥ required mới được ENTRY — §61).
- **required vs biên độ ATR% 1H thật** (sau warm-up): ATR% p50 = 0.7677 % = 76.77 bps · p90 = 1.2799 % = 127.99 bps · max = 3.6533 % = 365.33 bps — với required của kịch bản trần (V25) = 61.18 bps = 0.6118 %; spacing = ATR% × 0.80 phải ≥ required mới được ENTRY (§61).
- **Phân rã required_target_bps (§61 — công thức của engine, `economics.rs`)**: required = round_trip_cost × COST_SAFETY_MULT + MIN_NET_PROFIT_BPS:
  - V0.25 — vốn 0.25 USD: round-trip 48.56 bps × 1.50 + 30.00 = **102.84 bps**.
  - V3.25 — vốn 3.25 USD: round-trip 46.13 bps × 1.50 + 30.00 = **99.20 bps**.
  - V4 — vốn 4 USD: round-trip 40.67 bps × 1.50 + 30.00 = **91.00 bps**.
  - V25 — vốn 25 USD: round-trip 20.79 bps × 1.50 + 30.00 = **61.18 bps**.
  - V100 — vốn 100 USD: round-trip 20.79 bps × 1.50 + 30.00 = **61.18 bps**.
  - WHAT-IF — vốn 100 / trần lệnh 100 USD (KHÔNG phải config hiện hành): round-trip 17.95 bps × 1.50 + 30.00 = **56.92 bps**.
  - Chi phí vòng theo notional (gas 20 gwei × ETH 2400 nhỏ so với notional): round-trip 48.56 bps tại notional 3.00 USD (kịch bản V0.25) ⇒ required 102.84 bps; notional 25.00 USD (kịch bản V25) ⇒ required 61.18 bps — chi phí vòng tăng mạnh khi notional nhỏ.
  - WHAT-IF trần lệnh 100.00 USD (vốn 100.00 không bị kẹp ở trần 25.00): round-trip 17.95 bps ⇒ required **56.92 bps** — cỡ lệnh càng lớn, chi phí vòng theo bps càng nhỏ, cổng kinh tế §61 càng dễ mở.
- **Giá đã chạm dưới BUY LEVEL** (chỉ tính sau warm-up): 2672 / 8361 chu kỳ có giá ≤ mức MUA của lưới, gộp thành **184 đợt chạm rời rạc**. Với sàn spacing 110 bps, giá phải rơi ~1,1% từ tâm lưới mới chạm BUY LEVEL (sàn cũ 40 bps = 0,4%) ⇒ số lần chạm ÍT hơn trước một cách CÓ CHỦ ĐÍCH (lưu ý trung thực — đề bài mục 4).

## 6. Đọc số này thế nào (cảnh báo trung thực)

- **Mẫu DÀY hơn hẳn bộ P9-5** (bộ 1m đóng băng: 500 chu kỳ có quyết định, chỉ 1 lệnh): **8361 chu kỳ có quyết định** (2025-11-18T07:00:00Z → 2026-11-01T15:00:00Z) trên nến 1H. Số quan sát lớn giúp đọc hành vi engine đáng tin hơn, NHƯNG vẫn là backtest MỘT cặp (ETH-USDT), MỘT chiều (chỉ mua/thoát), MỘT quá khứ cụ thể — win rate/PnL đo được KHÔNG chứng minh lợi nhuận tương lai.
- **Chi phí trong harness là TẤT ĐỊNH**: ETH 2400 USD, gas 20 gwei, pool fee 5 bps, impact 1 bps — KHÔNG phải quote/gas thật của từng ngày giao dịch; sai số vài bps trên `required_target_bps` (gas bps tuyến tính theo giá ETH).
- **Khớp tại CLOSE** của nến quyết định, không trượt giá, không có tx thất bại — kết quả là HÀNH VI ENGINE trên dữ liệu quá khứ, không phải mô phỏng thực thi đầy đủ.
- **0 lệnh (nếu xảy ra) là KẾT QUẢ ĐO ĐƯỢC**: báo cáo phải chỉ ra cổng nào chặn (mã §108 + số lần) — không phải "bot dở", cũng KHÔNG được nới ngưỡng để "có lệnh" (đề xuất chỉ ghi vào notes cho chủ dự án quyết).

## 7. Phụ lục — quy ước & giới hạn

- Lệnh khớp tại CLOSE của chu kỳ quyết định (khớp giả định lập tức, không trượt giá — slippage của .env là bảo vệ thực thi qua amountOutMinimum, không nằm trong cost model §61).
- `adverse_regime_bars = 0` (cùng harness P9-5 — không có chuỗi regime xấu tích lũy giữa các chu kỳ trong replay đơn luồng).
- **HAI SỔ song song (vá 2026-11-02)**: (1) **GROSS** — equity_gross(t) = cash + units × close(t) với cash KHÔNG bị phí đụng tới (đường vốn cũ, giữ để đối chiếu); (2) **NET** — equity_net(t) = equity_gross(t) − Σ phí §61 đã trừ TẠI FILL. Mọi số "% so với vốn"/MaxDD/vốn cuối CHÍNH của báo cáo là NET; gross ghi kèm trong ngoặc.
- **Tách phí §61 theo ĐÚNG công thức** (`economics.rs::round_trip_cost_bps`, cùng notional = orderUsd cho cả hai phía — engine tính gas MỘT lần rồi truyền xuống): phí ENTRY = entryQuoteCostBps + gasBps(entry) + setupBps; phí EXIT = entryQuoteCostBps + EXIT_COST_MARGIN_BPS + gasBps(exit). Tổng hai phía ≡ round_trip_cost_bps — assert 1e-9 tại MỌI fill (`split_rt_at`); đối chiếu sổ ↔ lệnh: Σ phí lệnh đã đóng + phí ENTRY vị thế đang mở ≡ Σ đã trừ (assert 1e-9). KHÔNG bịa hệ số.
- PnL gộp (gross) = (giá thoát / giá vào − 1) × 10⁴ bps; USD tính trên `orderUsd`. PnL ròng = gross − cost_mult × round-trip §61 tại notional của lệnh (economics.rs — cùng công thức LIVE); PnL ròng USD = orderUsd × net_bps / 10⁴ = gross_usd − cost_usd (assert 1e-9 mỗi lệnh).
- **RĂNG chống tái phát lớp lỗi "equity GỘP"**: `|final_equity_gross − final_equity_net − Σ cost_usd| ≤ 0.01` USD — lệch là PANIC (mọi kịch bản). Bằng chứng răng: chạy lượt chẩn đoán `ARGX_BT_COST_MULT=2` — Δ(net) phải đổi theo ×2 (báo cáo `*_costx2.md`, banner ⚠️ đầu báo cáo).
- MaxDD đo trên HAI đường vốn: gross và NET (đều có tính vị thế đang mở theo close cuối; đường NET đã trừ phí tại fill).
- Chỉ-file đọc: `argx/.env` (CHỈ ĐỌC lúc chạy; RIÊNG `MIN_SPACING_BPS` đã đổi 40→110 theo chỉ thị chủ dự án 2026-10-28 — backup `build/p9/_backup_env_spacing_20261028/`), fixture (không sửa). Không mạng, không ký, không phát.
