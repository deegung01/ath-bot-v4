package ui

// win32call.go — (P9-shell7 · VIỆC B) ĐO TỪNG LỆNH Win32 đi qua luồng PUMP, kèm TÊN, để báo cáo chẩn đoán
// nói được "pump kẹt Ở LỆNH NÀO" chứ không chỉ "kẹt ở message nào".
//
// VÌ SAO CẦN (bằng chứng dist-release/logs/goroutines.txt 23:25:13): bản shell5 báo được
//   "message ĐANG chạy: cửa sổ chính msg=0x00A0 … đã chạy 1431 ms"
//   "1. chính msg=0x00A1 message khác 4760 ms · 2. chính msg=0x0112 message khác 4758 ms"
// và stack goroutine 1:
//   syscall.SyscallN → syscall.(*LazyProc).Call → ui.(*App).Run (ui.go:518 = DispatchMessageW)
// Tức là: BIẾT message, KHÔNG BIẾT lệnh Win32 nào đang chạy ⇒ không thể phân biệt "DefWindowProc tự mở vòng
// lặp modal" với "SendMessage chéo luồng" hay "chờ handle tiến trình con". Từ nay mỗi lời gọi đi qua
// `a.win32(...)` để lại: (id lệnh, thời điểm bắt đầu) trong hai atomic + bảng "lệnh chậm" cho `dumpDiag`.
//
// CHI PHÍ: hai `atomic.Int32/Int64` cho mỗi lệnh (không cấp phát, bảng tên < 256 phần tử nên boxing không
// sinh rác) — đo được: bão 1000 message vẫn < 100 ms/message (xem TestShell7MouseStormUnder100ms).
//
// CỜ `ARGX_SHELL_DIAG`: bật ghi log MỌI lệnh vượt `diagCallWarn` (mặc định 20 ms). Không bật cờ ⇒ chỉ ghi
// lệnh vượt `slowCallWarn` (100 ms) — vì đó là mức đã đủ làm cửa sổ "Not Responding" nếu lặp lại.

import (
	"fmt"
	"os"
	"sort"
	"syscall"
	"time"

	"athshell/internal/winapi"
)

const (
	// slowCallWarn: một lệnh Win32 chạy lâu hơn mức này bị ghi log + vào bảng "lệnh chậm" (LUÔN ghi).
	slowCallWarn = 100 * time.Millisecond
	// diagCallWarn: ngưỡng ghi log khi bật ARGX_SHELL_DIAG (soi kỹ đường chuột/non-client).
	diagCallWarn = 20 * time.Millisecond
	// callStatKeep: số lệnh chậm nhất giữ lại cho báo cáo chẩn đoán.
	callStatKeep = 60
)

// BẢNG TÊN lệnh — index 0 = "không có lệnh nào đang chạy" (pump đang giữa hai lời gọi).
// Giữ < 256 phần tử để `atomic.Value`/interface boxing của chỉ số không cấp phát.
const (
	callNone = iota
	callDefWindowProc
	callSendMessageW
	callSetWindowTextW
	callGetWindowTextW
	callLoadCursorW
	callSetCursor
	callGetCursorPos
	callGetWindowRect
	callSetWindowPos
	callSetCapture
	callReleaseCapture
	callSetForegroundWindow
	callShowWindow
	callFillRect
	callFrameRect
	callDrawTextW
	callCreateWindowExW
	callShellExecuteW
	callMessageBoxW
	callSetTimer
	callKillTimer
	callEnableWindow
	callInvalidateRect
	callSelectObject
	callDwmSetWindowAttribute
	// P9-shell8b: vẽ thẻ bo góc + vùng log rich edit + đo đường kéo bằng chuột thật (test).
	callBeginPaint
	callEndPaint
	callRoundRect
	callSetCursorPos
)

var win32CallNames = [...]string{
	"(không có lệnh Win32 nào đang chạy)",
	"DefWindowProcW",
	"SendMessageW",
	"SetWindowTextW",
	"GetWindowTextW",
	"LoadCursorW",
	"SetCursor",
	"GetCursorPos",
	"GetWindowRect",
	"SetWindowPos",
	"SetCapture",
	"ReleaseCapture",
	"SetForegroundWindow",
	"ShowWindow",
	"FillRect",
	"FrameRect",
	"DrawTextW",
	"CreateWindowExW",
	"ShellExecuteW",
	"MessageBoxW",
	"SetTimer",
	"KillTimer",
	"EnableWindow",
	"InvalidateRect",
	"SelectObject",
	"DwmSetWindowAttribute",
	"BeginPaint",
	"EndPaint",
	"RoundRect",
	"SetCursorPos",
}

