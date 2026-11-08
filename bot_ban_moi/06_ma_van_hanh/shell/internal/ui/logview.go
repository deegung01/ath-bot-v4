package ui

// logview.go — (P9-shell8b · design Claude) VÙNG LOG của cửa sổ chính: thẻ TỐI ẤM #262624, chữ mono kem
// #F5F4EF, và **DÒNG MÀU** (xanh #7FB069 cho lượt chạy/thành công, amber #D9A05B cho cảnh báo/lỗi).
//
// VÌ SAO ĐỔI CONTROL: `EDIT` thuần KHÔNG tô được màu theo từng dòng (nó chỉ có MỘT màu chữ cho cả vùng) —
// ảnh Figma đã duyệt lại yêu cầu đúng dòng xanh/dòng amber. Vì vậy vùng LOG dùng **RICH EDIT**
// (lớp "RICHEDIT50W", DLL msftedit.dll — có trên mọi Windows 10/11) và đặt màu chữ cho từng dòng bằng
// EM_SETCHARFORMAT trước khi chèn. KHÔNG có GDI object nào được tạo ở đây (màu chữ là thuộc tính văn bản
// của rich edit, không phải bút/cọ) ⇒ luật "màu/cọ/font tạo MỘT LẦN lúc CreateWindow" vẫn nguyên vẹn.
//
// ĐƯỜNG LUI (không im lặng): máy thiếu msftedit.dll hoặc tạo control hỏng ⇒ vỏ lùi về `EDIT` thuần
// (nền/chữ vẫn đúng theme, chỉ MẤT màu từng dòng) và GHI RÕ vào shell.log + đặt a.logColored=false để test
// và log nói được sự thật thay vì tưởng đã có dòng màu.
//
// PUMP-KEYWORD (ràng buộc của brief): mọi thứ ở đây là SendMessage tới control CON của chính luồng pump
// (rẻ, không I/O); văn bản được giới hạn bằng EM_EXLIMITTEXT và tự nén ở appendLog (giữ <= 400 dòng).

import (
	"strings"
	"unsafe"

	"athshell/internal/winapi"
)

// logClass trả tên lớp control cho vùng LOG + có phải rich edit hay không.
// `Msftedit.dll` phải được NẠP trước khi tạo cửa sổ — nạp một lần, ở createGDI (trước message loop), không
// phải trong lúc xử lý message.
func (a *App) loadLogClass() string {
	if err := winapi.Msftedit.Load(); err != nil {
		a.logColored = false
		a.logToFile(ts() + " LOG: không nạp được msftedit.dll ⇒ dùng EDIT thuần (không có màu từng dòng)")
		return "EDIT"
	}
	a.logColored = true
	return "RICHEDIT50W"
}

// logFactory tạo MỘT control cho vùng LOG theo (lớp, style, id, font) và trả handle. P9-shell10: đường vào
// do createControls cấp (nó bind control vào BẢNG BỐ CỤC `a.place`) ⇒ vùng LOG cũng được sắp lại khi kéo
// dãn như mọi control khác, mà createLogView vẫn giữ trọn việc riêng của nó (chọn lớp, đường lui, nền tối).
type logFactory func(class string, style uintptr, id int, font uintptr) uintptr

// createLogView tạo vùng LOG (rich edit nếu có) và áp nền tối ấm + giới hạn văn bản.
func (a *App) createLogView(mk logFactory, id int, font uintptr) uintptr {
	class := a.loadLogClass()
	style := uintptr(winapi.ES_LEFT | winapi.ES_MULTILINE | winapi.ES_AUTOVSCROLL | winapi.ES_READONLY | winapi.WS_VSCROLL)
	hwnd := mk(class, style, id, font)
	if hwnd == 0 && class != "EDIT" {
		// Rich edit tạo hỏng (hiếm) ⇒ lùi về EDIT thuần, GHI RÕ, không để vùng log trắng trơn.
		a.logColored = false
		class = "EDIT"
		hwnd = mk(class, style, id, font)
	}
	if hwnd != 0 {
		// Nền vùng log = colLogBg (tối ấm) — rich edit tự vẽ nền, không hỏi WM_CTLCOLOR* như EDIT thuần.
		winapi.SendMessageW.Call(hwnd, winapi.EM_SETBKGNDCOLOR, 0, uintptr(colLogBg))
		winapi.SendMessageW.Call(hwnd, winapi.EM_EXLIMITTEXT, 0, 1<<20)
		a.logToFile(ts() + " LOG: vùng log dùng lớp " + class + " (màu từng dòng: " + boolVN(a.logColored) + ")")
	}
	return hwnd
}

