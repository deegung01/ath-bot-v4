# NOTES — KIỂM CHỨNG BỘ THẮNG (1D + 2 NĂM 1H) + ĐIỀU TRA SAFETY20 (task t_91bf8f4b)

Trạng thái: ĐANG CHẠY. Mỗi đợt 1 mục, cập nhật ngay khi xong. Mọi chỗ KHÔNG CHẮC ghi rõ ⚠.

## Đợt A — điều tra SAFETY20 (COST_SAFETY_MULT) — phép kiểm có răng

- Hiện trạng từ lượt trước: `SAFETY20` (COST_SAFETY_MULT=2.0) ≡ BASE từng chữ — `build/p9/sweep_1h.csv:22-23` (train 167 entry / −16,08 bps / vốn cuối 18,2869; test 38 / +36,88 / 21,7826).
- Cơ chế ghi đè đọc từ harness (`engine/tests/backtest_year_1d.rs`, KHÔNG đụng engine/src):
  - `apply_overrides` có khoá `COST_SAFETY_MULT` (dòng ~234) — khoá lạ PANIC ⇒ ghi đè khoá đúng từ vựng không thể bị nuốt lặng lẽ.
  - `run_scenario` truyền `cost_safety_mult: env.cost_safety_mult` vào `required_target_bps` (dòng ~793-807) ⇒ chuỗi ghi đè → cổng kinh tế CÓ NỐI.
  - Cổng chặn: `engine/src/gates.rs:466-483 economics_valid` — `planned_target_bps >= required_target_bps` else `INSUFFICIENT_ECONOMIC_EDGE`.
- Số mấu chốt (từ `build/p9/backtest_year_1d.md:751-755`, notional 25 USD): round-trip = 20,79 bps ⇒ `required = 20,79 × mult + 30`.
  - required(1,5 BASE) = 61,2 bps · required(2,0) = 71,6 bps — đều < sàn spacing MIN_SPACING_BPS=110 ⇒ kỳ vọng KHÔNG ràng buộc bộ nào ⇒ SAFETY20 ≡ BASE là ĐÚNG (không phải ghi đè chết).
  - required(10) = 237,9 bps ⇒ ràng buộc MỘT PHẦN (chặn chu kỳ có planned < 237,9).
  - required(1000) = 20.820 bps ⇒ chặn TOÀN BỘ ⇒ 0 entry.
- File quét: `build/p9/_sweep_safety_teeth.json` — 4 bộ `SAFETY_M01` (0,1) / `SAFETY_M10` (10,0) / `SAFETY_M20_RERUN` (2,0 — nhãn mới để không bị resume bỏ qua, dòng cũ `sweep_1h.csv:22-23` GIỮ NGUYÊN) / `SAFETY_M1000` (1000,0).
- Phép kiểm răng: `ARGX_BT_TEETH_LABELS=SAFETY_M01,SAFETY_M1000` — 2 bộ này NẾU cho số GIỐNG nhau ⇒ ghi đè KHÔNG ăn ⇒ PANIC ĐỎ (cơ chế sẵn của harness, brief §1.4). 0,1 vs 1000 cách nhau 4 bậc độ lớn trên cùng khoá — không thể trùng nếu ghi đè ăn.
- Lệnh chạy: fixture 1H ghim sha `031a37ed7a3c2af53a6976b46cfdc763ec08ab6466c5ed7fce65cec859aedfc3`, CSV APPEND vào `build/p9/sweep_1h.csv`, log `build/p9/_sweep_run_safety_teeth.log`. **XONG 02:52 UTC — `test result: ok. 3 passed; 0 failed` (2568,61s), EXIT=0.**
- KẾT QUẢ (CSV `sweep_1h.csv` 42→49 dòng, APPEND 8 dòng mới, sha `031a37ed…` khớp mọi dòng — python kiểm):
  - `SAFETY_M01` (0,1): ≡ BASE từng chữ (167/38 entry, −16,08/+36,88) — cổng kinh tế KHÔNG bắn lần nào.
  - `SAFETY_M10` (10,0): train **2 entry** (net +386,56 bps/lệnh), test **0 entry** — gate `INSUFFICIENT_ECONOMIC_EDGE × 5815` train / `× 2509` test ⇒ biến CHẠY THẬT vào `required_target_bps`.
  - `SAFETY_M20_RERUN` (2,0): ≡ BASE từng chữ (python so 5 cột với `SAFETY20` cũ `sweep_1h.csv:22-23`: identical cả train lẫn test) — dòng cũ GIỮ NGUYÊN.
  - `SAFETY_M1000` (1000): 0 entry mọi split, vốn đứng 25,0000 — gate bắn `× 5834/2509`.
  - **`TEETH OK: 'SAFETY_M01' ≠ 'SAFETY_M1000' trên 16 cột metrics × 2 split ⇒ cơ chế ghi đè CÓ ĂN`** (log `_sweep_run_safety_teeth.log`).