// slowCall là một lệnh Win32 đã chạy LÂU (giữ cho báo cáo chẩn đoán).
type slowCall struct {
	id   int
	dur  time.Duration
	msg  uint32 // message đang xử lý lúc gọi (0 = ngoài message)
	win  string
	when time.Time
}

// Bảng đếm — BẰNG CHỨNG cho test + log: đường non-client/chuột KHÔNG còn gọi DefWindowProc cho các mã đã
// bị cắt (WM_NCLBUTTONDOWN/SC_MOVE), và vòng lặp modal (WM_ENTERSIZEMOVE) KHÔNG bao giờ chạy nữa.
func (a *App) defProcCalls() int32     { return a.defProcCount.Load() }
func (a *App) defProcNonClient() int32 { return a.defProcNC.Load() }

// CallCounters là ảnh chụp các bộ đếm đường kéo cửa sổ + đường chuột/non-client (dùng trong test + log).
type CallCounters struct {
	DefProcCalls      int32
	DefProcNonClient  int32
	WinDragPosts      int32 // số lượt vỏ NẠP LẠI WM_NCLBUTTONDOWN/HTCAPTION (đường chuẩn của Windows)
	WinDragHanded     int32 // số lượt đã chuyển xuống DefWindowProc ⇒ WINDOWS tự kéo cửa sổ
	EnterSizeMoveSeen int32 // Windows ĐÃ vào vòng lặp dời cửa sổ (BẰNG CHỨNG kéo thật, không còn là lỗi)
	SetCursorHandled  int32 // WM_SETCURSOR tự xử lý (không hỏi DefWindowProc)
	SlowCalls         int
}

// Counters trả ảnh chụp các bộ đếm đường kéo/chuột.
func (a *App) Counters() CallCounters {
	a.callStatMu.Lock()
	slow := len(a.slowCalls)
	a.callStatMu.Unlock()
	return CallCounters{
		DefProcCalls:      a.defProcCount.Load(),
		DefProcNonClient:  a.defProcNC.Load(),
		WinDragPosts:      a.winDragPosts.Load(),
		WinDragHanded:     a.winDragHanded.Load(),
		EnterSizeMoveSeen: a.enterSizeMoveSeen.Load(),
		SetCursorHandled:  a.setCursorHandled.Load(),
		SlowCalls:         slow,
	}
}

// win32 chạy MỘT lời gọi Win32 có ĐO + GHI TÊN. Trả nguyên giá trị trả về của lời gọi.
//
// LUẬT SẠCH: hàm này không giữ mutex nào khi gọi log (bảng lệnh chậm dùng mutex riêng, nhả trước khi log
// — cùng luật với `recordSlowMsg` của diag.go, có test tĩnh lock_test.go canh).
func (a *App) win32(id int, fn func() uintptr) uintptr {
	a.callID.Store(int32(id))
	a.callAt.Store(time.Now().UnixNano())
	t0 := time.Now()
	r := fn()
	d := time.Since(t0)
	a.callID.Store(callNone)
	if d >= slowCallWarn || (a.diagOn && d >= diagCallWarn) {
		a.recordSlowCall(id, d)
	}
	return r
}

// callProc đo MỘT lời gọi Win32 theo proc + nhãn (dùng cho các lệnh đường chuột/non-client và các lệnh có
// khả năng chặn: SetWindowPos/GetWindowRect/SetCapture/SetCursor/LoadCursorW/ShellExecuteW…).
func (a *App) callProc(p *syscall.LazyProc, id int, args ...uintptr) uintptr {
	return a.win32(id, func() uintptr {
		r, _, _ := p.Call(args...)
		return r
	})
}

