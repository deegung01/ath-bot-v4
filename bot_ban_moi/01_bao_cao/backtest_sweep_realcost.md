# BÁO CÁO — SWEEP LẠI VỚI **CHI PHÍ THẬT** (REAL / POOL_ONLY) + PROXY BỘ LỌC XU HƯỚNG (SMA200)

Task `t_f2699404` · 2026-11-02 · brief `BRIEF_SWEEP_REALCOST.md` · harness `engine/tests/backtest_year_1d.rs`
(KHÔNG đụng `engine/src/**`, KHÔNG đụng `argx/.env`) · CSV **APPEND** `build/p9/sweep_realcost.csv`
(24 dòng = 12 bộ × train/test, 38 cột — thêm `cost_profile` + 5 input chi phí + `trend_filter` + `entries_blocked_trend`)
· logs `build/p9/_sweep_realcost_*.log` · notes `build/p9/notes_sweep_realcost.md`.

Nguồn số chi phí: đo chain THẬT chỉ-đọc `build/probe/probe_fee_tiers_25usd.mjs` (pool 500 = phí vòng 10,03 bps
cho lệnh $25 — rẻ nhất 4 tier ⇒ **pool 5 bps là tối ưu, đổi pool là bế tắc** — chốt lại, đừng thử nữa).

---

## §0. TRẢ LỜI THẲNG CÂU HỎI CỦA CHỦ DỰ ÁN

> **"Dưới phí THẬT (REAL ≈ 13,8 bps/vòng) và trần lạc quan (POOL_ONLY = 10,0 bps/vòng), có bộ nào LÃI ở CẢ train LẪN test không?"**

### **KHÔNG. Không bộ nào lãi ở CẢ train lẫn test — ở MỌI hồ sơ chi phí, MỌI khung dữ liệu.**

- **Train (70% đầu) luôn LỖ** với mọi bộ × mọi hồ sơ: từ **−2,19 bps/lệnh** (2Y S400_H72_SP200, POOL_ONLY — gần
  hòa nhất) tới **−60,58 bps/lệnh** (2Y BASE + bộ lọc SMA200). Dưới hồ sơ "rẻ nhất có thể" (POOL_ONLY) train vẫn âm.
- **Test (30% cuối) LÃI** dưới REAL/POOL_ONLY ở mọi bộ 1H: 2Y +5,67…+31,11 bps/lệnh · 1Y +43,88…+65,83 ·
  1D +185,78…+189,57 — nhưng test của 1Y/1D chỉ có 13–38 lệnh (mẫu mỏng), và test chỉ là 30% CUỐI của quá khứ.
- **Vốn cuối NET tốt nhất toàn kỳ 2 năm**: S400_H72_SP200 × POOL_ONLY = **$27,44 (+9,8% so vốn $25)** —
  nhưng phần lãi đến từ cửa sổ test; cửa sổ train của chính bộ đó vẫn −2,19 bps/lệnh. So mốc cũ
  (CONSERVATIVE) cùng bộ: $18,98 (−24,1%) → thấy rõ chi phí ảo đã ăn bao nhiêu, nhưng **không biến lỗ thành lãi**.
- **Do đâu vẫn lỗ ở train (bảng cổng chặn §108):** KHÔNG phải do cổng chặn sai — cổng kinh tế không bắn lần nào
  (required REAL ≈ 50,4 bps < planned spacing ~110–121 bps; `gate_counts` train 2Y_BASE: `ENTRY_READY × 404` =
  đúng số lệnh đã vào). Nguyên nhân là **toán học thuần**: biên độ bắt được (gross) trên train quá mỏng —

| Bộ (2Y train) | gross bps/lệnh | cần ≥ (REAL) | cần ≥ (POOL_ONLY) | kết luận |
|---|---|---|---|---|
| BASE | 7,52 | 13,79 | 10,00 | thua chi phí cả 2 hồ sơ |
| S400_H72 | 9,04 | 13,79 | 10,00 | thua cả 2 |
| S400_H72_SP200 | 7,81 | 13,79 | 10,00 | thua cả 2 (POOL_ONLY gần hòa nhất) |

  ⇒ Muốn hòa vốn ở train dưới phí thật, bot phải bắt được **≥ ~13,8 bps/lệnh** — không bộ tham số nào trong
  lượt quét đạt được. Tham số không chữa được điều này; chỉ có **đổi bản chất chiến lược** (bắt biên độ lớn hơn
  / ít lệnh hơn / lọc regime thật) mới thay đổi phương trình.

