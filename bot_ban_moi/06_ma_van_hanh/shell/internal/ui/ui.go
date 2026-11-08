// Package ui — cửa sổ chính của vỏ ATH Bot (tiếng Việt) và màn "Cài đặt / Khoá & kết nối".
//
// NGUYÊN TẮC:
//   - Cửa sổ KHÔNG tự bịa dữ liệu: mọi con số hiện ra đều kèm NGUỒN (dòng log nào / file nào).
//   - Không có hành động nào tự chạm chain: chỉ spawn CLI của nhân bot / dashboard, mở trình duyệt,
//     và (ở màn cài đặt) `eth_getCode` cho ĐỊA CHỈ CÔNG KHAI.
//   - Khoá riêng chỉ đi vào ô CHE của màn cài đặt → `argx/.env`; không vào log, không vào clipboard,
//     không vào thông báo lỗi, không hiện lại giá trị.
package ui

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"sync"
	"sync/atomic"
	"syscall"
	"time"
	"unsafe"

	"athshell/internal/botstate"
	"athshell/internal/dashurl"
	"athshell/internal/envfile"
	"athshell/internal/paths"
	"athshell/internal/procs"
	"athshell/internal/winapi"
)

// Các mã điều khiển của cửa sổ chính.
const (
	idBtnDashboard = 1001
	idBtnStart     = 1002
	idBtnStop      = 1003
	idBtnRefresh   = 1004
	idBtnSettings  = 1005
	idBtnExit      = 1006
	idEdCycles     = 1010
	idEdInterval   = 1011
	idEdLog        = 1012
	idLed          = 1020
	idStBot        = 1021
	idStMode       = 1022
	idStTier       = 1023
	idStEq         = 1024
	idStDep        = 1025
	idStRun        = 1026
	idStNote       = 1027
	idStSub        = 1028 // P9-shell8b: phụ đề đầu cửa sổ ("MODE=PAPER · vỏ cục bộ · …")
)

// Messages riêng của vỏ.
const (
	wmAppRefresh    = winapi.WM_APP + 1 // UI: cập nhật đèn/log
	wmAppDrain      = winapi.WM_APP + 2 // UI: có việc trong hàng đợi (từ goroutine khác)
	wmAppAction     = winapi.WM_APP + 3 // UI: kết quả hành động nền về pump (wparam = *uiAction trên heap)
	wmAppGuard      = winapi.WM_APP + 4 // pumpGuard: probe "pump còn sống?" — wndProc chỉ đánh dấu responded
	wmAppFill       = winapi.WM_APP + 5 // Cài đặt: giá trị .env đã đọc ở goroutine nền, pump áp vào form
	wmAppShowSecret = winapi.WM_APP + 6 // Cài đặt: goroutine xác nhận xong → pump hiện giá trị thật
	wmAppHideSecret = winapi.WM_APP + 7 // Cài đặt: goroutine xác nhận xong → pump che giá trị
	wmAppAclConfirm = winapi.WM_APP + 8 // Cài đặt: goroutine xác nhận icacls xong → pump chạy icacls
)

// mainClassPrefix là tiền tố tên lớp cửa sổ chính; hậu tố "#N" làm nó DUY NHẤT cho mỗi App trong tiến trình
// (RegisterClassExW chỉ đăng ký được một lần mỗi tên, mà wndProc là của từng App). Giám sát khởi động
// (cmd/ath-shell/supervise.go) tìm cửa sổ theo TIỀN TỐ này.
const mainClassPrefix = "AthShellMainWindow"

// mainClassSeq đếm số lớp đã đăng ký ⇒ tên lớp khác nhau giữa các App (test `-count=N` tạo N App).
var mainClassSeq atomic.Int32

// SỐ ĐO BỐ CỤC (P9-shell8b) — lấy từ ảnh Figma đã duyệt (build/p9/_figma_launcher_claude.png): cửa sổ hẹp,
// xếp DỌC các thẻ, thẻ cuối là vùng LOG tối. Bề rộng 520 px; chiều cao đủ cho 5 thẻ + vùng log ~150 px.
const (
	mainW        = 520
	mainH        = 800
	logKeepLines = 400

	// P9-shell10 (VIỆC L1): kích thước KHỞI TẠO bị cap theo VÙNG LÀM VIỆC (xem capSizeToWorkArea) — máy chủ
	// dự án: màn 1366×768, vùng làm việc 1366×738 (taskbar 30 px) ⇒ 800 px chiều cao KHÔNG bao giờ vừa.
	// Lề 40 ngang / 60 dọc để cửa sổ vẫn thấy được viền mà kéo.
	mainWorkMarginX = 40
	mainWorkMarginY = 60
	// mainMinW/mainMinH: SÀN kích thước vùng khách cho WM_GETMINMAXINFO (VIỆC L2: "không co xấu"). Chiều
	// cao thực dùng thêm mức mà bố cục THU GỌN cần (mainMinTrack) — 520 chỉ là sàn của brief.
	mainMinW = 460
	mainMinH = 520

	// Hình học khối (8px grid co giãn theo thiết kế):
	cardMarginX  = 14 // lề ngoài của thẻ so với mép cửa sổ
	cardPadX     = 14 // padding trong thẻ (trái/phải)
	cardPadTop   = 12 // padding trên của thẻ (tính từ mép thẻ tới tiêu đề nhóm)
	cardPadBot   = 14 // padding dưới của thẻ
	groupTitleH  = 20 // chiều cao dòng tiêu đề nhóm
	rowH         = 22 // chiều cao một dòng nhãn+giá trị
	labelColW    = 96 // bề rộng cột NHÃN ("MODE", "EQUITY"…)
	gapCards     = 8  // khoảng cách giữa hai thẻ
	btnH         = 40 // chiều cao nút (cao hơn bản cũ 34: ảnh Figma dùng nút dày, dễ bấm)
	btnGapX      = 10 // khoảng cách ngang giữa hai nút trong cùng hàng
	headerH      = 38 // vùng đầu cửa sổ (đèn + tiêu đề + phụ đề)
	topMargin    = 10
	bottomMargin = 10
	ledSize      = 12 // đèn trạng thái = CHẤM TRÒN 12 px (vẽ bằng owner-draw, xem paint.go drawItem)

	// refreshDebounce: khoảng cách TỐI THIỂU giữa hai lượt loader refresh (phá vòng phản hồi
	// "wake → refresh" — xem dashboardWatcher). Lần gọi trong khoảng này bị BỎ (nhịp timer/wake
	// dày hơn sẽ không dồn I/O lên đĩa). Yêu cầu full (nút "Làm mới") luôn được thông qua.
	refreshDebounce = 2 * time.Second
)

// Đèn trạng thái: màu nay lấy từ TOKEN (theme.go: colLedOn/colLedOff/colLedIdle) — không còn ba hằng số
// rời ở đây. QUAN TRỌNG: COLORREF là 0x00BBGGRR (KHÔNG phải RGB!) — lần đầu tôi truyền 0xFF20A020 và đèn
// "xanh" hiện ra MÀU XANH DƯƠNG trong ảnh chụp thật; nay mọi màu đi qua rgb() trong theme.go.
var (
	ledGreen = colLedOn
	ledRed   = colLedOff
	ledGray  = colLedIdle
)

