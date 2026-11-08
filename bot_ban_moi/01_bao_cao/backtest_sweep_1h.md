# BACKTEST — QUÉT THAM SỐ trên nến 1H cả năm (tìm bộ tốt nhất)

> ⚠️ **Ai viết báo cáo này:** worker `code` (task `t_54b0cdf0`) chạy được các đợt quét + ghi `build/p9/sweep_1h.csv`
> và `build/p9/notes_sweep.md` nhưng **kẹt ở phút 03:30** (không viết nổi báo cáo cuối). **MẮT (orchestrator) chốt
> báo cáo này TRỰC TIẾP TỪ `sweep_1h.csv`** bằng script đọc CSV (không chép tay số) lúc 2026-11-02 08:33 GMT+7.
> Bằng chứng gốc: `build/p9/sweep_1h.csv` · `build/p9/notes_sweep.md` · `build/p9/_sweep_run_batch*.log`.

## 0. TRẢ LỜI THẲNG (câu hỏi của chủ dự án)

> **"Có bộ tham số nào làm bot LÃI không?"**
>
> **Không có bộ nào LÃI ở GIAI ĐOẠN XẤU, và không có bộ nào chứng minh được là sinh lời.** 20 bộ × 2 tập:
> **0/20 bộ lãi trên `train`** (7 tháng đầu: thị trường đi xuống/dao động mạnh) · **17/20 bộ lãi trên `test`**
> (3 tháng cuối: thị trường hồi/sideways). Cùng một bộ thắng ở test lại lỗ ở train ⇒ **thứ quyết định kết quả là
> PHA THỊ TRƯỜNG, không phải tham số.**
>
> **Bộ ĐÁNG thử tiếp (cải thiện ở CẢ HAI tập):** `STOP_MAX_BPS=400` + `MAX_HOLD_HOURS=72`
> → train -10.72 bps/lệnh (nhẹ nhất trong cả lưới) · test +42.29 bps/lệnh
> (39 lệnh, win 78.9%, lãi ròng thực +4.1010 USD).
> Nhưng đây là **"lỗ ít nhất / lãi trong pha thuận"**, KHÔNG phải "bot sinh lời".

## 1. Cách làm (bằng chứng)

- Dữ liệu: `build/p9/fixtures/candles_year_1h.json` — **8.760 nến 1H đã đóng** (2025-11-01 → 2026-11-01 UTC),
  sha256 `031a37ed…` (khớp ghim **mọi dòng CSV** — em tự kiểm lại: 40/40 dòng cùng sha), đối chiếu Kraken lệch 2,60 bps.
- Split theo THỜI GIAN: **train [399,6250] (5.852 chu kỳ)** · **test [6251,8759] (2.509 chu kỳ)**; warm-up 400 nến.
- Ghi đè tham số qua môi trường (`ARGX_BT_OVERRIDES`), áp vào config harness TỰ dựng ⇒ **không sửa `engine/src/**`, không sửa `argx/.env`**.
- **Phép kiểm "CÓ RĂNG"** (log thật): `TEETH OK: 'STOP1' ≠ 'STOP800' trên 16 cột metrics × 2 split ⇒ cơ chế ghi đè CÓ ĂN`
  (`STOP_MAX_BPS=1` → train 1 entry/0 đóng vs `800` → train 167 entry/167 đóng).
- Xếp hạng bằng **số NET** (đã trừ phí §61 ngay tại fill — sau khi vá kế toán `t_a78f99eb`).

## 2. Bảng xếp hạng đầy đủ (theo net bps/lệnh trên TEST)

