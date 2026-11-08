# GÓI KIỂM CHỨNG ĐỘC LẬP — ATH BOT (bot giao dịch Arbitrum/Uniswap chạy local)

Bạn (agent) nhận gói này để **kiểm chứng độc lập**. Chủ dự án muốn: **phát hiện lỗi/bịp số liệu + đưa ra LỰA CHỌN**
(phương án kèm số, có khuyến nghị). Bạn KHÔNG cần tin bất cứ kết luận nào đã viết sẵn trong gói — hãy kiểm.

## 0. Dự án là gì (10 dòng)
- Bot **spot-only** trên **Arbitrum One**, cặp **WETH ↔ USDT0** (không có short/perp), vốn siêu nhỏ ($3–$100).
- Kiến trúc: **engine Rust** (toán quyết định) · **API Axum** (dashboard localhost) · **dashboard React/Vite** ·
  **vỏ Go (Win32)** · lưu **SQLite** · chỉ chạy trên máy chủ dự án (**loopback 127.0.0.1**, token qua header).
- Chiến lược: **lưới mua dìm theo biên độ ATR** (grid) + **regime** + **cổng kinh tế §61** (chỉ vào lệnh khi
  `plannedTargetBps ≥ requiredTargetBps = roundTripCostBps × COST_SAFETY_MULT + MIN_NET_PROFIT_BPS`).
- Thoát: TARGET_HIT / STOP_ATR / TRAIL_EXIT / TIME_STOP / PROTECTIVE.
- **Luật cứng:** không ký/không phát khi ở PAPER; dashboard chỉ-đọc; 0 CDN; không rò bí mật.
- Spec toàn văn (THẨM QUYỀN, 168 KB, ~5.000 dòng): `05_spec/ARG-X_v5_1-R3_Local-Edition.md` (số dòng dẫn trong
  mã kiểu `§61` là **số DÒNG trong spec này** — hãy `grep -n` để tự kiểm thay vì tin trích dẫn).

## 1. Trong gói có gì

| Thư mục | Nội dung |
|---|---|
| `01_bao_cao/` | 6 báo cáo backtest của dự án (kết luận + bảng số; đây là thứ bạn phải SOI) |
| `02_so_lieu/` | 4 CSV thô (mỗi dòng = 1 bộ tham số × 1 tập train/test) — **nguồn số gốc, ưu tiên soi cái này** |
| `03_ma_de_soi/` | harness backtest (`engine/tests/backtest_year_1d.rs`) · công thức kinh tế (`engine/src/economics.rs`) · cổng (`engine/src/gates.rs`) · probe đo phí thật (`probe_fee_tiers_25usd.mjs`) |
| `04_du_lieu/` | 3 bộ nến thật (OKX, đã đóng) + `meta` ghim sha256/đối chiếu Kraken: 799 nến 1D · 8.760 nến 1H · 17.520 nến 1H (2 năm) |
| `05_spec/` | spec toàn văn + `argx/.env.example` (cấu hình mẫu, **không có bí mật**) |
| `MANIFEST.sha256` | sha256 mọi tệp — hãy tự kiểm vài tệp trước khi kết luận |

## 2. Những gì ĐÃ được kiểm chứng (đừng đo lại — hãy kiểm CHÍNH CÁC PHÉP KIỂM này)
1. Chi phí vòng **đo chain thật** cho lệnh $25: pool fee 500 = **10,03 bps** (rẻ nhất); fee 100 = **50,27 bps**
   (thanh khoản nhỏ hơn 1.000×). ⇒ pool 5 bps là tối ưu.
2. Mô hình chi phí của harness = 2×(fee/2 + impact) + **`EXIT_COST_MARGIN_BPS`=10** + gas + setup = **20,79 bps**;
   bỏ biên 10 bps ⇒ ~13,8 bps; chỉ phí sàn ⇒ 10,03 bps.
3. Quét 20 bộ × (train 70% / test 30%) trên 1 năm 1H: **0/20 bộ lãi ở train**, 17/20 lãi ở test.
4. 2 năm 1H + 1D: **không bộ nào lãi ở CẢ train lẫn test**, ở mọi hồ sơ chi phí.
5. Bộ lọc "chỉ mua khi giá > SMA200": chặn ~90% ENTRY và bps/lệnh của lệnh còn lại TỆ HƠN.
6. Harness **không ký/không phát** (`broadcasts == 0` khẳng định ở mọi intent) và **không sửa** `engine/src/**`.