// App là toàn bộ trạng thái của vỏ.
type App struct {
	Root paths.Root

	hInst uintptr
	// Font: 3 handle dùng CHUNG cho cả vỏ (cửa sổ chính + Cài đặt) — tạo MỘT LẦN ở createGDI (paint.go).
	// font = Segoe UI 9pt · fontBold = Segoe UI Semibold 10pt (tiêu đề nhóm) · fontMono = mono cho vùng LOG.
	font     uintptr
	fontBold uintptr
	fontMono uintptr
	// monoF: TÊN font mono thật sự có trên máy (Cascadia Mono/Consolas) — ghi vào log để kiểm chứng.
	monoF string
	// className: tên lớp cửa sổ chính của CHÍNH App này (duy nhất trong tiến trình — xem mainClassPrefix).
	className string
	// brushWindow = cọ nền cửa sổ (token colBg). KHÔNG còn COLOR_BTNFACE: nền xám của hệ thống chính là
	// thứ tạo ra "cửa sổ trắng/xám" mà chủ dự án chê.
	brushWindow uintptr
	// brushCache: màu → cọ, tạo ĐỦ một lần ở createGDI. Trong lúc xử lý message CHỈ ĐỌC cache (luật chống
	// tạo handle GDI trên luồng pump — xem paint.go).
	brushCache  map[uint32]uintptr
	brushMisses atomic.Int32
	// penCache/nullPen (P9-shell8b): BÚT cho viền thẻ/nút bo góc (RoundRect vẽ bằng bút+cọ đang chọn trong
	// DC, không nhận màu) — cũng tạo ĐỦ một lần ở createGDI, lúc vẽ chỉ đọc. `penMisses` phải LUÔN = 0.
	penCache  map[uint32]uintptr
	nullPen   uintptr // GetStockObject(NULL_PEN) — "không viền" cho đèn/thẻ không viền
	penMisses atomic.Int32
	// cards: hình chữ nhật các THẺ của cửa sổ chính (viền bo 10 px vẽ trong WM_PAINT). Ghi MỘT LẦN ở
	// createControls (cùng luồng pump) rồi chỉ đọc khi vẽ — không cấp phát, không tính lại mỗi WM_PAINT.
	cards []cardRect
	// logColored: vùng LOG có phải RICH EDIT (tô được màu từng dòng) hay đã lùi về EDIT thuần.
	logColored bool
	// cursorArrow: IDC_ARROW nạp MỘT LẦN ⇒ WM_SETCURSOR chỉ còn SetCursor (không nạp lại con trỏ).
	cursorArrow uintptr
	// darkTitleOK: đã tắt được thanh tiêu đề SÁNG của Windows (DwmSetWindowAttribute) — xem paint.go.
	darkTitleOK atomic.Bool
	// roles/btnKinds: vai trò màu + kiểu owner-draw của từng control (tra theo HWND khi nhận
	// WM_CTLCOLOR*/WM_DRAWITEM). Chỉ ghi/đọc trên luồng pump.
	roles    map[uintptr]ctlRole
	btnKinds map[uintptr]btnStyle

	// (shell7 · VIỆC B) ĐO LỆNH Win32: xem win32call.go. callID/callAt là hai atomic KHÔNG cấp phát, cho
	// báo cáo chẩn đoán biết pump đang kẹt Ở LỆNH NÀO (bản shell5 chỉ biết message, nên không phân biệt
	// được "DefWindowProc mở vòng modal" với "SendMessage chéo luồng" hay "chờ handle con").
	callID atomic.Int32 // 0 = không có lệnh nào đang chạy
	callAt atomic.Int64 // UnixNano lúc bắt đầu lệnh
	diagOn bool         // ARGX_SHELL_DIAG: ghi log chi tiết lệnh > 20 ms
	// defProcFn: SEAM cho test (mặc định winapi.DefWindowProcW.Call). Test thay bằng stub để CHỨNG MINH
	// các message đã cắt (WM_NCLBUTTONDOWN/HTCAPTION, SC_MOVE, WM_SETCURSOR/HTCLIENT) KHÔNG rơi xuống
	// DefWindowProc — đường duy nhất chứa vòng lặp modal kéo cửa sổ.
	defProcFn    func(hwnd uintptr, msg uint32, wparam, lparam uintptr) uintptr
	defProcCount atomic.Int32
	defProcNC    atomic.Int32
	// Đường KÉO CỬA SỔ CHUẨN (drag.go) + bộ đếm chứng minh:
	//   captionDragRePosted — lượt bấm thanh tiêu đề đã được vỏ nạp lại (PostMessage) và đang chờ Windows kéo;
	//   winDragPosts        — số lượt vỏ nạp lại message (bằng chứng nhận ĐÚNG trường wParam=HTCAPTION);
	//   winDragHanded       — số lượt đã chuyển xuống DefWindowProc (= Windows đã nhận để tự kéo).
	captionDragRePosted atomic.Bool
	winDragPosts        atomic.Int32
	winDragHanded       atomic.Int32
	enterSizeMoveSeen   atomic.Int32
	setCursorHandled    atomic.Int32
	// (P9-shell11 · V1) Bằng chứng cho "nội dung không bị mất": đếm số lượt vỏ TRẢ LỜI WM_PAINT và
	// WM_PRINTCLIENT. Khi Windows dựng lại nội dung (kể cả trong vòng lặp dời cửa sổ), printSeen phải
	// TĂNG — nếu đường WM_PRINTCLIENT bị ai đó gỡ đi thì con số này đứng yên và test kéo (shell11_test.go)
	// chỉ ra ngay. Cả hai chỉ là atomic.Int32 (không cấp phát, không khoá) nên không ảnh hưởng luật
	// "< 100 ms / thao tác pump".
	paintSeen  atomic.Int32
	printSeen  atomic.Int32
	eraseSeen  atomic.Int32
	callStatMu sync.Mutex
	slowCalls  []slowCall

	hwnd uintptr
	// clientW/clientH: kích thước VÙNG KHÁCH thật (hệ toạ độ của toàn bộ bố cục) — ghi lúc CreateWindow sau
	// AdjustWindowRectEx; test cửa sổ thật đối chiếu với mainW/mainH, log cũng in ra để soi nhanh.
	// P9-shell10: cập nhật lại ở MỖI WM_SIZE ⇒ đây là kích thước hiện tại, không phải của lượt tạo.
	clientW, clientH int
	// (VIỆC L2) place/layoutReady/layoutW/layoutH: bảng bố cục (khoá hình học → hwnd) để WM_SIZE sắp lại
	// control mà KHÔNG tạo lại chúng; layoutReady chặn WM_SIZE bắn trong lúc createControls còn dở.
	// layoutLogAt giới hạn nhịp ghi log khi kéo dãn (WM_SIZE bắn hàng trăm lần mỗi lượt kéo).
	place                                            []place
	layoutReady                                      bool
	layoutW                                          int
	layoutH                                          int
	layoutLogAt                                      time.Time
	layoutRuns                                       atomic.Int32
	led                                              uintptr
	edLog                                            uintptr
	edCyc                                            uintptr
	edInt                                            uintptr
	stBot                                            uintptr
	stMode                                           uintptr
	stTier                                           uintptr
	stEq                                             uintptr
	stDep                                            uintptr
	stRun                                            uintptr
	stNote                                           uintptr
	stSub                                            uintptr // phụ đề đầu cửa sổ (idStSub)
	btnDash, btnStart, btnStop, btnSettings, btnExit uintptr

	bot  *procs.Managed
	dash *procs.Managed

	cbMain uintptr

	queueMu sync.Mutex
	queue   []string

	logMu   sync.Mutex
	logPath string

	mu             sync.Mutex
	ledColor       uint32
	logLines       int
	tailLog        []string
	botLinesShown  int
	dashLinesShown int
	lastErr        string
	traceOn        bool

	// Luồng điều khiển THOÁT: ctx bị huỷ khi cửa sổ đóng ⇒ mọi wait nền (probe /health, watcher,
	// waitDashboardThenOpen) thoát ngay, không còn goroutine bơm message vào cửa sổ đã chết.
	ctx     context.Context
	cancel  context.CancelFunc
	exiting atomic.Bool

	// busy = đang có hành động nền (nút bị disable). GHI TỪ GOROUTINE NỀN được ⇒ phải atomic
	// (trước đây là bool thường — data race thật với onStopBot).
	busy atomic.Bool
	// restartNeeded được ghi từ startCore (goroutine nền) và đọc khi vẽ ⇒ atomic.
	restartNeeded atomic.Bool
	// noDialogs: seam CHỈ cho test (mặc định false, bản chạy thật không bao giờ bật) — để test đi qua
	// được các đường có hộp thoại (Lưu/Xoá khoá/Bật LIVE) mà không treo chờ người bấm.
	noDialogs atomic.Bool

	// Gate debounce của refresh: pump chỉ ĐẶT yêu cầu, loader nền (MỘT luồng duy nhất — in-flight
	// chống chồng) đọc đĩa rồi lưu snapshot. Phá vòng phản hồi wake→refresh (ui.go cũ :851).
	gate refreshGate

	// Hàng đợi kết quả hành động nền → pump (xem uiAction/post/drainActions).
	actionMu sync.Mutex
	actions  []*uiAction

	// Snapshot trạng thái đèn do loader nền cập nhật; pump chỉ ĐỌC khi vẽ (không đụng đĩa/mạng).
	snapMu sync.Mutex
	snap   refreshSnap

	// Ảnh chụp dashboard-dang-chạy do goroutine nền cập nhật (KHÔNG bao giờ gọi HTTP trên luồng UI —
	// xem ghi chú ở dashboardWatcher).
	probeMu  sync.Mutex
	dashUp   bool
	dashBase string
	probedAt time.Time

	// (B) envSnapshot: MỘT bản .env dùng chung. Loader (computeSnap) đọc .env đúng MỘT lần mỗi lượt
	// rồi storeEnv; dashboardBase/watcher/checklist chỉ đọc từ bộ nhớ — hết đọc lại đĩa lặp
	// (bản cũ: dashboardBase envfile.Load MỖI lần gọi, watcher đọc lại mỗi 3s, computeSnap đọc 2 lần/lượt,
	// refreshChecklist đọc đĩa ngay khi mở Cài đặt — tất cả đều là I/O trên luồng pump).
	envMu       sync.Mutex
	envSnapshot *envfile.File
	envSnapAt   time.Time

	// (D) pumpGuard — xem guard.go. guardHandler: tên handler đang chạy trên pump (ghi từ pump trong
	// guardRun, đọc từ goroutine guard ⇒ atomic.Value); guardLastResp: lần cuối pump trả lời probe;
	// guardArmed: BẬT NGAY khi có hwnd (P9-shell4 — bản cũ chỉ bật sau phản hồi đầu tiên nên mọi kẹt
	// trong lúc tạo cửa sổ/control là im lặng tuyệt đối).
	guardHandler  atomic.Value
	guardLastResp atomic.Int64
	guardArmed    atomic.Bool
	// guardArmedAt: thời điểm arm (UnixNano) — MỐC ĐO im lặng cho tới khi có phản hồi thật đầu tiên
	// (xem guardBase: thiếu nó ⇒ nhịp probe đầu báo kẹt giả tính từ 1970, đã gặp thật ở shell.log).
	guardArmedAt atomic.Int64
	// autoDumps: số lần guard TỰ ghi logs/goroutines.txt khi phát hiện kẹt (nút "Chẩn đoán" không bấm
	// được lúc pump kẹt) — chặn ở guardAutoDumpMax để không bão đĩa.
	autoDumps atomic.Int32

	// (D2) currentMsg + top-100 message chậm — xem diag.go. currentMsg ghi ở ENTRY của MỌI wndProc
	// (cả 2 cửa sổ) và ở mọi giai đoạn không-message ⇒ guard báo được ĐÍCH DANH thủ phạm.
	currentMsg atomic.Value // msgInfo
	// lastSlowHandler: tên handler có guardRun vừa chạy > 1 s — để dòng log "PUMP CHẬM" của message bao
	// ngoài vẫn nêu được tên handler (guardRun đã trả về trước khi wndProc ghi log).
	lastSlowHandler atomic.Value // string
	msgStatMu       sync.Mutex
	slowMsgs        []slowMsg

	// Đếm handle đã tạo — bằng chứng cho audit "1 font dùng chung, N control" (đọc trong log + test).
	fontCreates atomic.Int32
	ctrlCreated atomic.Int32

	settings *settingsWindow
}

// refreshSnap là kết quả MỘT lượt loader refresh: mọi thứ pump cần để vẽ, đã đọc xong đĩa.
type refreshSnap struct {
	mode       string
	envErr     string
	summary    *botstate.Summary
	summaryErr string
	status     *botstate.StatusLine
	th         botstate.Thresholds
	base       string
	baseErr    error
	notes      []string
	lights     botstate.Lights
	// fullLines: 60 dòng cuối paper.log của lượt FULL — pump đổ vào vùng log rồi xoá.
	fullLines []string
}

// NewApp tạo App (chưa tạo cửa sổ).
func NewApp(root paths.Root) *App {
	a := &App{Root: root, ledColor: ledGray}
	a.roles = map[uintptr]ctlRole{}
	a.btnKinds = map[uintptr]btnStyle{}
	a.brushCache = map[uint32]uintptr{}
	// (shell7) Đo lệnh Win32 + cờ chẩn đoán (ARGX_SHELL_DIAG) + đường DefWindowProc mặc định.
	a.diagOn = diagCallsOn()
	a.defProcFn = func(hwnd uintptr, msg uint32, wparam, lparam uintptr) uintptr {
		r, _, _ := winapi.DefWindowProcW.Call(hwnd, uintptr(msg), wparam, lparam)
		return r
	}
	a.ctx, a.cancel = context.WithCancel(context.Background())
	a.traceOn = os.Getenv("ARGX_SHELL_TRACE") == "1"
	if exe, err := os.Executable(); err == nil {
		dir := filepath.Join(filepath.Dir(exe), "logs")
		if err := os.MkdirAll(dir, 0o755); err == nil {
			a.logPath = filepath.Join(dir, "shell.log")
		}
	}
	a.bot = procs.New("bot")
	a.dash = procs.New("dashboard")
	a.cbMain = syscall.NewCallback(a.wndProc)
	a.bot.OnChange = func() { a.wake() }
	a.dash.OnChange = func() { a.wake() }
	return a
}

func (a *App) wake() {
	if a.hwnd != 0 {
		winapi.PostMessageW.Call(a.hwnd, wmAppDrain, 0, 0)
	}
	if a.settings != nil && a.settings.hwnd != 0 {
		winapi.PostMessageW.Call(a.settings.hwnd, wmAppDrain, 0, 0)
	}
}

// Logf ghi một dòng vào vùng log của vỏ (an toàn từ mọi goroutine) VÀ vào file
// `<thư mục .exe>/logs/shell.log` (giúp chẩn đoán khi cửa sổ không mở được; không chứa bí mật).
func (a *App) Logf(format string, args ...interface{}) {
	line := fmt.Sprintf(format, args...)
	stamped := time.Now().Format("2006-01-02 15:04:05.000") + " " + line
	a.logToFile(stamped)
	a.queueMu.Lock()
	a.queue = append(a.queue, line)
	a.queueMu.Unlock()
	a.wake()
}

// logToFile ghi log vỏ ra file (một cửa duy nhất, không bao giờ in giá trị bí mật vì người gọi chỉ
// truyền tên trường/chuỗi đã cắt).
func (a *App) logToFile(line string) {
	if a.logPath == "" {
		return
	}
	a.logMu.Lock()
	defer a.logMu.Unlock()
	fh, err := os.OpenFile(a.logPath, os.O_CREATE|os.O_APPEND|os.O_WRONLY, 0o600)
	if err != nil {
		return
	}
	defer fh.Close()
	_, _ = fh.WriteString(line + "\r\n")
}

func (a *App) enqueue(lines ...string) {
	a.queueMu.Lock()
	a.queue = append(a.queue, lines...)
	a.queueMu.Unlock()
	a.wake()
}

// trace ghi một dòng chẩn đoán vào file log của vỏ (bật bằng ARGX_SHELL_TRACE=1).
func (a *App) trace(msg string) {
	if !a.traceOn {
		return
	}
	a.logToFile(time.Now().Format("2006-01-02 15:04:05.000") + " TRACE " + msg)
}

// tracef ghi trace có tham số.
func (a *App) tracef(format string, args ...interface{}) {
	if !a.traceOn {
		return
	}
	a.trace(fmt.Sprintf(format, args...))
}

func (a *App) drain() []string {
	a.queueMu.Lock()
	defer a.queueMu.Unlock()
	out := a.queue
	a.queue = nil
	return out
}

// createFont tạo MỘT font theo (cao, độ đậm, tên họ font) — mọi font của vỏ đều đi qua đây.
//
// LUẬT (P9-shell4 → shell6, audit CreateFont): CHỈ 3 font cho CẢ vỏ (chữ thường Segoe UI 9pt · tiêu đề
// Segoe UI Semibold 10pt · LOG mono 9pt), tạo MỘT lần trong `createGDI` (gọi từ CreateWindow) và dùng
// chung cho mọi control của cả cửa sổ chính lẫn màn cài đặt. Tuyệt đối không tạo font trong vòng lặp tạo
// control (mỗi font là một handle GDI + I/O nạp font ⇒ chục control là hàng chục lần I/O font trên luồng
// pump). `fontCreates` đếm để test + log chứng minh điều đó; `CreateFontW` chỉ được xuất hiện ĐÚNG MỘT
// lần trong cả gói ui (có test tĩnh).
func createFont(height int32, weight int32, face string) uintptr {
	h, _, _ := winapi.CreateFontW.Call(
		uintptr(height), 0, 0, 0, uintptr(weight),
		0, 0, 0, winapi.DEFAULT_CHARSET, 0, 0, 0, 0,
		winapi.Ptr(unsafe.Pointer(winapi.UTF16(face))))
	return h
}

// Init nạp control chuẩn + DPI aware (không bị mờ trên màn hình scale).
func Init() {
	winapi.SetProcessDPIAware.Call()
	icc := winapi.INITCOMMONCONTROLSEX{DwSize: uint32(unsafe.Sizeof(winapi.INITCOMMONCONTROLSEX{})), DwICC: 0x0000FF00}
	winapi.InitCommonControlsEx.Call(winapi.Ptr(unsafe.Pointer(&icc)))
}

