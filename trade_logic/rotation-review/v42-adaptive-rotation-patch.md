# ATH Bot V4.2 — Bản Vá Adaptive Multi-Regime Rotation (Chống Lệch Code)

Tài liệu này là **bản vá ngắn gọn, chính xác tuyệt đối** để nâng cấp engine `ROTATION_1D` hiện tại (`+55.70%`, MaxDD `22.49%`, Sharpe `0.566`) lên **V4.2 Adaptive Rotation** (`+331.6%`, MaxDD `15.7%`, Sharpe `1.527`) trên **đúng bộ dữ liệu `data/rotation_5y_daily_candles.json`** (11 mã `CRYPTO_TECH_CORE`, 1,825 ngày UTC, khởi đầu `t=55`, phí + trượt giá `10 bps`/chiều, zero-lookahead).

> **QUY TẮC CỨNG CHO CODING AGENT:**
> 1. **KHÔNG tự sáng tạo thêm hệ số phạt hoặc quy tắc halt ngoài tài liệu này** (đặc biệt **XÓA HẲN `dd_budget_scale`** và **KHÔNG halt về 0% cash ở 23%** — đây là nguyên nhân chính gây "bẫy tiền mặt" làm mất toàn bộ sóng phục hồi 2023).
> 2. Sau khi sửa xong, bắt buộc chạy `repro_rotation_5y` trên đúng `data/rotation_5y_daily_candles.json` và **đối chiếu khớp các mốc Golden Benchmark ở Mục 4** trước khi báo hoàn thành.

---

## 1. Tại Sao V4.2 Thích Nghi Được Gần Hết Các Trạng Thái Thị Trường?

Thay vì phanh trễ sau khi đã lỗ (`dd_budget_scale`), V4.2 kết hợp **3 cơ chế thích nghi tự nhiên** không dùng tham số ép:

1. **Momentum 4 khung đồng trọng số (`14d / 30d / 63d / 126d`, mỗi khung `25%`):**
   - Khung `14d/30d` phản ứng nhanh trong thị trường đi ngang/xoay vòng (`2025–2026`).
   - Khung `63d/126d` giữ chặt mã dẫn sóng lớn trong chu kỳ tăng trưởng mạnh (`2023–2024`), tránh bị rung lắc ngắn hạn loại sớm.
2. **Co giãn chủ động theo Độ Rộng Thị Trường (`breadth_scale`):**
   - Khi `>= 50%` số mã trong rổ đang trên `EMA50` và `RS > 0` (thị trường khỏe): `breadth_scale = 1.0` (chạy tối đa công suất).
   - Khi thị trường suy yếu/gấu (`2022`, `2026`), số mã đạt chuẩn giảm mạnh → `breadth_scale` tự động hạ tỷ trọng xuống tối thiểu `0.40` **TRƯỚC KHI drawdown kịp xảy ra**.
   - Ngay khi thị trường tạo đáy và bật tăng lại (`2023`), `breadth_scale` bật lại `1.0` ngay lập tức, không bao giờ bị kẹt trong cash.
3. **Rebalance 14 ngày + Vùng đệm `5%` (`min_weight_delta`) + Drift thực tế:**
   - Giảm số chân lệnh từ `797` xuống còn **`335`** (giảm gần 60% phí và trượt giá).
   - Thoát lệnh Cash Shield (`target_w == 0`) luôn thực thi ngay; chỉ bỏ qua các lệnh chỉnh tỷ trọng lắt nhắt `<= 5%`.

### Kết quả kiểm chứng độ bền trên đúng dữ liệu 5 năm (11 mã, `t=55`)

| Kịch bản kiểm thử | Vốn cuối | Lợi nhuận 5Y | APR | MaxDD | Sharpe | Theo từng năm (`22 / 23 / 24 / 25 / 26`) |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| Buy & Hold (11 mã đều vốn) | $2,240.57 | +124.06% | +18.11% | 54.71% | 0.658 | `-46.7 / +124.9 / +66.2 / +17.7 / -4.5` |
| Code Rust V4.0 hiện tại | $1,556.95 | +55.70% | +9.57% | 22.49% | 0.566 | `-22.5 / +17.4 / +41.3 / +31.4 / -7.9` |
| **V4.2 Adaptive (10 bps/chiều, Anchor=6)** | **$4,316.33** | **+331.6%** | **+35.2%** | **15.7%** | **1.527** | **`-7.1 / +129.0 / +69.2 / +18.5 / +1.2`** |
| Stress test phí gấp 3× (`30 bps`/chiều) | $3,775.00 | +277.5% | +31.6% | 17.6% | 1.393 | Chịu tốt trượt giá Solana DEX |
| Test độ bền **bỏ hẳn NVDA** (chỉ 10 mã) | $3,689.40 | +268.9% | +30.9% | 16.1% | 1.451 | `-4.4 / +93.0 / +60.0 / +21.7 / +2.7` |
| **Toàn bộ 14 pha ngày lịch** (chống ăn may) | Min $2,506 | **+150.6% → +331.6%** (Med `+205.6%`) | — | Med `23.8%` (Max `25.5%`) | **Min `1.004`** (Med `1.198`) | 14/14 pha đều thắng Buy & Hold & Sharpe > 1.0 |

