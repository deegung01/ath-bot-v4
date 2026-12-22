# Hướng dẫn Deploy ATH BOT (V5) lên Cloud (Render + UptimeRobot + Vercel + Supabase)

> **Lưu ý an toàn:** Mặc định luôn là `MODE=PAPER` / `EXECUTION_MODE=PAPER` (không phát giao dịch tiền thật). Không bao giờ đưa `PRIVATE_KEY` hoặc `SUPABASE_SERVICE_ROLE_KEY` lên GitHub hay frontend Vercel.

---

## Bước 1: Supabase (Database Postgres bền vững)
1. Tạo project mới trên [Supabase](https://supabase.com).
2. Vào **SQL Editor → New Query**, dán toàn bộ nội dung file [`cloud/supabase/schema.sql`](./supabase/schema.sql) và bấm **Run** để tạo 3 bảng `v3_state`, `trades`, `bot_events` (đã bật RLS khóa truy cập ẩn danh).
3. Vào **Project Settings → API**, lấy:
   - `Project URL` → dùng cho `SUPABASE_URL`
   - `service_role` key → dùng cho `SUPABASE_SERVICE_ROLE_KEY` (chỉ đặt trên Render, tuyệt đối không đặt trên Vercel).

## Bước 2: Render (Backend Rust `api`)
1. Push repo lên GitHub (file [`render.yaml`](../render.yaml) và [`cloud/render/Dockerfile`](./render/Dockerfile) đã cấu hình sẵn).
2. Vào [Render](https://render.com) → **New + → Blueprint** → chọn repo GitHub của bạn.
3. Điền các biến môi trường bí mật khi Render hỏi:
   - `DASHBOARD_AUTH_TOKEN`: tự tạo chuỗi ngẫu nhiên dài (ví dụ 32+ ký tự).
   - `SUPABASE_URL` & `SUPABASE_SERVICE_ROLE_KEY`: lấy từ Bước 1.
   - `CORS_ALLOWED_ORIGIN`: tạm để `*` hoặc điền URL Vercel sau Bước 4 (ví dụ `https://ath-bot-dashboard.vercel.app`).
4. Sau khi deploy xong, mở `https://<ten-service>.onrender.com/health` — thấy `{"ok":true,...}` là thành công. (Dashboard đọc dữ liệu qua các route `/api/status`, `/api/config/summary`, `/api/v4/portfolio`, `/api/market/scanner`, …).

## Bước 3: UptimeRobot (Giữ Render Free không bị ngủ)
1. Đăng ký/đăng nhập [UptimeRobot](https://uptimerobot.com) (gói Free).
2. Bấm **Add New Monitor**:
   - **Monitor Type:** `HTTP(s)`
   - **Friendly Name:** `ATH Bot API`
   - **URL (or IP):** `https://<ten-service>.onrender.com/health`
   - **Monitoring Interval:** `5 minutes`
3. Lưu lại — UptimeRobot sẽ ping `/health` mỗi 5 phút giúp Render không bị spin-down.

## Bước 4: Vercel (Web Dashboard)
1. Vào [Vercel](https://vercel.com) → **Add New… → Project** → chọn repo GitHub.
2. Ở phần **Root Directory**, chọn `web` (frontend React/Vite trong workspace hiện tại; `web/vercel.json` đã cấu hình build).
3. Thêm biến môi trường (**Environment Variables**):
   - `VITE_API_BASE_URL` = `https://<ten-service>.onrender.com` (không có dấu `/` ở cuối).
4. Bấm **Deploy**.
5. Lấy domain Vercel vừa cấp (ví dụ `https://ath-bot-dashboard.vercel.app`), quay lại Render → Environment → cập nhật `CORS_ALLOWED_ORIGIN` thành đúng domain Vercel đó.
6. Mở trang Vercel, dán **mã kết nối** (giá trị `DASHBOARD_AUTH_TOKEN` đã đặt trên Render) vào ô kết nối → bấm **Áp dụng** để kết nối dữ liệu live từ Render. Mở **Tổng quan** kiểm tra trạng thái kết nối, chế độ chạy và danh mục V4 hiển thị đúng.

---

## Bước 5: Vận hành Thương mại & Cấp phát Bản quyền (Cloud + Local)

1. **Cấp phát License Key cho khách hàng trên Supabase (`public.licenses`)**:
   ```sql
   INSERT INTO public.licenses (license_key, customer_email, plan_tier, deployment_mode, status, max_bots)
   VALUES ('ATH-CLOUD-2026ABCDEF012345', 'khachhang@example.com', 'CLOUD_PRO', 'CLOUD', 'ACTIVE', 1);
   ```
   - `plan_tier`: `TRIAL`, `LOCAL_PRO`, `CLOUD_PRO`, `ENTERPRISE`.
   - Với khách chạy **Local Desktop offline**, có thể cấp key định dạng `ATH-LOCAL-<14_HEX><2_HEX_CHECKSUM>` để bot xác thực cục bộ không cần internet tới Supabase.
2. **Trải nghiệm Hybrid trên 1 Dashboard duy nhất**:
   - Khách hàng mở tab **Dịch vụ & Bản quyền** trên Web Dashboard (Vercel hoặc Local) để:
     - Nhập & kích hoạt `License Key` (`POST /api/license/activate`).
     - Chuyển đổi qua lại giữa **Local Desktop (`127.0.0.1:8787`)** và **Cloud Server (Render URL)**.
     - Tải xuống gói chẩn đoán an toàn `ath-bot-diagnostics.json` (đã ẩn 100% `PRIVATE_KEY` và token) khi cần hỗ trợ kỹ thuật.
