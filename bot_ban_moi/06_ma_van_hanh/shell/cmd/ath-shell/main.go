// Command ath-shell — VỎ PHẦN MỀM của ATH Bot (P8-2 / P8-2b).
//
// Vỏ này KHÔNG dựng lại nhân bot: nó đọc file cấu hình (`.env` — bố cục dev `ath_bot/.env` hoặc `argx/.env`,
// hoặc gói phát hành `.env` cạnh `.exe`), spawn NHÂN RUST `ath_bot.exe` / `argx.exe` (engine + API + dashboard),
// mở dashboard trên `http://127.0.0.1:<DASHBOARD_PORT>`, và có màn nhập khoá/kết nối ghi vào `.env`.
// Toàn bộ bằng Go thuần + API Win32 qua `syscall` (không thư viện ngoài, không tải gì lúc chạy).
//
// Cờ dòng lệnh (chỉ để chẩn đoán, không cần cho người dùng cuối):
//
//	--root <đường-dẫn>   gốc dự án ATH Bot (mặc định: tự tìm từ vị trí .exe/cwd)
//	--print-config       in cấu hình vỏ đọc được rồi thoát (KHÔNG in bí mật)
//	--version            in phiên bản rồi thoát
package main

import (
	"fmt"
	"os"
	"path/filepath"
	"runtime"
	"runtime/debug"
	"strconv"
	"strings"
	"time"

	"athshell/internal/dashurl"
	"athshell/internal/envfile"
	"athshell/internal/paths"
	"athshell/internal/ui"
)

// diagPath trả đường dẫn file dump chẩn đoán (cạnh .exe, thư mục logs/).
func diagPath() string {
	dir := filepath.Dir(os.Args[0])
	logs := filepath.Join(dir, "logs")
	if err := os.MkdirAll(logs, 0o755); err != nil {
		return filepath.Join(os.TempDir(), "ath-shell-goroutines.txt")
	}
	return filepath.Join(logs, "goroutines.txt")
}

// version là phiên bản vỏ (đổi khi hành vi thay đổi).
const version = "0.2.0 (ATH Bot: spawn nhân Rust ath_bot.exe / argx.exe)"

