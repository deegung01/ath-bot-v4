package ui

// shell8b_test.go — P9-shell8b: KÉO CỬA SỔ (đường chuẩn của Windows) + THẺ/NÚT/LED/LOG theo ảnh Figma.
//
// BỐI CẢNH (đo được, không phải suy đoán):
//   · shell5: WM_NCLBUTTONDOWN/HTCAPTION rơi xuống DefWindowProcW ⇒ nó tự mở vòng lặp modal → cửa sổ kéo
//     ĐƯỢC nhưng một lượt kéo chiếm luồng pump 4760 ms ("Not Responding").
//   · shell7: vỏ tự kéo (SetCapture + SetWindowPos) + TỪ CHỐI SC_MOVE ⇒ pump thoát, NHƯNG cửa sổ **DỜI 0 px**
//     vì với chuột thật, DefWindowProc dời cửa sổ bằng cách gửi lại WM_SYSCOMMAND/SC_MOVE mà vỏ đã từ chối
//     (ngoài ra shell7 đọc mã hit-test ở LOWORD(lparam) trong khi Win32 đặt nó ở wParam).
//   · shell8b (bản này): WM_NCLBUTTONDOWN/HTCAPTION ⇒ ReleaseCapture() + PostMessage(WM_NCLBUTTONDOWN,
//     HTCAPTION, 0); lượt nạp lại đi xuống DefWindowProcW ⇒ WINDOWS tự kéo.
//
// BA TẦNG KIỂM:
//  1. TIÊM STUB `a.defProcFn` ⇒ khẳng định lượt bấm THẬT chỉ nhả capture + nạp lại (không hỏi DefWindowProc),
//     lượt NẠP LẠI mới đi xuống DefWindowProc (đúng một lần, wparam = HTCAPTION), và SC_MOVE KHÔNG còn bị
//     từ chối (đối chứng: nếu còn từ chối thì cửa sổ lại "dời 0 px").
//  2. SOAK 1000 lượt bấm+nạp lại: mỗi lượt phía pump < 100 ms, không tạo GDI object.
//  3. CỬA SỔ THẬT + CHUỘT THẬT (mouse_event): đọc WindowRect TRƯỚC/SAU và KHẲNG ĐỊNH cửa sổ DỜI > 0 px;
//     đồng thời chứng minh trong lúc kéo pump vẫn trả lời probe (vòng lặp của Windows vẫn dispatch message).

import (
	"os"
	"runtime"
	"strings"
	"sync"
	"testing"
	"time"
	"unsafe"

	"athshell/internal/winapi"
)

// fakeCoordLParam dựng LPARAM TOẠ ĐỘ CON TRỎ (đúng như Windows gửi cho WM_NCLBUTTONDOWN: LOWORD=x,
// HIWORD=y) mà KHÔNG đổi uintptr→unsafe.Pointer (go vet cờ "possible misuse of unsafe.Pointer").
// Vùng cấp phát 256 KB > 65535 nên mọi delta 16 bit đều nằm TRONG vùng (an toàn, không đọc gì).
func fakeCoordLParam(x, y int) (unsafe.Pointer, []byte) {
	buf := make([]byte, 1<<18)
	base := unsafe.Pointer(&buf[0])
	want := uintptr(uint16(x)) | uintptr(uint16(y))<<16
	delta := (want - uintptr(base)) & 0xFFFF
	return unsafe.Add(base, delta), buf
}

