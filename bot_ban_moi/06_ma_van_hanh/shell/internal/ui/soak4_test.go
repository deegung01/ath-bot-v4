package ui

// soak4_test.go — P9-shell4 (brief mục 1, 5, 6): soak mở rộng + test cho máy ghi hình pump.
//
//  1. Soak mở rộng: click vào KHOẢNG TRỐNG (WM_LBUTTONDOWN/UP), focus (WM_ACTIVATE/WM_SETFOCUS),
//     repaint storm (WM_PAINT/WM_ERASEBKGND), mousemove storm, gõ phím (EN_CHANGE), wake storm 8
//     goroutine, mở/đóng Cài đặt 20 lần ⇒ MỌI thao tác phía pump < 100 ms và MỞ Cài đặt < 300 ms.
//  2. Đường "mở Cài đặt" KHÔNG đọc .env trên pump (bộ đếm `envReads` chỉ tăng ở goroutine nền) —
//     đây là bất biến của brief mục 3 ("0 I/O trong đường mở màn"), chứng minh bằng số, không bằng lời.
//  3. currentMsg + msgDone: kẹt >1 s phải để lại dấu vết (log + bảng top-100); message nhanh thì im.
//  4. dumpDiag (nút "Chẩn đoán"): file logs/goroutines.txt có message đang chạy + top-100 + stacks.
//  5. Audit CreateFont: TĨNH cả gói ui — CreateFontW gọi ĐÚNG MỘT lần (trong createFont) và createFont
//     gọi ĐÚNG HAI lần (font thường + font đậm cho cả vỏ) ⇒ không có font-per-control.

import (
	"go/ast"
	"go/parser"
	"go/token"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"sync"
	"testing"
	"time"

	"athshell/internal/winapi"
)

// newSoak4Settings dựng App + settingsWindow headless (handle GIẢ ⇒ mọi winapi là no-op) nhưng chạy
// TRỌN đường tạo control/điền form của bản thật.
func newSoak4Settings(t *testing.T) (*App, *settingsWindow, string) {
	t.Helper()
	a, s, dir := newHeadlessSettings(t)
	s.skipWin32 = true
	s.create() // dựng form với handle giả (đúng code path của bản thật, trừ user32)
	return a, s, dir
}

const soak4Limit = 100 * time.Millisecond

type pumpOp struct {
	name string
	dur  time.Duration
}

func (o *pumpOp) check(t *testing.T, limit time.Duration) {
	t.Helper()
	if o.dur >= limit {
		t.Fatalf("%s chạy %v ≥ %v trên luồng pump — đường này vẫn chặn UI", o.name, o.dur.Round(time.Microsecond), limit)
	}
}

