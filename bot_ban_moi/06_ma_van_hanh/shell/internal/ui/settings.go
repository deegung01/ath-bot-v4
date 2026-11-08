package ui

import (
	"crypto/rand"
	"encoding/hex"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"sync"
	"sync/atomic"
	"syscall"
	"time"
	"unsafe"

	"athshell/internal/chaincheck"
	"athshell/internal/envfile"
	"athshell/internal/keys"
	"athshell/internal/settings"
	"athshell/internal/winapi"
)

// Mã điều khiển của màn cài đặt.
const (
	idBtnSave       = 2001
	idBtnDerive     = 2002
	idBtnDeleteKey  = 2003
	idBtnCheck      = 2004
	idBtnLive       = 2005
	idBtnAcl        = 2006
	idBtnClose      = 2007
	idBtnDiag       = 2008 // "Chẩn đoán": dump goroutine + top-100 message chậm (brief mục 6)
	idEdChecklist   = 2010
	idStSettingsMsg = 2011
	idFieldBase     = 2100 // idFieldBase + chỉ số trường
	idStatusBase    = 2300 // idStatusBase + chỉ số trường (ô trạng thái bí mật)
	idComboBase     = 2500
	idShowBase      = 2700 // idShowBase + chỉ số trường (nút "Hiện/Ẩn" ô bí mật)
	idGenBase       = 2900 // idGenBase + chỉ số trường (nút "Tạo" token bí mật)
)

// settingsButton là MỘT nút của hàng nút cuối form Cài đặt.
type settingsButton struct {
	Text string
	ID   int
	Kind btnStyle
}

// settingsButtonRow là hàng nút DUY NHẤT của form (P9-shell12 · quyết định 6: 8 nút MỘT hàng — hàng nút
// thứ hai của bản cũ tốn thêm 38 px ⇒ không còn chỗ trong trần 639 px; KHÔNG nút nào bị bỏ, id/handler
// giữ nguyên). Nhãn rút gọn cho vừa nút ~88 px (toạ độ hàng nút xem computeSettingsGeom).
var settingsButtonRow = []settingsButton{
	{"Áp dụng", idBtnSave, btnPrimary},
	{"Suy ra", idBtnDerive, btnDefault},
	{"Xoá khoá", idBtnDeleteKey, btnDanger},
	{"Kiểm ví", idBtnCheck, btnDefault},
	{"Bật LIVE", idBtnLive, btnDanger},
	{"Siết quyền", idBtnAcl, btnDefault},
	{"Chẩn đoán", idBtnDiag, btnDefault},
	{"Đóng", idBtnClose, btnDefault},
}

// settingsSampleText là GIÁ TRỊ MẪU hiển thị cạnh ô (P9-shell12: "nhãn + giá trị mẫu cạnh ô") — LẤY TỪ
// argx/.env.example (không bịa): DASHBOARD_HOST=127.0.0.1 · DASHBOARD_PORT=8787 · LIVE_NOTIONAL_CAP_USD=25 ·
// MIN_ORDER_USD=3.00 · MAX_TX_PER_DAY_MICRO=6 · MAX_GAS_SPEND_USD_PER_DAY_MICRO=0.50 · LIVE_CONFIRM "vd
// CONFIRM_LIVE". Ô COMBO không cần mẫu (combo tự hiện lựa chọn); ô BÍ MẬT không có mẫu (có dòng trạng thái
// riêng). RPC dùng endpoint CÔNG KHAI của Arbitrum (đọc chain, không phải bí mật).
var settingsSampleText = map[string]string{
	"WALLET_ADDRESS":                  "0x + 40 hex",
	"LIVE_CONFIRM":                    "CONFIRM_LIVE",
	"RPC_URL_PRIMARY":                 "https://arb1.arbitrum.io/rpc",
	"RPC_URL_FALLBACK":                "https://arb1.arbitrum.io/rpc",
	"DASHBOARD_HOST":                  "127.0.0.1",
	"DASHBOARD_PORT":                  "8787",
	"TELEGRAM_CHAT_ID":                "123456789",
	"LIVE_NOTIONAL_CAP_USD":           "25",
	"MIN_ORDER_USD":                   "3.00",
	"MAX_TX_PER_DAY_MICRO":            "6",
	"MAX_GAS_SPEND_USD_PER_DAY_MICRO": "0.50",
}

// shortLabel rút gọn nhãn cho HÀNG ĐÔI (cột nhãn chỉ 96 px — setMet.pairLabelW): bỏ phần đuôi " (…)",
// đúng mẫu "Tên (KEY)" của settings.Fields (vd "MODE (DRY_RUN / PAPER / LIVE)" → "MODE"). Nhãn không theo
// mẫu thì giữ nguyên — STATIC tự cắt, không làm vỡ bố cục.
func shortLabel(l string) string {
	if i := strings.LastIndex(l, " ("); i > 0 && strings.HasSuffix(l, ")") {
		return l[:i]
	}
	return l
}

// settingsClassPrefix là tiền tố tên LỚP cửa sổ cài đặt — MỖI instance màn cài đặt một lớp riêng
// "tiền tố#<số thứ tự>" (P9-keyinput). Lý do KHÔNG dùng chung một lớp cho cả tiến trình: lớp cửa sổ
// là tài nguyên TOÀN CỤC PROCESS, còn LpfnWndProc của lớp gắn chặt callback của instance ĐÃ ĐĂNG KÝ —
// lớp dùng chung với callback của instance đầu tiên làm mọi instance sau (App thứ hai trong cùng tiến
// trình: lượt test đa cửa sổ) nhận MỌI message qua instance cũ đã ĐÓNG: layoutReady=false ⇒ WM_SIZE/
// onSize bị nuốt lặng lẽ (shell10 chạy lần 2 trong một process bắt được; các test cũ đều chạy một App
// nên không thấy). Số thứ tự riêng ⇒ callback luôn khớp instance của nó.
const settingsClassPrefix = "AthShellSettingsWindow"

// settingsClassN đếm instance màn cài đặt đã đăng ký lớp trong tiến trình (để tên lớp không trùng).
var settingsClassN atomic.Int32

const (
	setW = 792
	setH = 752

	// P9-shell10 (VIỆC L1/L2/L4): form Cài đặt dài 954 px (đo trên cửa sổ THẬT: control cuối tới y=985
	// trong vùng khách 713 px ⇒ checklist + MỌI nút hành động nằm ngoài cửa sổ) trong khi vùng làm việc
	// của máy chủ dự án chỉ 738 px. Vì vậy: cửa sổ bị CAP theo vùng làm việc + form có THANH CUỘN DỌC.
	//   setScrollSlack — chừa chỗ cho thanh cuộn (≈17 px) để nó KHÔNG ăn vào cột trạng thái bên phải.
	//   settingsMinClientH — vùng khách cao tối thiểu (đủ thấy vài dòng; phần cao hơn đã có thanh cuộn).
	setScrollSlack     = 20
	settingsMinClientH = 360

	// secretMask là chuỗi ĐIỀN VÀO Ô thay cho giá trị thật (P9-shell3): ô chứa đúng chuỗi này
	// nghĩa là "giữ nguyên giá trị hiện có trong .env" — không bao giờ được ghi xuống .env.
	secretMask = "••••••••"
	// passwordChar ký tự che khi ô đang ỔN (ES_PASSWORD + EM_SETPASSWORDCHAR) — gõ chữ mới cũng
	// không lộ ký tự trên màn hình. Khi "Hiện" thì bỏ password char để thấy giá trị thật.
	passwordChar = 0x25CF // ●
)

// settingsWindow là màn "Cài đặt / Khoá & kết nối" (P8-2b).
type settingsWindow struct {
	app  *App
	hwnd uintptr
	cb   uintptr
	// className/classOK (P9-keyinput): mỗi instance một LỚP RIÊNG, đăng ký MỘT lần ở lượt create đầu
	// (classOK); lượt mở lại sau khi Đóng dùng lại lớp đã có — giữ đúng luật P9-shell4 (mở lại được).
	className string
	classOK   bool
	fields    []settings.Field
	edits     map[string]uintptr
	labels    map[string]uintptr
	status    map[string]uintptr

	edChecklist uintptr
	stMsg       uintptr
	btnLive     uintptr
	btnDerive   uintptr
	btnAcl      uintptr

	// (shell6/7 VIỆC A) hwnds: MỌI control đã tạo của màn này — để `close()` XOÁ vai trò màu/kiểu nút
	// khỏi bản đồ của App. Cần thiết vì Windows TÁI DÙNG giá trị HWND: một HWND cũ còn sót trong bản đồ
	// có thể trùng với control MỚI của cửa sổ chính ⇒ tô sai màu. Bộ đếm `ctrlN` chỉ đếm, không xoá được.
	hwnds []uintptr

	// mu bảo vệ các trường goroutine nền ghi / pump đọc (bản cũ là data race thật):
	// keyStatus/keyStatusDetail do onCheckWallet (goroutine) ghi; aclMsg do goroutine icacls ghi;
	// lastChecklist dùng cho gate tần suất refreshChecklist trên pump.
	//
	// LUẬT SẠCH P9-shell3: trong lúc giữ mu (hoặc BẤT KỲ mutex nào của vỏ) KHÔNG được gọi
	// app.Logf/logToFile/enqueue/wake — ghi xong dữ liệu, thoát lock rồi mới log/wake
	// (bản cũ gọi Logf TRONG s.mu ở goroutine icacls ⇒ pump chờ s.mu + guard chờ logMu cùng
	// lúc ⇒ "Not Responding" và pumpGuard câm). Có test tĩnh (lock_test.go) cấm tái phạm.
	mu              sync.Mutex
	keyStatus       string // "" | EOA | EIP7702 | CONTRACT
	keyStatusDetail string
	aclMsg          string
	aclDone         bool
	lastChecklist   time.Time
	lastSavedBackup string

	// Trạng thái ô bí mật — CHỈ pump đụng (không cần mutex): revealed[key]=true khi ô đang HIỆN
	// giá trị thật; showBtns[key] là handle nút "Hiện/Ẩn".
	revealed map[string]bool
	showBtns map[string]uintptr
	// confirmShowSecret là seam cho test (mặc định: hộp thoại xác nhận của app).
	confirmShowSecret func(title, text string) bool

	// (P9-shell4) fill: giá trị .env do GOROUTINE NỀN đọc (requestFill) rồi pump áp vào form ở một
	// lượt riêng (wmAppFill) ⇒ đường "mở màn cài đặt" KHÔNG đọc đĩa trên luồng pump.
	fillMu   sync.Mutex
	fillVals map[string]string
	// pendingShowKey: key đang chờ xác nhận "Hiện" (goroutine sẽ PostMessage wmAppShowSecret).
	pendingShowKey string
	// pendingHideKey: key đang chờ xác nhận "Ẩn" (goroutine sẽ PostMessage wmAppHideSecret).
	pendingHideKey string
	// pendingAclUser: user đang chờ xác nhận icacls (goroutine sẽ PostMessage wmAppAclConfirm).
	pendingAclUser string
	// skipWin32: seam cho test headless (không tạo cửa sổ, không PostMessage — mọi lời gọi winapi với
	// hwnd=0 vốn đã là no-op). KHÔNG dùng trong bản chạy thật.
	skipWin32 bool
	// ctrlN: số control của màn cài đặt đã tạo (bằng chứng cho log "settings open mất X ms (… N control)").
	ctrlN int
	// envReads: số lần màn cài đặt đọc .env TỪ ĐĨA (atomic — readEnv gọi ở goroutine nền). Test dùng để
	// CHỨNG MINH đường mở màn/điền form trên pump không đọc đĩa (brief mục 3: 0 I/O trong đường mở màn).
	envReads atomic.Int32
	// dirty: người dùng đã GÕ/dán gì đó kể từ lúc mở màn (bật ở fast path EN_CHANGE — 1 phép atomic, không
	// I/O). Lượt điền form đến MUỘN (wmAppFill) không được ghi đè chữ người dùng vừa gõ.
	dirty atomic.Bool

	// (VIỆC L2/L4) Bố cục + CUỘN của form: hình học (THUẦN) tính từ computeSettingsGeom, `place` là bảng
	// khoá hình học → hwnd. `off` = vị trí cuộn hiện tại (px nội dung bị đẩy lên); layoutReady chặn WM_SIZE
	// bắn trong lúc create() còn dở; layoutLogAt giới hạn nhịp log khi kéo thanh trượt.
	place       []place
	geom        settingsGeom
	off         int
	lastW       int
	lastH       int
	layoutReady bool
	layoutLogAt time.Time
	runs        atomic.Int32
}

