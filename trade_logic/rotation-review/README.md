# ATH Bot — Multi-Asset Rotation 1D: logic, dữ liệu và cách test 5 năm

Tài liệu này đóng gói **đúng logic đang chạy** và **cách tái lập kết quả** để AI khác đối chiếu độc lập.

- Ngày tạo: 2026-12-19 · Cập nhật V4.2 Adaptive Rotation: 2026-12-20
- Phiên bản: ATH Bot workspace V5 (`STRATEGY_VERSION=V4`, chiến lược `ROTATION_1D` + V4.2 Adaptive Rotation)
- Kết quả 5 năm V4.2 hiện tại: **+331.632996%** (cuối kỳ **$4,316.329962**), APR **35.220957%**, MaxDD **15.662589%**, Sharpe **1.526699**, trades **335**, rebalance **126**
- File trong bundle: source Rust đầy đủ của engine rotation + API + feed + dữ liệu nến 1D thô đã dùng + response JSON 5 năm + script reproducer + patch V4.2 gốc.

> **CẬP NHẬT V4.2 Adaptive Rotation (2026-12-20):** bản patch `v42-adaptive-rotation-patch.md` đã được áp dụng và khớp Golden Benchmark trên đúng dữ liệu bên dưới: finalUsd **4316.329961666003**, totalReturnPct **331.6329961666003%**, APR **35.22095650547554%**, maxDdPct **15.6625893052874%**, sharpe **1.5266985977144725**, tradesCount **335**, rebalanceCount **126**, yearly 2022 -7.0809% / 2023 +128.9969% / 2024 +69.1616% / 2025 +18.4810% / 2026 +1.2114%.
>
> V4.2 thay đổi so với phần mô tả V4.0 bên dưới:
> 1. **Xóa hoàn toàn** tác động `dd_budget_scale` và halt 100% cash ở 23% (chỉ alert `PORTFOLIO_DD_LIMIT` khi DD >= 25%, không bán về cash, không re-arm).
> 2. RS mới = `0.25 * (r14 + r30 + r63 + r126)` với graceful warmup `idx0 = d.saturating_sub(w)` để vẫn bắt đầu đúng t = 55.
> 3. `breadth_scale = (eligible_count / total_assets / 0.50).clamp(0.40, 1.0)`.
> 4. Defaults: `rebalance_days = 14`, `portfolio_target_vol = 0.28`, `vol_scale` clamp `[0.30, 1.0]`, `dd_brake_k = 3.0`, `dd_brake_floor = 0.40`, `min_weight_delta = 0.05` (thoát `target_w == 0` luôn thực thi ngay; chỉnh tỷ trọng <= 5% bỏ qua).
> 5. Mark-to-market chuyển sang **Buy-and-Hold drift** thực tế giữa các kỳ rebalance thay vì constant-mix.
> 6. Preset `CRYPTO_TECH_CORE` + API + Dashboard cập nhật theo V4.2.
>
> Công thức exposure duy nhất: `total_scale = min(max_total_exposure, vol_scale * dd_scale * breadth_scale)`. Source đã cập nhật trong bundle; kết quả đầy đủ trong `results/rotation_result_5y.json`; patch gốc trong `v42-adaptive-rotation-patch.md`.

---

## 1. Kết quả đang có

Request 5 năm (`POST /api/v4/backtest`, preset `CRYPTO_TECH_CORE`, `allocationMode=rotation`, `strategyPreset=ROTATION_1D`):

- Dữ liệu: `2021-12-20 00:00 UTC → 2026-12-18 00:00 UTC`, 1,825 ngày UTC
- 11 mã: `BTC-USDT, ETH-USDT, SOL-USDT` (Crypto) + `NVDA, GOOGL, AAPL, MSFT, META, AMZN, AMD, TSLA` (Tech)
- Vốn ban đầu: $1,000
- Phí + trượt giá: **10 bps mỗi chiều** (5 bps fee + 5 bps slippage)
- Warmup: **55 ngày** UTC
- Rebalance: mỗi **7 ngày**, neo **thứ Tư UTC** (day_index ≡ 6 mod 7; 1970-01-01 là thứ Năm)
- `top_k=3`, `buffer_k=2`, `crypto_max_slots=1`, `tech_max_slots=3`, `portfolio_target_vol=0.22`

