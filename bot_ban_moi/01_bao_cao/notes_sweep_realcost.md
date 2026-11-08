# NOTES — SWEEP LẠI VỚI CHI PHÍ THẬT (REAL/POOL_ONLY) + PROXY BỘ LỌC XU HƯỚNG (task t_f2699404)

Trạng thái: ĐANG CHẠY. Mỗi đợt 1 mục, cập nhật ngay khi xong (lượt trước worker kẹt 5 giờ mất phần cuối). Mọi chỗ KHÔNG CHẮC ghi rõ ⚠.

## Đợt 0 — sửa harness (KHÔNG đụng engine/src) — BẮT ĐẦU 17:45 local (10:45 UTC) 2026-11-02

- File sửa DUY NHẤT: `engine/tests/backtest_year_1d.rs` (được phép — luật chỉ cấm `engine/src/**` + `engine/tests/backtest_report.rs`).
- Thêm HỒ SƠ CHI PHÍ theo BRIEF_SWEEP_REALCOST.md §0:
  - `ARGX_BT_COST_PROFILE=CONSERVATIVE|REAL|POOL_ONLY` — preset 5 input chi phí (label ghi cột `cost_profile` CSV);
  - 5 biến ghi đè lẻ: `ARGX_BT_QUOTE_FEE` · `ARGX_BT_QUOTE_IMPACT_BPS` · `ARGX_BT_EXIT_MARGIN_BPS` · `ARGX_BT_GAS_PRICE_WEI` · `ARGX_BT_QUOTE_GAS_UNITS` (biến nào đặt thì thắng preset);
  - `CONSERVATIVE` = đúng các hằng số cũ (fee 500 / impact 1,0 / margin theo `.env` / gas 20e6 wei / 96 318 units) ⇒ lượt cũ tái lập được.
  - REAL = impact 2,5 (đo chain) + margin 0 + gas 20e6 ⇒ vòng ≈ 13,6 bps tại $25. POOL_ONLY = REAL + gas 0 ⇒ ≈ 10,03 bps.
- Thêm PROXY BỘ LỌC XU HƯỚNG: `ARGX_BT_TREND_FILTER=off|sma200` — bật `sma200` ⇒ harness BỎ qua intent ENTRY khi `close < SMA200` (SMA trên nến ĐÃ ĐÓNG), EXIT giữ nguyên. CHỈ tầng replay — engine chưa có bộ lọc này (đề bài §2).
- CSV sweep thêm 8 CỘT CUỐI: `cost_profile,quote_fee,quote_impact_bps,exit_margin_bps,gas_price_wei,quote_gas_units,trend_filter,entries_blocked_trend` (append cuối ⇒ 16 cột metrics của phép kiểm răng không xê dịch).
- Resume sweep giờ khớp theo (label, params, **cost_profile**, **trend_filter**, fixture_sha) — chạy cùng nhãn khác hồ sơ KHÔNG bị bỏ qua nhầm.
- Kế hoạch chạy (≤3 bộ/lượt, MỘT tiến trình nặng một lúc):
  1. Smoke+đợt 4 gộp: 1D × S400_H72_SP200 × {CONSERVATIVE, REAL, POOL_ONLY} (~90 s) — smoke cơ chế + teeth POOL_ONLY≠CONSERVATIVE trong 1 CSV;
  2. Đợt 1a: 2Y × {BASE, S400_H72_SP200} × REAL (~38 phút);
  3. Đợt 1b: 2Y × {BASE, S400_H72_SP200} × POOL_ONLY (~38 phút);
  4. Đợt 1c: 2Y × BASE × CONSERVATIVE — kiểm TÁI LẬP số cũ (`sweep_2y_1h.csv` 2Y_BASE: train −13,27 bps / 11,6012 · test −1,33 / 11,4457) — lệch ⇒ ⚠ báo đỏ;
  5. Đợt 2: 2Y × S400_H72 × REAL (~19 phút);
  6. Đợt 3: 1 năm 1H × {BASE, S400_H72_SP200} × REAL (~10 phút);
  7. Đợt 5 (nếu còn thời gian): 2Y × BASE × REAL × sma200 ("off" = dòng đợt 1a).
- CSV: `build/p9/sweep_realcost.csv` (file MỚI, APPEND). Log: `build/p9/_sweep_realcost_*.log`.

## Đợt 0b — kết quả build + smoke 1D (gộp đợt 4) — XONG 10:56 UTC 2026-11-02