func newSettingsWindow(a *App) *settingsWindow {
	s := &settingsWindow{
		app:      a,
		fields:   settings.Fields,
		edits:    map[string]uintptr{},
		labels:   map[string]uintptr{},
		status:   map[string]uintptr{},
		revealed: map[string]bool{},
		showBtns: map[string]uintptr{},
	}
	s.confirmShowSecret = a.confirm
	s.cb = syscall.NewCallback(s.wndProc)
	return s
}

// show mở màn cài đặt — PUMP: tạo cửa sổ (nếu chưa có) + HIỆN TRƯỚC, KHÔNG đọc đĩa.
//
// P9-shell4 (brief mục 2+3): bản cũ chạy `create()` (≈90 control) + `reload()` (= `envfile.Load` NGAY
// TRÊN PUMP) + `refreshChecklist(true)` liền một mạch và KHÔNG ghi một dòng log nào ⇒ mở màn chậm/kẹt thì
// không có bằng chứng gì trong shell.log. Nay:
//   - `create()` không đọc đĩa; `ShowWindow` ngay để cửa sổ lên tức thì;
//   - `requestFill()` đọc `.env` ở GOROUTINE NỀN rồi PostMessage(wmAppFill) ⇒ pump áp giá trị từ bộ nhớ;
//   - đo + log thời gian (create/open) để lần sau có số thật trong log.
func (s *settingsWindow) show() {
	started := time.Now()
	createMs := time.Duration(0)
	if s.hwnd == 0 {
		s.app.markPhase("cài đặt", "settings/create")
		t0 := time.Now()
		if err := s.create(); err != nil {
			s.app.logToFile(fmt.Sprintf("%s settings/create LỖI sau %d ms: %v", ts(), time.Since(t0).Milliseconds(), err))
			s.app.messageBox("Không mở được màn cài đặt", err.Error(), winapi.MB_OK|winapi.MB_ICONERROR)
			return
		}
		createMs = time.Since(t0)
	}
	s.app.markPhase("cài đặt", "settings/ShowWindow")
	// Đo RIÊNG từng lời gọi user32: trên máy này ShowWindow/SetForegroundWindow từng mất ~450 ms theo đợt
	// (xem logs/shell.log lượt e2e 00:45 — create chỉ 15 ms mà "open" tới 500 ms) ⇒ phải có số tách bạch
	// mới biết chỗ nào chậm, không đoán.
	tShow := time.Now()
	winapi.ShowWindow.Call(s.hwnd, winapi.SW_SHOWNORMAL)
	showMs := time.Since(tShow)
	s.requestFill()
	// (P9-shell7) SetForegroundWindow RA KHỎI LUỒNG PUMP: nhật ký thật của lượt e2e 00:45 cho thấy chính
	// lời gọi này từng ăn ~450 ms theo đợt (cùng ShowWindow). Nó CHỈ đưa cửa sổ lên trước — không cần xong
	// trước khi người dùng thấy cửa sổ ⇒ chạy ở goroutine, có ĐO và ghi vào bảng lệnh chậm nếu vượt ngưỡng.
	s.app.bringToFront(s.hwnd)
	s.app.logToFile(fmt.Sprintf("%s settings open mất %d ms (create %d ms, %d control, ShowWindow %d ms; SetForegroundWindow đã đưa ra goroutine — font dùng chung của vỏ; điền field + checklist ở LƯỢT SAU nên KHÔNG đọc đĩa trên pump)",
		ts(), time.Since(started).Milliseconds(), createMs.Milliseconds(), s.ctrlN, showMs.Milliseconds()))
}

// requestFill đọc `.env` ở GOROUTINE NỀN rồi báo pump điền vào form (wmAppFill).
// Đây là đường DUY NHẤT đọc `.env` cho việc MỞ MÀN ⇒ pump không bao giờ đọc đĩa ở đây; ảnh .env đọc
// được còn được đẩy vào `envSnapshot` dùng chung (mọi phần khác của vỏ đọc ảnh đó, và nó cũng là nguồn
// cho các đường GHI trên pump — xem onSave: ghi vẫn đọc tươi, sau khi ghi lại storeEnv).
func (s *settingsWindow) requestFill() {
	// Đọc .env nằm ở GOROUTINE NỀN rồi báo pump qua wmAppFill; ở test headless (skipWin32) không có hwnd
	// nhận thông báo nên test tự gọi applyFill — phần đọc đĩa vẫn ở goroutine nền như bản thật.
	go s.fillFromBackground()
}

// fillFromBackground đọc .env TỪ ĐĨA (goroutine nền) và báo pump áp vào form qua wmAppFill.
func (s *settingsWindow) fillFromBackground() {
	f, current := s.readEnv() // I/O đĩa — ở goroutine nền, KHÔNG trên pump
	if f != nil {
		s.app.storeEnv(f)
	}
	s.fillMu.Lock()
	s.fillVals = current
	s.fillMu.Unlock()
	if s.hwnd != 0 && !s.skipWin32 {
		winapi.PostMessageW.Call(s.hwnd, wmAppFill, 0, 0)
	}
}

// applyFill (CHỈ pump): áp giá trị .env đã đọc ở goroutine nền vào form + tính lại checklist, kèm đo và
// ghi log thời lượng `reload` / `refreshChecklist` (brief mục 2).
func (s *settingsWindow) applyFill() {
	s.fillMu.Lock()
	vals := s.fillVals
	s.fillVals = nil
	s.fillMu.Unlock()
	if vals == nil {
		vals = s.app.envSnapshotMap() // chưa kịp có kết quả nền ⇒ dùng ảnh dùng chung (bộ nhớ thuần)
	}
	started := time.Now()
	t0 := time.Now()
	if s.dirty.Load() {
		// Người dùng đã bắt đầu gõ trước khi lượt điền đến (điền là bất đồng bộ theo thiết kế) ⇒ KHÔNG
		// ghi đè ô đã có chữ; chỉ điền ô còn trống.
		s.reloadFromPreserving(vals)
	} else {
		s.reloadFrom(vals)
	}
	reloadMs := time.Since(t0)
	t1 := time.Now()
	s.refreshChecklist(true)
	checkMs := time.Since(t1)
	if !s.skipWin32 {
		s.app.logToFile(fmt.Sprintf("%s settings fill mất %d ms (reload %d ms, refreshChecklist %d ms, %d biến từ ảnh .env bộ nhớ — 0 lần đọc đĩa trên pump)",
			ts(), time.Since(started).Milliseconds(), reloadMs.Milliseconds(), checkMs.Milliseconds(), len(vals)))
	}
}

func (s *settingsWindow) close() {
	if s.hwnd != 0 {
		winapi.DestroyWindow.Call(s.hwnd)
		s.hwnd = 0
	}
	// Con trỏ tới control đã chết: xoá hết để không đường nào (applyPending/fill đến muộn) vẽ vào HWND
	// của cửa sổ đã huỷ. create() sẽ nạp lại toàn bộ khi mở lần sau.
	s.edits = map[string]uintptr{}
	s.showBtns = map[string]uintptr{}
	s.status = map[string]uintptr{}
	s.labels = map[string]uintptr{}
	s.edChecklist, s.stMsg, s.btnLive, s.btnDerive, s.btnAcl = 0, 0, 0, 0, 0
	// (VIỆC L2/L4) Bảng bố cục của cửa sổ VỪA CHẾT cũng phải bỏ: giữ lại là giữ handle của control đã huỷ
	// (và WM_SIZE của lần mở sau sẽ MoveWindow vào HWND cũ nếu Windows tái dùng giá trị đó).
	s.place = nil
	s.layoutReady = false
	s.off = 0
	// Xoá vai trò màu/kiểu nút của các control VỪA CHẾT khỏi bản đồ của App (HWND bị Windows tái dùng cho
	// control khác ⇒ giữ lại là tô sai màu).
	for _, h := range s.hwnds {
		delete(s.app.roles, h)
		delete(s.app.btnKinds, h)
	}
	s.hwnds = nil
	s.fillMu.Lock()
	s.fillVals = nil
	s.fillMu.Unlock()
	s.dirty.Store(false) // mở màn sau = lượt điền mới được quyền ghi đè
}

