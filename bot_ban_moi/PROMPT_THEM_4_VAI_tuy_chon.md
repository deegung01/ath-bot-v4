# 4 LƯỢT KIỂM CHỨNG ĐỘC LẬP — dán MỖI KHỐI VÀO MỘT PHIÊN CHAT RIÊNG

**Cách dùng:** tải cả gói (zip đã giải nén, hoặc từng tệp) lên phiên chat, rồi dán **KHỐI CHUNG + đúng 1 khối vai**.
Mỗi phiên một vai để 4 lượt không trùng nhau: ① soi số liệu · ② kinh tế/chiến lược · ③ an toàn–vận hành · ④ giao diện.
Model **chạy được Rust/Python ngay trong sandbox** ⇒ yêu cầu nó **tự chạy lại** (xem `RUNBOOK_CHAY_THAT.md`,
đã có bảng lệnh + thời gian chạy thật để không bị timeout).
Mỗi lượt cần trả về: **phát hiện xếp mức (CHẶN/BUG/RỦI RO/NIT) kèm bằng chứng** + **các LỰA CHỌN** + 1 khuyến nghị.

---

## KHỐI CHUNG (dán trước khối vai — bắt buộc)

```
Bạn đang kiểm chứng ĐỘC LẬP gói "ARG-X" (bot giao dịch Arbitrum/Uniswap chạy local, đang ở chế độ PAPER).
Bắt đầu bằng việc đọc README_AGENT.md trong gói — nó có mục lục, những gì ĐÃ được kiểm chứng (đừng đo lại,
hãy kiểm chính các phép kiểm đó), 5 câu hỏi phải trả lời, luật cứng, và MẪU báo cáo phải theo.
Rồi đọc RUNBOOK_CHAY_THAT.md: bạn **CHẠY ĐƯỢC Rust + Python ngay trong sandbox này** — hãy TỰ CHẠY LẠI
(verify_from_csv.py → smoke 1D ~11 s → tái lập báo cáo), **dán output cargo/python THẬT** làm bằng chứng.
Harness không gọi mạng, không ký, không phát (MODE=PAPER, `broadcasts == 0`).

LUẬT CỨNG (vi phạm = báo cáo bị bỏ):
1. KHÔNG bịa số. Mỗi con số phải chỉ nguồn: tệp + dòng, hoặc dòng CSV, hoặc lệnh đã chạy + output dán kèm.
2. Không tự chạy được thì ghi UNVERIFIED, không được đoán.
3. KHÔNG đề xuất hành vi giao dịch bằng tiền thật (bot đang PAPER; không ký/không phát).
4. Không được nới ngưỡng / lọc dữ liệu / đổi cách chia train-test rồi báo "đã lãi". Muốn thử thì gọi rõ là WHAT-IF.
5. Trả lời bằng TIẾNG VIỆT, gọn, theo mẫu trong README_AGENT.md §5.
6. Nói thẳng cái bạn KHÔNG kiểm được (mục "Điều tôi KHÔNG kiểm được").
```

---

## VAI ① — SOI SỐ LIỆU (adversarial quant / kiểm toán backtest)

```
Nhiệm vụ: tìm mọi lỗi khiến bảng số trong 01_bao_cao/ và 02_so_lieu/ KHÔNG đáng tin.
Đọc: README_AGENT.md · 02_so_lieu/*.csv · 01_bao_cao/backtest_sweep_realcost.md + backtest_sweep_validation.md
     · 03_ma_de_soi/engine_tests_backtest_year_1d.rs · 03_ma_de_soi/economics.rs

Phải kiểm và trả lời có bằng chứng:
(a) Kế toán lãi/lỗ: đường vốn (equity) có trừ phí tại fill không? `net bps/lệnh` tính thế nào?
    Có dòng nào mâu thuẫn giữa "vốn cuối NET" và "tổng net USD" không? (gợi ý: đối chiếu tay 2-3 dòng CSV)
(b) Rò rỉ tương lai (look-ahead): nến dùng để quyết định có đúng là nến ĐÃ ĐÓNG? khớp lệnh tại CLOSE của CÙNG nến
    quyết định là lạc quan hay bi quan? `MaxDD` tính trên đường vốn nào (có mark-to-market vị thế mở không)?
(c) Chia train/test: biên giới có đúng theo THỜI GIAN không? có chu kỳ nào của test bị dùng để tính
    feature/ATR/regime của train (hoặc ngược lại)? warm-up 400 nến có bị tính vào train không?
(d) Tính xác định & tái lập: tham số ghi đè có thật sự đi vào đường quyết định (tìm chuỗi
    apply_overrides → config → cổng)? phép kiểm "có răng" (teeth) có đủ mạnh không?
(e) Vị thế còn MỞ ở cuối kỳ ảnh hưởng thế nào tới "vốn cuối" và xếp hạng bộ tham số?

Đầu ra: bảng PHÁT HIỆN (mức + bằng chứng + ảnh hưởng) + phán quyết 1 dòng
("số liệu đáng tin / không đáng tin ở điểm X") + 2-4 LỰA CHỌN khắc phục (kèm việc-phải-làm) + khuyến nghị.
```

