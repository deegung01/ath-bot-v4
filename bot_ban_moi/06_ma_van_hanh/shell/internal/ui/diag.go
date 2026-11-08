package ui

// diag.go — (D2) "máy ghi hình" cho luồng pump ở MỨC MESSAGE + nút "Chẩn đoán".
//
// Vì sao cần (BRIEF shell4): lần trước `logs/shell.log` im lặng trong khi cửa sổ "Not Responding", vì
// pumpGuard (guard.go) chỉ biết TÊN HANDLER có `guardRun` và chỉ ARM sau phản hồi ĐẦU TIÊN ⇒ mọi kẹt
// trong lúc tạo cửa sổ/control, hoặc trong nhánh `DefWindowProc` (WM_LBUTTON*/WM_ACTIVATE/
// WM_ERASEBKGND/mouse) đều KHÔNG để lại dấu vết nào. Ở đây bù đúng ba lỗ đó:
//
//   - `App.currentMsg` là một atomic ghi ở ENTRY của MỌI wndProc (cả hai cửa sổ) và ở mọi GIAI ĐOẠN
//     không có message (CreateWindow/createControls/show của màn cài đặt) ⇒ goroutine guard đọc được
//     tên thủ phạm NGAY CẢ KHI pump đang kẹt bên trong một lời gọi syscall.
//   - đo thời lượng TỪNG message: > `slowMsgWarn` (1 s) ⇒ ghi log kèm cửa sổ + mã/loại message +
//     tên handler + số ms. Không phụ thuộc guard goroutine ⇒ kẹt xong mới trả về vẫn có bằng chứng.
//   - `slowMsgs`: top-100 message chậm nhất (bộ nhớ thuần) để nút "Chẩn đoán" dump ra
//     `logs/goroutines.txt` cùng goroutine stacks — user bắt thủ phạm TẠI CHỖ, không cần chạy lại test.
//
// LUẬT SẠCH: `recordSlowMsg` chỉ chạm BỘ NHỚ dưới khoá (không wake/log/enqueue khi đang giữ mutex) —
// có test tĩnh lock_test.go cấm vi phạm.

import (
	"fmt"
	"os"
	"path/filepath"
	"runtime"
	"sort"
	"strings"
	"time"

	"athshell/internal/winapi"
)

const (
	// slowMsgWarn: một message chạy trên pump lâu hơn mức này bị ghi log CẢNH BÁO (kèm msg + thời lượng).
	// Ngưỡng 1 s theo yêu cầu brief; Windows chỉ tuyên bố "Not Responding" sau ~5 s nên 1 s là mức
	// "bắt đầu có mùi" — còn kịp thấy trước khi cửa sổ đứng hẳn.
	slowMsgWarn = time.Second
	// msgStatKeep: số message chậm nhất giữ lại cho báo cáo chẩn đoán (brief: top-100).
	msgStatKeep = 100
)

// msgInfo là MESSAGE (hoặc GIAI ĐOẠN) đang chạy trên luồng pump. Ghi từ pump, đọc từ goroutine guard
// và từ nút "Chẩn đoán" ⇒ atomic.Value (không phải con trỏ chia sẻ mutable).
type msgInfo struct {
	win   string // "chính" | "cài đặt"
	msg   uint32 // mã message (0 = giai đoạn không phải message, vd CreateWindow)
	name  string // tên đọc được (msgName / tên giai đoạn)
	extra string // chi tiết: tên handler có guardRun, vd "WM_COMMAND onSave(Lưu .env)"
	at    time.Time
}

// slowMsg là một message đã chạy LÂU, giữ lại cho báo cáo chẩn đoán (bộ nhớ thuần).
type slowMsg struct {
	win   string
	msg   uint32
	name  string
	extra string
	dur   time.Duration
	when  time.Time
}

// ts trả mốc thời gian dạng dùng trong shell.log (một chỗ duy nhất cho các dòng log mới của P9-shell4).
func ts() string { return time.Now().Format("2006-01-02 15:04:05.000") }