- Build test target: `Finished test profile in 55.94s` — 0 lỗi, 0 cảnh báo mới (chỉ sửa `engine/tests/backtest_year_1d.rs`).
- Smoke = chạy luôn ĐỢT 4: 1D × S400_H72_SP200 × {CONSERVATIVE, REAL, POOL_ONLY}, mỗi hồ sơ 1 tiến trình, CSV `sweep_realcost.csv` 6 dòng (38 cột), log `_sweep_realcost_1d_*.log`, `3 passed; 0 failed` ×3.
- **BẰNG CHỨNG RĂNG (dán 2 dòng CSV cùng bộ, khác hồ sơ — yêu cầu task §1)**:
  - `1D_S400_H72_SP200` train CONSERVATIVE: net **−56.28** bps/lệnh · vốn cuối 15.5850 · exit_margin 10.00 · gas 20000000
  - `1D_S400_H72_SP200` train POOL_ONLY: net **−45.49** bps/lệnh · vốn cuối 17.2580 · exit_margin 0.00 · gas 0 ⇒ KHÁC nhau ⇒ ghi đè chi phí CÓ ĂN.
  - REAL nằm giữa: −49.28 (delta CONSERVATIVE→REAL = +7,00 bps ≈ bỏ biên 10 + impact +1,5/chiều − gas giữ nguyên; REAL→POOL_ONLY = +3,79 bps = gas).
- Gross bps GIỐNG TUYỆT ĐỐI giữa 3 hồ sơ (−35.49 train / +199.57 test) ⇒ cùng tập lệnh, cổng kinh tế không đổi → khác biệt thuần chi phí (đúng thiết kế).
- CONSERVATIVE 1D trùng từng chữ số cũ `sweep_1d_confirm.csv` (S400_H72: −56,28/+178,78; SP200 không ràng buộc trên 1D) ⇒ đường mặc định tái lập được ✓.
- 1D test split LÃI cả 3 hồ sơ (+178,78…+189,57 bps/lệnh) nhưng train LỖ (−45…−56) — mẫu 1D đã biết là pha-đặc-thu, đánh giá chính ở 2 năm 1H.

## Đợt 1a — 2 năm 1H × {BASE, S400_H72_SP200} × REAL — **XONG 11:35 UTC** (2099,94s, `3 passed; 0 failed`, EXIT=0)

- NET bps/lệnh (train/test) · vốn cuối NET (train/test) — so với CONSERVATIVE (CSV cũ `sweep_2y_1h.csv`, cùng fixture `bc2d7f98…`, cùng số lệnh ⇒ cùng tập lệnh):
  - `2Y_BASE`: 404 lệnh **−6.27** / 11.6712→**18.6712** · 94 / **+5.67** / **20.1395** (CONSERVATIVE: −13.27/11.6012 · −1.33/11.4457 ⇒ delta **+7,00 bps** cả 2 tập).
  - `2Y_S400_H72_SP200`: 264 / **−5.98** / **21.0557** · 50 / **+27.33** / **24.4715** (CONSERVATIVE: −12.98/16.4357 · +20.33/18.9765 ⇒ delta **+7,00 bps** cả 2 tập).
- **Điểm mới quan trọng**: dưới phí THẬT (REAL), test split của CẢ HAI bộ đều LÃI (+5,67 / +27,33 bps/lệnh) — nhưng train vẫn LỖ (−6,27 / −5,98). Toàn kỳ: BASE 25→20,14 (−19,4%), SP200 25→24,47 (−2,1%).
- Gross bps giữ nguyên so CONSERVATIVE (cùng tập lệnh — cổng kinh tế không chặn thêm dưới hồ sơ REAL, khớp dự đoán required 50,4 bps < planned ~110).

## Đợt 1b — 2 năm 1H × {BASE, S400_H72_SP200} × POOL_ONLY — **XONG 12:13 UTC** (2108,07s, `3 passed; 0 failed`, EXIT=0)

- `2Y_BASE`: 404 / **−2.48** / **22.4960** · 94 / **+9.45** / **24.8496** (delta REAL→POOL_ONLY = **+3,79 bps** cả 2 tập = đúng 2×gas+setup tại $25).
- `2Y_S400_H72_SP200`: 264 / **−2.19** / **23.5551** · 50 / **+31.11** / **27.4443** — vốn cuối TOÀN KỲ 27,44 (+9,8% so vốn 25) nhưng train split vẫn −2,19 bps/lệnh (gần hòa, vẫn âm).
- Cùng số lệnh (404/94 · 264/50) và gross giữ nguyên ⇒ 3 hồ sơ cùng tập lệnh, khác thuần chi phí.

## Đợt 1c — 2 năm 1H × BASE × CONSERVATIVE (kiểm tái lập) — **XONG 12:33 UTC** (1062,56s, EXIT=0)