// 1. ĐƯỜNG KÉO CHUẨN: bấm thật ⇒ nhả capture + nạp lại; lượt nạp lại ⇒ Windows tự kéo. Không từ chối SC_MOVE.
func TestCaptionDragStandardPathNeverDeniesSysCommand(t *testing.T) {
	a, s, dir := newSoak4Settings(t)
	defer os.RemoveAll(dir)

	const hwndFake = 0x1234
	var mu sync.Mutex
	seen := map[uint32]int{}
	a.defProcFn = func(hwnd uintptr, msg uint32, wparam, lparam uintptr) uintptr {
		mu.Lock()
		seen[msg]++
		mu.Unlock()
		return 0
	}
	count := func(msg uint32) int {
		mu.Lock()
		defer mu.Unlock()
		return seen[msg]
	}

	coord, keep := fakeCoordLParam(612, 58) // toạ độ con trỏ "thật" (LOWORD ≠ HTCAPTION ⇒ bẫy của shell7)
	defer runtime.KeepAlive(keep)
	client, keep2 := fakeCoordLParam(winapi.HTCLIENT, winapi.WM_MOUSEMOVE) // LOWORD = mã hit-test của WM_SETCURSOR
	defer runtime.KeepAlive(keep2)

	// (a) LƯỢT BẤM THẬT: mã hit-test nằm ở WPARAM ⇒ vỏ nhả capture + nạp lại message, KHÔNG hỏi DefWindowProc.
	if r := a.wndProc(hwndFake, winapi.WM_NCLBUTTONDOWN, winapi.HTCAPTION, coord); r != 0 {
		t.Fatalf("lượt bấm thật phải trả 0 (đã xử lý); got %d", r)
	}
	if got := a.winDragPosts.Load(); got != 1 {
		t.Fatalf("lượt bấm thanh tiêu đề phải NẠP LẠI message đúng 1 lần (đo được %d) — nghi vỏ không nhận ra mã hit-test ở wParam", got)
	}
	if count(winapi.WM_NCLBUTTONDOWN) != 0 {
		t.Fatal("lượt bấm THẬT không được rơi xuống DefWindowProc (đó là đường shell5 làm pump đứng 4760 ms)")
	}
	if !a.captionDragRePosted.Load() {
		t.Fatal("sau khi nạp lại, cờ captionDragRePosted phải BẬT (nếu không, lượt nạp lại sẽ bị nạp lại lần nữa ⇒ vòng vô tận)")
	}

	// (b) LƯỢT NẠP LẠI (đúng thứ Windows chuyển tới qua hàng đợi): đi XUỐNG DefWindowProc ⇒ Windows tự kéo.
	if r := a.wndProc(hwndFake, winapi.WM_NCLBUTTONDOWN, winapi.HTCAPTION, nil); r != 0 {
		t.Fatalf("lượt nạp lại phải trả theo DefWindowProc; got %d", r)
	}
	if count(winapi.WM_NCLBUTTONDOWN) != 1 {
		t.Fatalf("lượt NẠP LẠI phải chuyển xuống DefWindowProc ĐÚNG 1 lần; đo được %d", count(winapi.WM_NCLBUTTONDOWN))
	}
	if got := a.winDragHanded.Load(); got != 1 {
		t.Fatalf("bộ đếm winDragHanded = %d (mong 1)", got)
	}
	if a.captionDragRePosted.Load() {
		t.Fatal("cờ captionDragRePosted phải được XOÁ sau lượt nạp lại")
	}
	// Lượt bấm KẾ TIẾP vẫn phải đi qua đường nạp lại (không lọt thẳng xuống DefWindowProc vì cờ cũ còn sót).
	a.wndProc(hwndFake, winapi.WM_NCLBUTTONDOWN, winapi.HTCAPTION, coord)
	if a.winDragPosts.Load() != 2 {
		t.Fatalf("lượt bấm thứ hai không đi qua đường nạp lại (winDragPosts=%d)", a.winDragPosts.Load())
	}
	a.wndProc(hwndFake, winapi.WM_CAPTURECHANGED, 0, nil)
	if a.captionDragRePosted.Load() {
		t.Fatal("WM_CAPTURECHANGED phải xoá cờ (nếu không, lượt bấm sau lọt thẳng xuống DefWindowProc mà không nhả capture)")
	}

	// (c) SC_MOVE/SC_SIZE **KHÔNG** còn bị từ chối — chính DefWindowProc gửi SC_MOVE trong lượt kéo.
	before := count(winapi.WM_SYSCOMMAND)
	a.wndProc(hwndFake, winapi.WM_SYSCOMMAND, uintptr(winapi.SC_MOVE), nil)
	a.wndProc(hwndFake, winapi.WM_SYSCOMMAND, uintptr(winapi.SC_SIZE), nil)
	if count(winapi.WM_SYSCOMMAND) != before+2 {
		t.Fatal("SC_MOVE/SC_SIZE vẫn bị chặn ⇒ cửa sổ sẽ DỜI 0 px (đúng lỗi của shell7)")
	}
	if n := a.enterSizeMoveSeen.Load(); n != 0 {
		t.Fatalf("bộ đếm WM_ENTERSIZEMOVE phải = 0 khi chỉ gửi message tổng hợp (đo được %d)", n)
	}

	// (d) WM_SETCURSOR vùng khách của cửa sổ chính vẫn tự trả lời (con trỏ đã nạp sẵn) — không hồi quy.
	if r := a.wndProc(hwndFake, winapi.WM_SETCURSOR, 0, client); r != 1 {
		t.Fatalf("WM_SETCURSOR/HTCLIENT phải trả 1; got %d", r)
	}
	if count(winapi.WM_SETCURSOR) != 0 {
		t.Fatal("WM_SETCURSOR/HTCLIENT vẫn rơi xuống DefWindowProc")
	}

	// (e) MÀN CÀI ĐẶT dùng CÙNG đường kéo (bằng chứng 23:25:13 cho thấy cả hai cửa sổ cùng dính lượt kéo modal).
	postsBefore := a.winDragPosts.Load()
	if r := s.wndProc(hwndFake, winapi.WM_NCLBUTTONDOWN, winapi.HTCAPTION, coord); r != 0 {
		t.Fatalf("màn cài đặt: lượt bấm phải trả 0; got %d", r)
	}
	if a.winDragPosts.Load() != postsBefore+1 {
		t.Fatal("màn cài đặt KHÔNG đi qua đường kéo chuẩn (winDragPosts không tăng)")
	}
	if r := s.wndProc(hwndFake, winapi.WM_NCLBUTTONDOWN, winapi.HTCAPTION, nil); r != 0 {
		t.Fatalf("màn cài đặt: lượt nạp lại phải trả theo DefWindowProc; got %d", r)
	}
	if r := s.wndProc(hwndFake, winapi.WM_SYSCOMMAND, uintptr(winapi.SC_MOVE), nil); r != 0 {
		t.Fatalf("màn cài đặt vẫn từ chối SC_MOVE; got %d", r)
	}

	cs := a.Counters()
	t.Logf("bộ đếm: DefWindowProc=%d (phi-khách %d) · nạp lại=%d · Windows nhận=%d · WM_SETCURSOR tự xử lý=%d",
		cs.DefProcCalls, cs.DefProcNonClient, cs.WinDragPosts, cs.WinDragHanded, cs.SetCursorHandled)
	if cs.WinDragPosts < 3 || cs.WinDragHanded < 2 {
		t.Fatalf("bộ đếm không ghi nhận đường kéo chuẩn (nạp lại=%d, Windows nhận=%d)", cs.WinDragPosts, cs.WinDragHanded)
	}
}

