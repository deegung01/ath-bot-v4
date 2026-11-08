// probe3 — ĐỐI CHỨNG mô phỏng ĐÚNG phần GUI của vỏ ATH Bot (nhiều control, font Segoe UI, đèn bằng cọ
// đặc, timer cập nhật STATIC bằng chữ tiếng Việt) nhưng KHÔNG đọc .env / không tiến trình con / không HTTP.
//
// Mục đích: khoanh vùng lỗi "cửa sổ thỉnh thoảng ĐỨNG" đã gặp ở vỏ. Cờ bisect (đặt =1 để TẮT phần đó):
//
//	P3_NOFONT=1     — không tạo font, không WM_SETFONT
//	P3_NOLED=1      — không xử lý WM_CTLCOLORSTATIC cho đèn (không trả cọ từ ledBrush)
//	P3_NOCTLCOLOR=1 — không xử lý WM_CTLCOLORSTATIC nói chung (dùng DefWindowProc)
//	P3_NOTIMER=1    — không đặt timer, không cập nhật chữ sau khi tạo cửa sổ
package main

import (
	"fmt"
	"os"
	"syscall"
	"time"
	"unsafe"

	"athshell/internal/winapi"
)

var (
	hInst    uintptr
	font     uintptr
	fontBold uintptr
	faceBr   uintptr
	ledBr    uintptr
	edLog    uintptr
	stBot    uintptr
	stMode   uintptr
	stTier   uintptr

	noFont     = os.Getenv("P3_NOFONT") == "1"
	noLed      = os.Getenv("P3_NOLED") == "1"
	noCtlColor = os.Getenv("P3_NOCTLCOLOR") == "1"
	noTimer    = os.Getenv("P3_NOTIMER") == "1"
)

func env(name string) bool { return os.Getenv(name) == "1" }

func createFont(height, weight int32) uintptr {
	h, _, _ := winapi.CreateFontW.Call(
		uintptr(height), 0, 0, 0, uintptr(weight), 0, 0, 0,
		winapi.DEFAULT_CHARSET, 0, 0, 0, 0,
		winapi.Ptr(unsafe.Pointer(winapi.UTF16("Segoe UI"))))
	return h
}

func setText(hwnd uintptr, text string) {
	winapi.SetWindowTextW.Call(hwnd, winapi.Ptr(unsafe.Pointer(winapi.UTF16(text))))
}

func ctrl(class, text string, style uintptr, x, y, w, h int, id int, f uintptr, ex uintptr) uintptr {
	hwnd, _, _ := winapi.CreateWindowExW.Call(ex,
		winapi.Ptr(unsafe.Pointer(winapi.UTF16(class))),
		winapi.Ptr(unsafe.Pointer(winapi.UTF16(text))),
		winapi.WS_CHILD|winapi.WS_VISIBLE|style,
		uintptr(x), uintptr(y), uintptr(w), uintptr(h), hwndMain, uintptr(id), hInst, 0)
	if hwnd != 0 && f != 0 && !noFont {
		winapi.SendMessageW.Call(hwnd, winapi.WM_SETFONT, f, 1)
	}
	return hwnd
}

var hwndMain uintptr

func wndProc(hwnd uintptr, msg uint32, wparam, lparam uintptr) uintptr {
	switch msg {
	case winapi.WM_TIMER:
		if !noTimer {
			draw()
		}
		return 0
	case winapi.WM_CTLCOLORSTATIC:
		if !noCtlColor {
			if !noLed && lparam == ledHwnd {
				winapi.SetBkMode.Call(wparam, winapi.TRANSPARENT)
				return ledBr
			}
			winapi.SetBkMode.Call(wparam, winapi.TRANSPARENT)
			return faceBr
		}
	case winapi.WM_CLOSE:
		winapi.DestroyWindow.Call(hwnd)
		return 0
	case winapi.WM_DESTROY:
		winapi.PostQuitMessage.Call(0)
		return 0
	}
	r, _, _ := winapi.DefWindowProcW.Call(hwnd, uintptr(msg), wparam, lparam)
	return r
}