| Metric | Giá trị |
|---|---:|
| Tài sản cuối kỳ | **$1,556.95** |
| Tổng lợi nhuận | **+55.6952%** |
| APR (365 ngày/năm) | **+9.5651%** |
| Max Drawdown | **22.4868%** |
| Sharpe (daily return × √365) | **0.5663** |
| Calmar | 0.4254 |
| Trades (chân lệnh) | 797 |
| Rebalances | 253 |
| Phí + trượt giá đã trả | $134.8273 |
| Mua & giữ cùng kỳ | +124.0569% |
| Số điểm equity curve | 1,770 (bắt đầu sau warmup 55 ngày) |

**Lợi nhuận theo năm UTC:**
- 2022: **-22.4729%**
- 2023: **+17.4161%**
- 2024: **+41.3149%**
- 2025: **+31.4054%**
- 2026: **-7.8929%**

Response đầy đủ (equityCurve, trades, rebalances, notes, config): `results/rotation_result_5y.json`.

---

## 2. Dữ liệu test

- **Crypto**: OKX Public API, lấy nến 1D UTC (`bar=1Dutc`, `history-candles` phân trang `after`, tối đa 300 nến/lần, chỉ nến đã đóng). `BTC-USDT`, `ETH-USDT`, `SOL-USDT`: 1,825 nến, từ `1639958400000` (2021-12-20) đến `1797552000000` (2026-12-18).
- **Tech**: Yahoo Finance chart endpoint `https://query1.finance.yahoo.com/v8/finance/chart/{SYMBOL}?range=5y&interval=1d`, đọc `chart.result[0].timestamp` + `indicators.quote[0].{open,high,low,close,volume}` (bỏ null). Mỗi mã Tech có 1,255 phiên giao dịch thật trong cửa sổ (cuối tuần/ngày lễ Mỹ không có nến).
- Dữ liệu export nguyên bản từ SQLite cache `daily_candles_cache` sau lần chạy thật: `data/rotation_5y_daily_candles.json`.
- Trong engine:
  - Dựng lịch ngày UTC chung từ `min_day` đến `max_day` của tất cả symbol.
  - Ngày không có nến (cuối tuần/lễ của Tech): **forward-fill** close gần nhất, đánh dấu `is_market_open=false`.
  - `is_stale`: Crypto gap ≥ 2 ngày (≥48h, ngưỡng spec 36h); Tech/Other gap > 5 ngày lịch.
  - Rebalance chỉ được thực thi vào ngày `day_market_open=true` với rổ có Tech (ngày có ít nhất 1 mã Tech có nến thật); nến bị dời từ cuối tuần/lễ sang ngày giao dịch kế tiếp.

---

## 3. Logic chính xác (theo code)


### 3.1. Chỉ báo (causal, chỉ dùng close đến ngày t)
Nguồn: `crates/engine/src/v4_rotation.rs::compute_indicators`

- `EMA50`: alpha = `2 / (50 + 1) = 2/51`, seed bằng close đầu tiên của chuỗi.
- `ret7 = close[t]/close[t-7] - 1`, `ret14 = close[t]/close[t-14] - 1`, `ret30 = close[t]/close[t-30] - 1` (dùng close đã forward-fill).
- `vol20`: std mẫu (`n-1`) của **log returns** 20 ngày gần nhất (`ln(close[t]/close[t-1])`) × `sqrt(365)`. Nếu có ngày thiếu return hợp lệ trong cửa sổ 20 → `vol20=0`.
- `RS = 0.2*ret7 + 0.3*ret14 + 0.5*ret30`.