// CreateWindow dựng cửa sổ chính + các control.
//
// P9-shell4: mọi giai đoạn của hàm này đều để lại dấu vết (markPhase + đo ms + log). Bản cũ im lặng
// hoàn toàn giữa "cửa sổ chính đã tạo" và "đã tạo xong control" ⇒ kẹt đúng trong khoảng đó là kẹt
// KHÔNG có bằng chứng nào (và guard chưa arm nên cũng không báo).
func (a *App) CreateWindow() error {
	a.markPhase("chính", "CreateWindow/bắt đầu")
	a.hInst = winapi.ModuleHandle()
	// (shell6/7 VIỆC A) 3 font + cọ cho MỌI token + con trỏ: tạo MỘT LẦN ở đây, trước message loop.
	a.createGDI()

	// (P9-shell7) Tên lớp DUY NHẤT cho mỗi App: RegisterClassExW chỉ đăng ký được MỘT lần cho mỗi tên trong
	// một tiến trình, mà con trỏ wndProc là CỦA TỪNG App ⇒ dùng lại một tên cho App thứ hai là trỏ message
	// vào wndProc đã chết (thấy thật khi chạy `go test -count=2`). Giám sát khởi động (supervise.go) nhận
	// diện theo TIỀN TỐ nên vẫn tìm đúng cửa sổ.
	a.className = fmt.Sprintf("%s#%d", mainClassPrefix, mainClassSeq.Add(1))
	className := a.className
	wc := winapi.WNDCLASSEXW{
		CbSize:        uint32(unsafe.Sizeof(winapi.WNDCLASSEXW{})),
		LpfnWndProc:   a.cbMain,
		HInstance:     a.hInst,
		LpszClassName: winapi.UTF16(className),
		// (P9-shell11 · V1) NỀN LỚP = NULL: vỏ TỰ vẽ nền (WM_ERASEBKGND tô colBg rồi trả 1; WM_PAINT/
		// WM_PRINTCLIENT vẽ thẻ bo góc). Vì sao đổi từ cọ kem sang NULL: để KHÔNG còn đường nào cho
		// Windows (hoặc DefWindowProc) tự tô nền bằng cọ của lớp — mọi pixel nền phải đến từ theme.
		// Đo được: WM_ERASEBKGND của vỏ luôn trả 1 nên cọ lớp vốn không được dùng; nay bất biến ấy
		// KIỂM ĐƯỢC từ ngoài bằng GetClassLongPtrW(GCLP_HBRBACKGROUND) == 0 (xem shell11_test.go).
		HbrBackground: 0,
	}
	wc.HCursor = a.cursorArrow
	if r, _, err := winapi.RegisterClassExW.Call(winapi.Ptr(unsafe.Pointer(&wc))); r == 0 {
		return fmt.Errorf("RegisterClassExW: %v", err)
	}

	a.markPhase("chính", "CreateWindow/CreateWindowExW")
	// WS_CLIPCHILDREN (P9-shell8b): vùng khách của cha KHÔNG gồm vùng control con ⇒ WM_PAINT vẽ THẺ BO GÓC
	// mà không chồng lên control/vùng LOG, và các control tự tô nền đúng khối chứa nó (ctlColor trả cọ nền
	// tương ứng ở chế độ OPAQUE — xem paint.go).
	// (VIỆC L2) WS_THICKFRAME: cửa sổ KÉO DÃN được bằng viền — DefWindowProc tự lo phần kéo viền, còn
	// đường kéo THANH TIÊU ĐỀ của vỏ (drag.go: ReleaseCapture + PostMessage) không xung đột vì nó chỉ chạy
	// khi hit-test = HTCAPTION, không phải HTLEFT/HTTOP… (xem test cửa sổ thật).
	// (VIỆC L3) WS_MAXIMIZEBOX: nút PHÓNG TO trên tiêu đề (WS_MINIMIZEBOX đã có từ trước).
	style := mainStyleBits()
	title := "ATH Bot — Vỏ phần mềm (PAPER) · " + a.Root.Dir
	// KÍCH THƯỚC CỬA SỔ vs KÍCH THƯỚC KHÁCH (bẫy THẬT, phát hiện bằng ảnh chụp của bản chạy): bố cục tính
	// theo VÙNG KHÁCH 520×800, nhưng `CreateWindowExW` nhận kích thước CỬA SỔ (kể cả tiêu đề + viền) ⇒ đáy
	// bố cục bị cắt và dưới thẻ LOG còn ~70 px nền trắng. AdjustWindowRectEx đổi ngược lại cho đúng.
	//
	// (VIỆC L1) CỬA SỔ QUÁ CỠ: vùng khách 520×800 ⇒ cửa sổ 536×839, mà màn hình chủ dự án chỉ 1366×768
	// (vùng làm việc 738) ⇒ Windows tự cắt còn 536×788 và cửa sổ vẫn thò xuống dưới taskbar. Nay kích thước
	// KHỞI TẠO bị CAP theo vùng làm việc: rộng ≤ workW-40, cao ≤ workH-60 (đúng công thức brief), và vị trí
	// được kéo vào trong vùng đó.
	work := winapi.WorkAreaRect()
	cw, ch := windowSizeForClient(mainW, mainH, style)
	cwCap, chCap := capSizeToWorkArea(cw, ch, int(work.Right-work.Left), int(work.Bottom-work.Top), mainWorkMarginX, mainWorkMarginY)
	wx, wy := clampPosToWorkArea(40, 40, cwCap, chCap, work)
	a.logToFile(fmt.Sprintf("%s cửa sổ chính: xin %dx%d (khách %dx%d thiết kế) → CAP theo vùng làm việc %dx%d ⇒ cửa sổ %dx%d tại (%d,%d)",
		ts(), cw, ch, mainW, mainH, work.Right-work.Left, work.Bottom-work.Top, cwCap, chCap, wx, wy))
	cw, ch = cwCap, chCap
	hwnd, _, err := winapi.CreateWindowExW.Call(
		0, winapi.Ptr(unsafe.Pointer(winapi.UTF16(className))),
		winapi.Ptr(unsafe.Pointer(winapi.UTF16(title))),
		style, uintptr(wx), uintptr(wy), uintptr(cw), uintptr(ch), 0, 0, a.hInst, 0)
	if hwnd == 0 {
		return fmt.Errorf("CreateWindowExW: %v", err)
	}
	a.hwnd = hwnd
	// ĐO VÙNG KHÁCH THẬT (hệ toạ độ của TOÀN BỘ bố cục) — KHÔNG tin công thức: AdjustWindowRectEx xin
	// 536×839 nhưng máy này cấp cửa sổ 536×788 (vùng khách 520×749, tức 51 px thấp hơn thiết kế), đã đo
	// bằng _probe_win_metrics.py trên bản đóng gói. Vì vậy: (1) ghi lại số THẬT vào clientW/clientH, và
	// (2) createControls co bố cục theo số đó ⇒ thẻ + vùng LOG luôn nằm GỌN trong cửa sổ, không bao giờ bị
	// cắt ở đáy (bản trước đây giả định 520×800 nên đáy thẻ LOG tràn khỏi vùng khách).
	var wrNow, client winapi.RECT
	winapi.GetWindowRect.Call(a.hwnd, winapi.Ptr(unsafe.Pointer(&wrNow)))
	winapi.GetClientRect.Call(a.hwnd, winapi.Ptr(unsafe.Pointer(&client)))
	a.clientW, a.clientH = int(client.Right-client.Left), int(client.Bottom-client.Top)
	a.logToFile(fmt.Sprintf("%s kích thước: vùng khách THẬT %dx%d (thiết kế %dx%d) · cửa sổ THẬT %dx%d (xin %dx%d)",
		ts(), a.clientW, a.clientH, mainW, mainH,
		wrNow.Right-wrNow.Left, wrNow.Bottom-wrNow.Top, cw, ch))
	a.logToFile(fmt.Sprintf("%s bố cục sẽ co theo vùng khách thật (chênh %+d×%+d px so với thiết kế)",
		ts(), a.clientW-mainW, a.clientH-mainH))
	// ARM GUARD NGAY (P9-shell4): từ đây mọi khoảng lặng >1.5 s của pump — kể cả kẹt trong lúc tạo
	// control/ShowWindow TRƯỚC khi message loop chạy — đều bị báo kèm tên giai đoạn trong currentMsg.
	// Thanh tiêu đề theo theme SÁNG của thiết kế mới, ngay khi có hwnd (Windows vẽ nó bằng màu theme của
	// hệ điều hành — bản shell7 phải bật chế độ TỐI vì nền tối; nay nền kem nên phải đặt lại chế độ sáng).
	a.applyTitleBar(a.hwnd)
	a.guardArmed.Store(true)
	a.guardArmedAt.Store(time.Now().UnixNano())
	a.logToFile(time.Now().Format("2006-01-02 15:04:05.000") + " cửa sổ chính đã tạo — guard đã ARM")
	a.trace("createControls: bắt đầu")
	a.markPhase("chính", "CreateWindow/createControls")
	tControls := time.Now()
	a.createControls()
	controlsMs := time.Since(tControls)
	a.trace("createControls: xong")
	a.markPhase("chính", "CreateWindow/ShowWindow+UpdateWindow")
	tShow := time.Now()
	winapi.ShowWindow.Call(a.hwnd, winapi.SW_SHOWNORMAL)
	a.trace("ShowWindow: xong")
	winapi.UpdateWindow.Call(a.hwnd)
	a.trace("UpdateWindow: xong")
	showMs := time.Since(tShow)
	a.logToFile(fmt.Sprintf("%s đã tạo xong %d control sau %d ms; hiện cửa sổ + UpdateWindow %d ms; font dùng chung: %d handle (luật: 3 — thường/tiêu đề/LOG mono); cọ tạo sẵn: %d (tạo bù ngoài createGDI: %d)",
		time.Now().Format("2006-01-02 15:04:05.000"), a.ctrlCreated.Load(), controlsMs.Milliseconds(), showMs.Milliseconds(), a.fontCreates.Load(), len(a.brushCache), a.brushMissCount()))
	a.markPhase("chính", "CreateWindow/xong")
	a.Logf("[vỏ] gốc dự án: %s", a.Root.Dir)
	a.Logf("[vỏ] đọc cấu hình từ: %s (CHỈ ĐỌC khi hiển thị)", a.Root.EnvPath)
	// Lượt refresh ĐẦU TIÊN chạy ở goroutine nền (loader): trước đây refresh(true) đọc tới ~768KB
	// đĩa NGAY TẠI ĐÂY — trước cả khi message loop bắt đầu ⇒ cửa sổ vừa mở đã đứng (Not Responding).
	a.requestRefresh(true)
	a.logToFile(time.Now().Format("2006-01-02 15:04:05.000") + " đã lên lịch cập nhật đèn lần đầu (nền)")
	winapi.SetTimer.Call(a.hwnd, 1, 1200, 0)
	a.logToFile(time.Now().Format("2006-01-02 15:04:05.000") + " đã đặt timer 1200 ms")
	go a.dashboardWatcher()
	go a.pumpGuardLoop() // (D): theo dõi pump còn sống — log "PUMP BLOCKED trong handler X" nếu kẹt >1.5s
	return nil
}

func (a *App) ctrl(class, text string, style uintptr, x, y, w, h int, id int, font uintptr, exStyle uintptr) uintptr {
	a.ctrlCreated.Add(1) // đếm handle để log/kiểm chứng "N control, MỘT font dùng chung"
	a.tracef("ctrl: tạo %s id=%d text=%q", class, id, text)
	hwnd, _, _ := winapi.CreateWindowExW.Call(
		exStyle,
		winapi.Ptr(unsafe.Pointer(winapi.UTF16(class))),
		winapi.Ptr(unsafe.Pointer(winapi.UTF16(text))),
		winapi.WS_CHILD|winapi.WS_VISIBLE|style,
		uintptr(x), uintptr(y), uintptr(w), uintptr(h),
		a.hwnd, uintptr(id), a.hInst, 0)
	a.tracef("ctrl: xong %s id=%d hwnd=%d", class, id, hwnd)
	if hwnd != 0 && font != 0 {
		a.tracef("ctrl: WM_SETFONT %s id=%d", class, id)
		winapi.SendMessageW.Call(hwnd, winapi.WM_SETFONT, font, 1)
		a.tracef("ctrl: WM_SETFONT xong id=%d", id)
	}
	return hwnd
}