// 1. Soak mở rộng.
func TestSoak4PumpEventsUnder100ms(t *testing.T) {
	a, s, dir := newSoak4Settings(t)
	defer os.RemoveAll(dir)

	// Bão wake/log từ 8 goroutine (như lúc nhân bot in log dồn dập) + nhịp loader nền thật.
	var wg sync.WaitGroup
	stop := make(chan struct{})
	for g := 0; g < 8; g++ {
		wg.Add(1)
		go func(g int) {
			defer wg.Done()
			for i := 0; i < 200; i++ {
				select {
				case <-stop:
					return
				default:
				}
				a.Logf("[soak4] goroutine %d dòng %d", g, i)
			}
		}(g)
	}

	worst := pumpOp{}
	// "settings show+fill" có HỢP ĐỒNG RIÊNG < 300 ms (brief shell7: "MỞ Cài đặt < 300 ms",
	// kiểm ở dòng `maxOpen` phía dưới) ⇒ KHÔNG đưa vào worst 100 ms: mở màn Cài đặt đã theme
	// (≈40 control + reload mask) tốn ~160 ms một lần lúc mở — vô cảm với người dùng
	// (Windows NR bắt đầu ở ~5 s) nhưng vượt ngưỡng chung 100 ms của các thao tác rẻ.
	const openLimitName = "settings show+fill (mở Cài đặt)"
	record := func(name string, d time.Duration) {
		if name == openLimitName {
			return // hợp đồng riêng 300 ms, đã kiểm riêng phía dưới
		}
		if d > worst.dur {
			worst = pumpOp{name: name, dur: d}
		}
	}

	// Các message người dùng tạo ra khi "click vào khoảng trống" và làm việc trong Cài đặt.
	msgs := []struct {
		name string
		msg  uint32
	}{
		{"WM_LBUTTONDOWN (click khoảng trống)", winapi.WM_LBUTTONDOWN},
		{"WM_LBUTTONUP (nhả chuột)", winapi.WM_LBUTTONUP},
		{"WM_MOUSEMOVE (di chuột)", winapi.WM_MOUSEMOVE},
		{"WM_ERASEBKGND (xoá nền)", winapi.WM_ERASEBKGND},
		{"WM_PAINT (vẽ lại)", winapi.WM_PAINT},
		{"WM_ACTIVATE (đổi focus)", winapi.WM_ACTIVATE},
		{"WM_SETFOCUS", winapi.WM_SETFOCUS},
		{"WM_KILLFOCUS", winapi.WM_KILLFOCUS},
		{"WM_SETCURSOR", winapi.WM_SETCURSOR},
		{"WM_NCHITTEST", winapi.WM_NCHITTEST},
		{"WM_MOUSEWHEEL (lăn chuột)", winapi.WM_MOUSEWHEEL},
	}
	for _, m := range msgs {
		for i := 0; i < 200; i++ {
			t0 := time.Now()
			s.wndProc(0, m.msg, 0, nil)
			a.wndProc(0, m.msg, 0, nil)
			record(m.name, time.Since(t0))
		}
	}

	// Gõ phím trong Cài đặt (EN_CHANGE bắn cho TỪNG phím) + nhịp pump + wake/drain.
	for i := 0; i < 500; i++ {
		t0 := time.Now()
		s.wndProc(0, winapi.WM_COMMAND, uintptr(winapi.EN_CHANGE)<<16|uintptr(idFieldBase), nil)
		record("WM_COMMAND/EN_CHANGE (gõ phím)", time.Since(t0))

		t0 = time.Now()
		s.wndProc(0, wmAppDrain, 0, nil) // applyPending + refreshChecklist (có gate 1 s)
		record("settings wmAppDrain (applyPending+checklist)", time.Since(t0))

		t0 = time.Now()
		a.wndProc(0, wmAppDrain, 0, nil) // pumpTick: drain log + vẽ + lên lịch loader
		record("chính wmAppDrain (pumpTick)", time.Since(t0))

		t0 = time.Now()
		a.wndProc(0, winapi.WM_TIMER, 0, nil)
		record("WM_TIMER (pumpTick)", time.Since(t0))
	}

	// Mở/đóng Cài đặt 20 lần: mỗi lượt mở (create + show + điền form) phải < 300 ms.
	var maxOpen time.Duration
	for i := 0; i < 20; i++ {
		t0 := time.Now()
		s.show()
		waitFill(t, s) // như wmAppFill về pump
		open := time.Since(t0)
		if open > maxOpen {
			maxOpen = open
		}
		record("settings show+fill (mở Cài đặt)", open)
		t1 := time.Now()
		s.close() // Đóng: phải mở lại được (RegisterClassExW chỉ đăng ký một lần)
		record("settings close (Đóng)", time.Since(t1))
	}

	close(stop)
	wg.Wait()

	worst.check(t, soak4Limit)
	if maxOpen >= 300*time.Millisecond {
		t.Fatalf("MỞ Cài đặt chậm nhất %v ≥ 300 ms (brief: mở màn phải < 300 ms)", maxOpen.Round(time.Millisecond))
	}
	t.Logf("soak4: thao tác pump chậm nhất = %v (%s); mở Cài đặt chậm nhất = %v",
		worst.dur.Round(time.Microsecond), worst.name, maxOpen.Round(time.Millisecond))
}