func (s *settingsWindow) create() error {
	a := s.app
	if !s.skipWin32 {
		// MỖI instance một LỚP RIÊNG (P9-keyinput — xem settingsClassPrefix): lượt create đầu đăng ký
		// lớp mang callback CỦA CHÍNH instance này; lượt create sau (mở lại sau khi Đóng) dùng lại lớp
		// đã đăng ký (classOK) — giữ đúng luật P9-shell4 "bấm Đóng rồi mở lại phải được".
		className := s.className
		if className == "" {
			className = fmt.Sprintf("%s#%d", settingsClassPrefix, settingsClassN.Add(1))
			s.className = className
		}
		if !s.classOK {
			a.markPhase("cài đặt", "settings/create/RegisterClassExW")
			wc := winapi.WNDCLASSEXW{
				CbSize:        uint32(unsafe.Sizeof(winapi.WNDCLASSEXW{})),
				LpfnWndProc:   s.cb,
				HInstance:     a.hInst,
				LpszClassName: winapi.UTF16(className),
				// (P9-shell11 · V1) NỀN LỚP = NULL, giống cửa sổ chính: nền do vỏ vẽ (WM_ERASEBKGND tô
				// colBg + trả 1), không để Windows/DefWindowProc tự tô bằng cọ lớp. Bất biến này kiểm
				// được bằng GetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND) == 0 (shell11_test.go).
				HbrBackground: 0,
			}
			wc.HCursor = a.cursorArrow // con trỏ nạp MỘT LẦN ở createGDI (không nạp lại trong message)
			if r, _, err := winapi.RegisterClassExW.Call(winapi.Ptr(unsafe.Pointer(&wc))); r == 0 {
				return fmt.Errorf("RegisterClassExW(%s): %v", className, err)
			}
			s.classOK = true
		}
		a.markPhase("cài đặt", "settings/create/CreateWindowExW")
		// (VIỆC L2/L3) settingsStyleBits: + WS_THICKFRAME (kéo dãn) + WS_MAXIMIZEBOX (phóng to)
		// + WS_VSCROLL (form dài hơn màn hình ⇒ cuộn — xem layout.go).
		style := settingsStyleBits()
		title := "Cài đặt — Khoá & kết nối (ghi vào argx/.env)"
		// (VIỆC L1) CAP theo vùng làm việc + KÉO VỊ TRÍ VÀO TRONG vùng đó. Đo được ở bản cũ: cửa sổ
		// 792×752 đặt tại (594,30) ⇒ mép phải 1386 > màn hình 1366 (mất 20 px) và đáy 782 > vùng làm
		// việc 738 (thò xuống dưới taskbar).
		work := winapi.WorkAreaRect()
		cw, ch := windowSizeForClient(setW+setScrollSlack, setH, style)
		cwCap, chCap := capSizeToWorkArea(cw, ch, int(work.Right-work.Left), int(work.Bottom-work.Top), mainWorkMarginX, mainWorkMarginY)
		wx, wy := clampPosToWorkArea(int(work.Right)-cwCap-40, int(work.Top)+30, cwCap, chCap, work)
		a.logToFile(fmt.Sprintf("%s cài đặt: xin %dx%d (thiết kế %dx%d + chỗ thanh cuộn) → CAP theo vùng làm việc %dx%d ⇒ cửa sổ %dx%d tại (%d,%d)",
			ts(), cw, ch, setW, setH, work.Right-work.Left, work.Bottom-work.Top, cwCap, chCap, wx, wy))
		hwnd, _, err := winapi.CreateWindowExW.Call(
			0, winapi.Ptr(unsafe.Pointer(winapi.UTF16(className))),
			winapi.Ptr(unsafe.Pointer(winapi.UTF16(title))),
			style, uintptr(wx), uintptr(wy), uintptr(cwCap), uintptr(chCap), a.hwnd, 0, a.hInst, 0)
		if hwnd == 0 {
			return fmt.Errorf("CreateWindowExW(settings): %v", err)
		}
		s.hwnd = hwnd
		a.applyTitleBar(s.hwnd) // màn cài đặt cũng phải TỐI (bản cũ: dải tiêu đề trắng)
	}
	s.ctrlN = 0
	a.markPhase("cài đặt", "settings/create/control")

	// (VIỆC L2/L4) BỐ CỤC = MỘT hàm thuần (computeSettingsGeom, layout.go) — không còn rải phép cộng `y`
	// trong lúc tạo control. Toạ độ tạo control lấy ĐÚNG từ bảng đó, mỗi control được ghi vào `s.place`
	// ⇒ WM_SIZE/WM_VSCROLL chỉ cần tính lại bảng rồi MoveWindow (không tạo lại ⇒ không mất chữ đang gõ).
	winW, winH := setW+setScrollSlack, setH
	if s.hwnd != 0 {
		// Bề rộng dùng để bố cục = VÙNG KHÁCH THẬT (đã trừ thanh cuộn + viền) ⇒ cột trạng thái bên phải
		// không bị đẩy ra ngoài cửa sổ.
		var client winapi.RECT
		winapi.GetClientRect.Call(s.hwnd, winapi.Ptr(unsafe.Pointer(&client)))
		if client.Right > client.Left && client.Bottom > client.Top {
			winW, winH = int(client.Right-client.Left), int(client.Bottom-client.Top)
		}
	}
	g := computeSettingsGeom(s.fields, winW)
	s.place = s.place[:0]
	mk := func(key, class, text string, style uintptr, id int, font uintptr, exStyle uintptr) uintptr {
		rc := g.rects[key]
		h := s.ctrl(class, text, style, int(rc.Left), int(rc.Top), int(rc.Right-rc.Left), int(rc.Bottom-rc.Top), id, font, exStyle)
		s.place = append(s.place, place{key: key, hwnd: h})
		return h
	}

	// Tiêu đề cửa sổ — CHỮ ACCENT, KHÔNG nền riêng (roleTitle ⇒ paint.go trả nền cửa sổ + SetBkMode
	// TRANSPARENT; bản cũ để nền xám của STATIC ⇒ "ô xám" giữa nền kem).
	a.role(mk("title", "STATIC", "CÀI ĐẶT — KHOÁ & KẾT NỐI (ghi vào argx/.env)", winapi.SS_LEFT, -1, a.fontBold, 0), roleTitle)

	// Mô tả bảo mật (gọn) — chữ phụ (roleMutedCtl): đọc được nhưng không tranh chấp với dữ liệu thật.
	a.role(mk("desc", "STATIC", "Khoá riêng lưu dạng VĂN BẢN THƯỜNG trong argx/.env — ai đọc được file là đọc được khoá; đừng commit .env. Vỏ không in khoá ra log/clipboard/mạng. Ô khoá để TRỐNG = giữ nguyên khoá hiện có.", winapi.SS_LEFT, -1, a.font, 0), roleMutedCtl)

	lastGroup := ""
	gi := 0
	for i, f := range s.fields {
		// Tiêu đề nhóm (cùng quy tắc với computeSettingsGeom: đánh số nhóm theo thứ tự xuất hiện)
		if f.Group != lastGroup {
			lastGroup = f.Group
			a.role(mk(fmt.Sprintf("g%d.title", gi), "STATIC", "▸ "+f.Group, winapi.SS_LEFT, -1, a.fontBold, 0), roleTitle)
			gi++
		}

		// Nhãn (căn phải, độ rộng cố định) — chữ phụ
		a.role(mk(fmt.Sprintf("f%d.lbl", i), "STATIC", f.Label, winapi.SS_RIGHT, -1, a.font, 0), roleMutedCtl)

		id := idFieldBase + i
		switch f.Kind {
		case settings.KindChoice:
			// (P9-shell11 · V2 (b)) COMBOBOX GIỮ NATIVE: không owner-draw, không tự vẽ — chỉ bỏ viền lõm
			// 3D của hệ thống (vốn không đặt cho combo) và dùng CÙNG bảng màu qua WM_CTLCOLOR* (roleInput
			// ⇒ nền colField + chữ colFieldInk) + font Segoe UI của vỏ (a.font, đặt MỘT LẦN qua WM_SETFONT
			// trong ctrl()). Vì sao giữ native: danh sách xổ xuống, bàn phím, cuộn, IME… của combo là hàng
			// nghìn dòng hành vi Windows đã làm đúng — tự vẽ lại chỉ để đổi màu là đánh đổi sai.
			h := mk(fmt.Sprintf("f%d.ctl", i), "COMBOBOX", "", winapi.CBS_DROPDOWNLIST, idComboBase+i, a.font, 0)
			for _, c := range f.Choices {
				winapi.SendMessageW.Call(h, winapi.CB_ADDSTRING, 0, winapi.Ptr(unsafe.Pointer(winapi.UTF16(c))))
			}
			a.role(h, roleInput)
			s.edits[f.Key] = h
		default:
			// ES_AUTOHSCROLL BẮT BUỘC cho ô single-line (P9-keyinput): thiếu nó, EDIT KHÔNG cuộn ngang và
			// Windows CHẶN gõ/dán vượt bề rộng nhìn thấy — ô khoá rộng 250 px chỉ chứa ~22 ký tự ● ⇒ key
			// 66 ký tự (0x + 64 hex) bị cắt lặng lẽ, "nhập key không nhận". Có autohscroll thì nội dung
			// cuộn theo caret ⇒ KHÔNG thêm giới hạn nào khác: không ES_NUMBER (chặn hex a-f), không
			// EM_SETLIMITTEXT (mặc định single-line cho tới 32 767 ký tự — đủ cả 128), không filter WM_CHAR.
			// ES_PASSWORD giữ nguyên: ký tự che chỉ thay CÁCH HIỂN THỊ, không giới hạn số ký tự.
			style := uintptr(winapi.ES_LEFT | winapi.ES_AUTOHSCROLL)
			if f.Kind == settings.KindSecret {
				style |= winapi.ES_PASSWORD
			}
			// (P9-shell11 · V2 (a)+(c)) Ô NHẬP PHẲNG:
			//   (a) BỎ WS_EX_CLIENTEDGE — viền LÕM 3D của hệ thống là thứ tạo "khung xám" lạc tông giữa
			//       màn kem (đúng phản hồi "ô nhập/xung đột Cài đặt xấu, không đồng bộ").
			//   (c) VIỀN PHẲNG bằng WS_BORDER (1 px, cách ĐƠN GIẢN NHẤT). Lý do chọn nó thay vì vẽ khung
			//       #E5E2D9 trong WM_PAINT của cha:
			//         · màn Cài đặt vốn KHÔNG có WM_PAINT (nó không vẽ thẻ) ⇒ phải thêm cả một đường vẽ +
			//           bảng toạ độ field + theo dõi cuộn (layoutControls MoveWindow con, viền do cha vẽ
			//           sẽ ĐỨNG YÊN nếu không invalidate lại đúng lúc) — thêm ba chỗ có thể lệch;
			//         · WS_BORDER do chính control vẽ ⇒ viền đi theo control khi cuộn/kéo dãn, miễn phí;
			//         · không thêm GDI object nào (đúng luật "chỉ đọc cache khi vẽ").
			//       ĐÁNH ĐỔI ĐÃ BIẾT: màu viền do Windows chọn (khung hệ thống, 1 px tối) chứ không phải
			//       #E5E2D9; cần đúng màu token thì phải làm đường vẽ của cha (đã cân nhắc, xem trên).
			//   Nền/chữ của ô do WM_CTLCOLOREDIT trả: colField #F0EEE5 + colFieldInk #3D3929 (theme.go).
			ed := a.role(mk(fmt.Sprintf("f%d.ctl", i), "EDIT", "", style|winapi.WS_BORDER, id, a.font, 0), roleInput)
			s.edits[f.Key] = ed
			if f.Kind == settings.KindSecret {
				// Ký tự che ● (đồng bộ với mask "••••••••"): người dùng gõ chữ mới cũng không lộ ký tự.
				winapi.SendMessageW.Call(ed, winapi.EM_SETPASSWORDCHAR, passwordChar, 0)
				if f.PermanentMask {
					// Ô khoá riêng ẩn vĩnh viễn: KHÔNG tạo nút Hiện, không đưa vào s.showBtns.
					// Nhãn trạng thái hiển thị "[🔒 ẨN VĨNH VIỄN]"
					s.status[f.Key] = a.role(mk(fmt.Sprintf("f%d.status", i), "STATIC", "[🔒 ẨN VĨNH VIỄN]", winapi.SS_LEFT, idStatusBase+i, a.font, 0), roleMutedCtl)
				} else {
					if f.HasGenerator {
						// Nút "Tạo" token ngẫu nhiên 32 hex
						a.btnKind(mk(fmt.Sprintf("f%d.gen", i), "BUTTON", "Tạo", winapi.BS_OWNERDRAW, idGenBase+i, a.font, 0), btnDefault)
					}
					// Nút "Hiện/Ẩn" + ô trạng thái — nút độ rộng thống nhất btnW
					s.showBtns[f.Key] = a.btnKind(mk(fmt.Sprintf("f%d.show", i), "BUTTON", "Hiện", winapi.BS_OWNERDRAW, idShowBase+i, a.font, 0), btnDefault)
					s.status[f.Key] = a.role(mk(fmt.Sprintf("f%d.status", i), "STATIC", "TRỐNG", winapi.SS_LEFT, idStatusBase+i, a.font, 0), roleMutedCtl)
				}
			}
		}
	}

	// Checklist "Bật LIVE" — vùng ĐỌC kiểu terminal: font mono + nền colLogBg + chữ colLogText (roleLog)
	a.role(mk("cl.title", "STATIC", "CHECKLIST \"BẬT LIVE\" (nút chỉ mở khi mọi mục chặn đều xanh)", winapi.SS_LEFT, -1, a.fontBold, 0), roleTitle)
	// (P9-shell11 · V2 (a)) Checklist cũng là EDIT ⇒ cũng bỏ viền lõm 3D (giữ WS_BORDER phẳng, 1 px);
	// nền/chữ vẫn là vùng tối ấm của vỏ (roleLog ⇒ colLogBg/colLogText) như vùng LOG cửa sổ chính.
	s.edChecklist = a.role(mk("cl.edit", "EDIT", "", winapi.ES_LEFT|winapi.ES_MULTILINE|winapi.ES_READONLY|winapi.WS_VSCROLL|winapi.WS_BORDER,
		idEdChecklist, s.app.fontMono, 0), roleLog)

	// 8 nút MỘT hàng (quyết định 6 — P9-shell12): tạo theo settingsButtonRow; rect "b.N" do layout.go đặt
	// theo chỉ số toàn cục. Handle các nút cần thao tác sau gán qua switch ID.
	for i, b := range settingsButtonRow {
		h := a.btnKind(mk(fmt.Sprintf("b.%d", i), "BUTTON", b.Text, winapi.BS_OWNERDRAW, b.ID, s.app.font, 0), b.Kind)
		switch b.ID {
		case idBtnDerive:
			s.btnDerive = h
		case idBtnLive:
			s.btnLive = h
		case idBtnAcl:
			s.btnAcl = h
		}
	}

	// Dòng thông báo
	s.stMsg = a.role(mk("msg", "STATIC", "", winapi.SS_LEFT, idStSettingsMsg, s.app.fontBold, 0), roleValue)

	// (VIỆC L2/L4) Đặt bố cục lần đầu qua ĐÚNG hàm mà resize/cuộn dùng + đặt dải cuộn dọc. Từ đây WM_SIZE
	// và WM_VSCROLL mới được thi hành (layoutReady).
	s.off = 0
	s.layoutReady = true
	s.layoutControls(winW, winH)
	if !s.skipWin32 {
		a.logToFile(fmt.Sprintf("%s cài đặt bố cục: vùng khách %dx%d · %d control · nội dung cao %d px ⇒ %s",
			ts(), winW, winH, s.ctrlN, g.ContentH,
			map[bool]string{true: "phải cuộn " + fmt.Sprint(g.ContentH-winH) + " px (thanh cuộn dọc)", false: "vừa khung"}[g.ContentH > winH]))
	}
	return nil
}

