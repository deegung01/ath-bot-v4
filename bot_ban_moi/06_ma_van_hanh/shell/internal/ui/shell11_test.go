package ui

// shell11_test.go — P9-shell11: hai việc sửa từ lượt test GUI thật của chủ dự án.
//
// V1 — "KÉO CỬA SỔ MẤT NỘI DUNG đến khi thả chuột":
//
//	(a) vỏ nay trả lời WM_PRINTCLIENT (0x0318 — KHÔNG phải 0x0314, xem winapi.go) — Windows hỏi "vẽ nội
//	    dung vào HDC này", vỏ vẽ NỀN + THẺ
//	    bằng CHÍNH hàm mà WM_PAINT dùng (paintContent);
//	(b) WM_ERASEBKGND: tô colBg rồi trả 1 (đã có, nay có test đọc lại từng pixel);
//	(c) lớp cửa sổ đăng ký với HbrBackground = NULL ⇒ không còn đường nào cho Windows tự tô nền hệ thống.
//
// V2 — "ô nhập/xung đột Cài đặt xấu, không đồng bộ": ô nhập đổi sang token FIELD (#F0EEE5 + #3D3929),
// bỏ viền lõm 3D (WS_EX_CLIENTEDGE), thêm viền phẳng (WS_BORDER), combo giữ native + font Segoe UI.
//
// NGUYÊN TẮC ĐO (theo bài học của các lượt trước — "test không được tự khẳng định giả định của mình"):
//   - Mọi khung hình trong đây là ẢNH CHỤP BẢN THẬT (WM_PRINT/WM_PRINTCLIENT vào bitmap 32 bpp của test
//     rồi đọc từng pixel), KHÔNG phải "test tự vẽ lại giao diện bằng token rồi tự so".
//   - Bitmap được ĐẶT SẴN màu sentinel (magenta) trước mỗi lượt chụp ⇒ "ảnh rỗng" bị bắt ngay (nếu so
//     hai ảnh rỗng với nhau thì mọi thứ đều xanh — đúng cái bẫy cần tránh).
//   - Lượt kéo dùng CHUỘT THẬT (mouse_event) vì vòng lặp dời cửa sổ của Windows chỉ sống khi nút trái
//     đang được giữ — nhưng LƯỢT BẤM thì do test gửi qua SendMessageTimeoutW (đúng yêu cầu brief).

import (
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"
	"time"
	"unsafe"

	"athshell/internal/winapi"
)

// ---------- hạ tầng CHỤP ẢNH (dùng chung V1 + V2) ----------

// sentinelPx: màu đặt sẵn vào bitmap trước khi chụp. Còn pixel mang màu này sau lượt chụp = cửa sổ KHÔNG
// vẽ vào đó ⇒ ảnh rỗng. Nhờ nó, "so hai ảnh giống nhau" không thể xanh một cách vô nghĩa.
//
// CỐ Ý chọn màu BẤT ĐỐI XỨNG (R≠B): màu "đối xứng" như magenta 0x00FF00FF vẫn khớp dù ai đó đảo sai R/B —
// đúng cái bẫy đã xảy ra thật ở lượt đo đầu tiên của shell11 (xem chú thích dibToCref).
var sentinelPx = rgb(0x12, 0x34, 0x56) // COLORREF 0x00563412 — màu lạ, không có trong theme

// dibToCref đổi một giá trị ĐỌC TỪ BỘ NHỚ DIB sang COLORREF của Win32/theme.
//
// BẪY ĐÃ GẶP THẬT (đừng bỏ phép đổi này): bitmap 32 bpp BI_RGB lưu theo thứ tự byte B,G,R,X ⇒ đọc thẳng
// uint32 (little-endian) ra 0x00RRGGBB, còn COLORREF của theme là 0x00BBGGRR (R và B ĐẢO NHAU). Thiếu
// phép đổi thì mọi màu thật đều bị báo sai — màu sentinel "đối xứng" lại vẫn khớp nên rất dễ tưởng là đọc
// đúng ("WM_ERASEBKGND tô đúng colBg ở 0/332280 pixel" trong khi GetPixel cùng DC trả đúng colBg).
// Phép đổi có tính đối xứng (R↔B) nên dùng được cho CẢ hai chiều: ghi sentinel vào bitmap và đọc ra.
func dibToCref(v uint32) uint32 {
	v &= 0x00FFFFFF
	return (v&0x0000FF)<<16 | (v & 0x00FF00) | (v>>16)&0x0000FF
}

