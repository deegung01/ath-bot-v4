// Package winapi — bọc các API Win32 cần cho cửa sổ/tray bằng `syscall` của thư viện chuẩn.
//
// Vì sao KHÔNG dùng thư viện GUI ngoài (vd lxn/walk, fyne): brief yêu cầu binary nhẹ, mở tức thì,
// không kéo runtime; mỗi thư viện ngoài là thêm vài MB + chuỗi phụ thuộc phải tải khi build. Ở đây
// chỉ gọi trực tiếp user32/gdi32/shell32/comctl32 — không có module ngoài, `go build` chạy offline.
//
// Package này KHÔNG chứa logic nghiệp vụ (không đọc .env, không biết bot là gì).
package winapi

import (
	"syscall"
	"unsafe"
)

// DLL dùng chung.
var (
	User32   = syscall.NewLazyDLL("user32.dll")
	Kernel32 = syscall.NewLazyDLL("kernel32.dll")
	Gdi32    = syscall.NewLazyDLL("gdi32.dll")
	Shell32  = syscall.NewLazyDLL("shell32.dll")
	Comctl32 = syscall.NewLazyDLL("comctl32.dll")
	// P9-shell7: thanh TIÊU ĐỀ tối. Windows vẽ tiêu đề bằng màu theme của HỆ ĐIỀU HÀNH; trên máy để chế độ
	// sáng thì đó là DẢI TRẮNG duy nhất còn lại của cửa sổ (đúng cảnh "cửa sổ trắng" chủ dự án chê).
	// DwmSetWindowAttribute(DWMWA_USE_IMMERSIVE_DARK_MODE) là API chính thức để tắt nó.
	Dwmapi = syscall.NewLazyDLL("dwmapi.dll")
)

// Proc của dwmapi.
var DwmSetWindowAttribute = Dwmapi.NewProc("DwmSetWindowAttribute")

// Proc của user32.
var (
	RegisterClassExW     = User32.NewProc("RegisterClassExW")
	CreateWindowExW      = User32.NewProc("CreateWindowExW")
	DefWindowProcW       = User32.NewProc("DefWindowProcW")
	DestroyWindow        = User32.NewProc("DestroyWindow")
	ShowWindow           = User32.NewProc("ShowWindow")
	UpdateWindow         = User32.NewProc("UpdateWindow")
	GetMessageW          = User32.NewProc("GetMessageW")
	TranslateMessage     = User32.NewProc("TranslateMessage")
	DispatchMessageW     = User32.NewProc("DispatchMessageW")
	PostQuitMessage      = User32.NewProc("PostQuitMessage")
	PostMessageW         = User32.NewProc("PostMessageW")
	SendMessageW         = User32.NewProc("SendMessageW")
	MessageBoxW          = User32.NewProc("MessageBoxW")
	SetWindowTextW       = User32.NewProc("SetWindowTextW")
	GetWindowTextW       = User32.NewProc("GetWindowTextW")
	GetWindowTextLengthW = User32.NewProc("GetWindowTextLengthW")
	GetClientRect        = User32.NewProc("GetClientRect")
	MoveWindow           = User32.NewProc("MoveWindow")
	EnableWindow         = User32.NewProc("EnableWindow")
	SetFocus             = User32.NewProc("SetFocus")
	SetTimer             = User32.NewProc("SetTimer")
	KillTimer            = User32.NewProc("KillTimer")
	LoadCursorW          = User32.NewProc("LoadCursorW")
	LoadIconW            = User32.NewProc("LoadIconW")
	SetProcessDPIAware   = User32.NewProc("SetProcessDPIAware")
	GetSystemMetrics     = User32.NewProc("GetSystemMetrics")
	SetForegroundWindow  = User32.NewProc("SetForegroundWindow")
	SetWindowLongPtrW    = User32.NewProc("SetWindowLongPtrW")
	GetWindowLongPtrW    = User32.NewProc("GetWindowLongPtrW")
	// P9-shell11: bất biến "nền do VỎ vẽ" cần ĐỌC LẠI được cọ nền của lớp
	// (GCLP_HBRBACKGROUND = -10) — không tin hằng số trong mã nguồn, và test cũng dùng để
	// chứng minh lớp KHÔNG còn để Windows tự tô nền.
	GetClassLongPtrW = User32.NewProc("GetClassLongPtrW")
	// P9-shell11 (V2): ảnh chụp kiểu WM_PRINT/WM_PRINTCLIENT cần DC của màn hình (GetDC/ReleaseDC)
	// để tạo bitmap tương thích — dùng cho TEST (test không tự vẽ lại giao diện, nó CHỤP bản thật).
	GetDC           = User32.NewProc("GetDC")
	ReleaseDC       = User32.NewProc("ReleaseDC")
	MessageBeep     = User32.NewProc("MessageBeep")
	IsWindowVisible = User32.NewProc("IsWindowVisible")
	SetCursorPos    = User32.NewProc("SetCursorPos")
	// P9-shell6 (theme): nút owner-draw cần tự vẽ ⇒ FillRect/FrameRect (user32) + DrawTextW.
	// RedrawInvalidate = InvalidateRect(hwnd, nil, FALSE): vẽ lại mà KHÔNG xoá nền (nút owner-draw
	// tự tô kín ⇒ không cần erase; có erase là nháy sáng theo màu hệ thống).
	FillRect         = User32.NewProc("FillRect")
	FrameRect        = User32.NewProc("FrameRect")
	DrawTextW        = User32.NewProc("DrawTextW")
	RedrawInvalidate = User32.NewProc("InvalidateRect")
	// P9-shell7 (B): kéo cửa sổ KHÔNG dùng modal loop của DefWindowProc ⇒ cần tự quản capture + con trỏ.
	// SetCursor chỉ ĐẶT con trỏ đã nạp một lần (LoadCursorW ở CreateWindow) — không nạp lại trong lúc
	// xử lý message (LoadCursorW từng là ứng viên "kẹt ở đường chuột" của brief).
	SetCursor     = User32.NewProc("SetCursor")
	GetCursorPos  = User32.NewProc("GetCursorPos")
	GetWindowRect = User32.NewProc("GetWindowRect")
	// P9-shell13: quy (0,0) vùng khách ra toạ độ màn hình CHÍNH XÁC — phép suy đoán "đối xứng viền"
	// sai khi cửa sổ có WS_VSCROLL (thanh cuộn là non-client ⇒ (rộng cửa sổ − rộng khách)/2 không còn
	// bằng viền ngang, làm mọi toạ độ Y đo được lệch ~+8 px).
	ClientToScreen      = User32.NewProc("ClientToScreen")
	SetCapture          = User32.NewProc("SetCapture")
	ReleaseCapture      = User32.NewProc("ReleaseCapture")
	SetWindowPos        = User32.NewProc("SetWindowPos")
	GetClassNameW       = User32.NewProc("GetClassNameW")
	SendMessageTimeoutW = User32.NewProc("SendMessageTimeoutW")
	// P9-shell8b (design Claude): thẻ/nút BO GÓC ⇒ phải tự vẽ trong WM_PAINT (BeginPaint/EndPaint) và
	// bơm chuột thật cho TEST kéo cửa sổ (mouse_event + SetCursorPos đã có ở trên).
	BeginPaint = User32.NewProc("BeginPaint")
	EndPaint   = User32.NewProc("EndPaint")
	MouseEvent = User32.NewProc("mouse_event")
	// AdjustWindowRectEx: đổi kích thước KHÁCH mong muốn → kích thước CỬA SỔ (bố cục tính theo vùng khách,
	// còn CreateWindowExW nhận kích thước cửa sổ — thiếu bước này thì đáy bố cục bị cắt, đã thấy thật).
	AdjustWindowRectEx = User32.NewProc("AdjustWindowRectEx")
	// P9-shell10 (VIỆC L1): kích thước khởi tạo PHẢI vừa VÙNG LÀM VIỆC của màn hình (đã trừ taskbar). Máy
	// chủ dự án: cửa sổ 536×839 (vùng khách 520×800) trên màn hình 1366×768 ⇒ cửa sổ cao HƠN màn hình 51 px
	// và Windows tự cắt còn 788 (đo trong dist-release/logs/shell.log: "xin 536x839 · nhận 536x788").
	// SPI_GETWORKAREA là API đúng để biết chỗ thật còn dùng được.
	SystemParametersInfoW = User32.NewProc("SystemParametersInfoW")
	// P9-shell10 (VIỆC L2/L4): màn Cài đặt dài hơn màn hình (nội dung tới y=985 trong vùng khách 713 px
	// ⇒ checklist + MỌI nút hành động nằm NGOÀI cửa sổ) ⇒ cửa sổ có THANH CUỘN dọc do Windows vẽ.
	SetScrollInfo = User32.NewProc("SetScrollInfo")
	// P9-keyinput (chỉ TEST): WM_PASTE đọc clipboard MÁY ⇒ test tự điền rồi hoàn trả nội dung cũ.
	// Mọi đường qua clipboard phải CloseClipboard (clipboard khóa toàn hệ thống khi đang mở).
	OpenClipboard    = User32.NewProc("OpenClipboard")
	CloseClipboard   = User32.NewProc("CloseClipboard")
	EmptyClipboard   = User32.NewProc("EmptyClipboard")
	SetClipboardData = User32.NewProc("SetClipboardData")
	GetClipboardData = User32.NewProc("GetClipboardData")
)

