package ui

// shell10_test.go — P9-shell10 (VIỆC L1→L5): cửa sổ VỪA màn hình, KÉO DÃN được, THU NHỎ/PHÓNG TO được,
// màn Cài đặt theo đúng bộ token theme và CUỘN được tới mọi control.
//
// NGUYÊN TẮC KIỂM (theo đúng bài học của các lượt trước): mỗi tiêu chí phải có SỐ ĐO, không phải lời khai
// trong mã nguồn. Vì vậy:
//   1. TĨNH: hai hàm style (một nguồn cho CreateWindowExW + AdjustWindowRectEx) có đúng bit cần thiết.
//   2. THUẦN: capSizeToWorkArea/clampPosToWorkArea với vùng làm việc GIẢ (màn nhỏ, màn lớn) — kiểm được
//      cả trường hợp máy này không có (không phải mock Win32, chỉ là hàm nhận tham số).
//   3. THUẦN: hình học đổi theo kích thước ⇒ bố cục co giãn thật (không phải "vẽ lại y như cũ").
//   4. CỬA SỔ THẬT: style đọc lại bằng GetWindowLongPtrW, kéo dãn bằng SetWindowPos rồi đo control con,
//      màn Cài đặt mở qua ĐÚNG đường người dùng (WM_COMMAND) và CUỘN tới cuối để chứng minh control cuối
//      (nút Đóng + dòng thông báo — trước đây nằm NGOÀI cửa sổ) nay lọt vào vùng khách.

import (
	"os"
	"runtime"
	"strings"
	"testing"
	"time"
	"unsafe"

	"athshell/internal/settings"
	"athshell/internal/winapi"
)

// gwlStyle là chỉ số GWL_STYLE của GetWindowLongPtrW (-16). Truyền dạng 32 bit như API mong đợi.
const gwlStyle = uintptr(0xFFFFFFF0)

// controlRectInClient trả hình chữ nhật của control con `child` trong HỆ TOẠ ĐỘ VÙNG KHÁCH của `parent`.
//
// (P9-shell13) Gốc vùng khách lấy CHÍNH XÁC bằng ClientToScreen(parent, {0,0}) thay vì phép suy đoán
// trước đây. BẪY ĐÃ GẶP (đo được, không phải suy đoán): bản cũ suy "dịch ngang = (rộng cửa sổ − rộng
// khách)/2, dịch dọc = phần còn lại" — SAI khi cửa sổ có WS_VSCROLL: thanh cuộn dọc là NON-CLIENT,
// (rộng cửa sổ − rộng khách) = viền trái + viền phải + thanh cuộn ⇒ chia 2 làm hệ số viền phình ra và
// toạ độ Y của MỌI control lệch ~+8 px (đúng bằng nửa bề rộng thanh cuộn). ClientToScreen đúng trong
// mọi trường hợp (viền không đối xứng, thanh cuộn, DPI) vì Windows tự trả gốc vùng khách thật.
func controlRectInClient(t *testing.T, a *App, parent, child uintptr) winapi.RECT {
	t.Helper()
	var pc, cr winapi.RECT
	winapi.GetClientRect.Call(parent, winapi.Ptr(unsafe.Pointer(&pc)))
	var origin winapi.POINT // (0,0) vùng khách → toạ độ màn hình
	if r, _, _ := winapi.ClientToScreen.Call(parent, winapi.Ptr(unsafe.Pointer(&origin))); r == 0 {
		t.Fatalf("ClientToScreen(parent=%d) thất bại — không quy được gốc vùng khách", parent)
	}
	if a.callProc(winapi.GetWindowRect, callGetWindowRect, child, winapi.Ptr(unsafe.Pointer(&cr))) == 0 {
		t.Fatalf("GetWindowRect(child=%d) thất bại", child)
	}
	return winapi.RECT{Left: cr.Left - origin.X, Top: cr.Top - origin.Y, Right: cr.Right - origin.X, Bottom: cr.Bottom - origin.Y}
}