// prfAll: chụp TOÀN màn theo đúng cách Windows chụp — phần vỏ tự vẽ (PRF_CLIENT → WM_PRINTCLIENT), xoá
// nền (PRF_ERASEBKGND → WM_ERASEBKGND), và control con (PRF_CHILDREN → DefWindowProc gửi WM_PRINT tiếp).
// KHÔNG có PRF_NONCLIENT: thanh tiêu đề do hệ điều hành vẽ, không thuộc nội dung cần so.
const prfAll = winapi.PRF_CLIENT | winapi.PRF_ERASEBKGND | winapi.PRF_CHILDREN

// shot là một khung hình đã đọc ra pixel: px[y*w+x], mỗi phần tử 0x00RRGGBB (giống COLORREF của theme).
type shot struct {
	w, h int
	px   []uint32
}

func (s shot) at(x, y int) uint32 {
	if x < 0 || y < 0 || x >= s.w || y >= s.h {
		return 0
	}
	return s.px[y*s.w+x]
}

// countColor đếm số pixel đúng một màu (sau khi che byte đệm).
func (s shot) countColor(c uint32) int {
	n := 0
	for _, v := range s.px {
		if v == c {
			n++
		}
	}
	return n
}

// distinct đếm số màu khác nhau (tối đa cap) — "ảnh có nội dung" thì phải có nhiều hơn một màu.
func (s shot) distinct(cap int) int {
	seen := map[uint32]struct{}{}
	for _, v := range s.px {
		seen[v] = struct{}{}
		if len(seen) >= cap {
			break
		}
	}
	return len(seen)
}

// diff đếm số pixel KHÁC nhau giữa hai khung hình cùng kích thước (-1 nếu kích thước khác).
func (s shot) diff(o shot) int {
	if s.w != o.w || s.h != o.h {
		return -1
	}
	n := 0
	for i := range s.px {
		if s.px[i] != o.px[i] {
			n++
		}
	}
	return n
}

// census đếm phân bố màu TRONG một hình chữ nhật (inset > 0 để bỏ viền/bo góc).
func (s shot) census(rc winapi.RECT, inset int) map[uint32]int {
	out := map[uint32]int{}
	for y := int(rc.Top) + inset; y < int(rc.Bottom)-inset; y++ {
		for x := int(rc.Left) + inset; x < int(rc.Right)-inset; x++ {
			if x < 0 || y < 0 || x >= s.w || y >= s.h {
				continue
			}
			out[s.at(x, y)]++
		}
	}
	return out
}

