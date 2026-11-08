package ui

// lock_test.go — P9-shell3: chứng minh không còn lock-order inversion / dead-lock pump↔guard và
// chặn tái phạm:
//  1. TĨNH: quét go/parser toàn bộ file không-test của shell — CẤM gọi wake/enqueue/Logf/logToFile/
//     trace* khi đang giữ bất kỳ mutex nào, và CẤM giữ 2 mutex chồng nhau (bất biến
//     "một-lúc-một-khoá" ⇒ bản đồ thứ tự khoá vô vòng — không còn cặp nghịch đảo khả dĩ).
//  2. ĐỘNG: mô phỏng đúng cặp từng gây đóng băng — pump chạy envMu/s.mu (envSnapshotMap +
//     applyPending + refreshChecklist) SONG SONG goroutine icacls (s.mu → unlock → Logf) và
//     goroutine guard (logMu) — tất cả phải hoàn tất trong deadline, không treo.
//  3. Soak 2000 sự kiện (wake storm + gõ phím + mở/đóng Cài đặt) — mỗi thao tác phía pump < 100ms.

import (
	"fmt"
	"go/ast"
	"go/parser"
	"go/token"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"athshell/internal/envfile"
	"athshell/internal/paths"
	"athshell/internal/winapi"
)

// bannedUnderLock: hàm bị cấm gọi KHI ĐANG GIỮ mutex (tự lấy logMu/queueMu, làm I/O đĩa, hoặc
// PostMessage wake — đứng giữa mutex và pump/guard là đường chết đã gặp thật ở goroutine icacls).
var bannedUnderLock = map[string]bool{
	"wake":      true,
	"enqueue":   true,
	"Logf":      true,
	"logToFile": true,
	"trace":     true,
	"tracef":    true,
}

func TestLockHygieneNoLogOrWakeUnderMutex(t *testing.T) {
	// Thư mục shell/ = internal/ui/../.. (file này nằm ở internal/ui).
	shellDir := ".." + string(filepath.Separator) + ".."
	violations := []string{}

	err := filepath.Walk(shellDir, func(path string, info os.FileInfo, err error) error {
		if err != nil {
			return nil
		}
		if info.IsDir() {
			if info.Name() == "testdata" || strings.HasPrefix(info.Name(), ".") {
				return filepath.SkipDir
			}
			return nil
		}
		if !strings.HasSuffix(path, ".go") || strings.HasSuffix(path, "_test.go") {
			return nil
		}
		fset := token.NewFileSet()
		file, perr := parser.ParseFile(fset, path, nil, 0)
		if perr != nil {
			return perr
		}
		for _, decl := range file.Decls {
			fd, ok := decl.(*ast.FuncDecl)
			if !ok || fd.Body == nil {
				continue
			}
			w := &lockWalker{fset: fset, file: filepath.Base(path), out: &violations}
			w.walkStmts(map[string]bool{}, fd.Body.List)
		}
		return nil
	})
	if err != nil {
		t.Fatalf("duyet source: %v", err)
	}
	if len(violations) > 0 {
		t.Fatalf("LUẬT SẠCH KHOÁ bị vi phạm (%d chỗ) — không log/wake khi giữ mutex, không giữ 2 khoá chồng nhau:\n%s",
			len(violations), strings.Join(violations, "\n"))
	}
}

// lockWalker đi các statement THEO THỨ TỰ, theo dõi khoá đang giữ: X.Lock() thêm X, X.Unlock() bỏ X,
// `defer X.Unlock()` = giữ X tới hết hàm. FuncLit (closure/goroutine/defer-func) KẾ THỪA tập khoá
// của bao ngoài (thiên về an toàn — guardRun/defer chạy đồng bộ trong cùng luồng).
type lockWalker struct {
	fset *token.FileSet
	file string
	out  *[]string
}

func (w *lockWalker) at(n ast.Node) string {
	return fmt.Sprintf("%s:%d", w.file, w.fset.Position(n.Pos()).Line)
}

func (w *lockWalker) recvOf(call *ast.CallExpr) string {
	sel, ok := call.Fun.(*ast.SelectorExpr)
	if !ok {
		return ""
	}
	switch x := sel.X.(type) {
	case *ast.Ident:
		return x.Name + "." + sel.Sel.Name
	case *ast.SelectorExpr:
		inner := &ast.CallExpr{Fun: x}
		return w.recvOf(inner) + "." + sel.Sel.Name
	}
	return ""
}