// 1. (L5a) Style của HAI cửa sổ: WS_THICKFRAME (kéo dãn) + WS_MAXIMIZEBOX (phóng to) + WS_MINIMIZEBOX.
func TestShell10StylesCarryThickFrameAndMaximizeBox(t *testing.T) {
	cases := []struct {
		name  string
		bits  uintptr
		extra uintptr
	}{
		{"cửa sổ chính", mainStyleBits(), 0},
		{"màn cài đặt", settingsStyleBits(), winapi.WS_VSCROLL},
	}
	for _, c := range cases {
		if c.bits&winapi.WS_THICKFRAME == 0 {
			t.Errorf("%s: thiếu WS_THICKFRAME ⇒ KHÔNG kéo dãn được bằng viền (VIỆC L2)", c.name)
		}
		if c.bits&winapi.WS_MAXIMIZEBOX == 0 {
			t.Errorf("%s: thiếu WS_MAXIMIZEBOX ⇒ KHÔNG phóng to được (VIỆC L3)", c.name)
		}
		if c.bits&winapi.WS_MINIMIZEBOX == 0 {
			t.Errorf("%s: thiếu WS_MINIMIZEBOX ⇒ không thu nhỏ được (VIỆC L3)", c.name)
		}
		if c.bits&winapi.WS_CAPTION == 0 || c.bits&winapi.WS_SYSMENU == 0 {
			t.Errorf("%s: thiếu WS_CAPTION/WS_SYSMENU (tiêu đề + nút đóng)", c.name)
		}
		if c.extra != 0 && c.bits&c.extra == 0 {
			t.Errorf("%s: thiếu WS_VSCROLL ⇒ form dài hơn màn hình không cuộn được (VIỆC L4)", c.name)
		}
	}
	// TĨNH: hai cửa sổ phải đi qua CHÍNH hai hàm style đó (không tự ghép bit tại chỗ ⇒ sửa một nơi là đủ,
	// và AdjustWindowRectEx ở WM_GETMINMAXINFO dùng đúng cùng style).
	if !strings.Contains(readAll(t, "ui.go"), "mainStyleBits()") {
		t.Error("ui.go: cửa sổ chính không tạo bằng mainStyleBits() ⇒ style có thể lệch với lúc tính kích thước")
	}
	if !strings.Contains(readAll(t, "settings.go"), "settingsStyleBits()") {
		t.Error("settings.go: màn cài đặt không tạo bằng settingsStyleBits()")
	}
}

