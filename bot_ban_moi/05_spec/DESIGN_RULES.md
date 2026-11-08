# QUY TẮC THIẾT KẾ GIAO DIỆN ARG-X (bắt buộc cho P8-5 · P9-4 · mọi UI sau này)

Nguồn: **bảng ưu tiên 10 hạng mục của skill `ui-ux-pro-max`** (skill này trong bản cài hiện tại **không kèm
`search.py`/cơ sở dữ liệu** để tra cứu — nên đây là **quy tắc nền của skill + ràng buộc trực tiếp của chủ dự án**,
KHÔNG phải "kết quả tra cứu". Ghi rõ để sau này không ai tưởng là dữ liệu tra cứu.)

## 0. Ràng buộc của chủ dự án (ưu tiên cao nhất)
- **Minimal**: **KHÔNG bo tròn** (`border-radius: 0` toàn cục), không gradient, không đổ bóng, không icon trang trí.
- **Dày thông tin (density cao)**: mọi thứ quan trọng thấy được trong **1 màn 1366×768**, không cần cuộn.
- **Đẹp có quy tắc**: mỗi quyết định thị giác phải giải thích được (nói *vì sao*, không "thấy đẹp thì để").
- Biểu đồ nến **TradingView** (xem mục 6 bên dưới + `DASHBOARD_SPEC.md`).

## 1. Tương phản & khả dụng (CRITICAL — hạng 1)
- Mọi chữ trên nền phải đạt **tương phản ≥ 4.5:1** (chữ nhỏ) / ≥ 3:1 (chữ lớn). Kiểm bằng giá trị hex thật, ghi vào notes.
- **Bàn phím dùng được toàn bộ**: tab tới mọi nút/ô, **giữ viền focus rõ** (KHÔNG `outline: none`), Enter/Esc hoạt động.
- Nút chỉ có icon thì **bắt buộc** có `aria-label` + `title`.
- Trạng thái (khớp/lỗi/chờ) **không được chỉ dùng màu** — phải kèm **ký hiệu hoặc chữ** (▲▼● / "KHỚP"/"LỖI").

## 2. Chạm & phản hồi (CRITICAL — hạng 2)
- Mọi phần tử bấm được **≥ 44×44 px** (hoặc có padding đủ), cách nhau **≥ 8 px**.
- Phản hồi khi tải/bấm: đổi trạng thái **ngay** (< 100 ms) — không có nút "im lặng".
- Không phụ thuộc `hover` để hiện thông tin quan trọng (dùng cả focus + hiển thị luôn).

## 3. Hiệu năng (HIGH — hạng 3)
- Dữ liệu dày ⇒ **ảo hoá danh sách** (sổ lệnh có thể dài): chỉ render phần nhìn thấy.
- **Không nhảy bố cục (CLS)**: ô số phải có **độ rộng cố định** (tabular/monospace) để số đổi không đẩy layout.
- Cập nhật 2–5 s: **debounce/gộp** các lần vẽ, không vẽ lại cả trang cho một con số.
- Không tài nguyên ngoài (0 CDN) trừ khi có **duyệt riêng** (xem mục 6).

## 4. Chọn phong cách (HIGH — hạng 4)
- **Một** phong cách duy nhất: *terminal tài chính tối giản* (nền tối, 1 màu nhấn, chữ đẳng khoảng cho số).
- **Không trộn** phong cách (không vừa phẳng vừa skeuomorphic); **không dùng emoji làm icon** — dùng SVG hoặc ký tự hình học.

## 5. Bố cục (HIGH — hạng 5)
- **Không cuộn ngang** ở 1366×768; không đặt bề rộng cố định bằng px cứng cho cột chính.
- Lưới dày: dùng **lưới 8px** cho khoảng cách; cột số **căn phải**, nhãn **căn trái**, chữ hoa nhỏ.

## 6. Màu sắc (MEDIUM — hạng 6)
- **Token ngữ nghĩa** (không hex rải rác trong component): `--bg`, `--panel`, `--border`, `--text`, `--muted`,
  `--up` (xanh), `--down` (đỏ), `--warn` (hổ phách), `--accent`. **Mọi** màu dùng qua token.
- Đỏ/xanh phải phân biệt được với người mù màu: kèm **dấu ▲/▼** và chênh lệch dạng số.
- Chữ nền body **≥ 12 px** (mã số 12–13 px monospace), line-height ≥ 1.4.

## 7. Chuyển động (MEDIUM — hạng 7)
- **Rất nhịp nhàng**: 120–180 ms cho đổi trạng thái; **không** animate `width/height`; tôn trọng
  `prefers-reduced-motion`.
- Chuyển động phải **mang nghĩa** ( số vừa cập nhật nháy nhẹ), không để "cho vui".

## 8. Biểu mẫu & phản hồi (MEDIUM — hạng 8)
- **Nhãn hiển thị luôn** (không chỉ placeholder); lỗi hiện **ngay cạnh ô** (không dồn lên đầu trang);
  nút nguy hiểm (Xoá khoá, Bật LIVE) **xác nhận 2 bước**.

## 9. Điều hướng (HIGH — hạng 9)
- Dashboard là **một trang** (không router rườm rà): các khối neo bằng id; nút "Mở dashboard" từ launcher
  mở thẳng trang đã đăng nhập token (không lộ token trong URL — xem `DASHBOARD_SPEC.md`).

## 10. Biểu đồ & dữ liệu (LOW — hạng 10)
- Nến: **TradingView Lightweight Charts** (thư viện chính chủ, nhúng sẵn, không CDN).
- Trục thời gian theo **nến đã đóng**; có **chú giải + tooltip**; không chỉ dùng màu để phân biệt chuỗi.

## 6bis. Về "chart lấy dữ liệu từ TradingView như MetaMask" (chủ dự án yêu cầu)
- **MetaMask nhúng widget TradingView Advanced Chart** (`tv.js` / `s3.tradingview.com`) ⇒ **dữ liệu thật của TradingView**.
- Muốn y hệt thì phải: (a) **nới egress allowlist** thêm `*.tradingview.com` + `s3.tradingview.com` (hiện luật local-only
  chỉ cho 4 đích) ⇒ **phải ghi vào `argx/SPEC_CONFLICTS.md` như một quyết định của chủ dự án**; (b) nêu rõ hệ quả:
  trang dashboard sẽ **gọi ra ngoài** (TradingView thấy symbol/mã truy cập của máy), nhưng **đường giao dịch của bot
  KHÔNG phụ thuộc** widget này.
- **Bắt buộc làm kèm phương án dự phòng**: nếu không có mạng ⇒ tự chuyển về **Lightweight Charts + nến của bot**,
  và hiện ghi chú "đang dùng dữ liệu nội bộ (offline)". Dashboard **không được** trắng trang vì TradingView chết.
- Ghi rõ trong notes: đã nới allowlist hay chưa, và lý do.