var ledHwnd uintptr

func draw() {
	setText(stBot, "BOT: ĐANG DỪNG — vỏ chưa chạy lượt nào trong phiên này")
	setText(stMode, "MODE: PAPER   ·   sổ ảo, KHÔNG cần khoá, không bao giờ ký/phát")
	setText(stTier, "Tier: T1 — suy từ vốn triển khai $3.2485 (dòng paper_status gần nhất)")
}

func main() {
	winapi.SetProcessDPIAware.Call()
	// P3_ICC=<hex> — nạp các lớp common control bằng InitCommonControlsEx với mask cho trước
	// (vỏ ATH Bot đang truyền 0xFF00 — nghi là nguồn gây ĐỨNG).
	if v := os.Getenv("P3_ICC"); v != "" {
		var mask uint64
		fmt.Sscanf(v, "%x", &mask)
		icc := winapi.INITCOMMONCONTROLSEX{DwSize: uint32(unsafe.Sizeof(winapi.INITCOMMONCONTROLSEX{})), DwICC: uint32(mask)}
		r, _, err := winapi.InitCommonControlsEx.Call(winapi.Ptr(unsafe.Pointer(&icc)))
		fmt.Fprintf(os.Stderr, "InitCommonControlsEx(0x%X) ⇒ r=%d err=%v\n", mask, r, err)
	}
	hInst = winapi.ModuleHandle()
	font = createFont(-17, winapi.FW_NORMAL)
	fontBold = createFont(-17, winapi.FW_BOLD)
	fb, _, _ := winapi.GetStockObject.Call(winapi.COLOR_BTNFACE)
	faceBr = fb
	ledBr, _, _ = winapi.CreateSolidBrush.Call(uintptr(0x0020A020))

	className := "Probe3Window"
	cb := syscall.NewCallback(wndProc)
	wc := winapi.WNDCLASSEXW{
		CbSize:        uint32(unsafe.Sizeof(winapi.WNDCLASSEXW{})),
		LpfnWndProc:   cb,
		HInstance:     hInst,
		LpszClassName: winapi.UTF16(className),
		HbrBackground: faceBr,
	}
	cur, _, _ := winapi.LoadCursorW.Call(0, 32512)
	wc.HCursor = cur
	if r, _, err := winapi.RegisterClassExW.Call(winapi.Ptr(unsafe.Pointer(&wc))); r == 0 {
		fmt.Fprintln(os.Stderr, "RegisterClassExW:", err)
		os.Exit(2)
	}
	style := uintptr(winapi.WS_OVERLAPPED | winapi.WS_CAPTION | winapi.WS_SYSMENU | winapi.WS_MINIMIZEBOX)
	hwnd, _, err := winapi.CreateWindowExW.Call(0,
		winapi.Ptr(unsafe.Pointer(winapi.UTF16(className))),
		winapi.Ptr(unsafe.Pointer(winapi.UTF16("probe3 — GUI giống vỏ ATH Bot"))),
		style, 40, 40, 900, 640, 0, 0, hInst, 0)
	if hwnd == 0 {
		fmt.Fprintln(os.Stderr, "CreateWindowExW:", err)
		os.Exit(2)
	}
	hwndMain = hwnd

	ctrl("STATIC", "ĐÈN TRẠNG THÁI (đọc từ argx/.env + báo cáo lượt chạy gần nhất)", winapi.SS_LEFT, 12, 8, 860, 18, -1, fontBold, 0)
	ledHwnd = ctrl("STATIC", "", winapi.SS_LEFT, 12, 32, 18, 20, 1020, fontBold, 0)
	stBot = ctrl("STATIC", "BOT: …", winapi.SS_LEFT, 36, 33, 850, 18, 1021, font, 0)
	stMode = ctrl("STATIC", "MODE: …", winapi.SS_LEFT, 12, 56, 870, 18, 1022, font, 0)
	stTier = ctrl("STATIC", "Tier: …", winapi.SS_LEFT, 12, 76, 870, 18, 1023, font, 0)
	ctrl("STATIC", "Equity: …", winapi.SS_LEFT, 12, 96, 870, 18, 1024, font, 0)
	ctrl("STATIC", "Vốn: …", winapi.SS_LEFT, 12, 116, 870, 18, 1025, font, 0)
	ctrl("STATIC", "Dashboard: …", winapi.SS_LEFT, 12, 136, 870, 18, 1026, font, 0)
	ctrl("STATIC", "", winapi.SS_LEFT, 12, 156, 870, 18, 1027, fontBold, 0)
	ctrl("STATIC", "ĐIỀU KHIỂN", winapi.SS_LEFT, 12, 194, 300, 18, -1, fontBold, 0)
	ctrl("STATIC", "Số chu kỳ mỗi lượt chạy:", winapi.SS_LEFT, 12, 218, 160, 20, -1, font, 0)
	ctrl("EDIT", "2", winapi.ES_LEFT|winapi.WS_BORDER, 176, 216, 50, 22, 1010, font, winapi.WS_EX_CLIENTEDGE)
	ctrl("STATIC", "Nhịp giữa 2 chu kỳ (ms, trống = theo khung của tier):", winapi.SS_LEFT, 240, 218, 330, 20, -1, font, 0)
	ctrl("EDIT", "", winapi.ES_LEFT|winapi.WS_BORDER, 574, 216, 70, 22, 1011, font, winapi.WS_EX_CLIENTEDGE)
	ctrl("BUTTON", "Mở dashboard", winapi.BS_PUSHBUTTON, 12, 248, 170, 32, 1001, font, 0)
	ctrl("BUTTON", "Chạy bot", winapi.BS_PUSHBUTTON, 190, 248, 120, 32, 1002, font, 0)
	ctrl("BUTTON", "Dừng bot", winapi.BS_PUSHBUTTON, 318, 248, 120, 32, 1003, font, 0)
	ctrl("BUTTON", "Làm mới", winapi.BS_PUSHBUTTON, 446, 248, 110, 32, 1004, font, 0)
	ctrl("BUTTON", "Cài đặt / Khoá & kết nối", winapi.BS_PUSHBUTTON, 12, 288, 250, 32, 1005, font, 0)
	ctrl("BUTTON", "Thoát (tắt cả hai)", winapi.BS_PUSHBUTTON, 270, 288, 180, 32, 1006, font, 0)
	ctrl("STATIC", "LOG — đuôi argx/data/logs/paper.log + đầu ra của tiến trình do vỏ chạy", winapi.SS_LEFT, 12, 328, 860, 18, -1, fontBold, 0)
	edLog = ctrl("EDIT", "", winapi.ES_LEFT|winapi.ES_MULTILINE|winapi.ES_AUTOVSCROLL|winapi.ES_READONLY|winapi.WS_VSCROLL|winapi.WS_BORDER,
		12, 350, 872, 250, 1012, font, winapi.WS_EX_CLIENTEDGE)

	winapi.ShowWindow.Call(hwnd, winapi.SW_SHOWNORMAL)
	winapi.UpdateWindow.Call(hwnd)
	if !noTimer {
		draw()
		winapi.SetTimer.Call(hwnd, 1, 1200, 0)
	}

	var msg winapi.MSG
	for {
		r, _, _ := winapi.GetMessageW.Call(winapi.Ptr(unsafe.Pointer(&msg)), 0, 0, 0)
		if int32(r) <= 0 {
			break
		}
		winapi.TranslateMessage.Call(winapi.Ptr(unsafe.Pointer(&msg)))
		winapi.DispatchMessageW.Call(winapi.Ptr(unsafe.Pointer(&msg)))
	}
	_ = env("X")
	_ = time.Now
}