// Msftedit: DLL chứa control RICH EDIT (lớp "RICHEDIT50W") — dùng cho vùng LOG có DÒNG MÀU
// (xanh #7FB069 / amber) như thiết kế đã duyệt; EDIT thuần KHÔNG tô được màu từng dòng.
// Load() trả lỗi (không panic) nếu máy thiếu ⇒ vỏ lùi về EDIT thuần và GHI RÕ trong log.
var Msftedit = syscall.NewLazyDLL("Msftedit.dll")

// Proc của gdi32.
var (
	CreateFontW      = Gdi32.NewProc("CreateFontW")
	CreateSolidBrush = Gdi32.NewProc("CreateSolidBrush")
	DeleteObject     = Gdi32.NewProc("DeleteObject")
	SetBkMode        = Gdi32.NewProc("SetBkMode")
	SetTextColor     = Gdi32.NewProc("SetTextColor")
	SetBkColor       = Gdi32.NewProc("SetBkColor")   // P9-shell7 (theme): nền CHỮ của EDIT/COMBO tối
	SelectObject     = Gdi32.NewProc("SelectObject") // P9-shell7: nút owner-draw cần chọn font vào DC
	GetStockObject   = Gdi32.NewProc("GetStockObject")
	// P9-shell8b: thẻ/nút BO GÓC ⇒ RoundRect cần BÚT (viền) + CỌ (nền) chọn vào DC. Bút tạo MỘT LẦN
	// trong createGDI (như cọ) — tạo bút trong mỗi lượt vẽ là đúng loại lỗi pumpGuard sinh ra để bắt.
	CreatePen = Gdi32.NewProc("CreatePen")
	RoundRect = Gdi32.NewProc("RoundRect")
	// P9-shell11 (V2): bằng chứng "ô nhập đã được tô bằng token" phải đọc ĐƯỢC từ DC mà Windows cấp
	// cho control (GetBkColor/GetTextColor) — đó là màu control thật sự dùng, không phải lời khai.
	GetBkColor   = Gdi32.NewProc("GetBkColor")
	GetTextColor = Gdi32.NewProc("GetTextColor")
	// P9-shell11 (V1): ảnh chụp nội dung (WM_PRINTCLIENT/WM_PRINT) vào BITMAP ĐỘC LẬP rồi đọc pixel —
	// cách duy nhất chứng minh "bitmap CÓ nội dung" mà không nhìn bằng mắt.
	CreateCompatibleDC     = Gdi32.NewProc("CreateCompatibleDC")
	CreateCompatibleBitmap = Gdi32.NewProc("CreateCompatibleBitmap")
	CreateDIBSection       = Gdi32.NewProc("CreateDIBSection")
	DeleteDC               = Gdi32.NewProc("DeleteDC")
	// GdiFlush — BẮT BUỘC trước khi ĐỌC pixel của một DIB section: GDI gom (batch) các lệnh vẽ vào DIB và
	// chỉ ghi ra bộ nhớ khi flush/bỏ chọn bitmap. Thiếu bước này thì ảnh chụp đọc ra vẫn nguyên màu
	// sentinel dù Windows ĐÃ vẽ xong (đã gặp thật: "WM_ERASEBKGND tô đúng colBg ở 0/332280 pixel").
	GdiFlush = Gdi32.NewProc("GdiFlush")
	// SetRectRgn/… không cần: vùng chụp = cả vùng khách của cửa sổ.
)

