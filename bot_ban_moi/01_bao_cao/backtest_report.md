# BACKTEST REPORT — ATH BOT trên dataset P9-5 (đóng băng)

- **Dataset**: `build/p9/fixtures/candles_p9_5.json` — md5 `7f86af6971f9f751bc29fdffa6acf0ce`, sha256 `1e256b84a9e4f8ad52511e38d9b8067819222490c083540ab18377815f90b24e` (khớp ghim của `p9_5_decisions.rs`), source OKX ETH-USDT, **timeframe 1m** (đề bài ghi 1H — file đóng băng thật là 1m, nêu trung thực), 899 nến ĐÃ ĐÓNG (closed_only), từ 2026-10-20T07:46:00Z đến 2026-10-20T22:44:00Z (UTC).
- **Đường chạy**: mỗi chu kỳ đi ĐÚNG mã sẽ trade LIVE — `compute_features` + `classify_regime` → `cycle_runner::run_cycle` (regime gate §32-39 → lưới §28-30 → vốn §42-44 → cổng kinh tế §61 → trigger mức MUA §28) → `Pipeline` ở MODE=PAPER (cổng tiêm, **0 ký / 0 phát**, khẳng định `broadcasts == 0` tại mọi intent) → `apply_fill` khớp tại **giá CLOSE** của nến quyết định (cùng quy ước sổ ảo P9-5). KHÔNG mạng, KHÔNG ký, KHÔNG phát.
- **Cấu hình hiện hành** (`argx/.env`, CHỈ ĐỌC, parse bằng `engine::config::parse_env`): MODE=PAPER · KILL_SWITCH=false · MIN_ORDER_USD=3.00 · MIN_VIABLE_CAPITAL_USD=3.00 · LIVE_NOTIONAL_CAP_USD=25.00 · MIN_NET_PROFIT_BPS=30.00 · COST_SAFETY_MULT=1.50 · EXIT_COST_MARGIN_BPS=10.00 · GRID_ATR_MULT=0.80 · MIN_SPACING_BPS=110.00 · MAX_SPACING_BPS=400.00 · RECENTER 2.50·60.00ph · STOP 2.50·300.00·800.00 bps · MAX_HOLD_HOURS=96.00h · TRAIL 2.50 · RISK 300.00/500.00/1200.00/1800.00/3·12.00h.
- **Chi phí tất định** (thay quote/gas thật vì dataset đóng băng — cùng họ tham số harness P9-5 đã so vi sai với oracle TS): ETH=2400 USD, gas 20 gwei, quote 96 318 units, pool fee 500 (5 bps), impact 1 bps, approval 46 000 units amortize theo SETUP_AMORTIZATION_TRADES; entry_quote_cost = 1 + 5/2 = 3.5 bps. Gas bps tuyến tính theo giá ETH → sai số vài bps trên `required_target_bps`, không đổi kết luận.
- **Warm-up**: chu kỳ 0–398 (< 400 nến đóng, §100/§5148) ⇒ HOLD `DATA_INSUFFICIENT` — quyết định ĐÚNG của engine, không phải lỗi backtest.

## 1. Trả lời nhanh (3 câu hỏi của chủ dự án)

## 2. Tổng hợp theo kịch bản vốn

| Kịch bản | Vốn USD | Cỡ lệnh sẽ dùng | required bps | ENTRY | EXIT | Win | Loss | Win rate | PnL gộp USD | PnL gộp bps/lệnh | PnL ròng bps/lệnh | MaxDD bps | MaxDD USD | Vốn cuối |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| V0.25 — vốn 0.25 USD (chỉ thị đề bài) | 0.25 | 3.00 | 102.84 | 0 | 0 | 0 | 0 | — | 0.0000 | 0.00 | 0.00 | 0.00 | 0.0000 | 0.2500 |
| V3.25 — equity hiện hành của bot paper | 3.25 | 3.25 | 99.22 | 0 | 0 | 0 | 0 | — | 0.0000 | 0.00 | 0.00 | 0.00 | 0.0000 | 3.2485 |
| V25.00 — trần LIVE_NOTIONAL_CAP_USD | 25.00 | 25.00 | 61.18 | 1 | 1 | 1 | 0 | 100.0% | 0.2802 | 112.06 | 91.27 | 121.26 | 0.3063 | 25.2802 |