---

## §1. CƠ CHẾ + BẰNG CHỨNG (mọi số dưới đây từ output cargo THẬT)

- **Hồ sơ chi phí** (đều là tham số HARNESS, đúng công thức `economics.rs::round_trip_cost_bps` tại $25):
  | hồ sơ | fee | impact/chiều | exit margin | gas | vòng (RT) tại $25 |
  |---|---|---|---|---|---|
  | CONSERVATIVE | 500 | 1,0 | 10,0 (theo `.env`) | 20e6 wei | **20,79 bps** |
  | REAL | 500 | **2,5** | **0,0** | 20e6 wei | **13,79 bps** |
  | POOL_ONLY | 500 | **2,5** | **0,0** | **0** | **10,00 bps** |
  (gas/side 1,8493 + setup khấu hao 0,0883 bps @ SETUP_AMORTIZATION_TRADES=10 — số tròn khớp 20,79 của brief.)
- **Bằng chứng răng (cơ chế ghi đè CÓ ĂN — dán từ `sweep_realcost.csv`, cùng bộ `1D_S400_H72_SP200` train)**:
  - CONSERVATIVE: net **−56,28** bps/lệnh · vốn cuối 15,5850 (exit_margin 10,00 · gas 20000000)
  - POOL_ONLY: net **−45,49** bps/lệnh · vốn cuối 17,2580 (exit_margin 0,00 · gas 0) ⇒ KHÁC nhau ✓
  - Cặp thứ hai trên 2Y: `2Y_BASE` train CONSERVATIVE **−13,27** vs POOL_ONLY **−2,48** ✓
- **Tái lập được mốc cũ**: `2Y_BASE` CONSERVATIVE chạy lại trên harness ĐÃ SỬA cho **từng chữ** số cũ
  `sweep_2y_1h.csv` (train −13,27/11,6012 · test −1,33/11,4457) ✓; `1D_S400_H72` CONSERVATIVE trùng
  `sweep_1d_confirm.csv` (−56,28/+178,78) ✓ ⇒ sửa harness không đổi đường mặc định.
- **Cùng tập lệnh giữa các hồ sơ**: gross bps và số lệnh GIỐNG TUYỆT ĐỐI giữa 3 hồ sơ trên cùng bộ
  (vd 2Y_BASE: 404/94 lệnh, gross 7,52/19,45) ⇒ khác biệt giữa các hồ sơ là **thuần chi phí**, cổng không đổi.
- Lệnh chạy: mỗi đợt 1 tiến trình `cargo test --test backtest_year_1d` (≤3 bộ/lượt), fixture ghim sha256
  (2Y `bc2d7f98…` · 1Y `031a37ed…` · 1D `df720463…` — khớp MỌI dòng CSV, python kiểm), `test result: ok.
  3 passed; 0 failed` ở CẢ 7 lượt (log `_sweep_realcost_{1d_*,2y_b1a,2y_b1b,2y_b1c,2y_b2,1y_b3,2y_b5_sma}.log`).

## §2. BẢNG TRAIN/TEST (tách cột — net bps/lệnh | vốn cuối NET $ | MaxDD NET bps | lệnh | win%)

### 2 năm 1H (17.520 nến · train 11.984 chu kỳ / test 5.137)