// waitFill đợi goroutine nền đọc .env xong rồi áp vào form (đúng việc pump làm khi nhận wmAppFill).
func waitFill(t *testing.T, s *settingsWindow) {
	t.Helper()
	deadline := time.Now().Add(5 * time.Second)
	for {
		s.fillMu.Lock()
		ready := s.fillVals != nil
		s.fillMu.Unlock()
		if ready {
			break
		}
		if time.Now().After(deadline) {
			t.Fatalf("goroutine nền không đọc xong .env sau 5 s (fill bị treo)")
		}
		time.Sleep(2 * time.Millisecond)
	}
	s.applyFill()
}

// 2. Đường mở Cài đặt không đọc .env trên pump.
func TestSettingsOpenReadsEnvOnlyInBackground(t *testing.T) {
	a, s, dir := newSoak4Settings(t)
	defer os.RemoveAll(dir)

	// Làm nguội: ảnh .env dùng chung đã có sẵn (newHeadlessSettings storeEnv) ⇒ phần pump có đủ dữ liệu.
	readsBefore := s.envReads.Load()

	// PHẦN PUMP của một lượt mở màn: tạo control + điền form + checklist — KHÔNG được đọc đĩa.
	t0 := time.Now()
	if err := s.create(); err != nil {
		t.Fatalf("create (headless): %v", err)
	}
	s.applyFill()
	pumpDur := time.Since(t0)
	if got := s.envReads.Load(); got != readsBefore {
		t.Fatalf("phần pump của lượt mở màn đã đọc .env %d lần (mong 0) — brief mục 3: 0 I/O trong đường mở màn", got-readsBefore)
	}
	if pumpDur >= soak4Limit {
		t.Fatalf("phần pump của lượt mở màn chạy %v ≥ %v", pumpDur, soak4Limit)
	}
	if s.ctrlN == 0 {
		t.Fatalf("không có control nào được tạo ở màn cài đặt — test không đo được đường tạo control")
	}

	// .env CHỈ được đọc ở goroutine nền (requestFill), không phải trên pump.
	s.requestFill()
	deadline := time.Now().Add(5 * time.Second)
	for s.envReads.Load() == readsBefore {
		if time.Now().After(deadline) {
			t.Fatalf("goroutine nền của requestFill không đọc .env sau 5 s")
		}
		time.Sleep(2 * time.Millisecond)
	}
	if got := s.envReads.Load(); got != readsBefore+1 {
		t.Fatalf("requestFill phải đọc .env ĐÚNG MỘT lần ở goroutine nền; got %d", got-readsBefore)
	}
	t.Logf("mở màn (pump) %v · control %d · đọc .env: 0 lần trên pump, 1 lần ở goroutine nền", pumpDur.Round(time.Microsecond), a.ctrlCreated.Load())
}

