package ui

// drag.go — P9-shell8b: KÉO CỬA SỔ BẰNG **ĐƯỜNG CHUẨN CỦA WINDOWS**.
//
// LỊCH SỬ (giữ lại để không ai "tối ưu" ngược về đường cũ):
//   · shell5: để `WM_NCLBUTTONDOWN`/HTCAPTION rơi xuống `DefWindowProcW` ⇒ DefWindowProc TỰ MỞ vòng lặp
//     modal kéo cửa sổ NGAY TRONG lời gọi đó (đo được 4760 ms cho một lượt kéo, `WM_SYSCOMMAND` 4758 ms
//     lồng bên trong). Cửa sổ kéo ĐƯỢC nhưng pump không quay về vòng `GetMessage` ⇒ "Not Responding".
//   · shell7: để tránh vòng lặp đó, vỏ TỰ KÉO (SetCapture + SetWindowPos theo delta con trỏ) và TỪ CHỐI
//     `SC_MOVE`/`SC_SIZE`. Hệ quả ĐO ĐƯỢC: cửa sổ **dời 0 px** — vì với một cú bấm THẬT vào thanh tiêu đề,
//     `DefWindowProc` xử lý `WM_NCLBUTTONDOWN` bằng cách gửi `WM_SYSCOMMAND`/`SC_MOVE` trở lại cửa sổ, mà
//     vỏ đã từ chối chính lệnh ấy ⇒ không còn đường nào dời cửa sổ. Đường "tự kéo" chỉ sống khi lparam
//     tình cờ mang mã HTCAPTION (điều KHÔNG xảy ra với chuột thật — xem mục ĐÚNG TRƯỜNG BÊN DƯỚI).
//   · shell8b (bản này): trả về ĐÚNG đường chuẩn, như tài liệu Win32 mô tả cho việc tự kéo cửa sổ:
//         người dùng bấm thanh tiêu đề ⇒ vỏ `ReleaseCapture()` rồi `PostMessage(hwnd, WM_NCLBUTTONDOWN,
//         HTCAPTION, 0)`; lượt message NẠP LẠI ấy được đưa xuống `DefWindowProcW` ⇒ **Windows tự kéo**, có
//         snap/Aero-snap, kéo trong suốt, kẹp trong màn hình… tất cả những thứ phải "tự viết lại" ở shell7.
//
// ĐÚNG TRƯỜNG CỦA MÃ HIT-TEST (lỗi kỹ thuật của shell7, đã sửa): với `WM_NCLBUTTONDOWN`, **wParam LÀ mã
// hit-test** (HTCAPTION = 2) còn lparam là TOẠ ĐỘ CON TRỎ trên màn hình (LOWORD=x, HIWORD=y). Shell7 đọc
// `LOWORD(lparam)` nên với chuột thật (x thường là hàng trăm) nó KHÔNG nhận ra lượt kéo thanh tiêu đề, còn
// trong test (lparam giả có LOWORD=2) thì "xanh" — một test tự khẳng định giả định của chính nó.
// Ở đây kiểm `wParam`, và test TRÊN CỬA SỔ THẬT khẳng định lại bằng SỐ ĐO (bộ đếm `winDragPosts` > 0 khi
// kéo bằng chuột thật + cửa sổ dời > 0 px).
//
// VÌ SAO ReleaseCapture TRƯỚC: nếu cửa sổ (hoặc control con) đang giữ capture chuột thì vòng lặp kéo của
// Windows không nhận được chuỗi message cần thiết; nhả capture TRƯỚC khi nạp lại message là bước chuẩn của
// cùng thủ thuật này (và cũng là điều shell7 thiếu khi nó giữ capture cho đường tự kéo).
//
// CHI PHÍ: mỗi lượt bấm chỉ 2 lệnh Win32 (ReleaseCapture + PostMessage) rồi trả về ngay; việc dời cửa sổ do
// WINDOWS làm trong vòng lặp modal của nó (đúng như mọi ứng dụng Win32 khác — vòng lặp ấy VẪN dispatch
// message, nên probe `wmAppGuard` được trả lời trong lúc kéo; xem test cửa sổ thật).

import (
	"time"
	"unsafe"

	"athshell/internal/winapi"
)