// msgLabel mô tả một msgInfo trên một dòng: "msg=0x0201 WM_LBUTTONDOWN handler=…".
func msgLabel(info msgInfo) string {
	s := fmt.Sprintf("msg=0x%04X %s", info.msg, info.name)
	if info.extra != "" {
		s += " handler=" + info.extra
	}
	return s
}

// setCurrentMsg ghi message đang chạy — GỌI Ở DÒNG ĐẦU của mọi wndProc (cả 2 cửa sổ). Trả về bản ghi để
// hàm gọi truyền lại cho msgDone lúc thoát (không đọc lại atomic — rẻ hơn và không bị ghi đè bởi
// message lồng qua modal loop của MessageBox).
func (a *App) setCurrentMsg(win string, msg uint32) msgInfo {
	info := msgInfo{win: win, msg: msg, name: msgName(msg), at: time.Now()}
	a.currentMsg.Store(info)
	// Xoá ghi nhớ handler-chậm của message TRƯỚC: mỗi message chỉ được gắn tên handler của chính nó.
	a.lastSlowHandler.Store("")
	return info
}

// markPhase ghi một GIAI ĐOẠN chạy trên pump mà KHÔNG có message nào đang dispatch (tạo cửa sổ/control,
// mở màn cài đặt trước khi có message loop). Không có nó thì kẹt trước lúc arm guard là im lặng.
func (a *App) markPhase(win, phase string) {
	a.currentMsg.Store(msgInfo{win: win, msg: 0, name: phase, at: time.Now()})
}

// setCurrentExtra ghi thêm tên handler đang chạy (do guardRun gọi) vào message hiện hành, GIỮ NGUYÊN
// cửa sổ/message/thời điểm bắt đầu ⇒ thời lượng báo cáo vẫn là của CẢ message, không phải của handler.
func (a *App) setCurrentExtra(extra string) {
	if info, ok := a.currentMsg.Load().(msgInfo); ok {
		info.extra = extra
		a.currentMsg.Store(info)
	}
}

// currentMsgNow đọc message đang chạy trên pump (goroutine guard dùng khi báo "PUMP BLOCKED").
func (a *App) currentMsgNow() (msgInfo, bool) {
	info, ok := a.currentMsg.Load().(msgInfo)
	return info, ok
}

// msgDone gọi ở ĐUÔI mọi wndProc: message nào chạy > slowMsgWarn (1 s) thì ghi log kèm tên + thời lượng.
// Đây là đường "log MỌI stall >1 s" của brief — phủ cả nhánh DefWindowProc và cả message không có guardRun.
func (a *App) msgDone(info msgInfo, d time.Duration) {
	if info.name == "" {
		info.name = msgName(info.msg)
	}
	// handler có guardRun vừa chạy > 1 s: gắn tên vào dòng log của chính message này (guardRun đã trả về
	// trước khi defer của wndProc chạy nên info.extra chụp lúc vào message là rỗng).
	if info.extra == "" {
		if h, ok := a.lastSlowHandler.Load().(string); ok && h != "" {
			info.extra = h
			a.lastSlowHandler.Store("")
		}
	}
	if d <= slowMsgWarn {
		return
	}
	a.recordSlowMsg(info, d)
	a.logToFile(fmt.Sprintf("%s CẢNH BÁO PUMP CHẬM: cửa sổ %s %s chạy %d ms (> %d ms) — nếu cửa sổ Not Responding thì ĐÂY là thủ phạm; xem %s (nút Chẩn đoán trong Cài đặt)",
		time.Now().Format("2006-01-02 15:04:05.000"), info.win, msgLabel(info), d.Milliseconds(), slowMsgWarn.Milliseconds(), a.diagPath()))
}

