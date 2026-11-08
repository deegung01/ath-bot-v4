package ui

// keyinput_test.go — P9-keyinput: ô PRIVATE_KEY trong Cài đặt phải nhận GÕ/DÁN trọn vẹn 0x + 64 hex
// (66 ký tự, đủ cả 128 nếu người dùng dán bản dài hơn).
//
// NGUYÊN NHÂN GỐC (đã sửa): ô EDIT single-line được tạo thiếu ES_AUTOHSCROLL — EDIT không cuộn ngang
// thì Windows CHẶN gõ/dán vượt bề rộng NHÌN THẤY của ô (ô khoá rộng 250 px chỉ chứa ~22 ký tự ●) ⇒
// key 66 ký tự bị cắt lặng lẽ, "nhập key không nhận". Các nghi phạm khác ĐÃ KIỂM và LOẠI: không
// ES_NUMBER (a), không EM_SETLIMITTEXT (b), không filter WM_CHAR (d) — khoá bất biến bằng test TĨNH
// dưới đây để không ai trả lại chúng.
//
// Kiểm chứng trên ô THẬT của form (3 đường nhập, đọc lại bằng GetWindowTextLengthW):
//   (1) WM_SETTEXT — đường điền form (reload/applyFill dùng cùng message này);
//   (2) WM_CHAR   — GÕ từng ký tự (đường bị chặn trước khi thêm ES_AUTOHSCROLL);
//   (3) WM_PASTE  — DÁN: Ctrl+V trong ô EDIT khiến control tự nhận đúng message này.
// ES_PASSWORD GIỮ NGUYÊN trong cả ba đường: ký tự che ● chỉ thay CÁCH HIỂN THỊ, không giới hạn ký tự.

import (
	"os"
	"strings"
	"syscall"
	"testing"
	"time"
	"unsafe"

	"athshell/internal/winapi"
)

// keyInputHex64: 64 ký tự hex nhịp điệu, không mang ý nghĩa nào (chỉ để test).
func keyInputHex64() string { return strings.Repeat("0123456789abcdef", 4) }

// editLenOf: GetWindowTextLengthW — số ký tự ô thực sự GIỮ (không phải số ký tự hiển thị).
func editLenOf(hwnd uintptr) int {
	n, _, _ := winapi.GetWindowTextLengthW.Call(hwnd)
	return int(n)
}

// ---------- LUẬT TĨNH: cấm mọi giới hạn ký tự quay lại ô nhập ----------

// TestKeyInputStaticNoCharLimitOnFieldEdits: settings.go phải tạo ô nhập single-line với
// ES_AUTOHSCROLL và KHÔNG được dùng lại bất kỳ cơ chế giới hạn đầu vào nào.
func TestKeyInputStaticNoCharLimitOnFieldEdits(t *testing.T) {
	src := readAll(t, "settings.go")
	if !strings.Contains(src, "winapi.ES_LEFT | winapi.ES_AUTOHSCROLL") {
		t.Fatal("settings.go: ô nhập single-line thiếu ES_AUTOHSCROLL — không cuộn ngang ⇒ Windows chặn " +
			"gõ/dán vượt bề rộng nhìn thấy (ô khoá 250 px ~ 22 ký tự ●) ⇒ key 66 ký tự bị cắt lặng lẽ")
	}
	for _, bad := range []string{
		"winapi.ES_NUMBER",       // (a) chặn mọi thứ không phải số ⇒ chặn hex a-f
		"winapi.ES_UPPERCASE",    // ép hoa sai định dạng key
		"winapi.ES_LOWERCASE",    // ép thường sai định dạng key
		"winapi.EM_SETLIMITTEXT", // (b) giảm trần 32 767 xuống dưới 66
		"winapi.WM_CHAR",         // (d) filter đầu vào trong wndProc cài đặt
	} {
		if strings.Contains(src, bad) {
			t.Errorf("settings.go còn %s — cấm mọi giới hạn ký tự/filter trên ô nhập (nguyên nhân gốc keyinput)", bad)
		}
	}
}

// ---------- LUẬT THẬT: ô PRIVATE_KEY của form nhận đủ 66 ký tự trên cả 3 đường ----------