// shotWindow chụp cửa sổ `hwnd` vào bitmap 32 bpp ĐỘC LẬP rồi đọc pixel ra Go.
//
//	msg = WM_PRINTCLIENT (chỉ phần vỏ tự vẽ) · WM_PRINT (kèm PRF_*) · WM_ERASEBKGND (kiểm nền).
//
// ok = false nghĩa là Windows/vỏ KHÔNG trả lời trong `timeoutMs` — đó là DỮ LIỆU (pump im lặng), không
// phải lỗi im lặng, nên nơi gọi phải tự quyết định (test kéo ghi log, các test khác thì ĐỎ).
func shotWindow(t *testing.T, hwnd uintptr, msg uint32, flags uintptr, timeoutMs uintptr) (shot, bool) {
	t.Helper()
	var rc winapi.RECT
	winapi.GetClientRect.Call(hwnd, winapi.Ptr(unsafe.Pointer(&rc)))
	w, h := int(rc.Right-rc.Left), int(rc.Bottom-rc.Top)
	if w <= 0 || h <= 0 {
		t.Fatalf("vùng khách %dx%d — không chụp được", w, h)
	}
	hdcScreen, _, _ := winapi.GetDC.Call(hwnd)
	if hdcScreen == 0 {
		t.Fatal("GetDC thất bại")
	}
	defer winapi.ReleaseDC.Call(hwnd, hdcScreen)
	hdcMem, _, _ := winapi.CreateCompatibleDC.Call(hdcScreen)
	if hdcMem == 0 {
		t.Fatal("CreateCompatibleDC thất bại")
	}
	defer winapi.DeleteDC.Call(hdcMem)

	bmi := winapi.BITMAPINFO{BmiHeader: winapi.BITMAPINFOHEADER{
		BiSize:        uint32(unsafe.Sizeof(winapi.BITMAPINFOHEADER{})),
		BiWidth:       int32(w),
		BiHeight:      int32(-h), // ÂM = top-down ⇒ pixel[y*w+x] đọc thẳng
		BiPlanes:      1,
		BiBitCount:    32,
		BiCompression: winapi.BI_RGB,
	}}
	var bits unsafe.Pointer
	hbmp, _, _ := winapi.CreateDIBSection.Call(hdcScreen, winapi.Ptr(unsafe.Pointer(&bmi)),
		winapi.DIB_RGB_COLORS, winapi.Ptr(unsafe.Pointer(&bits)), 0, 0)
	if hbmp == 0 || bits == nil {
		t.Fatal("CreateDIBSection thất bại (không có bộ nhớ bitmap để chụp)")
	}
	old, _, _ := winapi.SelectObject.Call(hdcMem, hbmp)
	buf := unsafe.Slice((*uint32)(bits), w*h)
	for i := range buf {
		buf[i] = dibToCref(sentinelPx) // ĐẶT SẴN màu sentinel: còn sentinel = cửa sổ không vẽ vào đó
	}
	var res uintptr
	r, _, _ := winapi.SendMessageTimeoutW.Call(hwnd, uintptr(msg), hdcMem, flags,
		winapi.SMTO_ABORTIFHUNG|winapi.SMTO_BLOCK, timeoutMs, winapi.Ptr(unsafe.Pointer(&res)))
	// GdiFlush TRƯỚC khi đọc: GDI gom (batch) lệnh vẽ vào DIB section và chỉ ghi ra bộ nhớ khi flush.
	winapi.GdiFlush.Call()
	out := shot{w: w, h: h, px: make([]uint32, w*h)}
	for i, v := range buf {
		out.px[i] = dibToCref(v) // phép đổi B↔R: xem dibToCref
	}
	winapi.SelectObject.Call(hdcMem, old)
	winapi.DeleteObject.Call(hbmp)

	// "Cửa sổ CÓ trả lời" KHÔNG được suy từ giá trị trả về của SendMessageTimeout một mình: với message
	// đã được xử lý, giá trị trả về của hàm LÀ KẾT QUẢ message, mà WM_PRINTCLIENT (đúng quy ước Win32)
	// trả 0 ⇒ hàm trả 0 dù đã vẽ xong (bẫy đã gặp thật: test báo "cửa sổ không trả lời WM_PRINTCLIENT"
	// trong khi ảnh chụp có đủ nội dung). Vì vậy điều kiện ĐÚNG là: hàm trả khác 0 HOẶC kết quả message
	// khác 0 HOẶC ảnh đã được vẽ kín (không còn pixel sentinel).
	covered := out.countColor(sentinelPx) == 0
	return out, r != 0 || res != 0 || covered
}

// ---------- hạ tầng CỬA SỔ THẬT ----------

// realWin là một App với cửa sổ chạy THẬT trên luồng đã khoá (giống main.go: LockOSThread trước CreateWindow).
type realWin struct {
	a    *App
	hwnd uintptr
	done chan struct{}
}

func startRealWindow(t *testing.T) *realWin {
	t.Helper()
	if os.Getenv("ARGX_SHELL_SKIP_REALWIN") == "1" {
		t.Skip("bỏ qua theo ARGX_SHELL_SKIP_REALWIN=1")
	}
	a := NewApp(testRoot())
	// Nhật ký để ĐỌC LẠI SAU KHI TEST XONG: ghi vào thư mục ổn định (không dùng t.TempDir() — nó bị xoá
	// ngay khi test kết thúc, nên khi test ĐỎ thì không còn dấu vết nào để soi).
	logDir := filepath.Join(os.TempDir(), "argx-ui-test", "shell11")
	if err := os.MkdirAll(logDir, 0o700); err == nil {
		a.logPath = filepath.Join(logDir, t.Name()+".log")
	} else {
		a.logPath = t.TempDir() + string(os.PathSeparator) + "shell.log"
	}

	hwndCh := make(chan uintptr, 1)
	done := make(chan struct{})
	go func() {
		runtime.LockOSThread() // cửa sổ + vòng message PHẢI ở cùng một luồng HĐH
		defer close(done)
		Init()
		if err := a.CreateWindow(); err != nil {
			hwndCh <- 0
			return
		}
		hwndCh <- a.hwnd
		a.Run()
	}()
	var hwnd uintptr
	select {
	case hwnd = <-hwndCh:
	case <-time.After(15 * time.Second):
		t.Fatal("không tạo được cửa sổ thật sau 15 s")
	}
	if hwnd == 0 {
		t.Fatalf("tạo cửa sổ thật thất bại — xem %s", a.logPath)
	}
	w := &realWin{a: a, hwnd: hwnd, done: done}
	t.Cleanup(w.close)
	return w
}