### 3.2. Lịch rebalance & Cash Shield
Nguồn: `v4_rotation.rs::run_rotation_backtest`

- Warmup: bỏ 55 ngày đầu; bắt đầu chấm điểm từ `t=55`.
- Rebalance khi `(utc_day_index(t) - 6) % 7 == 0` (thứ Tư UTC) và ngày đó có thị trường mở (với rổ có Tech: ít nhất 1 Tech có nến thật). Nếu mốc rơi vào ngày đóng cửa, `rebalance_pending` được giữ và dời sang ngày mở kế tiếp.
- **Mỗi ngày không rebalance**: kiểm tra các vị thế đang giữ; nếu `is_stale || close<=0 || ema50<=0 || close<=ema50 || vol20<=0` → bán toàn bộ vị thế đó (`PROTECTIVE_EXIT`), trừ phí 10 bps trên notional bán.
- Vào ngày rebalance: `compute_rotation_plan_with_vol` quyết định target weights; các lệnh mua/bán theo delta weight, trừ phí 10 bps trên `|delta| * equity`.

### 3.3. Chọn rổ (zero-lookahead)
Nguồn: `crates/engine/src/v4_portfolio.rs::compute_rotation_plan_with_vol`

1. **Eligibility** (tất cả phải đúng):
   - `!is_stale`
   - `close_1d > 0 && ema50_1d > 0 && close_1d > ema50_1d` (Cash Shield)
   - `ann_vol_20d > 0`
   - `rs > min_rs_threshold` (mặc định `0.0`)
2. Sắp xếp **giảm dần theo RS**; hòa RS xếp theo tên symbol tăng dần.
3. **Pass 1 — hysteresis**: duyệt danh sách đã sort; giữ vị thế đang mở (`is_open=true`) nếu rank ≤ `top_k + buffer_k` (=5), đủ eligibility, sector chưa chạm trần (`Crypto ≤1`, `Tech ≤3`, `Other ≤1`), và `selected_count < top_k` (=3). Lý do: `KEEP_HYSTERESIS_BUFFER`.
4. **Pass 2 — lấp đầy**: duyệt tiếp danh sách; thêm ứng viên chưa chọn nếu eligibility + sector còn slot cho đến khi đủ `top_k` hoặc hết ứng viên. Lý do: `SELECTED_TOP_K`.
5. Không có mã nào đủ điều kiện → `selected` rỗng, **100% cash**.
6. Nếu đang `dd_halted`: plan trả `portfolio_dd_halted=true`, `PORTFOLIO_DD_LIMIT`, tất cả weight = 0, 100% cash.

### 3.4. Trọng số & các hệ số co giãn
Nguồn: `v4_portfolio.rs` (dòng tính weights)

- Với các mã được chọn:
  - `raw_i = 1 / max(ann_vol_20d_i, 0.08)`, chuẩn hóa `w_i = raw_i / sum(raw)`
  - chặn trên: `w_i = min(w_i, max_pair_weight=0.40)` (không normalize lại phần dư sau khi cap → phần dư thành cash)
- **Portfolio vol targeting**:
  - `realized_port_vol_20d`: std mẫu của tối đa 20 daily portfolio returns gần nhất × `sqrt(365)` (nếu <5 return hoặc variance ≤0 → `None`).
  - `vol_scale = clamp(0.22 / realized_port_vol_20d, 0.25, 1.0)`; nếu `None` → `1.0`.
- **DD brake**:
  - `dd = (peak - equity)/peak`
  - `dd_scale = 1.0` nếu `dd <= 0.15`; ngược lại `max(0.35, 1 - 4.0*(dd - 0.15))`.
