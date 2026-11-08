// Công cụ CHẨN ĐOÁN/ĐIỀU KHIỂN cửa sổ vỏ (dùng cho bằng chứng "chạy thật" khi không có chuột).
//
// Đây KHÔNG phải thư viện test GUI và không nằm trong binary phát hành: nó chỉ tìm cửa sổ thật của vỏ
// theo class name, rồi (a) gửi BM_CLICK tới nút theo mã điều khiển, hoặc (b) DỊCH CHUỘT thật tới toạ
// độ nút rồi bấm bằng `mouse_event`. Cách (b) đi đúng đường của một cú click thật của người dùng.
//
// Cách dùng:
//
//	go run ./cmd/argx-drive probe <class>
//	go run ./cmd/argx-drive dump <class>
//	go run ./cmd/argx-drive click <class> <control-id> [--mouse]
//	go run ./cmd/argx-drive settext <class> <control-id> <giá-trị>
//	go run ./cmd/argx-drive click-window <class>      (bấm nút X đóng cửa sổ, có xác nhận thì treo)
package main

import (
	"fmt"
	"os"
	"strconv"
	"strings"
	"syscall"
	"time"
	"unsafe"

	"athshell/internal/winapi"
)

var (
	findWindowW   = winapi.User32.NewProc("FindWindowW")
	getDlgItem    = winapi.User32.NewProc("GetDlgItem")
	getWindowRect = winapi.User32.NewProc("GetWindowRect")
	getClassNameW = winapi.User32.NewProc("GetClassNameW")
	mouseEvent    = winapi.User32.NewProc("mouse_event")
	sendMessageW  = winapi.User32.NewProc("SendMessageW")
	enumWin       = winapi.User32.NewProc("EnumWindows")
	getWindowText = winapi.User32.NewProc("GetWindowTextW")
	isVisible     = winapi.User32.NewProc("IsWindowVisible")
	getParent     = winapi.User32.NewProc("GetParent")
	getPID        = winapi.User32.NewProc("GetWindowThreadProcessId")
)

const (
	mouseeventfLeftdown = 0x0002
	mouseeventfLeftup   = 0x0004
	bmClick             = 0x00F5
	wmSetText           = 0x000C
	wmGetText           = 0x000D
)

// enumChild là proc dùng chung (khai báo một lần — LazyProc không được gọi trước khi DLL nạp xong
// trong callback, nên giữ ở mức package).
var enumChild = winapi.User32.NewProc("EnumChildWindows")