- `2Y_BASE` CONSERVATIVE trên harness ĐÃ SỬA: train **−13.27** / **11.6012** · test **−1.33** / **11.4457** — TRÙNG TỪNG CHỮ số cũ `sweep_2y_1h.csv` ⇒ sửa harness KHÔNG đổi đường mặc định ✓.
- **Cặp răng trên cùng bộ 2Y (yêu cầu task §1 — 2 dòng CSV `sweep_realcost.csv`)**:
  - `2Y_BASE` train CONSERVATIVE: net **−13.27** bps/lệnh · vốn cuối 11.6012 (exit_margin 10.00, gas 20000000)
  - `2Y_BASE` train POOL_ONLY: net **−2.48** bps/lệnh · vốn cuối 22.4960 (exit_margin 0.00, gas 0) ⇒ KHÁC ⇒ ghi đè CÓ ĂN.

## Đợt 2 — 2 năm 1H × S400_H72 × REAL — **XONG 12:55 UTC** (1292,98s, EXIT=0)

- `2Y_S400_H72`: 418 / **−4.75** / **20.0384** · 95 / **+13.82** / **23.3217** (CONSERVATIVE cũ: −11.75/12.7234 · +6.82/14.3442 ⇒ delta +7,00 cả 2 tập ✓).

## Đợt 3 — 1 năm 1H × {BASE, S400_H72_SP200} × REAL — **XONG 13:08 UTC** (736,28s, EXIT=0)

- `1Y_BASE`: 167 / **−9.08** / **21.2094** · 38 / **+43.88** / **25.3488** (CONSERVATIVE cũ `sweep_1h.csv`: −16.08/18.2869 · +36.88/21.7826 ⇒ delta +7,00 ✓).
- `1Y_S400_H72_SP200`: 105 / **−15.06** / **21.0480** · 18 / **+65.83** / **23.9257** — test lãi lớn nhưng chỉ 18 lệnh (mẫu mỏng); train lỗ sâu hơn BASE.

## Đợt 5 — PROXY BỘ LỌC XU HƯỚNG: 2 năm 1H × BASE × REAL × sma200 — **XONG 13:47 UTC** (2492,50s, `3 passed; 0 failed`, EXIT=0)

- `2Y_BASE` REAL +TREND sma200: train **40 lệnh** (chặn 3.750 intent) / **−60.58** bps/lệnh / 18.9417 · test **13 lệnh** (chặn 1.225) / **+99.02** / 22.1599.
- So dòng off (đợt 1a): lệnh thực giảm 404→40 (train), 94→13 (test); lệnh sống sót train lỗ SÂU HƠN mỗi lệnh (−60,58 vs −6,27) ⇒ SMA200 không chọn lệnh tốt hơn, chỉ chọn ÍT lệnh hơn (tổng lỗ train giảm nhẹ 25→18,94 vs 25→18,67; MaxDD train 6.388→3.002).
- ⚠ Bất thường: lượt này chạy 2.492s vs 1.038s cho cùng bộ ở đợt 1a — chưa rõ nguyên nhân (nghi môi trường/Defender sau ~3 giờ chạy liền). Không ảnh hưởng tính đúng: cùng binary, fixture ghim sha, EXIT=0, số khớp mô hình.
- Cột `entries_blocked_trend` đếm INTENT bị chặn (kể cả ý định lặp lại khi vẫn flat) — KHÔNG phải số lệnh giảm; báo cáo ghi rõ cả hai.

## TỔNG KẾT LƯỢT (14:00 UTC 2026-11-02)

- Đã chạy ĐỦ 5 đợt theo brief: smoke+đợt 4 (1D × 3 hồ sơ) · đợt 1a/1b/1c (2Y × REAL/POOL_ONLY/CONSERVATIVE) · đợt 2 (2Y S400_H72 REAL) · đợt 3 (1Y × REAL) · đợt 5 (SMA200). CSV 24 dòng (12 bộ × train/test, sha khớp mọi dòng — python kiểm, không trùng số trên cùng bộ).
- Teeth ✓ (2 cặp), tái lập ✓ (2Y_BASE + 1D CONSERVATIVE trùng số cũ từng chữ), 7/7 lượt `3 passed; 0 failed; EXIT=0`.
- Kết luận chính: **KHÔNG bộ nào lãi ở CẢ train lẫn test dưới phí thật** (train luôn âm, tốt nhất −2,19 bps POOL_ONLY); test lãi mỏng dưới REAL nhưng train gross (4,7–9,0 bps) < chi phí trần 10,0 bps ⇒ lỗ là toán học, tham số không chữa được. Báo cáo `backtest_sweep_realcost.md` §0–§6.