// Proc của shell32 / comctl32 / kernel32.
var (
	ShellExecuteW            = Shell32.NewProc("ShellExecuteW")
	InitCommonControlsEx     = Comctl32.NewProc("InitCommonControlsEx")
	GetModuleHandleW         = Kernel32.NewProc("GetModuleHandleW")
	GetTickCount64           = Kernel32.NewProc("GetTickCount64")
	CreateJobObjectW         = Kernel32.NewProc("CreateJobObjectW")
	SetInformationJobObject  = Kernel32.NewProc("SetInformationJobObject")
	AssignProcessToJobObject = Kernel32.NewProc("AssignProcessToJobObject")
	TerminateJobObject       = Kernel32.NewProc("TerminateJobObject")
	OpenProcess              = Kernel32.NewProc("OpenProcess")
	CloseHandle              = Kernel32.NewProc("CloseHandle")
	// P9-keyinput (chỉ TEST): bộ nhớ clipboard. GMEM_FIXED ⇒ GlobalAlloc trả THẲNG địa chỉ dùng được
	// (không cần GlobalLock/Unlock); copy nội dung bằng lstrlenW/lstrcpyW — Windows tự deref, Go KHÔNG
	// bao giờ chuyển uintptr của Windows thành unsafe.Pointer (go vet: "possible misuse").
	GlobalAlloc = Kernel32.NewProc("GlobalAlloc")
	GlobalFree  = Kernel32.NewProc("GlobalFree")
	LstrlenW    = Kernel32.NewProc("lstrlenW")
	LstrcpyW    = Kernel32.NewProc("lstrcpyW")
)

// KIỂU DỮ LIỆU WIN32

// RECT là hình chữ nhật.
type RECT struct{ Left, Top, Right, Bottom int32 }

// POINT là toạ độ.
type POINT struct{ X, Y int32 }

// MSG là thông điệp của vòng lặp thông điệp.
type MSG struct {
	Hwnd     uintptr
	Message  uint32
	WParam   uintptr
	LParam   uintptr
	Time     uint32
	Pt       POINT
	LPrivate uint32
}

// WNDCLASSEXW là lớp cửa sổ (bản Unicode).
type WNDCLASSEXW struct {
	CbSize        uint32
	Style         uint32
	LpfnWndProc   uintptr
	CbClsExtra    int32
	CbWndExtra    int32
	HInstance     uintptr
	HIcon         uintptr
	HCursor       uintptr
	HbrBackground uintptr
	LpszMenuName  *uint16
	LpszClassName *uint16
	HIconSm       uintptr
}

// INITCOMMONCONTROLSEX dùng để nạp các control chuẩn (nhìn hiện đại hơn).
type INITCOMMONCONTROLSEX struct {
	DwSize uint32
	DwICC  uint32
}

// PAINTSTRUCT là cấu trúc BeginPaint/EndPaint trả về (P9-shell8b: cửa sổ tự vẽ THẺ BO GÓC trong WM_PAINT).
// BỐ CỤC 64 bit: HDC(8) → fErase(BOOL=4)+đệm 4 → RECT(16) → fRestore(4)+fIncUpdate(4) → rgbReserved[32].
type PAINTSTRUCT struct {
	HDC         uintptr
	FErase      int32
	_           int32
	RcPaint     RECT
	FRestore    int32
	FIncUpdate  int32
	RgbReserved [32]byte
}

// CHARRANGE (rich edit): cặp vị trí KÝ TỰ (cpMin..cpMax); cpMax = -1 nghĩa là "tới hết văn bản" — nhờ vậy
// không phải đếm ký tự của phần vừa chèn (rich edit lưu xuống dòng thành CR ⇒ đếm tay rất dễ lệch).
type CHARRANGE struct{ CpMin, CpMax int32 }

// GETTEXTLENGTHEX là tham số BẮT BUỘC của EM_GETTEXTLENGTHEX (lparam KHÁC NULL — rich edit đọc thẳng con
// trỏ này; truyền 0 là access violation làm CHẾT tiến trình, đã gặp thật khi test chạy).
type GETTEXTLENGTHEX struct {
	Flags    uint32
	CodePage uint32
}

// CP_UNICODE = 1200 (codepage UTF-16 của Windows) — dùng cho GETTEXTLENGTHEX.CodePage.
const CP_UNICODE = 1200

// CHARFORMAT2W — chỉ phần ĐẦU được dùng (cbSize/dwMask/…/crTextColor); phần còn lại để 0 và KHÔNG được
// Windows đọc vì ta chỉ đặt CFM_COLOR trong dwMask.
//
// KÍCH THƯỚC LÀ RÀNG BUỘC (bài học đo được): rich edit KIỂM cbSize và TỪ CHỐI struct lớn hơn
// `sizeof(CHARFORMAT2W)` — lần đầu tôi khai dư (140 byte) nên EM_SETCHARFORMAT im lặng thất bại và mọi dòng
// log đều là màu mặc định (0x000000); test đọc-lại-màu bắt được ngay. Vì vậy phần đệm phải đúng 92 byte để
// tổng = 116 byte, khớp bố cục thật trên Win64:
//
//	0 cbSize · 4 dwMask · 8 dwEffects · 12 yHeight · 16 yOffset · 20 crTextColor · 24 bCharSet ·
//	25 bPitchAndFamily · 26 szFaceName[64] · 90 wWeight · 92 sSpacing · 94 crBackColor · 98 lcid ·
//	102 dwCookie · 106 sStyle · 108 wKerning · 110..113 các BYTE cờ ⇒ 114, đệm còn 2 ⇒ 116.
type CHARFORMAT2W struct {
	CbSize      uint32
	DwMask      uint32
	DwEffects   uint32
	YHeight     int32
	YOffset     int32
	CrTextColor uint32
	Rest        [92]byte // phần đuôi (szFaceName…): để 0, chỉ đủ chỗ để cbSize = 116 hợp lệ
}

// JOBOBJECT_BASIC_LIMIT_INFORMATION và JOBOBJECT_EXTENDED_LIMIT_INFORMATION dùng cho job object
// (bảo đảm tiến trình con bị tắt theo khi vỏ thoát — "tắt gọn gàng").
type JOBOBJECT_BASIC_LIMIT_INFORMATION struct {
	PerProcessUserTimeLimit int64
	PerJobUserTimeLimit     int64
	LimitFlags              uint32
	MinimumWorkingSetSize   uintptr
	MaximumWorkingSetSize   uintptr
	ActiveProcessLimit      uint32
	Affinity                uintptr
	PriorityClass           uint32
	SchedulingClass         uint32
}

