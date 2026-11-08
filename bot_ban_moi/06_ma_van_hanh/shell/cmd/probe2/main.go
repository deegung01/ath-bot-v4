// probe2 — ĐỐI CHỨNG tối giản: chỉ tạo MỘT cửa sổ + vòng lặp thông điệp (không đọc .env, không tiến
// trình con, không HTTP, không timer). Dùng để phân biệt "vỏ ATH Bot bị treo" với "môi trường Windows
// của máy này treo cửa sổ GUI" khi kiểm tra bằng SendMessageTimeout.
package main

import (
	"fmt"
	"os"
	"syscall"
	"time"
	"unsafe"

	"athshell/internal/winapi"
)

func main() {
	winapi.SetProcessDPIAware.Call()
	hInst := winapi.ModuleHandle()
	className := "ProbeSimpleWindow"
	cb := syscall.NewCallback(func(hwnd uintptr, msg uint32, wparam, lparam uintptr) uintptr {
		switch msg {
		case winapi.WM_CLOSE:
			winapi.DestroyWindow.Call(hwnd)
			return 0
		case winapi.WM_DESTROY:
			winapi.PostQuitMessage.Call(0)
			return 0
		}
		r, _, _ := winapi.DefWindowProcW.Call(hwnd, uintptr(msg), wparam, lparam)
		return r
	})
	face, _, _ := winapi.GetStockObject.Call(winapi.COLOR_BTNFACE)
	wc := winapi.WNDCLASSEXW{
		CbSize:        uint32(unsafe.Sizeof(winapi.WNDCLASSEXW{})),
		LpfnWndProc:   cb,
		HInstance:     hInst,
		LpszClassName: winapi.UTF16(className),
		HbrBackground: face,
	}
	cur, _, _ := winapi.LoadCursorW.Call(0, 32512)
	wc.HCursor = cur
	if r, _, err := winapi.RegisterClassExW.Call(winapi.Ptr(unsafe.Pointer(&wc))); r == 0 {
		fmt.Fprintln(os.Stderr, "RegisterClassExW:", err)
		os.Exit(2)
	}
	style := uintptr(winapi.WS_OVERLAPPED | winapi.WS_CAPTION | winapi.WS_SYSMENU)
	hwnd, _, err := winapi.CreateWindowExW.Call(0,
		winapi.Ptr(unsafe.Pointer(winapi.UTF16(className))),
		winapi.Ptr(unsafe.Pointer(winapi.UTF16("probe2 — cửa sổ tối giản"))),
		style, 200, 200, 400, 300, 0, 0, hInst, 0)
	if hwnd == 0 {
		fmt.Fprintln(os.Stderr, "CreateWindowExW:", err)
		os.Exit(2)
	}
	// một STATIC + một BUTTON để giống vỏ (đều là control con thật)
	winapi.CreateWindowExW.Call(0,
		winapi.Ptr(unsafe.Pointer(winapi.UTF16("STATIC"))),
		winapi.Ptr(unsafe.Pointer(winapi.UTF16("probe2"))),
		winapi.WS_CHILD|winapi.WS_VISIBLE|0, 10, 10, 300, 20, hwnd, 10, hInst, 0)
	winapi.ShowWindow.Call(hwnd, winapi.SW_SHOWNORMAL)
	winapi.UpdateWindow.Call(hwnd)

	var msg winapi.MSG
	for {
		r, _, _ := winapi.GetMessageW.Call(winapi.Ptr(unsafe.Pointer(&msg)), 0, 0, 0)
		if int32(r) <= 0 {
			break
		}
		winapi.TranslateMessage.Call(winapi.Ptr(unsafe.Pointer(&msg)))
		winapi.DispatchMessageW.Call(winapi.Ptr(unsafe.Pointer(&msg)))
	}
	time.Sleep(50 * time.Millisecond)
}