// 2. (L5c) Kích thước khởi tạo ≤ VÙNG LÀM VIỆC — kiểm bằng hàm thuần với vùng làm việc GIẢ + vùng THẬT.
func TestShell10InitSizeCappedToWorkArea(t *testing.T) {
	style := mainStyleBits()
	cw, ch := windowSizeForClient(mainW, mainH, style)
	if cw < mainW || ch < mainH {
		t.Fatalf("kích thước cửa sổ phải ≥ vùng khách thiết kế (kể cả viền/tiêu đề): xin khách %dx%d ⇒ cửa sổ %dx%d", mainW, mainH, cw, ch)
	}

	// (a) Màn hình LỚN: KHÔNG được cap vô cớ (giữ đúng thiết kế).
	if gw, gh := capSizeToWorkArea(cw, ch, 3840, 2160, mainWorkMarginX, mainWorkMarginY); gw != cw || gh != ch {
		t.Errorf("màn hình lớn (3840×2160): cửa sổ bị cap oan còn %dx%d (đáng lẽ %dx%d)", gw, gh, cw, ch)
	}
	// (b) Màn hình NHỎ (giả): phải vừa, và TUYỆT ĐỐI không vượt vùng làm việc.
	gw, gh := capSizeToWorkArea(cw, ch, 1024, 600, mainWorkMarginX, mainWorkMarginY)
	if gw > 1024 || gh > 600 {
		t.Errorf("màn hình 1024×600: cửa sổ %dx%d vẫn LỚN HƠN vùng làm việc", gw, gh)
	}
	if gw > 1024-mainWorkMarginX || gh > 600-mainWorkMarginY {
		t.Errorf("màn hình 1024×600: cửa sổ %dx%d không giữ lề %d/%d", gw, gh, mainWorkMarginX, mainWorkMarginY)
	}
	// (c) Vùng làm việc THẬT của máy này (VIỆC L1: chủ dự án thấy cửa sổ 536×839 trên màn 1366×768).
	workW, workH := winapi.WorkArea()
	gw, gh = capSizeToWorkArea(cw, ch, workW, workH, mainWorkMarginX, mainWorkMarginY)
	if gh > workH || gw > workW {
		t.Fatalf("vùng làm việc THẬT %dx%d: cửa sổ %dx%d vẫn vượt", workW, workH, gw, gh)
	}
	if gh > ch {
		t.Fatalf("cap không được PHÓNG TO kích thước (xin %d, cap ra %d)", ch, gh)
	}
	// (d) Vị trí cũng phải nằm trong vùng làm việc (màn cài đặt bản cũ đặt mép phải 1386 > 1366).
	work := winapi.RECT{Right: 1366, Bottom: 738}
	x, y := clampPosToWorkArea(2000, 900, 800, 600, work)
	if x < 0 || y < 0 || x+800 > 1366 || y+600 > 738 {
		t.Errorf("vị trí (%d,%d) với cửa sổ 800×600 vẫn ra ngoài vùng làm việc 1366×738", x, y)
	}
	// (e) Sàn kích thước (WM_GETMINMAXINFO) phải ≥ sàn của brief và đủ cho bố cục THU GỌN.
	minW, minH := mainMinTrack()
	if minW < mainMinW {
		t.Errorf("sàn bề rộng %d < %d", minW, mainMinW)
	}
	need := computeMainGeomWith(mainMetricsCompact, mainMinW, 0).needH
	if need < mainMinH {
		need = mainMinH
	}
	if minH < need {
		t.Errorf("sàn chiều cao cửa sổ %d không đủ cho vùng khách %d px của bố cục thu gọn", minH, need)
	}
	sminW, sminH := settingsMinTrack()
	if sminW <= setW {
		t.Errorf("sàn bề rộng màn cài đặt %d phải > vùng khách thiết kế %d (nếu không, form bị chồng cột)", sminW, setW)
	}
	if sminH > settingsMinClientH+200 {
		t.Errorf("sàn chiều cao màn cài đặt %d bất thường", sminH)
	}
	t.Logf("khách thiết kế %dx%d ⇒ cửa sổ %dx%d · cap theo vùng làm việc THẬT %dx%d ⇒ %dx%d · sàn chính %dx%d · sàn cài đặt %dx%d",
		mainW, mainH, cw, ch, workW, workH, gw, gh, minW, minH, sminW, sminH)
}