// IO_COUNTERS theo sau JOBOBJECT_BASIC_LIMIT_INFORMATION.
type IO_COUNTERS struct {
	ReadOperationCount  uint64
	WriteOperationCount uint64
	OtherOperationCount uint64
	ReadTransferCount   uint64
	WriteTransferCount  uint64
	OtherTransferCount  uint64
}

// JOBOBJECT_EXTENDED_LIMIT_INFORMATION là thông tin giới hạn mở rộng của job.
type JOBOBJECT_EXTENDED_LIMIT_INFORMATION struct {
	BasicLimitInformation JOBOBJECT_BASIC_LIMIT_INFORMATION
	IoInfo                IO_COUNTERS
	ProcessMemoryLimit    uintptr
	JobMemoryLimit        uintptr
	PeakProcessMemoryUsed uintptr
	PeakJobMemoryUsed     uintptr
}

// HẰNG SỐ

// WS_CLIPCHILDREN: vùng KHÁCH của cha KHÔNG gồm vùng của control con ⇒ cha vẽ THẺ BO GÓC trong WM_PAINT
// mà không chồng lên control/vùng LOG (đồng thời giảm nháy khi vẽ lại). P9-shell8b.
const WS_CLIPCHILDREN = 0x02000000

// Bút/cọ "rỗng" của GDI (GetStockObject) — RoundRect cần: NULL_PEN ⇒ chỉ TÔ, NULL_BRUSH ⇒ chỉ VIỀN.
const (
	NULL_BRUSH = 5
	NULL_PEN   = 8
	PS_SOLID   = 0
	PS_NULL    = 5
)

// Window styles.
const (
	WS_OVERLAPPED  = 0x00000000
	WS_CAPTION     = 0x00C00000
	WS_SYSMENU     = 0x00080000
	WS_MINIMIZEBOX = 0x00020000
	// WS_THICKFRAME (0x00040000) — khung dày: cửa sổ KÉO DÃN được bằng viền (DefWindowProc tự xử lý, vỏ
	// KHÔNG phải viết gì). P9-shell10 (VIỆC L2): trước đây cả hai cửa sổ chỉ có WS_CAPTION ⇒ không có viền
	// để kéo ⇒ "không kéo dãn được" (đúng phản hồi của chủ dự án).
	WS_THICKFRAME = 0x00040000
	// WS_MAXIMIZEBOX (0x00010000) — nút PHÓNG TO trên thanh tiêu đề. Trùng giá trị với WS_TABSTOP (khác
	// ngữ cảnh: WS_TABSTOP chỉ có nghĩa với control con) — khai riêng để mã cửa sổ đọc ra ý nghĩa.
	// P9-shell10 (VIỆC L3).
	WS_MAXIMIZEBOX   = 0x00010000
	WS_BORDER        = 0x00800000
	WS_VISIBLE       = 0x10000000
	WS_CHILD         = 0x40000000
	WS_VSCROLL       = 0x00200000
	WS_HSCROLL       = 0x00100000
	WS_TABSTOP       = 0x00010000
	WS_GROUP         = 0x00020000
	WS_EX_CLIENTEDGE = 0x00000200
	WS_EX_TOPMOST    = 0x00000008
)

// Static / button / edit / combo styles.
const (
	SS_LEFT           = 0x00000000
	SS_RIGHT          = 0x00000001
	SS_SIMPLE         = 0x0000000B
	SS_LEFTNOWORDWRAP = 0x0000000C
	BS_PUSHBUTTON     = 0x00000000
	BS_DEFPUSHBUTTON  = 0x00000001
	// BS_OWNERDRAW (0xB) = BS_DEFPUSHBUTTON(1) | BS_OWNERDRAW-bit(0xA): cha nhận WM_DRAWITEM và tự vẽ.
	// P9-shell6 dùng cho MỌI nút để nút không còn là khối xám do hệ thống vẽ trên nền tối.
	BS_OWNERDRAW     = 0x0000000B
	ES_LEFT          = 0x0000
	ES_MULTILINE     = 0x0004
	ES_AUTOVSCROLL   = 0x0040
	ES_AUTOHSCROLL   = 0x0080
	ES_READONLY      = 0x0800
	ES_PASSWORD      = 0x0020
	CBS_DROPDOWNLIST = 0x0003
	CBS_HASSTRINGS   = 0x0200
	CBS_ERRSPACE     = 0x0200
)

// ShowWindow.
const (
	SW_HIDE       = 0
	SW_SHOWNORMAL = 1
	SW_SHOW       = 5
)

// MessageBox.
const (
	MB_OK              = 0x00000000
	MB_OKCANCEL        = 0x00000001
	MB_YESNO           = 0x00000004
	MB_ICONERROR       = 0x00000010
	MB_ICONQUESTION    = 0x00000020
	MB_ICONWARNING     = 0x00000030
	MB_ICONINFORMATION = 0x00000040
	IDOK               = 1
	IDYES              = 6
	IDNO               = 7
	IDCANCEL           = 2
)

