package ui

// design_test.go — P9-shell8b (design Claude đã duyệt): audit "mọi thứ hiện ra đều do VỎ vẽ, bằng TOKEN".
//
//  1. `createGDI` tạo ĐÚNG 3 font + cọ/bút cho MỌI token + con trỏ, MỘT LẦN (trước message loop) và sau đó
//     KHÔNG lần nào phải tạo bù ⇒ đây là số đo cho luật "không tạo handle GDI trong lúc xử lý message"
//     (pumpGuard chỉ *phát hiện*; test này CHẶN trước). P9-shell8b thêm BÚT vì thẻ/nút BO GÓC phải vẽ bằng
//     RoundRect (RoundRect dùng bút+cọ đang chọn trong DC, không nhận màu) ⇒ bút cũng phải có cache.
//  2. Vẽ nút / tô màu control / vẽ THẺ 1000 lượt ⇒ vẫn 0 GDI object tạo bù (bản ĐỘNG của luật trên).
//  3. LUẬT TĨNH: mọi nút đều BS_OWNERDRAW (nút BS_PUSHBUTTON bị Windows vẽ xám), nút chính (terracotta)
//     tồn tại ở cả hai cửa sổ, và cả hai wndProc đều trả lời WM_CTLCOLOR*/WM_DRAWITEM.
//  4. LUẬT TĨNH: cửa sổ chính xử lý WM_PAINT (vẽ thẻ bo góc) và có WS_CLIPCHILDREN (cha không vẽ đè con).

import (
	"os"
	"strings"
	"testing"
	"unsafe"

	"athshell/internal/winapi"
)

// TestCreateGDIOneFontSetBrushesAndPensPrecreated: createGDI tạo ĐÚNG 3 font + cọ/bút cho mọi token + con
// trỏ, và sau đó KHÔNG lần nào phải tạo bù.
func TestCreateGDIOneFontSetBrushesAndPensPrecreated(t *testing.T) {
	a := NewApp(testRoot())
	a.logPath = t.TempDir() + string(os.PathSeparator) + "shell.log"

	a.createGDI()

	if got := a.fontCreates.Load(); got != 3 {
		t.Fatalf("createGDI phải tạo ĐÚNG 3 font (thường/tiêu đề/LOG mono); got %d", got)
	}
	if a.font == 0 || a.fontBold == 0 || a.fontMono == 0 {
		t.Fatalf("handle font rỗng: font=%d fontBold=%d fontMono=%d", a.font, a.fontBold, a.fontMono)
	}
	if a.cursorArrow == 0 {
		t.Fatal("con trỏ IDC_ARROW chưa được nạp một lần (WM_SETCURSOR sẽ phải nạp lại ⇒ I/O ở đường chuột)")
	}
	if a.nullPen == 0 {
		t.Fatal("thiếu NULL_PEN (RoundRect không viền cho đèn/thẻ không viền)")
	}
	// MỌI token phải có cọ + bút sẵn.
	for _, tok := range themeTokens {
		if _, ok := a.brushCache[tok.Cref]; !ok {
			t.Fatalf("token %s (%s) chưa có cọ sẵn — sẽ phải tạo bù trong lúc vẽ", tok.Name, tok.Hex)
		}
		if _, ok := a.penCache[tok.Cref]; !ok {
			t.Fatalf("token %s (%s) chưa có bút sẵn — viền bo góc sẽ phải tạo bút trong lúc vẽ", tok.Name, tok.Hex)
		}
	}
	if a.brushWindow != a.brush(colBg) {
		t.Fatal("nền cửa sổ phải là cọ của token colBg (nền kem của thiết kế)")
	}
	if n := a.brushMissCount(); n != 0 {
		t.Fatalf("đã tạo bù %d cọ ngoài createGDI — luật 'chỉ đọc cache khi vẽ' bị vi phạm", n)
	}
	if n := a.penMissCount(); n != 0 {
		t.Fatalf("đã tạo bù %d bút ngoài createGDI", n)
	}
	if a.monoF == "" {
		t.Fatal("chưa chọn được font mono cho vùng LOG")
	}
	t.Logf("createGDI: 3 font · %d cọ · %d bút · mono=%s · nền kem colBg", len(a.brushCache), len(a.penCache), a.monoF)
}