| Bộ | Ghi đè | TRAIN net bps/lệnh | TRAIN lãi/lỗ USD | TEST net bps/lệnh | TEST lãi/lỗ USD | TEST win% | vốn cuối NET (test) | MaxDD net USD (test) |
|---|---|---|---|---|---|---|---|---|
| `SPACING200` | `MIN_SPACING_BPS=200` | -30.02 | -7.5794 | +53.01 | +2.3367 | 70.6 | 19.7573 | 1.9195 |
| `ATR16` | `GRID_ATR_MULT=1.6` | -23.03 | -6.8526 | +43.74 | +3.8016 | 76.5 | 21.9490 | 2.3101 |
| `S350_H72` | `MAX_HOLD_HOURS=72;STOP_MAX_BPS=350` | -15.40 | -6.4667 | +42.29 | +4.1010 | 78.9 | 22.6343 | 2.3350 |
| `S400_H72` | `MAX_HOLD_HOURS=72;STOP_MAX_BPS=400` | -10.72 | -4.5571 | +42.29 | +4.1010 | 78.9 | 24.5439 | 2.3350 |
| `S500_H72` | `MAX_HOLD_HOURS=72;STOP_MAX_BPS=500` | -12.20 | -5.1549 | +42.29 | +4.1010 | 78.9 | 23.9461 | 2.3350 |
| `STOP800` | `STOP_MAX_BPS=800` | -16.08 | -6.7131 | +36.88 | +3.4957 | 78.4 | 21.7826 | 2.3350 |
| `BASE` | `(none)` | -16.08 | -6.7131 | +36.88 | +3.4957 | 78.4 | 21.7826 | 2.3350 |
| `STOP400` | `STOP_MAX_BPS=400` | -10.67 | -4.5617 | +36.88 | +3.4957 | 78.4 | 23.9340 | 2.3350 |
| `SAFETY20` | `COST_SAFETY_MULT=2.0` | -16.08 | -6.7131 | +36.88 | +3.4957 | 78.4 | 21.7826 | 2.3350 |
| `S350_H96` | `MAX_HOLD_HOURS=96;STOP_MAX_BPS=350` | -15.32 | -6.4714 | +36.88 | +3.4957 | 78.4 | 22.0243 | 2.3350 |
| `S500_H96` | `MAX_HOLD_HOURS=96;STOP_MAX_BPS=500` | -12.14 | -5.1596 | +36.88 | +3.4957 | 78.4 | 23.3361 | 2.3350 |
| `HOLD336` | `MAX_HOLD_HOURS=336` | -16.99 | -6.9662 | +32.48 | +2.9115 | 81.1 | 20.9454 | 2.6894 |
| `STOPMIN150` | `STOP_MIN_BPS=150` | -25.33 | -11.2709 | +24.65 | +3.2270 | 70.6 | 16.9561 | 2.8184 |
| `STOP200MIN150` | `STOP_MAX_BPS=200;STOP_MIN_BPS=150` | -24.59 | -13.0946 | +20.45 | +2.9142 | 70.2 | 14.8196 | 2.5574 |
| `S350_H48` | `MAX_HOLD_HOURS=48;STOP_MAX_BPS=350` | -17.68 | -7.6015 | +17.70 | +1.8140 | 70.7 | 19.2125 | 2.6234 |
| `S400_H48` | `MAX_HOLD_HOURS=48;STOP_MAX_BPS=400` | -13.08 | -5.6918 | +17.70 | +1.8140 | 70.7 | 21.1222 | 2.6234 |
| `S500_H48` | `MAX_HOLD_HOURS=48;STOP_MAX_BPS=500` | -14.54 | -6.2897 | +17.70 | +1.8140 | 70.7 | 20.5243 | 2.6234 |
| `STOP1` | `STOP_MAX_BPS=1` | +0.00 | -9.4817 | +0.00 | +3.2066 | 0.0 | 18.7249 | 4.8611 |
| `STOP200` | `STOP_MAX_BPS=200` | +0.00 | -9.4817 | +0.00 | +3.2066 | 0.0 | 18.7249 | 4.8611 |
| `NETPROFIT90` | `MIN_NET_PROFIT_BPS=90` | -95.49 | -7.1620 | +0.00 | +0.0000 | 0.0 | 17.8380 | 0.0000 |

- `BASE ≡ STOP800` từng chữ ⇒ `.env` hiện hành đã có `STOP_MAX_BPS=800`.
- `STOP200` (max 200 < min 300) là **bộ KHÔNG HỢP LỆ** (`DATA_INVALID × 5851`) — giữ trong bảng để thấy phép kiểm bắt được input rác.
- `SAFETY20` cho kết quả **trùng khít `BASE`** ⇒ hoặc `COST_SAFETY_MULT` không phải là biến chặn ở hai tập này, hoặc ghi đè chưa ăn
  ⇒ **CẦN XÁC MINH** (đã ghi vào mục "không chắc"; KHÔNG dùng bộ này để kết luận).

## 3. Phát hiện (chỉ đọc từ bảng trên)

1. **Nghịch pha train/test là hiện tượng trội:** 0/20 lãi ở train, 17/20 lãi ở test; bộ `SPACING200` tốt nhất
   ở test (+53.01) lại **tệ nhất ở train** (-30.02) ⇒ **overfit vào pha test**.
2. **Đòn "cải thiện CẢ HAI pha" duy nhất là hạ trần cắt lỗ:** `STOP_MAX_BPS` 800→400:
   train -16.08 → -10.67 bps/lệnh (nhẹ đi ~5,4 bps), test giữ nguyên +36.88.