- **DD budget ramp (BỔ SUNG ngoài công thức gốc spec — rất quan trọng)**:
  - `halt_level = 0.15 + 0.8*(0.25 - 0.15) = 0.23` (halt sớm ở 23% để bù gap-down dưới trần cứng `max_portfolio_dd=0.25`).
  - `dd_budget_scale = clamp((halt_level - dd)/(halt_level - 0.15), 0, 1)`; bằng 1 khi dd≤15%, về 0 tại dd=23%.
  - `total_scale = min(max_total_exposure=0.95, vol_scale * dd_scale * dd_budget_scale)`
  - `target_weight_i = w_i * total_scale`; phần còn lại `1 - sum(target_weight)` là cash.
- **Halt / re-arm**:
  - Kiểm tra DD **mỗi ngày** (không chỉ ngày rebalance): nếu `dd >= halt_level=0.23` → bán sạch về 100% cash, cảnh báo `PORTFOLIO_DD_LIMIT`.
  - Đang halt: đếm `eligible_now` mỗi ngày (cùng điều kiện Cash Shield + RS); nếu `eligible_now >= top_k` liên tục 7 ngày → re-arm; hoặc tối đa 365 ngày → re-arm. Re-arm neo lại `peak = equity` (không hấp thụ drawdown cũ).

### 3.5. Mark-to-market, phí và metrics
Nguồn: `v4_rotation.rs`

- Giữa các ngày rebalance, code dùng **target weights cố định** từ lần rebalance gần nhất:
  `growth = Σ w_i * (close[t]/close[t-1] - 1)`, `equity = equity * (1 + growth)`.
  Đây là mô hình **constant-mix (ngầm rebalance hàng ngày miễn phí về target)** chứ không phải buy-and-hold drift giữa các kỳ rebalance. (Xem mục 6 để thấy ảnh hưởng.)
- Phí: mỗi chân mua/bán chịu `10 bps = 0.001` trên notional giao dịch (`abs(delta_weight) * equity`), trừ trực tiếp vào equity; cộng dồn vào `feesPaidUsd`.
- `equityCurve`: bắt đầu từ điểm `t=55` (sau warmup) đến hết dữ liệu; `drawdownPct` tính từ peak khởi tạo `initial_capital=1000`.
- `totalReturnPct = (final/initial - 1)*100`.
- `APR`: `years = (last_ts - first_ts)/(365*86400000)` (tính trên equity curve sau warmup), `APR = ((final/initial)^(1/years)-1)*100`.
- `Sharpe`: chuỗi `[initial_capital] + daily equity`; daily simple returns; std mẫu (`n-1`); `mean/std * sqrt(365)`.
- `yearlyReturns`: lấy equity cuối cùng của từng năm UTC; năm đầu (2022) so với `initial_capital`; các năm sau so với equity cuối năm trước.

---

## 4. Request API chính xác

`POST /api/v4/backtest` với Bearer token (`DASHBOARD_AUTH_TOKEN`):

```json
{
  "preset": "CRYPTO_TECH_CORE",
  "pairs": ["BTC-USDT","ETH-USDT","SOL-USDT","NVDA","GOOGL","AAPL","MSFT","META","AMZN","AMD","TSLA"],
  "allocation_mode": "rotation",
  "strategy_preset": "ROTATION_1D",
  "bars": 1825,
  "initialCapitalUsd": 1000,
  "rebalance_days": 7,
  "top_k": 3,
  "buffer_k": 2,
  "crypto_max_slots": 1,
  "tech_max_slots": 3,
  "portfolio_target_vol": 0.22
}
```

(Gửi snake_case hoặc camelCase đều được; `BacktestRequest` có alias. `preset` tự điền pairs nếu `pairs` bỏ trống.)

Expected: HTTP 200, `mode="rotation"`, `strategyPreset="ROTATION_1D"`, metrics như mục 1.

---

## 5. Cách tái lập