// recordSlowCall ghi một lệnh Win32 chậm vào bảng (bộ nhớ) rồi log — log SAU khi nhả mutex.
func (a *App) recordSlowCall(id int, d time.Duration) {
	info, _ := a.currentMsgNow()
	name := win32CallName(id)
	sc := slowCall{id: id, dur: d, msg: info.msg, win: info.win, when: time.Now()}
	a.callStatMu.Lock()
	a.slowCalls = append(a.slowCalls, sc)
	if len(a.slowCalls) > callStatKeep {
		sort.Slice(a.slowCalls, func(i, j int) bool { return a.slowCalls[i].dur > a.slowCalls[j].dur })
		a.slowCalls = a.slowCalls[:callStatKeep]
	}
	a.callStatMu.Unlock()
	// Nói RÕ ngưỡng nào đã kích hoạt dòng log này: 100 ms là "LUÔN ghi" (mức đủ làm cửa sổ Not Responding nếu
	// lặp lại), 20 ms chỉ ghi khi bật ARGX_SHELL_DIAG. Không nói rõ ⇒ người đọc log tưởng mọi dòng đều là
	// lệnh > 100 ms (đã xảy ra thật ở lượt smoke đầu tiên: WM_SETFOCUS 30 ms bị đọc thành "chậm 100 ms").
	trigger := fmt.Sprintf("ngưỡng LUÔN-GHI %d ms", slowCallWarn.Milliseconds())
	if d < slowCallWarn {
		trigger = fmt.Sprintf("ngưỡng DIAG %d ms (chỉ ghi vì ARGX_SHELL_DIAG đang bật)", diagCallWarn.Milliseconds())
	}
	a.logToFile(fmt.Sprintf("%s LỆNH Win32 CHẬM: %s chạy %d ms (cửa sổ %s msg=%#04x; %s)",
		ts(), name, d.Milliseconds(), info.win, info.msg, trigger))
}

// slowCallsSnapshot trả bản sao bảng lệnh chậm, lâu nhất trước.
func (a *App) slowCallsSnapshot() []slowCall {
	a.callStatMu.Lock()
	out := append([]slowCall{}, a.slowCalls...)
	a.callStatMu.Unlock()
	sort.Slice(out, func(i, j int) bool { return out[i].dur > out[j].dur })
	return out
}

// win32CallName trả tên đọc được của một chỉ số lệnh (an toàn với chỉ số lạ).
func win32CallName(id int) string {
	if id >= 0 && id < len(win32CallNames) {
		return win32CallNames[id]
	}
	return fmt.Sprintf("lệnh#%d", id)
}

// currentWin32Call trả TÊN + thời lượng của lệnh Win32 đang chạy trên pump (dùng cho dumpDiag/guard).
func (a *App) currentWin32Call() (string, time.Duration, bool) {
	id := int(a.callID.Load())
	if id == callNone {
		return "", 0, false
	}
	at := a.callAt.Load()
	if at == 0 {
		return win32CallName(id), 0, true
	}
	return win32CallName(id), time.Since(time.Unix(0, at)), true
}

// defProc là ĐƯỜNG DUY NHẤT gọi DefWindowProcW trong vỏ (có ĐO + ĐẾM).
//
// Vì sao gom về một chỗ: DefWindowProcW của nhóm non-client LÀ NƠI CHỨA vòng lặp modal kéo/dời cửa sổ
// (đã đo 4760 ms/lượt kéo). Muốn chứng minh "không còn đường nào vào đó cho các message đã cắt" thì phải
// có đúng một cửa để đếm (test tiêm stub vào `a.defProcFn` và khẳng định không bị gọi).
//
// `a.defProcFn` là SEAM cho test (mặc định = winapi.DefWindowProcW.Call) — đây là cách duy nhất kiểm chứng
// được "message đã cắt KHÔNG rơi xuống DefWindowProc" mà không cần cửa sổ thật bị kẹt.
func (a *App) defProc(hwnd uintptr, msg uint32, wparam, lparam uintptr) uintptr {
	a.defProcCount.Add(1)
	if isNonClientMsg(msg) {
		a.defProcNC.Add(1)
	}
	return a.win32(callDefWindowProc, func() uintptr {
		return a.defProcFn(hwnd, msg, wparam, lparam)
	})
}

// isNonClientMsg nhận diện nhóm message vùng PHI-KHÁCH (nơi vòng lặp modal sống).
func isNonClientMsg(msg uint32) bool {
	switch msg {
	case winapi.WM_NCMOUSEMOVE, winapi.WM_NCLBUTTONDOWN, winapi.WM_NCLBUTTONUP, winapi.WM_NCLBUTTONDBLCLK,
		winapi.WM_NCRBUTTONUP, winapi.WM_NCACTIVATE, winapi.WM_NCCALCSIZE, winapi.WM_NCHITTEST,
		winapi.WM_SYSCOMMAND, winapi.WM_SETCURSOR, winapi.WM_ENTERSIZEMOVE, winapi.WM_EXITSIZEMOVE,
		winapi.WM_MOVING, winapi.WM_WINDOWPOSCHANGING:
		return true
	}
	return false
}

// diagCallsOn: ARGX_SHELL_DIAG được đặt (bất kỳ giá trị) ⇒ ghi log chi tiết từng lệnh chậm > 20 ms.
func diagCallsOn() bool { return os.Getenv("ARGX_SHELL_DIAG") != "" }