func main() {
	if len(os.Args) < 3 {
		fmt.Println("thiếu tham số — xem đầu file cmd/argx-drive/main.go")
		os.Exit(2)
	}
	cmd, class := os.Args[1], os.Args[2]
	hwnd, _, _ := findWindowW.Call(winapi.Ptr(unsafe.Pointer(winapi.UTF16(class))), 0)
	if hwnd == 0 {
		fmt.Printf("KHÔNG tìm thấy cửa sổ class=%q\n", class)
		os.Exit(1)
	}
	fmt.Printf("cửa sổ class=%q hwnd=%d\n", class, hwnd)

	switch cmd {
	case "probe":
		return
	case "dump":
		dumpTree(hwnd, "")
	case "click", "settext":
		if len(os.Args) < 4 {
			fmt.Println("thiếu control-id")
			os.Exit(2)
		}
		id, _ := strconv.Atoi(os.Args[3])
		ctl, _, _ := getDlgItem.Call(hwnd, uintptr(id))
		if ctl == 0 {
			fmt.Printf("KHÔNG thấy control id=%d trong cửa sổ\n", id)
			os.Exit(1)
		}
		if cmd == "settext" {
			if len(os.Args) < 5 {
				fmt.Println("thiếu giá trị")
				os.Exit(2)
			}
			sendMessageW.Call(ctl, wmSetText, 0, winapi.Ptr(unsafe.Pointer(winapi.UTF16(os.Args[4]))))
			fmt.Printf("đã đặt text cho control id=%d\n", id)
			return
		}
		useMouse := len(os.Args) > 4 && os.Args[4] == "--mouse"
		if useMouse {
			clickControlReal(ctl)
		} else {
			fmt.Printf("gửi BM_CLICK tới control id=%d\n", id)
			sendMessageW.Call(ctl, bmClick, 0, 0)
		}
	case "cleartext":
		// Xoá trắng control: bấm chuột thật để focus rồi Ctrl+A + Delete (không dùng SendMessage).
		if len(os.Args) < 4 {
			fmt.Println("thiếu control-id")
			os.Exit(2)
		}
		id, _ := strconv.Atoi(os.Args[3])
		ctl, _, _ := getDlgItem.Call(hwnd, uintptr(id))
		clickControlReal(ctl)
		time.Sleep(250 * time.Millisecond)
		sendVK(0x11, false) // Ctrl xuống
		sendVK(0x41, false) // A
		sendVK(0x41, true)
		sendVK(0x11, true) // Ctrl lên
		sendVK(0x2E, false)
		sendVK(0x2E, true)
		fmt.Printf("đã xoá trắng control %d\n", id)
	case "type":
		// GÕ PHÍM THẬT vào control: bấm chuột thật để focus rồi SendInput từng ký tự.
		if len(os.Args) < 5 {
			fmt.Println("thiếu văn bản")
			os.Exit(2)
		}
		id, _ := strconv.Atoi(os.Args[3])
		ctl, _, _ := getDlgItem.Call(hwnd, uintptr(id))
		if ctl == 0 {
			fmt.Printf("KHÔNG thấy control id=%d\n", id)
			os.Exit(1)
		}
		clickControlReal(ctl)
		time.Sleep(250 * time.Millisecond)
		typeText(os.Args[4])
		fmt.Printf("đã gõ %d ký tự vào control %d\n", len(os.Args[4]), id)
	case "state":
		// In trạng thái enable + text của các control theo id (đối chứng bằng CHỮ, không cần ảnh).
		ids := []int{1002, 1003, 1004}
		if len(os.Args) > 3 {
			ids = nil
			for _, a := range os.Args[3:] {
				if v, err := strconv.Atoi(a); err == nil {
					ids = append(ids, v)
				}
			}
		}
		for _, id := range ids {
			ctl, _, _ := getDlgItem.Call(hwnd, uintptr(id))
			enabled, _, _ := winapi.User32.NewProc("IsWindowEnabled").Call(ctl)
			fmt.Printf("control %d: enabled=%d text=%q\n", id, enabled, windowText(ctl))
		}
	case "rect":
		if len(os.Args) < 4 {
			fmt.Println("thiếu control-id")
			os.Exit(2)
		}
		id, _ := strconv.Atoi(os.Args[3])
		ctl, _, _ := getDlgItem.Call(hwnd, uintptr(id))
		if ctl == 0 {
			fmt.Printf("KHÔNG thấy control id=%d\n", id)
			os.Exit(1)
		}
		var r winapi.RECT
		getWindowRect.Call(ctl, winapi.Ptr(unsafe.Pointer(&r)))
		fmt.Printf("control %d rect=(%d,%d)-(%d,%d) center=(%d,%d)\n", id, r.Left, r.Top, r.Right, r.Bottom,
			(r.Left+r.Right)/2, (r.Top+r.Bottom)/2)
	case "ping":
		// Kiểm tra luồng UI có PHẢN HỒI không: SendMessageTimeout(WM_NULL, SMTO_ABORTIFHUNG, 1000 ms).
		smt := winapi.User32.NewProc("SendMessageTimeoutW")
		var res uintptr
		r, _, err := smt.Call(hwnd, 0 /*WM_NULL*/, 0, 0, 0x0002 /*SMTO_ABORTIFHUNG*/, 1000,
			winapi.Ptr(unsafe.Pointer(&res)))
		fmt.Printf("ping: r=%d responding=%v err=%v\n", r, r != 0, err)
		return
	case "winstatus":
		isIconic := winapi.User32.NewProc("IsIconic")
		getFore := winapi.User32.NewProc("GetForegroundWindow")
		var wr winapi.RECT
		getWindowRect.Call(hwnd, winapi.Ptr(unsafe.Pointer(&wr)))
		ic, _, _ := isIconic.Call(hwnd)
		fg, _, _ := getFore.Call()
		vis, _, _ := isVisible.Call(hwnd)
		isFg := uintptr(0)
		if fg == hwnd {
			isFg = 1
		}
		fmt.Printf("hwnd=%d visible=%d minimized=%d foreground=%d window_rect=(%d,%d)-(%d,%d)\n",
			hwnd, vis, ic, isFg, wr.Left, wr.Top, wr.Right, wr.Bottom)
		return
	case "windows":
		// Liệt kê MỌI cửa sổ cấp cao nhất (class | tiêu đề | pid) — để không bị lẫn với hộp thoại
		// của ứng dụng khác cùng class "#32770" (đã gặp: "The Event Manager Dashboard").
		cb := syscall.NewCallback(func(w uintptr, _ uintptr) uintptr {
			var pid uint32
			getPID.Call(w, winapi.Ptr(unsafe.Pointer(&pid)))
			cls := make([]uint16, 256)
			getClassNameW.Call(w, winapi.Ptr(unsafe.Pointer(&cls[0])), uintptr(len(cls)))
			vis, _, _ := isVisible.Call(w)
			if vis != 0 {
				fmt.Printf("  pid=%d class=%q title=%q\n", pid, syscall.UTF16ToString(cls), windowText(w))
			}
			return 1
		})
		enumWin.Call(cb, 0)
		return
	case "dumpdlg":
		// In nội dung một hộp thoại (MessageBox là class "#32770").
		dumpTree(hwnd, "")
	case "clickdlg":
		// Bấm nút trong hộp thoại theo phần văn bản (vd "Yes"/"Có"/"OK"). Dùng cho các hộp xác nhận.
		if len(os.Args) < 4 {
			fmt.Println("thiếu văn bản nút")
			os.Exit(2)
		}
		want := strings.ToLower(os.Args[3])
		title := ""
		if len(os.Args) > 4 {
			title = strings.ToLower(os.Args[4])
		}
		hwnd2 := hwnd
		if title != "" {
			// Tìm hộp thoại THEO TIÊU ĐỀ (tránh bấm nhầm hộp thoại của ứng dụng khác cùng class).
			hwnd2 = 0
			cbFind := syscall.NewCallback(func(w uintptr, _ uintptr) uintptr {
				cls := make([]uint16, 256)
				getClassNameW.Call(w, winapi.Ptr(unsafe.Pointer(&cls[0])), uintptr(len(cls)))
				t := strings.ToLower(windowText(w))
				if syscall.UTF16ToString(cls) == class && strings.Contains(t, title) {
					hwnd2 = w
					return 0
				}
				return 1
			})
			enumWin.Call(cbFind, 0)
			if hwnd2 == 0 {
				fmt.Printf("KHÔNG thấy hộp thoại có tiêu đề chứa %q\n", title)
				os.Exit(1)
			}
			fmt.Printf("hộp thoại: %q (hwnd=%d)\n", windowText(hwnd2), hwnd2)
		}
		found := false
		cb := syscall.NewCallback(func(child uintptr, _ uintptr) uintptr {
			txt := strings.ToLower(windowText(child))
			if strings.Contains(txt, want) {
				// Bấm bằng CHUỘT THẬT (không dùng SendMessage/BM_CLICK: SendMessage đồng bộ có thể treo
				// nếu luồng đích đang bận; chuột thật thì không bao giờ chặn).
				fmt.Printf("bấm nút %q (hwnd=%d)\n", windowText(child), child)
				clickControlReal(child)
				found = true
			}
			return 1
		})
		enumChild.Call(hwnd2, cb, 0)
		if !found {
			fmt.Printf("KHÔNG thấy nút chứa %q\n", want)
			os.Exit(1)
		}
	case "gettext":
		// Đọc text control KHÁC TIẾN TRÌNH: phải dùng WM_GETTEXT (GetWindowText trả rỗng).
		if len(os.Args) < 4 {
			fmt.Println("thiếu control-id")
			os.Exit(2)
		}
		id, _ := strconv.Atoi(os.Args[3])
		ctl, _, _ := getDlgItem.Call(hwnd, uintptr(id))
		max := 20000
		if len(os.Args) > 4 {
			if v, err := strconv.Atoi(os.Args[4]); err == nil {
				max = v
			}
		}
		buf := make([]uint16, max+1)
		n, _, _ := sendMessageW.Call(ctl, wmGetText, uintptr(max), winapi.Ptr(unsafe.Pointer(&buf[0])))
		fmt.Printf("--- text control %d (%d ký tự) ---\n%s\n", id, n, syscall.UTF16ToString(buf))
	case "closeall":
		// Đóng MỌI cửa sổ vỏ (đường SẠCH: gửi WM_CLOSE để vỏ tự dọn tiến trình con rồi thoát).
		cb := syscall.NewCallback(func(w uintptr, _ uintptr) uintptr {
			cls := make([]uint16, 256)
			getClassNameW.Call(w, winapi.Ptr(unsafe.Pointer(&cls[0])), uintptr(len(cls)))
			if syscall.UTF16ToString(cls) == class {
				fmt.Printf("gửi WM_CLOSE tới hwnd=%d\n", w)
				winapi.PostMessageW.Call(w, 0x0010, 0, 0)
			}
			return 1
		})
		enumWin.Call(cb, 0)
		time.Sleep(1500 * time.Millisecond)
		return
	case "reap":
		// Dừng cưỡng bức mọi cửa sổ vỏ (dùng khi luồng giao diện đã ĐỨNG hoàn toàn, WM_CLOSE vô hiệu)
		// — nhờ vậy KHÔNG cần taskkill/Stop-Process trên dòng lệnh.
		openProc := winapi.Kernel32.NewProc("OpenProcess")
		terminate := winapi.Kernel32.NewProc("TerminateProcess")
		getPID := winapi.User32.NewProc("GetWindowThreadProcessId")
		cb := syscall.NewCallback(func(w uintptr, _ uintptr) uintptr {
			cls := make([]uint16, 256)
			getClassNameW.Call(w, winapi.Ptr(unsafe.Pointer(&cls[0])), uintptr(len(cls)))
			if syscall.UTF16ToString(cls) == class {
				var pid uint32
				getPID.Call(w, winapi.Ptr(unsafe.Pointer(&pid)))
				h, _, _ := openProc.Call(winapi.PROCESS_TERMINATE, 0, uintptr(pid))
				if h != 0 {
					terminate.Call(h, 1)
					fmt.Printf("đã kết thúc cưỡng bức pid=%d (hwnd=%d)\n", pid, w)
				}
			}
			return 1
		})
		enumWin.Call(cb, 0)
		time.Sleep(800 * time.Millisecond)
		return
	default:
		fmt.Println("lệnh lạ:", cmd)
		os.Exit(2)
	}
}