### 5.1. Offline từ dữ liệu đã export (không cần mạng/API)
```bash
# Từ workspace root
cargo run -q -p engine --example repro_rotation_5y -- \
  trade_logic/rotation-review/data/rotation_5y_daily_candles.json
```
Script: `scripts/repro_rotation_5y.rs` (cũng nằm ở `crates/engine/examples/repro_rotation_5y.rs`). Nó gọi thẳng `engine::v4_rotation::run_rotation_backtest(&series, &RotationBacktestConfig::default())` với dữ liệu JSON trong bundle. Kết quả đã chạy ra đúng:
```
finalUsd=1556.951843590887, totalReturnPct=55.69518435908869,
maxDdPct=22.486783693751, sharpe=0.5663070933568788,
tradesCount=797, rebalanceCount=253, feesPaidUsd=134.82727272415838
yearly: 2022=-22.47294051256099, 2023=17.41610048890534,
2024=41.3148986898334, 2025=31.405432277176757, 2026=-7.892934843482601
```
(Khác biệt số thập phân cuối so với API là do API round JSON; cùng công thức.)

### 5.2. Qua API thật
```bash
cargo build -p api
# Tạo env tạm từ .env (KHÔNG in token), override:
#   DASHBOARD_PORT=8796, DASHBOARD_HOST=127.0.0.1, DATA_DIR=<temp>/data,
#   NETWORK=Arbitrum, MODE=DRY_RUN, EXECUTION_MODE=DRY_RUN, STRATEGY_VERSION=V4
# Chạy target/debug/api.exe với ATH_ENV_FILE=<temp env>
# Rồi POST /api/v4/backtest như JSON mục 4.
```
- Cold run lần đầu (fetch OKX + Yahoo thật) mất ~7–8 giây trên máy test; warm cache SQLite ~2.4 giây.
- UI: mở Dashboard → tab “Kiểm thử lịch sử” → chọn preset “Khuyến nghị: 3 Crypto + 8 Tech” → số nến 1825 (5 năm) → “Chạy kiểm thử”.
- Test suite liên quan:
  ```bash
  cargo test -p engine --lib v4_rotation
  cargo test -p engine --lib v4_portfolio
  cargo test -p api v4_live
  ```

---

## 6. Vì sao có thể lệch so với kết quả >150% của AI khác — hãy đối chiếu các điểm này