func (w *lockWalker) callName(call *ast.CallExpr) string {
	switch fn := call.Fun.(type) {
	case *ast.Ident:
		return fn.Name
	case *ast.SelectorExpr:
		return fn.Sel.Name
	}
	return ""
}

func (w *lockWalker) walkStmts(held map[string]bool, stmts []ast.Stmt) {
	for _, st := range stmts {
		w.walkStmt(held, st)
	}
}

func (w *lockWalker) walkStmt(held map[string]bool, st ast.Stmt) {
	switch v := st.(type) {
	case *ast.ExprStmt:
		w.walkCall(held, v.X)
	case *ast.AssignStmt:
		for _, r := range v.Rhs {
			w.walkCall(held, r)
		}
	case *ast.ReturnStmt:
		for _, r := range v.Results {
			w.walkCall(held, r)
		}
	case *ast.SendStmt:
		w.walkCall(held, v.Value)
	case *ast.GoStmt:
		w.walkCall(held, v.Call)
	case *ast.DeferStmt:
		call := v.Call // ast.DeferStmt.Call là *ast.CallExpr trong Go 1.22+
		// defer X.Unlock(): khoá còn giữ tới khi hàm trả về ⇒ coi như giữ trong toàn bộ scope.
		if w.callName(call) == "Unlock" {
			if recv := w.recvOf(call); recv != "" {
				held[recv] = true
			}
		} else {
			w.walkCall(held, call)
		}
	case *ast.IfStmt:
		if v.Init != nil {
			w.walkStmt(held, v.Init)
		}
		w.walkCall(held, v.Cond)
		w.walkStmts(held, v.Body.List)
		if v.Else != nil {
			w.walkStmt(held, v.Else)
		}
	case *ast.ForStmt:
		if v.Init != nil {
			w.walkStmt(held, v.Init)
		}
		w.walkCall(held, v.Cond)
		if v.Post != nil {
			w.walkStmt(held, v.Post)
		}
		w.walkStmts(held, v.Body.List)
	case *ast.RangeStmt:
		w.walkCall(held, v.X)
		w.walkStmts(held, v.Body.List)
	case *ast.BlockStmt:
		w.walkStmts(held, v.List)
	case *ast.SwitchStmt:
		if v.Init != nil {
			w.walkStmt(held, v.Init)
		}
		w.walkCall(held, v.Tag)
		for _, c := range v.Body.List {
			if cc, ok := c.(*ast.CaseClause); ok {
				for _, e := range cc.List {
					w.walkCall(held, e)
				}
				w.walkStmts(held, cc.Body)
			}
		}
	case *ast.TypeSwitchStmt:
		if v.Init != nil {
			w.walkStmt(held, v.Init)
		}
		w.walkStmt(held, v.Assign)
		for _, c := range v.Body.List {
			if cc, ok := c.(*ast.CaseClause); ok {
				w.walkStmts(held, cc.Body)
			}
		}
	case *ast.SelectStmt:
		for _, c := range v.Body.List {
			if cc, ok := c.(*ast.CommClause); ok {
				if cc.Comm != nil {
					w.walkStmt(held, cc.Comm)
				}
				w.walkStmts(held, cc.Body)
			}
		}
	case *ast.LabeledStmt:
		w.walkStmt(held, v.Stmt)
	}
}

// walkCall kiểm MỘT biểu thức gọi (và đi vào closure nếu có).
func (w *lockWalker) walkCall(held map[string]bool, e ast.Expr) {
	call, ok := e.(*ast.CallExpr)
	if !ok {
		w.walkExprClosures(held, e)
		return
	}
	name := w.callName(call)
	recv := w.recvOf(call)
	switch {
	case name == "Lock" && recv != "":
		if len(held) > 0 {
			if held[recv] {
				*w.out = append(*w.out, w.at(call)+": Lock lại "+recv+" khi đang giữ chính nó (sync.Mutex không reentrant — self-deadlock)")
			} else {
				*w.out = append(*w.out, w.at(call)+": giữ "+strings.Join(sortedHeld(held), "+")+" rồi Lock thêm "+recv+" (nesting khoá — trái bất biến một-lúc-một-khoá)")
			}
		}
		held[recv] = true
		w.walkArgsClosures(held, call)
		return
	case name == "Unlock" && recv != "":
		w.walkArgsClosures(held, call)
		delete(held, recv)
		return
	}
	if len(held) > 0 && bannedUnderLock[name] {
		*w.out = append(*w.out, w.at(call)+": gọi "+name+"() khi đang giữ "+strings.Join(sortedHeld(held), "+")+" — copy dữ liệu dưới lock, thoát lock rồi mới gọi")
	}
	w.walkArgsClosures(held, call)
}

