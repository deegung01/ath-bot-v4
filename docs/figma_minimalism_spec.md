# Figma Minimalism Spec — ATH Bot V3

- **Figma File:** `https://www.figma.com/design/z3VklTVRWqC0jFhdA83Pyt` (`fileKey: z3VklTVRWqC0jFhdA83Pyt`)
- **Reference Screenshots:**
  - `docs/figma/dashboard.png` (`node 1:2`, 1440×900)
  - `docs/figma/launcher-control.png` (`node 1:98`, 1080×720)
  - `docs/figma/launcher-settings.png` (`node 1:140`, 1080×720)
- **Full `get_design_context` JSX/Tailwind exports:**
  - Node `1:2` (Web Dashboard): `C:\Users\Admin\.gemini\antigravity\brain\4f24257c-f50e-4e3f-bfc3-1a1df5c0cf13\.system_generated\steps\1877\output.txt`
  - Node `1:98` (Launcher Control Center): `C:\Users\Admin\.gemini\antigravity\brain\4f24257c-f50e-4e3f-bfc3-1a1df5c0cf13\.system_generated\steps\1878\output.txt`

## Layout & Minimalism Rules (Apply to Code, NOT just colors)
1. **Web Dashboard (`bot_ban_moi/07_dashboard/src/**`)**:
   - **Header 1 hàng gọn:** `ATH BOT` + pill `V3` + pill `Arbitrum One` + pill `PAPER` bên trái; ô Token gọn + nút `Áp dụng` (accent) + `Kill Switch` (viền đỏ) bên phải. Ẩn bớt các badge/text kỹ thuật rườm rà khỏi thanh header chính (đưa vào Telemetry hoặc tooltip).
   - **Dải 3 Tab:** `Tổng quan` | `Chi tiết swap` | `Telemetry` (dạng segmented/pill gọn dưới header).
   - **Bố cục 2 cột rõ ràng (thay cho kiểu nhồi 3 cột chật chội + nhiều chữ):**
     - **Cột trái chính (`flex-1`):**
       1. `HeroDecisionCard`: Tiêu đề nhỏ `QUYẾT ĐỊNH HIỆN TẠI` + pill `V3 · Khiên tiền mặt (USDT)` (hoặc trạng thái `v3State`), chữ quyết định lớn `NO_TRADE` / `ENTRY` / `EXIT`, 1 câu tóm tắt ngắn gọn dễ hiểu (ẩn ghi chú kỹ thuật dài/raw path vào `<details>` hoặc tab `Telemetry`), và dải gate pill chấm `6px`.
       2. `Lưới KPI 3×2`: 6 thẻ số liệu gọn (`NOTIONAL`, `PRICE IMPACT`, `POOL FEE`, `GAS (USD)`, `TOTAL COST`, `EST. NET PNL`), mỗi thẻ chỉ gồm nhãn + giá trị lớn (ẩn giải thích dài vào tooltip/`title`).
       3. `ChartCard`: Biểu đồ nến nội bộ / TradingView với header gọn.
     - **Cột phải (`~360px`):**
       1. `AccountRiskCard` (`TÀI KHOẢN & RỦI RO`): danh sách key-value sạch sẽ (`Mode`, `Equity`, `Tier`, `Circuit Breaker`, `Gas`, `Risk`).
       2. `RecentTradesCard` (`GIAO DỊCH GẦN ĐÂY`): bộ lọc `Hôm nay | 7 ngày | Tất cả` + bảng/danh sách lệnh gọn, đẩy toàn bộ ghi chú dài (`db_unavailable`, giải thích từng cột) vào `<details>` thu gọn mặc định.
2. **Desktop Launcher (`bot_ban_moi/06_ma_van_hanh/launcher/src/ui.html`)**:
   - **Topbar 1 hàng:** `ATH Bot · V3` | Segmented switch (`Control Center` / `Cài đặt`) | Pill `PAPER · Trạng thái`.
   - **Control Center:** Action Bar gọn (`Khởi động Bot`, `Dừng`, `Khởi động lại`, `Mở Web Dashboard`), dải 5 ô stat ngang đều (`TRẠNG THÁI`, `MẠNG`, `CHẾ ĐỘ`, `CỔNG`, `VÍ`), và khung `NHẬT KÝ VẬN HÀNH` rộng thoáng.
   - **Settings:** Lưới 2 cột sạch sẽ (`Mạng & Chế độ`, `Ví & Khoá riêng` với `PRIVATE_KEY` che `••••••••`, `Dashboard & Xác thực`, `Chiến lược V3 & Giáp bảo vệ`, `RPC Node`, `Telegram`) + sticky footer (`Xoá khoá (PRIVATE_KEY)`, `Tải lại .env`, `Lưu .env`).
3. **Color System:**
   - Thống nhất 1 hệ màu tối tối giản giữa Dashboard và Launcher (giữ Carbon-Obsidian `#090a0d`/`#101216`/`#171a20` + Cobalt Signal Blue `#2563eb`/`#60a5fa` hoặc chọn đồng bộ 1 hệ duy nhất, không trộn 2 hệ khác nhau).