---

## VAI ② — KINH TẾ & CHIẾN LƯỢC (cost model + con đường tới hoà vốn)

```
Nhiệm vụ: kiểm mô hình chi phí và TỰ TÍNH xem cần gì để bot có lợi nhuận thật.
Đọc: README_AGENT.md · 03_ma_de_soi/economics.rs · 03_ma_de_soi/gates.rs · 03_ma_de_soi/probe_fee_tiers_25usd.mjs
     · 02_so_lieu/sweep_realcost.csv · 02_so_lieu/sweep_2y_1h.csv · 05_spec/ (tìm §61/§62/§63/§65 bằng grep -n)

Phải trả lời:
(a) `round_trip_cost_bps()` cộng những khoản nào? Đưa `EXIT_COST_MARGIN_BPS=10` (biên an toàn khi thoát xấu)
    vào mô hình CHI PHÍ là đúng hay sai? Spec §61/§65 nói gì về việc "tham số bảo vệ không được đưa vào mô hình
    chi phí/lợi nhuận"? (trích đúng số dòng)
(b) Từ số đo thật (phí vòng $25 = 10,03 bps ở pool 5 bps; gas; impact ~2,5 bps/chiều) và lợi thế gộp đo được
    (pha xấu 7,5–9 bps/lệnh; pha tốt 14–65 bps/lệnh), TỰ TÍNH: để `net > 0` ở PHA XẤU cần lợi thế gộp ≥ bao nhiêu?
    Ở cỡ lệnh $25 / $100 / $300? (tự lập công thức, không chép lại của dự án)
(c) Kiểm `COST_SAFETY_MULT` và `MIN_NET_PROFIT_BPS`: chúng có thật sự là "cổng lọc" hay chỉ là con số trang trí
    ở hai tập dữ liệu này? (dùng CSV để chứng minh)
(d) 3 đường có khả năng làm `net > 0` ở pha xấu: (i) tăng biên độ mỗi lệnh (spacing/target lớn hơn),
    (ii) bộ lọc regime THẬT, (iii) tăng cỡ lệnh để chia nhỏ chi phí cố định. Mỗi đường: số ước lượng + giả định + cách đo.
    Lưu ý một phép thử ĐÃ THẤT BẠI: lọc "mua khi giá > SMA200" (xem 01_bao_cao/backtest_sweep_realcost.md §4) — đừng đề xuất lại y hệt.

Đầu ra: PHÁT HIỆN + 3 LỰA CHỌN kèm số + khuyến nghị + điều KHÔNG kiểm được.
```

---

## VAI ③ — AN TOÀN & VẬN HÀNH (security / ops review)