// 2. SOAK bão bấm/nạp lại + chuột + SC_MOVE: mỗi thao tác phía pump < 100 ms, không tạo GDI object.
func TestShell8bDragStormUnder100ms(t *testing.T) {
	a, s, dir := newSoak4Settings(t)
	defer os.RemoveAll(dir)

	const hwndFake = 0x1234
	const limit = 100 * time.Millisecond
	coord, keep := fakeCoordLParam(600, 60)
	defer runtime.KeepAlive(keep)
	blank, keep3 := fakeCoordLParam(10, 10)
	defer runtime.KeepAlive(keep3)

	var worst time.Duration
	worstName := ""
	record := func(name string, d time.Duration) {
		if d > worst {
			worst, worstName = d, name
		}
	}

	// 1000 lượt "bấm thanh tiêu đề rồi Windows kéo" (xuống + nạp lại + lên + di chuột).
	for i := 0; i < 1000; i++ {
		t0 := time.Now()
		a.wndProc(hwndFake, winapi.WM_NCLBUTTONDOWN, winapi.HTCAPTION, coord)
		a.wndProc(hwndFake, winapi.WM_NCLBUTTONDOWN, winapi.HTCAPTION, nil)
		a.wndProc(hwndFake, winapi.WM_MOUSEMOVE, 0, blank)
		a.wndProc(hwndFake, winapi.WM_LBUTTONUP, 0, nil)
		record("WM_NCLBUTTONDOWN/HTCAPTION (bấm + nạp lại)", time.Since(t0))
	}
	// 1000 WM_SETCURSOR + click khoảng trống + SC_MOVE trên CẢ HAI cửa sổ.
	for i := 0; i < 1000; i++ {
		t0 := time.Now()
		a.wndProc(hwndFake, winapi.WM_SETCURSOR, 0, blank)
		s.wndProc(hwndFake, winapi.WM_SETCURSOR, 0, blank)
		a.wndProc(hwndFake, winapi.WM_SYSCOMMAND, uintptr(winapi.SC_MOVE), nil)
		a.wndProc(hwndFake, winapi.WM_LBUTTONDOWN, 0, blank)
		s.wndProc(hwndFake, winapi.WM_LBUTTONDOWN, 0, blank)
		record("WM_SETCURSOR + SC_MOVE + click khoảng trống (hai cửa sổ)", time.Since(t0))
	}
	if worst >= limit {
		t.Fatalf("thao tác pump chậm nhất %v (%s) ≥ %v", worst.Round(time.Microsecond), worstName, limit)
	}
	if n := a.brushMissCount(); n != 0 {
		t.Fatalf("bão message tạo bù %d cọ GDI", n)
	}
	if n := a.penMissCount(); n != 0 {
		t.Fatalf("bão message tạo bù %d bút GDI", n)
	}
	cs := a.Counters()
	t.Logf("soak: chậm nhất %v (%s) · nạp lại=%d · Windows nhận=%d · SC_MOVE đi qua DefWindowProc=%d",
		worst.Round(time.Microsecond), worstName, cs.WinDragPosts, cs.WinDragHanded, cs.DefProcCalls)
}