| Bộ | Hồ sơ | train net | train vốn | train MaxDD | train lệnh | train win | test net | test vốn | test MaxDD | test lệnh | test win | nguồn |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 2Y_BASE | CONSERVATIVE | −13,27 | 11,6012 | 8.578 | 404 | 72,5 | −1,33 | 11,4457 | 6.583 | 94 | 73,1 | mới |
| 2Y_BASE | REAL | −6,27 | 18,6712 | 6.388 | 404 | 72,5 | **+5,67** | 20,1395 | 4.134 | 94 | 73,1 | mới |
| 2Y_BASE | POOL_ONLY | −2,48 | 22,4960 | 5.432 | 404 | 72,5 | **+9,45** | 24,8496 | 3.374 | 94 | 73,1 | mới |
| 2Y_S400_H72 | CONSERVATIVE | −11,75 | 12,7234 | 8.389 | 418 | 71,1 | +6,82 | 14,3442 | 5.209 | 95 | 73,7 | mốc cũ |
| 2Y_S400_H72 | REAL | −4,75 | 20,0384 | 6.089 | 418 | 71,1 | **+13,82** | 23,3217 | 3.246 | 95 | 73,7 | mới |
| 2Y_S400_H72_SP200 | CONSERVATIVE | −12,98 | 16,4357 | 7.293 | 264 | 62,5 | +20,33 | 18,9765 | 3.860 | 50 | 68,0 | mốc cũ |
| 2Y_S400_H72_SP200 | REAL | −5,98 | 21,0557 | 6.330 | 264 | 62,5 | **+27,33** | 24,4715 | 3.040 | 50 | 68,0 | mới |
| 2Y_S400_H72_SP200 | POOL_ONLY | −2,19 | 23,5551 | 5.868 | 264 | 62,5 | **+31,11** | **27,4443** | 2.716 | 50 | 68,0 | mới |
| 2Y_BASE (+TREND sma200) | REAL | −60,58 | 18,9417 | 3.002 | 40 | 62,5 | **+99,02** | 22,1599 | 623 | 13 | 92,3 | mới |

### 1 năm 1H (8.760 nến) — REAL (đợt 3); CONSERVATIVE trích CSV cũ cùng fixture

| Bộ | Hồ sơ | train net | train vốn | train MaxDD | train lệnh | train win | test net | test vốn | test MaxDD | test lệnh | test win | nguồn |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1Y_BASE | CONSERVATIVE | −16,08 | 18,2869 | 5.052 | 167 | 71,3 | +36,88 | 21,7826 | 1.023 | 38 | 78,4 | mốc cũ |
| 1Y_BASE | REAL | −9,08 | 21,2094 | 4.805 | 167 | 71,3 | **+43,88** | 25,3488 | 850 | 38 | 78,4 | mới |
| 1Y_S400_H72 | CONSERVATIVE | −10,72 | 20,4429 | 4.886 | 170 | 70,0 | +42,29 | 24,5439 | 936 | 39 | 78,9 | mốc cũ |
| 1Y_S400_H72_SP200 | REAL | −15,06 | 21,0480 | 5.369 | 105 | 60,0 | **+65,83** | 23,9257 | 729 | 18 | 70,6 | mới |

### 1D (799 nến) — S400_H72_SP200 × 3 hồ sơ (đợt 4 gộp smoke)

| Bộ | Hồ sơ | train net | train vốn | train MaxDD | train lệnh | train win | test net | test vốn | test MaxDD | test lệnh | test win | nguồn |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1D_S400_H72_SP200 | CONSERVATIVE | −56,28 | 15,5850 | 5.251 | 63 | 47,6 | +178,78 | 22,0550 | 569 | 14 | 53,8 | mới (=mốc cũ S400_H72) |
| 1D_S400_H72_SP200 | REAL | −49,28 | 16,6662 | 4.894 | 63 | 47,6 | **+185,78** | 23,3812 | 531 | 14 | 53,8 | mới |
| 1D_S400_H72_SP200 | POOL_ONLY | −45,49 | 17,2580 | 4.700 | 63 | 47,6 | **+189,57** | 24,1056 | 511 | 14 | 53,8 | mới |

Ghi chú: 1D `S400_H72_SP200` ≡ `S400_H72` từng chữ (MIN_SPACING_BPS=200 không ràng buộc trên 1D — spacing nằm
ở trần MAX 400), khớp nhận định của `notes_sweep_validation.md` §Đợt B.

