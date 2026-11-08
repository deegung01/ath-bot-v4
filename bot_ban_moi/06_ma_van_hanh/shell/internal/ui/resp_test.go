package ui

// resp_test.go — kiểm chứng các luật chống "Not Responding" (P9 shell-responsive):
//  1. httpProbe CÓ TIMEOUT và KHÔNG block caller quá timeout (server trả chậm hơn timeout vẫn nhả);
//  2. httpProbe HUỶ ĐƯỢC qua context (server treo vĩnh viễn + ctx huỷ ⇒ trả sớm, không chờ timeout);
//  3. refreshGate DEBOUNCE: non-full trong 2s bị bỏ, full luôn được thông qua;
//  4. refreshGate IN-FLIGHT chống chồng: đang loading thì không nổ loader thứ hai; yêu cầu (kể cả full)
//     giữa chừng được ghi nhận pending và loader xong tự chạy nốt ĐÚNG MỘT lượt;
//  5. dashboardWatcher THOÁT khi ctx huỷ (bản cũ loop vô hạn — sleep 3s không cắt được).

import (
	"context"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"testing"
	"time"

	"athshell/internal/envfile"
	"athshell/internal/paths"
)

func testRoot() paths.Root {
	dir := filepath.Join(os.TempDir(), "argx-ui-test")
	return paths.Root{Dir: dir, ArgxDir: dir, EnvPath: filepath.Join(dir, ".env")}
}

// 1+2. probe bất đồng bộ/timeout/huỷ.

func TestHTTPProbeTimeoutDoesNotBlockCaller(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		time.Sleep(2 * time.Second) // server trả CHẬM HƠN timeout của caller
		w.WriteHeader(http.StatusOK)
	}))
	defer srv.Close()

	start := time.Now()
	up := httpProbe(context.Background(), srv.URL, 150*time.Millisecond)
	elapsed := time.Since(start)

	if up {
		t.Fatalf("probe phải FALSE khi server chậm hơn timeout")
	}
	if elapsed > time.Second {
		t.Fatalf("caller bị block %v — probe phải trả NGAY sau ~timeout (150ms), không chờ handler (2s)", elapsed)
	}
}

func TestHTTPProbeCancelCutsHangingRequest(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		<-r.Context().Done() // treo vĩnh viễn tới khi client ngắt kết nối
	}))
	defer srv.Close()

	ctx, cancel := context.WithCancel(context.Background())
	go func() {
		time.Sleep(100 * time.Millisecond)
		cancel()
	}()

	start := time.Now()
	up := httpProbe(ctx, srv.URL, 5*time.Second) // timeout 5s — ctx phải cắt TRƯỚC timeout
	elapsed := time.Since(start)

	if up {
		t.Fatalf("probe huỷ phải trả FALSE")
	}
	if elapsed >= 4*time.Second {
		t.Fatalf("ctx huỷ không cắt được request (chạy %v — phải nhả ~100ms thay vì chờ timeout 5s)", elapsed)
	}
}

// 3+4. debounce + chống chồng của gate refresh.

func TestRefreshGateDebounce(t *testing.T) {
	var g refreshGate
	g.min = 2 * time.Second
	t0 := time.Now()

	if launch, full := g.request(false, t0); !launch || full {
		t.Fatalf("lượt đầu non-full phải được chạy (launch=true, full=false); got %v/%v", launch, full)
	}
	g.done(t0) // loader xong ngay — các lượt sau chấm mốc debounce từ lúc nộp/xong
	if launch, _ := g.request(false, t0.Add(1*time.Second)); launch {
		t.Fatalf("lượt non-full sau 1s (<2s) phải bị BỎ (debounce)")
	}
	if launch, _ := g.request(false, t0.Add(2*time.Second-time.Millisecond)); launch {
		t.Fatalf("lượt non-full ngay trước mốc 2s vẫn phải bị BỎ")
	}
	if launch, _ := g.request(false, t0.Add(2*time.Second+time.Millisecond)); !launch {
		t.Fatalf("lượt non-full sau quá 2s phải được chạy")
	}
	g.done(t0.Add(2 * time.Second + time.Millisecond))
	if launch, full := g.request(true, t0.Add(2*time.Second+2*time.Millisecond)); !launch || !full {
		t.Fatalf("yêu cầu FULL phải LUÔN được thông qua (không bị debounce nuốt); got %v/%v", launch, full)
	}
}