- **KẾT LUẬN SAFETY20 (trả lời điểm nghi ①)**: ghi đè KHÔNG hỏng — hỏng thì M01 vs M1000 phải trùng nhau (chúng KHÁC nhau cực đại). `COST_SAFETY_MULT=2.0` cho `required = 20,79 × 2,0 + 30 = 71,6 bps` < planned target sàn ~110 bps (MIN_SPACING_BPS) ⇒ bất đẳng thức cổng `planned ≥ required` đúng ở MỌI chu kỳ ⇒ biến không ràng buộc bộ nào trong dataset này ⇒ **SAFETY20 ≡ BASE là kết quả ĐÚNG, không phải lỗi ghi đè**. Ngưỡng bắt đầu ràng buộc ≈ mult 4 (required vượt planned phổ biến ~110–121; xác nhận bằng M10 = 237,9 bps chặn gần hết). Chéo xác thực cùng cổng: NETPROFIT90 (required 121,2) đã bắn `× 5255` train ở lượt trước.

## Đợt B — xác nhận 1D (đợt 3 của lượt quét, bổ sung đủ 5 bộ) — **XONG 02:01 UTC**

- ⚠ Đính chính task body: đợt 3 KHÔNG phải "chưa hề chạy" — đã chạy 07:47 với 3 bộ (BASE/STOP400/S400_H72), CSV `build/p9/sweep_1d_confirm.csv` 6 dòng, log `_sweep_run_batch3_1d.log` kết thúc `3 passed; 0 failed; 4,71s` (xem `notes_sweep.md` mục "Đợt 3"). Task body viết từ thông tin cũ (chỉ đọc `sweep_1h.csv` 40 dòng 1H).
- **Đã chạy lại đủ 5 bộ** (`_sweep_1d_confirm5.json`) vào CSV MỚI `build/p9/sweep_1d.csv` (11 dòng = header + 10), log `build/p9/_sweep_run_1d_confirm.log` kết thúc `3 passed; 0 failed; 12,68s`; sha `df720463…` khớp mọi dòng (python kiểm); file cũ `sweep_1d_confirm.csv` GIỮ NGUYÊN.
- **3 bộ cũ TRÙNG KHỚP từng chữ** `sweep_1d_confirm.csv` (BASE −102,84/+204,76 · STOP400 −44,21/+204,76 · S400_H72 −56,28/+178,78; vốn cuối train/test khớp 1e-6) ⇒ rerun deterministic ✓.
- 2 bộ mới (NET bps/lệnh train/test · vốn cuối NET train/test USD):
  - `1D_SPACING200`: **≡ 1D_BASE từng chữ** (−102,84/+204,76 · 11,7377/14,4460) — spacing 1D nằm ở trần MAX_SPACING_BPS=400 (ATR% ngày lớn), nâng sàn 110→200 không ràng buộc bộ nào ⇒ cùng họ hiện tượng SAFETY20 (biến không chạm), KHÔNG phải ghi đè chết (sẽ có bằng chứng răng đợt A).
  - `1D_ATR16`: −84,84/+91,71 · 14,6684/15,8443 — train TỐT hơn BASE (−102,84→−84,84) nhưng test XẤU hơn hẳn (+204,76→+91,71, chỉ 5 lệnh test) ⇒ ATR16 không phải hướng đi trên 1D.
- File quét: `build/p9/_sweep_1d_confirm5.json` (5 bộ, vốn mặc định 25). Fixture 1D ghim sha `df7204638fa2f8896360fcec8bc9f8c61073909521bea119425348264b301762` (đã sha256sum khớp). Log: `build/p9/_sweep_run_1d_confirm.log`.
- Kỳ vọng 3 bộ cũ chạy lại cho số TRÙNG `sweep_1d_confirm.csv` (cùng engine/fixture, deterministic) — nếu lệch ⇒ ⚠ báo đỏ ngay.

## Đợt C — KIỂM CHỨNG NHIỀU PHA trên 2 NĂM 1H