// createControls dựng TOÀN BỘ giao diện cửa sổ chính theo ảnh Figma đã duyệt: đầu cửa sổ (đèn tròn + tiêu
// đề + phụ đề), 4 thẻ trắng bo 10 px (TRẠNG THÁI · CHẠY/DỪNG · KHOÁ & KẾT NỐI · NÂNG CAO) và 1 thẻ LOG tối.
//
// MỌI điều về màu/font/bút/cọ đã được chuẩn bị ở createGDI() (gọi từ CreateWindow, TRƯỚC message loop) —
// hàm này chỉ tạo control + gán VAI TRÒ màu; không tạo GDI object nào (test `brush/penMisses = 0` canh).
// Hình chữ nhật các thẻ được ghi vào `a.cards` để WM_PAINT vẽ nền+viền bo góc (không tính lại mỗi lượt vẽ).
func (a *App) createControls() {
	// Bố cục co theo VÙNG KHÁCH THẬT (đo ngay sau khi tạo cửa sổ, xem CreateWindow): nếu vùng khách hụt so
	// với thiết kế (DPI/màn hình nhỏ ⇒ đã bị CAP ở VIỆC L1), thẻ và vùng LOG vẫn nằm GỌN trong cửa sổ thay
	// vì bị cắt ở đáy (bộ số THU GỌN trong layout.go lo phần thiếu chỗ).
	winW, winH := mainW, mainH
	if a.clientW > 0 && a.clientH > 0 {
		winW, winH = a.clientW, a.clientH
	}
	// (VIỆC L2) Hình học lấy từ MỘT hàm thuần (layout.go). Toạ độ dùng lúc TẠO = toạ độ trong bảng
	// (`g.rects[khoá]`), và mỗi control được ghi vào `a.place` ⇒ WM_SIZE chỉ việc tính lại bảng rồi
	// MoveWindow (không tạo lại control ⇒ không mất nội dung ô nhập, không sinh hàng chục handle mỗi nhịp kéo).
	g := computeMainGeom(winW, winH)
	a.cards = g.cards
	a.place = a.place[:0]
	mk := func(key, class, text string, style uintptr, id int, font uintptr, exStyle uintptr) uintptr {
		rc := g.rects[key]
		h := a.ctrl(class, text, style, int(rc.Left), int(rc.Top), int(rc.Right-rc.Left), int(rc.Bottom-rc.Top), id, font, exStyle)
		a.place = append(a.place, place{key: key, hwnd: h})
		return h
	}

	// ---- ĐẦU CỬA SỔ: đèn trạng thái (CHẤM TRÒN, owner-draw) + tiêu đề + phụ đề ----
	// Đèn là nút BS_OWNERDRAW kiểu btnLed: STATIC không tự bo tròn được, còn ô chữ nhật màu xanh chính là
	// thứ bản shell7 để lại giữa nền kem. Bấm vào đèn KHÔNG làm gì (không có handler cho idLed).
	a.led = a.btnKind(mk("led", "BUTTON", "", winapi.BS_OWNERDRAW, idLed, 0, 0), btnLed)
	a.role(mk("head.title", "STATIC", "ATH Bot — trình điều khiển", winapi.SS_LEFT, -1, a.fontBold, 0), roleText)
	a.stSub = a.role(mk("head.sub", "STATIC", "MODE=… · vỏ cục bộ", winapi.SS_LEFT, idStSub, a.font, 0), roleMutedCtl)

	// ---- THẺ 1: TRẠNG THÁI (nhãn muted + giá trị đậm màu mực, mỗi cặp một dòng) ----
	a.role(mk("c1.title", "STATIC", "TRẠNG THÁI", winapi.SS_LEFT, -1, a.fontBold, 0), roleTitleCard)
	// cặp nhãn/giá trị: nhãn ở cột trái (labelColW), giá trị chiếm phần còn lại. Tên khoá hình học lấy từ
	// mainStatusKeys — hàm bố cục dùng CHÍNH danh sách đó, nên không thể lệch thứ tự.
	for _, k := range mainStatusKeys {
		a.role(mk("c1.lbl."+k, "STATIC", k, winapi.SS_LEFT, -1, a.font, 0), roleLabelCard)
		id := 0
		switch k {
		case "BOT":
			id = idStBot
		case "MODE":
			id = idStMode
		case "TIER":
			id = idStTier
		case "EQUITY":
			id = idStEq
		case "VỐN":
			id = idStDep
		case "DASHBOARD":
			id = idStRun
		}
		a.role(mk("c1.val."+k, "STATIC", "…", winapi.SS_LEFT, id, a.font, 0), roleValueCard)
	}
	// Dòng nhắc/lỗi (⚠ cần khởi động lại, lỗi .env…) — chữ terracotta đậm trên thẻ, không nhãn.
	a.role(mk("c1.note", "STATIC", "", winapi.SS_LEFT, idStNote, a.fontBold, 0), roleNoteCard)

	// ---- THẺ 2: CHẠY / DỪNG (lưới 2×2: nút phụ/nút CHÍNH · nút viền terracotta/nút phụ) ----
	a.role(mk("c2.title", "STATIC", "CHẠY / DỪNG", winapi.SS_LEFT, -1, a.fontBold, 0), roleTitleCard)
	a.btnKind(mk("c2.btn.dash", "BUTTON", "Mở dashboard", winapi.BS_OWNERDRAW, idBtnDashboard, a.font, 0), btnDefault)
	a.btnKind(mk("c2.btn.start", "BUTTON", "Chạy bot", winapi.BS_OWNERDRAW, idBtnStart, a.font, 0), btnPrimary)
	a.btnKind(mk("c2.btn.stop", "BUTTON", "Dừng bot", winapi.BS_OWNERDRAW, idBtnStop, a.font, 0), btnDanger)
	a.btnKind(mk("c2.btn.refresh", "BUTTON", "Làm mới", winapi.BS_OWNERDRAW, idBtnRefresh, a.font, 0), btnDefault)

	// ---- THẺ 3: KHOÁ & KẾT NỐI (một nút phụ rộng hết thẻ) ----
	a.role(mk("c3.title", "STATIC", "KHOÁ & KẾT NỐI", winapi.SS_LEFT, -1, a.fontBold, 0), roleTitleCard)
	a.btnKind(mk("c3.btn.settings", "BUTTON", "Cài đặt / Khoá & kết nối", winapi.BS_OWNERDRAW, idBtnSettings, a.font, 0), btnDefault)

	// ---- THẺ 4: NÂNG CAO (nút viền terracotta đậm — thao tác phá huỷ, không phải nút chính) ----
	a.role(mk("c4.title", "STATIC", "NÂNG CAO", winapi.SS_LEFT, -1, a.fontBold, 0), roleTitleCard)
	a.btnKind(mk("c4.btn.exit", "BUTTON", "Thoát (tắt cả hai)", winapi.BS_OWNERDRAW, idBtnExit, a.font, 0), btnDanger)

	// ---- THẺ 5: LOG (thẻ TỐI ẤM; vùng log nằm TRONG, chừa lề để thấy 4 góc bo) ----
	a.role(mk("c5.title", "STATIC", "LOG", winapi.SS_LEFT, -1, a.fontBold, 0), roleLogTitle)
	// createLogView chọn lớp (RICHEDIT50W → có màu từng dòng), có đường lui về EDIT, và tạo control QUA bảng
	// bố cục (khoá "c5.log") để vùng LOG cũng được sắp lại khi cửa sổ đổi kích thước.
	a.edLog = a.createLogView(func(class string, style uintptr, id int, font uintptr) uintptr {
		return mk("c5.log", class, "", style, id, font, 0)
	}, idEdLog, a.fontMono)

	// Giữ handle các control để bật/tắt/vẽ theo trạng thái (tìm theo id — xem findControl).
	a.stBot = a.findControl(idStBot)
	a.stMode = a.findControl(idStMode)
	a.stTier = a.findControl(idStTier)
	a.stEq = a.findControl(idStEq)
	a.stDep = a.findControl(idStDep)
	a.stRun = a.findControl(idStRun)
	a.stNote = a.findControl(idStNote)
	a.btnDash = a.findControl(idBtnDashboard)
	a.btnStart = a.findControl(idBtnStart)
	a.btnStop = a.findControl(idBtnStop)
	a.btnSettings = a.findControl(idBtnSettings)
	a.btnExit = a.findControl(idBtnExit)

	// (VIỆC L2) Từ đây WM_SIZE được phép sắp lại: đặt lần đầu qua ĐÚNG hàm mà resize dùng ⇒ bố cục lúc tạo
	// và lúc kéo dãn không thể lệch nhau (một nguồn sự thật).
	a.layoutReady = true
	gg := a.layoutControls(winW, winH)
	a.logToFile(fmt.Sprintf("%s bố cục: vùng khách %dx%d (thiết kế %dx%d) · %d thẻ · vùng LOG cao %d px (lớp %s)",
		ts(), gg.W, gg.H, mainW, mainH, gg.cardCount, gg.logH, map[bool]string{true: "RICHEDIT50W", false: "EDIT"}[a.logColored]))
}

// btnID ánh xạ NHÃN nút → mã điều khiển (WM_COMMAND gửi id, không gửi nhãn). Bảng này là bản DUY NHẤT:
// nhãn hiện ra (đúng ảnh Figma) và id xử lý sự kiện không thể lệch nhau vì cùng một chỗ khai báo.
func btnID(label string) int {
	switch label {
	case "Mở dashboard":
		return idBtnDashboard
	case "Chạy bot":
		return idBtnStart
	case "Dừng bot":
		return idBtnStop
	case "Làm mới":
		return idBtnRefresh
	}
	return -1
}

// cardRect là hình chữ nhật một THẺ của cửa sổ chính (Dark = thẻ LOG tối ấm).
type cardRect struct {
	Rect winapi.RECT
	Dark bool
}

// newCard dựng cardRect từ toạ độ int (RECT của Win32 dùng int32) — một chỗ đổi kiểu, không rải ép kiểu.
func newCard(x, top, w, bottom int, dark bool) cardRect {
	return cardRect{
		Dark: dark,
		Rect: winapi.RECT{Left: int32(x), Top: int32(top), Right: int32(x + w), Bottom: int32(bottom)},
	}
}

// findControl lấy handle control con theo id (vì CreateWindowExW ở trên không lưu lại).
func (a *App) findControl(id int) uintptr {
	h, _, _ := winapi.User32.NewProc("GetDlgItem").Call(a.hwnd, uintptr(id))
	return h
}

// Run vòng lặp thông điệp.
func (a *App) Run() int {
	var msg winapi.MSG
	for {
		r, _, _ := winapi.GetMessageW.Call(winapi.Ptr(unsafe.Pointer(&msg)), 0, 0, 0)
		if int32(r) <= 0 {
			break
		}
		winapi.TranslateMessage.Call(winapi.Ptr(unsafe.Pointer(&msg)))
		winapi.DispatchMessageW.Call(winapi.Ptr(unsafe.Pointer(&msg)))
	}
	return 0
}

// messageBox hiện hộp thoại tiếng Việt.
//
// noDialogs: seam CHỈ cho test (không bao giờ bật trong bản chạy thật) — test phải chạy được các đường
// có hộp thoại mà KHÔNG treo chờ người bấm. Trả IDNO = "người dùng chọn Không" (hành vi an toàn: mọi
// confirm() ⇒ false).
func (a *App) messageBox(title, text string, flags uintptr) int {
	if a.noDialogs.Load() {
		a.logToFile(fmt.Sprintf("%s [test] bỏ qua hộp thoại %q (noDialogs)", ts(), title))
		return winapi.IDNO
	}
	r, _, _ := winapi.MessageBoxW.Call(a.hwnd,
		winapi.Ptr(unsafe.Pointer(winapi.UTF16(text))),
		winapi.Ptr(unsafe.Pointer(winapi.UTF16(title))), flags)
	return int(r)
}

func (a *App) confirm(title, text string) bool {
	return a.messageBox(title, text, winapi.MB_YESNO|winapi.MB_ICONQUESTION) == winapi.IDYES
}

func (a *App) setText(hwnd uintptr, text string) {
	if hwnd == 0 {
		return
	}
	a.tracef("setText hwnd=%d len=%d", hwnd, len(text))
	winapi.SetWindowTextW.Call(hwnd, winapi.Ptr(unsafe.Pointer(winapi.UTF16(text))))
	a.tracef("setText xong hwnd=%d", hwnd)
}

func (a *App) getText(hwnd uintptr) string {
	if hwnd == 0 {
		return ""
	}
	n, _, _ := winapi.GetWindowTextLengthW.Call(hwnd)
	if n == 0 {
		return ""
	}
	buf := make([]uint16, n+2)
	winapi.GetWindowTextW.Call(hwnd, winapi.Ptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)))
	return syscall.UTF16ToString(buf)
}

// appendLog ghi thêm dòng vào vùng log (chỉ gọi từ luồng UI).
//
// P9-shell8b: mỗi dòng đi qua `insertLogLine` (logview.go) để được TÔ MÀU theo phân loại ở theme.go
// (xanh #7FB069 cho lượt chạy/thành công, amber #D9A05B cho cảnh báo/lỗi) — đúng ảnh Figma đã duyệt.
// Chi phí: 3 SendMessage tới control con của chính luồng này cho mỗi dòng (không I/O, không GDI object).
func (a *App) appendLog(lines []string) {
	if a.edLog == 0 || len(lines) == 0 {
		return
	}
	if a.logLines > logKeepLines {
		// Nén lại: giữ 200 dòng cuối để vùng log không phình vô hạn (RAM vẫn thấp).
		a.setLogText(joinTail(a.tailLog, 200))
	}
	for _, l := range lines {
		a.insertLogLine(a.edLog, l)
	}
	a.logLines += len(lines)
	a.tailLog = append(a.tailLog, lines...)
	if len(a.tailLog) > logKeepLines {
		a.tailLog = a.tailLog[len(a.tailLog)-logKeepLines:]
	}
}

// setLogText thay TOÀN BỘ nội dung vùng log (đường NÉN): xoá rồi chèn lại từng dòng qua đúng hàm tô màu
// ⇒ màu từng dòng vẫn đúng sau khi nén (SetWindowTextW trực tiếp sẽ xoá sạch định dạng rich edit).
func (a *App) setLogText(lines []string) {
	a.replaceLogText(a.edLog, lines)
	a.logLines = len(lines)
	a.tailLog = append([]string{}, lines...)
}

// refreshGate — gate debounce + chống chồng cho loader refresh (test độc lập, xem resp_test.go).
type refreshGate struct {
	mu          sync.Mutex
	last        time.Time
	loading     bool
	pending     bool
	fullPending bool
	min         time.Duration
}