func (s *settingsWindow) ctrl(class, text string, style uintptr, x, y, w, h int, id int, font uintptr, exStyle uintptr) uintptr {
	s.ctrlN++
	if s.skipWin32 {
		// Test headless: trả handle GIẢ (không phải cửa sổ thật) để đường điền form / thu draft / checklist
		// chạy TRỌN vòng lặp qua mọi field; mọi lời gọi winapi với handle giả đều trả về ngay (không crash).
		if id < 0 {
			return 0
		}
		return 0xF000_0000 | uintptr(id)
	}
	hwnd, _, _ := winapi.CreateWindowExW.Call(
		exStyle,
		winapi.Ptr(unsafe.Pointer(winapi.UTF16(class))),
		winapi.Ptr(unsafe.Pointer(winapi.UTF16(text))),
		winapi.WS_CHILD|winapi.WS_VISIBLE|style,
		uintptr(x), uintptr(y), uintptr(w), uintptr(h),
		s.hwnd, uintptr(id), s.app.hInst, 0)
	if hwnd != 0 && font != 0 {
		winapi.SendMessageW.Call(hwnd, winapi.WM_SETFONT, font, 1)
	}
	if hwnd != 0 {
		s.hwnds = append(s.hwnds, hwnd) // để close() xoá vai trò màu (HWND bị Windows tái dùng)
	}
	return hwnd
}

// findControl lấy handle control của màn cài đặt theo id (cùng cách với App.findControl).
func (s *settingsWindow) findControl(id int) uintptr {
	if s.hwnd == 0 {
		return 0
	}
	h, _, _ := winapi.User32.NewProc("GetDlgItem").Call(s.hwnd, uintptr(id))
	return h
}

// (P9-shell10) windowX() đã bị BỎ: vị trí màn cài đặt nay do clampPosToWorkArea quyết định (bản cũ
// `wantX = ScreenSize().x - setW - 40` rồi CreateWindowExW cộng thêm 60 ⇒ mép phải chạy ra NGOÀI màn hình:
// đo được rect=(594,30)-(1386,782) trên màn 1366 px).

// readEnv đọc `.env` hiện tại (CHỈ ĐỌC) — GỌI Ở GOROUTINE NỀN hoặc ở đường GHI có ý thức, KHÔNG gọi trong
// đường "mở màn/vẽ form" trên pump (P9-shell4). Ba chỗ dùng hợp lệ:
//   - requestFill(): goroutine nền đọc tươi cho việc mở màn;
//   - onSave/onDeleteKey: đọc TƯƠI trước khi GHI (không bao giờ ghi mù);
//   - onEnableLive: cổng AN TOÀN LIVE (ngoại lệ có chủ ý, có đo + log thời lượng).
func (s *settingsWindow) readEnv() (*envfile.File, map[string]string) {
	s.envReads.Add(1)
	current := map[string]string{}
	f, err := envfile.Load(s.app.Root.EnvPath)
	if err != nil {
		return nil, current
	}
	for _, k := range f.Keys() {
		v, _ := f.Get(k)
		current[k] = v
	}
	return f, current
}

// reload đổ giá trị .env ĐÃ LƯU vào form — CHỈ PUMP, KHÔNG đọc đĩa.
//
// P9-shell4: nguồn là ẢNH .env dùng chung (`envSnapshotMap`, do loader/requestFill cập nhật ở goroutine
// nền). Bản cũ: `reload()` gọi `readEnv()` = `envfile.Load` ⇒ mỗi lần mở màn/lưu là một lần I/O đĩa trên
// luồng pump. Ô CHE được ĐIỀN MASK '••••••••' khi .env có giá trị (không bao giờ nạp plaintext lên màn
// hình — P9-shell3); ô trống → để trống + "TRỐNG". Bấm "Hiện" (có xác nhận) mới xem lại giá trị thật.
func (s *settingsWindow) reload() {
	s.reloadFrom(s.app.envSnapshotMap())
}

// reloadFrom đổ một BẢN ĐỒ giá trị .env (bộ nhớ) vào form — dùng cho cả reload() lẫn đường vừa ghi xong
// (onSave/onDeleteKey/onEnableLive truyền thẳng file VỪA GHI, nên không cần chờ lượt loader nào).
func (s *settingsWindow) reloadFrom(current map[string]string) {
	s.reloadFromMode(current, false)
}

// reloadFromPreserving giống reloadFrom nhưng KHÔNG ghi đè ô người dùng ĐÃ CÓ chữ — dùng cho lượt điền
// đến MUỘN (wmAppFill chạy sau khi cửa sổ đã hiện: người dùng có thể đã bắt đầu gõ/dán; ghi đè là mất
// chữ của họ, một lỗi thật vì điền form nay là bất đồng bộ theo yêu cầu brief mục 3).
func (s *settingsWindow) reloadFromPreserving(current map[string]string) {
	s.reloadFromMode(current, true)
}

func (s *settingsWindow) reloadFromMode(current map[string]string, onlyEmpty bool) {
	if current == nil {
		current = map[string]string{}
	}
	for _, f := range s.fields {
		hwnd := s.edits[f.Key]
		if hwnd == 0 {
			continue
		}
		if f.Kind == settings.KindChoice {
			cur := strings.TrimSpace(current[f.Key])
			idx := -1
			if f.Key == "NETWORK" {
				prof, _ := settings.NetworkProfileByID(cur)
				if strings.Contains(strings.ToLower(cur), "solana") || strings.EqualFold(strings.TrimSpace(current["CHAIN_ID"]), "solana-mainnet") {
					prof = settings.SupportedNetworks[1]
				}
				for j, c := range f.Choices {
					if strings.Contains(strings.ToLower(c), string(prof.ID)) {
						idx = j
						break
					}
				}
			} else {
				for j, c := range f.Choices {
					if strings.EqualFold(c, cur) {
						idx = j
						break
					}
				}
			}
			if idx < 0 {
				idx = 0
			}
			winapi.SendMessageW.Call(hwnd, winapi.CB_SETCURSEL, uintptr(idx), 0)
			continue
		}
		if f.Kind == settings.KindSecret {
			if onlyEmpty && strings.TrimSpace(s.app.getText(hwnd)) != "" {
				continue // người dùng đã gõ/dán gì đó vào ô này ⇒ để nguyên
			}
			s.setSecretShown(f.Key, current[f.Key], false)
			continue
		}
		if onlyEmpty && strings.TrimSpace(s.app.getText(hwnd)) != "" {
			continue // ô đã có nội dung người dùng nhập ⇒ không ghi đè
		}
		winapi.SetWindowTextW.Call(hwnd, winapi.Ptr(unsafe.Pointer(winapi.UTF16(current[f.Key]))))
	}
	s.setMsg("", false)
}

// envMapOf chuyển một envfile.File (vừa đọc/vừa ghi) thành bản đồ key→value cho reloadFrom.
func envMapOf(f *envfile.File) map[string]string {
	out := map[string]string{}
	if f == nil {
		return out
	}
	for _, k := range f.Keys() {
		v, _ := f.Get(k)
		out[k] = v
	}
	return out
}

