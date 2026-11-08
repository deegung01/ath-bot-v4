# NOTES — QUÉT THAM SỐ 1H (task t_54b0cdf0)

## Đợt 0 — teeth STOP1 vs STOP800 (worker cũ đã xong, worker thứ 3 chỉ xác minh lại bằng chứng)
- Worker trước đã chạy xong trước khi chết giữa đợt 0/1. Bằng chứng đọc lại từ artefact (không chạy lại):
  - `build/p9/_sweep_run_batch0_teeth.log` kết thúc: `test result: ok. 3 passed; 0 failed` (537.06s, compile test profile 23.43s) và dòng `TEETH OK: 'STOP1' ≠ 'STOP800' trên 16 cột metrics × 2 split ⇒ cơ chế ghi đè CÓ ĂN`.
  - 2 dòng làm bằng chứng (trích từ log cargo THẬT):
    - `SWEEP STOP1 (STOP_MAX_BPS=1) → train: 1 entry / 0 đóng · net 0.00 bps/lệnh · vốn cuối NET 15.5183 · test: 0 entry / 0 đóng · net 0.00 bps/lệnh · vốn cuối NET 18.7249 · 270.4s`
    - `SWEEP STOP800 (STOP_MAX_BPS=800) → train: 167 entry / 167 đóng · net -16.08 bps/lệnh · vốn cuối NET 18.2869 · test: 38 entry / 37 đóng · net 36.88 bps/lệnh · vốn cuối NET 21.7826 · 266.4s`
  - `build/p9/sweep_1h.csv` có header + 4 dòng (STOP1 train/test, STOP800 train/test), fixture sha `031a37ed…` khớp ghim 1H.
- Split: 8760 nến 1H → 8361 chu kỳ có quyết định → train [399,6250] (5852) · test [6251,8759] (2509).
- Quan sát ban đầu (để xếp hạng sau): STOP800 test = **+36.88 bps/lệnh NET** (38 entry, 78.4% win) nhưng train = **−16.08 bps/lệnh** (167 entry) — cùng bộ tham số thắng test thua train ⇒ dấu hiệu cần cẩn thận overfit khi quét tiếp.

## Đợt 1a — OAT (BASE, STOP400, STOP200, STOPMIN150, HOLD336) — XONG (đọc lại từ CSV, KHÔNG chạy lại)
- Bằng chứng: `build/p9/sweep_1h.csv` đủ 14 dòng = 7 bộ × (train,test); fixture sha `031a37ed7a3c…` khớp ghim 1H mọi dòng. Log `build/p9/_sweep_run_batch1a_oat.log` bị cắt giữa chừng (worker cũ chết) nhưng CSV APPEND đúng thiết kế nên KHÔNG mất số liệu; timestamp CSV 21:43→22:01 UTC (~4,4 phút/bộ trên 1H).
- Số liệu NET từ CSV (bps/lệnh · vốn cuối NET USD · MaxDD bps):

| bộ | train entry | train net bps | train vốn cuối | test entry | test net bps | test vốn cuối | test MaxDD |
|---|---|---|---|---|---|---|---|
| STOP1 | 1 | 0.00 | 15.5183 | 0 | 0.00 | 18.7249 | 2113.12 |
| STOP800 ≡ BASE | 167 | −16.08 | 18.2869 | 38 | +36.88 | 21.7826 | 1022.74 |
| BASE (none) | 167 | −16.08 | 18.2869 | 38 | +36.88 | 21.7826 | 1022.74 |
| STOP400 | 171 | −10.67 | 20.4383 | 38 | +36.88 | 23.9340 | 934.67 |
| STOP200 | 1 (gate `DATA_INVALID × 5851`) | 0.00 | 15.5183 | 0 | 0.00 | 18.7249 | 2113.12 |
| STOPMIN150 | 178 | −25.33 | 13.7291 | 52 | +24.65 | 16.9561 | 1622.00 |
| HOLD336 | 164 | −16.99 | 18.0338 | 38 | +32.48 | 20.9454 | 1176.42 |