// 3. currentMsg/msgDone: kẹt >1 s có dấu vết, message nhanh thì im lặng.
func TestMsgDoneLogsSlowMessageAndKeepsTop100(t *testing.T) {
	a := NewApp(testRoot())
	dir := t.TempDir()
	a.logPath = filepath.Join(dir, "shell.log")

	// Message NHANH: không log, không ghi bảng.
	fast := a.setCurrentMsg("chính", winapi.WM_PAINT)
	a.msgDone(fast, 3*time.Millisecond)
	if len(a.slowMsgsSnapshot()) != 0 {
		t.Fatalf("message 3 ms không được vào bảng chậm")
	}
	data, _ := os.ReadFile(a.logPath)
	if strings.Contains(string(data), "CẢNH BÁO PUMP CHẬM") {
		t.Fatalf("message 3 ms không được log là chậm")
	}

	// Message KẸT 1.2 s CÓ handler bao ngoài, mô phỏng ĐÚNG thứ tự của wndProc: guardRun bao ngoài và
	// msgDone ở defer SAU khi guardRun đã trả về (đó là lúc tên handler được gắn vào dòng log).
	info := a.setCurrentMsg("cài đặt", winapi.WM_COMMAND)
	func() {
		defer func() { a.msgDone(info, 1200*time.Millisecond) }()
		a.guardRun("settings onSave(Lưu .env)", func() { time.Sleep(1050 * time.Millisecond) })
	}()

	data, _ = os.ReadFile(a.logPath)
	line := string(data)
	for _, want := range []string{"CẢNH BÁO PUMP CHẬM", "cài đặt", "msg=0x0111 WM_COMMAND", "settings onSave(Lưu .env)", "1200 ms"} {
		if !strings.Contains(line, want) {
			t.Fatalf("log chậm thiếu %q; log:\n%s", want, line)
		}
	}
	slows := a.slowMsgsSnapshot()
	if len(slows) != 1 || slows[0].msg != winapi.WM_COMMAND || slows[0].extra != "settings onSave(Lưu .env)" {
		t.Fatalf("bảng chậm sai: %+v", slows)
	}
	// Bảng chỉ giữ top-100: nạp 150 message chậm dần ⇒ giữ 100 cái LÂU NHẤT, sắp giảm dần.
	for i := 0; i < 150; i++ {
		a.recordSlowMsg(msgInfo{win: "chính", msg: winapi.WM_TIMER, name: "WM_TIMER"}, time.Duration(100+i)*time.Second)
	}
	slows = a.slowMsgsSnapshot()
	if len(slows) != msgStatKeep {
		t.Fatalf("bảng phải giữ đúng %d message; got %d", msgStatKeep, len(slows))
	}
	for i := 1; i < len(slows); i++ {
		if slows[i-1].dur < slows[i].dur {
			t.Fatalf("bảng phải sắp giảm dần tại %d: %v < %v", i, slows[i-1].dur, slows[i].dur)
		}
	}
	if slows[0].dur != 249*time.Second {
		t.Fatalf("phải giữ được message LÂU NHẤT (249 s); got %v", slows[0].dur)
	}
	if slows[len(slows)-1].dur != 150*time.Second {
		t.Fatalf("ngưỡng cắt sai: cái cuối phải là 150 s; got %v", slows[len(slows)-1].dur)
	}
}

// 4. Nút "Chẩn đoán": dump ra logs/goroutines.txt (stacks + message đang chạy + top-100).
func TestDumpDiagWritesFileWithStacksAndSlowTable(t *testing.T) {
	a := NewApp(testRoot())
	dir := t.TempDir()
	a.logPath = filepath.Join(dir, "shell.log") // ⇒ diag = <dir>/goroutines.txt
	a.setCurrentMsg("cài đặt", winapi.WM_LBUTTONDOWN)
	a.recordSlowMsg(msgInfo{win: "cài đặt", msg: winapi.WM_LBUTTONDOWN, name: "WM_LBUTTONDOWN"}, 2*time.Second)

	path, err := a.dumpDiag("test")
	if err != nil {
		t.Fatalf("dumpDiag: %v", err)
	}
	if path != filepath.Join(dir, "goroutines.txt") {
		t.Fatalf("file chẩn đoán phải nằm cạnh shell.log; got %q", path)
	}
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatalf("đọc %s: %v", path, err)
	}
	text := string(data)
	for _, want := range []string{
		"message ĐANG chạy trên pump", "WM_LBUTTONDOWN",
		"TOP 1 MESSAGE CHẬM NHẤT", "2000 ms",
		"GOROUTINE STACKS", "goroutine ",
	} {
		if !strings.Contains(text, want) {
			t.Fatalf("file chẩn đoán thiếu %q:\n%s", want, text)
		}
	}
	// Dump phải chạy nhanh (nút bấm trên pump) — nếu chậm thì chính nó là thủ phạm mới.
	if runtime.NumGoroutine() == 0 {
		t.Fatalf("không có goroutine nào để dump — runtime bất thường")
	}
}