// setSecretShown đặt trạng thái hiển thị của MỘT ô bí mật — CHỈ gọi trên pump.
// shown=true ⇒ hiện GIÁ TRỊ THẬT (bỏ ký tự che; envValue phải khác rỗng).
// shown=false ⇒ che: ô = secretMask khi .env có giá trị, TRỐNG khi không; nút "Hiện" disable nếu trống.
// Giá trị thật KHÔNG BAO GIỜ đi vào log/status — status chỉ nói "…4 ký tự cuối" (SecretStatusText).
func (s *settingsWindow) setSecretShown(key, envValue string, shown bool) {
	ed := s.edits[key]
	if ed == 0 {
		return
	}
	f, _ := settings.FieldByKey(key)
	if f.PermanentMask {
		// Khoá riêng ẩn vĩnh viễn: tuyệt đối không cho phép hiện lại ký tự thật trên màn hình
		shown = false
	}
	has := strings.TrimSpace(envValue) != ""
	if shown && has {
		winapi.SendMessageW.Call(ed, winapi.EM_SETPASSWORDCHAR, 0, 0) // bỏ che — thấy ký tự thật
		winapi.Redraw(ed)
		winapi.SetWindowTextW.Call(ed, winapi.Ptr(unsafe.Pointer(winapi.UTF16(envValue))))
		s.revealed[key] = true
		if b := s.showBtns[key]; b != 0 {
			winapi.SetWindowTextW.Call(b, winapi.Ptr(unsafe.Pointer(winapi.UTF16("Ẩn"))))
		}
		s.setSecretStatus(key, "ĐANG HIỆN — bấm \"Ẩn\" khi xem xong, đừng chụp màn hình")
		return
	}
	winapi.SendMessageW.Call(ed, winapi.EM_SETPASSWORDCHAR, passwordChar, 0)
	winapi.Redraw(ed)
	text := ""
	if has {
		text = secretMask
	}
	winapi.SetWindowTextW.Call(ed, winapi.Ptr(unsafe.Pointer(winapi.UTF16(text))))
	s.revealed[key] = false
	if b := s.showBtns[key]; b != 0 {
		winapi.SetWindowTextW.Call(b, winapi.Ptr(unsafe.Pointer(winapi.UTF16("Hiện"))))
	}
	if f.PermanentMask {
		if has {
			s.setSecretStatus(key, "[🔒 ĐÃ LƯU - ẨN VĨNH VIỄN]")
		} else {
			s.setSecretStatus(key, "TRỐNG")
		}
	} else {
		s.setSecretStatus(key, settings.SecretStatusText(envValue))
	}
	s.app.enable(s.showBtns[key], has)
}

// setSecretStatus đổ chữ trạng thái của ô bí mật (nút "Hiện" đứng cạnh).
func (s *settingsWindow) setSecretStatus(key, text string) {
	if st := s.status[key]; st != 0 {
		winapi.SetWindowTextW.Call(st, winapi.Ptr(unsafe.Pointer(winapi.UTF16(text))))
	}
}

// collectDraft gom những trường NGƯỜI DÙNG ĐỔI (tối thiểu hoá diff ghi vào .env).
// Ô bí mật: giá trị trong ô là MASK '••••••••' hoặc TRỐNG ⇒ KHÔNG đưa vào draft ⇒ giữ nguyên
// giá trị cũ trong .env (tuyệt đối không ghi chuỗi mask xuống đĩa — P9-shell3).
func (s *settingsWindow) collectDraft(current map[string]string) map[string]string {
	out := map[string]string{}
	for _, f := range s.fields {
		hwnd := s.edits[f.Key]
		if hwnd == 0 {
			continue
		}
		var val string
		if f.Kind == settings.KindChoice {
			val = s.comboText(hwnd, f.Choices)
			if f.Key == "NETWORK" {
				if strings.Contains(strings.ToLower(val), "solana") {
					val = "solana"
				} else {
					val = "arbitrum"
				}
			}
		} else {
			val = s.app.getText(hwnd)
		}
		val = strings.TrimSpace(val)
		if f.Kind == settings.KindSecret {
			if val != "" && val != secretMask {
				out[f.Key] = val // chỉ ghi khi người dùng DÁN/GÕ giá trị mới
			}
			continue
		}
		if val != strings.TrimSpace(current[f.Key]) {
			out[f.Key] = val
		}
	}
	return out
}

func (s *settingsWindow) comboText(hwnd uintptr, choices []string) string {
	idx, _, _ := winapi.SendMessageW.Call(hwnd, winapi.CB_GETCURSEL, 0, 0)
	if int(idx) >= 0 && int(idx) < len(choices) {
		return choices[int(idx)]
	}
	return ""
}

func (s *settingsWindow) setMsg(text string, isError bool) {
	if s.stMsg == 0 {
		return
	}
	_ = isError
	winapi.SetWindowTextW.Call(s.stMsg, winapi.Ptr(unsafe.Pointer(winapi.UTF16(text))))
}

// applyPending đổ kết quả do goroutine nền nộp (icacls) lên ô thông báo và mở lại nút — CHỈ pump.
// MỘT đoạn tới hạn duy nhất (bản cũ Lock/Unlock/Lock 2 lần liên tiếp — không deadlock vì có Unlock
// ở giữa, nhưng là check-then-act rời rạc; giờ gộp lại cho đúng và dễ chứng minh).
func (s *settingsWindow) applyPending() {
	s.mu.Lock()
	msg, done := s.aclMsg, s.aclDone
	if done {
		s.aclMsg, s.aclDone = "", false
	}
	s.mu.Unlock()
	if done {
		s.setMsg(msg, false)
		s.app.enable(s.btnAcl, true)
	}
}

// refreshChecklist tính lại checklist "Bật LIVE" từ .env THẬT (không phải từ form chưa lưu).
//
// Gate 1s (force=false khi đến từ wake): bản cũ đọc .env trên pump CHO MỖI wake — mà wake bắn ra cho
// từng dòng stdout của tiến trình con ⇒ lúc bot khởi động in log dồn dập là bão đọc đĩa trên luồng UI.
// force=true khi người dùng thao tác trực tiếp (mở màn, lưu, xoá khoá).
func (s *settingsWindow) refreshChecklist(force bool) {
	s.mu.Lock()
	if !force && time.Since(s.lastChecklist) < time.Second {
		s.mu.Unlock()
		return
	}
	s.lastChecklist = time.Now()
	s.mu.Unlock()
	// (B)+(C): .env lấy từ ảnh DÙNG CHUNG của loader (envSnapshotMap — bộ nhớ thuần, KHÔNG đọc đĩa trên
	// pump). Bản cũ readEnv() đọc .env tại đây — chạy NGAY khi mở Cài đặt (show) và theo MỖI wake ⇒
	// bão I/O trên luồng UI lúc bot in log dồn dập. Ảnh có thể trống trong ~2s đầu sau khi mở vỏ
	// (chưa có lượt loader nào) — checklist sẽ tự đầy ở wake kế tiếp (wmAppDrain → refreshChecklist).
	// Các lượt GHI .env (onSave/onDeleteKey/onEnableLive) vẫn đọc đĩa tươi — đó là đường ghi chuẩn.
	current := s.app.envSnapshotMap()
	match := ""
	key := strings.TrimSpace(current["PRIVATE_KEY"])
	wallet := strings.TrimSpace(current["WALLET_ADDRESS"])
	if key != "" && wallet != "" {
		if derived, err := keys.AddressFromKeyHex(key); err == nil {
			if keys.SameAddress(derived, wallet) {
				match = "true"
			} else {
				match = "false"
			}
		}
	}
	s.mu.Lock()
	keyStatus := s.keyStatus
	s.mu.Unlock()
	checks := settings.LiveChecklist(settings.LiveInput{Current: current, KeyStatus: keyStatus, KeyMatchesWallet: match})
	lines := []string{}
	for _, c := range checks {
		mark := "[ ]"
		if c.OK {
			mark = "[x]"
		}
		kind := ""
		if !c.Blocking {
			kind = " (cảnh báo)"
		}
		line := mark + " " + c.Label + kind
		if strings.TrimSpace(c.Detail) != "" {
			line += " — " + c.Detail
		}
		lines = append(lines, line)
	}
	if reasons := settings.Reasons(checks); len(reasons) > 0 {
		lines = append(lines, "", "Còn thiếu: "+strings.Join(reasons, " · "))
	} else {
		lines = append(lines, "", "Đủ điều kiện bật LIVE (vẫn phải xác nhận bằng hộp thoại).")
	}
	winapi.SetWindowTextW.Call(s.edChecklist, winapi.Ptr(unsafe.Pointer(winapi.UTF16(strings.Join(lines, "\r\n")))))
	s.app.enable(s.btnLive, settings.LiveReady(checks) && !s.app.busy.Load())
}

// onSave: kiểm tra TRƯỚC (khoá↔ví, loopback, kiểu số…) rồi mới ghi nguyên tử + sao lưu.
func (s *settingsWindow) onSave() {
	// `current` lấy từ ẢNH .env dùng chung (bộ nhớ) — mọi lần MỞ màn cài đặt đều đọc tươi ở goroutine nền
	// (requestFill → storeEnv), nên ảnh không cũ hơn lần mở màn; đường GHI bên dưới vẫn đọc đĩa TƯƠI
	// (không bao giờ ghi mù theo bộ nhớ).
	current := s.app.envSnapshotMap()
	draft := s.collectDraft(current)
	if len(draft) == 0 {
		s.setMsg("Không có gì thay đổi để lưu.", false)
		return
	}
	verdict := settings.PlanSave(settings.SaveInput{Draft: draft, Current: current})
	if !verdict.OK() {
		s.setMsg("KHÔNG ghi gì — "+strings.Join(verdict.Problems, " | "), true)
		s.app.messageBox("Không ghi được argx/.env",
			"Đã kiểm nhưng chưa ghi (fail-closed):\n\n• "+strings.Join(verdict.Problems, "\n• "), winapi.MB_OK|winapi.MB_ICONERROR)
		return
	}
	f, _ := s.readEnv()
	if f == nil {
		s.app.messageBox("Lỗi", "Không đọc được "+s.app.Root.EnvPath, winapi.MB_OK|winapi.MB_ICONERROR)
		return
	}
	if err := f.SetMany(verdict.Updates); err != nil {
		s.setMsg("Lỗi khi sửa nội dung .env: "+err.Error(), true)
		s.app.messageBox("Lỗi", err.Error(), winapi.MB_OK|winapi.MB_ICONERROR)
		return
	}
	backup, err := f.Save(envfile.SaveOptions{Backup: true, Now: time.Now})
	if err != nil {
		s.setMsg("Lỗi khi ghi .env: "+err.Error(), true)
		s.app.messageBox("Lỗi ghi .env", err.Error(), winapi.MB_OK|winapi.MB_ICONERROR)
		return
	}
	s.lastSavedBackup = backup
	s.app.restartNeeded.Store(true)
	// Ảnh .env dùng chung = nội dung VỪA GHI ⇒ reload() (bộ nhớ) và checklist hiện đúng ngay, không phải
	// chờ lượt loader nào; cũng không sinh đường "reload đọc lại đĩa trên pump".
	s.app.storeEnv(f)
	note := fmt.Sprintf("Đã lưu %d biến vào argx/.env (sao lưu: %s)", len(verdict.Updates), filepath.Base(backup))
	if len(verdict.Warnings) > 0 {
		note += " — cảnh báo: " + strings.Join(verdict.Warnings, " | ")
	}
	s.setMsg(note+" · CẦN KHỞI ĐỘNG LẠI BOT.", false)
	s.app.Logf("[vỏ] %s", note)
	s.reloadFrom(envMapOf(f))
	s.refreshChecklist(true)
	s.app.requestRefresh(false)
	s.app.messageBox("Đã lưu cấu hình",
		note+"\n\nBắt buộc: KHỞI ĐỘNG LẠI bot để giá trị mới có hiệu lực (nút \"Chạy bot\" ở cửa sổ chính).",
		winapi.MB_OK|winapi.MB_ICONINFORMATION)
	if s.app.bot.Running() && s.app.confirm("Khởi động lại bot ngay?", "Nhân bot đang chạy với cấu hình CŨ.\nDừng và chạy lại ngay bây giờ?") {
		s.app.onStopBot()
		s.app.onStartBot()
	}
}