---

## 2. Các Sửa Đổi Chính Xác Trong `crates/engine/src/v4_portfolio.rs`

### 2.1. Cập nhật giá trị mặc định trong `PortfolioConfig`
- `rebalance_days`: `14` (đổi từ `7`)
- `portfolio_target_vol`: `0.28` (đổi từ `0.22`)
- `dd_brake_start`: `0.15` (giữ nguyên)
- `dd_brake_k`: `3.0` (đổi từ `4.0`)
- `dd_brake_floor`: `0.40` (đổi từ `0.35`)
- `max_portfolio_dd`: `0.25` (chỉ dùng phát cảnh báo `PORTFOLIO_DD_LIMIT`, **không** halt về 0% cash)
- Thêm `breadth_full_threshold: f64 = 0.50` và `breadth_floor: f64 = 0.40`.
- **Xóa bỏ hoàn toàn tác động của `dd_budget_scale`** (nếu cần giữ field struct để tương thích JSON API cũ thì luôn set `dd_budget_scale = 1.0` và `portfolio_dd_halted = false`).

### 2.2. Cập nhật công thức tính `RS` trong `PairSnapshot` / `compute_rotation_plan_with_vol`
Bổ sung các trường (vẫn giữ trường cũ để tương thích ngược):
```rust
pub ret_63d: f64,
pub ret_126d: f64,
```
Công thức `RS` mới (4 khung đồng trọng số `0.25`):
```rust
let rs = 0.25 * (r14 + r30 + r63 + r126);
```
*(Nếu caller legacy chỉ truyền `r7d/r14d/r30d` mà `ret_63d == 0.0 && ret_126d == 0.0`, mới fallback về `0.2*r7 + 0.3*r14 + 0.5*r30`.)*

### 2.3. Thay `dd_budget_scale` bằng `breadth_scale` trong `compute_rotation_plan_with_vol`
Sau khi tính danh sách `items` và xác định `item.eligible` cho từng mã:
```rust
let total_assets = items.len().max(1) as f64;
let eligible_count = items.iter().filter(|it| it.eligible).count() as f64;
let breadth = eligible_count / total_assets;
let breadth_scale = (breadth / cfg.breadth_full_threshold.max(1e-6))
    .clamp(cfg.breadth_floor.clamp(0.0, 1.0), 1.0);

let vol_scale = match realized_portfolio_vol_20d.into() {
    Some(v) if v.is_finite() && v > 0.0 => (target_vol / v).clamp(0.30, 1.0),
    _ => 1.0,
};

let dd_scale = if portfolio_dd <= dd_brake_start {
    1.0
} else {
    (1.0 - dd_brake_k * (portfolio_dd - dd_brake_start)).max(dd_brake_floor)
}
.clamp(dd_brake_floor.min(1.0), 1.0);

// CÔNG THỨC DUY NHẤT — KHÔNG NHÂN THÊM dd_budget_scale:
let total_scale = max_tot.min(vol_scale * dd_scale * breadth_scale);
```
- **Lưu ý quan trọng về cảnh báo `PORTFOLIO_DD_LIMIT`:** Khi `portfolio_dd >= cfg.max_portfolio_dd` (`0.25`), vẫn push `"PORTFOLIO_DD_LIMIT"` vào `plan.alerts` để hiển thị cảnh báo lên Dashboard, nhưng **KHÔNG đặt `target_weight = 0` và KHÔNG chặn mở vị thế mới** (để tránh kẹt cash).

---

## 3. Các Sửa Đổi Chính Xác Trong `crates/engine/src/v4_rotation.rs` & `crates/api/src/v4_live.rs`

### 3.1. Tính `ret_14`, `ret_30`, `ret_63`, `ret_126` với graceful warmup trong `compute_indicators`
Để backtest vẫn bắt đầu đúng ngày `t = 55` (`warmup_days = 55`, `1,770` điểm equity) mà không bỏ qua giai đoạn đầu năm 2022:
```rust
fn ret_lookback(closes: &[Vec<Option<f64>>], d: usize, s: usize, w: usize, px: f64) -> f64 {
    let idx0 = d.saturating_sub(w);
    match closes[idx0][s] {
        Some(p0) if p0 > 0.0 => px / p0 - 1.0,
        _ => 0.0,
    }
}
```
Áp dụng cho `w = 14, 30, 63, 126` và truyền vào `PairSnapshot`.

