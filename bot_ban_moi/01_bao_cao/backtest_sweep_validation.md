# KIỂM CHỨNG BỘ THẮNG (1D + 2 NĂM 1H) — BÁO CÁO VALIDATION (task t_91bf8f4b)

Ngày: 2026-11-02 · máy: 4 GB RAM · MỘT tiến trình nặng một lúc · `engine/src/**` và `argx/.env` KHÔNG đụng · mọi CSV APPEND · fixture chỉ ĐỌC (sha ghim khớp từng lượt).

Phạm vi: (a) kết luận điểm nghi `SAFETY20`; (b) bảng 1D đủ 5 bộ; (c) bảng 2 NĂM 1H (17.520 nến OKX 1H UTC, sha `bc2d7f98…`); (d) trả lời thẳng câu hỏi "khớp nhiễu 1 pha?"; (e) cảnh báo + đề xuất `.env` (CHỜ DUYỆT — KHÔNG tự đổi).

---

## (a) Điểm nghi ① — `SAFETY20` (`COST_SAFETY_MULT=2.0`) trùng khít BASE: **KHÔNG PHẢI LỖI GHI ĐÈ — BIẾN KHÔNG RÀNG BUỘC**

**Phép kiểm có răng** (đợt A, fixture 1 năm 1H sha `031a37ed…`, CSV `build/p9/sweep_1h.csv` APPEND 8 dòng `sweep_1h.csv:42-49`, log `build/p9/_sweep_run_safety_teeth.log`, `test result: ok. 3 passed; 0 failed`, 2568,61s):

| bộ | COST_SAFETY_MULT | required (bps)¹ | train entry | train net bps/lệnh | train vốn cuối | test entry | test vốn cuối |
|---|---|---|---|---|---|---|---|
| SAFETY_M01 | 0,1 | 32,1 | 167 | −16,08 | 18,2869 | 38 | 21,7826 |
| SAFETY_M20_RERUN | 2,0 | 71,6 | 167 | −16,08 | 18,2869 | 38 | 21,7826 |
| SAFETY_M10 | 10,0 | 237,9 | **2** | +386,56 | 26,9328 | **0** | 26,9328 |
| SAFETY_M1000 | 1000,0 | 20.820 | **0** | 0,00 | 25,0000 | **0** | 25,0000 |

¹ `required = round_trip_cost(20,79 bps tại notional 25 USD) × mult + MIN_NET_PROFIT_BPS(30)` — công thức `economics.rs`, số round-trip từ `build/p9/backtest_year_1d.md:755`.

- **RĂNG: `TEETH OK: 'SAFETY_M01' ≠ 'SAFETY_M1000' trên 16 cột metrics × 2 split ⇒ cơ chế ghi đè CÓ ĂN`** (cơ chế sẵn của harness, `ARGX_BT_TEETH_LABELS`; hai bộ cách nhau 4 bậc độ lớn trên CÙNG khoá — nếu ghi đè chết thì phải trùng nhau, thực tế khác nhau cực đại).
- **Biến chạy thật vào cổng kinh tế**: mult 10 → gate `INSUFFICIENT_ECONOMIC_EDGE × 5815` (train) / `× 2509` (test) — chặn gần hết lệnh; mult 1000 → `× 5834/2509`, 0 lệnh, vốn đứng 25,0000. Chuỗi `apply_overrides → BtEnv.cost_safety_mult → required_target_bps → gates.rs::economics_valid` có thể theo dõi từng mắt xích trong harness (KHÔNG đụng engine).
- **Vì sao 2,0 ≡ BASE từng chữ**: required(2,0) = 71,6 bps < planned target của mọi chu kỳ (sàn `MIN_SPACING_BPS=110`; planned phổ biến ~110–121) ⇒ bất đẳng thức cổng `planned ≥ required` đúng ở MỌI chu kỳ ⇒ không ràng buộc lệnh nào. Ngưỡng bắt đầu ràng buộc ≈ mult 4. Chéo xác thực cùng cổng: `NETPROFIT90` (required 121,2) đã bắn `× 5255` train ở lượt quét trước.
- **Kết luận**: dòng `SAFETY20` cũ (`sweep_1h.csv:22-23`) HỢP LỆ, được giữ nguyên; `SAFETY_M20_RERUN` mới (nhãn khác, cùng tham số) cho số trùng khít dòng cũ ⇒ deterministic. `COST_SAFETY_MULT` hiện hành 1,5 đã "an toàn" trong ngữ cảnh dữ liệu này; nâng lên 2,0 KHÔNG đổi hành vi giao dịch (không phải công cụ lọc rủi ro hữu hiệu ở đây).