// Window messages.
const (
	WM_CREATE  = 0x0001
	WM_DESTROY = 0x0002
	WM_CLOSE   = 0x0010
	WM_PAINT   = 0x000F
	// Nhóm "chuột/bàn phím/nền" — P9-shell4: mỗi wndProc có FAST PATH cho các message này (không rơi
	// xuống DefWindowProc) vì chúng bắn dồn dập khi người dùng click/kéo và không cần xử lý gì.
	WM_MOUSEMOVE   = 0x0200
	WM_LBUTTONDOWN = 0x0201
	WM_LBUTTONUP   = 0x0202
	WM_RBUTTONDOWN = 0x0204
	WM_RBUTTONUP   = 0x0205
	WM_MOUSEWHEEL  = 0x020A
	WM_SETCURSOR   = 0x0020
	WM_ACTIVATE    = 0x0006
	WM_SETFOCUS    = 0x0007
	WM_KILLFOCUS   = 0x0008
	WM_ERASEBKGND  = 0x0014
	WM_SIZE        = 0x0005
	// P9-shell10: thanh cuộn dọc của màn Cài đặt (nội dung dài hơn cửa sổ).
	WM_VSCROLL          = 0x0115
	WM_MOVE             = 0x0003
	WM_NCHITTEST        = 0x0084
	WM_GETMINMAXINFO    = 0x0024
	WM_WINDOWPOSCHANGED = 0x0047
	// P9-shell7 (B) — NHÓM NON-CLIENT + CHUỘT: ĐÂY là nơi bằng chứng dist-release/logs/goroutines.txt
	// (23:25:13) chỉ ra pump kẹt: 0x00A1 WM_NCLBUTTONDOWN 4760 ms · 0x0112 WM_SYSCOMMAND 4758 ms ·
	// 0x00A0 WM_SETCURSOR 1431 ms. Bản shell4/5 ĐỂ CHÚNG RƠI XUỐNG DefWindowProc ⇒ DefWindowProc tự mở
	// VÒNG LẶP MODAL kéo/dời cửa sổ NGAY TRÊN LUỒNG PUMP (xem win32call.go + startDrag).
	WM_NCMOUSEMOVE       = 0x00A0
	WM_NCLBUTTONDOWN     = 0x00A1
	WM_NCLBUTTONUP       = 0x00A2
	WM_NCLBUTTONDBLCLK   = 0x00A3
	WM_NCRBUTTONUP       = 0x00A5
	WM_NCACTIVATE        = 0x0086
	WM_NCCALCSIZE        = 0x0083
	WM_CANCELMODE        = 0x001F
	WM_CAPTURECHANGED    = 0x0215
	WM_WINDOWPOSCHANGING = 0x0046
	WM_ENTERSIZEMOVE     = 0x0231
	WM_EXITSIZEMOVE      = 0x0232
	WM_MOVING            = 0x0216
	WM_SYSCOMMAND        = 0x0112
	// IME: Windows bắn hai message này cho cửa sổ có ô nhập (thấy thật khi chạy vỏ: msg=0x0282) — chỉ để
	// log đọc được tên thay vì "message khác".
	WM_IME_SETCONTEXT = 0x0281
	WM_IME_NOTIFY     = 0x0282
	// WM_CHAR — test keyinput: mô phỏng GÕ từng ký tự vào ô EDIT (đường bị chặn bởi bề rộng nhìn thấy
	// khi ô thiếu ES_AUTOHSCROLL).
	WM_CHAR            = 0x0102
	WM_COMMAND         = 0x0111
	WM_TIMER           = 0x0113
	WM_SETFONT         = 0x0030
	WM_GETFONT         = 0x0031
	WM_SETTEXT         = 0x000C
	WM_GETTEXT         = 0x000D
	WM_GETTEXTLENGTH   = 0x000E
	WM_CTLCOLORSTATIC  = 0x0138
	WM_CTLCOLOREDIT    = 0x0133
	WM_CTLCOLORBTN     = 0x0135
	WM_CTLCOLORLISTBOX = 0x0134
	// WM_DRAWITEM: cha vẽ nút BS_OWNERDRAW (lparam = *DRAWITEMSTRUCT trên ngăn xếp của cha).
	WM_DRAWITEM = 0x002B
	// P9-shell11 (V1): WM_PRINTCLIENT — Windows gọi khi cần VẼ LẠI nội dung của cửa sổ vào một HDC do
	// NÓ cấp (không phải HDC của màn hình): vòng lặp dời cửa sổ, ảnh thu nhỏ trên taskbar (Aero Peek),
	// AnimateWindow. Trước shell11 vỏ KHÔNG trả lời message này ⇒ mọi đường "chụp lại nội dung" của
	// Windows nhận bitmap TRỐNG (và trong lúc kéo, cửa sổ hiện nội dung cũ/không nội dung đến khi thả).
	//
	// GIÁ TRỊ PHẢI LÀ 0x0318 (WinUser.h: WM_PRINT 0x0317 · WM_PRINTCLIENT 0x0318; docs.microsoft.com/
	// windows/win32/gdi/wm-printclient ghi rõ "WM_PRINTCLIENT is NOT processed by DefWindowProc" ⇒ không
	// có handler thì message này KHÔNG vẽ gì cả). Lượt shell11 đầu tiên đặt 0x0314 — SAI. Hậu quả ĐO ĐƯỢC
	// (probe: subclass GWLP_WNDPROC của cửa sổ thật, gửi từng mã 0x0310..0x0319 qua SendMessageTimeoutW):
	//
	//	· 0x0310, 0x0311, 0x0312, 0x0313, 0x0315, 0x0316, 0x0317, 0x0318, 0x0319 ⇒ tới được proc;
	//	· 0x0314 ⇒ KHÔNG BAO GIỜ tới proc (SendMessage trả 0 ngay, GLE=0, proc đếm 0 lượt): user32 ÂM
	//	  THẦM BỎ message không tồn tại này — không lỗi, không log, không timeout.
	//
	// ⇒ Test gửi 0x0314 "không được trả lời" (đỏ như thể pump chết) và đường WM_PRINTCLIENT THẬT của
	// Windows (0x0318) vẫn rơi xuống DefWindowProc ⇒ tính năng của shell11 CHƯA từng chạy.
	// ĐỪNG đổi số này mà không đối chiếu WinUser.h; có test khoá giá trị ở shell11_test.go.
	WM_PRINTCLIENT = 0x0318
	// WM_PRINT — DefWindowProc xử lý: PRF_CLIENT ⇒ gửi WM_PRINTCLIENT cho chính nó, PRF_CHILDREN ⇒ gửi
	// WM_PRINT tiếp cho từng control con. Test dùng nó để chụp "cả màn" (đúng cách Windows chụp).
	WM_PRINT           = 0x0317
	WM_APP             = 0x8000
	EM_SETSEL          = 0x00B1
	EM_REPLACESEL      = 0x00C2
	EM_LINESCROLL      = 0x00B6
	EM_SCROLLCARET     = 0x00B7
	EM_SETPASSWORDCHAR = 0x00CC
	// WM_PASTE = lệnh DÁN của ô EDIT (Ctrl+V khiến control tự gửi message này) — WinUser.h:
	// WM_CUT 0x0300 · WM_COPY 0x0301 · WM_PASTE 0x0302 · WM_CLEAR 0x0303.
	WM_PASTE = 0x0302
	// CF_UNICODETEXT (SetClipboardData/GetClipboardData) — chỉ TEST keyinput dùng: tự điền clipboard
	// để WM_PASTE dán 0x + 64 hex, xong TRẢ LẠI nội dung cũ.
	CF_UNICODETEXT  = 13
	CB_ADDSTRING    = 0x0143
	CB_SETCURSEL    = 0x014E
	CB_GETCURSEL    = 0x0147
	CB_GETLBTEXT    = 0x0148
	CB_GETLBTEXTLEN = 0x0149
	BM_CLICK        = 0x00F5
	WM_USER         = 0x0400
	// RICH EDIT (P9-shell8b): vùng LOG cần DÒNG MÀU ⇒ dùng "RICHEDIT50W" và đặt màu chữ theo TỪNG dòng.
	// EM_SETCHARFORMAT đặt định dạng cho VÙNG CHỌN (ta luôn đặt caret ở cuối rồi chèn ⇒ đúng dòng mới);
	// EM_SETBKGNDCOLOR đặt nền tối ấm; EM_GETCHARFORMAT để TEST đọc LẠI màu từng dòng (bằng chứng).
	EM_SETCHARFORMAT = 0x0444
	EM_GETCHARFORMAT = 0x043A
	EM_SETBKGNDCOLOR = 0x0443
	// EM_EXGETSEL/EM_EXSETSEL/EM_EXLIMITTEXT = WM_USER+52/55/53 — ĐÚNG giá trị của rich edit.
	// (Lần đầu tôi ghi EM_EXLIMITTEXT = 0x0455 ⇒ SAI: 0x455 = WM_USER+85, không phải lệnh này; rich edit bỏ
	// qua lệnh lạ nên lỗi im lặng. Mọi mã ở đây phải suy từ WM_USER = 0x400.)
	EM_EXGETSEL    = 0x0434
	EM_EXLIMITTEXT = 0x0435
	EM_EXSETSEL    = 0x0437
	SCF_SELECTION  = 0x0001
	CFM_COLOR      = 0x40000000
	// GTL_NUMCHARS = số KÝ TỰ (không phải byte) khi hỏi độ dài văn bản rich edit.
	GTL_NUMCHARS = 0x00000008
)