1. **`dd_budget_scale` bổ sung**: code hiện nhân thêm `dd_budget_scale = (0.23 - dd)/(0.23 - 0.15)` vào `total_scale`. Đây **không nằm trong công thức gốc spec** (`w_final = w_i * min(max_total_exposure, vol_scale * dd_scale)`) mà được thêm để giữ MaxDD thực tế <25%. Khi bỏ hệ số này (dùng đúng công thức gốc), cùng bộ dữ liệu/engine cho kết quả đo được: **+118.96%**, MaxDD **25.44%**, Sharpe **0.8157** (vẫn chưa tới >150%, nhưng đây là khác biệt lớn nhất về mức exposure).
2. **Chi phí**: mỗi chiều 10 bps (fee 5 + slippage 5). Nếu AI khác bỏ phí/trượt giá hoặc chỉ trừ 1 lần khi mở–đóng, lợi nhuận sẽ cao hơn rõ rệt.
3. **Mô hình giữ vị thế giữa các kỳ rebalance**: code dùng constant-mix hàng ngày (weights cố định). Khi đổi sang drift theo giá giữa các kỳ rebalance (buy-and-hold thực), cùng cấu hình + budget ramp cho **+53.72%**, MaxDD 22.53%, Sharpe 0.5551. Nếu AI khác dùng drift hoặc rebalance khác lịch (không neo thứ Tư, mà đếm từ ngày đầu dữ liệu) sẽ lệch.
4. **Cách xử lý cuối tuần/ngày lễ của Tech**: code forward-fill close Tech cho đủ lịch UTC nhưng chỉ rebalance khi có ít nhất 1 Tech có nến thật; nếu AI khác bỏ Tech khỏi những ngày không giao dịch hoặc dùng lịch riêng từng mã, kết quả khác.
5. **Cash Shield**: code thoát vị thế ngay cả giữa kỳ rebalance khi `close <= EMA50`; nếu chỉ kiểm tra ở kỳ rebalance, drawdown/returns khác.
6. **Lịch sử & universe**: 11 mã cố định trong 5 năm, bắt đầu `2021-12-20` (ngay sau đỉnh crypto cuối 2021) đến `2026-12-18`; dữ liệu Tech từ Yahoo `quote.close` (không dùng `adjclose`). Đổi ngày bắt đầu/kết thúc, dùng adjusted close hay universe khác (ví dụ thêm AVGO/NFLX/PLTR/TSM) sẽ ra số khác (preset `CRYPTO_TECH_EXPANDED` trên cùng dữ liệu/cấu hình hiện cho **+35.99%**, MaxDD 22.97%, Sharpe 0.442).
7. **Ràng buộc & sizing**: `crypto_max_slots=1`, `tech_max_slots=3`, `top_k=3`, `buffer_k=2`, inverse-vol floor 0.08, cap 0.40, vol target 0.22 clamp [0.25,1.0], DD start 15% k=4 floor 0.35. Nếu AI khác bỏ sector cap/top_k hoặc dùng equal-weight/full exposure, lợi nhuận có thể tăng mạnh (kèm drawdown/rủi ro cao hơn).
8. **Lookahead/price fill**: code dùng close ngày `t` cho tín hiệu và thực thi ở close ngày `t` (zero-lookahead theo spec: “signals use closes up to day t, weights applied at UTC close”). Nếu AI khác thực thi ở open ngày `t+1` hoặc dùng close t+1, kết quả khác.
9. **Reference trong spec gốc**: bảng của spec ghi Rotation 1D `reb=7d, K=3, buf=2, cap C=1/T=3, σ*=22%`: **$1,567.04 (+56.7%), MaxDD 21.9%, Sharpe 0.65**. Kết quả hiện tại (+55.70%, 22.49%, 0.566) khá sát spec gốc. Nếu AI khác ra >150%, cần kiểm tra lại universe/period/cost/DD brake/cash shield/sizing họ dùng — rất có thể khác một trong các mục trên.

**Điểm nghi vấn số 1 để kiểm tra chéo**: thử với AI kia xem họ có áp dụng `dd_budget_scale`/DD brake không, có trừ 10bps mỗi chiều không, có giới hạn `crypto_max_slots=1` và `top_k=3` không, và có thực thi ở close cùng ngày không. Nếu họ bỏ DD budget + bỏ sector cap hoặc dùng toàn bộ vốn, kết quả có thể vượt 150% nhưng MaxDD cũng sẽ khác.

---

## 7. Danh sách file trong bundle

- `crates/engine/src/v4_rotation.rs` — backtest rotation 1D, lịch rebalance, phí, metrics, yearly returns
- `crates/engine/src/v4_portfolio.rs` — eligibility, sector caps, hysteresis, inverse-vol, vol-target, DD brake/budget/halt
- `crates/engine/src/v4_basket.rs` — phân loại Crypto/Tech/Other, preset rổ, advisor rules
- `crates/engine/src/v4_donchian.rs` — preset Donchian 4H (chiến lược phụ)
- `crates/engine/src/db.rs` — schema/cache SQLite (`daily_candles_cache`)
- `crates/api/src/v4_live.rs` — handler `/api/v4/backtest`, rotation request/response
- `crates/api/src/feeds.rs` — fetch OKX 1Dutc + Yahoo Finance 1D, cache, stale
- `scripts/repro_rotation_5y.rs` — ví dụ offline đọc JSON dữ liệu và gọi engine
- `data/rotation_5y_daily_candles.json` — dữ liệu nến 1D thô đã dùng (11 mã, 1,825 ngày UTC; Tech chỉ có 1,255 phiên thật)
- `results/rotation_result_5y.json` — toàn bộ response JSON 5 năm (equityCurve, trades, rebalances, notes)
- `results/metrics_repro_from_data.txt` — output lần chạy reproducer offline
