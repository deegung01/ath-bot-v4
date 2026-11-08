package main

import (
	"fmt"
	"os"
	"path/filepath"
	"runtime/debug"
	"time"
)

// guardPanic ghi lỗi không lường trước ra file + stderr.
//
// Vì sao cần: bản phát hành build bằng `-H=windowsgui` (không có console) ⇒ panic sẽ BIẾN MẤT.
// Một vỏ im lặng khi hỏng là loại lỗi tệ nhất trong dự án này, nên mọi panic phải để lại dấu vết
// (không chứa bí mật: chỉ tên hàm + thông báo lỗi + stack).
func guardPanic() {
	if r := recover(); r != nil {
		msg := fmt.Sprintf("%s PANIC: %v\n%s\n", time.Now().Format(time.RFC3339), r, debug.Stack())
		fmt.Fprint(os.Stderr, msg)
		dir := filepath.Join(filepath.Dir(os.Args[0]), "logs")
		if err := os.MkdirAll(dir, 0o755); err != nil {
			dir = os.TempDir()
		}
		_ = os.WriteFile(filepath.Join(dir, "shell-crash.log"), []byte(msg), 0o600)
		os.Exit(3)
	}
}