// mouse_event (TEST kéo cửa sổ bằng CHUỘT THẬT — P9-shell8b): chỉ dùng trong test, không dùng trong vỏ.
const (
	MOUSEEVENTF_MOVE     = 0x0001
	MOUSEEVENTF_LEFTDOWN = 0x0002
	MOUSEEVENTF_LEFTUP   = 0x0004
	MOUSEEVENTF_ABSOLUTE = 0x8000
)

// Notification code của EDIT trong WM_COMMAND (HIWORD wparam).
const (
	EN_CHANGE = 0x0300 // nội dung ô nhập đổi (MỖI phím) — handler phải BỎ QUA ngay, không I/O
	EN_UPDATE = 0x0400 // sắp vẽ lại nội dung — bỏ qua như EN_CHANGE
)

// Color / font.
const (
	COLOR_WINDOW     = 5
	COLOR_BTNFACE    = 15
	TRANSPARENT      = 1
	OPAQUE           = 2
	FW_NORMAL        = 400
	FW_SEMIBOLD      = 600 // CreateFontW: dùng cho "Segoe UI Semibold" 10 pt (tiêu đề nhóm)
	FW_BOLD          = 700
	DEFAULT_CHARSET  = 1
	DEFAULT_GUI_FONT = 17
)

// DrawItem (owner-draw button) — P9-shell6.
const (
	ODS_SELECTED = 0x0001 // đang bấm
	ODS_FOCUS    = 0x0010 // có focus bàn phím
	ODS_DISABLED = 0x0004 // bị EnableWindow(FALSE)
)

// DrawTextW format.
const (
	DT_LEFT       = 0x00000000
	DT_CENTER     = 0x00000001
	DT_RIGHT      = 0x00000002
	DT_VCENTER    = 0x00000004
	DT_SINGLELINE = 0x00000020
	DT_NOPREFIX   = 0x00000800 // '&' là ký tự thường (nhãn nút không có accelerator)
)

// P9-shell7 (B) — hit test của vùng phi-khách (WM_NCHITTEST/HT*) + SC_* của WM_SYSCOMMAND.
// HTCLIENT=1: chuột TRONG vùng khách. HTCAPTION=2: thanh tiêu đề — chính mã này từng làm pump kẹt
// (WM_NCLBUTTONDOWN ⇒ DefWindowProc ⇒ vòng modal kéo cửa sổ).
const (
	HTNOWHERE     = 0
	HTCLIENT      = 1
	HTCAPTION     = 2
	HTSYSMENU     = 3
	HTMINBUTTON   = 8
	HTMAXBUTTON   = 9
	HTLEFT        = 10
	HTRIGHT       = 11
	HTTOP         = 12
	HTTOPLEFT     = 13
	HTTOPRIGHT    = 14
	HTBOTTOM      = 15
	HTBOTTOMLEFT  = 16
	HTBOTTOMRIGHT = 17
	HTBORDER      = 18
	SC_MASK       = 0xFFF0
	SC_SIZE       = 0xF000
	SC_MOVE       = 0xF010
	SC_MINIMIZE   = 0xF020
	SC_MAXIMIZE   = 0xF030
	SC_CLOSE      = 0xF060
	SC_RESTORE    = 0xF120
)

// SendMessageTimeoutW (chỉ cần cho TEST/giám sát: gửi có hạn định, không bao giờ chờ vô hạn).
const (
	SMTO_NORMAL      = 0x0000
	SMTO_BLOCK       = 0x0001
	SMTO_ABORTIFHUNG = 0x0002
)

// WM_PRINT: các cờ PRF_* trong wparam (đúng giá trị của winuser.h).
//
// PRF_CLIENT ⇒ DefWindowProc gửi WM_PRINTCLIENT cho chính cửa sổ (phần vỏ tự vẽ: nền + thẻ bo góc).
// PRF_CHILDREN ⇒ gửi WM_PRINT tiếp cho từng control con (nhờ vậy ảnh chụp có cả ô nhập/nút) — đây là
// đường để test kiểm "toàn màn" mà KHÔNG tự vẽ lại giao diện.
const (
	PRF_CHECKVISIBLE = 0x00000001
	PRF_NONCLIENT    = 0x00000002
	PRF_CLIENT       = 0x00000004
	PRF_ERASEBKGND   = 0x00000008
	PRF_CHILDREN     = 0x00000010
	PRF_OWNED        = 0x00000020
)