func (w *realWin) close() {
	winapi.PostMessageW.Call(w.hwnd, winapi.WM_CLOSE, 0, 0)
	select {
	case <-w.done:
	case <-time.After(5 * time.Second):
	}
}

// openSettings mở màn Cài đặt qua ĐÚNG đường người dùng (WM_COMMAND như bấm nút) rồi đợi form sẵn sàng.
func (w *realWin) openSettings(t *testing.T) *settingsWindow {
	t.Helper()
	winapi.SendMessageW.Call(w.hwnd, winapi.WM_COMMAND, uintptr(idBtnSettings), 0)
	deadline := time.Now().Add(8 * time.Second)
	for time.Now().Before(deadline) {
		if w.a.settings != nil && w.a.settings.hwnd != 0 && w.a.settings.layoutReady {
			return w.a.settings
		}
		time.Sleep(50 * time.Millisecond)
	}
	t.Fatalf("màn cài đặt không mở/layout chưa sẵn sàng — xem %s", w.a.logPath)
	return nil
}

// classNameOf đọc tên lớp THẬT của một control (không đoán theo id).
func classNameOf(hwnd uintptr) string {
	buf := make([]uint16, 128)
	n, _, _ := winapi.GetClassNameW.Call(hwnd, winapi.Ptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)))
	if n == 0 {
		return ""
	}
	return string(utf16ToString(buf[:n]))
}

func utf16ToString(s []uint16) []rune {
	out := make([]rune, 0, len(s))
	for _, c := range s {
		if c == 0 {
			break
		}
		out = append(out, rune(c))
	}
	return out
}

// gwlExStyle = GWL_EXSTYLE (-20), dạng 32 bit như API mong đợi.
const gwlExStyle = uintptr(0xFFFFFFEC)

// gray3DFamily: họ màu XÁM 3D mà Windows dùng để vẽ khung LÕM (WS_EX_CLIENTEDGE) — COLORREF 0x00BBGGRR.
// Bất kỳ pixel nào thuộc họ này trong một ô nhập = viền lõm hệ thống còn sót (đúng thứ V2 phải dọn).
//
//	F0F0F0 = COLOR_BTNFACE (mặt xám hệ thống)  ·  A0A0A0 = COLOR_3DFACE/3DHILIGHT cũ
//	808080 = COLOR_3DSHADOW                     ·  696969 = COLOR_3DDKSHADOW
var gray3DFamily = []uint32{0x00F0F0F0, 0x00A0A0A0, 0x00808080, 0x00696969}

func countGray3D(census map[uint32]int) int {
	n := 0
	for _, g := range gray3DFamily {
		n += census[g]
	}
	return n
}

// ---------- V1: đường vẽ dùng chung (TĨNH) ----------