func TestRefreshGateInFlightNoStacking(t *testing.T) {
	var g refreshGate
	g.min = 2 * time.Second
	t0 := time.Now()

	if launch, _ := g.request(false, t0); !launch {
		t.Fatalf("lượt đầu phải được chạy")
	}
	// Đang loading (giữa t0 và done): mọi yêu cầu KHÔNG được nổ loader thứ hai.
	if launch, _ := g.request(false, t0.Add(3*time.Second)); launch {
		t.Fatalf("đang loading ⇒ non-full KHÔNG được chồng")
	}
	if launch, _ := g.request(true, t0.Add(3*time.Second)); launch {
		t.Fatalf("đang loading ⇒ full cũng KHÔNG được chồng, chỉ pending")
	}
	// Loader xong: pending phải được phục vụ (relaunch) ĐÚNG MỘT lượt, và mang cờ FULL đã yêu cầu.
	relaunch, wantFull := g.done(t0.Add(3*time.Second))
	if !relaunch || !wantFull {
		t.Fatalf("loader xong phải chạy nốt pending (relaunch=true, wantFull=true); got %v/%v", relaunch, wantFull)
	}
	if relaunch, _ := g.done(t0.Add(4 * time.Second)); relaunch {
		t.Fatalf("không còn pending ⇒ loader phải dừng hẳn")
	}
}

// 5. watcher thoát khi huỷ.

func TestDashboardWatcherStopsOnCancel(t *testing.T) {
	a := NewApp(testRoot()) // không .env ⇒ watcher không probe mạng, chỉ vào vòng sleep 3s
	finished := make(chan struct{})
	go func() {
		a.dashboardWatcher()
		close(finished)
	}()

	time.Sleep(150 * time.Millisecond) // cho watcher vào select sleep 3 giây
	a.cancel()

	select {
	case <-finished:
		// OK — thoát TRƯỚC khi sleep 3s kịp hết ⇒ select trên ctx hoạt động.
	case <-time.After(2 * time.Second):
		t.Fatalf("dashboardWatcher không thoát sau khi huỷ (sleep 3s không bị cắt — vẫn là loop vô hạn kiểu bản cũ)")
	}
}

// 6. loadState (loader refresh) bất đồng bộ: requestRefresh KHÔNG đọc đĩa trên caller; snapshot cập
// nhật từ goroutine nền mà KHÔNG cần cửa sổ/pump; gate phải nhả và lượt kế tiếp vẫn chạy (không wedge).

func TestRefreshLoaderRunsInBackground(t *testing.T) {
	dir := filepath.Join(os.TempDir(), fmt.Sprintf("argx-ui-loader-%d", time.Now().UnixNano()))
	root := paths.Root{Dir: dir, ArgxDir: dir, EnvPath: filepath.Join(dir, ".env")}
	if err := os.MkdirAll(dir, 0o755); err != nil {
		t.Fatalf("tạo thư mục test: %v", err)
	}
	defer os.RemoveAll(dir)
	if err := os.WriteFile(root.EnvPath, []byte("MODE=PAPER\nDASHBOARD_PORT=8787\n"), 0o600); err != nil {
		t.Fatalf("ghi .env: %v", err)
	}
	a := NewApp(root)

	waitSnapMode := func(want string, label string) {
		t.Helper()
		deadline := time.Now().Add(3 * time.Second)
		for {
			a.snapMu.Lock()
			mode := a.snap.mode
			a.snapMu.Unlock()
			if mode == want {
				return
			}
			if time.Now().After(deadline) {
				t.Fatalf("%s: loader nền không cập nhật snapshot.mode=%q (mong %q) sau 3s", label, mode, want)
			}
			time.Sleep(10 * time.Millisecond)
		}
	}

	a.requestRefresh(true) // như WM_TIMER/wake: chỉ nổ goroutine — caller không đợi đĩa
	waitSnapMode("PAPER", "lượt đầu")

	// Gate phải nhả sau khi loader xong (kẹt loading = đèn ngưng cập nhật vĩnh viễn).
	a.gate.mu.Lock()
	loading := a.gate.loading
	a.gate.mu.Unlock()
	if loading {
		t.Fatalf("gate kẹt loading=true sau khi loader đã xong")
	}

	// Lượt kế tiếp vẫn chạy được: đổi MODE trên đĩa, yêu cầu FULL mới ⇒ snapshot cập nhật theo.
	if err := os.WriteFile(root.EnvPath, []byte("MODE=DRY_RUN\nDASHBOARD_PORT=8787\n"), 0o600); err != nil {
		t.Fatalf("ghi lại .env: %v", err)
	}
	a.requestRefresh(true)
	waitSnapMode("DRY_RUN", "lượt thứ hai")
}