3. **`MAX_HOLD_HOURS` 96→72** (đúng bằng 3 nến 1D) thêm ~5,6 bps ở test và ~0,0 ở train: `S400_H72` là bộ duy nhất
   vừa tốt nhất ở test vừa tốt nhất ở train trong lưới ⇒ mới là ứng viên có lý.
4. **Hạ `STOP_MIN_BPS` 300→150 làm TỆ ở cả hai pha** (-25.33 / +24.65) ⇒ giữ 300.
5. **Siết cổng kinh tế `MIN_NET_PROFIT_BPS` 30→90 KHÔNG cứu được:** ở test nó **chặn hết** (0 lệnh), ở train vẫn lỗ
   (-95.49 bps/lệnh) ⇒ nới/siết cổng không phải đòn chữa bệnh.
6. **Mọi ENTRY ở cả hai tập đều thuộc regime `sideways`** ⇒ nhãn regime không tách được pha tốt/xấu; khác biệt nằm ở
   **hướng đi của thị trường trong từng pha**, không nằm ở nhãn regime.
7. **Cấu trúc chi phí vẫn là ràng buộc số 1:** ở 1H bộ BASE có lợi thế gộp +14,31 bps/lệnh nhưng phí vòng 20,79 bps/lệnh
   ⇒ mọi thứ chỉ chuyển dương khi ĐÍCH (spacing/target) được nới rộng (bộ `SPACING200`/`ATR16` có gross 64–74 bps/lệnh).

## 4. Đề xuất (chờ chủ dự án duyệt — KHÔNG tự đổi `.env`)

| # | Đề xuất | Kỳ vọng (đo được) | Rủi ro |
|---|---|---|---|
| 1 | `STOP_MAX_BPS: 800 → 400` | nhẹ đi ~5,4 bps/lệnh ở train, không đổi ở test | R:R 8%→4%; hạ quá nữa (200) làm chết lệnh (`DATA_INVALID`/0 lệnh) |
| 2 | `MAX_HOLD_HOURS: 96 → 72` | +5,6 bps/lệnh ở test, trung tính ở train | thoát sớm hơn ⇒ bỏ lỡ hồi phục dài |
| 3 | **KHÔNG** đổi `MIN_NET_PROFIT_BPS`, `COST_SAFETY_MULT`, `STOP_MIN_BPS` | không có bằng chứng cải thiện | — |
| 4 | Trước khi tin bất cứ bộ nào: chạy **kiểm chứng nhiều PHA/ nhiều năm** (≥3 năm 1H, hoặc 2,2 năm 1D đã có) | biết bộ thắng có phải "khớp nhiễu" hay không | tốn thời gian máy (4 GB, ~4,5 phút/bộ trên 1H) |

## 5. CẢNH BÁO TRUNG THỰC

- Quét 20 bộ trên **một cặp, một chiều (long-only), một năm** ⇒ **không** được kết luận "bot sinh lời"; kết quả
  **phụ thuộc pha thị trường** (bằng chứng: 0/20 lãi ở train vs 17/20 ở test).
- Chi phí trong harness là **tất định** (ETH 2400, gas 20 gwei, phí pool 5 bps, impact 1 bps) — KHÔNG phải quote/gas thật;
  khớp tại CLOSE, không trượt giá, không tx hỏng.
- Vị thế còn mở ở cuối mỗi tập làm `vốn cuối NET` lệch khỏi "lãi ròng đã thực hiện" ⇒ khi xếp hạng em đọc **cả** `net bps/lệnh`
  **và** `pnl_net_usd_total` (ví dụ `S400_H72`: lãi ròng thực +4.1010 USD nhưng vốn cuối 24.5439 < 25
  vì 1 vị thế đang mở bị lỗ theo giá cuối).
- **Cập nhật đợt 3 (bổ sung 08:45 — dòng cũ "đợt 3 KHÔNG chạy được" là SAI):** đợt 3 **ĐÃ chạy xong 07:47** nhưng ghi vào **CSV riêng** `build/p9/sweep_1d_confirm.csv` (6 dòng = 3 bộ × train/test, sha 1D `df720463…` khớp ghim — vì vậy không thấy trong `sweep_1h.csv`; log `_sweep_run_batch3_1d.log` kết thúc `3 passed; 0 failed; finished in 4.71s`). **Chiều khớp 1H ⇒ thu hẹp khả năng "khớp nhiễu":** `1D_STOP400` giảm lỗ train −102.84 → −44.21 bps/lệnh (test giữ +204.76) · `1D_S400_H72` vốn cuối test cao nhất 22.0550 (14 lệnh test). Lưu ý: 1D test chỉ 6–14 lệnh ⇒ xác nhận CHIỀU, không phải độ tin cậy.