// request nộp một yêu cầu refresh. Trả (launch, wantFull): launch=true ⇒ người gọi phải chạy loader
// (luôn MỘT luồng). Quy tắc:
//   - non-full trong `min` kể từ lượt trước ⇒ BỎ (debounce — phá vòng phản hồi wake→refresh);
//   - đang loading ⇒ KHÔNG chồng, chỉ ghi nhận pending (loader xong tự chạy nốt MỘT lượt);
//   - full luôn được thông qua (nút người dùng bấm không bị nuốt).
func (g *refreshGate) request(full bool, now time.Time) (launch bool, wantFull bool) {
	g.mu.Lock()
	defer g.mu.Unlock()
	if !full && now.Sub(g.last) < g.min {
		return false, false
	}
	g.last = now
	if full {
		g.fullPending = true
	}
	if g.loading {
		g.pending = true
		return false, false
	}
	g.loading = true
	wantFull = g.fullPending
	g.fullPending = false
	return true, wantFull
}

// done báo loader đã xong một lượt (tại `now`). Có pending ⇒ relaunch=true (vẫn chỉ MỘT luồng).
func (g *refreshGate) done(now time.Time) (relaunch bool, wantFull bool) {
	g.mu.Lock()
	defer g.mu.Unlock()
	g.last = now
	g.loading = false
	if !g.pending {
		return false, false
	}
	g.pending = false
	g.loading = true
	wantFull = g.fullPending
	g.fullPending = false
	return true, wantFull
}

// requestRefresh nộp yêu cầu refresh từ luồng UI (rẻ — không đụng đĩa). Gate cho phép ⇒ nổ loader
// ở goroutine nền. An toàn gọi từ goroutine khác (chỉ xoay mutex + nổ goroutine).
func (a *App) requestRefresh(full bool) {
	if a.gate.min == 0 {
		a.gate.min = refreshDebounce
	}
	if launch, wantFull := a.gate.request(full, time.Now()); launch {
		go a.refreshLoader(wantFull)
	}
}

// refreshLoader chạy Ở GOROUTINE NỀN: toàn bộ disk I/O nằm đây; pump không bao giờ chờ nó.
func (a *App) refreshLoader(full bool) {
	for {
		s := a.computeSnap(full)
		a.snapMu.Lock()
		a.snap = s
		a.snapMu.Unlock()
		relaunch, nextFull := a.gate.done(time.Now())
		a.wake() // bảo pump vẽ lại từ snapshot mới
		if !relaunch {
			return
		}
		full = nextFull
	}
}

// computeSnap đọc MỌI nguồn trạng thái (đĩa) — CHỈ gọi từ refreshLoader. Panic ở đây KHÔNG được
// treo gate (refreshLoading kẹt true ⇒ đèn ngưng cập nhật vĩnh viễn — họ lỗi "sống nhưng đứng").
func (a *App) computeSnap(full bool) (s refreshSnap) {
	defer func() {
		if r := recover(); r != nil {
			s = refreshSnap{envErr: fmt.Sprintf("lỗi nội bộ khi cập nhật đèn: %v", r)}
			a.logToFile(time.Now().Format("2006-01-02 15:04:05.000") + " PANIC trong computeSnap: " + fmt.Sprint(r))
		}
	}()
	env, err := envfile.Load(a.Root.EnvPath)
	// (B): lưu ảnh .env vừa đọc vào bản DÙNG CHUNG — mọi chỗ khác (dashboardBase/checklist) chỉ đọc
	// bộ nhớ từ đây, hết đọc lại đĩa lặp trong cùng lượt và giữa các lượt.
	a.storeEnv(env)
	if err != nil {
		s.envErr = "không đọc được .env: " + err.Error()
	}
	if env != nil {
		s.mode, _ = env.Get("MODE")
	}

	summaryPath := filepath.Join(a.dataDir(env), "paper-summary.json")
	if su, err := botstate.LoadSummary(summaryPath); err == nil {
		s.summary = su
	} else if !os.IsNotExist(err) {
		s.summaryErr = "paper-summary.json: " + err.Error()
	}

	if lines, err := botstate.TailLines(filepath.Join(a.logDir(env), "paper.log"), 400, 512*1024); err == nil {
		s.status = botstate.LastStatus(lines)
	}

	s.th = botstate.DefaultThresholds()
	if env != nil {
		s.th = botstate.ThresholdsFromEnv(func(k string) (string, bool) { return env.Get(k) })
	}

	base, notes, baseErr := a.dashboardBase()
	s.base, s.notes, s.baseErr = base, notes, baseErr

	botSnap := a.bot.Snapshot()
	dashUp := a.dashboardUp()
	if baseErr != nil {
		dashUp = false
	}

	s.lights = botstate.Build(botstate.Inputs{
		Mode:             s.mode,
		Thresholds:       s.th,
		Summary:          s.summary,
		Status:           s.status,
		BotRunning:       botSnap.Running,
		BotPID:           botSnap.PID,
		BotUptimeMs:      botSnap.UptimeMs,
		BotExitCode:      botSnap.ExitCode,
		DashboardUp:      dashUp,
		DataDir:          a.dataDir(env),
		SummaryLoadError: s.summaryErr,
	})

	if full {
		if lines, err := botstate.TailLines(filepath.Join(a.logDir(env), "paper.log"), 60, 256*1024); err == nil {
			s.fullLines = append([]string{"[vỏ] 60 dòng cuối của argx/data/logs/paper.log:"}, lines...)
		}
	}
	return s
}

// pumpTick là toàn bộ việc của luồng message PUMP mỗi nhịp timer / wake / nút — CHỈ việc NHẸ:
// drain log queue (bộ nhớ), vẽ từ snapshot (mutex), bật/tắt nút, rồi LÊN LỊCH loader (debounce).
// KHÔNG đĩa, KHÔNG mạng, KHÔNG exec, KHÔNG Sleep tại đây — luật chống "Not Responding".
func (a *App) pumpTick() {
	defer func() {
		if r := recover(); r != nil {
			a.lastErr = fmt.Sprintf("lỗi nội bộ khi cập nhật đèn: %v", r)
			a.logToFile(time.Now().Format("2006-01-02 15:04:05.000") + " PANIC trong pumpTick: " + fmt.Sprint(r))
		}
	}()

	// 1. Log do Logf nộp từ mọi goroutine.
	if lines := a.drain(); len(lines) > 0 {
		a.appendLog(lines)
	}

	// 2. Đầu ra mới của tiến trình con (Snapshot COPY dưới mutex — rẻ). Tiến trình mới khởi động có
	// danh sách dòng NGẮN hơn (procs.Start xoá lines) ⇒ tự reset con trỏ tại đây thay vì ghi từ
	// goroutine startCore như bản cũ (data race).
	botSnap := a.bot.Snapshot()
	dashSnap := a.dash.Snapshot()
	var newLines []string
	if botSnap.Lines != nil && a.botLinesShown > len(botSnap.Lines) {
		a.botLinesShown = 0
	}
	if dashSnap.Lines != nil && a.dashLinesShown > len(dashSnap.Lines) {
		a.dashLinesShown = 0
	}
	if botSnap.Lines != nil && a.botLinesShown < len(botSnap.Lines) {
		newLines = append(newLines, botSnap.Lines[a.botLinesShown:]...)
		a.botLinesShown = len(botSnap.Lines)
	}
	if dashSnap.Lines != nil && a.dashLinesShown < len(dashSnap.Lines) {
		for _, l := range dashSnap.Lines[a.dashLinesShown:] {
			newLines = append(newLines, "[dashboard] "+l)
		}
		a.dashLinesShown = len(dashSnap.Lines)
	}

	// 3. Vẽ đèn từ snapshot loader + snapshot tiến trình (in-memory). Tail full (đĩa) do loader đọc
	// sẵn trong snapshot — đổ vào log một lần rồi xoá.
	a.snapMu.Lock()
	s := a.snap
	fullLines := s.fullLines
	s.fullLines = nil
	a.snap.fullLines = nil
	a.snapMu.Unlock()
	if s.envErr != "" {
		a.lastErr = s.envErr
	}
	if len(fullLines) > 0 {
		newLines = append(newLines, fullLines...)
	}
	if len(newLines) > 0 {
		a.appendLog(newLines)
	}
	a.drawLights(s.lights, botSnap, dashSnap, s.base, s.baseErr, s.notes)

	// 4. Trạng thái nút.
	a.drawButtons(botSnap)

	// 5. Lên lịch loader (bị gate debounce nếu lượt trước mới xong <2s).
	a.requestRefresh(false)
}

// drawButtons bật/tắt nút theo trạng thái thật (chỉ gọi từ pump).
func (a *App) drawButtons(botSnap procs.Snapshot) {
	busy := a.busy.Load()
	a.enable(a.btnStart, !botSnap.Running && !busy)
	a.enable(a.btnStop, botSnap.Running && !busy)
	a.enable(a.btnDash, !busy)
	a.enable(a.btnSettings, !busy)
}

func (a *App) enable(hwnd uintptr, on bool) {
	if hwnd == 0 {
		return
	}
	v := uintptr(0)
	if on {
		v = 1
	}
	winapi.EnableWindow.Call(hwnd, v)
}

// drawLights đổ chữ vào các ô trạng thái.
//
// P9-shell8b: mỗi dòng có NHÃN riêng ở cột trái (đúng ảnh Figma: nhãn muted in hoa + giá trị màu mực),
// nên phần GIÁ TRỊ ở đây KHÔNG lặp lại tiền tố ("MODE:", "BOT:") như bản shell7. Không mất thông tin nào:
// mọi dữ liệu cũ (pid, thời gian chạy, mã thoát, tier, quyết định gần nhất, lượt chạy) vẫn hiện đủ.
func (a *App) drawLights(l botstate.Lights, botSnap, dashSnap procs.Snapshot, base string, baseErr error, notes []string) {
	switch {
	case botSnap.Running:
		a.setText(a.stBot, fmt.Sprintf("ĐANG CHẠY — pid %d, đã chạy %s", botSnap.PID, dur(botSnap.UptimeMs)))
		a.setLed(ledGreen)
	case botSnap.ExitCode != nil:
		a.setText(a.stBot, fmt.Sprintf("ĐANG DỪNG — tiến trình con đã kết thúc (mã thoát %d)", *botSnap.ExitCode))
		a.setLed(ledRed)
	default:
		a.setText(a.stBot, "ĐANG DỪNG — vỏ chưa chạy lượt nào trong phiên này")
		a.setLed(ledGray)
	}

	// Phụ đề đầu cửa sổ ("MODE=PAPER · vỏ cục bộ · …") — nói ngay chế độ đang chạy và giới hạn của vỏ.
	mode := strings.TrimSpace(l.Mode)
	if mode == "" {
		mode = "(chưa khai trong .env)"
	}
	a.setText(a.stSub, fmt.Sprintf("MODE=%s · vỏ cục bộ · chỉ đọc chain, không ký/phát", mode))

	a.setText(a.stMode, a.modeExplain(l.Mode))

	tier := l.Tier
	if tier == "" {
		tier = "(chưa có dữ liệu)"
	}
	a.setText(a.stTier, fmt.Sprintf("%s — %s", tier, l.TierNote))

	if l.EquityUsd != nil {
		a.setText(a.stEq, fmt.Sprintf("$%.6f — nguồn: %s", *l.EquityUsd, l.EquitySource))
	} else {
		a.setText(a.stEq, "(chưa có dữ liệu — chưa có paper-summary.json / dòng paper_status)")
	}

	dep := "(chưa có dữ liệu)"
	if l.DeployableUsd != nil {
		dep = fmt.Sprintf("$%.6f", *l.DeployableUsd)
	}
	dec := l.LastDecision
	if dec == "" {
		dec = "(chưa có)"
	}
	a.setText(a.stDep, fmt.Sprintf("%s · Quyết định chu kỳ gần nhất: %s", dep, dec))

	runInfo := "(chưa có lượt chạy nào)"
	if l.LastRun != nil {
		runInfo = fmt.Sprintf("lượt gần nhất %d/%d chu kỳ, %s", l.LastRun.CyclesRun, l.LastRun.CyclesRequested, l.LastRun.StoppedBy)
	}
	dashText := "CHƯA CHẠY"
	if baseErr != nil {
		dashText = "LỖI CẤU HÌNH — " + baseErr.Error()
	} else if l.DashboardUp {
		dashText = "ĐANG CHẠY tại " + base
	} else {
		dashText = "CHƯA CHẠY (" + base + ")"
	}
	if dashSnap.Running && !l.DashboardUp {
		dashText += " · tiến trình dashboard vừa spawn, đang chờ mở cổng"
	}
	a.setText(a.stRun, dashText+" · "+runInfo)

	lines := []string{}
	if a.restartNeeded.Load() {
		lines = append(lines, "⚠ Đã đổi argx/.env — cần KHỞI ĐỘNG LẠI bot để giá trị mới có hiệu lực.")
	}
	if a.lastErr != "" {
		lines = append(lines, "⚠ "+a.lastErr)
	}
	for _, n := range notes {
		lines = append(lines, "· "+n)
	}
	lines = append(lines, l.Notes...)
	max := 2
	if len(lines) > max {
		lines = lines[:max]
	}
	a.setText(a.stNote, strings.Join(lines, "  |  "))
}

func (a *App) modeExplain(mode string) string {
	switch strings.ToUpper(strings.TrimSpace(mode)) {
	case "PAPER":
		return "sổ ảo, KHÔNG cần khoá, không bao giờ ký/phát"
	case "DRY_RUN":
		return "không gửi tx; điểm chạy CLI cho chế độ này chưa thuộc phạm vi P8"
	case "LIVE":
		return "tiền THẬT — chỉ dùng sau khi checklist LIVE đã xanh"
	default:
		return "chưa khai trong .env ⇒ bot sẽ từ chối khởi động"
	}
}