// mouseClickFlags: chuột THẬT qua mouse_event (bơm ở tầng driver ⇒ Windows sinh message chuột như chuột
// người dùng thật, khác hẳn SendMessage tổng hợp). Chỉ dùng trong test.
func mouseEvent(flags uintptr, dx, dy int) {
	winapi.MouseEvent.Call(flags, uintptr(dx), uintptr(dy), 0, 0)
}

// 3. CỬA SỔ THẬT + CHUỘT THẬT: khẳng định cửa sổ DỜI > 0 px, và pump VẪN TRẢ LỜI probe trong lúc kéo.
//
// Vì sao phải là chuột thật: message tổng hợp (SendMessage) không làm Windows vào vòng lặp dời cửa sổ —
// chỉ có chuỗi message do CHÍNH Windows sinh ra từ phần cứng mới chạy được đường chuẩn. Đây cũng là phép
// đo phân biệt "đã sửa" với "test tự khẳng định giả định của mình" (bài học từ shell7).
func TestRealWindowCaptionDragMovesWindow(t *testing.T) {
	if os.Getenv("ARGX_SHELL_SKIP_REALWIN") == "1" {
		t.Skip("bỏ qua theo ARGX_SHELL_SKIP_REALWIN=1")
	}
	a := NewApp(testRoot())
	a.logPath = t.TempDir() + string(os.PathSeparator) + "shell.log"

	hwndCh := make(chan uintptr, 1)
	done := make(chan struct{})
	go func() {
		runtime.LockOSThread() // cửa sổ + vòng message PHẢI ở cùng một luồng HĐH
		defer close(done)
		Init()
		if err := a.CreateWindow(); err != nil {
			hwndCh <- 0
			return
		}
		hwndCh <- a.hwnd
		a.Run()
	}()

	var hwnd uintptr
	select {
	case hwnd = <-hwndCh:
	case <-time.After(15 * time.Second):
		t.Fatal("không tạo được cửa sổ thật sau 15 s")
	}
	if hwnd == 0 {
		t.Fatalf("tạo cửa sổ thật thất bại (bỏ qua được bằng ARGX_SHELL_SKIP_REALWIN=1) — xem %s", a.logPath)
	}
	defer func() {
		winapi.PostMessageW.Call(hwnd, winapi.WM_CLOSE, 0, 0)
		select {
		case <-done:
		case <-time.After(5 * time.Second):
			t.Log("cửa sổ thật không đóng trong 5 s (bỏ qua khi dọn dẹp)")
		}
	}()

	// Đưa cửa sổ lên TRÊN CÙNG và đặt ở vị trí biết trước: điểm bấm phải thuộc cửa sổ này, nếu không chuột
	// thật sẽ kéo cửa sổ KHÁC (nguy hiểm — không bao giờ được làm trong test).
	const hwndTopmost = ^uintptr(0) // HWND_TOPMOST = (HWND)-1
	winapi.SetWindowPos.Call(hwnd, hwndTopmost, 400, 200, uintptr(mainW), uintptr(mainH), winapi.SWP_SHOWWINDOW)
	time.Sleep(400 * time.Millisecond)

	var before winapi.RECT
	if a.callProc(winapi.GetWindowRect, callGetWindowRect, hwnd, winapi.Ptr(unsafe.Pointer(&before))) == 0 {
		t.Fatal("GetWindowRect trước lượt kéo thất bại")
	}
	pt := winapi.POINT{X: before.Left + int32(mainW/2), Y: before.Top + 8} // giữa thanh tiêu đề
	if r := a.callProc(winapi.SetCursorPos, callSetCursorPos, uintptr(pt.X), uintptr(pt.Y)); r == 0 {
		t.Fatalf("SetCursorPos thất bại (không có desktop tương tác?) — xem %s", a.logPath)
	}
	var restore winapi.POINT
	a.callProc(winapi.GetCursorPos, callGetCursorPos, winapi.Ptr(unsafe.Pointer(&restore)))
	defer func() { a.callProc(winapi.SetCursorPos, callSetCursorPos, uintptr(restore.X), uintptr(restore.Y)) }()

	// Chốt: cửa sổ phải là cửa sổ ĐANG ở dưới con trỏ, nếu không thì DỪNG (không kéo cửa sổ của người dùng).
	under := windowFromPoint(pt)
	if under != hwnd && !isChildOf(under, hwnd) {
		t.Fatalf("điểm bấm (%d,%d) không thuộc cửa sổ test (hwnd=%d, thấy %d) — dừng để KHÔNG kéo nhầm cửa sổ khác", pt.X, pt.Y, hwnd, under)
	}
	time.Sleep(200 * time.Millisecond)

	// LƯỢT KÉO THẬT: xuống chuột → 5 nhịp di → nhả chuột (tổng dời kỳ vọng 5×(12,9) = (60,45) mickeys).
	mouseEvent(winapi.MOUSEEVENTF_LEFTDOWN, 0, 0)
	time.Sleep(80 * time.Millisecond)
	guardBefore := a.guardLastResp.Load()
	for i := 0; i < 5; i++ {
		mouseEvent(winapi.MOUSEEVENTF_MOVE, 12, 9)
		time.Sleep(40 * time.Millisecond)
	}
	// Trong lúc Windows đang ở vòng lặp dời cửa sổ: pump PHẢI vẫn trả lời probe (vòng lặp ấy dispatch message).
	winapi.PostMessageW.Call(hwnd, wmAppGuard, 0, 0)
	time.Sleep(120 * time.Millisecond)
	guardDuring := a.guardLastResp.Load()
	mouseEvent(winapi.MOUSEEVENTF_LEFTUP, 0, 0)
	time.Sleep(400 * time.Millisecond)

	var after winapi.RECT
	if a.callProc(winapi.GetWindowRect, callGetWindowRect, hwnd, winapi.Ptr(unsafe.Pointer(&after))) == 0 {
		t.Fatal("GetWindowRect sau lượt kéo thất bại")
	}
	dx := int(after.Left - before.Left)
	dy := int(after.Top - before.Top)
	moved := absInt(dx) + absInt(dy)

	cs := a.Counters()
	t.Logf("KÉO CHUỘT THẬT: trước=(%d,%d) sau=(%d,%d) ⇒ dời %d px (dx=%d, dy=%d) · vỏ nạp lại=%d · Windows nhận=%d · WM_ENTERSIZEMOVE=%d · probe trong lúc kéo: %v→%v",
		before.Left, before.Top, after.Left, after.Top, moved, dx, dy,
		cs.WinDragPosts, cs.WinDragHanded, cs.EnterSizeMoveSeen, guardBefore != 0, guardDuring != guardBefore)
	if moved == 0 {
		t.Fatalf("cửa sổ DỜI 0 px (đúng lỗi shell7) — xem %s", a.logPath)
	}
	if dx <= 0 || dy <= 0 {
		t.Fatalf("cửa sổ không dời theo hướng con trỏ (dx=%d, dy=%d) — nghi nhảy vị trí thay vì kéo", dx, dy)
	}
	if cs.WinDragPosts == 0 {
		t.Fatalf("vỏ không nhận ra lượt bấm thanh tiêu đề (winDragPosts=0) — mã hit-test phải ở wParam; xem %s", a.logPath)
	}
	if cs.EnterSizeMoveSeen == 0 {
		t.Fatal("không có WM_ENTERSIZEMOVE ⇒ Windows KHÔNG vào vòng lặp dời cửa sổ (kéo này không phải đường chuẩn)")
	}
	if guardDuring == guardBefore {
		t.Fatal("pump KHÔNG trả lời probe trong lúc kéo ⇒ vòng lặp của Windows không dispatch message (cửa sổ sẽ Not Responding)")
	}
}