// boolVN trả "có"/"không" cho log tiếng Việt (tránh in true/false lẫn trong câu tiếng Việt).
func boolVN(b bool) string {
	if b {
		return "có"
	}
	return "không"
}

// colorLogRange tô MÀU CHỮ cho một KHOẢNG ký tự [cpMin, cpMax) (cpMax = -1 ⇒ tới hết văn bản).
//
// Vì sao tô theo KHOẢNG thay vì đặt "định dạng ở điểm chèn": cách đặt-ở-điểm-chèn phụ thuộc hành vi riêng
// của từng bản rich edit và ĐÃ ĐO ĐƯỢC là không áp cho văn bản chèn bằng EM_REPLACESEL (màu đọc lại vẫn là
// 0x000000). Chọn khoảng rồi EM_SETCHARFORMAT(SCF_SELECTION) là đường tường minh, kiểm chứng được.
func (a *App) colorLogRange(hwnd uintptr, cpMin, cpMax int32, color uint32) {
	if hwnd == 0 || !a.logColored {
		return
	}
	var cf winapi.CHARFORMAT2W
	cf.CbSize = uint32(unsafe.Sizeof(cf))
	cf.DwMask = winapi.CFM_COLOR
	cf.CrTextColor = color
	cr := winapi.CHARRANGE{CpMin: cpMin, CpMax: cpMax}
	winapi.SendMessageW.Call(hwnd, winapi.EM_EXSETSEL, 0, winapi.Ptr(unsafe.Pointer(&cr)))
	winapi.SendMessageW.Call(hwnd, winapi.EM_SETCHARFORMAT, winapi.SCF_SELECTION,
		winapi.Ptr(unsafe.Pointer(&cf)))
}

// insertLogLine chèn MỘT dòng (đã tô màu theo phân loại ở theme.go) vào cuối vùng log:
// đo vị trí bắt đầu → chèn → tô màu ĐÚNG khoảng vừa chèn → đưa caret về cuối.
func (a *App) insertLogLine(hwnd uintptr, line string) {
	if hwnd == 0 {
		return
	}
	from := a.logTextEnd(hwnd) // đặt caret ở cuối + đọc chỉ số cuối ⇒ chỉ số BẮT ĐẦU của dòng sắp chèn
	winapi.SendMessageW.Call(hwnd, winapi.EM_REPLACESEL, 0,
		winapi.Ptr(unsafe.Pointer(winapi.UTF16(line+"\r\n"))))
	a.colorLogRange(hwnd, from, -1, logLineColor(line))
	winapi.SendMessageW.Call(hwnd, winapi.EM_SETSEL, ^uintptr(0), ^uintptr(0))
	winapi.SendMessageW.Call(hwnd, winapi.EM_SCROLLCARET, 0, 0)
}

