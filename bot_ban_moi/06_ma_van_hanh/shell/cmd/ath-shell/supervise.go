package main

import (
	"fmt"
	"os"
	"os/exec"
	"strings"
	"syscall"
	"time"
	"unsafe"

	"athshell/internal/winapi"
)

// GIÁM SÁT KHỞI ĐỘNG (mặc định BẬT) — chống lỗi "cửa sổ mở lên nhưng ĐỨNG".
//
// Vì sao cần (số ĐO ĐƯỢC trên máy operator, xem `build/p8/notes_shell.md` §B3): trên máy này, một
// tiến trình GUI đôi khi ĐỨNG VĨNH VIỄN bên trong lời gọi USER32 lúc vẽ (ShowWindow/UpdateWindow/
// SetWindowTextW/CreateWindowExW) — tái hiện được cả với một chương trình GUI TỐI GIẢN chỉ tạo 1 cửa
// sổ (~1/10 lần), và cửa sổ KHÔNG tự hồi phục (đo 60 giây vẫn đứng). Đó là lỗi của MÔI TRƯỜNG
// (desktop/DWM của máy), không phải logic của vỏ — nhưng vẫn làm phần mềm không dùng được.
//
// Cách chống: TIẾN TRÌNH GIÁM SÁT nhỏ (chính file .exe này, không tạo cửa sổ nên không dính lỗi vẽ)
// chạy tiến trình con, rồi `SendMessageTimeout(WM_NULL)` kiểm tra luồng giao diện trong N giây:
//   - phản hồi ⇒ giám sát thoát, để tiến trình con chạy tiếp;
//   - KHÔNG phản hồi ⇒ kết thúc tiến trình con và CHẠY LẠI (tối đa `maxAttempts` lần).
//
// Tắt bằng `--no-supervise` (khi cần gỡ lỗi một tiến trình duy nhất).
const (
	smtoAbortIfHung = 0x0002
	superviseWaitMs = 2500 // thời gian chờ cửa sổ trả lời (khởi động lành ~0,3 s; đứng thì đứng luôn)
	supervisePingMs = 2000
	maxAttempts     = 5
)

var (
	enumWindows    = winapi.User32.NewProc("EnumWindows")
	getWindowPID   = winapi.User32.NewProc("GetWindowThreadProcessId")
	sendMsgTimeout = winapi.User32.NewProc("SendMessageTimeoutW")
	getClassName   = winapi.User32.NewProc("GetClassNameW")
)

// windowOfProcess tìm cửa sổ cấp cao nhất thuộc tiến trình `pid` có class đã cho.
func windowOfProcess(pid int, class string) uintptr {
	found := uintptr(0)
	cb := syscall.NewCallback(func(hwnd uintptr, _ uintptr) uintptr {
		var owner uint32
		getWindowPID.Call(hwnd, winapi.Ptr(unsafe.Pointer(&owner)))
		if int(owner) != pid {
			return 1
		}
		buf := make([]uint16, 256)
		getClassName.Call(hwnd, winapi.Ptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)))
		// (P9-shell7) So theo TIỀN TỐ: vỏ đặt tên lớp "AthShellMainWindow#N" (duy nhất cho mỗi App trong
		// một tiến trình — RegisterClassExW chỉ đăng ký được một lần mỗi tên, mà wndProc là của từng App).
		if strings.HasPrefix(syscall.UTF16ToString(buf), class) {
			found = hwnd
			return 0
		}
		return 1
	})
	enumWindows.Call(cb, 0)
	return found
}

// responsive trả true nếu luồng giao diện của cửa sổ trả lời trong `supervisePingMs`.
func responsive(hwnd uintptr) bool {
	var res uintptr
	r, _, _ := sendMsgTimeout.Call(hwnd, 0 /*WM_NULL*/, 0, 0, smtoAbortIfHung,
		uintptr(supervisePingMs), winapi.Ptr(unsafe.Pointer(&res)))
	return r != 0
}

// terminateProcess kết thúc tiến trình theo pid (dùng khi tiến trình con đã đứng).
func terminateProcess(pid int) {
	h, _, _ := winapi.OpenProcess.Call(winapi.PROCESS_TERMINATE, 0, uintptr(pid))
	if h == 0 {
		return
	}
	defer winapi.CloseHandle.Call(h)
	winapi.Kernel32.NewProc("TerminateProcess").Call(h, 1)
}

// supervise chạy vỏ ở tiến trình con, tự chạy lại nếu cửa sổ đứng. Trả mã thoát của tiến trình con.
func supervise(self string, args []string) int {
	const class = "AthShellMainWindow"
	for attempt := 1; attempt <= maxAttempts; attempt++ {
		cmd := exec.Command(self, args...)
		cmd.Env = os.Environ()
		cmd.SysProcAttr = &syscall.SysProcAttr{CreationFlags: winapi.CREATE_NO_WINDOW}
		if err := cmd.Start(); err != nil {
			fmt.Fprintf(os.Stderr, "ath-shell: không chạy được vỏ con: %v\n", err)
			return 4
		}
		pid := cmd.Process.Pid
		logSupervise(fmt.Sprintf("lần thử %d/%d: đã chạy pid %d", attempt, maxAttempts, pid))

		// Chờ cửa sổ xuất hiện rồi kiểm tra phản hồi.
		deadline := time.Now().Add(time.Duration(superviseWaitMs) * time.Millisecond)
		var hwnd uintptr
		for time.Now().Before(deadline) {
			hwnd = windowOfProcess(pid, class)
			if hwnd != 0 && responsive(hwnd) {
				logSupervise(fmt.Sprintf("pid %d PHẢN HỒI (hwnd=%d) ⇒ giám sát thoát", pid, hwnd))
				return 0
			}
			time.Sleep(150 * time.Millisecond)
		}
		logSupervise(fmt.Sprintf("pid %d KHÔNG phản hồi sau %d ms ⇒ kết thúc và chạy lại", pid, superviseWaitMs))
		terminateProcess(pid)
		_ = cmd.Wait()
		time.Sleep(400 * time.Millisecond)
	}
	logSupervise(fmt.Sprintf("ĐÃ THỬ %d lần vẫn đứng — dừng giám sát", maxAttempts))
	return 5
}

// logSupervise ghi nhật ký giám sát cạnh .exe (không chứa bí mật).
func logSupervise(line string) {
	path := diagPath()
	path = path[:len(path)-len("goroutines.txt")] + "supervise.log"
	fh, err := os.OpenFile(path, os.O_CREATE|os.O_APPEND|os.O_WRONLY, 0o600)
	if err != nil {
		fmt.Fprintln(os.Stderr, "ath-shell:", line)
		return
	}
	defer fh.Close()
	_, _ = fh.WriteString(time.Now().Format("2006-01-02 15:04:05.000") + " " + line + "\r\n")
}