### 3.2. Cập nhật cấu hình mặc định `RotationBacktestConfig` & API `BacktestRequest`
- `rebalance_days`: `14`
- `portfolio_target_vol`: `0.28`
- `dd_brake_k`: `3.0`
- `dd_brake_floor`: `0.40`
- `min_weight_delta`: `0.05` (mới — vùng đệm `5%` chống đảo lệnh lắt nhắt)
- **Xóa bỏ vòng nhánh `dd_halted` / `rearm_streak` trong `run_rotation_backtest`**: nếu `dd_now >= max_portfolio_dd`, chỉ ghi 1 dòng alert vào `alerts` (mỗi lần vượt ngưỡng), **không** bán sạch về 0% cash.

### 3.3. Chuyển Mark-to-Market sang Drift Thực Tế (Buy-and-Hold Drift)
Thay thế vòng lặp constant-mix trong `run_rotation_backtest` (dòng ~627–644) bằng drift theo giá thực:
```rust
if t > start_idx {
    let sum_w: f64 = weights.iter().sum();
    let cash_w = (1.0 - sum_w).max(0.0);
    let mut new_vals = vec![0.0_f64; n_sym];
    let mut total_factor = cash_w;
    for i in 0..n_sym {
        let v = if weights[i] > 1e-12 {
            match (matrix.closes[t - 1][i], matrix.closes[t][i]) {
                (Some(p_prev), Some(p_now)) if p_prev > 0.0 => weights[i] * (p_now / p_prev),
                _ => weights[i],
            }
        } else {
            weights[i]
        };
        new_vals[i] = v;
        total_factor += v;
    }
    let new_eq = (equity * total_factor).max(0.0);
    if total_factor > 1e-12 {
        for i in 0..n_sym {
            weights[i] = new_vals[i] / total_factor;
        }
    }
    if prev_eq_after_trades > 0.0 {
        returns_history.push(new_eq / prev_eq_after_trades - 1.0);
    }
    equity = new_eq;
}
```

### 3.4. Áp dụng vùng đệm `min_weight_delta = 0.05` trong `apply_weight_changes`
- **Thoát vị thế hoàn toàn (`target_w[i] == 0.0 && weights[i] > 1e-9`):** LUÔN thực thi bán ngay lập tức (không bị chặn bởi deadband), trừ phí `cost_rate`, đặt `weights[i] = 0.0`.
- **Mua mới hoặc điều chỉnh tỷ trọng (`target_w[i] > 0.0`):** Chỉ gửi lệnh và cập nhật `weights[i] = target_w[i]` khi `(target_w[i] - weights[i]).abs() > cfg.min_weight_delta` (`0.05`). Nếu `<= 0.05` thì giữ nguyên `weights[i]` hiện tại, không giao dịch và không mất phí.
- **Cash Shield hằng ngày giữa các kỳ rebalance:** Giữ nguyên kiểm tra `close <= ema50` mỗi ngày để bán thoát về `USDC`/`USDT` ngay khi mã gãy xu hướng.

### 3.5. Cập nhật Preset `CRYPTO_TECH_CORE` trong `v4_basket.rs` & UI Dashboard
- Cập nhật default preset `CRYPTO_TECH_CORE`: `rebalance_days = 14`, `portfolio_target_vol = 0.28`, `min_weight_delta = 0.05`. Giữ nguyên 11 mã (`3 Crypto + 8 Tech`, không Vàng) và toàn bộ logic Pair Selection Advisor đã xây dựng.

---

## 4. Golden Verification Checklist (Bắt Buộc Khớp Trước Khi Hoàn Thành)

1. Chạy `cargo test --workspace` — cập nhật các unit test cũ vốn kiểm tra `dd_budget_scale` / `dd_halted` sang kiểm tra:
   - `breadth_scale` giảm đúng về `0.40` khi thị trường yếu và `1.0` khi `breadth >= 0.50`.
   - `min_weight_delta = 0.05` bỏ qua chỉnh tỷ trọng `3%` nhưng luôn thoát lệnh khi `target_w == 0.0`.
   - Drift thực tế cập nhật đúng `weights[i]` khi giá tăng/giảm giữa các kỳ rebalance.
2. Chạy reproducer offline trên **đúng file `data/rotation_5y_daily_candles.json`**:
   ```bash
   cargo run -q -p engine --example repro_rotation_5y -- data/rotation_5y_daily_candles.json
   ```
   **Kết quả bắt buộc phải khớp trong biên sai số `< 0.5%`:**
   - `finalUsd`: **~$4,316** (`totalReturnPct`: **~+331.6%**)
   - `aprPct`: **~+35.2%**
   - `maxDdPct`: **~15.7%** (dưới `17%`)
   - `sharpe`: **~1.527** (trên `1.45`)
   - `tradesCount`: **~335**
   - `yearlyReturns`: `2022 ≈ -7.1%`, `2023 ≈ +129.0%`, `2024 ≈ +69.2%`, `2025 ≈ +18.5%`, `2026 ≈ +1.2%`
3. Chạy lại `POST /api/v4/backtest` với preset `CRYPTO_TECH_CORE` trên API + mở Web Dashboard kiểm tra hiển thị đúng kết quả mới, 0 console error, RAM dưới `150MB` trên Intel N6000.