// clickControlReal di chuyển chuột THẬT tới tâm control rồi bấm trái (mouse_event, không chặn).
//
// Kích hoạt cửa sổ GỐC trước: trên Windows, cú bấm đầu tiên vào một cửa sổ CHƯA active chỉ để
// kích hoạt cửa sổ đó — nút bên trong KHÔNG nhận được cú bấm (đã gặp: bấm "Chạy bot" mà bot không chạy).
func clickControlReal(ctl uintptr) {
	getAncestor := winapi.User32.NewProc("GetAncestor")
	root, _, _ := getAncestor.Call(ctl, 2) // GA_ROOT
	if root != 0 {
		// Mẹo chuẩn để vượt khoá foreground của Windows: gửi một nhịp phím Alt rồi mới
		// SetForegroundWindow (không có nó thì lời gọi bị TỪ CHỐI IM LẶNG và cú bấm chỉ để
		// kích hoạt cửa sổ, nút KHÔNG nhận được — đã gặp khi thử màn Cài đặt).
		sendVK(0x12, false) // Alt xuống
		sendVK(0x12, true)  // Alt lên
		winapi.SetForegroundWindow.Call(root)
		winapi.User32.NewProc("BringWindowToTop").Call(root)
		time.Sleep(350 * time.Millisecond)
	}
	var r winapi.RECT
	getWindowRect.Call(ctl, winapi.Ptr(unsafe.Pointer(&r)))
	cx := (r.Left + r.Right) / 2
	cy := (r.Top + r.Bottom) / 2
	fmt.Printf("DỊCH CHUỘT thật tới (%d,%d) rồi bấm trái\n", cx, cy)
	winapi.SetCursorPos.Call(uintptr(cx), uintptr(cy))
	time.Sleep(250 * time.Millisecond)
	mouseEvent.Call(mouseeventfLeftdown, 0, 0, 0, 0)
	time.Sleep(90 * time.Millisecond)
	mouseEvent.Call(mouseeventfLeftup, 0, 0, 0, 0)
}