// 3. (L5b) Hình học đổi theo kích thước — kiểm THUẦN (resize ảo), không cần cửa sổ.
func TestShell10LayoutChangesOnVirtualResize(t *testing.T) {
	big := computeMainGeom(520, 800)
	small := computeMainGeom(520, 640)
	wide := computeMainGeom(700, 800)

	if !big.compact && big.logH <= small.logH {
		t.Errorf("vùng LOG không co theo chiều cao (800 px ⇒ %d, 640 px ⇒ %d)", big.logH, small.logH)
	}
	if big.cards[4].Rect.Bottom == small.cards[4].Rect.Bottom {
		t.Errorf("đáy thẻ LOG không đổi khi chiều cao đổi (cả hai = %d) — bố cục KHÔNG co giãn", big.cards[4].Rect.Bottom)
	}
	if !small.compact {
		t.Error("vùng khách 640 px phải dùng bộ số THU GỌN (bố cục thiết kế cần 732 px)")
	}
	if big.compact {
		t.Error("vùng khách 800 px không được thu gọn — phải đúng thiết kế")
	}
	// Kéo NGANG: nút hàng 2 rộng ra theo cửa sổ.
	bwBig := big.rects["c2.btn.start"].Right - big.rects["c2.btn.start"].Left
	bwWide := wide.rects["c2.btn.start"].Right - wide.rects["c2.btn.start"].Left
	if bwWide <= bwBig {
		t.Errorf("kéo rộng 520→700 px mà nút không rộng ra (%d → %d)", bwBig, bwWide)
	}
	// Bất biến: MỌI control nằm TRONG vùng khách (không control nào tràn ra ngoài ⇒ không bị cắt).
	for _, g := range []mainGeom{big, small, wide} {
		for key, rc := range g.rects {
			if rc.Left < 0 || rc.Top < 0 || int(rc.Right) > g.W || int(rc.Bottom) > g.H {
				t.Errorf("kích thước %dx%d: control %q tràn ra ngoài vùng khách: %+v", g.W, g.H, key, rc)
			}
		}
		if len(g.cards) != 5 {
			t.Errorf("kích thước %dx%d: phải có 5 thẻ, đếm được %d", g.W, g.H, len(g.cards))
		}
	}
	// Hình học màn cài đặt: bề rộng nội dung đổi theo bề rộng cửa sổ, chiều cao nội dung KHÔNG đổi (cuộn lo).
	g1 := computeSettingsGeom(settings.Fields, 812)
	g2 := computeSettingsGeom(settings.Fields, 900)
	if g1.ContentH != g2.ContentH {
		t.Errorf("chiều cao nội dung form phải độc lập với bề rộng (%d ≠ %d)", g1.ContentH, g2.ContentH)
	}
	if g2.rects["cl.edit"].Right <= g1.rects["cl.edit"].Right {
		t.Errorf("checklist không rộng ra khi cửa sổ rộng hơn (%d → %d)", g1.rects["cl.edit"].Right, g2.rects["cl.edit"].Right)
	}
	// (P9-shell13 · cập nhật theo quyết định hiện hành shell12) Form phải VỪA KHUNG: chiều cao nội dung
	// ≤ trần vùng khách ĐO ĐƯỢC (settingsRefClientH = 639). Kỳ vọng cũ của shell10 ("nội dung phải CAO hơn
	// setH ⇒ phải cuộn") đã lỗi thời: shell12 (design node 38:2) rút nội dung còn ~625 px bằng MỘT hàng 8 nút
	// + các hàng gộp đôi ⇒ form vừa khung ở kích thước chuẩn, KHÔNG cần cuộn. Cuộn chỉ phục vụ cửa sổ bị co
	// nhỏ hơn nội dung — kịch bản đó do test cửa sổ thật bên dưới dựng (co cửa sổ rồi mới WM_VSCROLL).
	if g1.ContentH > settingsRefClientH {
		t.Errorf("form Cài đặt phải VỪA khung theo quyết định shell12 (node 38:2): nội dung %d px > trần %d px", g1.ContentH, settingsRefClientH)
	}
	t.Logf("resize ảo: LOG 800px⇒%d px / 640px⇒%d px (thu gọn=%v) · nút hàng 2 rộng %d→%d px · nội dung Cài đặt cao %d px (trần %d — vừa khung theo shell12)",
		big.logH, small.logH, small.compact, bwBig, bwWide, g1.ContentH, settingsRefClientH)
}