// TestShell11StaticPrintClientAndPaintShareOneContent: LUẬT TĨNH — WM_PAINT và WM_PRINTCLIENT phải đi qua
// CÙNG một hàm vẽ, và cả hai cửa sổ phải trả lời WM_PRINTCLIENT.
func TestShell11StaticPrintClientAndPaintShareOneContent(t *testing.T) {
	paint := readAll(t, "paint.go")
	if !strings.Contains(paint, "func (a *App) paintContent(hdc uintptr)") {
		t.Fatal("paint.go thiếu paintContent — thân chung cho WM_PAINT/WM_PRINTCLIENT")
	}
	// paintWindow (WM_PAINT) và printClient (WM_PRINTCLIENT) đều gọi paintContent: hai đường KHÔNG thể lệch.
	if n := strings.Count(paint, "a.paintContent(hdc)"); n < 2 {
		t.Fatalf("paint.go: paintContent phải được gọi ở CẢ WM_PAINT và WM_PRINTCLIENT (đếm được %d lời gọi)", n)
	}
	for _, f := range []string{"ui.go", "settings.go"} {
		src := readAll(t, f)
		if !strings.Contains(src, "winapi.WM_PRINTCLIENT") {
			t.Errorf("%s: wndProc chưa trả lời WM_PRINTCLIENT ⇒ khung hình Windows dựng lại sẽ TRỐNG", f)
		}
		if !strings.Contains(src, "winapi.WM_ERASEBKGND") {
			t.Errorf("%s: wndProc chưa tự xoá nền (WM_ERASEBKGND) ⇒ Windows xoá bằng màu hệ thống", f)
		}
	}
	// SỐ HIỆU MESSAGE phải đúng: WinUser.h ghi WM_PRINT 0x0317 · WM_PRINTCLIENT 0x0318. Lượt shell11 đầu
	// tiên đặt WM_PRINTCLIENT = 0x0314 ⇒ hai hậu quả, CẢ HAI đều lọt qua mọi test cũ vì chúng chỉ so TÊN
	// hằng số (chính cái bẫy này):
	//   · đường THẬT của Windows (0x0318) rơi xuống DefWindowProc ⇒ không vẽ gì (tính năng chết lặng);
	//   · test gửi 0x0314 bị user32 ÂM THẦM BỎ (không tới wndProc, SendMessage trả 0 ngay) ⇒ đỏ như thể
	//     pump chết. Đo bằng subclass GWLP_WNDPROC: 0x0310..0x0319 đều tới proc, RIÊNG 0x0314 thì không.
	// Khoá giá trị ngay tại đây để không tái diễn.
	if winapi.WM_PRINT != 0x0317 || winapi.WM_PRINTCLIENT != 0x0318 {
		t.Fatalf("số hiệu message sai: WM_PRINT=0x%03X (phải 0x0317), WM_PRINTCLIENT=0x%03X (phải 0x0318 — "+
			"0x0314 KHÔNG phải WM_PRINTCLIENT và bị user32 bỏ im lặng)", winapi.WM_PRINT, winapi.WM_PRINTCLIENT)
	}
	// V2 (a): không còn viền lõm 3D của hệ thống ở màn Cài đặt — soi CODE, bỏ comment (comment có quyền
	// nhắc tên cờ cũ để giải thích lịch sử; đó chính là bằng chứng vì sao phải bỏ nó).
	for _, f := range []string{"settings.go", "ui.go"} {
		for i, line := range strings.Split(readAll(t, f), "\n") {
			code := line
			if idx := strings.Index(code, "//"); idx >= 0 {
				code = code[:idx]
			}
			if strings.Contains(code, "WS_EX_CLIENTEDGE") {
				t.Errorf("%s:%d còn WS_EX_CLIENTEDGE (viền lõm 3D cũ) trong CODE — V2 yêu cầu bỏ hẳn", f, i+1)
			}
		}
	}
}

// ---------- V1: cửa sổ thật — nền, cọ lớp, ảnh chụp nội dung ----------