// recordSlowMsg giữ top-100 message chậm nhất (bộ nhớ thuần — không I/O, không wake dưới khoá).
func (a *App) recordSlowMsg(info msgInfo, d time.Duration) {
	sm := slowMsg{win: info.win, msg: info.msg, name: info.name, extra: info.extra, dur: d, when: time.Now()}
	a.msgStatMu.Lock()
	defer a.msgStatMu.Unlock()
	a.slowMsgs = append(a.slowMsgs, sm)
	if len(a.slowMsgs) > msgStatKeep {
		// Cắt phần ĐUÔI: đây là bảng "top chậm", không phải log tuần tự.
		sort.Slice(a.slowMsgs, func(i, j int) bool { return a.slowMsgs[i].dur > a.slowMsgs[j].dur })
		a.slowMsgs = a.slowMsgs[:msgStatKeep]
	}
}

// slowMsgsSnapshot trả bản sao top-100 message chậm nhất, lâu nhất trước (báo cáo chẩn đoán).
func (a *App) slowMsgsSnapshot() []slowMsg {
	a.msgStatMu.Lock()
	out := append([]slowMsg{}, a.slowMsgs...)
	a.msgStatMu.Unlock()
	sort.Slice(out, func(i, j int) bool { return out[i].dur > out[j].dur })
	return out
}

// diagPath trả `<thư mục .exe>/logs/goroutines.txt` (chưa có logPath ⇒ thư mục tạm).
func (a *App) diagPath() string {
	if a.logPath != "" {
		return filepath.Join(filepath.Dir(a.logPath), "goroutines.txt")
	}
	return filepath.Join(os.TempDir(), "argx-shell-goroutines.txt")
}