// logCharColorFromEnd đọc LẠI màu chữ của `n` ký tự cuối trong vùng log (dùng cho TEST: chứng minh dòng
// thật sự được tô màu, không phải chỉ khai trong code).
func (a *App) logCharColorFromEnd(hwnd uintptr, n int) (uint32, bool) {
	if hwnd == 0 || !a.logColored || n <= 0 {
		return 0, false
	}
	from := a.logTextEnd(hwnd) - int32(n)
	if from < 0 {
		from = 0
	}
	cr := winapi.CHARRANGE{CpMin: from, CpMax: -1}
	winapi.SendMessageW.Call(hwnd, winapi.EM_EXSETSEL, 0, winapi.Ptr(unsafe.Pointer(&cr)))
	var cf winapi.CHARFORMAT2W
	cf.CbSize = uint32(unsafe.Sizeof(cf))
	r, _, _ := winapi.SendMessageW.Call(hwnd, winapi.EM_GETCHARFORMAT, winapi.SCF_SELECTION,
		winapi.Ptr(unsafe.Pointer(&cf)))
	// RichEdit phiên bản khác nhau trả 0/1 khác nhau cho lời gọi THÀNH CÔNG ⇒ "có đọc được" = trả khác 0
	// HOẶC crTextColor đã được điền (khác 0). Không thể hiện màu nào mà vẫn "ổn" — đó mới là lời khai suông.
	return cf.CrTextColor, r != 0 || cf.CrTextColor != 0
}

// logTextLen trả độ dài văn bản của vùng log (WM_GETTEXTLENGTH) — dùng cho LOG + test, KHÔNG dùng làm chỉ số
// ký tự khi tô màu (rich edit có mô hình ký tự riêng cho xuống dòng — xem logTextEnd).
func (a *App) logTextLen(hwnd uintptr) int {
	if hwnd == 0 {
		return 0
	}
	n, _, _ := winapi.SendMessageW.Call(hwnd, winapi.WM_GETTEXTLENGTH, 0, 0)
	return int(n)
}

// logTextEnd trả CHỈ SỐ KÝ TỰ cuối văn bản theo ĐÚNG mô hình của rich edit (EM_EXGETSEL sau khi đặt caret ở
// cuối) — đây mới là con số dùng được cho CHARRANGE, vì nó cùng thước đo với EM_EXSETSEL khi tô màu.
//
// Vì sao không dùng EM_GETTEXTLENGTHEX: nó trả 0 với "RICHEDIT50W" trên máy này (đã ĐO: class đúng là
// RICHEDIT50W, văn bản có thật 169 ký tự, mà lệnh vẫn trả 0) ⇒ nếu tin nó thì mọi dòng sẽ bị tô lệch.
func (a *App) logTextEnd(hwnd uintptr) int32 {
	if hwnd == 0 {
		return 0
	}
	winapi.SendMessageW.Call(hwnd, winapi.EM_SETSEL, ^uintptr(0), ^uintptr(0))
	var cr winapi.CHARRANGE
	winapi.SendMessageW.Call(hwnd, winapi.EM_EXGETSEL, 0, winapi.Ptr(unsafe.Pointer(&cr)))
	return cr.CpMax
}

// replaceLogText xoá vùng log rồi ghi lại toàn bộ `lines` (đường NÉN khi log vượt logKeepLines):
// đi qua đúng hàm chèn từng dòng ⇒ màu được giữ đúng sau khi nén.
func (a *App) replaceLogText(hwnd uintptr, lines []string) {
	if hwnd == 0 {
		return
	}
	winapi.SetWindowTextW.Call(hwnd, winapi.Ptr(unsafe.Pointer(winapi.UTF16(""))))
	for _, l := range lines {
		a.insertLogLine(hwnd, l)
	}
}

// joinTail trả `n` dòng cuối của một danh sách (helper thuần, không I/O).
func joinTail(lines []string, n int) []string {
	if n <= 0 || len(lines) <= n {
		return append([]string{}, lines...)
	}
	return append([]string{}, lines[len(lines)-n:]...)
}

// logTextPlain trả văn bản hiện có của vùng log (bỏ \r) — dùng cho TEST; KHÔNG dùng trên pump khi vùng log
// lớn (đây là bản sao toàn bộ văn bản).
func (a *App) logTextPlain(hwnd uintptr) string {
	return strings.ReplaceAll(a.getText(hwnd), "\r\n", "\n")
}