// ledColorNow đọc màu đèn hiện hành (chỉ setLed/drawLights ghi — đều trên luồng pump; a.mu giữ nguyên
// như bản shell4 để không đổi bất biến nào).
func (a *App) ledColorNow() uint32 {
	a.mu.Lock()
	defer a.mu.Unlock()
	return a.ledColor
}

// setLed đổi màu "đèn" và yêu cầu vẽ lại ô đèn.
func (a *App) setLed(color uint32) {
	if a.led == 0 {
		return
	}
	a.mu.Lock()
	changed := a.ledColor != color
	a.ledColor = color
	a.mu.Unlock()
	if changed {
		winapi.Redraw(a.led)
	}
}

func dur(ms int64) string {
	if ms < 1000 {
		return fmt.Sprintf("%d ms", ms)
	}
	s := ms / 1000
	return fmt.Sprintf("%d phút %02d giây", s/60, s%60)
}

// dataDir/logDir đọc đường dẫn từ .env (tương đối so với argx/), có mặc định của dự án.
func (a *App) dataDir(env *envfile.File) string {
	get := func(k string) (string, bool) { return "", false }
	if env != nil {
		get = func(k string) (string, bool) { return env.Get(k) }
	}
	return botstate.DataDirFromEnv(get, a.Root.ArgxDir, "DATA_DIR", "data")
}

func (a *App) logDir(env *envfile.File) string {
	get := func(k string) (string, bool) { return "", false }
	if env != nil {
		get = func(k string) (string, bool) { return env.Get(k) }
	}
	return botstate.DataDirFromEnv(get, a.Root.ArgxDir, "LOG_DIR", "data/logs")
}

// ---- (B) envSnapshot: một bản .env dùng chung cho cả vỏ ----

// storeEnv lưu ảnh .env vừa đọc (CHỈ loader/goroutine nền gọi).
func (a *App) storeEnv(env *envfile.File) {
	a.envMu.Lock()
	a.envSnapshot, a.envSnapAt = env, time.Now()
	a.envMu.Unlock()
}

// envSnapshotNow trả ảnh .env hiện có (KHÔNG BAO GIỜ đọc đĩa — an toàn gọi trên pump).
func (a *App) envSnapshotNow() *envfile.File {
	a.envMu.Lock()
	defer a.envMu.Unlock()
	return a.envSnapshot
}

// envSnapshotMap trả bản đồ key→value của ảnh .env hiện có (bộ nhớ thuần — dùng trên pump, ví dụ
// checklist ở màn cài đặt). Ảnh trống (chưa có lượt loader nào) ⇒ map rỗng.
func (a *App) envSnapshotMap() map[string]string {
	env := a.envSnapshotNow()
	current := map[string]string{}
	if env == nil {
		return current
	}
	for _, k := range env.Keys() {
		v, _ := env.Get(k)
		current[k] = v
	}
	return current
}

// cachedEnvOrLoad trả ảnh .env cho CÁC GOROUTINE NỀN: dùng snapshot nếu đã có; chưa có thì đọc đĩa
// ĐÚNG MỘT lần rồi lưu (chỉ xảy ra trước lượt loader đầu tiên, vd dashboardWatcher mới start).
// KHÔNG gọi trên pump — nhánh fallback đọc đĩa (trên pump dùng envSnapshotNow/envSnapshotMap).
func (a *App) cachedEnvOrLoad() *envfile.File {
	if env := a.envSnapshotNow(); env != nil {
		return env
	}
	env, err := envfile.Load(a.Root.EnvPath)
	if err != nil {
		return nil
	}
	a.storeEnv(env)
	return env
}

// dashboardBase dựng URL dashboard từ ảnh .env DÙNG CHUNG — KHÔNG đọc lại đĩa mỗi lần gọi (bản cũ:
// envfile.Load ở đây + computeSnap gọi thêm ⇒ 2 lần đĩa mỗi lượt; watcher còn gọi mỗi 3s).
// Gọi từ goroutine nền; lỗi đĩa chỉ xảy ra khi snapshot chưa có lần nào và đĩa đọc hỏng.
func (a *App) dashboardBase() (string, []string, error) {
	env := a.cachedEnvOrLoad()
	if env == nil {
		return "", nil, fmt.Errorf("không đọc được %s", a.Root.EnvPath)
	}
	base, _, notes, err := dashurl.FromEnv(func(k string) (string, bool) { return env.Get(k) })
	if err != nil {
		return "", notes, err
	}
	return base, notes, nil
}

// wndProc là thủ tục cửa sổ chính (có recover — lỗi bất ngờ không được làm chết luồng giao diện).
//
// P9-shell4: MỌI message đi qua đây đều được GHI TÊN vào currentMsg ở dòng đầu và ĐO thời lượng ở defer
// (diag.go) ⇒ không còn đường nào im lặng: kẹt ở DefWindowProc, ở click khoảng trống, ở xoá nền, ở đổi
// focus… đều để lại dấu vết kèm số ms, và guard báo được tên ngay trong lúc còn kẹt.
// lparam kiểu unsafe.Pointer (không phải uintptr) là CÓ CHỦ Ý: Windows cấp cho wndProc một CON TRỎ thật
// (WM_DRAWITEM: *DRAWITEMSTRUCT, WM_NCLBUTTONDOWN: hit-test trong LOWORD…). Nhận thẳng unsafe.Pointer thì
// đọc struct không cần phép đổi uintptr→unsafe.Pointer — phép đổi đó vừa bị `go vet` (unsafeptr) cờ là
// "possible misuse" vừa mất kiểm chứng. Đã kiểm chứng cách này chạy được bằng probe riêng (callback nhận
// LPARAM unsafe.Pointer, SendMessage trả đúng, dữ liệu đọc được đúng) trước khi đổi chữ ký.
func (a *App) wndProc(hwnd uintptr, msg uint32, wparam uintptr, lparam unsafe.Pointer) (ret uintptr) {
	info := a.setCurrentMsg("chính", msg)
	started := time.Now()
	defer func() {
		if r := recover(); r != nil {
			a.logToFile(fmt.Sprintf("%s PANIC trong wndProc msg=%#x: %v", time.Now().Format("2006-01-02 15:04:05.000"), msg, r))
			ret = 0
		}
		a.msgDone(info, time.Since(started))
	}()
	switch msg {
	// ---- (P9-shell7 · VIỆC B) NHÓM NON-CLIENT + CHUỘT: ĐÂY là các mã đã làm pump KẸT 4760 ms ----
	// Bản shell5 để chúng rơi xuống DefWindowProcW; DefWindowProc cho WM_NCLBUTTONDOWN/HTCAPTION TỰ MỞ
	// VÒNG LẶP MODAL kéo cửa sổ ngay trong lời gọi đó ⇒ pump không quay về vòng GetMessage ⇒ mọi
	// PostMessage (kể cả probe wmAppGuard) bị bỏ ⇒ "Not Responding" suốt lượt kéo. Xem đầu drag.go.
	case winapi.WM_NCLBUTTONDOWN:
		// MÃ HIT-TEST NẰM Ở **wParam** (lparam là toạ độ con trỏ) — shell7 đọc LOWORD(lparam) nên với chuột
		// thật nó không nhận ra lượt kéo thanh tiêu đề; xem drag.go.
		if isCaptionHitTest(wparam, lparam) {
			if a.captionDragRePosted.Load() {
				// Lượt NẠP LẠI của chính vỏ ⇒ Windows tự kéo (vòng lặp dời cửa sổ của nó).
				return a.handCaptionDragToWindows(hwnd)
			}
			// Lượt BẤM THẬT của người dùng: nhả capture + nạp lại message qua hàng đợi (đường chuẩn).
			return a.startCaptionDrag(hwnd)
		}
		// Các hit-test còn lại (HTSYSMENU/HTMINBUTTON/HTBORDER…): để DefWindowProc làm, NHƯNG có ĐO + đếm
		// (`defProcNonClient`) để lần sau biết ngay ai chậm.
		return a.defProc(hwnd, msg, wparam, uintptr(lparam))
	case winapi.WM_NCMOUSEMOVE, winapi.WM_NCLBUTTONUP, winapi.WM_NCLBUTTONDBLCLK, winapi.WM_NCRBUTTONUP:
		// Các message non-client còn lại của một lượt kéo thuộc về WINDOWS (nó là chủ lượt kéo): vòng lặp
		// dời cửa sổ của nó cần chúng để bám chuột và biết lúc nhả. Có ĐO + ĐẾM (`defProcNonClient`).
		return a.defProc(hwnd, msg, wparam, uintptr(lparam))
	case winapi.WM_SIZE:
		// (VIỆC L2/L3) KÉO DÃN viền / thu nhỏ / PHÓNG TO ⇒ Windows báo kích thước vùng khách MỚI ⇒ sắp lại
		// control (chỉ SetWindowPos + vẽ lại, xem layoutControls). Kéo viền do DefWindowProc lo (cửa sổ có
		// WS_THICKFRAME) nên KHÔNG còn xung đột với đường kéo thanh tiêu đề của vỏ (drag.go).
		a.guardRun("WM_SIZE/sắp lại bố cục", func() { a.onSize(wparam, lparam) })
		return 0
	case winapi.WM_GETMINMAXINFO:
		// (VIỆC L1/L2) Windows hỏi kích thước theo dõi tối thiểu ⇒ đặt SÀN để không co tới mức bố cục vỡ.
		// Rất rẻ (một phép tính + ghi vào struct) nên không cần guardRun.
		a.onMinMaxInfo(lparam)
		return 0
	case winapi.WM_PAINT:
		// (P9-shell8b) Vẽ THẺ BO GÓC: nền kem đã do WM_ERASEBKGND tô; ở đây vẽ 4 thẻ trắng + 1 thẻ LOG tối
		// bằng RoundRect với bút/cọ LẤY TỪ CACHE (không tạo GDI object khi vẽ). WS_CLIPCHILDREN ⇒ nét vẽ của
		// cha không chồng lên control con / vùng log.
		a.paintSeen.Add(1)
		a.guardRun("WM_PAINT/vẽ thẻ", a.paintWindow)
		return 0
	case winapi.WM_MOUSEMOVE, winapi.WM_LBUTTONDOWN, winapi.WM_LBUTTONUP,
		winapi.WM_RBUTTONDOWN, winapi.WM_RBUTTONUP, winapi.WM_MOUSEWHEEL:
		// FAST PATH (brief mục 4): click/di chuột vào vùng KHÁCH (kể cả KHOẢNG TRỐNG) bắn hàng trăm
		// message/giây. Cửa sổ này KHÔNG có việc gì với chúng, và giá trị mặc định của DefWindowProc cho
		// nhóm này cũng là "không làm gì" ⇒ trả 0 ngay, không rơi xuống DefWindowProc.
		// (Lượt kéo cửa sổ KHÔNG đi qua đây: nó do vòng lặp dời cửa sổ của Windows lo — xem drag.go.)
		return 0
	case winapi.WM_CAPTURECHANGED, winapi.WM_CANCELMODE:
		// Mất capture (hộp thoại khác chiếm chuột) / huỷ thao tác ⇒ xoá cờ "đang chờ Windows kéo" để lượt
		// bấm SAU vẫn đi qua đường nạp lại bình thường (không lọt thẳng xuống DefWindowProc vì cờ cũ).
		a.cancelCaptionDrag()
		return 0
	case winapi.WM_ENTERSIZEMOVE:
		// BẰNG CHỨNG (không còn là cảnh báo như shell7): message này chỉ tới khi WINDOWS đã vào vòng lặp
		// dời cửa sổ — đúng thứ đường kéo chuẩn cần. Vòng lặp ấy VẪN dispatch message nên probe wmAppGuard
		// vẫn được trả lời trong lúc kéo (test cửa sổ thật khẳng định bằng số). Đếm rồi để DefWindowProc.
		a.enterSizeMoveSeen.Add(1)
		return a.defProc(hwnd, msg, wparam, uintptr(lparam))
	case winapi.WM_SYSCOMMAND:
		// KHÔNG còn từ chối SC_MOVE/SC_SIZE (shell7 từ chối, và kết quả ĐO ĐƯỢC là cửa sổ "dời 0 px": chính
		// DefWindowProc gửi SC_MOVE trong lượt kéo, vòng lặp dời cửa sổ của Windows nằm sau lệnh đó).
		// SC_MINIMIZE/SC_CLOSE/SC_RESTORE… cũng về đây ⇒ đều có ĐO + ĐẾM + GHI TÊN.
		return a.defProc(hwnd, msg, wparam, uintptr(lparam))
	case winapi.WM_SETCURSOR:
		// (brief: "cursor load" là một ứng viên kẹt) WM_SETCURSOR rơi xuống DefWindowProc là mỗi lần chuột
		// đi qua cửa sổ lại vào user32. Con trỏ của vỏ đã nạp MỘT LẦN (createGDI) ⇒ tự trả lời cho vùng
		// KHÁCH của chính cửa sổ (wparam = 0); lượt cho control con (wparam ≠ 0) để DefWindowProc lo, nhờ
		// vậy ô nhập vẫn giữ con trỏ I-beam do class của nó định.
		if wparam == 0 && winapi.Int16Lo(uintptr(lparam)) == winapi.HTCLIENT {
			a.setCursorArrow()
			a.setCursorHandled.Add(1)
			return 1 // TRUE = "đã đặt con trỏ"
		}
		return a.defProc(hwnd, msg, wparam, uintptr(lparam))
	case winapi.WM_ERASEBKGND:
		// FAST PATH: tự xoá nền bằng ĐÚNG token nền (colBg) rồi trả 1 ("đã xoá") — rẻ hơn và rõ ràng hơn
		// việc để DefWindowProc xử lý, và giữ nguyên nền sạch khi hộp thoại vừa đóng.
		//
		// (P9-shell11 · V1 (b)) Trả 1 là ĐIỀU KIỆN của cả cơ chế: "đã xoá rồi" ⇒ Windows KHÔNG xoá thêm
		// bằng cọ lớp (lớp nay để NULL — xem CreateWindow). Không tô ở đây mà vẫn trả 1 là tự bịt đường:
		// nền sẽ giữ rác của khung trước (đúng lỗi "mất nội dung" khi cửa sổ được dựng lại lúc kéo).
		// Cọ lấy từ cache ⇒ không tạo GDI object trên luồng pump.
		a.eraseSeen.Add(1)
		winapi.FillClientRect(wparam, hwnd, a.brush(colBg))
		return 1
	case winapi.WM_PRINTCLIENT:
		// (P9-shell11 · V1 (a)) Windows hỏi "vẽ nội dung vào HDC này" (wparam = HDC) — thấy thật khi cửa
		// sổ đang bị vòng lặp dời cửa sổ dời đi, khi taskbar dựng ảnh thu nhỏ, khi Windows chạy hoạt ảnh.
		// Trước shell11 message này rơi xuống DefWindowProc ⇒ nội dung vẽ bằng paint.go KHÔNG BAO GIỜ
		// được ghi ra ⇒ khung hình Windows dựng lại TRỐNG (chủ dự án gọi là "kéo cửa sổ mất nội dung").
		// Dùng CHUNG a.paintContent với WM_PAINT (xem paint.go) nên hai đường không thể lệch.
		//
		// lparam = bộ cờ PRF_* (khi caller là WM_PRINT) — ở đây KHÔNG đọc: quy ước AN TOÀN của vỏ là
		// "vẽ HẾT nội dung mình sở hữu" cho MỌI lparam, kể cả 0 (0 = không cờ nào được đặt). Bỏ qua cờ
		// là hành vi đúng: control con do PRF_CHILDREN của DefWindowProc lo, viền/thanh tiêu đề do hệ
		// điều hành vẽ; phần vỏ sở hữu chỉ có NỀN + THẺ, vẽ thừa là vô hại còn vẽ thiếu là "khung trống"
		// (đúng lỗi V1). Đừng thêm điều kiện lọc cờ ở đây.
		a.printSeen.Add(1)
		a.guardRun("WM_PRINTCLIENT/vẽ nội dung vào HDC của Windows", func() { a.printClient(wparam) })
		return 0
	case winapi.WM_COMMAND:
		noty := int(wparam >> 16)
		id := int(wparam & 0xFFFF)
		// P9-shell3: EN_CHANGE/EN_UPDATE bắn CHO TỪNG PHÍM — bỏ qua ngay (cùng luật với màn
		// cài đặt; hai ô số ở đây đang disable nhưng luật áp cho mọi EDIT hiện tại và sau này).
		if noty == winapi.EN_CHANGE || noty == winapi.EN_UPDATE {
			return 0
		}
		// (D) pumpGuard: mỗi handler chạy trong guardRun — tên handler được ghi lúc vào/xoá lúc ra,
		// pumpGuard đọc tên này khi báo "PUMP BLOCKED" (lần sau gặp NR còn biết thủ phạm).
		a.guardRun("WM_COMMAND "+mainCommandName(id), func() {
			switch id {
			case idBtnDashboard:
				a.onOpenDashboard()
			case idBtnStart:
				a.onStartBot()
			case idBtnStop:
				a.onStopBot()
			case idBtnRefresh:
				// Nút người dùng bấm: yêu cầu FULL luôn được gate thông qua (không bị debounce nuốt).
				a.requestRefresh(true)
			case idBtnSettings:
				a.openSettings()
			case idBtnExit:
				a.onExit()
			}
		})
		return 0
	case winapi.WM_TIMER:
		a.guardRun("WM_TIMER/pumpTick", a.pumpTick)
		return 0
	case wmAppDrain, wmAppRefresh:
		a.guardRun("wake/pumpTick", a.pumpTick)
		return 0
	case wmAppAction:
		// Tín hiệu "có kết quả hành động nền" (hàng đợi trong a.actions — không truyền con trỏ qua
		// wparam). Pump lấy hết rồi xử lý: hộp thoại/openURL/enable nút đều ở đây.
		a.guardRun("wmAppAction/onActions", a.onActions)
		return 0
	case wmAppGuard:
		// Probe của pumpGuard (guard.go): pump còn sống ⇒ chỉ đánh dấu thời điểm trả lời (2 nhịp rẻ).
		a.guardLastResp.Store(time.Now().UnixNano())
		a.guardArmed.Store(true)
		return 0
	case winapi.WM_CTLCOLORSTATIC, winapi.WM_CTLCOLOREDIT, winapi.WM_CTLCOLORBTN, winapi.WM_CTLCOLORLISTBOX:
		// (shell6/7 VIỆC A) Trả lời CHO MỌI control: nếu không trả lời, Windows vẽ nền/chữ bằng màu hệ
		// thống (SÁNG) ⇒ đúng cảnh "cửa sổ trắng, ô xám giữa nền tối" mà chủ dự án chê. Màu nằm cả ở
		// theme.go (colBg/colText/colAccent…); ở đây chỉ là đường nối Win32 → token.
		return a.ctlColor(wparam, uintptr(lparam))
	case winapi.WM_DRAWITEM:
		// Nút BS_OWNERDRAW (mọi nút của vỏ): cha tự vẽ bằng token (nút chính = colAccent + colOnAccent).
		a.guardRun("WM_DRAWITEM/vẽ nút", func() { a.drawItem(lparam) })
		return 1
	case winapi.WM_CLOSE:
		a.guardRun("WM_CLOSE/onExit", a.onExit)
		return 0
	case winapi.WM_DESTROY:
		winapi.KillTimer.Call(hwnd, 1)
		winapi.PostQuitMessage.Call(0)
		return 0
	}
	// MỌI đường rơi xuống DefWindowProc đều đi qua `a.defProc` (ĐO + ĐẾM + GHI TÊN) — nhờ vậy báo cáo chẩn
	// đoán nêu được "pump kẹt trong DefWindowProcW", và test khẳng định được các message ĐÃ CẮT không tới đây.
	return a.defProc(hwnd, msg, wparam, uintptr(lparam))
}