func (w *lockWalker) walkArgsClosures(held map[string]bool, call *ast.CallExpr) {
	for _, arg := range call.Args {
		w.walkExprClosures(held, arg)
	}
}

// walkExprClosures tìm FuncLit lồng trong biểu thức và đi thân của nó với TẬP KHOÁ KẾ THỪA.
func (w *lockWalker) walkExprClosures(held map[string]bool, e ast.Expr) {
	ast.Inspect(e, func(n ast.Node) bool {
		if fl, ok := n.(*ast.FuncLit); ok {
			clone := map[string]bool{}
			for k := range held {
				clone[k] = true
			}
			w.walkStmts(clone, fl.Body.List)
			return false
		}
		return true
	})
}

func sortedHeld(held map[string]bool) []string {
	keys := []string{}
	for k := range held {
		keys = append(keys, k)
	}
	for i := 1; i < len(keys); i++ {
		for j := i; j > 0 && keys[j] < keys[j-1]; j-- {
			keys[j], keys[j-1] = keys[j-1], keys[j]
		}
	}
	return keys
}

// ---- (2) test động: cặp pump(envMu/s.mu) ↔ guard(logMu) ↔ icacls phải sống cùng nhau ----

func TestLockOrderPumpVsGuardNoInversion(t *testing.T) {
	a, s, dir := newHeadlessSettings(t)
	defer os.RemoveAll(dir)

	const pumpN, aclN, guardN = 300, 150, 150
	var wg sync.WaitGroup
	done := make(chan struct{})

	// Lane PUMP: envMu (envSnapshotMap) + s.mu (applyPending) + refreshChecklist — đúng việc pump
	// làm trong wmAppDrain; từng là nạn nhân kẹt s.mu.
	wg.Add(1)
	go func() {
		defer wg.Done()
		for i := 0; i < pumpN; i++ {
			_ = a.envSnapshotMap()
			s.applyPending()
			s.refreshChecklist(i%50 == 0) // force thi thoảng — như lúc mở màn/lưu
		}
	}()
	// Lane ICACLS: s.mu → unlock → Logf (logMu+queueMu) → wake — ĐÚNG thứ tự sau khi sửa
	// (bản cũ Logf TRONG s.mu là đường chết pump↔guard).
	wg.Add(1)
	go func() {
		defer wg.Done()
		for i := 0; i < aclN; i++ {
			s.finishAcl("ok", nil, "tester")
			a.wake()
		}
	}()
	// Lane GUARD: logToFile (logMu) liên tục — như pumpGuardLoop khi định báo "PUMP BLOCKED".
	wg.Add(1)
	go func() {
		defer wg.Done()
		for i := 0; i < guardN; i++ {
			a.logToFile("guard probe giữ logMu độc lập")
		}
	}()
	// Lane WAKE/ENQUEUE: queueMu + PostMessage (hwnd=0 ⇒ no-op) từ goroutine khác như thật.
	wg.Add(1)
	go func() {
		defer wg.Done()
		for i := 0; i < pumpN; i++ {
			a.enqueue("[test] dòng log từ goroutine")
			a.wake()
		}
	}()

	go func() { wg.Wait(); close(done) }()
	select {
	case <-done:
		// OK — mọi lane hoàn tất: không inversion, không treo.
	case <-time.After(15 * time.Second):
		t.Fatalf("DEADLOCK/INVERSION: các lane (pump envMu/s.mu ↔ icacls s.mu→Logf ↔ guard logMu) không hoàn tất sau 15s")
	}

	// Guard/log không bị bỏ đói: file log phải nhận đủ dòng từ mọi lane.
	data, _ := os.ReadFile(a.logPath)
	lines := strings.Count(string(data), "\n")
	if lines < aclN {
		t.Fatalf("guard/log bị bỏ đói: file log chỉ có %d dòng (mong >= %d) — nghi ngờ tranh chấp logMu", lines, aclN)
	}
}