// TestCtlColorDrawItemAndCardPaintCreateNoGDIObjects: tô màu MỌI vai trò + vẽ nút + vẽ THẺ 1000 lượt ⇒ 0 tạo bù.
func TestCtlColorDrawItemAndCardPaintCreateNoGDIObjects(t *testing.T) {
	a := NewApp(testRoot())
	a.logPath = t.TempDir() + string(os.PathSeparator) + "shell.log"
	a.createGDI()

	roles := []ctlRole{
		roleText, roleMutedCtl, roleValue, roleTitle, roleTitleCard, roleLabelCard,
		roleValueCard, roleNoteCard, roleInput, roleLog, roleLogTitle, roleLed,
	}
	ctrls := make([]uintptr, 0, len(roles))
	for i, r := range roles {
		ctrls = append(ctrls, a.role(uintptr(0xF000+i), r))
	}
	// Đèn: nhánh riêng trong ctlColor (ô màu) — cần handle thật trong App.
	a.led = a.role(uintptr(0xF0FF), roleLed)
	// Thẻ: hai kiểu (trắng + LOG tối) để đi qua cả hai nhánh của paintCards.
	a.cards = []cardRect{
		newCard(10, 10, 480, 200, false),
		newCard(10, 210, 480, 780, true),
	}

	for i := 0; i < 1000; i++ {
		for _, c := range ctrls {
			if b := a.ctlColor(1, c); b == 0 {
				t.Fatalf("ctlColor trả cọ rỗng cho control %#x", c)
			}
		}
		// Nút: cả ba kiểu + trạng thái đang bấm.
		for _, di := range []winapi.DRAWITEMSTRUCT{
			{CtlType: odtButton, HDC: 1, HwndItem: uintptr(0xF001), ItemState: winapi.ODS_SELECTED},
			{CtlType: odtButton, HDC: 1, HwndItem: uintptr(0xF002)},
			{CtlType: odtButton, HDC: 1, HwndItem: uintptr(0xF003), ItemState: winapi.ODS_DISABLED},
			{CtlType: odtButton, HDC: 1, HwndItem: uintptr(0xF0FF)}, // ĐÈN (btnLed) — chấm tròn
		} {
			a.drawItem(unsafe.Pointer(&di))
		}
		a.paintCards(1)
	}
	if n := a.brushMissCount(); n != 0 {
		t.Fatalf("1000 lượt vẽ đã tạo bù %d cọ — GDI object bị tạo trong lúc xử lý message", n)
	}
	if n := a.penMissCount(); n != 0 {
		t.Fatalf("1000 lượt vẽ đã tạo bù %d bút — GDI object bị tạo trong lúc xử lý message", n)
	}
	if got := a.fontCreates.Load(); got != 3 {
		t.Fatalf("số font đổi sau khi vẽ (%d ≠ 3) — nghi tạo font trong đường vẽ", got)
	}
}

// TestAllButtonsOwnerDrawNoSystemGrayButton: LUẬT TĨNH — không còn nút nào để Windows vẽ.
func TestAllButtonsOwnerDrawNoSystemGrayButton(t *testing.T) {
	for _, f := range []string{"ui.go", "settings.go"} {
		src := readAll(t, f)
		if n := strings.Count(src, "BS_PUSHBUTTON"); n != 0 {
			t.Errorf("%s còn %d nút BS_PUSHBUTTON (Windows vẽ xám)", f, n)
		}
		if n := strings.Count(src, "BS_DEFPUSHBUTTON"); n != 0 {
			t.Errorf("%s còn %d nút BS_DEFPUSHBUTTON (Windows vẽ xám)", f, n)
		}
		btns := strings.Count(src, "\"BUTTON\"")
		own := strings.Count(src, "winapi.BS_OWNERDRAW")
		if btns == 0 {
			t.Fatalf("%s không tạo nút nào — test không đo được gì", f)
		}
		if btns != own {
			t.Errorf("%s: %d nút nhưng chỉ %d lần dùng BS_OWNERDRAW (mọi nút phải owner-draw)", f, btns, own)
		}
	}
	ui := readAll(t, "ui.go")
	st := readAll(t, "settings.go")
	if !strings.Contains(ui, "btnPrimary") || !strings.Contains(st, "btnPrimary") {
		t.Error("thiếu nút CHÍNH (btnPrimary) ở một trong hai cửa sổ — 'Chạy bot' terracotta chưa được áp")
	}
	// Nút chính phải là TERRACOTTA + chữ trắng (không còn nút xanh của bảng tối cũ).
	paint := readAll(t, "paint.go")
	if !strings.Contains(paint, "colTerracotta, colOnTerra") {
		t.Error("paint.go: nút chính không dùng cặp token colTerracotta + colOnTerra")
	}
	// Đèn trạng thái phải là CHẤM TRÒN (btnLed) — STATIC không bo tròn được.
	if !strings.Contains(ui, "btnLed") {
		t.Error("ui.go: đèn trạng thái chưa dùng kiểu owner-draw btnLed (chấm tròn như ảnh Figma)")
	}
}