// ---------------- hành động ----------------

// uiAction là kết quả một hành động chạy ở goroutine nền, nộp về pump qua wmAppAction.
// KHÔNG truyền con trỏ qua wparam (go vet cờ unsafe.Pointer): post() xếp vào hàng đợi dưới mutex,
// wmAppAction chỉ là TÍN HIỆU "có việc" — pump lấy hết hàng đợi rồi xử lý từng cái.
type uiAction struct {
	kind  int
	up    bool   // actDashProbe: /health có sống không
	base  string // actDashProbe: URL dashboard
	title string // actCoreDone: tiêu đề hộp thoại lỗi
	err   string // lỗi (rỗng = thành công)
}

const (
	actDashProbe = iota + 1 // kết quả probe /health của "Mở dashboard"
	actDashErr              // lỗi cấu hình dashboard
	actCoreDone             // startCore xong (thành công hoặc lỗi)
	actExitReady            // đã dừng xong các tiến trình con ⇒ đóng cửa sổ
)

// post nộp kết quả về pump (an toàn từ mọi goroutine).
func (a *App) post(act *uiAction) {
	a.actionMu.Lock()
	a.actions = append(a.actions, act)
	a.actionMu.Unlock()
	winapi.PostMessageW.Call(a.hwnd, wmAppAction, 0, 0)
}

// drainActions lấy toàn bộ kết quả đang chờ (CHỈ pump).
func (a *App) drainActions() []*uiAction {
	a.actionMu.Lock()
	defer a.actionMu.Unlock()
	out := a.actions
	a.actions = nil
	return out
}

// onActions xử lý kết quả nền TRÊN PUMP: mọi hộp thoại/openURL/enable nút nằm tại đây.
func (a *App) onActions() {
	for _, act := range a.drainActions() {
		if act == nil {
			continue
		}
		a.onAction(act)
	}
}

func (a *App) onAction(act *uiAction) {
	switch act.kind {
	case actDashErr:
		a.busy.Store(false)
		a.Logf("[vỏ] LỖI cấu hình dashboard: %s", act.err)
		a.messageBox("Không mở được dashboard", "Cấu hình dashboard trong argx/.env không dùng được:\n\n"+act.err, winapi.MB_OK|winapi.MB_ICONERROR)
	case actDashProbe:
		a.busy.Store(false)
		if act.up {
			a.Logf("[vỏ] dashboard đang chạy ⇒ mở %s bằng trình duyệt mặc định", act.base)
			a.openURL(act.base)
			break
		}
		if !a.bot.Running() {
			msg := "BOT ĐANG DỪNG.\n\n" +
				"Dashboard chưa chạy và nhân bot cũng chưa chạy trong phiên này ⇒ bấm \"Mở dashboard\" ngay sẽ ra trang trắng.\n\n" +
				"Bạn muốn:\n  • Có: khởi động dashboard để xem DỮ LIỆU LƯỢT CHẠY GẦN NHẤT (số liệu cũ, không phải số đang chạy);\n  • Không: quay lại, bấm \"Chạy bot\" trước rồi mở lại."
			a.Logf("[vỏ] bấm Mở dashboard khi BOT ĐANG DỪNG ⇒ đã báo rõ thay vì mở trang trắng")
			if !a.confirm("Bot đang dừng — chưa mở dashboard", msg) {
				break
			}
		}
		a.Logf("[vỏ] đang bảo nhân ATH Bot mở cổng dashboard…")
		go a.startDashboardAsync(act.base)
	case actCoreDone:
		a.busy.Store(false)
		if act.err != "" {
			title := act.title
			if title == "" {
				title = "Không chạy được nhân ATH Bot"
			}
			a.messageBox(title, act.err, winapi.MB_OK|winapi.MB_ICONERROR)
		}
	case actExitReady:
		a.finishExit()
	}
	a.pumpTick() // vẽ lại trạng thái nút ngay (busy vừa đổi)
}

// onExit: hộp thoại xác nhận là việc duy nhất trên pump; DỪNG TIẾN TRÌNH CON chạy ở goroutine
// (procs.Stop chờ tới 6s/tiến trình — chạy trên pump là đứng ~12s khi thoát, lỗi thật đã audit).
func (a *App) onExit() {
	if a.exiting.Load() {
		return // đang dừng tiến trình con; actExitReady sẽ đóng cửa sổ
	}
	botRunning := a.bot.Running()
	dashRunning := a.dash.Running()
	if !botRunning && !dashRunning {
		a.finishExit()
		return
	}
	what := []string{}
	if botRunning {
		what = append(what, "nhân bot")
	}
	if dashRunning {
		what = append(what, "dashboard")
	}
	if !a.confirm("Thoát vỏ ATH Bot", fmt.Sprintf("Đang chạy: %s.\nThoát vỏ sẽ DỪNG các tiến trình này (cả cây).\n\nTiếp tục thoát?", strings.Join(what, " + "))) {
		return
	}
	a.exiting.Store(true)
	a.busy.Store(true)
	a.drawButtons(a.bot.Snapshot())
	a.Logf("[vỏ] đang dừng các tiến trình con trước khi thoát…")
	go func() {
		for _, m := range []*procs.Managed{a.bot, a.dash} {
			if err := m.Stop(); err != nil {
				a.Logf("[vỏ] lỗi khi dừng %s: %v", m.Name, err)
			}
		}
		a.post(&uiAction{kind: actExitReady})
	}()
}

// finishExit đóng cửa sổ (chỉ gọi trên pump, từ onAction/actExitReady hoặc thoát khi không chạy gì).
func (a *App) finishExit() {
	if a.cancel != nil {
		a.cancel() // huỷ probe/watcher/waitDashboard — không còn goroutine bơm message vào cửa sổ đã chết
	}
	if a.settings != nil {
		a.settings.close()
	}
	winapi.DestroyWindow.Call(a.hwnd)
}

// onOpenDashboard: mở dashboard, KHÔNG bao giờ để trình duyệt rơi vào trang trắng.
// PUMP chỉ: đặt busy + disable nút + nổ goroutine. HTTP probe (900ms) KHÔNG còn chạy trên pump
// (bản cũ: bấm nút là pump đứng tới 900ms khi /health chậm). Kết quả về qua wmAppAction.
func (a *App) onOpenDashboard() {
	if a.exiting.Load() {
		return
	}
	a.busy.Store(true)
	a.drawButtons(a.bot.Snapshot())
	a.Logf("[vỏ] đang kiểm tra dashboard…")
	go a.openDashboardAsync()
}