// 7. (B) envSnapshot dùng chung: dashboardBase đọc từ ảnh của loader, KHÔNG đọc lại đĩa mỗi lần gọi
// (bản cũ: envfile.Load mỗi lần — watcher còn đọc lại mỗi 3s, computeSnap đọc 2 lần/lượt).

func TestEnvSnapshotSharedByLoader(t *testing.T) {
	dir := filepath.Join(os.TempDir(), fmt.Sprintf("argx-ui-envsnap-%d", time.Now().UnixNano()))
	root := paths.Root{Dir: dir, ArgxDir: dir, EnvPath: filepath.Join(dir, ".env")}
	if err := os.MkdirAll(dir, 0o755); err != nil {
		t.Fatalf("tạo thư mục test: %v", err)
	}
	defer os.RemoveAll(dir)
	if err := os.WriteFile(root.EnvPath, []byte("MODE=PAPER\nDASHBOARD_PORT=8787\n"), 0o600); err != nil {
		t.Fatalf("ghi .env: %v", err)
	}
	a := NewApp(root)

	// Trước lượt loader nào: cachedEnvOrLoad (cho goroutine nền) fallback đọc đĩa đúng một lần.
	base, _, err := a.dashboardBase()
	if err != nil || base != "http://127.0.0.1:8787" {
		t.Fatalf("dashboardBase fallback phải trả http://127.0.0.1:8787; got %q err=%v", base, err)
	}

	a.requestRefresh(true)
	deadline := time.Now().Add(3 * time.Second)
	for {
		a.snapMu.Lock()
		mode := a.snap.mode
		a.snapMu.Unlock()
		if mode == "PAPER" {
			break
		}
		if time.Now().After(deadline) {
			t.Fatalf("loader không cập nhật snapshot sau 3s")
		}
		time.Sleep(10 * time.Millisecond)
	}

	// Sửa .env TRÊN ĐĨA ⇒ dashboardBase vẫn trả ảnh CŨ (bằng chứng: không đọc lại đĩa mỗi lần).
	if err := os.WriteFile(root.EnvPath, []byte("MODE=PAPER\nDASHBOARD_PORT=9999\n"), 0o600); err != nil {
		t.Fatalf("ghi lại .env: %v", err)
	}
	base2, _, err := a.dashboardBase()
	if err != nil {
		t.Fatalf("dashboardBase sau khi có snapshot bị lỗi: %v", err)
	}
	if base2 != "http://127.0.0.1:8787" {
		t.Fatalf("dashboardBase phải đọc từ envSnapshot (8787), không phải đĩa (9999); got %q", base2)
	}
	// envSnapshotMap (đường cho pump — checklist) cũng từ bộ nhớ.
	if m := a.envSnapshotMap(); m["DASHBOARD_PORT"] != "8787" {
		t.Fatalf("envSnapshotMap phải lấy từ ảnh bộ nhớ (8787); got %q", m["DASHBOARD_PORT"])
	}
}

// 8. (C) checklist không đụng đĩa: envSnapshotMap trả map từ ảnh bộ nhớ; chưa có ảnh ⇒ map rỗng.

func TestEnvSnapshotMapFromMemoryOnly(t *testing.T) {
	dir := filepath.Join(os.TempDir(), fmt.Sprintf("argx-ui-map-%d", time.Now().UnixNano()))
	root := paths.Root{Dir: dir, ArgxDir: dir, EnvPath: filepath.Join(dir, ".env")}
	defer os.RemoveAll(dir)
	a := NewApp(root)

	if m := a.envSnapshotMap(); len(m) != 0 {
		t.Fatalf("chưa có lượt loader ⇒ map phải rỗng; got %v", m)
	}

	// Có .env trên đĩa nhưng CHƯA storeEnv ⇒ vẫn rỗng (không đọc đĩa ngầm).
	if err := os.MkdirAll(dir, 0o755); err == nil {
		_ = os.WriteFile(root.EnvPath, []byte("MODE=PAPER\n"), 0o600)
	}
	if m := a.envSnapshotMap(); len(m) != 0 {
		t.Fatalf("envSnapshotMap KHÔNG được đọc đĩa ngầm; got %v", m)
	}

	a.storeEnv(envfile.Parse(root.EnvPath, "MODE=PAPER\nDASHBOARD_PORT=8787\n"))
	m := a.envSnapshotMap()
	if m["MODE"] != "PAPER" || m["DASHBOARD_PORT"] != "8787" {
		t.Fatalf("envSnapshotMap phải trả đúng giá trị của ảnh đã lưu; got %v", m)
	}
}