## (b) Đợt B — xác nhận trên bộ 1D (799 nến OKX 1Dutc, sha `df720463…`)

CSV `build/p9/sweep_1d.csv` (MỚI, 10 dòng dữ liệu, APPEND; file lượt trước `sweep_1d_confirm.csv` GIỮ NGUYÊN — 3 bộ cũ chạy lại TRÙNG KHỚP từng chữ ⇒ deterministic), log `build/p9/_sweep_run_1d_confirm.log` (`3 passed; 0 failed`, 12,68s). Vốn 25 USD; train 280 / test 120 chu kỳ có quyết định.

| bộ | train: net bps/lệnh | train vốn cuối NET | test: net bps/lệnh | test vốn cuối NET | test lệnh | nhận xét |
|---|---|---|---|---|---|---|
| 1D_BASE | −102,84 | 11,7377 | +204,76 | 14,4460 | 6 | mốc so sánh |
| 1D_STOP400 | **−44,21** | 18,3284 | +204,76 | 21,0368 | 6 | giảm lỗ train ~57%, test giữ nguyên |
| 1D_S400_H72 | −56,28 | 15,5850 | +178,78 | **22,0550** | 14 | vốn cuối test cao nhất, nhiều lệnh test nhất |
| 1D_SPACING200 | −102,84 | 11,7377 | +204,76 | 14,4460 | 6 | ≡ BASE từng chữ — spacing 1D nằm ở trần 400 bps (ATR% ngày lớn) ⇒ nâng sàn 110→200 không chạm |
| 1D_ATR16 | −84,84 | 14,6684 | +91,71 | 15,8443 | 5 | train tốt hơn BASE nhưng test sập (−55%) |

- Chiều khớp 1 năm 1H: **STOP400 giảm lỗ train mạnh mà không hao test; S400_H72 cho vốn cuối test cao nhất** — hai đặc trưng của bộ thắng lượt quét đều LẶP LẠI trên 1D ⇒ giảm xác suất "khớp nhiễu riêng 1H". 1D chỉ ~400 chu kỳ quyết định (test 5–14 lệnh) ⇒ chỉ dùng để xác nhận CHIỀU, không phải bằng chứng độ tin cậy.

## (c) Đợt C — 2 NĂM 1H, nhiều pha thị trường (17.520 nến, 2024-11-02 → 2026-11-02 UTC)

Split theo thời gian sau warm-up: **train [399, 12382] (11.984 chu kỳ) · test [12383, 17519] (5.137 chu kỳ)** — 70/30. CSV `build/p9/sweep_2y_1h.csv` (APPEND, 10 dòng dữ liệu khi đủ), log `_sweep_run_2y_run1.log` / `_sweep_run_2y_run2.log` (run1: `3 passed; 0 failed`, 3328,69s; ~19 phút/bộ — feature O(n²) nên 17,5k nến nặng ~4,7× bộ 8,7k).

**RUN 1 — sha `bc2d7f98…` khớp mọi dòng (python kiểm):**

| bộ | train: lệnh | train: net bps/lệnh | train: vốn cuối NET | test: lệnh | test: net bps/lệnh | test: vốn cuối NET | test MaxDD |
|---|---|---|---|---|---|---|---|
| 2Y_BASE | 404 | −13,27 | 11,6012 | 94 | **−1,33** | 11,4457 | 6.582,55 |
| 2Y_STOP400 | 416 | −12,68 | 11,8093 | 95 | **+2,18** | 12,4771 | 5.951,80 |
| 2Y_S400_H72 | 418 | **−11,75** | 12,7234 | 95 | **+6,82** | 14,3442 | 5.209,36 |

- Đọc thẳng run1: **KHÔNG bộ nào lãi ở CẢ HAI tập** — train LỖ hết (−11,75…−13,27); test chỉ hớt +2,18…+6,82 bps/lệnh (≈ 0,5–1,6 USD trên ~95 lệnh 25 USD). Thứ tự xếp hạng (S400_H72 > STOP400 > BASE) GIỐNG chiều 1 năm và 1D ở CẢ train lẫn test.
- Thang đo tổng: vốn 25 USD → cuối kỳ train chỉ còn 11,60–12,72 USD (−49%…−54% trên 2/3 quãng thời gian); ngay cả phân đoạn test "tốt nhất" (S400_H72) chỉ lùi từ 12,7234 → 14,3442.