- Phát hiện cấu trúc (đọc từ CSV):
  - **BASE ≡ STOP800 từng chữ** ⇒ `.env` hiện hành đã có `STOP_MAX_BPS=800` (mốc BASE là chính nó). STOP400 cho test GIỐNG HẾT BASE (38 lệnh, cùng bps) — chỉ khác vốn cuối vì train tốt hơn (−10.67 so −16.08) cho điểm xuất phát test cao hơn; tức trên test STOP400 không đổi hành vi giao dịch.
  - **STOP1 ≡ STOP200** ⇒ `STOP_MAX_BPS=200` làm config vô hiệu: gate đếm `DATA_INVALID × 5851` trong train (stop_max quá chật so với sàn/đích), bot gần như không giao dịch (1 entry, 0 đóng) ⇒ bộ chết, không xếp hạng được.
  - **STOPMIN150 (cắt lỗ sát hơn) TỆ hơn BASE ở CẢ HAI tập** (train −25.33 vs −16.08; test +24.65 vs +36.88) — siết STOP_MIN chỉ ra thêm lệnh thua sớm.
  - **HOLD336** nhỉnh win-rate test (81.1%) nhưng net bps thấp hơn BASE (+32.48 vs +36.88) — không đáng.
  - **CẢNH BÁO hệ thống: MỌI bộ chạy được đều LỖ trên train (−10.67…−25.33) và LÃI trên test (+24.65…+36.88)**. Nghịch đảo train/test này KHÔNG đổi chiều theo tham số ⇒ khả năng cao là cửa sổ test (30% cuối năm) thuận lợi cho chiến lược (regime/thị trường), không phải do bộ tham số "tốt". Xếp hạng theo test phải đọc kèm dấu hiệu này.
  - Regime (cột CSV): 100% lệnh của mọi bộ nằm ở `sideways` (volatile/trend_up/down/quiet = 0 entry); `volatile` bị cổng chặn hoàn toàn (`REGIME_BLOCKED × 11` ở train) ⇒ lỗ KHÔNG đến từ mua dìm trong volatile.

## Đợt 1b — OAT (ATR16, SPACING200, NETPROFIT90, SAFETY20, STOP200MIN150) — XONG (orchestrator chạy nền, worker #5 chỉ đọc kết quả)
- Bằng chứng: `build/p9/sweep_1h.csv` đủ 25 dòng (header + 24 dữ liệu) gồm đủ 10 dòng mới ATR16/SPACING200/NETPROFIT90/SAFETY20/STOP200MIN150 × (train,test); fixture sha `031a37ed…` khớp ghim 1H mọi dòng. Log `build/p9/_sweep_run_batch1b_oat.log` kết thúc `test result: ok. 3 passed; 0 failed … finished in 1407.69s` (~4,7 phút/bộ); timestamp CSV 23:14→23:33 UTC.
- Số liệu NET từ CSV (bps/lệnh · vốn cuối NET USD · MaxDD bps), so BASE (train −16.08 / test +36.88; vốn cuối 18.2869 / 21.7826):

| bộ | train entry | train net bps | train vốn cuối | test entry | test net bps | test vốn cuối | test MaxDD |
|---|---|---|---|---|---|---|---|
| ATR16 (GRID_ATR_MULT=1.6) | 119 | −23.03 | 18.1474 | 35 | +43.74 | 21.9490 | 990.65 |
| SPACING200 (MIN_SPACING_BPS=200) | 101 | −30.02 | 17.4206 | 18 | +53.01 | 19.7573 | 918.51 |
| NETPROFIT90 (MIN_NET_PROFIT_BPS=90) | 30 | −95.49 | 17.8380 | 0 (chết) | 0.00 | 17.8380 | 0.00 |
| SAFETY20 (COST_SAFETY_MULT=2.0) | 167 | −16.08 | 18.2869 | 38 | +36.88 | 21.7826 | 1022.74 |
| STOP200MIN150 (STOP_MAX=200;STOP_MIN=150) | 213 | −24.59 | 11.9054 | 57 | +20.45 | 14.8196 | 1644.35 |