func TestKeyInputPrivateKeyFieldAccepts66Chars(t *testing.T) {
	if os.Getenv("ARGX_SHELL_SKIP_REALWIN") == "1" {
		t.Skip("bỏ qua theo ARGX_SHELL_SKIP_REALWIN=1")
	}
	w := startRealWindow(t)
	sw := w.openSettings(t)
	ed := sw.edits["PRIVATE_KEY"]
	if ed == 0 {
		t.Fatal("form Cài đặt không có ô PRIVATE_KEY (s.edits rỗng?)")
	}
	key := "0x" + keyInputHex64() // 66 ký tự
	setText := func(s string) {
		winapi.SetWindowTextW.Call(ed, winapi.Ptr(unsafe.Pointer(winapi.UTF16(s))))
	}

	// (1) WM_SETTEXT — đường điền form.
	setText(key)
	if n := editLenOf(ed); n != 66 {
		t.Fatalf("WM_SETTEXT 0x+64hex: GetWindowTextLengthW = %d, phải 66 (64 hex + 0x)", n)
	}

	// (2) GÕ — WM_CHAR từng ký tự (xóa trước để đếm sạch).
	setText("")
	for _, r := range key {
		winapi.SendMessageW.Call(ed, winapi.WM_CHAR, uintptr(r), 0)
	}
	if n := editLenOf(ed); n != 66 {
		t.Fatalf("GÕ 66 ký tự qua WM_CHAR: GetWindowTextLengthW = %d, phải 66 — ô vẫn còn giới hạn đầu vào", n)
	}

	// (3) DÁN — WM_PASTE với clipboard 0x+64hex (xóa trước, đếm sạch).
	restore, ok := setClipboardText(t, ed, key)
	if !ok {
		t.Skip("không đặt được clipboard (bị tiến trình khác khoá) — đường (2) đã chứng minh bất biến")
	}
	defer restore()
	setText("")
	winapi.SendMessageW.Call(ed, winapi.WM_PASTE, 0, 0)
	if n := editLenOf(ed); n != 66 {
		t.Fatalf("DÁN WM_PASTE 0x+64hex: GetWindowTextLengthW = %d, phải 66", n)
	}
}

// ---------- clipboard helper (CHỈ TEST — CloseClipboard trên mọi đường; KHÔNG deref bộ nhớ Windows) ----------

// clipboardTextOf đọc CF_UNICODETEXT hiện có (nếu có), KHÔNG đổi nội dung clipboard.
// Go không chuyển uintptr của Windows thành unsafe.Pointer: độ dài đọc bằng lstrlenW, nội dung chép
// ra bộ nhớ Go bằng lstrcpyW — Windows tự deref (go vet-clean).
func clipboardTextOf(hwnd uintptr) (string, bool) {
	if r, _, _ := winapi.OpenClipboard.Call(hwnd); r == 0 {
		return "", false
	}
	defer winapi.CloseClipboard.Call()
	h, _, _ := winapi.GetClipboardData.Call(winapi.CF_UNICODETEXT)
	if h == 0 {
		return "", false
	}
	n, _, _ := winapi.LstrlenW.Call(h)
	if n < 0 || n > 1<<20 { // lý đo phòng thủ: văn bản clipboard bất thường
		return "", false
	}
	buf := make([]uint16, n+1) // +1 cho NUL
	winapi.LstrcpyW.Call(winapi.Ptr(unsafe.Pointer(&buf[0])), h)
	return syscall.UTF16ToString(buf), true
}

// setClipboardText đặt CF_UNICODETEXT `text` vào clipboard (GMEM_FIXED — GlobalAlloc trả thẳng địa
// chỉ; copy bằng lstrcpyW) rồi trả hàm HOÀN TRẢ nội dung cũ (chỉ khi cũ là VĂN BẢN — nội dung dạng
// khác không khôi phục được). ok=false khi clipboard bị tiến trình khác khoá — test bấm Skip.
func setClipboardText(t *testing.T, hwnd uintptr, text string) (restore func(), ok bool) {
	t.Helper()
	old, hadOld := clipboardTextOf(hwnd)
	u16, err := syscall.UTF16FromString(text)
	if err != nil {
		return nil, false
	}
	// Cấp phát + chép TRƯỚC khi mở clipboard (giữ khoá clipboard càng ngắn càng tốt).
	h, _, _ := winapi.GlobalAlloc.Call(0 /*GMEM_FIXED: trả thẳng địa chỉ*/, uintptr(len(u16))*2) // tính NUL
	if h == 0 {
		return nil, false
	}
	if r, _, _ := winapi.LstrcpyW.Call(h, winapi.Ptr(unsafe.Pointer(&u16[0]))); r == 0 {
		winapi.GlobalFree.Call(h)
		return nil, false
	}
	var opened uintptr
	for i := 0; i < 25; i++ { // clipboard có thể bị khoá thoáng qua — thử lại ~0.5 s
		if r, _, _ := winapi.OpenClipboard.Call(hwnd); r != 0 {
			opened = r
			break
		}
		time.Sleep(20 * time.Millisecond)
	}
	if opened == 0 {
		winapi.GlobalFree.Call(h)
		return nil, false
	}
	defer winapi.CloseClipboard.Call()
	if r, _, _ := winapi.EmptyClipboard.Call(); r == 0 {
		winapi.GlobalFree.Call(h)
		return nil, false
	}
	if r, _, _ := winapi.SetClipboardData.Call(winapi.CF_UNICODETEXT, h); r == 0 {
		winapi.GlobalFree.Call(h) // thất bại: ta vẫn sở hữu h
		return nil, false
	}
	// thành công: HỆ THỐNG sở hữu h — tuyệt đối không GlobalFree.
	if !hadOld || old == "" {
		return func() {}, true
	}
	return func() { setClipboardText(t, hwnd, old) }, true // hoàn trả best-effort
}