// newHeadlessSettings dựng App + settingsWindow KHÔNG cửa sổ (mọi hwnd=0 ⇒ winapi thành no-op).
func newHeadlessSettings(t *testing.T) (*App, *settingsWindow, string) {
	t.Helper()
	dir, err := os.MkdirTemp("", "argx-locktest-")
	if err != nil {
		t.Fatalf("tmp dir: %v", err)
	}
	root := paths.Root{Dir: dir, ArgxDir: dir, EnvPath: filepath.Join(dir, ".env")}
	if err := os.WriteFile(root.EnvPath, []byte(
		"MODE=PAPER\nWALLET_ADDRESS=0x1111111111111111111111111111111111111111\n"+
			"PRIVATE_KEY=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\n"+
			"DASHBOARD_AUTH_TOKEN=tok-vi-du\nDASHBOARD_PORT=8787\n"), 0o600); err != nil {
		t.Fatalf("ghi .env: %v", err)
	}
	a := NewApp(root)
	a.logPath = filepath.Join(dir, "shell.log") // tránh ghi vào thư mục exe khi test
	a.storeEnv(envfile.Parse(root.EnvPath, readAll(t, root.EnvPath)))
	s := newSettingsWindow(a)
	return a, s, dir
}

func readAll(t *testing.T, path string) string {
	t.Helper()
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatalf("đọc %s: %v", path, err)
	}
	return string(data)
}

// ---- (3) soak 2000 sự kiện: pump phản hồi < 100ms ----

func TestSoak2000EventsPumpUnder100ms(t *testing.T) {
	a, s, dir := newHeadlessSettings(t)
	defer os.RemoveAll(dir)

	// Bão wake/log từ 8 goroutine (1200 Logf) — như lúc bot in log dồn dập.
	var wg sync.WaitGroup
	for g := 0; g < 8; g++ {
		wg.Add(1)
		go func(g int) {
			defer wg.Done()
			for i := 0; i < 150; i++ {
				a.Logf("[soak] goroutine %d dòng %d", g, i)
			}
		}(g)
	}

	var maxPump, maxKey, maxOpen time.Duration
	const total = 2000
	for i := 0; i < total; i++ {
		t0 := time.Now()
		a.pumpTick() // nhịp pump: drain log + vẽ + lên lịch loader (debounce)
		if d := time.Since(t0); d > maxPump {
			maxPump = d
		}
		if i%5 == 0 {
			// Gõ phím: WM_COMMAND EN_CHANGE tới wndProc màn cài đặt (phải rớt ra NGAY).
			t1 := time.Now()
			wparam := uintptr(winapi.EN_CHANGE)<<16 | uintptr(idFieldBase) // ô PRIVATE_KEY
			s.wndProc(0, winapi.WM_COMMAND, wparam, nil)
			if d := time.Since(t1); d > maxKey {
				maxKey = d
			}
		}
		if i%10 == 0 {
			// Mở/đóng Cài đặt: mở = reload (đọc .env) + applyPending; đóng = destroy (no-op headless).
			t2 := time.Now()
			s.reload()
			s.applyPending()
			if d := time.Since(t2); d > maxOpen {
				maxOpen = d
			}
		}
	}
	wg.Wait()

	const limit = 100 * time.Millisecond
	if maxPump >= limit {
		t.Fatalf("pumpTick chậm nhất %v ≥ %v — pump bị chặn (phải < 100ms)", maxPump.Round(time.Millisecond), limit)
	}
	if maxKey >= limit {
		t.Fatalf("dispatch phím chậm nhất %v ≥ %v — EN_CHANGE vẫn đang làm việc nặng", maxKey, limit)
	}
	if maxOpen >= limit {
		t.Fatalf("mở/đóng Cài đặt chậm nhất %v ≥ %v", maxOpen.Round(time.Millisecond), limit)
	}
}