// INPUT/SendInput — dùng để GÕ PHÍM THẬT (không qua SendMessage, nên không bao giờ treo).
type KEYBDINPUT struct {
	WVk         uint16
	WScan       uint16
	DwFlags     uint32
	Time        uint32
	DwExtraInfo uintptr
}

type INPUT struct {
	Type uint32
	_    uint32
	Ki   KEYBDINPUT
	_    [8]byte // đệm cho kích thước union lớn nhất (MOUSEINPUT = 32 byte)
}

const (
	keyeventfKeyup   = 0x0002
	keyeventfUnicode = 0x0004
)

// sendVK gửi một phím ảo (dùng cho tổ hợp Ctrl+A/Delete).
func sendVK(vk uint16, up bool) {
	sendInput := winapi.User32.NewProc("SendInput")
	flags := uintptr(0)
	if up {
		flags = keyeventfKeyup
	}
	in := INPUT{Type: 1, Ki: KEYBDINPUT{WVk: vk, DwFlags: uint32(flags)}}
	sendInput.Call(1, winapi.Ptr(unsafe.Pointer(&in)), unsafe.Sizeof(in))
	time.Sleep(60 * time.Millisecond)
}

// typeText gõ chuỗi bằng SendInput (KEYEVENTF_UNICODE) — cửa sổ phải đang được focus.
// Nhịp gõ CỐ Ý chậm (mặc định 45 ms/ký tự): gõ 12 ms/ký tự thì control bị RƠI ký tự
// (đã gặp: khoá 64 hex chỉ vào được 38 ký tự ⇒ vỏ từ chối đúng nhưng vì lý do sai).
func typeText(text string) {
	delay := 45 * time.Millisecond
	if v := os.Getenv("ARGX_DRIVE_TYPE_DELAY_MS"); v != "" {
		if n, err := strconv.Atoi(v); err == nil && n >= 0 {
			delay = time.Duration(n) * time.Millisecond
		}
	}
	sendInput := winapi.User32.NewProc("SendInput")
	for _, r := range text {
		for _, up := range []bool{false, true} {
			flags := uintptr(keyeventfUnicode)
			if up {
				flags |= keyeventfKeyup
			}
			in := INPUT{Type: 1, Ki: KEYBDINPUT{WScan: uint16(r), DwFlags: uint32(flags)}}
			sendInput.Call(1, winapi.Ptr(unsafe.Pointer(&in)), unsafe.Sizeof(in))
			time.Sleep(delay)
		}
	}
}

func windowText(hwnd uintptr) string {
	buf := make([]uint16, 512)
	n, _, _ := getWindowText.Call(hwnd, winapi.Ptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)))
	_ = n
	return syscall.UTF16ToString(buf)
}

func dumpTree(hwnd uintptr, indent string) {
	cls := make([]uint16, 256)
	getClassNameW.Call(hwnd, winapi.Ptr(unsafe.Pointer(&cls[0])), uintptr(len(cls)))
	fmt.Printf("%s%s | %q\n", indent, syscall.UTF16ToString(cls), windowText(hwnd))
	cb := syscall.NewCallback(func(child uintptr, _ uintptr) uintptr {
		dumpTree(child, indent+"  ")
		return 1
	})
	enumChild.Call(hwnd, cb, 0)
}