// 4. (L5d) Màn Cài đặt dùng CÙNG bộ token: ctlColor trả ĐÚNG nền theo VAI TRÒ của control.
func TestShell10SettingsUsesSharedThemeTokens(t *testing.T) {
	a := NewApp(testRoot())
	a.logPath = t.TempDir() + string(os.PathSeparator) + "shell.log"
	a.createGDI()

	// Các vai trò THẬT SỰ dùng ở màn cài đặt (xem settings.create): tiêu đề/nhóm, nhãn mô tả, ô nhập,
	// checklist, dòng thông báo — mỗi vai trò phải cho ĐÚNG cọ nền token (không màu hệ thống, không hex lạ).
	cases := []struct {
		role   ctlRole
		wantBg uint32
		why    string
	}{
		{roleTitle, colBg, "tiêu đề/nhóm: chữ terracotta trên nền CỬA SỔ (kem)"},
		{roleMutedCtl, colBg, "nhãn + mô tả: nền CỬA SỔ, KHÔNG phải ô trắng (lỗi cũ: mọi control = colCard)"},
		// (P9-shell11 · V2) Ô NHẬP đổi từ colCard (trắng tinh + viền lõm 3D) sang cặp token FIELD của
		// thiết kế: nền colField #F0EEE5 + chữ colFieldInk #3D3929. Bất biến của test này KHÔNG đổi —
		// "vai trò của màn Cài đặt phải trả về cọ của MỘT token trong themeTokens" — chỉ đổi token đúng
		// theo thiết kế (nếu ai đó trả về màu không có trong bảng, test vẫn ĐỎ như trước).
		{roleInput, colField, "ô nhập/combo: nền FIELD của thiết kế (colField #F0EEE5), không còn trắng + viền 3D"},
		{roleLog, colLogBg, "checklist: vùng tối ấm colLogBg như vùng LOG cửa sổ chính"},
		{roleValue, colBg, "dòng thông báo: nền cửa sổ"},
	}
	for _, c := range cases {
		h := a.role(uintptr(0xF200)+uintptr(c.role), c.role)
		got := a.ctlColor(1, h)
		if got != a.brush(c.wantBg) {
			t.Errorf("ctlColor(vai trò %d) trả cọ 0x%X, mong cọ của token 0x%X — %s", c.role, got, c.wantBg, c.why)
		}
		if got == 0 {
			t.Errorf("ctlColor trả cọ RỖNG cho vai trò %d", c.role)
		}
	}
	// Mọi token dùng ở đây phải nằm trong bảng themeTokens (một nguồn màu duy nhất — theme.go).
	inTheme := func(cref uint32) bool {
		for _, tok := range themeTokens {
			if tok.Cref == cref {
				return true
			}
		}
		return false
	}
	for _, cref := range []uint32{colBg, colCard, colLogBg, colText, colLogText, colTerracotta} {
		if !inTheme(cref) {
			t.Errorf("token 0x%X không có trong themeTokens", cref)
		}
	}
	// TĨNH: settings.go phải đi qua ĐÚNG một đường màu của vỏ (ctlColor) — trước đây nó tự ghép cặp
	// màu tại chỗ (hai bảng màu song song ⇒ sửa theme là lệch nhau).
	st := readAll(t, "settings.go")
	if !strings.Contains(st, "s.app.ctlColor(wparam, uintptr(lparam))") {
		t.Error("settings.go: WM_CTLCOLOR* không đi qua ctlColor ⇒ màn cài đặt lại có bảng màu riêng")
	}
	if !strings.Contains(readAll(t, "paint.go"), "func (a *App) ctlColor(") {
		t.Error("paint.go: thiếu ctlColor — đường màu dùng chung của hai cửa sổ")
	}
}

