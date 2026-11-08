# SPEC DASHBOARD ARG-X — yêu cầu của chủ dự án (15/10/2026)

**Phạm vi:** áp cho **P9-4** (dashboard React/Vite trong stack Rust). Nếu chủ dự án muốn thấy sớm, cùng spec này
có thể áp tạm cho dashboard TS hiện có (`argx/src/dashboard/`) — nhưng nơi ở cuối cùng là P9-4.

Nguyên tắc chung: **minimal** (không viền bo tròn, không gradient, không đổ bóng), chữ số **rõ ràng**, mọi con số
có **nguồn** và **thời điểm** — không có số nào "tự xuất hiện" mà không nói từ đâu ra.

## 1. Độ trễ (latency)
- Hiện **độ trễ từng kênh**, cập nhật liên tục: (a) RPC (ms cho `eth_call` gần nhất), (b) feed OKX, (c) feed Kraken,
  (d) tổng vòng `quote → mô phỏng` (ms).
- Phân biệt rõ **độ trễ đo được** vs **tuổi dữ liệu** (`quote age` — thứ mà cổng `STALE_QUOTE` dùng).
- Nếu một kênh không đo được ⇒ hiện `—` + lý do, **KHÔNG** hiện `0`.

## 2. Pool hiện tại
- Địa chỉ pool · **fee tier** · **liquidity()** hiện tại · tỉ lệ giá trong pool · pool này được CHỌN vì sao
  (`pickBestQuoteNet`: rẻ nhất theo net sau gas). Nếu chưa chọn được pool ⇒ hiện lý do (`NO_POOL`/`ZERO_LIQUIDITY`).

## 3. Biểu đồ nến từ TradingView
- Dùng **TradingView Lightweight Charts** (thư viện chính chủ TradingView — NHÚNG SẴN trong repo, **không CDN**).
- **Dữ liệu nến là của bot** (OKX + Kraken, chỉ nến ĐÃ ĐÓNG, có đối chiếu 2 nguồn + cờ `degraded`).
- ⚠️ **Không thể** lấy dữ liệu trực tiếp từ TradingView: (a) luật egress chỉ cho `rpc/uniswap_api/market_data/telegram`,
  (b) TradingView không mở API dữ liệu miễn phí. Muốn đúng "chart TradingView thật" thì phải **nhúng iframe widget**
  của họ ⇒ **phá luật local-only** (phải xin chủ dự án duyệt riêng). Mặc định: **thư viện TradingView + dữ liệu của bot**.

## 4. Sổ lệnh kiểu MetaMask (activity list)
- Bảng cuộn được, mới nhất trên cùng: **thời gian · loại (BUY/SELL/EXIT + mã §108) · lượng vào · lượng ra ·
  giá khớp · giá trị USD · phí pool · gas · trạng thái (chờ/khớp/revert) · tx hash (rút gọn, bấm ra explorer)**.
- Đọc từ SQLite **chỉ-đọc** (`cycles`, `trades`, `txs`). Trạng thái lấy từ **chain là nguồn sự thật** (§130).
- Có bộ lọc: hôm nay / 7 ngày / tất cả; tổng PnL ở chân bảng.

## 5. Giao diện tối giản — KHÔNG bo tròn
- Bỏ toàn bộ `border-radius` (nút, thẻ, ô nhập) · bỏ gradient/đổ bóng · 1 màu nền + 1 màu viền 1px + 1 màu nhấn.
- Số dùng **font đẳng khoảng (monospace)**, căn phải; nhãn chữ nhỏ, chữ hoa, giãn nhẹ.
- Mật độ cao: mọi thứ quan trọng nhìn thấy trong 1 màn không cần cuộn ở màn 1366×768.
- Trạng thái bằng **màu chữ + ký hiệu** (▲/▼/●), không bằng icon trang trí.

## 6. Khối lượng 24h của cặp
- Tổng volume 24h của cặp WETH/USDT0 từ **nến đã đóng** (cộng volume 24 nến 1H) — ghi rõ "từ OKX+Kraken, nến đã đóng".
- Kèm **số lệnh 24h** và **số chu kỳ** bot đã chạy.

## 7. "Lãi suất mở"
- ⚠️ **Bản chất:** đây là **pool spot AMM**, KHÔNG có open interest / funding rate như perp.
  Thứ tương đương và có thật để hiển thị: **TVL/liquidity của pool** · **độ sâu quanh giá hiện tại** ·
  **lượng token 2 bên pool**. Mặc định hiển thị đúng những cái đó và ghi nhãn "TVL/thanh khoản pool (spot)".
- Nếu chủ dự án muốn số kiểu perp (OI/funding) thì phải thêm **nguồn dữ liệu thứ ba** (ngoài allowlist) ⇒ **cần duyệt riêng**.

## 8+9. Giá tham chiếu & giá theo từng nguồn
- **Giá tham chiếu** = mid đồng thuận 2 nguồn (giá "thị trường"), kèm **thời điểm đo** và cờ `degraded`.
- **Giá từng nguồn**: OKX riêng · Kraken riêng · **độ lệch giữa 2 nguồn (bps)** · ngưỡng cho phép
  (`MAX_FEED_QUOTE_DEVIATION_BPS`) để thấy còn bao xa mới bị cổng chặn.
- **Giá pool** (giá thực thi được) đặt cạnh giá tham chiếu + **chênh lệch bps** — đây là con số quyết định.

## 10. "Luôn cập nhật giá" + swap gồm những gì
Bảng **chi tiết một lệnh swap** (cập nhật 2–5 s, hoặc ngay khi bot chuẩn bị lệnh), mỗi dòng có nhãn rõ:
| Hạng mục | Nguồn |
|---|---|
| Lượng vào (`amountIn`) · ước lượng nhận (`amountOut`) | quote |
| **Phí pool** (fee tier → bps) | quote |
| **Trượt giá/price impact** (bps) | quote |
| **Phí gas** (USD + bps của notional) | chain + config |
| **Phí L1 (Arbitrum)** | ArbGasInfo |
| **Dung sai trượt giá** + **nhận tối thiểu (`amountOutMinimum`)** | config (`DEFAULT_SLIPPAGE_BPS`) |
| **Lệch feed vs quote** (bps) + trần cho phép | gates §68 |
| **Ngưỡng lợi nhuận cần** (`requiredTargetBps`) vs kế hoạch | §61 |
| **Tuổi quote** (ms) vs `MAX_QUOTE_AGE_MS` | §49 |
| **Tổng chi phí vòng lệnh** (bps và USD) + **PnL ròng dự kiến** | §61/§63 (một mô hình duy nhất, không đếm trùng) |

## Luật cứng (không đổi)
Dashboard **chỉ 127.0.0.1** + **token** (header, không URL) · **0 CDN** · không rò bí mật (token/RPC/khoá) ·
mọi chỉ báo §166 phải còn · không đọc DB để GHI (chỉ-đọc) · không ký/không phát.