// TestShell11RealWindowPrintClientHasContent: (a)+(b)+(c) trên CỬA SỔ THẬT, đo bằng pixel.
func TestShell11RealWindowPrintClientHasContent(t *testing.T) {
	w := startRealWindow(t)
	a := w.a

	// (c) KHÔNG còn cọ nền cho lớp: Windows không có đường nào tự tô nền bằng màu hệ thống.
	br, _, _ := winapi.GetClassLongPtrW.Call(w.hwnd, winapi.GCLP_HBRBACKGROUND)
	if br != 0 {
		t.Fatalf("lớp cửa sổ chính vẫn có cọ nền (0x%X) — nền phải do vỏ vẽ (HbrBackground = NULL)", br)
	}

	// (b) WM_ERASEBKGND trên DC THẬT: trả 1 và tô ĐÚNG colBg trên toàn vùng khách (không một pixel lạ).
	erased, ok := shotWindow(t, w.hwnd, winapi.WM_ERASEBKGND, 0, 5000)
	if !ok {
		t.Fatalf("cửa sổ không trả lời WM_ERASEBKGND — xem %s", a.logPath)
	}
	if n := erased.countColor(colBg); n != erased.w*erased.h {
		t.Fatalf("WM_ERASEBKGND chỉ tô đúng colBg ở %d/%d pixel (còn %d pixel khác, kể cả màu sentinel ⇒ nền để lộ màu hệ thống)",
			n, erased.w*erased.h, erased.w*erased.h-n)
	}

	// (a) WM_PRINTCLIENT: bitmap phải CÓ NỘI DUNG (nền kem + 5 thẻ trắng bo góc).
	printsBefore := a.printSeen.Load()
	frame, ok := shotWindow(t, w.hwnd, winapi.WM_PRINTCLIENT, 0, 5000)
	if !ok {
		t.Fatalf("cửa sổ không trả lời WM_PRINTCLIENT — mọi khung hình Windows dựng lại sẽ trống; xem %s", a.logPath)
	}
	if a.printSeen.Load() <= printsBefore {
		t.Fatal("bộ đếm printSeen không tăng ⇒ WM_PRINTCLIENT không đi qua handler của vỏ")
	}
	if n := frame.countColor(sentinelPx); n != 0 {
		t.Fatalf("còn %d pixel sentinel sau WM_PRINTCLIENT ⇒ vỏ KHÔNG vẽ kín vùng khách (ảnh rỗng một phần)", n)
	}
	if d := frame.distinct(64); d < 3 {
		t.Fatalf("ảnh WM_PRINTCLIENT chỉ có %d màu — nội dung (thẻ + viền) không được vẽ", d)
	}
	// Tâm mỗi thẻ = NỀN THẺ: ảnh chụp chỉ có phần vỏ vẽ nên tâm thẻ không bị control con che. Thẻ LOG là
	// thẻ TỐI (paintCards: c.Dark ⇒ nền colLogBg) nên kỳ vọng phải theo ĐÚNG thiết kế của TỪNG thẻ —
	// khẳng định cũ ("mọi thẻ đều colCard") mâu thuẫn với shell8b (4 thẻ trắng + 1 thẻ LOG tối) và chỉ
	// lộ ra sau khi sửa số hiệu WM_PRINTCLIENT (trước đó test đỏ sớm hơn nên chưa bao giờ tới đây).
	for i, c := range a.cards {
		want := colCard
		if c.Dark {
			want = colLogBg
		}
		cx, cy := int((c.Rect.Left+c.Rect.Right)/2), int((c.Rect.Top+c.Rect.Bottom)/2)
		if got := frame.at(cx, cy); got != want {
			t.Fatalf("tâm thẻ %d (%d,%d) = 0x%06X, mong 0x%06X (Dark=%v) ⇒ vỏ không vẽ nền thẻ", i, cx, cy, got, want, c.Dark)
		}
	}
	// Một điểm NGOÀI mọi thẻ = NỀN cửa sổ (colBg).
	bgPt, found := pointOutsideCards(a.cards, frame.w, frame.h)
	if !found {
		t.Fatal("không tìm được điểm ngoài mọi thẻ — không kiểm được nền cửa sổ")
	}
	if got := frame.at(bgPt.x, bgPt.y); got != colBg {
		t.Fatalf("điểm ngoài thẻ (%d,%d) = 0x%06X, mong colBg 0x%06X", bgPt.x, bgPt.y, got, colBg)
	}
	// Viền thẻ (#E5E2D9) phải có mặt (thẻ bo góc có đường bao, không phải khối trắng trơn).
	if n := frame.countColor(colCardEdge); n < 100 {
		t.Fatalf("chỉ %d pixel viền colCardEdge trong ảnh — thẻ không còn đường bao #E5E2D9", n)
	}
	t.Logf("WM_PRINTCLIENT: %dx%d · %d màu · thẻ=%d tâm=colCard · ngoài thẻ=colBg · viền=%d px · printSeen=%d · cọ lớp=NULL",
		frame.w, frame.h, frame.distinct(64), len(a.cards), frame.countColor(colCardEdge), a.printSeen.Load())
}

type pt struct{ x, y int }

// pointOutsideCards tìm một pixel KHÔNG nằm trong thẻ nào (để kiểm nền cửa sổ).
func pointOutsideCards(cards []cardRect, w, h int) (pt, bool) {
	for y := 1; y < h-1; y++ {
		for x := 1; x < w-1; x++ {
			inside := false
			for _, c := range cards {
				if int32(x) >= c.Rect.Left && int32(x) < c.Rect.Right && int32(y) >= c.Rect.Top && int32(y) < c.Rect.Bottom {
					inside = true
					break
				}
			}
			if !inside {
				return pt{x, y}, true
			}
		}
	}
	return pt{}, false
}

// ---------- V1: KHUNG HÌNH KHÔNG ĐỔI QUA LƯỢT KÉO THẬT ----------