// 4. Vùng LOG: dòng màu THEO PHÂN LOẠI trong theme.go được rich edit LƯU THẬT (đọc lại bằng
// EM_GETCHARFORMAT — không tin vào lời khai trong code).
func TestRealWindowLogLinesAreColored(t *testing.T) {
	if os.Getenv("ARGX_SHELL_SKIP_REALWIN") == "1" {
		t.Skip("bỏ qua theo ARGX_SHELL_SKIP_REALWIN=1")
	}
	a := NewApp(testRoot())
	a.logPath = t.TempDir() + string(os.PathSeparator) + "shell.log"

	hwndCh := make(chan uintptr, 1)
	done := make(chan struct{})
	go func() {
		runtime.LockOSThread()
		defer close(done)
		Init()
		if err := a.CreateWindow(); err != nil {
			hwndCh <- 0
			return
		}
		hwndCh <- a.hwnd
		a.Run()
	}()
	var hwnd uintptr
	select {
	case hwnd = <-hwndCh:
	case <-time.After(15 * time.Second):
		t.Fatal("không tạo được cửa sổ thật sau 15 s")
	}
	if hwnd == 0 {
		t.Fatal("tạo cửa sổ thật thất bại")
	}
	defer func() {
		winapi.PostMessageW.Call(hwnd, winapi.WM_CLOSE, 0, 0)
		<-done
	}()

	if a.edLog == 0 {
		t.Fatal("vùng LOG chưa được tạo")
	}
	if !a.logColored {
		t.Fatalf("vùng LOG không phải rich edit (logColored=false) ⇒ KHÔNG có dòng màu như ảnh Figma; xem %s", a.logPath)
	}
	// Ghi 2 dòng KHÁC LOẠI rồi đọc lại màu của dòng cuối.
	a.insertLogLine(a.edLog, "20:50:31 ENTRY c1 · $3.00 · 124.7 bps")
	a.insertLogLine(a.edLog, "✓ FILLED · PnL +0.4%")
	if got, ok := a.logCharColorFromEnd(a.edLog, 3); !ok || got != colLogGreen {
		t.Fatalf("dòng thành công phải được tô colLogGreen 0x%06X; đọc lại được 0x%06X (ok=%v)", colLogGreen, got, ok)
	}
	a.insertLogLine(a.edLog, "⚠ threshold 121.3 < 124.7")
	if got, ok := a.logCharColorFromEnd(a.edLog, 3); !ok || got != colLogAmber {
		t.Fatalf("dòng cảnh báo phải được tô colLogAmber 0x%06X; đọc lại được 0x%06X (ok=%v)", colLogAmber, got, ok)
	}
	txt := a.logTextPlain(a.edLog)
	if !strings.Contains(txt, "ENTRY c1") || !strings.Contains(txt, "FILLED") {
		t.Fatalf("vùng log không giữ đủ văn bản đã ghi:\n%s", txt)
	}
	t.Logf("vùng LOG: %d ký tự · dòng thành công=colLogGreen · dòng cảnh báo=colLogAmber · font mono=%s", a.logTextLen(a.edLog), a.monoF)
}