// openDashboardAsync chạy ở goroutine: đọc .env + probe /health, rồi nộp kết quả về pump.
func (a *App) openDashboardAsync() {
	base, notes, err := a.dashboardBase()
	for _, n := range notes {
		a.Logf("[vỏ] %s", n)
	}
	if err != nil {
		a.post(&uiAction{kind: actDashErr, err: err.Error()})
		return
	}
	up := a.probeNow(base)
	a.post(&uiAction{kind: actDashProbe, up: up, base: base})
}

// startDashboardAsync: dashboard do CHÍNH nhân Rust phục vụ (P9-7) ⇒ chỉ cần nhân `argx.exe` đang chạy.
// Nếu chưa chạy thì khởi động nó (bộ quản lý `dash`), rồi chờ cổng mở — TOÀN BỘ ở goroutine nền.
func (a *App) startDashboardAsync(base string) {
	if a.dash.Running() || a.bot.Running() {
		a.Logf("[vỏ] nhân ATH Bot đang chạy, chờ dashboard mở cổng…")
		a.waitDashboardThenOpen(base)
		return
	}
	if title, msg := a.startCoreErr(false); msg != "" {
		a.post(&uiAction{kind: actCoreDone, title: title, err: msg})
		return
	}
	a.waitDashboardThenOpen(base)
}

// waitDashboardThenOpen chờ dashboard mở cổng rồi mở trình duyệt (goroutine riêng; timeout 40s TỔNG,
// mỗi probe 900ms, và HUỶ ĐƯỢC qua a.ctx khi cửa sổ đóng — bản cũ chỉ có timeout, không huỷ).
func (a *App) waitDashboardThenOpen(base string) {
	deadline := time.Now().Add(40 * time.Second)
	for {
		select {
		case <-a.ctx.Done():
			return
		default:
		}
		if time.Now().After(deadline) {
			break
		}
		if a.probeNow(base) {
			a.Logf("[vỏ] dashboard đã mở cổng ⇒ mở %s bằng trình duyệt mặc định", base)
			a.openURL(base)
			return
		}
		if !a.dash.Running() && !a.bot.Running() {
			a.Logf("[vỏ] LỖI: nhân ATH Bot đã thoát trước khi dashboard mở cổng (xem log ở trên)")
			return
		}
		select {
		case <-a.ctx.Done():
			return
		case <-time.After(500 * time.Millisecond):
		}
	}
	a.Logf("[vỏ] LỖI: dashboard chưa mở cổng sau 40 giây")
}

// probeNow đo NGAY (timeout 900 ms) và cập nhật ảnh chụp — CHỈ gọi từ goroutine nền; huỷ qua a.ctx.
func (a *App) probeNow(base string) bool {
	up := httpProbe(a.ctx, dashurl.Health(base), 900*time.Millisecond)
	a.probeMu.Lock()
	a.dashBase, a.dashUp, a.probedAt = base, up, time.Now()
	a.probeMu.Unlock()
	return up
}

// dashboardUp đọc ảnh chụp (KHÔNG chạm mạng) — dùng trong refresh.
func (a *App) dashboardUp() bool {
	a.probeMu.Lock()
	defer a.probeMu.Unlock()
	return a.dashUp
}

// dashboardWatcher cập nhật ảnh chụp "dashboard có chạy không" mỗi 3 giây, ở GOROUTINE RIÊNG,
// và THOÁT khi cửa sổ đóng (select trên a.ctx — bản cũ loop vô hạn không bao giờ dừng).
//
// Vì sao BẮT BUỘC tách khỏi luồng UI (lỗi thật gặp khi chạy thử P8-2): nếu `refresh()` tự gọi HTTP
// `GET /health` thì mỗi lần refresh sinh MỘT dòng log trong dashboard; dòng đó theo stdout của tiến
// trình con quay lại vỏ qua `OnChange` → `wake()` → refresh → lại gọi /health… thành VÒNG LẶC PHẢN HỒI
// (đo được ~5 vòng/giây khi rảnh ⇒ cửa sổ bận liên tục và đứng hẳn khi thêm Chrome hỏi dashboard).
// Nay vòng phản hồi còn dư (mỗi probe của watcher sinh 1 dòng log → wake → pumpTick) được chặn thêm
// bằng gate debounce 2s ở requestRefresh — pump không bao giờ làm I/O đĩa theo mỗi wake nữa.
func (a *App) dashboardWatcher() {
	for {
		select {
		case <-a.ctx.Done():
			return
		default:
		}
		base, _, err := a.dashboardBase()
		up := false
		if err == nil {
			up = a.probeNow(base)
		}
		a.probeMu.Lock()
		a.dashBase, a.dashUp, a.probedAt = base, up, time.Now()
		a.probeMu.Unlock()
		select {
		case <-a.ctx.Done():
			return
		case <-time.After(3 * time.Second):
		}
	}
}

// openURL mở URL bằng trình duyệt mặc định — (P9-shell7) chạy ở GOROUTINE RIÊNG, KHÔNG BAO GIỜ trên pump.
//
// VÌ SAO: `ShellExecuteW` là lệnh Win32 ĐƯỢC GỌI TỪ MỘT CLICK ("Mở dashboard") mà có thể CHẶN hàng trăm ms
// tới vài giây (khởi động trình duyệt, trao đổi DDE với tiến trình đang chạy). Bản shell5 gọi thẳng nó
// trong `onAction` (luồng pump) ⇒ bấm nút là cửa sổ có nguy cơ "Not Responding". Nay: pump chỉ `go` — có
// ĐO và ghi tên lệnh nếu nó chậm (một lời gọi vẫn có thể chậm, nhưng không chặn giao diện nữa).
func (a *App) openURL(url string) {
	go func(u string) {
		verb := winapi.UTF16("open")
		target := winapi.UTF16(u)
		runtime.KeepAlive(verb)
		runtime.KeepAlive(target)
		t0 := time.Now()
		winapi.ShellExecuteW.Call(0,
			winapi.Ptr(unsafe.Pointer(verb)),
			winapi.Ptr(unsafe.Pointer(target)),
			0, 0, winapi.SW_SHOWNORMAL_SHELL)
		d := time.Since(t0)
		if d >= slowCallWarn {
			// Ghi vào bảng lệnh chậm (KHÔNG đụng callID: callID thuộc về luồng pump).
			a.recordSlowCall(callShellExecuteW, d)
		}
		a.tracef("openURL: ShellExecuteW %q xong sau %d ms (ngoài luồng pump)", u, d.Milliseconds())
	}(url)
}

// onStartBot chạy NHÂN RUST `argx.exe` (engine + API + dashboard trong MỘT tiến trình — P9-7).
//
// Vì sao đổi khỏi `node dist/src/cli/paper.js`: gói phát hành KHÔNG mang Node/`node_modules` (máy đích
// chỉ cần copy thư mục là chạy). Nhân Rust tự in dòng `ARGX_API_OK <url>` khi API sẵn sàng — dòng đó
// hiện ngay trong vùng log của vỏ, nên người dùng thấy đúng thứ tiến trình con nói, không phải lời hứa của vỏ.
//
// PUMP chỉ: hỏi MODE (từ snapshot — không đọc đĩa), xác nhận nếu cần, đặt busy rồi nổ goroutine.
// FindCoreExe (dò đĩa) + CreateProcess nằm ở goroutine (bản cũ chạy trên pump).
func (a *App) onStartBot() {
	if a.exiting.Load() {
		return
	}
	if mode := a.currentMode(); !strings.EqualFold(strings.TrimSpace(mode), "PAPER") {
		msg := fmt.Sprintf("MODE hiện tại trong .env là %q.\n\n"+
			"Nhân Rust (ath_bot.exe) khởi động được ở mọi MODE để mở API + dashboard; ở P9 nó CHỈ ĐỌC chain — "+
			"KHÔNG ký, KHÔNG phát lệnh.\n\nVẫn chạy?", strings.TrimSpace(mode))
		if !a.confirm("MODE chưa phải PAPER", msg) {
			return
		}
	}
	a.busy.Store(true)
	a.drawButtons(a.bot.Snapshot())
	a.Logf("[vỏ] đang khởi động nhân ATH Bot…")
	go func() {
		title, msg := a.startCoreErr(true)
		a.post(&uiAction{kind: actCoreDone, title: title, err: msg})
	}()
}

// currentMode trả MODE từ snapshot gần nhất của loader — KHÔNG đọc đĩa trên pump. Sai lệch tối đa
// một nhịp loader (≤2s): chỉ ảnh hưởng lời xác nhận hiển thị, không phải cổng an toàn nào.
func (a *App) currentMode() string {
	a.snapMu.Lock()
	defer a.snapMu.Unlock()
	return a.snap.mode
}

// shellExeDir trả thư mục chứa CHÍNH vỏ này (nơi gói phát hành đặt `argx.exe` cạnh vỏ).
func shellExeDir() string {
	if exe, err := os.Executable(); err == nil {
		return filepath.Dir(exe)
	}
	return filepath.Dir(os.Args[0])
}

// startCoreErr tìm rồi chạy `argx.exe` — chạy ở GOROUTINE NỀN (FindCoreExe dò đĩa + CreateProcess).
// Trả (title, msg) lỗi để PUMP mở hộp thoại qua wmAppAction (goroutine KHÔNG mở hộp thoại trực tiếp);
// msg rỗng = thành công. `viaBot=true` khi người dùng bấm "Chạy bot" (bộ quản lý `bot`),
// `false` khi "Mở dashboard" cần khởi động nhân để phục vụ dashboard (bộ quản lý `dash`).
//
// CHỐT CHỐNG CHẠY ĐÚP (bắt buộc): hai nút cùng trỏ vào MỘT nhân ⇒ chạy hai tiến trình là hai lần bind cùng
// cổng `DASHBOARD_PORT`, tiến trình sau chết với "không bind được" và dashboard hỏng câm.
func (a *App) startCoreErr(viaBot bool) (title, msg string) {
	owner, other := a.bot, a.dash
	if !viaBot {
		owner, other = a.dash, a.bot
	}
	if owner.Running() {
		return "", ""
	}
	if other.Running() {
		a.Logf("[vỏ] nhân ATH Bot (ath_bot.exe) đã chạy ở pid %d — không chạy tiến trình thứ hai (tránh đụng cổng dashboard)", other.Snapshot().PID)
		return "", ""
	}

	exe, probed := paths.FindCoreExe(a.Root, shellExeDir())
	if exe == "" {
		text := "Đã tìm ở:\n  • " + strings.Join(probed, "\n  • ") +
			"\n\nHãy copy ĐỦ gói (ATH-Bot.exe + ath_bot.exe + thư mục dashboard/ + .env) rồi thử lại."
		a.Logf("[vỏ] LỖI: không tìm thấy ath_bot.exe. Đã tìm: %s", strings.Join(probed, " | "))
		return "Không tìm thấy nhân Rust (ath_bot.exe)", text
	}

	// CWD = gốc (ở gói phát hành là chính thư mục chứa `.exe`) để mọi đường dẫn TƯƠNG ĐỐI trong `.env`
	// (`DATA_DIR=./data`…) rơi vào trong gói. `ATH_ENV_FILE` chỉ định ĐÚNG file cấu hình vỏ đã tìm ra —
	// hai tiến trình không bao giờ đọc hai file khác nhau.
	spec := procs.Spec{
		Program: exe,
		Dir:     a.Root.Dir,
		Env: append(os.Environ(),
			"ATH_ENV_FILE="+a.Root.EnvPath,
			"ARGX_ENV_FILE="+a.Root.EnvPath,
		),
	}
	if err := owner.Start(spec); err != nil {
		a.Logf("[vỏ] LỖI chạy ath_bot.exe: %v", err)
		return "Không chạy được nhân ATH Bot", err.Error()
	}
	a.restartNeeded.Store(false)
	// Lưu ý: KHÔNG reset botLinesShown/dashLinesShown ở đây (goroutine nền không được đụng trạng thái
	// log của pump — data race của bản cũ). pumpTick tự nhận ra tiến trình mới (danh sách dòng ngắn đi).
	a.Logf("[vỏ] đã chạy nhân ATH Bot: %s (cwd=%s · ATH_ENV_FILE=%s)", exe, a.Root.Dir, a.Root.EnvPath)
	return "", ""
}

// onStopBot dừng nhân bot (cả cây) — chạy ở goroutine để UI không đứng (giữ nguyên từ trước; nay
// dùng busy atomic + trạng thái nút do pumpTick vẽ lại, không còn đụng a.busy/a.enable từ goroutine).
func (a *App) onStopBot() {
	if !a.bot.Running() {
		return
	}
	if !a.confirm("Dừng nhân bot", "Dừng nhân bot NGAY?\n\nVỏ kết thúc cả cây tiến trình của lượt chạy (không chờ hết chu kỳ); lượt chạy dở sẽ không có báo cáo JSON.") {
		return
	}
	a.busy.Store(true)
	a.drawButtons(a.bot.Snapshot())
	a.Logf("[vỏ] đang dừng nhân bot…")
	go func() {
		err := a.bot.Stop()
		a.busy.Store(false)
		if err != nil {
			a.Logf("[vỏ] LỖI khi dừng bot: %v", err)
		} else {
			a.Logf("[vỏ] đã dừng nhân bot")
		}
		a.wake()
	}()
}

func (a *App) openSettings() {
	if a.settings == nil {
		a.settings = newSettingsWindow(a)
	}
	a.settings.show()
}