**RUN 2 — XONG (`3 passed; 0 failed`, 2271,61s):** CSV đủ 10 dòng, sha `bc2d7f98…` khớp mọi dòng, không trùng (python kiểm).

| bộ | train: lệnh | train: net bps/lệnh | train: vốn cuối NET | test: lệnh | test: net bps/lệnh | test: vốn cuối NET | test MaxDD |
|---|---|---|---|---|---|---|---|
| 2Y_ATR16 | 256 | −19,72 | 12,3791 | 83 | +0,42 | 12,6198 | 6.053,21 |
| 2Y_S400_H72_SP200 | 264 | −12,98 | **16,4357** | 50 | **+20,33** | **18,9765** | **3.859,92** |

- `2Y_S400_H72_SP200` (STOP_MAX=400 · HOLD 72h · SPACING_MIN=200) = bộ tốt nhất bảng 2 năm: cắt số lệnh (418→264 train; 95→50 test), vốn cuối NET cao nhất CẢ HAI tập (16,4357 / 18,9765), MaxDD test thấp nhất. So toàn kỳ: 25 → 18,9765 USD (−24,1%) vs BASE 25 → 11,4457 (−54,2%).
- `2Y_ATR16` xác nhận lại lượt quét: train tệ nhất bảng (−19,72), test gần 0 (+0,42) — loại.

**Tổng hợp 2 năm (đường vốn NET liên tục train→test, vốn đầu 25 USD):**

| bộ | cuối train | cuối test | Δ toàn kỳ |
|---|---|---|---|
| 2Y_BASE | 11,6012 | 11,4457 | **−54,2%** |
| 2Y_STOP400 | 11,8093 | 12,4771 | −50,1% |
| 2Y_S400_H72 | 12,7234 | 14,3442 | −42,6% |
| 2Y_ATR16 | 12,3791 | 12,6198 | −49,5% |
| 2Y_S400_H72_SP200 | 16,4357 | 18,9765 | **−24,1%** |

## (d) Trả lời thẳng

**1. Bộ `STOP400`+`S400_H72` có phải "khớp nhiễu 1 pha" không? — KHÔNG phải nhiễu, NHƯNG con số LÃI của lượt quét 1 năm là pha-đặc-thu.**
- Chiều cải thiện LẶP LẠI trên cả BA khung dữ liệu độc lập (bằng chứng không trùng cửa sổ dữ liệu):
  - 1 năm 1H: train −16,08 → −10,72 (S400_H72, tốt nhất bảng) · test +36,88 → +42,29.
  - 1 năm 1D: train −102,84 → −56,28 (STOP400; S400_H72 −56,28 với S400_H72) · vốn cuối test cao nhất bảng (22,0550).
  - 2 năm 1H: train −13,27 → −11,75 (S400_H72, tốt nhất bps) · test −1,33 → +6,82; thêm SPACING200 → vốn cuối cao nhất bảng cả 2 tập.
- Cơ chế kinh tế rõ và giải thích được (KHÔNG phải cong queo tham số): stop trần 800→400 + hold 96h→72h = cắt lệnh lỗ/chết SỚM hơn ⇒ giảm bps lỗ mỗi lệnh; spacing sàn 110→200 lọc bớt lệnh biên mỏng ⇒ ít lệnh, bps/lệnh tốt hơn, MaxDD thấp hơn.
- NHƯNG: mức LÃI test +42,29 bps/lệnh (1 năm) KHÔNG tái lập trên 2 năm — cùng bộ chỉ còn +6,82. Cửa sổ test 1 năm (3 tháng cuối) là pha thuận lợi; nới dữ liệu lên 17 tháng test, lợi nhuận co gần về 0. Tức là "bộ không khớp nhiễu, nhưng BẢNG LÃI của lượt quét là của pha".

**2. Có bộ nào LÃI ở CẢ train lẫn test trên 2 năm không? — KHÔNG.**
- Cả 5 bộ: train ĐỀU âm (−11,75 … −19,72 bps/lệnh; vốn cuối train 11,60–16,44 < 25). 4/5 bộ test dương nhưng biên mỏng (tốt nhất +20,33 bps/lệnh ≈ 2,54 USD/50 lệnh).
- Kết luận vận hành: với chi phí tất định hiện hành, chiến lược KHÔNG có bộ tham số nào sinh lời bền trên 2 năm — các bộ "tốt" chỉ GIẢM TỐC ĐỘ LỖ (BASE −54,2% → S400_H72_SP200 −24,1% toàn kỳ).