// GCLP_HBRBACKGROUND = -10 (chỉ số cho GetClassLongPtrW/SetClassLongPtrW): cọ nền của LỚP cửa sổ.
// P9-shell11: vỏ đăng ký lớp với cọ nền NULL (nền do WM_ERASEBKGND + WM_PAINT tự vẽ) — test đọc lại
// chỉ số này để khẳng định Windows KHÔNG còn đường tự tô nền bằng màu hệ thống.
const GCLP_HBRBACKGROUND = ^uintptr(9) // -10 Ở DẠNG 64 BIT (0xFFFFFFFFFFFFFFF6)

// CreateDIBSection: DIB_RGB_COLORS + BI_RGB (bitmap 32 bpp, con trỏ pixel đọc trực tiếp được).
const (
	DIB_RGB_COLORS = 0
	BI_RGB         = 0
)

// SetWindowPos.
const (
	SWP_NOSIZE     = 0x0001
	SWP_NOMOVE     = 0x0002
	SWP_NOZORDER   = 0x0004
	SWP_NOACTIVATE = 0x0010
	SWP_SHOWWINDOW = 0x0040
)

// WM_SIZE: mã trong wParam (SIZE_RESTORED = đang chạy bình thường) + WM_VSCROLL/thanh cuộn (P9-shell10).
const (
	SIZE_RESTORED  = 0
	SIZE_MINIMIZED = 1
	SIZE_MAXIMIZED = 2
	// Thanh cuộn nào (SetScrollInfo) — 0 = ngang, 1 = dọc.
	SB_HORZ = 0
	SB_VERT = 1
	// SB_* — mã thanh cuộn gửi trong LOWORD(wParam) của WM_VSCROLL.
	SB_LINEUP        = 0
	SB_LINEDOWN      = 1
	SB_PAGEUP        = 2
	SB_PAGEDOWN      = 3
	SB_THUMBPOSITION = 4
	SB_THUMBTRACK    = 5
	SB_TOP           = 6
	SB_BOTTOM        = 7
	SB_ENDSCROLL     = 8
	// SIF_* — mặt nạ của SCROLLINFO (SetScrollInfo). SIF_DISABLENOSCROLL: giữ thanh cuộn LUÔN hiện
	// (thay vì ẩn đi khi nội dung vừa khung) ⇒ bề rộng vùng khách không nhảy giữa hai trạng thái.
	SIF_RANGE           = 0x0001
	SIF_PAGE            = 0x0002
	SIF_POS             = 0x0004
	SIF_DISABLENOSCROLL = 0x0008
	SIF_ALL             = SIF_RANGE | SIF_PAGE | SIF_POS
)

// SPI_GETWORKAREA — SystemParametersInfo: vùng LÀM VIỆC của màn hình chính (đã trừ taskbar).
const SPI_GETWORKAREA = 0x0030

// DwmSetWindowAttribute — thanh tiêu đề TỐI (P9-shell7).
//
// Vì sao HAI mã: Windows 10 build 17763..19041 dùng 19, các bản sau dùng 20; API trả LỖI (không crash) với
// mã không hỗ trợ ⇒ thử 20 trước, hỏng thì thử 19. Cả hai hỏng (không có DWM/bản Windows quá cũ) thì cửa sổ
// giữ tiêu đề theo hệ thống — không phải lỗi chặn.
const (
	DWMWA_USE_IMMERSIVE_DARK_MODE     = 20
	DWMWA_USE_IMMERSIVE_DARK_MODE_OLD = 19
)

// MkLParam đóng gói hai giá trị 16 bit vào lparam (toạ độ/hit-test của message chuột).
// KHÔNG tự viết lại phép dịch bit ở nơi gọi: vỏ từng sai lệch vì lparam khác nhau giữa các message
// (WM_NCLBUTTONDOWN: LOWORD = hit test; WM_NCHITTEST: LOWORD = x theo toạ độ màn hình…).
func MkLParam(lo, hi int) uintptr {
	return uintptr(uint16(lo)) | uintptr(uint16(hi))<<16
}

// LoWord/HiWord tách hai nửa 16 bit của wparam/lparam (đọc dấu cho toạ độ bằng Int16Lo/Int16Hi).
func LoWord(v uintptr) int  { return int(uint16(v & 0xFFFF)) }
func HiWord(v uintptr) int  { return int(uint16((v >> 16) & 0xFFFF)) }
func Int16Lo(v uintptr) int { return int(int16(uint16(v & 0xFFFF))) }

// DRAWITEMSTRUCT là cấu trúc cha nhận qua WM_DRAWITEM (lparam) khi control có BS_OWNERDRAW.
//
// BỐ CỤC 64 bit (không được đoán — có test `TestDrawItemStructLayout` khẳng định offset/size):
// 5×UINT (20 byte) → 4 byte đệm cho canh 8 → HWND/HWND-item/HDC (8+8) → RECT (16) → ULONG_PTR (8).
type DRAWITEMSTRUCT struct {
	CtlType    uint32
	CtlID      uint32
	ItemID     uint32
	ItemAction uint32
	ItemState  uint32
	_          uint32 // đệm canh 8 byte cho HwndItem trên Win64
	HwndItem   uintptr
	HDC        uintptr
	RcItem     RECT
	ItemData   uintptr
}

// MINMAXINFO — tham số của WM_GETMINMAXINFO (lparam của message trỏ vào struct này).
//
// BỐ CỤC 64 bit (5 điểm POINT = 40 byte): Reserved(8) → MaxSize(8) → MaxPosition(8) → MinTrackSize(8) →
// MaxTrackSize(8). Windows ĐIỀN sẵn giá trị mặc định rồi mới gửi ⇒ chỉ được GHI ĐÈ trường mình cần.
// P9-shell10: đặt PtMinTrackSize để cửa sổ không bị co tới mức bố cục vỡ (VIỆC L1/L2).
type MINMAXINFO struct {
	PtReserved     POINT
	PtMaxSize      POINT
	PtMaxPosition  POINT
	PtMinTrackSize POINT
	PtMaxTrackSize POINT
}

// SCROLLINFO — tham số của SetScrollInfo (thanh cuộn dọc của màn Cài đặt, P9-shell10).
// Bố cục: UINT cbSize(4) · UINT fMask(4) · int nMin(4) · int nMax(4) · UINT nPage(4) · int nPos(4) · int nTrackPos(4).
type SCROLLINFO struct {
	CbSize    uint32
	FMask     uint32
	NMin      int32
	NMax      int32
	NPage     uint32
	NPos      int32
	NTrackPos int32
}