// 5. (L5a/b/c + L4) CỬA SỔ THẬT: style đọc lại, kéo dãn thật, và màn cài đặt cuộn tới được control cuối.
func TestShell10RealWindowsResizeAndScroll(t *testing.T) {
	// (Ghi chú số đo: 4 tiêu chí dưới đây là CỬA SỔ THẬT — style đọc lại từ Windows, kéo dãn/thu nhỏ/
	// phóng to bằng SetWindowPos + WM_SYSCOMMAND, và cuộn form Cài đặt bằng WM_VSCROLL/SB_BOTTOM.)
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
		t.Fatalf("tạo cửa sổ thật thất bại — xem %s", a.logPath)
	}
	defer func() {
		winapi.PostMessageW.Call(hwnd, winapi.WM_CLOSE, 0, 0)
		select {
		case <-done:
		case <-time.After(5 * time.Second):
			t.Log("cửa sổ thật không đóng trong 5 s (bỏ qua khi dọn dẹp)")
		}
	}()

	// (a) STYLE THẬT của cửa sổ chính (không tin hằng số trong mã nguồn).
	st, _, _ := winapi.GetWindowLongPtrW.Call(hwnd, gwlStyle)
	for _, want := range []struct {
		bit  uintptr
		name string
	}{{winapi.WS_THICKFRAME, "WS_THICKFRAME"}, {winapi.WS_MAXIMIZEBOX, "WS_MAXIMIZEBOX"}, {winapi.WS_MINIMIZEBOX, "WS_MINIMIZEBOX"}} {
		if uintptr(st)&want.bit == 0 {
			t.Fatalf("cửa sổ chính THẬT thiếu %s (style=0x%X)", want.name, uintptr(st))
		}
	}

	// (c) Cửa sổ khởi tạo phải nằm trong vùng làm việc (VIỆC L1).
	work := winapi.WorkAreaRect()
	var wr winapi.RECT
	winapi.GetWindowRect.Call(hwnd, winapi.Ptr(unsafe.Pointer(&wr)))
	if wr.Bottom > work.Bottom || wr.Right > work.Right {
		t.Fatalf("cửa sổ chính (%d,%d)-(%d,%d) vượt vùng làm việc (%d,%d)-(%d,%d)",
			wr.Left, wr.Top, wr.Right, wr.Bottom, work.Left, work.Top, work.Right, work.Bottom)
	}

	// (b) KÉO DÃN THẬT: kéo rộng cửa sổ ⇒ nút phải rộng ra (WM_SIZE ⇒ layoutControls). Đo TRƯỚC/SAU.
	before := controlRectInClient(t, a, hwnd, a.btnStart)
	bw0 := int(before.Right - before.Left)
	winapi.SetWindowPos.Call(hwnd, 0, uintptr(wr.Left), uintptr(wr.Top),
		uintptr(uintptr(wr.Right-wr.Left)+160), uintptr(uintptr(wr.Bottom-wr.Top)+30),
		winapi.SWP_NOZORDER|winapi.SWP_NOACTIVATE)
	deadline := time.Now().Add(3 * time.Second)
	bw1 := bw0
	for time.Now().Before(deadline) {
		r := controlRectInClient(t, a, hwnd, a.btnStart)
		bw1 = int(r.Right - r.Left)
		if bw1 != bw0 {
			break
		}
		time.Sleep(30 * time.Millisecond)
	}
	if bw1 <= bw0 {
		t.Fatalf("kéo rộng cửa sổ mà nút KHÔNG đổi bề rộng (%d → %d) — WM_SIZE chưa sắp lại control", bw0, bw1)
	}

	// (d) THU NHỎ về sàn (WM_GETMINMAXINFO chặn): gửi yêu cầu nhỏ hơn sàn ⇒ Windows phải giữ ≥ sàn.
	minW, minH := mainMinTrack()
	winapi.SetWindowPos.Call(hwnd, 0, uintptr(wr.Left), uintptr(wr.Top), 200, 200, winapi.SWP_NOZORDER|winapi.SWP_NOACTIVATE)
	time.Sleep(250 * time.Millisecond)
	var wrMin winapi.RECT
	winapi.GetWindowRect.Call(hwnd, winapi.Ptr(unsafe.Pointer(&wrMin)))
	if int(wrMin.Right-wrMin.Left) < minW || int(wrMin.Bottom-wrMin.Top) < minH {
		t.Fatalf("co về 200×200 nhưng cửa sổ chỉ còn %dx%d (< sàn %dx%d) — WM_GETMINMAXINFO không chặn",
			wrMin.Right-wrMin.Left, wrMin.Bottom-wrMin.Top, minW, minH)
	}

	// (e) PHÓNG TO thật (VIỆC L3): maximize ⇒ bố cục sắp lại theo kích thước mới, không vỡ.
	winapi.SendMessageW.Call(hwnd, winapi.WM_SYSCOMMAND, uintptr(winapi.SC_MAXIMIZE), 0)
	time.Sleep(400 * time.Millisecond)
	maxed := controlRectInClient(t, a, hwnd, a.btnStart)
	if int(maxed.Right-maxed.Left) <= bw0 {
		t.Fatalf("phóng to mà nút không rộng ra (%d → %d) — WM_SIZE chưa xử lý maximize", bw0, maxed.Right-maxed.Left)
	}
	var wrMax winapi.RECT
	winapi.GetWindowRect.Call(hwnd, winapi.Ptr(unsafe.Pointer(&wrMax)))
	winapi.SendMessageW.Call(hwnd, winapi.WM_SYSCOMMAND, uintptr(winapi.SC_RESTORE), 0)
	time.Sleep(400 * time.Millisecond)

	// (f) MÀN CÀI ĐẶT: mở qua ĐÚNG đường người dùng (WM_COMMAND như bấm nút) rồi kiểm style + cuộn.
	winapi.SendMessageW.Call(hwnd, winapi.WM_COMMAND, uintptr(idBtnSettings), 0)
	deadline = time.Now().Add(8 * time.Second)
	for time.Now().Before(deadline) {
		if a.settings != nil && a.settings.hwnd != 0 && a.settings.layoutReady {
			break
		}
		time.Sleep(50 * time.Millisecond)
	}
	if a.settings == nil || a.settings.hwnd == 0 || !a.settings.layoutReady {
		t.Fatalf("màn cài đặt không mở/layout chưa sẵn sàng — xem %s", a.logPath)
	}
	shw := a.settings.hwnd
	stS, _, _ := winapi.GetWindowLongPtrW.Call(shw, gwlStyle)
	for _, want := range []struct {
		bit  uintptr
		name string
	}{{winapi.WS_THICKFRAME, "WS_THICKFRAME"}, {winapi.WS_MAXIMIZEBOX, "WS_MAXIMIZEBOX"}, {winapi.WS_VSCROLL, "WS_VSCROLL"}} {
		if uintptr(stS)&want.bit == 0 {
			t.Fatalf("màn cài đặt THẬT thiếu %s (style=0x%X)", want.name, uintptr(stS))
		}
	}
	var swr winapi.RECT
	winapi.GetWindowRect.Call(shw, winapi.Ptr(unsafe.Pointer(&swr)))
	if swr.Bottom > work.Bottom || swr.Right > work.Right || swr.Left < work.Left || swr.Top < work.Top {
		t.Fatalf("màn cài đặt (%d,%d)-(%d,%d) nằm NGOÀI vùng làm việc (%d,%d)-(%d,%d)",
			swr.Left, swr.Top, swr.Right, swr.Bottom, work.Left, work.Top, work.Right, work.Bottom)
	}
	// Trước khi cuộn: nút ĐÓNG (hàng nút DUY NHẤT 8 nút — quyết định 6, shell12) + dòng thông báo.
	closeBtn := a.settings.findControl(idBtnClose)
	if closeBtn == 0 {
		t.Fatal("không tìm thấy nút Đóng của màn cài đặt")
	}
	// (P9-shell13) Co cửa sổ Cài đặt XUỐNG DƯỚI chiều cao nội dung rồi mới cuộn. Vì sao phải co: từ
	// shell12 (design node 38:2) form VỪA KHUNG ở kích thước chuẩn (nội dung ~625 px ≤ trần 639 px) ⇒
	// maxOff = nội dung − vùng khách ≤ 0 ⇒ WM_VSCROLL ĐÚNG LÀ no-op ở kích thước đầy đủ. Cơ chế cuộn
	// (offset `off` áp vào MỌI control qua layoutControls/moveChild — không ScrollWindow) chỉ phát huy
	// khi cửa sổ bị co nhỏ hơn nội dung (màn nhỏ / người dùng kéo ngắn) — dựng ĐÚNG kịch bản đó:
	// co vùng khách còn 400 px (< nội dung) rồi kiểm SB_BOTTOM/SB_TOP dịch control thật sự.
	contentH := a.settings.geom.ContentH
	if contentH <= 400 {
		t.Fatalf("nội dung form %d px không vượt vùng khách thử 400 px — không dựng được kịch bản cuộn", contentH)
	}
	runsBefore := a.settings.runs.Load()
	_, wantWinH := windowSizeForClient(setW, 400, settingsStyleBits())
	winapi.SetWindowPos.Call(shw, 0, uintptr(swr.Left), uintptr(swr.Top),
		uintptr(uintptr(swr.Right)-uintptr(swr.Left)), uintptr(wantWinH),
		winapi.SWP_NOZORDER|winapi.SWP_NOACTIVATE)
	deadline = time.Now().Add(3 * time.Second)
	for time.Now().Before(deadline) {
		if a.settings.runs.Load() > runsBefore {
			break // WM_SIZE → layoutControls đã sắp lại theo kích thước co
		}
		time.Sleep(30 * time.Millisecond)
	}
	if a.settings.runs.Load() <= runsBefore {
		t.Fatal("co cửa sổ Cài đặt mà bố cục không chạy lại (WM_SIZE → layoutControls không được gọi)")
	}
	var cct winapi.RECT
	winapi.GetClientRect.Call(shw, winapi.Ptr(unsafe.Pointer(&cct)))
	viewH := int(cct.Bottom - cct.Top)
	if viewH >= contentH {
		t.Fatalf("chuẩn bị cuộn sai: vùng khách %d px ≥ nội dung %d px ⇒ không có gì để cuộn", viewH, contentH)
	}
	beforeScroll := controlRectInClient(t, a, shw, a.settings.stMsg)
	// CUỘN xuống cuối (WM_VSCROLL/SB_BOTTOM — như người dùng kéo thanh trượt xuống hết).
	winapi.SendMessageW.Call(shw, winapi.WM_VSCROLL, uintptr(winapi.SB_BOTTOM), 0)
	time.Sleep(200 * time.Millisecond)
	afterScroll := controlRectInClient(t, a, shw, a.settings.stMsg)
	closeAfter := controlRectInClient(t, a, shw, closeBtn)
	if int(afterScroll.Bottom) > viewH || afterScroll.Top < 0 {
		t.Fatalf("sau khi cuộn xuống cuối, dòng thông báo vẫn ngoài vùng khách (y=%d..%d, khách cao %d)",
			afterScroll.Top, afterScroll.Bottom, viewH)
	}
	if int(closeAfter.Bottom) > viewH || closeAfter.Top < 0 {
		t.Fatalf("sau khi cuộn xuống cuối, nút Đóng vẫn ngoài vùng khách (y=%d..%d, khách cao %d)",
			closeAfter.Top, closeAfter.Bottom, viewH)
	}
	if beforeScroll.Top == afterScroll.Top {
		t.Fatalf("WM_VSCROLL/SB_BOTTOM không làm control dịch lên (y=%d ⇒ %d) — form chưa cuộn được", beforeScroll.Top, afterScroll.Top)
	}
	// Cuộn NGƯỢC lên đầu phải quay lại vị trí ban đầu (không kẹt ở cuối).
	winapi.SendMessageW.Call(shw, winapi.WM_VSCROLL, uintptr(winapi.SB_TOP), 0)
	time.Sleep(200 * time.Millisecond)
	topAgain := controlRectInClient(t, a, shw, a.settings.stMsg)
	if topAgain.Top != beforeScroll.Top {
		t.Fatalf("cuộn về ĐẦU không khôi phục bố cục (y=%d, mong %d)", topAgain.Top, beforeScroll.Top)
	}
	// (P9-shell13) Khôi phục chiều cao cửa sổ như trước khi co — phần còn lại của test không phụ thuộc
	// kích thước co, nhưng để trạng thái ra khỏi phần này gần với "vừa mở màn" hơn.
	winapi.SetWindowPos.Call(shw, 0, uintptr(swr.Left), uintptr(swr.Top),
		uintptr(uintptr(swr.Right)-uintptr(swr.Left)), uintptr(uintptr(swr.Bottom)-uintptr(swr.Top)),
		winapi.SWP_NOZORDER|winapi.SWP_NOACTIVATE)
	time.Sleep(150 * time.Millisecond)

	// Đường kéo THANH TIÊU ĐỀ vẫn hoạt động cùng WS_THICKFRAME (không xung đột): message HTCAPTION do
	// người dùng bấm vẫn được vỏ nạp lại để Windows tự kéo (bộ đếm của drag.go).
	postsBefore := a.winDragPosts.Load()
	a.wndProc(hwnd, winapi.WM_NCLBUTTONDOWN, uintptr(winapi.HTCAPTION), nil)
	if a.winDragPosts.Load() != postsBefore+1 {
		t.Fatal("đường kéo thanh tiêu đề hỏng sau khi thêm WS_THICKFRAME (không nạp lại message)")
	}
	a.cancelCaptionDrag()

	t.Logf("cửa sổ thật: style chính=0x%X · nút hàng 2 rộng %d→%d px (kéo dãn) → %d px (phóng to) · "+
		"co về 200×200 ⇒ %dx%d (sàn %dx%d) · cài đặt style=0x%X tại (%d,%d)-(%d,%d) · dòng thông báo y=%d→%d (khách cao %d)",
		uintptr(st), bw0, bw1, maxed.Right-maxed.Left,
		wrMin.Right-wrMin.Left, wrMin.Bottom-wrMin.Top, minW, minH,
		uintptr(stS), swr.Left, swr.Top, swr.Right, swr.Bottom,
		beforeScroll.Top, afterScroll.Top, viewH)
}