// dumpDiag ghi báo cáo chẩn đoán: message đang chạy + top-100 message chậm nhất + TOÀN BỘ goroutine
// stacks. Chạy khi người dùng bấm "Chẩn đoán" (hiếm, có ý thức) — nếu bản thân nó chậm >1 s thì
// msgDone sẽ ghi log, nên không có đường nào im lặng.
func (a *App) dumpDiag(trigger string) (string, error) {
	path := a.diagPath()
	var b strings.Builder
	fmt.Fprintf(&b, "ATH Bot vỏ — chẩn đoán pump (%s) — %s\n", trigger, time.Now().Format("2006-01-02 15:04:05.000"))
	fmt.Fprintf(&b, "cửa sổ chính hwnd=%d · gốc dự án=%s\n\n", a.hwnd, a.Root.Dir)

	if info, ok := a.currentMsgNow(); ok {
		fmt.Fprintf(&b, "message ĐANG chạy trên pump: cửa sổ %s %s — đã chạy %d ms\n",
			info.win, msgLabel(info), time.Since(info.at).Milliseconds())
	} else {
		b.WriteString("message ĐANG chạy trên pump: (chưa ghi nhận — nút này bấm lúc pump rảnh giữa 2 message)\n")
	}
	// (P9-shell7) LỆNH Win32 đang chạy: bản shell5 chỉ biết message, nên một stack "syscall…→DispatchMessageW"
	// không phân biệt được DefWindowProcW (nơi có VÒNG LẶP MODAL kéo cửa sổ) với SendMessageW chéo luồng hay
	// một lệnh chờ handle khác. Dòng này trả lời đúng câu hỏi đó.
	if name, d, ok := a.currentWin32Call(); ok {
		fmt.Fprintf(&b, "lệnh Win32 ĐANG chạy trên pump: %s — đã chạy %d ms\n", name, d.Milliseconds())
	} else {
		b.WriteString("lệnh Win32 ĐANG chạy trên pump: (không có — pump ở giữa hai lời gọi)\n")
	}
	cs := a.Counters()
	// (P9-shell8b) Đường KÉO CỬA SỔ CHUẨN: số lượt vỏ nạp lại message / số lượt Windows đã nhận (tự kéo) +
	// số lượt Windows vào vòng lặp dời cửa sổ. Shell7 từng có "kéo tự làm = 0 dời" ⇒ mấy bộ đếm này là
	// bằng chứng ĐỌC ĐƯỢC từ file chẩn đoán, không phải lời khai.
	fmt.Fprintf(&b, "bộ đếm kéo cửa sổ/chuột: DefWindowProc=%d (phi-khách %d) · vỏ nạp lại message=%d · Windows đã nhận tự kéo=%d · WM_ENTERSIZEMOVE=%d · WM_SETCURSOR tự xử lý=%d · lệnh Win32 chậm=%d\n",
		cs.DefProcCalls, cs.DefProcNonClient, cs.WinDragPosts, cs.WinDragHanded, cs.EnterSizeMoveSeen, cs.SetCursorHandled, cs.SlowCalls)
	if h, ok := a.guardHandler.Load().(string); ok && h != "" {
		fmt.Fprintf(&b, "handler có guardRun: %s\n", h)
	}

	slows := a.slowMsgsSnapshot()
	fmt.Fprintf(&b, "\nTOP %d MESSAGE CHẬM NHẤT từ lúc mở vỏ (lâu nhất trước; ngưỡng ghi nhận %d ms):\n",
		len(slows), slowMsgWarn.Milliseconds())
	if len(slows) == 0 {
		b.WriteString("  (không có message nào vượt ngưỡng — pump chưa từng bị chặn quá 1 s)\n")
	}
	for i, sm := range slows {
		fmt.Fprintf(&b, "  %3d. %-6s msg=0x%04X %-22s %-42s %7d ms  lúc %s\n",
			i+1, sm.win, sm.msg, sm.name, sm.extra, sm.dur.Milliseconds(), sm.when.Format("15:04:05.000"))
	}

	// (P9-shell7) BẢNG LỆNH Win32 CHẬM: biết "message nào" chưa đủ — biết "lệnh nào" mới sửa được.
	slowCalls := a.slowCallsSnapshot()
	fmt.Fprintf(&b, "\nTOP %d LỆNH Win32 CHẬM NHẤT (lâu nhất trước; ngưỡng %d ms, hoặc %d ms khi bật ARGX_SHELL_DIAG):\n",
		len(slowCalls), slowCallWarn.Milliseconds(), diagCallWarn.Milliseconds())
	if len(slowCalls) == 0 {
		b.WriteString("  (không lệnh Win32 nào vượt ngưỡng — pump chưa từng kẹt trong một lời gọi hệ thống)\n")
	}
	for i, sc := range slowCalls {
		fmt.Fprintf(&b, "  %3d. %-14s %-16s %7d ms  lúc %s\n", i+1, win32CallName(sc.id), fmt.Sprintf("msg=%#04x", sc.msg), sc.dur.Milliseconds(), sc.when.Format("15:04:05.000"))
	}

	b.WriteString("\nGOROUTINE STACKS (tất cả goroutine, runtime.Stack):\n")
	buf := make([]byte, 1<<20)
	k := runtime.Stack(buf, true)
	b.Write(buf[:k])

	if err := os.WriteFile(path, []byte(b.String()), 0o600); err != nil {
		return path, err
	}
	return path, nil
}