```
Nhiệm vụ: soi mã và cấu hình xem có lỗ rò nào khiến bot/dashboard không an toàn, và PHẢI kiểm gì trước khi
bao giờ dùng tiền thật.
Đọc: README_AGENT.md · 03_ma_de_soi/* · 06_ma_van_hanh/ (api/src, shell/, engine/src liên quan cổng/breaker/kill-switch)
     · 05_spec/argx.env.example (cấu hình mẫu — KHÔNG có bí mật)

Phải kiểm và trả lời có bằng chứng (grep + tệp:dòng):
(a) API chỉ nghe **loopback** (cả lúc bind và theo từng request)? `DASHBOARD_HOST=0.0.0.0` có bị TỪ CHỐI?
(b) Token dashboard: chỉ đi qua **header** (không URL/query/cookie/localStorage/log)? thiếu token ⇒ 401?
    có chỗ nào in token/RPC/khoá ra log hay file không?
(c) Kill switch / breaker / recovery: có đường nào để một lỗi mạng làm bot "kẹt" mà không rõ ràng?
(d) Chế độ LIVE: cần đủ điều kiện gì mới bật được? có đường vòng nào bật LIVE khi thiếu điều kiện (ví dụ
    sửa `.env` trực tiếp, `LIVE_CONFIRM`, trần notional/ngày, `MAX_TX_PER_DAY`)? Ở trạng thái gói này có gì đảm bảo
    "không ký, không phát"?
(e) Bí mật trong gói: `grep` mọi chuỗi hex 64 ký tự / `PRIVATE_KEY` / `Authorization` trong gói ⇒ phải RỖNG/không có.

Đầu ra: PHÁT HIỆN (mức CHẶN/BUG/RỦI RO/NIT + bằng chứng) · checklist "TRƯỚC KHI BẬT LIVE" · 2-4 LỰA CHỌN + khuyến nghị.
```

---

## VAI ④ — GIAO DIỆN & TRUNG THỰC HIỂN THỊ (dashboard vs mẫu thiết kế)

```
Nhiệm vụ: kiểm dashboard mới có ĐÚNG mẫu thiết kế và có TRUNG THỰC khi thiếu dữ liệu không.
Đọc: README_AGENT.md · 07_dashboard/src/ (React+Vite) · 07_dashboard/mau_thiet_ke/*.html (MẪU gốc của chủ dự án)
     · 07_dashboard/anh/*.png (ảnh chụp thật 1440×900: mẫu · bản có dữ liệu · bản KHÔNG có dữ liệu · chân bảng sổ lệnh)

Phải kiểm và trả lời:
(a) Đối chiếu mẫu ↔ ảnh chụp: nền `#F3F5F7`, thẻ trắng bo 10px viền `#DDE2E8`, pill bo 999px (ok/warn/bad),
    nhãn 12px CHỮ HOA `#5B6470`, chữ quyết định 56px mono, lưới 260|1fr|340, bảng: th `#5B6470` viền dưới 2px,
    số `.n` căn phải + mono. **Chỉ ra chỗ LỆCH có bằng chứng (ảnh/ô nào).**
(b) Font: có phải IBM Plex Sans/Mono tự phục vụ (không CDN)? có tệp font trong gói/`dist` không?
(c) Trung thực dữ liệu thiếu: ô nào thiếu số có hiện `—` **kèm LÝ DO** không? có chỗ nào hiện `0` cho giá trị null
    (đây là lỗi "nói dối" theo luật dự án) — kiểm trong mã (`07_dashboard/src`) và trong ảnh.
(d) Truy cập/khả dụng: focus thấy rõ? vùng bấm ≥44px? `prefers-reduced-motion`? có tràn ngang ở 375/768px?
(e) Nêu 3-5 điểm ĐÁNG SỬA nhất (ưu tiên theo mức) + LỰA CHỌN cách sửa (rẻ/đắt, rủi ro gì).

Đầu ra: PHÁT HIỆN (mức + bằng chứng ảnh/dòng mã) + trả lời (a)-(e) + LỰA CHỌN + khuyến nghị.
```

---

## Gợi ý cho chủ dự án khi nhận báo cáo về
1. Chỉ tin phát hiện nào có **bằng chứng chỉ đích danh** (tệp:dòng / dòng CSV / ảnh). Phát hiện không có bằng chứng ⇒ trả lại.
2. Nếu 2 agent nói NGƯỢC nhau ⇒ yêu cầu cả hai dán output thô đã dùng để kết luận.
3. Mọi "sửa để có lãi" phải **tính bằng số** và phải là **what-if** (không đổi `.env`/không đổi engine cho tới khi có
   bằng chứng trên nhiều pha dữ liệu + 1 vòng soi chéo khác họ model).