// onDerive: suy địa chỉ từ khoá trong ô CHE và ĐIỀN vào ô WALLET_ADDRESS (không ghi gì).
func (s *settingsWindow) onDerive() {
	keyText := s.app.getText(s.edits["PRIVATE_KEY"])
	if strings.TrimSpace(keyText) == "" {
		s.setMsg("Ô khoá đang TRỐNG — dán khoá vào ô \"Khoá riêng\" trước rồi bấm lại.", true)
		return
	}
	if keyText == secretMask {
		s.setMsg("Ô khoá đang CHE (••••••••) = giữ khoá hiện có — không suy được địa chỉ từ mask. Dán khoá mới vào ô rồi bấm lại.", true)
		return
	}
	netText := s.comboText(s.edits["NETWORK"], s.fields[0].Choices)
	isSolana := strings.Contains(strings.ToLower(netText), "solana")

	var addr string
	var err error
	if isSolana {
		addr, err = keys.SolanaAddressFromKeyBase58(keyText)
	} else {
		addr, err = keys.AddressFromKeyHex(keyText)
	}
	if err != nil {
		s.setMsg("Khoá không đọc được: "+err.Error(), true)
		s.app.messageBox("Khoá không hợp lệ", err.Error(), winapi.MB_OK|winapi.MB_ICONERROR)
		return
	}
	winapi.SetWindowTextW.Call(s.edits["WALLET_ADDRESS"], winapi.Ptr(unsafe.Pointer(winapi.UTF16(addr))))
	s.setMsg("Đã điền WALLET_ADDRESS = "+addr+" (suy từ khoá). Bấm \"Áp dụng\" để lưu — lúc đó vỏ sẽ kiểm lại khoá↔ví.", false)
}

// onDeleteKey: xoá PRIVATE_KEY khỏi .env, xác nhận 2 bước.
func (s *settingsWindow) onDeleteKey() {
	current := s.app.envSnapshotMap()
	if strings.TrimSpace(current["PRIVATE_KEY"]) == "" {
		s.setMsg("PRIVATE_KEY đang TRỐNG — không có gì để xoá.", false)
		return
	}
	if !s.app.confirm("Xoá khoá riêng — bước 1/2",
		"Đưa PRIVATE_KEY trong argx/.env về TRỐNG?\n\nNếu đang MODE=LIVE, bot sẽ KHÔNG chạy được nữa cho tới khi bạn nhập lại khoá.") {
		return
	}
	if !s.app.confirm("Xoá khoá riêng — bước 2/2",
		"XÁC NHẬN LẦN CUỐI: xoá khoá riêng khỏi argx/.env?\n\n(Bản .env cũ vẫn được sao lưu sang .env.bak.<thời-gian> — bản sao lưu CÓ chứa khoá, hãy tự xử lý file đó.)") {
		return
	}
	f, _ := s.readEnv()
	if f == nil {
		s.setMsg("Không đọc được .env", true)
		return
	}
	if err := f.Set("PRIVATE_KEY", ""); err != nil {
		s.setMsg("Lỗi: "+err.Error(), true)
		return
	}
	backup, err := f.Save(envfile.SaveOptions{Backup: true, Now: time.Now})
	if err != nil {
		s.setMsg("Lỗi khi ghi .env: "+err.Error(), true)
		return
	}
	s.app.restartNeeded.Store(true)
	s.app.storeEnv(f) // ảnh dùng chung = nội dung vừa ghi (mask/checklist hiện đúng ngay)
	msg := "Đã xoá PRIVATE_KEY (để TRỐNG). Sao lưu: " + filepath.Base(backup) + " · CẦN KHỞI ĐỘNG LẠI bot."
	s.setMsg(msg, false)
	s.app.Logf("[vỏ] %s", msg)
	s.reloadFrom(envMapOf(f))
	s.refreshChecklist(true)
	s.app.requestRefresh(false)
}

// onCheckWallet: kiểm tra địa chỉ ví công khai (không khoá, không tx).
func (s *settingsWindow) onCheckWallet() {
	current := s.app.envSnapshotMap() // bộ nhớ: không đọc đĩa trên pump (chỉ dùng để lấy giá trị mặc định)
	addr := strings.TrimSpace(s.app.getText(s.edits["WALLET_ADDRESS"]))
	if addr == "" {
		addr = strings.TrimSpace(current["WALLET_ADDRESS"])
	}
	if addr == "" {
		s.setMsg("Chưa có WALLET_ADDRESS để kiểm.", true)
		return
	}
	netText := s.comboText(s.edits["NETWORK"], s.fields[0].Choices)
	isSolana := strings.Contains(strings.ToLower(netText), "solana")
	if isSolana {
		if !keys.IsValidSolanaAddress(addr) {
			s.setMsg("WALLET_ADDRESS không phải địa chỉ Solana hợp lệ (Base58 32-44 ký tự).", true)
			return
		}
		s.setMsg("Địa chỉ ví Solana (Base58) chuẩn xác: "+addr, false)
		return
	}
	rpc := strings.TrimSpace(s.app.getText(s.edits["RPC_URL_PRIMARY"]))
	if rpc == "" {
		rpc = strings.TrimSpace(current["RPC_URL_PRIMARY"])
	}
	if _, err := keys.NormalizeAddress(addr); err != nil {
		s.setMsg("WALLET_ADDRESS không hợp lệ: "+err.Error(), true)
		return
	}
	s.setMsg("Đang hỏi eth_getCode cho "+addr+" …", false)
	s.app.Logf("[vỏ] kiểm ví trên chain (chỉ địa chỉ công khai): %s", addr)
	go func() {
		var st, detail string
		if code, err := chaincheck.CodeAt(rpc, addr, 8*time.Second); err != nil {
			detail = err.Error()
			s.app.Logf("[vỏ] không kiểm được ví: %v", err)
		} else {
			st = keys.ClassifyCode(code)
			detail = st
			s.app.Logf("[vỏ] eth_getCode ⇒ %s (độ dài mã: %d ký tự)", st, len(code))
		}
		// GHI TRẠNG THÁI DƯỚI MUTEX (bản cũ ghi thẳng s.keyStatus từ goroutine — data race),
		// rồi nhờ pump vẽ lại qua wake — goroutine KHÔNG đụng control.
		s.mu.Lock()
		s.keyStatus, s.keyStatusDetail = st, detail
		s.mu.Unlock()
		s.app.wake()
		s.app.enqueue("[vỏ] kết quả kiểm ví: " + s.statusLine())
	}()
}

func (s *settingsWindow) statusLine() string {
	s.mu.Lock()
	status, detail := s.keyStatus, s.keyStatusDetail
	s.mu.Unlock()
	switch status {
	case "EOA":
		return "ví THƯỜNG (EOA) — bot ký được"
	case "EIP7702":
		return "CẢNH BÁO: ví uỷ nhiệm EIP-7702 (0xef0100…) — KHÔNG dùng như EOA"
	case "CONTRACT":
		return "CẢNH BÁO: địa chỉ là HỢP ĐỒNG — bot không ký được bằng khoá EOA"
	default:
		return "chưa kiểm được: " + detail
	}
}

// onEnableLive: chỉ mở khi checklist xanh (mọi mục chặn OK).
//
// Vì sao đây là chỗ DUY NHẤT còn đọc `.env` TƯƠI trên pump (P9-shell4, ngoại lệ có chủ ý — đã rà lại):
// đây là cổng AN TOÀN bật TIỀN THẬT; quyết định phải dựa trên nội dung .env HIỆN TẠI trên đĩa, không phải
// ảnh bộ nhớ (có thể cũ tới một lần mở màn). File chỉ ~5 KB, người dùng bấm có ý thức, và thời lượng được
// ĐO + LOG nếu vượt 50 ms ⇒ nếu nó từng là thủ phạm "Not Responding" thì lần sau có bằng chứng trong log.
func (s *settingsWindow) onEnableLive() {
	tRead := time.Now()
	_, current := s.readEnv()
	if d := time.Since(tRead); d > 50*time.Millisecond {
		s.app.logToFile(fmt.Sprintf("%s CẢNH BÁO: đọc .env tươi cho cổng LIVE mất %d ms (ngoại lệ có chủ ý: cổng an toàn LIVE đọc đĩa trên pump)",
			ts(), d.Milliseconds()))
	}
	key := strings.TrimSpace(current["PRIVATE_KEY"])
	wallet := strings.TrimSpace(current["WALLET_ADDRESS"])
	match := ""
	if key != "" && wallet != "" {
		if derived, err := keys.AddressFromKeyHex(key); err == nil {
			if keys.SameAddress(derived, wallet) {
				match = "true"
			} else {
				match = "false"
			}
		}
	}
	checks := settings.LiveChecklist(settings.LiveInput{Current: current, KeyStatus: s.keyStatus, KeyMatchesWallet: match})
	if !settings.LiveReady(checks) {
		reasons := settings.Reasons(checks)
		s.setMsg("KHÔNG bật LIVE được — còn thiếu: "+strings.Join(reasons, " | "), true)
		s.app.messageBox("Chưa bật LIVE được", "Checklist chưa xanh:\n\n• "+strings.Join(reasons, "\n• "), winapi.MB_OK|winapi.MB_ICONWARNING)
		return
	}
	if !s.app.confirm("Bật MODE=LIVE?",
		"Checklist đã xanh. Ghi MODE=LIVE vào argx/.env?\n\nLIVE là TIỀN THẬT: mọi lệnh vượt trần an toàn vẫn bị cổng của bot chặn, nhưng bạn tự chịu rủi ro.\nPhải KHỞI ĐỘNG LẠI bot sau khi ghi.") {
		return
	}
	f, _ := s.readEnv()
	if f == nil {
		return
	}
	if err := f.Set("MODE", "LIVE"); err != nil {
		s.setMsg("Lỗi: "+err.Error(), true)
		return
	}
	backup, err := f.Save(envfile.SaveOptions{Backup: true, Now: time.Now})
	if err != nil {
		s.setMsg("Lỗi khi ghi .env: "+err.Error(), true)
		return
	}
	s.app.restartNeeded.Store(true)
	s.app.storeEnv(f)
	s.setMsg("Đã bật MODE=LIVE. Sao lưu: "+filepath.Base(backup)+" · CẦN KHỞI ĐỘNG LẠI bot.", false)
	s.app.Logf("[vỏ] đã ghi MODE=LIVE vào argx/.env (sao lưu %s)", filepath.Base(backup))
	s.reloadFrom(envMapOf(f))
	s.refreshChecklist(true)
	s.app.requestRefresh(false)
}

// onTightenAcl siết quyền file .env cho user hiện tại (không đọc khoá).
// PUMP chỉ: xác nhận ở goroutine → disable nút + chạy icacls ở goroutine nền.
// Kết quả về pump qua wake → applyPending (goroutine không đụng control).
func (s *settingsWindow) onTightenAcl() {
	user := os.Getenv("USERNAME")
	if user == "" {
		user = os.Getenv("USER")
	}
	if user == "" {
		s.setMsg("Không xác định được tên user hiện tại (USERNAME trống).", true)
		return
	}
	s.pendingAclUser = user
	s.setMsg("Xác nhận siết quyền .env…", false)
	s.app.enable(s.btnAcl, false)
	go s.confirmAndPostAcl(user)
}