- Phát hiện cấu trúc (trả lời đúng 3 câu worker brief giao):
  - **ATR16 có đổi R:R như kỳ vọng?** Chỉ một nửa: test +43.74 bps/lệnh (trên BASE +36.88, WR 76.5%) — R:R cải thiện trên cửa sổ test; NHƯNG train LỖ SÂU hơn (−23.03 vs −16.08; gates train `STOP_ATR × 43` — lệnh thua bị giữ/cắt muộn hơn trên lưới rộng). Vốn cuối train 18.1474 < BASE 18.2869 ⇒ KHÔNG phải hướng giảm lỗ train.
  - **NETPROFIT90/SAFETY20 có giảm entry thua sớm không?** NETPROFIT90: KHÔNG — entry giảm 167→30 nhưng thua/lệnh SÂU gấp ~6 (−95.49) và test CHẾT hẳn (0 entry; `INSUFFICIENT_ECONOMIC_EDGE × 2502` test, `× 5255` train) ⇒ siết cổng kinh tế lọc SAI chiều. SAFETY20: ≡ BASE TỪNG CHỮ (cùng entries/wins/bps/vốn cuối) — hoặc override khoá `COST_SAFETY_MULT` không ăn, hoặc hệ số 1.5→2.0 không ràng buộc bộ nào trong năm nến này (CẦN XÁC MINH — không dùng làm biến lưới đợt 2).
  - **STOP200MIN150 còn chết gate DATA_INVALID như STOP200 một mình không?** KHÔNG — gates không có DATA_INVALID nào (ENTRY_READY × 213 train / 57 test). STOP200 một mình chết vì STOP_MAX(200) < STOP_MIN mặc định 300 ⇒ dải clamp vô hiệu; thêm STOP_MIN=150 làm dải [150,200] hợp lệ. Nhưng số liệu TỆ hơn BASE cả 2 tập (train −24.59; vốn cuối train 11.9054 = xấu nhất đợt) ⇒ khẳng định lại 1a: stop chặt = thêm lệnh thua sớm.
  - Regime: như 1a — 100% entry ở `sideways` (volatile/trend/quiet = 0 entry mọi bộ, cả train lẫn test); NETPROFIT90 train thêm `REGIME_BLOCKED × 18`. Lỗ KHÔNG đến từ volatile.
  - **Bộ tốt nhất hiện tại = STOP400 (đợt 1a)**: train −10.67 (tốt nhất bảng), test giữ +36.88, vốn cuối test 23.9340 (cao nhất bảng) ⇒ neo lưới đợt 2 quanh STOP400.

## Đợt 2 — lưới quanh STOP400 (worker #5 chọn; orchestrator sẽ launch)
- File lưới: `build/p9/_sweep_batch2_grid.json` — 8 bộ (đã dựng bằng python json.dump, khuôn giống `_sweep_batch1b_oat.json`): `S350_H48, S350_H72, S350_H96, S400_H48, S400_H72, S500_H48, S500_H72, S500_H96` = STOP_MAX_BPS {350,400,500} × MAX_HOLD_HOURS {48,72,96}. Bỏ tổ hợp S400_H96 vì ≡ STOP400 đã đo ở 1a ⇒ giữ đúng ≤ 8 bộ/lượt.
- **LÝ DO chọn 2 biến** (luật worker brief: ưu tiên biến có cơ hội GIẢM LỖ TRAIN, đừng tối đa hoá số test):
  1. **STOP_MAX_BPS ∈ {350,400,500}** — biến duy nhất giảm LỖ TRAIN mà không hao test: 800 (BASE, −16.08) → 400 (−10.67, tốt nhất bảng, test giữ +36.88); 200 chết vì dải vô hiệu và STOPMIN150 tệ hơn ⇒ optimum khả năng quanh 400. Dò 350 (hướng "càng thấp càng tốt" còn dư địa tới trần STOP_MIN=300) và 500 (xem độ dốc có quay lại hay không). KHÔNG dò ≤300 vì va STOP_MIN mặc định 300 ⇒ nguy cơ dải clamp vô hiệu như STOP200.
  2. **MAX_HOLD_HOURS ∈ {48,72,96}** — HOLD336 (14 ngày) tệ hơn BASE 96h ở cả 2 tập (−16.99/+32.48) ⇒ gradient "ngắn hơn = tốt hơn" chưa được dò dưới 96; 48/72 có cơ hội cắt lệnh chết sớm hơn ⇒ giảm lỗ train. Giữ 96 làm neo trong lưới để so cùng cặp stop mới.
  - Bỏ: GRID_ATR_MULT (ATR16 làm train tệ hơn: −23.03), MIN_SPACING_BPS (SPACING200 vốn cuối CẢ 2 tập đều tệ hơn), MIN_NET_PROFIT_BPS (chết test hoàn toàn), COST_SAFETY_MULT (≡ BASE, không tín hiệu).
- Lệnh orchestrator sẽ chạy (giữ NGUYÊN mẫu env của 1b — chỉ đổi `ARGX_BT_SWEEP`; CSV append tiếp `build/p9/sweep_1h.csv`, fixture/sha ghim 1H không đổi):
  `ARGX_BT_SWEEP=build/p9/_sweep_batch2_grid.json cargo test -p engine --test backtest_year_1d > build/p9/_sweep_run_batch2_grid.log 2>&1`
  (kỳ vọng khi xong: CSV 41 dòng = header + 40 dữ liệu; ~35 phút cho 8 bộ × ~4,4 phút; giữa run CSV đứng 25 dòng là BÌNH THƯỜNG — harness chỉ append MỘT lần cuối run.)