// msgName đặt tên đọc được cho message của Win32 (phục vụ log PUMP BLOCKED / PUMP CHẬM).
func msgName(msg uint32) string {
	switch msg {
	case winapi.WM_COMMAND:
		return "WM_COMMAND"
	case winapi.WM_TIMER:
		return "WM_TIMER"
	case winapi.WM_PAINT:
		return "WM_PAINT"
	case winapi.WM_ERASEBKGND:
		return "WM_ERASEBKGND"
	case winapi.WM_MOUSEMOVE:
		return "WM_MOUSEMOVE"
	case winapi.WM_LBUTTONDOWN:
		return "WM_LBUTTONDOWN"
	case winapi.WM_LBUTTONUP:
		return "WM_LBUTTONUP"
	case winapi.WM_RBUTTONDOWN:
		return "WM_RBUTTONDOWN"
	case winapi.WM_RBUTTONUP:
		return "WM_RBUTTONUP"
	case winapi.WM_MOUSEWHEEL:
		return "WM_MOUSEWHEEL"
	case winapi.WM_SETCURSOR:
		return "WM_SETCURSOR"
	case winapi.WM_ACTIVATE:
		return "WM_ACTIVATE"
	case winapi.WM_SETFOCUS:
		return "WM_SETFOCUS"
	case winapi.WM_KILLFOCUS:
		return "WM_KILLFOCUS"
	case winapi.WM_SIZE:
		return "WM_SIZE"
	case winapi.WM_MOVE:
		return "WM_MOVE"
	case winapi.WM_NCHITTEST:
		return "WM_NCHITTEST"
	case winapi.WM_WINDOWPOSCHANGED:
		return "WM_WINDOWPOSCHANGED"
	case winapi.WM_GETMINMAXINFO:
		return "WM_GETMINMAXINFO"
	// (P9-shell7) Nhóm NON-CLIENT/chuột — trước đây in ra "message khác" (đúng như bằng chứng 23:25:13:
	// "msg=0x00A1 message khác 4760 ms"), nay nêu đích danh để báo cáo chẩn đoán đọc được ngay.
	case winapi.WM_NCMOUSEMOVE:
		return "WM_NCMOUSEMOVE"
	case winapi.WM_NCLBUTTONDOWN:
		return "WM_NCLBUTTONDOWN"
	case winapi.WM_NCLBUTTONUP:
		return "WM_NCLBUTTONUP"
	case winapi.WM_NCLBUTTONDBLCLK:
		return "WM_NCLBUTTONDBLCLK"
	case winapi.WM_NCRBUTTONUP:
		return "WM_NCRBUTTONUP"
	case winapi.WM_NCACTIVATE:
		return "WM_NCACTIVATE"
	case winapi.WM_NCCALCSIZE:
		return "WM_NCCALCSIZE"
	case winapi.WM_WINDOWPOSCHANGING:
		return "WM_WINDOWPOSCHANGING"
	case winapi.WM_ENTERSIZEMOVE:
		return "WM_ENTERSIZEMOVE"
	case winapi.WM_EXITSIZEMOVE:
		return "WM_EXITSIZEMOVE"
	case winapi.WM_MOVING:
		return "WM_MOVING"
	case winapi.WM_CAPTURECHANGED:
		return "WM_CAPTURECHANGED"
	case winapi.WM_CANCELMODE:
		return "WM_CANCELMODE"
	case winapi.WM_SYSCOMMAND:
		return "WM_SYSCOMMAND"
	case winapi.WM_CREATE:
		return "WM_CREATE"
	case winapi.WM_CLOSE:
		return "WM_CLOSE"
	case winapi.WM_DESTROY:
		return "WM_DESTROY"
	case winapi.WM_SETFONT:
		return "WM_SETFONT"
	case winapi.WM_CTLCOLORSTATIC:
		return "WM_CTLCOLORSTATIC"
	case winapi.WM_CTLCOLOREDIT:
		return "WM_CTLCOLOREDIT"
	case winapi.WM_CTLCOLORBTN:
		return "WM_CTLCOLORBTN"
	case winapi.WM_CTLCOLORLISTBOX:
		return "WM_CTLCOLORLISTBOX"
	case winapi.WM_IME_SETCONTEXT:
		return "WM_IME_SETCONTEXT"
	case winapi.WM_IME_NOTIFY:
		return "WM_IME_NOTIFY"
	case wmAppRefresh:
		return "wmAppRefresh"
	case wmAppDrain:
		return "wmAppDrain"
	case wmAppAction:
		return "wmAppAction"
	case wmAppGuard:
		return "wmAppGuard"
	case wmAppFill:
		return "wmAppFill"
	default:
		return "message khác"
	}
}