Ghi chú: `Cỡ lệnh sẽ dùng` = min(max(min(vốn, trần), MIN_ORDER), trần) — với vốn dưới sàn, cổng vốn §42-44 chặn TRƯỚC cổng kinh tế nên mã lý do là `CAPITAL_TOO_LOW`; `required bps` khi đó là what-if tính tại sàn lệnh (cùng quy ước bảng chi phí của api: notional = MIN_ORDER_USD).

## 3. Kịch bản chính — V0.25 — vốn 0.25 USD (chỉ thị đề bài)

### 3.1 Mọi ENTRY

_Không có lệnh ENTRY nào trong toàn kỳ._

### 3.2 Mọi EXIT

_Không có lệnh THOÁT nào (không có vị thế nào được mở)._

### 3.3 Histogram lý do §108 toàn kỳ (899 chu kỳ)

```
CAPITAL_TOO_LOW × 500 · DATA_INSUFFICIENT × 399
```

### 3.5 V3.25 — equity hiện hành của bot paper — required 99.22 bps (đối chiếu cổng kinh tế §61)

Mọi ENTRY:

_Không có lệnh ENTRY nào trong toàn kỳ._

Mọi EXIT:

_Không có lệnh THOÁT nào (không có vị thế nào được mở)._

Intent bị pipeline từ chối:

- c460: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c461: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c462: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c463: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c465: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c466: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c467: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c469: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c479: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps
- c480: runner=ENTRY_READY · pipeline=INSUFFICIENT_ECONOMIC_EDGE — economicsValid: cần 118 bps, kế hoạch 110 bps

### 3.5 V25.00 — trần LIVE_NOTIONAL_CAP_USD — required 61.18 bps (đối chiếu cổng kinh tế §61)

Mọi ENTRY:

| # | Chu kỳ (i) | Thời điểm (UTC) | Giá vào | Loại | Lý do §108 | orderUsd | BUY LEVEL | spacing bps | required bps | Regime | pipeline |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | c460 | 2026-10-20T15:26:00Z | 2430.82 | ENTRY | ENTRY_READY | 25.00 | 2431.92 | 110.00 | 61.18 | sideways | true |

Mọi EXIT:

| # | Vào tại c | Thời điểm vào (UTC) | Giá vào | orderUsd | Thoát tại c | Thời điểm thoát (UTC) | Giá thoát | Lý do thoát §108 | Giữ (nến) | PnL gộp bps | PnL gộp USD | PnL ròng bps |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | c460 | 2026-10-20T15:26:00Z | 2430.82 | 25.00 | c849 | 2026-10-20T21:55:00Z | 2458.06 | TARGET_HIT | 389 | 112.06 | 0.2802 | 91.27 |

## 4. ĐIỂM VÀO ĐẸP — Top 5 đoạn giá rơi sâu nhất (theo close)

_Chia chuỗi giá thành các "chân dip" (đoạn giá dưới đỉnh, kết thúc khi close lập đỉnh mới); xếp theo độ sâu peak→bottom. Dip nằm trong warm-up (chu kỳ 0–398) không thể trade theo thiết kế._

| # | Đỉnh | Đáy | Độ sâu | Thời lượng (nến) | Bot bắt? (V0.25 / V3.25 / V25) |
|---|---|---|---|---|---|
| 1 | c431 @ 2475.18 | c698 @ 2426.10 | 198.29 bps | 468 | ❌ / ❌ / ✅ |
| 2 | c388 @ 2467.74 | c396 @ 2452.05 | 63.58 bps | 27 | ❌ / ❌ / ❌ |
| 3 | c298 @ 2400.23 | c347 @ 2386.07 | 58.99 bps | 53 | ❌ / ❌ / ❌ |
| 4 | c4 @ 2392.62 | c89 @ 2379.16 | 56.26 bps | 273 | ❌ / ❌ / ❌ |
| 5 | c417 @ 2468.44 | c423 @ 2458.80 | 39.05 bps | 12 | ❌ / ❌ / ❌ |

### Dip 1 — đỉnh c431 @ 2475.18 → đáy c698 @ 2426.10 (rơi 198.29 bps)