// BITMAPINFOHEADER — tham số của CreateDIBSection (P9-shell11: bitmap 32 bpp có CON TRỎ PIXEL, nhờ vậy
// test đọc được từng pixel của ảnh chụp WM_PRINT mà không cần GetDIBits thêm một vòng sao chép).
//
// BỐ CỤC (40 byte, mọi trường 4 byte ⇒ không có đệm): biSize · biWidth · biHeight · biPlanes(2)+biBitCount(2)
// · biCompression · biSizeImage · biXPelsPerMeter · biYPelsPerMeter · biClrUsed · biClrImportant.
// biHeight ÂM = bitmap TOP-DOWN ⇒ pixel[y*w+x] đọc thẳng theo thứ tự hàng, không phải lật ảnh.
type BITMAPINFOHEADER struct {
	BiSize          uint32
	BiWidth         int32
	BiHeight        int32
	BiPlanes        uint16
	BiBitCount      uint16
	BiCompression   uint32
	BiSizeImage     uint32
	BiXPelsPerMeter int32
	BiYPelsPerMeter int32
	BiClrUsed       uint32
	BiClrImportant  uint32
}

// BITMAPINFO = BITMAPINFOHEADER + bảng màu (BI_RGB 32 bpp không dùng bảng màu, nhưng API vẫn đọc struct
// theo kích thước khai báo nên phải CÓ chỗ cho ít nhất một RGBQUAD).
type BITMAPINFO struct {
	BmiHeader BITMAPINFOHEADER
	BmiColors [4]byte
}

// DPI.
const (
	SM_CXSCREEN = 0
	SM_CYSCREEN = 1
)

// Tiến trình.
const (
	CREATE_NO_WINDOW                   = 0x08000000
	CREATE_NEW_PROCESS_GROUP           = 0x00000200
	PROCESS_TERMINATE                  = 0x0001
	PROCESS_SET_QUOTA                  = 0x0100
	PROCESS_QUERY_INFORMATION          = 0x0400
	JobObjectExtendedLimitInformation  = 9
	JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE = 0x00002000
)

// ShellExecuteW.
const (
	SW_SHOWNORMAL_SHELL = 1
)

// HÀM TIỆN DỤNG

// UTF16 trả con trỏ UTF-16 của chuỗi (dùng ngay trong lời gọi, không lưu lâu dài).
func UTF16(s string) *uint16 {
	p, err := syscall.UTF16PtrFromString(s)
	if err != nil {
		// Chuỗi chứa NUL: cắt tại NUL thay vì panic (không có bí mật nào đi qua đường này).
		clean := make([]rune, 0, len(s))
		for _, r := range s {
			if r == 0 {
				break
			}
			clean = append(clean, r)
		}
		p, _ = syscall.UTF16PtrFromString(string(clean))
	}
	return p
}

// Ptr đổi con trỏ thành uintptr cho LazyProc.Call.
func Ptr(p unsafe.Pointer) uintptr { return uintptr(p) }

// ModuleHandle trả handle của chính tiến trình.
func ModuleHandle() uintptr {
	h, _, _ := GetModuleHandleW.Call(0)
	return h
}

// Redraw yêu cầu vẽ lại control (dùng để đổi màu đèn).
func Redraw(hwnd uintptr) {
	// InvalidateRect(hwnd, nil, TRUE) — đưa vào đây để khỏi khai báo thêm proc ở tầng UI.
	proc := User32.NewProc("InvalidateRect")
	proc.Call(hwnd, 0, 1)
}

// FillClientRect xoá vùng khách của hwnd bằng cọ brush TRÊN DC hdc (P9-shell4).
//
// Vì sao cần: WM_ERASEBKGND bắn ra cho mọi lần vẽ lại; để nó rơi xuống DefWindowProc là một vòng
// USER32 thừa trên luồng pump (và là message không có fast path, xem ui.go). Ở đây tự xoá nền với
// ĐÚNG cọ mặt rồi trả 1 = "đã xoá" — rẻ (GetClientRect + FillRect) và không để lại vệt cũ.
func FillClientRect(hdc, hwnd, brush uintptr) {
	if hdc == 0 || hwnd == 0 || brush == 0 {
		return
	}
	var rc RECT
	GetClientRect.Call(hwnd, Ptr(unsafe.Pointer(&rc)))
	FillRect.Call(hdc, Ptr(unsafe.Pointer(&rc)), brush)
}

// ScreenSize trả kích thước màn hình chính (để canh cửa sổ không tràn ra ngoài).
func ScreenSize() (int, int) {
	w, _, _ := GetSystemMetrics.Call(SM_CXSCREEN)
	h, _, _ := GetSystemMetrics.Call(SM_CYSCREEN)
	return int(w), int(h)
}

// WorkAreaRect trả VÙNG LÀM VIỆC của màn hình chính (SystemParametersInfo/SPI_GETWORKAREA) — tức phần
// màn hình THẬT SỰ dùng được, đã trừ taskbar và các appbar.
//
// P9-shell10 (VIỆC L1): đây là số ĐÚNG để cap kích thước khởi tạo. GetSystemMetrics(SM_CYSCREEN) cho 768
// còn vùng làm việc chỉ 738 (taskbar 30 px) — dùng nhầm số đầu là vẫn tràn xuống dưới taskbar.
// API hỏng (hiếm: không có desktop tương tác) ⇒ lùi về toàn màn hình, KHÔNG trả vùng rỗng (rỗng ⇒ mọi
// cửa sổ bị cap về 0 px).
func WorkAreaRect() RECT {
	var rc RECT
	if r, _, _ := SystemParametersInfoW.Call(SPI_GETWORKAREA, 0, Ptr(unsafe.Pointer(&rc)), 0); r == 0 {
		w, h := ScreenSize()
		return RECT{Right: int32(w), Bottom: int32(h)}
	}
	if rc.Right <= rc.Left || rc.Bottom <= rc.Top {
		w, h := ScreenSize()
		return RECT{Right: int32(w), Bottom: int32(h)}
	}
	return rc
}

// WorkArea trả (rộng, cao) vùng làm việc — dạng tiện dụng cho tính kích thước cửa sổ.
func WorkArea() (int, int) {
	rc := WorkAreaRect()
	return int(rc.Right - rc.Left), int(rc.Bottom - rc.Top)
}