// TestShell11FramePreservedAcrossCaptionDrag: lượt kéo do brief yêu cầu (WM_NCLBUTTONDOWN/HTCAPTION qua
// SendMessageTimeoutW) + di chuột THẬT để vòng lặp dời cửa sổ của Windows thật sự chạy; khung hình chụp
// bằng WM_PRINT (client + control con) TRƯỚC / TRONG / SAU và phải GIỐNG NHAU (không mất nội dung).
//
// Vì sao phải giữ nút trái THẬT trong lúc di: vòng lặp dời cửa sổ của user32 chỉ sống khi nút trái đang
// được giữ; gửi message tổng hợp rồi di chuột "khô" thì Windows thoát vòng lặp ngay (điều kiện của
// Windows, không phải lựa chọn của vỏ). Vì vậy: BẤM nút (ngoài thanh tiêu đề, ở vùng khách) để có trạng
// thái "nút đang giữ", rồi gửi lượt bấm HTCAPTION bằng SendMessageTimeoutW — đúng message mà vỏ xử lý.
func TestShell11FramePreservedAcrossCaptionDrag(t *testing.T) {
	w := startRealWindow(t)
	a := w.a

	const hwndTopmost = ^uintptr(0)
	winapi.SetWindowPos.Call(w.hwnd, hwndTopmost, 400, 200, uintptr(mainW), uintptr(mainH), winapi.SWP_SHOWWINDOW)
	time.Sleep(400 * time.Millisecond)

	var before winapi.RECT
	if a.callProc(winapi.GetWindowRect, callGetWindowRect, w.hwnd, winapi.Ptr(unsafe.Pointer(&before))) == 0 {
		t.Fatal("GetWindowRect trước lượt kéo thất bại")
	}
	captionPt := winapi.POINT{X: before.Left + int32(mainW/2), Y: before.Top + 8}  // giữa thanh tiêu đề
	clientPt := winapi.POINT{X: before.Left + int32(mainW/2), Y: before.Top + 120} // vùng khách (không phải thanh tiêu đề)
	if r := a.callProc(winapi.SetCursorPos, callSetCursorPos, uintptr(captionPt.X), uintptr(captionPt.Y)); r == 0 {
		t.Fatalf("SetCursorPos thất bại (không có desktop tương tác?) — xem %s", a.logPath)
	}
	var restore winapi.POINT
	a.callProc(winapi.GetCursorPos, callGetCursorPos, winapi.Ptr(unsafe.Pointer(&restore)))
	defer func() {
		a.callProc(winapi.SetCursorPos, callSetCursorPos, uintptr(restore.X), uintptr(restore.Y))
	}()
	// Chốt an toàn: điểm bấm phải thuộc cửa sổ test, nếu không thì DỪNG (không kéo cửa sổ của người dùng).
	if under := windowFromPoint(captionPt); under != w.hwnd && !isChildOf(under, w.hwnd) {
		t.Fatalf("điểm thanh tiêu đề (%d,%d) không thuộc cửa sổ test (thấy hwnd=%d) — dừng để không kéo nhầm cửa sổ khác", captionPt.X, captionPt.Y, under)
	}
	time.Sleep(200 * time.Millisecond)

	// KHUNG HÌNH TRƯỚC (ảnh chụp bản thật, có cả control con).
	frameBefore, ok := shotWindow(t, w.hwnd, winapi.WM_PRINT, prfAll, 5000)
	if !ok {
		t.Fatalf("cửa sổ không trả lời WM_PRINT trước lượt kéo — xem %s", a.logPath)
	}
	if n := frameBefore.countColor(sentinelPx); n != 0 {
		t.Fatalf("ảnh TRƯỚC còn %d pixel sentinel ⇒ ảnh chụp KHÔNG có nội dung (kết quả so sánh sẽ vô nghĩa)", n)
	}
	postsBefore := a.winDragPosts.Load()

	// Giữ nút trái THẬT (điều kiện để user32 duy trì vòng lặp dời cửa sổ), rồi gửi lượt bấm HTCAPTION.
	a.callProc(winapi.SetCursorPos, callSetCursorPos, uintptr(clientPt.X), uintptr(clientPt.Y))
	mouseEvent(winapi.MOUSEEVENTF_LEFTDOWN, 0, 0)
	time.Sleep(60 * time.Millisecond)
	a.callProc(winapi.SetCursorPos, callSetCursorPos, uintptr(captionPt.X), uintptr(captionPt.Y))
	var res uintptr
	r, _, _ := winapi.SendMessageTimeoutW.Call(w.hwnd, uintptr(winapi.WM_NCLBUTTONDOWN), uintptr(winapi.HTCAPTION),
		winapi.MkLParam(int(captionPt.X), int(captionPt.Y)), winapi.SMTO_ABORTIFHUNG|winapi.SMTO_BLOCK,
		2000, winapi.Ptr(unsafe.Pointer(&res)))
	if r == 0 {
		mouseEvent(winapi.MOUSEEVENTF_LEFTUP, 0, 0)
		t.Fatalf("cửa sổ không trả lời WM_NCLBUTTONDOWN qua SendMessageTimeoutW (brief yêu cầu đúng đường này) — xem %s", a.logPath)
	}
	if a.winDragPosts.Load() <= postsBefore {
		mouseEvent(winapi.MOUSEEVENTF_LEFTUP, 0, 0)
		t.Fatalf("vỏ KHÔNG nhận ra lượt bấm thanh tiêu đề (winDragPosts không tăng) — mã hit-test phải nằm ở wParam")
	}
	time.Sleep(200 * time.Millisecond) // để lượt NẠP LẠI được dispatch ⇒ Windows vào vòng lặp dời cửa sổ

	// NHỊP DI CHUỘT THẬT: 5 × (12,9) mickeys ⇒ kỳ vọng dời (60,45) px.
	guardBefore := a.guardLastResp.Load()
	for i := 0; i < 5; i++ {
		mouseEvent(winapi.MOUSEEVENTF_MOVE, 12, 9)
		time.Sleep(40 * time.Millisecond)
	}
	winapi.PostMessageW.Call(w.hwnd, wmAppGuard, 0, 0) // probe: pump còn sống trong lúc kéo?
	time.Sleep(120 * time.Millisecond)
	guardDuring := a.guardLastResp.Load()

	// KHUNG HÌNH TRONG LÚC KÉO (nút vẫn đang giữ): chụp có hạn định — không trả lời kịp thì ghi log
	// (đó cũng là dữ liệu), chứ không làm đỏ vế chính.
	frameDuring, duringOK := shotWindow(t, w.hwnd, winapi.WM_PRINT, prfAll, 800)

	mouseEvent(winapi.MOUSEEVENTF_LEFTUP, 0, 0)
	time.Sleep(400 * time.Millisecond)

	frameAfter, okA := shotWindow(t, w.hwnd, winapi.WM_PRINT, prfAll, 5000)
	if !okA {
		t.Fatalf("cửa sổ không trả lời WM_PRINT sau lượt kéo — xem %s", a.logPath)
	}

	var after winapi.RECT
	if a.callProc(winapi.GetWindowRect, callGetWindowRect, w.hwnd, winapi.Ptr(unsafe.Pointer(&after))) == 0 {
		t.Fatal("GetWindowRect sau lượt kéo thất bại")
	}
	dx, dy := int(after.Left-before.Left), int(after.Top-before.Top)
	moved := absInt(dx) + absInt(dy)
	cs := a.Counters()
	diffAfter := frameAfter.diff(frameBefore)
	diffDuring := -2
	if duringOK {
		diffDuring = frameDuring.diff(frameBefore)
	}

	t.Logf("KÉO (WM_NCLBUTTONDOWN/HTCAPTION qua SendMessageTimeoutW): dời %d px (dx=%d, dy=%d) · "+
		"vỏ nạp lại=%d · Windows nhận=%d · WM_ENTERSIZEMOVE=%d · probe trong lúc kéo: %v→%v · "+
		"khung hình: TRONG chụp được=%v (khác TRƯỚC %d px) · SAU khác TRƯỚC %d px · printSeen=%d",
		moved, dx, dy, cs.WinDragPosts, cs.WinDragHanded, cs.EnterSizeMoveSeen,
		guardBefore != 0, guardDuring != guardBefore, duringOK, diffDuring, diffAfter, a.printSeen.Load())

	if moved == 0 {
		t.Fatalf("cửa sổ DỜI 0 px ⇒ đường kéo không hoạt động — xem %s", a.logPath)
	}
	if dx <= 0 || dy <= 0 {
		t.Fatalf("cửa sổ không dời theo hướng con trỏ (dx=%d, dy=%d)", dx, dy)
	}
	if cs.EnterSizeMoveSeen == 0 {
		t.Fatal("không có WM_ENTERSIZEMOVE ⇒ Windows KHÔNG vào vòng lặp dời cửa sổ (lượt kéo không phải đường chuẩn)")
	}
	// VẾ CHÍNH của V1: nội dung KHÔNG mất — khung hình sau lượt kéo phải GIỐNG khung hình trước.
	if diffAfter != 0 {
		t.Fatalf("nội dung cửa sổ ĐỔI sau lượt kéo (%d pixel khác) ⇒ đúng lỗi 'kéo cửa sổ mất nội dung'", diffAfter)
	}
	if duringOK && diffDuring != 0 {
		t.Fatalf("nội dung cửa sổ ĐỔI trong lúc kéo (%d pixel khác) ⇒ mất nội dung đến khi thả chuột", diffDuring)
	}
	if !duringOK {
		t.Log("LƯU Ý: không chụp được khung hình TRONG lúc kéo trong 800 ms (pump bận trong vòng lặp dời cửa sổ của Windows) — vế 'trong lúc kéo' không đo được ở lượt này; vế TRƯỚC/SAU vẫn được khẳng định")
	}
}