// 5. BỐ CỤC: thẻ/kích thước control khớp ảnh Figma (thẻ bo 10 px, nút bo 8, cửa sổ 520×800, log đủ cao).
func TestLayoutCardsAndRadiiMatchApprovedDesign(t *testing.T) {
	if radiusCard != 10 || radiusBtn != 8 {
		t.Fatalf("bán kính bo góc phải là thẻ 10 px / nút 8 px (đo được %d/%d)", radiusCard, radiusBtn)
	}
	if mainW != 520 || mainH != 800 {
		t.Fatalf("kích thước cửa sổ phải là 520×800 theo ảnh đã duyệt (đo được %d×%d)", mainW, mainH)
	}
	// createControls chỉ chạy được với hwnd thật (user32 tạo control) ⇒ kiểm bố cục trên cửa sổ THẬT.
	if os.Getenv("ARGX_SHELL_SKIP_REALWIN") == "1" {
		t.Skip("bỏ qua theo ARGX_SHELL_SKIP_REALWIN=1")
	}
	real := NewApp(testRoot())
	real.logPath = t.TempDir() + string(os.PathSeparator) + "shell.log"
	hwndCh := make(chan uintptr, 1)
	done := make(chan struct{})
	go func() {
		runtime.LockOSThread()
		defer close(done)
		Init()
		if err := real.CreateWindow(); err != nil {
			hwndCh <- 0
			return
		}
		hwndCh <- real.hwnd
		real.Run()
	}()
	var hwnd uintptr
	select {
	case hwnd = <-hwndCh:
	case <-time.After(15 * time.Second):
		t.Fatal("không tạo được cửa sổ thật sau 15 s")
	}
	if hwnd == 0 {
		t.Fatal("tạo cửa sổ thật thất bại")
	}
	defer func() {
		winapi.PostMessageW.Call(hwnd, winapi.WM_CLOSE, 0, 0)
		<-done
	}()

	// VÙNG KHÁCH THẬT: bề rộng phải ĐÚNG thiết kế (520). CHIỀU CAO thì KHÔNG đòi bằng 800: ĐO ĐƯỢC rằng máy
	// này cấp ít hơn yêu cầu (xin cửa sổ 536×839, nhận 536×788 ⇒ vùng khách 520×749). Điều kiện ĐÚNG không
	// phải "khách = 800" mà là "bố cục CO VỪA trong vùng khách thật" (kiểm bằng chính a.cards + chiều cao
	// thẻ LOG) — nếu không kiểm vế sau thì bố cục có thể tràn ra ngoài mà test vẫn xanh.
	//
	// P9-shell10 (VIỆC L1 — cửa sổ QUÁ CỠ): chiều cao nay bị CAP theo VÙNG LÀM VIỆC (màn chủ dự án:
	// 1366×738) nên đòi "khách ≥ 680" là đòi đúng thứ vừa bị bỏ. Bất biến thay thế, mạnh hơn:
	//   (a) CỬA SỔ nằm GỌN trong vùng làm việc (chính là lỗi chủ dự án báo), và
	//   (b) vùng khách không thấp hơn mức mà bố cục THU GỌN cần (WM_GETMINMAXINFO dùng chính số này).
	if real.clientW != mainW {
		t.Fatalf("vùng khách rộng %d px ≠ thiết kế %d px", real.clientW, mainW)
	}
	work := winapi.WorkAreaRect()
	var wrect winapi.RECT
	winapi.GetWindowRect.Call(hwnd, winapi.Ptr(unsafe.Pointer(&wrect)))
	if wrect.Bottom > work.Bottom || wrect.Right > work.Right || wrect.Top < work.Top || wrect.Left < work.Left {
		t.Fatalf("cửa sổ (%d,%d)-(%d,%d) KHÔNG nằm trong vùng làm việc (%d,%d)-(%d,%d) — đúng lỗi 'cửa sổ quá cỡ'",
			wrect.Left, wrect.Top, wrect.Right, wrect.Bottom, work.Left, work.Top, work.Right, work.Bottom)
	}
	minClientH := computeMainGeomWith(mainMetricsCompact, mainMinW, 0).needH
	if minClientH < mainMinH {
		minClientH = mainMinH
	}
	if real.clientH < minClientH {
		t.Fatalf("vùng khách chỉ cao %d px (< %d = mức bố cục thu gọn cần) — co nhỏ hơn WM_GETMINMAXINFO cho phép", real.clientH, minClientH)
	}
	t.Logf("vùng khách %dx%d · cửa sổ (%d,%d)-(%d,%d) · vùng làm việc %dx%d · mức cao tối thiểu của bố cục %d px",
		real.clientW, real.clientH, wrect.Left, wrect.Top, wrect.Right, wrect.Bottom,
		work.Right-work.Left, work.Bottom-work.Top, minClientH)
	if len(real.cards) != 5 {
		t.Fatalf("phải có ĐÚNG 5 thẻ (4 thẻ trắng + 1 thẻ LOG); đếm được %d", len(real.cards))
	}
	dark := 0
	for i, c := range real.cards {
		if c.Rect.Right <= c.Rect.Left || c.Rect.Bottom <= c.Rect.Top {
			t.Fatalf("thẻ %d rỗng: %+v", i, c.Rect)
		}
		// Tràn ra ngoài VÙNG KHÁCH THẬT = bố cục bị cắt (lỗi đã gặp: đáy thẻ LOG nằm dưới vùng khách).
		if c.Rect.Left < 0 || int(c.Rect.Right) > real.clientW || int(c.Rect.Bottom) > real.clientH {
			t.Fatalf("thẻ %d tràn ra ngoài vùng khách %d×%d: %+v", i, real.clientW, real.clientH, c.Rect)
		}
		if c.Dark {
			dark++
		}
	}
	// Thẻ LOG phải đủ cao để đọc (>= 80 px phần vùng log như luật trong createControls).
	last := real.cards[len(real.cards)-1]
	if h := int(last.Rect.Bottom - last.Rect.Top); h < 80 {
		t.Fatalf("thẻ LOG chỉ cao %d px — vùng log không đọc được", h)
	}
	if dark != 1 {
		t.Fatalf("phải có ĐÚNG 1 thẻ TỐI (thẻ LOG); đếm được %d", dark)
	}
	if real.edLog == 0 || real.led == 0 {
		t.Fatal("thiếu control bắt buộc (vùng LOG / đèn trạng thái)")
	}
	// Vẽ thẻ 500 lượt trên DC giả: không được tạo thêm GDI object nào (luật "cọ/bút tạo MỘT LẦN").
	for i := 0; i < 500; i++ {
		real.paintCards(1)
	}
	if n := real.penMissCount(); n != 0 {
		t.Fatalf("vẽ thẻ tạo bù %d bút GDI", n)
	}
	if n := real.brushMissCount(); n != 0 {
		t.Fatalf("vẽ thẻ tạo bù %d cọ GDI", n)
	}
	// Đèn là CHẤM TRÒN: kiểu owner-draw phải là btnLed (STATIC không bo tròn được).
	if k := real.btnKinds[real.led]; k != btnLed {
		t.Fatalf("đèn trạng thái phải có kiểu btnLed (chấm tròn); đo được %d", k)
	}
	t.Logf("bố cục: %d thẻ · log cao %d px · lớp log màu=%v · nút chính=%v", len(real.cards),
		real.cards[len(real.cards)-1].Rect.Bottom-real.cards[len(real.cards)-1].Rect.Top, real.logColored, real.btnKinds[real.findControl(idBtnStart)] == btnPrimary)
}

func absInt(v int) int {
	if v < 0 {
		return -v
	}
	return v
}

// windowFromPoint trả HWND THẬT dưới một điểm màn hình (POINT 8 byte truyền theo giá trị — đúng ABI Win64).
func windowFromPoint(pt winapi.POINT) uintptr {
	proc := winapi.User32.NewProc("WindowFromPoint")
	v := uintptr(uint64(uint32(pt.X)) | uint64(uint32(pt.Y))<<32)
	h, _, _ := proc.Call(v)
	return h
}

// isChildOf kiểm `child` có phải con cháu của `parent` (dùng để chấp nhận bấm vào control con của cửa sổ test).
func isChildOf(child, parent uintptr) bool {
	if child == 0 || parent == 0 {
		return false
	}
	proc := winapi.User32.NewProc("GetAncestor")
	const gaRoot = 2
	h, _, _ := proc.Call(child, gaRoot)
	p, _, _ := proc.Call(parent, gaRoot)
	return h != 0 && h == p
}