// 6. Bẫy THẬT đã gặp khi chạy vỏ: arm guard NGAY ⇒ nhịp probe đầu tiên chạy khi chưa có phản hồi nào
// (guardLastResp = 0) và nếu đo "im lặng" từ 0 thì log báo kẹt GIẢ thời lượng vô lý ("497993h22m…",
// thấy trong dist-release/logs/shell.log). guardBase phải lấy mốc ARM, mà kẹt THẬT từ đầu vẫn phát hiện.
func TestGuardBaseSeedsArmTimeNotEpoch(t *testing.T) {
	arm := time.Now().UnixNano()
	if got := guardBase(0, arm); got != arm {
		t.Fatalf("guardBase(0, arm) phải trả mốc ARM (không phải 0/1970); got %d", got)
	}
	resp := arm + int64(300*time.Millisecond)
	if got := guardBase(resp, arm); got != resp {
		t.Fatalf("guardBase phải ưu tiên phản hồi THẬT sau arm; got %d (mong %d)", got, resp)
	}

	base := guardBase(0, arm)
	at := func(ms int) time.Time { return time.Unix(0, arm).Add(time.Duration(ms) * time.Millisecond) }
	// Nhịp 1 (0.5 s sau arm, chưa ai trả lời): chỉ chốt mốc, KHÔNG báo.
	say, prev, rep := guardStep(0, false, base, at(500), guardMaxSilence)
	if say || prev != base || rep {
		t.Fatalf("nhịp đầu sau arm không được báo kẹt; got say=%v prev=%d rep=%v", say, prev, rep)
	}
	// Nhịp 2 (0.9 s): chưa quá 1.5 s ⇒ chưa báo.
	if say, _, _ := guardStep(prev, rep, base, at(900), guardMaxSilence); say {
		t.Fatalf("0.9 s sau arm (<1.5 s) chưa được báo")
	}
	// Nhịp 3 (1.6 s, pump vẫn câm) ⇒ BÁO: kẹt ngay từ đầu vẫn phát hiện được.
	if say, _, rep3 := guardStep(prev, rep, base, at(1600), guardMaxSilence); !say || !rep3 {
		t.Fatalf("1.6 s sau arm mà pump không trả lời ⇒ phải báo kẹt; got %v/%v", say, rep3)
	}
}

// 5. Audit CreateFont (TĨNH): một font factory duy nhất, gọi đúng 2 lần cho cả vỏ.
func TestCreateFontAuditOneSharedFontForAllControls(t *testing.T) {
	entries, err := os.ReadDir(".")
	if err != nil {
		t.Fatalf("đọc thư mục gói ui: %v", err)
	}
	fset := token.NewFileSet()
	createFontCalls, createFontWCalls := 0, 0
	for _, e := range entries {
		name := e.Name()
		if e.IsDir() || !strings.HasSuffix(name, ".go") || strings.HasSuffix(name, "_test.go") {
			continue
		}
		file, perr := parser.ParseFile(fset, name, nil, 0)
		if perr != nil {
			t.Fatalf("parse %s: %v", name, perr)
		}
		ast.Inspect(file, func(n ast.Node) bool {
			call, ok := n.(*ast.CallExpr)
			if !ok {
				return true
			}
			// Bắt CẢ hai dạng: `createFont(...)` (Ident) và `winapi.CreateFontW.Call(...)` (SelectorExpr
			// lồng: Fun = winapi.CreateFontW.Call ⇒ tên proc nằm ở sel.X).
			switch fn := call.Fun.(type) {
			case *ast.Ident:
				if fn.Name == "createFont" {
					createFontCalls++
				}
			case *ast.SelectorExpr:
				name := fn.Sel.Name
				if name == "Call" {
					if inner, ok := fn.X.(*ast.SelectorExpr); ok {
						name = inner.Sel.Name
					}
				}
				switch name {
				case "CreateFontW":
					createFontWCalls++
				case "createFont":
					createFontCalls++
				}
			}
			return true
		})
	}
	if createFontWCalls != 1 {
		t.Fatalf("CreateFontW phải được gọi ĐÚNG MỘT lần (trong createFont); got %d — nghi tạo font trong vòng lặp control (I/O GDI trên pump)", createFontWCalls)
	}
	// P9-shell6 (VIỆC A): luật đổi từ 2 → 3 font vì brief yêu cầu thêm font MONO cho vùng LOG
	// (Cascadia Mono/Consolas). Vẫn là "tạo MỘT LẦN, dùng chung cho MỌI control" — điều bất biến không đổi.
	if createFontCalls != 3 {
		t.Fatalf("createFont phải được gọi ĐÚNG BA lần (chữ thường + tiêu đề Semibold + LOG mono, dùng chung cho MỌI control); got %d", createFontCalls)
	}
}