## (e) Cảnh báo trung thực + đề xuất `.env` (CHỜ CHỦ DỰ ÁN DUYỆT — KHÔNG tự đổi)

**Cảnh báo:**
1. Toàn bộ số liệu là backtest chi phí TẤT ĐỊNH (ETH 2400 USD, gas 20 gwei, pool fee 5 bps, impact 1 bps, EXIT margin 10 bps — xem `backtest_year_1d.md` §Chi phí) — KHÔNG phải quote/gas thật từng ngày; biên test 2 năm tốt nhất +20,33 bps/lệnh quá mỏng, sốc chi phí thật (gas spike, slippage) dễ ăn mất.
2. Win-rate test cao (68–80%) LỪA CẢM: mỗi lệnh lỗ trung bình vẫn sâu hơn tổng lãi sau chi phí trên 2 năm.
3. MaxDD NET test 2 năm: 3.860–6.583 bps (−39%…−66% đường vốn phân đoạn) — vượt xa mọi biên lợi nhuận đo được.
4. MỘT cặp (ETH-USDT), MỘT chiều (mua/thoát), dữ liệu quá khứ cụ thể — không suy ra tương lai.
5. Pha thị trường chi phối kết quả mạnh hơn tham số: 0/20 bộ lãi train / 17/20 lãi test trên 1 năm, nhưng trên 2 năm test gần 0 — đặt theo bảng "xếp hạng test" của một cửa sổ duy nhất là tự lừa.

**Đề xuất cho `.env` (đề xuất THÔI — không tự sửa, chờ duyệt):**
- **Phương án A — KHUYẾN NGHỊ: giữ nguyên `.env` hiện hành.** Không có bộ tham số nào chứng minh sinh lời bền trên 2 năm; đổi `.env` dựa trên backtest lỗ chỉ tạo ảo tưởng kiểm soát, không đổi dấu PnL.
- **Phương án B — chỉ khi muốn GIẢM TỐC ĐỘ ĐỐT vốn cho PAPER thử tiếp:** `STOP_MAX_BPS=400` + `MAX_HOLD_HOURS=72` + `MIN_SPACING_BPS=200`. Bộ duy nhất cải thiện VỐN CUỐI cả train lẫn test trên 2 năm (16,4357 / 18,9765 vs BASE 11,6012 / 11,4457), ít lệnh nhất trong nhóm trên (ít phí), MaxDD thấp nhất — nhưng vẫn LỖ train (−12,98 bps/lệnh) ⇒ tuyệt đối KHÔNG dùng làm căn cứ bật LIVE mainnet.
- **KHÔNG đề xuất:** `COST_SAFETY_MULT=2,0` (chứng minh vô hiệu — mục a); `GRID_ATR_MULT=1,6` (train 2 năm tệ nhất −19,72; 1D test sập −55%); họ stop chặt hơn (`STOP_MIN=150`, `STOP_MAX=200`) — tệ hơn BASE ở lượt quét trước; `HOLD=48h` — test 1 năm sập còn nhanh (+17,70 vs +42,29).

---
*Nguồn số: `build/p9/sweep_1h.csv` (49 dòng), `build/p9/sweep_1d.csv` (11 dòng), `build/p9/sweep_2y_1h.csv` (11 dòng), logs `_sweep_run_safety_teeth.log` / `_sweep_run_1d_confirm.log` / `_sweep_run_2y_run1.log` / `_sweep_run_2y_run2.log`, notes `notes_sweep_validation.md`. Mọi CSV APPEND, dòng cũ không đụng; `argx/.env` và `engine/src/**` không đổi trong suốt task.*

> Minh bạch phiên bản harness: giữa lượt chạy (09:31 local) một phiên khác format lại `engine/tests/backtest_year_1d.rs` (2693→2724 dòng, không đổi ngữ nghĩa) — đợt C đã recompile trên bản đó; đã xác minh bằng chạy lại 3 bộ 1D trên binary mới: 12 cột metrics × 6 dòng trùng khớp tuyệt đối binary cũ ⇒ mọi số trong báo cáo so sánh được. Chi tiết: `notes_sweep_validation.md` mục "SỰ CỐ GIỮA RUN".