- **ĐÃ LAUNCH 07:05 bởi orchestrator (nhịp này)**: nền `proc_253bc0cb75b3` (bash pid 8196) + exe test `backtest_year_1d-21c4ded7` pid 10016, `persist_on_release` — KHÔNG phụ thuộc session nào (bài học worker #4). Env thực tế: `ARGX_BT_FIXTURE=<abs>/candles_year_1h.json` + `ARGX_BT_EXPECT_SHA256=031a37ed…` + `ARGX_BT_SWEEP=build/p9/_sweep_batch2_grid.json` (ghim sha để sai fixture ⇒ ĐỎ ngay). Watchdog PASS 07:06: log `build/p9/_sweep_run_batch2_grid.log` — compile 18,23s, `backtest_chay_toan_bo…` no-op đúng thiết kế (có SWEEP ⇒ không đè báo cáo 1D), `fixture_duoc_chi_dinh_khong_doi` ok, sweep chạy >60s. Dự kiến xong ~07:40.
- **KẾT QUẢ ĐỢT 2 (xong 07:40, log `_sweep_run_batch2_grid.log` kết thúc `test result: ok. 3 passed; 0 failed … finished in 2161.34s`)**: CSV `sweep_1h.csv` đủ **41 dòng** (header + 40 = 20 bộ × train/test; python kiểm: không thiếu, không trùng, sha `031a37ed…` khớp mọi dòng). NET bps/lệnh (train / test):
  - `S400_H72`: **−10.72 / +42.29** — train tốt nhất cả bảng (cùng mốc STOP400), vốn cuối test **24.5439 = cao nhất bảng**, MaxDD test 936. **BỘ THẮNG LƯỚI.**
  - `S500_H72` −12.20/+42.29 · `S350_H72` −15.40/+42.29 (test giống nhau 39 lệnh, khác nhau ở train) · `S500_H96` −12.14/+36.88 · `S350_H96` −15.32/+36.88.
  - Cả ba `*_H48` test GIỐNG HẾT nhau +17.70 (41 lệnh, wr 70.7%) — hold 48h chi phối tới mức stop 350/400/500 không còn tác dụng trên test ⇒ hold quá ngắn = tệ.
  - Gradient rõ: H48 (+17.70) < H96 (+36.88) < H72 (+42.29) trên test; train tốt nhất quanh stop 400–500.
- Cảnh báo đọc kết quả đợt 2: vẫn phải đối chiếu cặp train/test — mọi bộ đợt 1 LỖ train/LÃI test (cửa sổ test thuận lợi), nên bộ thắng đợt 2 chỉ đáng tin nếu GIẢM LỖ TRAIN mà không làm test xấu đi rõ rệt. S400_H72 thỏa cả hai: giảm lỗ train −16.08→−10.72 VÀ test không xấu (+36.88→+42.29).

## Đợt 3 — xác nhận trên fixture 1D
- **XONG 07:47**: 3 bộ `1D_BASE / 1D_STOP400 / 1D_S400_H72` (`build/p9/_sweep_batch3_1d.json`), CSV riêng `build/p9/sweep_1d_confirm.csv` (ARGX_BT_CSV), fixture 1D ghim sha `df7204…`; log `_sweep_run_batch3_1d.log` kết thúc `test result: ok. 3 passed; 0 failed; 0 ignored … finished in 4.71s` (nhanh vì 1D chỉ 280+120 nến quyết định). CSV đủ **6 dòng** (3 bộ × train/test), sha `df720463…` khớp ghim 1D mọi dòng (python kiểm).
- NET bps/lệnh (train / test) — **chiều khớp 1H ⇒ giảm khả năng "khớp nhiễu" 1H**:
  - `1D_BASE`: −102.84 / +204.76 (51 / 6 lệnh), vốn cuối test 14.4460.
  - `1D_STOP400`: **−44.21** / +204.76 (59 / 6 lệnh), vốn cuối test 21.0368 — giảm lỗ train ~57% so BASE, test không đổi.
  - `1D_S400_H72`: −56.28 / +178.78 (63 / 14 lệnh), vốn cuối test **22.0550 cao nhất** — nhiều lệnh test hơn (14 vs 6) như kỳ vọng hold 72h trên 1D ≈ ~3 ngày.
- Giới hạn đợt 3: 1D chỉ ~400 chu kỳ quyết định, test chỉ 6–14 lệnh ⇒ dùng để xác nhận CHIỀU (STOP400 giảm lỗ train, S400_H72 nhiều lệnh/vốn cuối test cao nhất), KHÔNG đủ làm bằng chứng độ tin cậy.