// confirmAndPostAcl chạy ở goroutine nền: hộp thoại xác nhận icacls → nếu OK PostMessage wmAppAclConfirm.
func (s *settingsWindow) confirmAndPostAcl(user string) {
	confirmed := s.app.confirm("Siết quyền file .env",
		"Chạy icacls để BỎ kế thừa quyền và CHỈ cho user \""+user+"\" toàn quyền trên:\n"+s.app.Root.EnvPath+"\n\nTiếp tục?")
	if confirmed && s.hwnd != 0 && !s.skipWin32 {
		winapi.PostMessageW.Call(s.hwnd, wmAppAclConfirm, 0, 0)
	} else {
		s.pendingAclUser = ""
		s.app.wake() // pump sẽ enable nút lại qua drawButtons
	}
}

// finishAcl ghi kết quả icacls vào trạng thái chờ pump vẽ (goroutine nền gọi; test gọi trực tiếp).
func (s *settingsWindow) finishAcl(text string, err error, user string) {
	msg := ""
	if err != nil {
		msg = "icacls lỗi: " + err.Error() + " — " + text
	} else {
		msg = "Đã siết quyền .env cho user " + user + " (icacls)."
	}
	s.mu.Lock()
	s.aclMsg, s.aclDone = msg, true
	s.mu.Unlock()
	// Log SAU khi thoát lock — logToFile là đĩa I/O, không bao giờ đứng giữa mutex và pump/guard.
	if err != nil {
		s.app.Logf("[vỏ] icacls lỗi: %v (%s)", err, text)
	} else {
		s.app.Logf("[vỏ] icacls: %s", text)
	}
}

// onCommand là phần thân WM_COMMAND của màn cài đặt (wndProc gọi trong guardRun; test gọi trực tiếp).
func (s *settingsWindow) onCommand(id int) {
	if id >= idShowBase && id < idShowBase+len(s.fields) {
		if f := s.fields[id-idShowBase]; f.Kind == settings.KindSecret && !f.PermanentMask {
			s.onToggleShow(f.Key)
		}
		return
	}
	if id >= idGenBase && id < idGenBase+len(s.fields) {
		if f := s.fields[id-idGenBase]; f.HasGenerator {
			s.onGenerateToken(f.Key)
		}
		return
	}
	switch id {
	case idBtnSave:
		s.onSave()
	case idBtnDerive:
		s.onDerive()
	case idBtnDeleteKey:
		s.onDeleteKey()
	case idBtnCheck:
		s.onCheckWallet()
	case idBtnLive:
		s.onEnableLive()
	case idBtnAcl:
		s.onTightenAcl()
	case idBtnDiag:
		s.onDiag()
	case idBtnClose:
		s.close()
	}
}

// onGenerateToken sinh token ngẫu nhiên bảo mật 16 bytes = 32 ký tự hex (crypto/rand)
// và điền trực tiếp vào ô, bật cờ dirty để người dùng lưu lại.
func (s *settingsWindow) onGenerateToken(key string) {
	ed := s.edits[key]
	if ed == 0 {
		return
	}
	b := make([]byte, 16)
	if _, err := rand.Read(b); err != nil {
		s.setMsg("Lỗi sinh token ngẫu nhiên: "+err.Error(), true)
		return
	}
	token := hex.EncodeToString(b)
	winapi.SetWindowTextW.Call(ed, winapi.Ptr(unsafe.Pointer(winapi.UTF16(token))))
	s.dirty.Store(true)
	s.setSecretStatus(key, "vừa tạo (chưa lưu)")
	s.setMsg("Đã tạo token Dashboard 32 hex mới — bấm 'Áp dụng' để lưu vào .env.", false)
}

// onDiag (nút "Chẩn đoán") — CHỈ pump, KHÔNG hộp thoại (không lồng modal): ghi goroutine stacks +
// top-100 message chậm nhất ra `logs/goroutines.txt` rồi báo đường dẫn ở dòng trạng thái + log.
//
// Vì sao ở ĐÂY (brief mục 6): lần trước cửa sổ "Not Responding" mà log im lặng; với nút này user bắt được
// thủ phạm NGAY TẠI CHỖ (stacks + tên message/handler + số ms) thay vì phải dựng lại kịch bản test.
func (s *settingsWindow) onDiag() {
	started := time.Now()
	path, err := s.app.dumpDiag("nút Chẩn đoán trong Cài đặt")
	d := time.Since(started)
	if err != nil {
		s.setMsg("Không ghi được file chẩn đoán: "+err.Error(), true)
		s.app.Logf("[vỏ] LỖI ghi chẩn đoán: %v", err)
		return
	}
	slows := s.app.slowMsgsSnapshot()
	top := "chưa có message nào vượt 1 s"
	if len(slows) > 0 {
		top = fmt.Sprintf("chậm nhất: cửa sổ %s %s %d ms", slows[0].win, msgLabel(msgInfo{msg: slows[0].msg, name: slows[0].name, extra: slows[0].extra}), slows[0].dur.Milliseconds())
	}
	s.setMsg(fmt.Sprintf("Đã ghi chẩn đoán ra %s (%d ms; %d message > 1 s — %s). Khi báo lỗi, gửi kèm file này.", path, d.Milliseconds(), len(slows), top), false)
	s.app.Logf("[vỏ] chẩn đoán: đã ghi %s (%d ms; %d message > 1 s)", path, d.Milliseconds(), len(slows))
}

// onToggleShow bật/tắt hiện giá trị thật của một ô bí mật — CHỈ pump (nhanh <1ms).
//   - Ô đang là MASK ⇒ "Hiện": pump lưu key vào pendingShowKey, disable nút, spawn goroutine confirm.
//   - Ô đang chứa giá trị thật (đã Hiện) hoặc giá trị MỚI người dùng gõ mà chưa lưu ⇒ "Ẩn":
//     pump lưu key vào pendingHideKey, disable nút, spawn goroutine confirm.
//
// Goroutine hiển thị hộp thoại xác nhận, nếu OK → PostMessage wmAppShowSecret/wmAppHideSecret → pump áp UI.
func (s *settingsWindow) onToggleShow(key string) {
	if f, ok := settings.FieldByKey(key); ok && f.PermanentMask {
		return // Khoá riêng ẩn vĩnh viễn: không bao giờ mở
	}
	ed := s.edits[key]
	if ed == 0 {
		return
	}
	cur := s.app.getText(ed)
	btn := s.showBtns[key]

	if cur == secretMask {
		// Hiện giá trị thật: cần xác nhận
		env := s.app.envSnapshotMap()
		val := strings.TrimSpace(env[key])
		if val == "" {
			s.setSecretShown(key, "", false)
			s.setMsg(key+" đang TRỐNG trong .env — không có gì để hiện.", false)
			return
		}
		s.pendingShowKey = key
		if btn != 0 {
			s.app.enable(btn, false)
		}
		s.setMsg("Xác nhận hiện "+key+"…", false)
		go s.confirmAndPostShow(key)
		return
	}

	if strings.TrimSpace(cur) == "" {
		// Ô trống — đưa về trạng thái chuẩn theo .env (không cần xác nhận).
		env := s.app.envSnapshotMap()
		s.setSecretShown(key, env[key], false)
		return
	}

	// Ô đang chứa chữ thật: phân biệt "giá trị hiện có trong .env" với "giá trị MỚI chưa lưu".
	env := s.app.envSnapshotMap()
	envVal := strings.TrimSpace(env[key])
	if cur != envVal {
		// Giá trị chưa lưu: xác nhận trước khi che (che = bỏ giá trị vừa gõ).
		s.pendingHideKey = key
		if btn != 0 {
			s.app.enable(btn, false)
		}
		s.setMsg("Xác nhận che lại "+key+"…", false)
		go s.confirmAndPostHide(key, cur, envVal)
		return
	}

	// Giá trị trùng .env: che luôn không cần xác nhận.
	s.setSecretShown(key, envVal, false)
}

// confirmAndPostShow chạy ở goroutine nền: hộp thoại xác nhận "Hiện" → nếu OK PostMessage wmAppShowSecret.
func (s *settingsWindow) confirmAndPostShow(key string) {
	confirmed := s.confirmShowSecret("Hiện "+key+"?",
		"Giá trị sẽ hiện TOÀN BỘ trên màn hình — đừng chụp màn hình hay để ai nhìn qua vai.\nBấm \"Ẩn\" để che lại khi xem xong.\n\nHiện "+key+"?")
	if confirmed && s.hwnd != 0 && !s.skipWin32 {
		winapi.PostMessageW.Call(s.hwnd, wmAppShowSecret, 0, 0)
	} else {
		// User hủy hoặc lỗi: pump cần enable nút lại — dùng wake để pump tự enable qua drawButtons/checklist.
		s.pendingShowKey = ""
		if btn := s.showBtns[key]; btn != 0 {
			// Gọi enable trên pump: post một message để pump tự enable
			s.app.wake()
		}
	}
}

// confirmAndPostHide chạy ở goroutine nền: hộp thoại xác nhận "Ẩn" → nếu OK PostMessage wmAppHideSecret.
func (s *settingsWindow) confirmAndPostHide(key, cur, envVal string) {
	confirmed := true
	if cur != envVal {
		confirmed = s.confirmShowSecret("Che lại "+key+"?",
			"Ô đang chứa giá trị CHƯA LƯU (bạn vừa gõ/dán).\nChe lại = BỎ giá trị vừa gõ — khi Lưu sẽ GIỮ NGUYÊN giá trị cũ trong .env.\n\nVẫn che lại?")
	}
	if confirmed && s.hwnd != 0 && !s.skipWin32 {
		winapi.PostMessageW.Call(s.hwnd, wmAppHideSecret, 0, 0)
	} else {
		s.pendingHideKey = ""
		if btn := s.showBtns[key]; btn != 0 {
			s.app.wake()
		}
	}
}