- **V0.25 — vốn 0.25 USD (chỉ thị đề bài)**: LỠ. Tại đáy: reason `CAPITAL_TOO_LOW` · regime `quiet` · vị thế `FLAT` · spacing 110.00 bps vs required 102.84 bps · BUY LEVEL tại đáy 2423.08 — giá 2426.10 (giá ĐÃ TỪNG chạm DƯỚI mức MUA trong đoạn — gần nhất lệch -9.03 bps ⇒ grid CÓ nằm đúng chỗ, chặn nằm ở cổng TRƯỚC trigger) · lý do cả đoạn dip: CAPITAL_TOO_LOW × 468.
- **V3.25 — equity hiện hành của bot paper**: LỠ. Tại đáy: reason `WAIT_BUY_LEVEL` · regime `quiet` · vị thế `FLAT` · spacing 110.00 bps vs required 99.22 bps · BUY LEVEL tại đáy 2423.08 — giá 2426.10 (giá ĐÃ TỪNG chạm DƯỚI mức MUA trong đoạn — gần nhất lệch -9.03 bps ⇒ grid CÓ nằm đúng chỗ, chặn nằm ở cổng TRƯỚC trigger) · lý do cả đoạn dip: ENTRY_READY × 10 · WAIT_BUY_LEVEL × 458.
- **V25.00 — trần LIVE_NOTIONAL_CAP_USD**: ĐÃ BẮT (entry trong đoạn dip).

### Dip 2 — đỉnh c388 @ 2467.74 → đáy c396 @ 2452.05 (rơi 63.58 bps)

- Đáy nằm trong giai đoạn khởi động (c396 < 400 nến đóng) ⇒ engine ở trạng thái `DATA_INSUFFICIENT` — KHÔNG giao dịch theo thiết kế (§100).

### Dip 3 — đỉnh c298 @ 2400.23 → đáy c347 @ 2386.07 (rơi 58.99 bps)

- Đáy nằm trong giai đoạn khởi động (c347 < 400 nến đóng) ⇒ engine ở trạng thái `DATA_INSUFFICIENT` — KHÔNG giao dịch theo thiết kế (§100).

### Dip 4 — đỉnh c4 @ 2392.62 → đáy c89 @ 2379.16 (rơi 56.26 bps)

- Đáy nằm trong giai đoạn khởi động (c89 < 400 nến đóng) ⇒ engine ở trạng thái `DATA_INSUFFICIENT` — KHÔNG giao dịch theo thiết kế (§100).

### Dip 5 — đỉnh c417 @ 2468.44 → đáy c423 @ 2458.80 (rơi 39.05 bps)

- **V0.25 — vốn 0.25 USD (chỉ thị đề bài)**: LỠ. Tại đáy: reason `CAPITAL_TOO_LOW` · regime `sideways` · vị thế `FLAT` · spacing 110.00 bps vs required 102.84 bps · BUY LEVEL tại đáy 2371.72 — giá 2458.80 (giá KHÔNG BAO GIỜ chạm mức MUA trong đoạn — gần nhất còn TRÊN 367.15 bps ⇒ grid cũ/tâm lệch, không có mức mua đúng chỗ) · lý do cả đoạn dip: CAPITAL_TOO_LOW × 12.
- **V3.25 — equity hiện hành của bot paper**: LỠ. Tại đáy: reason `WAIT_BUY_LEVEL` · regime `sideways` · vị thế `FLAT` · spacing 110.00 bps vs required 99.22 bps · BUY LEVEL tại đáy 2371.72 — giá 2458.80 (giá KHÔNG BAO GIỜ chạm mức MUA trong đoạn — gần nhất còn TRÊN 367.15 bps ⇒ grid cũ/tâm lệch, không có mức mua đúng chỗ) · lý do cả đoạn dip: WAIT_BUY_LEVEL × 12.
- **V25.00 — trần LIVE_NOTIONAL_CAP_USD**: LỠ. Tại đáy: reason `WAIT_BUY_LEVEL` · regime `sideways` · vị thế `FLAT` · spacing 110.00 bps vs required 61.18 bps · BUY LEVEL tại đáy 2371.72 — giá 2458.80 (giá KHÔNG BAO GIỜ chạm mức MUA trong đoạn — gần nhất còn TRÊN 367.15 bps ⇒ grid cũ/tâm lệch, không có mức mua đúng chỗ) · lý do cả đoạn dip: WAIT_BUY_LEVEL × 12.

## 5. Biên độ thật của thị trường trong kỳ vs required_target_bps