## §3. SO 3 HỒ SƠ — "chi phí ảo ăn bao nhiêu bps/lệnh?"

Đo được ở **MỌI bộ × MỌI khung** (8/8 dòng so sánh):

| chuyển hồ sơ | delta net bps/lệnh đo được | mô hình tại $25 | giải thích |
|---|---|---|---|
| CONSERVATIVE → REAL | **+7,00** (8/8 dòng đúng) | 20,79 − 13,79 = 7,00 | bỏ biên exit 10,0 (biên an toàn tự đặt) − impact thật thêm 2×1,5 = 3,0 |
| REAL → POOL_ONLY | **+3,79** (8/8 dòng đúng) | 13,79 − 10,00 = 3,79 | gas 2 chiều (2×1,8493) + khấu hao approval (0,0883) |

⇒ Câu trả lời cho "mô hình cũ có ăn lỗ gì không": **biên ảo 10 bps + impact 1,0 cũ đã bóp 7,00 bps/lệnh** —
đủ biến 2Y_BASE từ −13,27 lên −6,27 và biến test 2Y từ ~0 lên +5,67. Nhưng **chênh lệch này KHÔNG đủ lật
kết luận train**: gross train (4,7–9,0 bps) vẫn dưới cả chi phí trần lạc quan 10,0 bps.

## §4. PROXY BỘ LỌC XU HƯỚNG (SMA200) — ĐỢT 5

Chạy `2Y × BASE × REAL × ARGX_BT_TREND_FILTER=sma200` (so với dòng off = 2Y_BASE REAL đợt 1a):

| | ENTRY bị chặn (intent) | lệnh thực (off → on) | net bps/lệnh (off → on) | vốn cuối toàn kỳ (off → on) | MaxDD train (off → on) |
|---|---|---|---|---|---|
| train | 3.750 | 404 → **40** | −6,27 → **−60,58** | 18,6712 → 18,9417 | 6.388 → **3.002** |
| test | 1.225 | 94 → **13** | +5,67 → **+99,02** | 20,1395 → 22,1599 | 4.134 → 623 |

- Đọc đúng cột `entries_blocked_trend`: đó là **số intent ENTRY bị bỏ qua** — khi bị chặn bot vẫn flat nên
  chu kỳ sau lại phát ý định mới (chặn lặp) ⇒ con số lớn hơn nhiều số lệnh giảm thực tế (404−40=364 train,
  94−13=81 test).
- **Kết luận trung thực**: trên dữ liệu này SMA200 **KHÔNG chọn ra lệnh tốt hơn** — lệnh sống sót ở train còn
  lỗ SÂU HƠN tính mỗi lệnh (−60,58 vs −6,27). Nó chỉ giúp bằng cách **giảm số lệnh** ⇒ tổng lỗ train giảm nhẹ
  (25→18,94 so với 25→18,67) và MaxDD train giảm gần một nửa (6.388→3.002). Test +99,02 bps/lệnh trên 13 lệnh
  là mẫu quá mỏng để rút kết luận.
- **CẢNH BÁO (đề bài §2 bắt buộc)**: đây là **proxy ở tầng replay** — harness tự bỏ intent ENTRY, engine
  (`engine/src/**`) CHƯA có bộ lọc này. Muốn dùng thật: (1) sửa engine thêm bộ lọc SMA200, (2) chạy MỘT vòng
  soi chéo khác họ model (vd so với bộ lọc theo regime sẵn có của engine), (3) đối chiếu số chéo khớp mới tin.

## §5. CẢNH BÁO TRUNG THỰC (giữ nguyên tinh thần các báo cáo trước)

1. **Bỏ `EXIT_COST_MARGIN_BPS=10` KHÔNG phải tiền miễn phí.** Đó là biên an toàn cho lúc thoát xấu (phí L1,
   slippage thoát khẩn, quote lệch). Hồ sơ REAL/POOL_ONLY là **WHAT-IF để biết sự thật về chi phí**, KHÔNG
   phải đề xuất sửa `.env` — riêng POOL_ONLY (gas 0) là **không thể xảy ra trên L1 thật** (approval + swap
   luôn tốn gas), nó chỉ là TRẦN lạc quan để khoanh vùng.