// isCaptionHitTest trả true nếu message non-client đang nói về THANH TIÊU ĐỀ.
//
// QUY TẮC TRƯỜNG (không đoán): `WM_NCLBUTTONDOWN` đặt mã hit-test ở **wParam** và toạ độ con trỏ ở lparam.
// Vẫn nhận thêm trường hợp `LOWORD(lparam) == HTCAPTION` — dùng cho message TỔNG HỢP (một số đường nội bộ,
// vd `WM_NCLBUTTONDOWN` do chính vỏ nạp lại với lparam = 0 thì không khớp, nhưng message do người dùng
// chuyển tiếp từ control con có thể mang hit-test ở lparam) — nhờ vậy không có lượt bấm nào bị "rơi".
func isCaptionHitTest(wparam uintptr, lparam unsafe.Pointer) bool {
	if wparam == winapi.HTCAPTION {
		return true
	}
	return winapi.Int16Lo(uintptr(lparam)) == winapi.HTCAPTION
}

// startCaptionDrag: bấm thanh tiêu đề ⇒ nhả capture rồi NẠP LẠI message để Windows tự kéo.
// Trả về 0 cho wndProc (đã xử lý xong, không hỏi DefWindowProc ở lượt này).
func (a *App) startCaptionDrag(hwnd uintptr) uintptr {
	if hwnd == 0 {
		return 0
	}
	a.callProc(winapi.ReleaseCapture, callReleaseCapture)
	// Cờ để lượt message NẠP LẠI (tới qua hàng đợi) đi thẳng xuống DefWindowProc — nếu không có cờ này thì
	// chính vỏ lại nạp lại lần nữa ⇒ vòng lặp vô tận.
	a.captionDragRePosted.Store(true)
	winapi.PostMessageW.Call(hwnd, winapi.WM_NCLBUTTONDOWN, uintptr(winapi.HTCAPTION), 0)
	a.winDragPosts.Add(1)
	a.tracef("drag: đã ReleaseCapture + PostMessage(WM_NCLBUTTONDOWN/HTCAPTION) cho hwnd=%d — Windows sẽ tự kéo", hwnd)
	return 0
}

// handCaptionDragToWindows: lượt message NẠP LẠI ⇒ đưa xuống DefWindowProcW (ĐƯỜNG CHUẨN: Windows mở vòng
// lặp dời cửa sổ của chính nó). Đây là lời gọi Win32 DUY NHẤT trong vỏ có thể chạy lâu bằng cả lượt kéo —
// và đó là hành vi ĐÚNG của mọi cửa sổ Win32 (vòng lặp ấy vẫn dispatch message, nên pump vẫn trả lời probe).
func (a *App) handCaptionDragToWindows(hwnd uintptr) uintptr {
	a.captionDragRePosted.Store(false)
	a.winDragHanded.Add(1)
	a.tracef("drag: lượt nạp lại tới ⇒ chuyển xuống DefWindowProcW (Windows tự kéo) hwnd=%d", hwnd)
	return a.defProc(hwnd, winapi.WM_NCLBUTTONDOWN, uintptr(winapi.HTCAPTION), 0)
}

// cancelCaptionDrag xoá cờ khi lượt kéo bị huỷ giữa đường (mất capture / huỷ thao tác) ⇒ lượt bấm SAU vẫn
// đi qua đường "nạp lại" bình thường thay vì lọt thẳng xuống DefWindowProc vì cờ cũ còn sót.
func (a *App) cancelCaptionDrag() {
	a.captionDragRePosted.Store(false)
}

// windowRect đọc hình chữ nhật cửa sổ (toạ độ màn hình) — đo + ghi tên lệnh (test kéo cửa sổ dùng nó để
// khẳng định cửa sổ DỜI BAO NHIÊU px).
func (a *App) windowRect(hwnd uintptr) winapi.RECT {
	var rc winapi.RECT
	a.callProc(winapi.GetWindowRect, callGetWindowRect, hwnd, winapi.Ptr(unsafe.Pointer(&rc)))
	return rc
}

// bringToFront đưa cửa sổ lên trước — CHẠY Ở GOROUTINE RIÊNG (SetForegroundWindow có thể chặn hàng trăm ms;
// nhật ký thật đã thấy ~450 ms). Có ĐO + ghi tên lệnh nếu vượt ngưỡng.
func (a *App) bringToFront(hwnd uintptr) {
	if hwnd == 0 {
		return
	}
	go func() {
		t0 := time.Now()
		winapi.SetForegroundWindow.Call(hwnd)
		d := time.Since(t0)
		if d >= slowCallWarn {
			a.recordSlowCall(callSetForegroundWindow, d)
		}
		a.tracef("bringToFront: SetForegroundWindow hwnd=%d xong sau %d ms (ngoài luồng pump)", hwnd, d.Milliseconds())
	}()
}

// setCursorArrow đặt con trỏ mũi tên bằng handle ĐÃ NẠP MỘT LẦN (không LoadCursorW trong message).
func (a *App) setCursorArrow() {
	if a.cursorArrow == 0 {
		return
	}
	a.callProc(winapi.SetCursor, callSetCursor, a.cursorArrow)
}