## 3. Việc của bạn — 5 câu hỏi phải trả lời bằng BẰNG CHỨNG
1. **Số liệu có đáng tin không?** Soi harness + CSV: kế toán lãi/lỗ (gross vs net, phí trừ ở đâu), cách chia
   train/test (có rò rỉ tương lai/look-ahead không?), cách khớp lệnh (khớp tại CLOSE — điều này lạc quan hay bi quan?),
   vị thế còn mở cuối kỳ ảnh hưởng gì, `MaxDD` đo đúng chưa. **Chỉ ra lỗi cụ thể kèm `file:dòng` hoặc dòng CSV.**
2. **Có chỗ nào khiến kết quả TRÔNG TỆ HƠN thực tế, hoặc TRÔNG ĐẸP HƠN thực tế?** (cả hai chiều đều là lỗi).
3. **Mô hình chi phí có đúng không?** `EXIT_COST_MARGIN_BPS=10` nằm trong hàm chi phí là hợp lý hay là
   "đưa tham số bảo vệ vào mô hình chi phí" (spec §61/§65 có nói về việc này)? Nếu sai thì đúng ra phải tính thế nào?
4. **Có đường nào tới hoà/lãi không?** Với sàn chi phí đo được (~10–14 bps/vòng) và lợi thế gộp đo được
   (pha xấu 7,5–9 bps/lệnh; pha tốt 14–65 bps/lệnh), hãy **tự tính** cần gì để `net > 0` ở PHA XẤU.
5. **Nếu bạn là chủ dự án, bạn làm gì tiếp?** Nêu **2–4 LỰA CHỌN** (kèm số ước lượng, rủi ro, việc-phải-làm) + 1 khuyến nghị.

## 4. LUẬT CỨNG khi trả lời
- **KHÔNG bịa số.** Không tự chạy được ⇒ ghi rõ **UNVERIFIED** thay vì đoán. Mọi con số phải chỉ ra nguồn
  (tệp + dòng, hoặc lệnh đã chạy + output).
- **KHÔNG đề xuất hành vi giao dịch thật** (không ký, không phát, không dùng tiền thật). Bot đang PAPER.
- **BẠN CÓ THỂ (và NÊN) TỰ CHẠY LẠI.** Gói này tự đủ để biên dịch: Rust (≥1.75) và Python 3 đều dùng được trong
  sandbox; harness nằm ở `06_ma_van_hanh/engine/tests/backtest_year_1d.rs`, dữ liệu ở `04_du_lieu/`.
  **Đọc `RUNBOOK_CHAY_THAT.md`** — có bảng lệnh kèm **thời gian chạy thật** (1D ~11 s · 1H 1 kịch bản ~5 phút ·
  1H đủ 6 kịch bản ~28 phút · 2 năm ~9 phút/kịch bản), mẹo chống timeout, và **4 phép kiểm bạn nên tự chạy**.
  Ưu tiên: `python3 verify_from_csv.py` (30 s) → smoke 1D (11 s) → **tái lập báo cáo** rồi `diff` với bản gửi kèm.
- **Không có mạng vẫn chạy được**: harness không gọi mạng, không ký, không phát (`broadcasts == 0` khẳng định ở mọi intent).
- **Một điều cấm tuyệt đối:** tự ý nới ngưỡng/lọc dữ liệu rồi báo "đã lãi". Nếu bạn muốn thử biến thể, hãy nói rõ
  biến thể đó là **what-if**, giữ nguyên dữ liệu và cách chia tập.

## 5. Mẫu báo cáo trả về (tiếng Việt, gọn)
```
## Phán quyết 1 dòng: <số liệu đáng tin / không đáng tin ở điểm X>

### Phát hiện (xếp mức độ)
| # | Mức | Nội dung | Bằng chứng (tệp:dòng / dòng CSV / lệnh) | Ảnh hưởng tới kết luận |
|---|---|---|---|---|
| 1 | CHẶN / BUG / RỦI RO / NIT | … | … | … |

### Trả lời 5 câu hỏi ở §3 (mỗi câu: kết luận + bằng chứng + nếu không chắc thì ghi UNVERIFIED)

### LỰA CHỌN (2–4)
| # | Phương án | Việc phải làm | Số ước lượng | Rủi ro | Khuyến nghị? |
|---|---|---|---|---|---|

### Điều tôi KHÔNG kiểm được (trung thực)
- …
```