// wndProc là thủ tục cửa sổ cài đặt — sống trên CÙNG luồng pump với cửa sổ chính.
//
// P9-shell4: mọi message đi qua đây đều được ghi tên (`currentMsg`) và ĐO thời lượng (diag.go) — kẹt khi
// click vào KHOẢNG TRỐNG, khi đổi focus, khi xoá nền hay trong DefWindowProc đều để lại dấu vết.
// lparam là unsafe.Pointer như cửa sổ chính (xem chú thích ở ui.go wndProc) — cùng một callback ABI.
func (s *settingsWindow) wndProc(hwnd uintptr, msg uint32, wparam uintptr, lparam unsafe.Pointer) (ret uintptr) {
	info := s.app.setCurrentMsg("cài đặt", msg)
	started := time.Now()
	defer func() {
		if r := recover(); r != nil {
			s.app.logToFile(fmt.Sprintf("%s PANIC trong settings wndProc msg=%#x: %v", time.Now().Format("2006-01-02 15:04:05.000"), msg, r))
			ret = 0
		}
		s.app.msgDone(info, time.Since(started))
	}()
	switch msg {
	// ---- (P9-shell7 · VIỆC B) GIỐNG CỬA SỔ CHÍNH ----
	// Bằng chứng 23:25:13 cho thấy CẢ HAI cửa sổ dính cùng một lượt kéo modal: "3. cài đặt msg=0x00A1
	// 2839 ms · 4. cài đặt msg=0x0112 2837 ms" ⇒ màn cài đặt cũng phải tự kéo, không để DefWindowProc.
	case winapi.WM_NCLBUTTONDOWN:
		// (P9-shell8b) Cùng ĐƯỜNG CHUẨN như cửa sổ chính (xem drag.go): bấm thanh tiêu đề ⇒ nhả capture +
		// nạp lại message để WINDOWS tự kéo. (shell7 tự kéo ở đây và kết quả là "dời 0 px".)
		if isCaptionHitTest(wparam, lparam) {
			if s.app.captionDragRePosted.Load() {
				return s.app.handCaptionDragToWindows(hwnd)
			}
			return s.app.startCaptionDrag(hwnd)
		}
		return s.app.defProc(hwnd, msg, wparam, uintptr(lparam))
	case winapi.WM_NCMOUSEMOVE, winapi.WM_NCLBUTTONUP, winapi.WM_NCLBUTTONDBLCLK, winapi.WM_NCRBUTTONUP:
		return s.app.defProc(hwnd, msg, wparam, uintptr(lparam))
	case winapi.WM_MOUSEMOVE, winapi.WM_LBUTTONDOWN, winapi.WM_LBUTTONUP,
		winapi.WM_RBUTTONDOWN, winapi.WM_RBUTTONUP:
		// FAST PATH (brief mục 4): click vào KHOẢNG TRỐNG / di chuột / click phải — không có việc gì để làm
		// (giá trị mặc định của DefWindowProc cho nhóm này cũng là "không làm gì") ⇒ trả 0 ngay.
		// (WM_MOUSEWHEEL đã RA KHỎI nhóm này: nó CUỘN form — xem case riêng bên dưới.)
		return 0
	case winapi.WM_CAPTURECHANGED, winapi.WM_CANCELMODE:
		s.app.cancelCaptionDrag()
		return 0
	case winapi.WM_SIZE:
		// (VIỆC L2/L3) Màn cài đặt cũng kéo dãn / thu nhỏ / phóng to được ⇒ sắp lại form theo kích thước mới
		// (form dài hơn màn hình nên ngoài việc sắp lại còn phải cập nhật DẢI CUỘN — xem layoutControls).
		s.app.guardRun("settings WM_SIZE/sắp lại + cuộn", func() { s.onSize(wparam, lparam) })
		return 0
	case winapi.WM_GETMINMAXINFO:
		// (VIỆC L1/L2) Sàn kích thước: bề rộng giữ đúng bố cục form, chiều cao đủ thấy vài dòng.
		s.onMinMaxInfo(lparam)
		return 0
	case winapi.WM_VSCROLL:
		// (VIỆC L4) Form dài hơn cửa sổ ⇒ cuộn: từng dòng / từng trang / kéo thanh trượt / đầu / cuối.
		s.app.guardRun("settings WM_VSCROLL/cuộn form", func() { s.onVScroll(wparam) })
		return 0
	case winapi.WM_MOUSEWHEEL:
		// Bánh chuột cuộn form (thay vì fast-path trả 0) — vẫn là đường RẺ: vài SetWindowPos, không I/O.
		s.app.guardRun("settings WM_MOUSEWHEEL/cuộn form", func() { s.onWheel(wparam) })
		return 0
	case winapi.WM_ENTERSIZEMOVE:
		// Windows ĐÃ vào vòng lặp dời cửa sổ (đường chuẩn) — đếm để có bằng chứng, không phải cảnh báo.
		s.app.enterSizeMoveSeen.Add(1)
		return s.app.defProc(hwnd, msg, wparam, uintptr(lparam))
	case winapi.WM_SYSCOMMAND:
		// KHÔNG từ chối SC_MOVE/SC_SIZE nữa (chính DefWindowProc gửi SC_MOVE trong lượt kéo — xem drag.go).
		return s.app.defProc(hwnd, msg, wparam, uintptr(lparam))
	case winapi.WM_SETCURSOR:
		if wparam == 0 && winapi.Int16Lo(uintptr(lparam)) == winapi.HTCLIENT {
			s.app.setCursorArrow()
			s.app.setCursorHandled.Add(1)
			return 1
		}
		return s.app.defProc(hwnd, msg, wparam, uintptr(lparam))
	case winapi.WM_ERASEBKGND:
		// FAST PATH: tự xoá nền bằng ĐÚNG token nền (colBg) rồi trả 1 = "đã xoá".
		// (P9-shell11 · V1 (b)) Cùng lý do như cửa sổ chính: trả 1 ⇒ Windows không xoá thêm bằng cọ lớp
		// (lớp để NULL — xem settings.create). Màn Cài đặt kéo thanh tiêu đề bằng CÙNG đường kéo (drag.go)
		// nên nó cũng dính đúng hiện tượng "mất nội dung khi kéo" nếu thiếu cặp ERASE/PRINTCLIENT này.
		s.app.eraseSeen.Add(1)
		winapi.FillClientRect(wparam, hwnd, s.app.brush(colBg))
		return 1
	case winapi.WM_PRINTCLIENT:
		// (P9-shell11 · V1 (a)) Windows hỏi "vẽ nội dung vào HDC này" (wparam = HDC). Phần vỏ tự vẽ của
		// màn Cài đặt là NỀN (control con tự vẽ chính nó — caller lấy thêm bằng PRF_CHILDREN, xem
		// paint.printClientBackground). Không trả lời ⇒ khung hình do Windows dựng (lúc kéo/ảnh thu nhỏ)
		// lấy nền từ cọ lớp NULL ⇒ nền rác.
		s.app.printSeen.Add(1)
		s.app.guardRun("settings WM_PRINTCLIENT/tô nền vào HDC của Windows", func() {
			s.app.printClientBackground(wparam, hwnd)
		})
		return 0
	case wmAppFill:
		// GIÁ TRỊ .env do goroutine nền đọc xong (requestFill) ⇒ pump áp vào form + tính lại checklist.
		// Brief mục 3: cửa sổ HIỆN TRƯỚC, điền field SAU — nên đường mở màn không có I/O đĩa nào.
		s.app.guardRun("settings applyFill(điền field từ ảnh .env)", s.applyFill)
		return 0
	case wmAppShowSecret:
		// Goroutine xác nhận "Hiện" xong → pump chỉ việc bật password char = 0 + set text (rẻ, <1ms).
		s.app.guardRun("settings showSecret(áp giá trị thật)", func() {
			key := s.pendingShowKey
			if key != "" {
				env := s.app.envSnapshotMap()
				val := strings.TrimSpace(env[key])
				s.setSecretShown(key, val, true)
				s.pendingShowKey = ""
			}
		})
		return 0
	case wmAppHideSecret:
		// Goroutine xác nhận "Ẩn" xong → pump chỉ việc bật password char + set mask (rẻ, <1ms).
		s.app.guardRun("settings hideSecret(che lại)", func() {
			key := s.pendingHideKey
			if key != "" {
				env := s.app.envSnapshotMap()
				envVal := strings.TrimSpace(env[key])
				s.setSecretShown(key, envVal, false)
				s.pendingHideKey = ""
			}
		})
		return 0
	case wmAppAclConfirm:
		// Goroutine xác nhận icacls xong → pump disable nút + chạy icacls ở goroutine nền.
		s.app.guardRun("settings aclConfirm(chạy icacls)", func() {
			if s.pendingAclUser != "" {
				s.setMsg("Đang chạy icacls để siết quyền .env…", false)
				s.app.enable(s.btnAcl, false)
				go func(user string) {
					cmdBits := []string{s.app.Root.EnvPath, "/inheritance:r", "/grant:r", user + ":F"}
					out, err := exec.Command("icacls", cmdBits...).CombinedOutput()
					text := strings.TrimSpace(string(out))
					s.finishAcl(text, err, user)
					s.app.wake()
				}(s.pendingAclUser)
				s.pendingAclUser = ""
			}
		})
		return 0
	case winapi.WM_COMMAND:
		noty := int(wparam >> 16) // notification code (HIWORD)
		id := int(wparam & 0xFFFF)
		// P9-shell3 chống "Not Responding khi gõ phím": EN_CHANGE bắn ra CHO TỪNG PHÍM — phải BỎ
		// QUA ngay tại đây (không guardRun, không checklist, không đĩa). Checklist "Bật LIVE" đọc
		// .env ĐÃ LƯU nên gõ phím không làm nó đổi; nó tự refresh theo wake/lưu/mở màn.
		// P9-shell4: chỉ thêm MỘT phép atomic — ghi nhớ "người dùng đã gõ" để lượt điền form đến muộn
		// (wmAppFill) không ghi đè chữ họ vừa nhập.
		if noty == winapi.EN_CHANGE || noty == winapi.EN_UPDATE {
			s.dirty.Store(true)
			return 0
		}
		// (D) pumpGuard: handler của cửa sổ cài đặt chạy trên CÙNG luồng pump ⇒ cũng được theo dõi
		// (đặt tên lúc vào/xoá lúc ra — pumpGuard đọc khi báo "PUMP BLOCKED").
		s.app.guardRun("settings "+settingsCommandName(id), func() {
			s.onCommand(id)
		})
		return 0
	case wmAppDrain, wmAppRefresh:
		// Kết quả kiểm ví / icacls về từ goroutine nền: hiện thông báo chờ xử lý + cập nhật checklist
		// (gate 1s — không đọc .env theo từng wake nữa; (C): checklist đọc envSnapshot, không đĩa).
		s.app.guardRun("settings drain/applyPending+checklist", func() {
			s.applyPending()
			s.refreshChecklist(false)
		})
		return 0
	case winapi.WM_CTLCOLORSTATIC, winapi.WM_CTLCOLOREDIT, winapi.WM_CTLCOLORBTN, winapi.WM_CTLCOLORLISTBOX:
		// (VIỆC L4) CÙNG MỘT ĐƯỜNG MÀU với cửa sổ chính: `a.ctlColor` tra VAI TRÒ đã gán cho từng control
		// (`a.role(...)`) rồi trả cặp token + cọ nền tương ứng (paint.go).
		//
		// VÌ SAO PHẢI ĐỔI: bản trước tự đặt "mọi control = colText trên colCard" ⇒ nhãn/nhóm (roleMutedCtl/
		// roleTitle) hiện thành Ô TRẮNG trên nền kem cửa sổ (lệch tông đúng như phản hồi "Cài đặt chưa đồng
		// bộ"), còn bảng màu thì tồn tại HAI bản (một ở đây, một ở paint.go) ⇒ chỉnh theme là lệch nhau.
		// Nay: một nguồn duy nhất (ctlColor) — nhãn lấy nền cửa sổ, ô nhập lấy colCard, checklist lấy
		// colLogBg (vai trò roleLog), tiêu đề nhóm lấy colTerracotta.
		//
		// CHI PHÍ: chỉ tra bản đồ + lấy cọ TỪ CACHE ⇒ không tạo GDI object, <1 ms (test soak4 canh).
		return s.app.ctlColor(wparam, uintptr(lparam))
	case winapi.WM_DRAWITEM:
		// Nút BS_OWNERDRAW của màn cài đặt: cha vẽ bằng token (nút "Lưu" = nút chính màu accent).
		s.app.guardRun("settings WM_DRAWITEM/vẽ nút", func() { s.app.drawItem(lparam) })
		return 1
	case winapi.WM_CLOSE:
		s.close()
		return 0
	}
	// Mọi đường rơi xuống DefWindowProc của màn cài đặt cũng đi qua `a.defProc` (ĐO + ĐẾM + GHI TÊN).
	return s.app.defProc(hwnd, msg, wparam, uintptr(lparam))
}