func main() {
	defer guardPanic()
	startedAt := time.Now()
	// THỬ NGHIỆM CHẨN ĐOÁN (ATH_SHELL_NOGC=1 / ARGX_SHELL_NOGC=1): tắt GC để kiểm chứng giả thuyết
	if os.Getenv("ATH_SHELL_NOGC") == "1" || os.Getenv("ARGX_SHELL_NOGC") == "1" {
		debug.SetGCPercent(-1)
	}
	args := os.Args[1:]
	rootOverride := ""
	noSupervise := false
	infoMode := false
	infoAction := ""
	forward := []string{}
	for i := 0; i < len(args); i++ {
		switch args[i] {
		case "--version":
			fmt.Printf("ath-shell %s\n", version)
			return
		case "--root":
			if i+1 < len(args) {
				rootOverride = args[i+1]
				forward = append(forward, args[i], args[i+1])
				i++
			}
		case "--print-config":
			infoMode = true
			infoAction = "print"
			forward = append(forward, args[i])
		case "--no-supervise":
			noSupervise = true
		case "--supervise":
			// mặc định đã bật; cờ này chỉ để nói rõ ý định
		case "-h", "--help":
			infoMode = true
			infoAction = "help"
			forward = append(forward, args[i])
		default:
			forward = append(forward, args[i])
		}
	}

	// Chế độ chỉ-in-rồi-thoát (không mở cửa sổ, không giám sát).
	if infoAction == "print" {
		printConfig(rootOverride)
		return
	}
	if infoAction == "help" {
		fmt.Println(usage())
		return
	}

	// Giám sát khởi động (xem supervise.go): chạy vỏ ở tiến trình con rồi kiểm tra luồng giao diện;
	// không phản hồi ⇒ chạy lại (tối đa vài lần) — chống lỗi "cửa sổ đứng" ĐÃ ĐO ĐƯỢC của môi trường.
	if !noSupervise && !infoMode && os.Getenv("ATH_SHELL_SUPERVISED") != "1" && os.Getenv("ARGX_SHELL_SUPERVISED") != "1" {
		if self, err := os.Executable(); err == nil {
			_ = os.Setenv("ATH_SHELL_SUPERVISED", "1")
			_ = os.Setenv("ARGX_SHELL_SUPERVISED", "1")
			os.Exit(supervise(self, forward))
		}
	}

	root, ok := paths.Find(rootOverride)
	if !ok {
		// Không tìm thấy `ath_bot/.env` hoặc `argx/.env`: vẫn mở cửa sổ để báo lỗi bằng tiếng Việt.
		wd, _ := os.Getwd()
		targetDir := filepath.Join(wd, "ath_bot")
		targetEnv := filepath.Join(targetDir, ".env")
		if _, err := os.Stat(filepath.Join(wd, "argx", ".env")); err == nil {
			targetDir = filepath.Join(wd, "argx")
			targetEnv = filepath.Join(targetDir, ".env")
		}
		root = paths.Root{
			Dir:     wd,
			ArgxDir: targetDir,
			EnvPath: targetEnv,
		}
	}

	// ATH_SHELL_DIAG / ARGX_SHELL_DIAG=<giây>: ghi lại toàn bộ goroutine ra `<exe>/logs/goroutines.txt`
	secs := os.Getenv("ATH_SHELL_DIAG")
	if secs == "" {
		secs = os.Getenv("ARGX_SHELL_DIAG")
	}
	if secs != "" {
		n, _ := strconv.Atoi(secs)
		if n <= 0 {
			n = 15
		}
		go func() {
			path := diagPath()
			for {
				time.Sleep(time.Duration(n) * time.Second)
				buf := make([]byte, 1<<20)
				k := runtime.Stack(buf, true)
				_ = os.WriteFile(path, buf[:k], 0o600)
				fmt.Fprintf(os.Stderr, "ath-shell: đã dump goroutine ra %s\n", path)
			}
		}()
	}

	// KHÓA GOROUTINE VÀO LUỒNG HĐH — BẮT BUỘC cho vòng lặp Win32 (lỗi GỐC đã đo được, xem ghi chú bên dưới).
	//
	// Vì sao: hàng đợi message của Windows thuộc về TỪNG LUỒNG HĐH. `CreateWindowExW` gắn cửa sổ vào luồng tạo
	// nó; `GetMessageW` lại đọc hàng đợi của LUỒNG ĐANG CHẠY. Không khóa, Go có thể cho goroutine này tiếp tục
	// trên một M (thread) KHÁC ngay khi `GetMessageW` (một syscall chặn lâu) trả về — từ đó vòng lặp đọc hàng
	// đợi rỗng của luồng mới, còn message của cửa sổ thì xếp vào hàng đợi cũ ⇒ cửa sổ ĐỨNG (Not Responding),
	// `PostMessage` (kể cả probe của pumpGuard) không bao giờ được xử lý.
	// BẰNG CHỨNG ĐO ĐƯỢC (bản đóng gói, 02:59): sau nhịp WM_TIMER ĐẦU TIÊN (1200 ms), log ghi
	// "PUMP BLOCKED … stack goroutine 1 = ui.(*App).Run → GetMessageW" và cửa sổ KHÔNG trả lời WM_NULL
	// (SendMessageTimeout hết hạn 2 s) — đúng dấu hiệu "luồng pump ĐANG RẢNH mà Windows không giao message".
	// Trong test thì không thấy vì mọi test cửa sổ thật đều tự `runtime.LockOSThread()`.
	// LƯU Ý: đây là lỗi ĐỘC LẬP với việc kéo cửa sổ; bộ giám sát khởi động (supervise.go) sinh ra để chạy lại
	// vỏ khi gặp nó — khoá luồng là cách chữa GỐC, giám sát chỉ là lưới an toàn.
	runtime.LockOSThread()

	ui.Init()
	app := ui.NewApp(root)
	if err := app.CreateWindow(); err != nil {
		fmt.Fprintf(os.Stderr, "ath-shell: không tạo được cửa sổ: %v\n", err)
		os.Exit(2)
	}
	app.Logf("[vỏ] mở cửa sổ xong sau %d ms", time.Since(startedAt).Milliseconds())
	if !ok {
		app.Logf("[vỏ] CẢNH BÁO: không tìm thấy ath_bot/.env hoặc argx/.env từ %s — hãy chạy vỏ từ trong thư mục dự án (hoặc dùng --root)", root.Dir)
	}
	app.Run()
}

func usage() string {
	return strings.Join([]string{
		"ath-shell " + version,
		"  --root <đường-dẫn>   gốc dự án ATH Bot (thư mục chứa ath_bot/ hoặc argx/)",
		"  --print-config       in MODE/DASHBOARD_URL/màn hình đọc được rồi thoát",
		"  --version            in phiên bản",
	}, "\n")
}

// printConfig chỉ in thứ KHÔNG bí mật — dùng để chẩn đoán (không in khoá/token).
func printConfig(rootOverride string) {
	root, ok := paths.Find(rootOverride)
	if !ok {
		fmt.Println("KHÔNG tìm thấy ath_bot/.env hoặc argx/.env")
		return
	}
	fmt.Println("gốc dự án:", root.Dir)
	fmt.Println("cấu hình :", root.ArgxDir)
	env, err := envfile.Load(root.EnvPath)
	if err != nil {
		fmt.Println("lỗi đọc .env:", err)
		return
	}
	mode, _ := env.Get("MODE")
	fmt.Println("MODE     :", mode)
	for _, k := range []string{"PRIVATE_KEY", "TELEGRAM_BOT_TOKEN", "DASHBOARD_AUTH_TOKEN"} {
		v, _ := env.Get(k)
		fmt.Printf("%s: %s\n", k, envfile.MaskTail(v))
	}
	base, port, notes, err := dashurl.FromEnv(func(k string) (string, bool) { return env.Get(k) })
	if err != nil {
		fmt.Println("dashboard: LỖI cấu hình:", err)
	} else {
		fmt.Printf("dashboard: %s (port %d)\n", base, port)
	}
	for _, n := range notes {
		fmt.Println("  ·", n)
	}
}