// 9. (D) pumpGuard: quyết định báo kẹt (guardStep) + tên handler (guardRun) + vòng lặp thoát theo ctx.

func TestGuardStepReportsOncePerBlock(t *testing.T) {
	t0 := time.Now()
	max := guardMaxSilence
	resp := t0.UnixNano()

	// Pump vừa trả lời (resp MỚI khác prevResp) ⇒ không báo + reset (prevResp mới, xoá cờ báo).
	respFresh := t0.Add(100 * time.Millisecond).UnixNano()
	if say, prev, rep := guardStep(resp, true, respFresh, t0.Add(100*time.Millisecond), max); say || prev != respFresh || rep {
		t.Fatalf("pump vừa trả lời ⇒ không báo + reset; got %v/prev=%v/rep=%v", say, prev != respFresh, rep)
	}
	// Còn cùng lastResp + đã báo rồi (đợt kẹt cũ chưa hồi phục) ⇒ vẫn giữ reported=true, không báo lại.
	if say, _, rep := guardStep(resp, true, resp, t0.Add(100*time.Millisecond), max); say || !rep {
		t.Fatalf("cùng lastResp, đã báo ⇒ phải giữ reported=true (đợt kẹt chưa kết thúc); got %v/%v", say, rep)
	}
	// 1.4s im lặng — chưa tới ngưỡng 1.5s.
	if say, _, _ := guardStep(resp, false, resp, t0.Add(1400*time.Millisecond), max); say {
		t.Fatalf("1.4s (<1.5s) chưa được báo")
	}
	// 1.6s im lặng: báo ĐÚNG MỘT lần.
	say, prev, reported := guardStep(resp, false, resp, t0.Add(1600*time.Millisecond), max)
	if !say || prev != resp || !reported {
		t.Fatalf("1.6s không phản hồi phải báo; got %v/%v/%v", say, prev != resp, reported)
	}
	// Nhịp kế (vẫn kẹt): KHÔNG báo lại — không ngập log khi kẹt dài.
	if say2, _, rep2 := guardStep(prev, reported, resp, t0.Add(2100*time.Millisecond), max); say2 || !rep2 {
		t.Fatalf("đã báo rồi thì không báo lại; got %v/%v", say2, rep2)
	}
	// Pump hồi phục (resp mới) ⇒ reset; kẹt lần nữa ⇒ báo lại được.
	resp2 := t0.Add(3 * time.Second).UnixNano()
	say3, prev3, rep3 := guardStep(prev, reported, resp2, t0.Add(3100*time.Millisecond), max)
	if say3 || rep3 || prev3 != resp2 {
		t.Fatalf("pump vừa trả lời ⇒ reset; got %v/%v/%v", say3, rep3, prev3 != resp2)
	}
	if say4, _, _ := guardStep(prev3, rep3, resp2, t0.Add(5*time.Second), max); !say4 {
		t.Fatalf("kẹt lần hai (sau khi hồi phục) phải được báo lại")
	}
}

func TestGuardRunSetsAndClearsHandlerName(t *testing.T) {
	a := NewApp(testRoot())
	a.guardRun("WM_TIMER/pumpTick", func() {
		if name, _ := a.guardHandler.Load().(string); name != "WM_TIMER/pumpTick" {
			t.Fatalf("trong handler phải thấy đúng tên; got %q", name)
		}
	})
	if name, _ := a.guardHandler.Load().(string); name != "" {
		t.Fatalf("ra khỏi handler phải xoá tên; got %q", name)
	}
}

func TestPumpGuardLoopStopsOnCancel(t *testing.T) {
	a := NewApp(testRoot()) // hwnd==0 ⇒ vòng lặp chỉ select/skip, không đụng user32
	finished := make(chan struct{})
	go func() {
		a.pumpGuardLoop()
		close(finished)
	}()

	time.Sleep(150 * time.Millisecond)
	a.cancel()

	select {
	case <-finished:
		// OK — guard thoát theo ctx, không còn goroutine bơm message vào cửa sổ đã chết.
	case <-time.After(2 * time.Second):
		t.Fatalf("pumpGuardLoop không thoát sau khi huỷ ctx")
	}
}