2. Chi phí trong harness vẫn là **tất định** (quote giả cùng notional 2 chiều, khớp tại CLOSE, ETH=2400 cứng,
   gas bps tuyến tính) — không phải quote/gas thật từng lệnh.
3. Vẫn **một cặp (USDT0/WETH) · một chiều mua-dìm** · nến quá khứ; test split là 30% CUỐI của quá khứ, không
   phải tương lai. Kết quả test lãi dưới REAL ở 1Y/1D dựa trên 13–38 lệnh — mẫu quá mỏng.
4. Phí pool 500 đã được MẮT đo là rẻ nhất cho lệnh $25 ⇒ **"đổi pool để rẻ hơn" là bế tắc** (không thử nữa).
5. Lượt sma200 chạy chậm bất thường (2.492 s vs 1.038 s cho cùng bộ ở đợt 1a) — ⚠ chưa rõ nguyên nhân (nghi
   môi trường: Defender/throttling sau ~3 giờ chạy liền), KHÔNG ảnh hưởng tính đúng đắn: cùng binary, cùng
   fixture ghim sha, EXIT=0, số dòng CSV khớp mô hình chi phí từng xu.

## §6. ĐỀ XUẤT (CHỜ CHỦ DỰ ÁN DUYỆT — KHÔNG tự đổi `.env`)

1. **Giữ nguyên `.env`** (`EXIT_COST_MARGIN_BPS=10`, pool 500, mọi tham số) — khuyến nghị A như báo cáo trước.
   Con số REAL ở đây dùng để **hiểu chi phí**, không để bật live: ngay dưới trần lạc quan 10 bps, train vẫn lỗ.
2. **Không đổi pool** (§5.4).
3. Nếu muốn theo đuổi hướng "lãi mỏng dưới phí thật": phải làm **bản chất chiến lược**, không phải tham số —
   (a) bộ lọc regime/entry thật trong engine + vòng soi chéo (§4), (b) đa cặp/đa năm, (c) quote/gas thật từng
   lệnh. Bộ S400_H72_SP200 vẫn chỉ đáng dùng ở PAPER để **giảm tốc độ đốt vốn** (toàn kỳ −24,1% → −2,1% dưới
   CONSERVATIVE), không phải vì nó "lãi".
4. Cặp hồ sơ REAL/POOL_ONLY giờ có sẵn trong harness (`ARGX_BT_COST_PROFILE=REAL|POOL_ONLY` + 5 biến ghi đè
   lẻ) — lượt sau có thể chạy lại bộ nào cũng được, không cần sửa code.

## PHỤ LỤC — LỆNH CHẠY THẬT (mẫu đợt 1a; các đợt khác chỉ khác JSON/PROFILE/FIXTURE)

```
ARGX_BT_SWEEP=build/p9/_sweep_realcost_2y_b1a.json \
ARGX_BT_CSV=build/p9/sweep_realcost.csv \
ARGX_BT_FIXTURE=build/p9/fixtures/candles_2years_1h.json \
ARGX_BT_EXPECT_SHA256=bc2d7f98ab9dfabb4e3949c4a33847b05bd381ce2186ab969e1a152cc26f4762 \
ARGX_BT_COST_PROFILE=REAL \
cargo test --test backtest_year_1d -- --nocapture
# → SWEEP 2Y_BASE ... train -6.27 / 18.6712 · test +5.67 / 20.1395 (1038.5s)
# → SWEEP 2Y_S400_H72_SP200 ... train -5.98 / 21.0557 · test +27.33 / 24.4715 (1061.1s)
# → test result: ok. 3 passed; 0 failed; finished in 2099.94s ; EXIT=0
```

File sửa trong lượt này: `engine/tests/backtest_year_1d.rs` (hồ sơ chi phí + proxy SMA200 + 8 cột CSV đuôi +
resume theo hồ sơ) — KHÔNG đụng `engine/src/**`, `engine/tests/backtest_report.rs`, fixture, `argx/.env`,
`dist-release*`, `shell/`, `api/`.