// TestMessageLoopPinnedToOSThread: LUẬT TĨNH — tiến trình vỏ PHẢI khoá goroutine vào luồng HĐH trước khi mở
// cửa sổ và chạy vòng lặp message.
//
// Vì sao: hàng đợi message của Windows thuộc TỪNG LUỒNG. Không khoá, Go có thể cho goroutine tiếp tục trên M
// khác khi `GetMessageW` (syscall chặn lâu) trả về ⇒ vòng lặp đọc hàng đợi rỗng của luồng mới trong khi
// message của cửa sổ xếp ở hàng đợi cũ ⇒ cửa sổ ĐỨNG (đã ĐO ĐƯỢC trên bản đóng gói: sau nhịp WM_TIMER đầu
// tiên, "PUMP BLOCKED" + WM_NULL hết hạn 2 s). Test này chặn tái phạm ở tầng mã nguồn.
func TestMessageLoopPinnedToOSThread(t *testing.T) {
	sep := string(os.PathSeparator)
	// File test chạy với cwd = shell/internal/ui ⇒ lùi HAI cấp mới tới shell/cmd/ath-shell/.
	src := readAll(t, ".."+sep+".."+sep+"cmd"+sep+"ath-shell"+sep+"main.go")
	lock := strings.Index(src, "runtime.LockOSThread()")
	run := strings.Index(src, "app.Run()")
	create := strings.Index(src, "app.CreateWindow()")
	if lock < 0 {
		t.Fatal("main.go thiếu runtime.LockOSThread() ⇒ vòng lặp Win32 có thể chạy trên luồng khác luồng tạo cửa sổ ⇒ cửa sổ đứng")
	}
	if create < 0 || run < 0 {
		t.Fatal("main.go không còn app.CreateWindow()/app.Run() — test này cần cập nhật theo cấu trúc mới")
	}
	if lock > create || lock > run {
		t.Fatalf("runtime.LockOSThread() phải đứng TRƯỚC CreateWindow/Run (lock=%d, create=%d, run=%d)", lock, create, run)
	}
}

// TestBothWindowsAnswerWmCtlColorAndDrawItem: LUẬT TĨNH — cả hai wndProc phải xử lý màu/nút owner-draw.
func TestBothWindowsAnswerWmCtlColorAndDrawItem(t *testing.T) {
	for _, f := range []string{"ui.go", "settings.go"} {
		src := readAll(t, f)
		for _, want := range []string{
			"WM_CTLCOLORSTATIC", "WM_CTLCOLOREDIT", "WM_CTLCOLORBTN", "WM_CTLCOLORLISTBOX", "WM_DRAWITEM",
		} {
			if !strings.Contains(src, want) {
				t.Errorf("%s: wndProc chưa xử lý %s — control sẽ bị Windows vẽ bằng màu hệ thống", f, want)
			}
		}
	}
	// Cửa sổ chính: WM_PAINT vẽ THẺ BO GÓC, và có WS_CLIPCHILDREN để không vẽ đè lên control con/vùng LOG.
	ui := readAll(t, "ui.go")
	if !strings.Contains(ui, "winapi.WM_PAINT") || !strings.Contains(ui, "a.paintWindow") {
		t.Error("ui.go: chưa xử lý WM_PAINT để vẽ thẻ bo góc (nền thẻ sẽ trắng trơn, mất viền #E5E2D9)")
	}
	// (P9-shell10) Style của cửa sổ chính nay nằm trong MỘT hàm (mainStyleBits ở layout.go) để
	// CreateWindowExW và AdjustWindowRectEx dùng chung ⇒ tìm hằng số trong cả hai file của gói.
	if !strings.Contains(ui+readAll(t, "layout.go"), "winapi.WS_CLIPCHILDREN") {
		t.Error("cửa sổ chính thiếu WS_CLIPCHILDREN — cha sẽ vẽ đè lên control con/vùng LOG khi WM_PAINT")
	}
	// Vùng LOG phải đi qua createLogView (rich edit để tô màu từng dòng), không tạo EDIT trực tiếp trong createControls.
	if !strings.Contains(ui, "a.createLogView(") {
		t.Error("ui.go: vùng LOG không đi qua createLogView ⇒ mất khả năng tô màu từng dòng")
	}
}