- **Spacing lưới thực tế** (ATR% × 0.80 kẹp [110.00, 400.00] bps): p50 = 110.00 bps · p90 = 110.00 bps · max = 110.00 bps · 500 / 500 chu kỳ có lưới dừng ở SÀN 110.00 bps (ATR 1m quá nhỏ để vượt sàn).
- **ATR% (1m)**: p50 = 0.0716 % · p90 = 0.1855 % · max = 0.2523 % (chỉ tính sau warm-up).
- **Biên độ rơi lớn nhất của giá trong kỳ**: 198.29 bps (dip sâu nhất, §4) — lớn hơn spacing lưới nhưng spaced lưới là ĐIỀU KIỆN VÀO (spacing ≥ required), không phải biên độ đo được sau khi rơi.
- **So required từng kịch bản với spacing thực tế**:
  - V0.25 — vốn 0.25 USD (chỉ thị đề bài) — required 102.84 bps vs spacing max 110.00 bps ⇒ cách nhau 7.16 bps (spacing PHẢI ≥ required mới được ENTRY — §61).
  - V3.25 — equity hiện hành của bot paper — required 99.22 bps vs spacing max 110.00 bps ⇒ cách nhau 10.78 bps (spacing PHẢI ≥ required mới được ENTRY — §61).
  - V25.00 — trần LIVE_NOTIONAL_CAP_USD — required 61.18 bps vs spacing max 110.00 bps ⇒ cách nhau 48.82 bps (spacing PHẢI ≥ required mới được ENTRY — §61).
- **Phân rã required_target_bps (§61 — công thức của engine, `economics.rs`)**: required = round_trip_cost × COST_SAFETY_MULT + MIN_NET_PROFIT_BPS:
  - V0.25 — vốn 0.25 USD (chỉ thị đề bài): round-trip 48.56 bps × 1.50 + 30.00 = **102.84 bps**.
  - V3.25 — equity hiện hành của bot paper: round-trip 46.14 bps × 1.50 + 30.00 = **99.22 bps**.
  - V25.00 — trần LIVE_NOTIONAL_CAP_USD: round-trip 20.79 bps × 1.50 + 30.00 = **61.18 bps**.
  - Đối chiếu ước tính của đề bài ("chi phí vòng ~61 bps × 1.5 + 30 = 121 bps"): engine đo round-trip chỉ 20.79 bps tại notional 25 USD (gas 20 gwei × ETH 2400 nhỏ so với notional) ⇒ required thật là 61.18 bps, KHÔNG phải 121 bps. Chi phí vòng tăng mạnh khi notional nhỏ (vốn 3.25 USD ⇒ round-trip 46.14 bps).
- **Giá đã chạm dưới BUY LEVEL** (chỉ tính sau warm-up): 10 / 500 chu kỳ có giá ≤ mức MUA của lưới, gộp thành **4 đợt chạm rời rạc**. Với sàn spacing 110 bps, giá phải rơi ~1,1% từ tâm lưới mới chạm BUY LEVEL (sàn cũ 40 bps = 0,4%) ⇒ số lần chạm ÍT hơn trước một cách CÓ CHỦ ĐÍCH (lưu ý trung thực — đề bài mục 4).

## 6. Phụ lục — quy ước & giới hạn

- Lệnh khớp tại CLOSE của chu kỳ quyết định (khớp giả định lập tức, không trượt giá — slippage của .env là bảo vệ thực thi qua amountOutMinimum, không nằm trong cost model §61).
- `adverse_regime_bars = 0` (cùng harness P9-5 — không có chuỗi regime xấu tích lũy giữa các chu kỳ trong replay đơn luồng).
- PnL gộp (gross) = (giá thoát / giá vào − 1) × 10⁴ bps; USD tính trên `orderUsd`. PnL ròng trừ round-trip cost §61 tại notional của lệnh (economics.rs — cùng công thức LIVE).
- MaxDD đo trên đường vốn equity(t) = cash + units × close(t) (có tính vị thế đang mở).
- Chỉ-file đọc: `argx/.env` (CHỈ ĐỌC lúc chạy; RIÊNG `MIN_SPACING_BPS` đã đổi 40→110 theo chỉ thị chủ dự án 2026-10-28 — backup `build/p9/_backup_env_spacing_20261028/`), fixture (không sửa). Không mạng, không ký, không phát.