- Fixture `build/p9/fixtures/candles_2years_1h.json`: 17.520 nến closed_only (meta.count khớp, ts 2024-11-02 → 2026-11-02), sha256 `bc2d7f98ab9dfabb4e3949c4a33847b05bd381ce2186ab969e1a152cc26f4762` (đã sha256sum khớp ghim đề bài).
- Split harness tự tính (log run1): 17.121 chu kỳ có quyết định ⇒ train [399, 12382] (11.984) · test [12383, 17519] (5.137) — 70/30 theo thời gian.
- Chạy 2 lượt (≤3 bộ/lượt, MỘT tiến trình nặng một lúc): run1 `2Y_BASE / 2Y_STOP400 / 2Y_S400_H72` (`_sweep_2y_run1.json`, log `_sweep_run_2y_run1.log`), run2 `2Y_ATR16 / 2Y_S400_H72_SP200` (`_sweep_2y_run2.json`, log `_sweep_run_2y_run2.log`).
- CSV APPEND: `build/p9/sweep_2y_1h.csv` (file mới).
- **RUN 1 XONG 03:52 UTC** (`_sweep_run_2y_run1.log`, `test result: ok. 3 passed; 0 failed`, 3328,69s ≈ 55,5 phút; ~19 phút/bộ — harness tính feature trên cửa sổ O(n²) nên 17,5k nến nặng gấp ~4,7 lần 8,7k nến, KHÔNG phải 2×): CSV 6 dòng, sha `bc2d7f98…` khớp mọi dòng (python kiểm). NET bps/lệnh (train/test) · vốn cuối NET (train/test):
  - `2Y_BASE`: 404 lệnh **−13,27** / 94 lệnh **−1,33** · 11,6012 / 11,4457 — **LỖ ở CẢ HAI tập** (test cũng âm!).
  - `2Y_STOP400`: 416 / **−12,68** · 95 / **+2,18** · 11,8093 / 12,4771 — nhẹ hơn BASE cả 2 tập, chiều khớp 1 năm nhưng biên độ gần 0.
  - `2Y_S400_H72`: 418 / **−11,75** / 12,7234 · 95 / **+6,82** / 14,3442 — tốt nhất CẢ HAI tập trong run1; MaxDD test 5.209 bps (nhỏ nhất).
- **RUN 2 XONG 05:00 UTC** (`_sweep_run_2y_run2.log`, `test result: ok. 3 passed; 0 failed`, 2271,61s): CSV đủ 10 dòng, sha khớp mọi dòng, không trùng (python kiểm).
  - `2Y_ATR16`: 256 lệnh / **−19,72** / 12,3791 · 83 / +0,42 / 12,6198 — train tệ nhất bảng ⇒ LOẠI (khớp chiều 1 năm: ATR16 làm train tệ hơn).
  - `2Y_S400_H72_SP200` (STOP_MAX=400;HOLD=72;SPACING_MIN=200): 264 / −12,98 / **16,4357** · 50 / **+20,33** / **18,9765** — vốn cuối NET cao nhất CẢ HAI tập, MaxDD test thấp nhất (3.859,92). Toàn kỳ 25 → 18,9765 (−24,1%) vs BASE −54,2%.

## ⚠ SỰ CỐ GIỮA RUN — đã xử lý và xác minh

- **09:31:56-58 local** (giữa đợt A), một phiên KHÁC (không phải task này) sửa `engine/tests/backtest_year_1d.rs` (2693 → 2724 dòng) và `engine/src/chain/signer.rs`. Đợt C run1 vì thế **recompile** (log: `Compiling engine … 1m 51s`) và chạy trên harness đã sửa.
- **Xác minh không mất số**: chạy lại 3 bộ 1D (BASE/STOP400/S400_H72) trên binary MỚI vào CSV tạm rồi xoá — **12 cột metrics × 6 dòng TRÙNG KHỚP tuyệt đối** với `sweep_1d_confirm.csv` sinh bởi binary cũ 07:47 ⇒ thay đổi chỉ là FORMAT (xịnh dòng), ngữ nghĩa sweep (split 70/30, CSV append, teeth, ghi đè) không đổi ⇒ TẤT CẢ số trong task này hợp lệ và so sánh được. Đã flag `hotspot:` lên comment task cho chủ dự án xác nhận ai đã đụng `engine/src/chain/signer.rs`.

## Báo cáo cuối

- `build/p9/backtest_sweep_validation.md` — **XONG 05:05 UTC**: (a) SAFETY20 = ghi đè CÓ ĂN (teeth OK), 2,0 không ràng buộc (required 71,6 < planned ~110) ⇒ ≡ BASE là ĐÚNG; (b) bảng 1D 5 bộ; (c) bảng 2 năm 5 bộ — KHÔNG bộ nào lãi cả 2 tập, tốt nhất S400_H72_SP200 (−24,1% toàn kỳ vs BASE −54,2%); (d) S400_H72 KHÔNG phải khớp nhiễu (chiều lặp lại 3/3 khung) nhưng CON SỐ LÃI 1 năm là pha-đặc-thu; (e) cảnh báo + đề xuất: phương án A giữ nguyên `.env` (khuyến nghị), phương án B S400+H72+SP200 chỉ để giảm tốc độ đốt vốn PAPER — KHÔNG tự đổi `.env`.
