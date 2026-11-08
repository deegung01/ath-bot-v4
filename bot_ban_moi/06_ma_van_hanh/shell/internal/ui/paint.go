package ui

// paint.go — (P9-shell8b · design Claude) TÔ MÀU + VẼ THẺ BO GÓC + VẼ NÚT cho hai cửa sổ, dùng token ở
// `theme.go` (bảng sáng đã duyệt trong build/p9/_figma_launcher_claude.png).
//
// VÌ SAO TÁCH RIÊNG: `ui.go` và `settings.go` mỗi file đã hơn 1000 dòng; phần "đổ màu theo theme" là một
// khối thuần tuý (không đọc đĩa, không mạng, không mutex) nên để một chỗ cho cả hai cửa sổ, tránh hai bản
// sao chép lệch nhau — đúng lỗi tinh thần "theme phải là MỘT nguồn sự thật".
//
// LUẬT CHI PHÍ (bắt buộc — brief mục 2 + pumpGuard):
//   - MỌI cọ (brush) + BÚT (pen) + font + con trỏ được tạo MỘT LẦN ở `createGDI()` (CreateWindow), trước
//     message loop. Trong lúc xử lý message CHỈ được LẤY TỪ CACHE (`a.brush`, `a.pen`). Tạo GDI object
//     trong mỗi WM_PAINT / WM_CTLCOLOR / WM_DRAWITEM nghĩa là mỗi lần vẽ lại sinh một handle mới trên
//     luồng pump — đúng loại lỗi mà pumpGuard và các test `brushMisses/penMisses = 0` sinh ra để bắt.
//     (P9-shell8b thêm BÚT vì thẻ/nút BO GÓC phải vẽ bằng RoundRect: RoundRect vẽ bằng BÚT+CỌ đang chọn
//     trong DC chứ không nhận màu — nên bút cũng phải có cache y như cọ.)
//   - Không mutex, không log, không wake ở đây (có test tĩnh lock_test.go cấm log/wake dưới khoá; ở đây
//     còn không có khoá nào để mà cầm).

import (
	"fmt"
	"strconv"
	"unsafe"

	"athshell/internal/winapi"
)

// ctlRole là VAI TRÒ của một control con với bảng màu. Gán NGAY SAU khi tạo control (`a.role(...)`) —
// nhờ vậy `WM_CTLCOLOR*` chỉ cần tra bản đồ theo HWND, không phải đoán theo class/id (đoán là nguồn gốc
// của những ô xám lệch tông).
//
// P9-shell8b: mỗi vai trò gắn với ĐÚNG một NỀN (nền cửa sổ kem, nền THẺ trắng, hay nền LOG tối) và trả về
// cọ nền TƯƠNG ỨNG ở chế độ OPAQUE. Vì sao phải OPAQUE chứ không trong suốt: cửa sổ có WS_CLIPCHILDREN
// (cha KHÔNG vẽ dưới control con — nhờ đó thẻ bo góc không bị chồng), nên nếu control để nền trong suốt thì
// vùng của nó sẽ không được tô ⇒ thấy vệt cũ. OPAQUE + SetBkColor đúng nền ⇒ khối liền màu, không vệt.
type ctlRole int

const (
	roleText      ctlRole = iota // chữ thường trên NỀN CỬA SỔ (kem)
	roleMutedCtl                 // nhãn/chữ phụ trên nền cửa sổ — colTextMuted
	roleValue                    // giá trị trạng thái trên nền cửa sổ — colText
	roleTitle                    // TIÊU ĐỀ NHÓM trên nền cửa sổ — terracotta, KHÔNG nền riêng
	roleTitleCard                // TIÊU ĐỀ NHÓM nằm TRONG THẺ trắng — terracotta trên colCard
	roleLabelCard                // nhãn ("MODE", "EQUITY"…) TRONG THẺ — colTextMuted trên colCard
	roleValueCard                // giá trị TRONG THẺ — colText trên colCard
	roleNoteCard                 // dòng nhắc/lỗi TRONG THẺ — colTerraDeep trên colCard
	roleInput                    // ô nhập/combo — nền colCard + chữ colText
	roleLog                      // vùng LOG/checklist — nền colLogBg tối ấm + chữ colLogText
	roleLogTitle                 // tiêu đề vùng LOG (nằm TRONG thẻ tối) — terracotta trên colLogBg
	roleLed                      // đèn trạng thái — ô màu đặc (chấm tròn)
)

// btnStyle là KIỂU nút owner-draw (màu do vỏ vẽ, không để Windows vẽ khối xám hệ thống).
type btnStyle int

const (
	// btnDefault — NÚT PHỤ: nền trắng + viền mềm colCardEdge + chữ colText (Figma: "Mở dashboard", "Làm mới").
	btnDefault btnStyle = iota
	// btnPrimary — NÚT CHÍNH: nền terracotta #D97757 + chữ trắng (Figma: "Chạy bot"). Vẽ bằng owner-draw
	// để có NỀN TERRACOTTA (nút BS_PUSHBUTTON luôn bị Windows vẽ xám).
	btnPrimary
	// btnDanger — NÚT VIỀN TERRACOTTA ĐẬM: nền trắng + viền + chữ colTerraDeep (Figma: "Dừng bot",
	// "Thoát (tắt cả hai)"). Giữ tên `btnDanger` để màn Cài đặt (đang dùng nó cho thao tác nguy hiểm)
	// tự nhận đúng tông nhấn mạnh của thiết kế mới.
	btnDanger
	// btnLed — không phải nút: đây là ĐÈN TRẠNG THÁI vẽ bằng owner-draw (STATIC không tự bo tròn được, mà
	// ảnh Figma là CHẤM TRÒN). Bấm vào đèn không làm gì; màu lấy từ `a.ledColorNow()`.
	btnLed
)

// ODT_BUTTON (comctl32): control gửi WM_DRAWITEM là một nút.
const odtButton = 4

// createGDI tạo MỘT LẦN toàn bộ tài nguyên GDI dùng chung: 3 font + cọ cho mọi token + bút cho mọi token
// + con trỏ chuột. Gọi ở CreateWindow, TRƯỚC message loop ⇒ không phải I/O GDI trên luồng pump.
func (a *App) createGDI() {
	a.font = createFont(fontBodyH, winapi.FW_NORMAL, faceBody)
	a.fontCreates.Add(1)
	a.fontBold = createFont(fontTitleH, winapi.FW_SEMIBOLD, faceTitle)
	a.fontCreates.Add(1)
	a.monoF = monoFace()
	a.fontMono = createFont(fontMonoH, winapi.FW_NORMAL, a.monoF)
	a.fontCreates.Add(1)

	a.brushCache = make(map[uint32]uintptr, len(themeTokens)+8)
	a.penCache = make(map[uint32]uintptr, len(themeTokens)+8)
	// Tạo cọ + bút cho MỌI token màu ⇒ không còn đường nào phải tạo GDI object lúc vẽ.
	for _, tok := range themeTokens {
		a.brushCache[tok.Cref] = createSolidBrush(tok.Cref)
		a.penCache[tok.Cref] = createPen(tok.Cref)
	}
	// Nền cửa sổ = colBg (kem ấm — không còn màu hệ thống).
	a.brushWindow = a.brush(colBg)
	a.nullPen = stockObject(winapi.NULL_PEN)
	a.cursorArrow = loadArrowCursor()
	a.logStartupTheme()
}

func createSolidBrush(color uint32) uintptr {
	b, _, _ := winapi.CreateSolidBrush.Call(uintptr(color))
	return b
}

// createPen tạo bút 1 px màu `color` (viền thẻ/nút bo góc). Tạo MỘT LẦN trong createGDI.
func createPen(color uint32) uintptr {
	p, _, _ := winapi.CreatePen.Call(winapi.PS_SOLID, cardBorder, uintptr(color))
	if p == 0 {
		p, _, _ = winapi.GetStockObject.Call(winapi.NULL_PEN)
	}
	return p
}

// stockObject lấy vật thể GDI có sẵn (NULL_PEN/NULL_BRUSH) — không cần giải phóng.
func stockObject(id uintptr) uintptr {
	o, _, _ := winapi.GetStockObject.Call(id)
	return o
}

// loadArrowCursor nạp IDC_ARROW MỘT LẦN (0 = IDC_ARROW cũng phải nạp, không dùng hằng số giả).
func loadArrowCursor() uintptr {
	cur, _, _ := winapi.LoadCursorW.Call(0, 32512) // 32512 = IDC_ARROW
	return cur
}

// brush trả cọ của một màu token. THIẾU trong cache ⇒ tạo bù (có đếm + log) — nhưng theo thiết kế
// `createGDI` đã tạo đủ, nên `brushMisses` phải LUÔN bằng 0 trong bản chạy thật (test khẳng định).
func (a *App) brush(color uint32) uintptr {
	if a.brushCache == nil {
		a.brushCache = map[uint32]uintptr{}
	}
	if b, ok := a.brushCache[color]; ok {
		return b
	}
	b := createSolidBrush(color)
	a.brushCache[color] = b
	a.brushMisses.Add(1)
	return b
}

// pen trả BÚT 1 px của một màu token (viền bo góc). Cùng luật với `brush`: tạo đủ ở createGDI, lúc vẽ chỉ đọc.
func (a *App) pen(color uint32) uintptr {
	if a.penCache == nil {
		a.penCache = map[uint32]uintptr{}
	}
	if p, ok := a.penCache[color]; ok {
		return p
	}
	p := createPen(color)
	a.penCache[color] = p
	a.penMisses.Add(1)
	return p
}

// brushMisses/penMisses: số lần phải tạo GDI object NGOÀI `createGDI` (đo được; log lúc thoát cũng như test).
func (a *App) brushMissCount() int32 { return a.brushMisses.Load() }
func (a *App) penMissCount() int32   { return a.penMisses.Load() }

// role gán vai trò màu cho control vừa tạo (trả lại chính hwnd để dùng ngay trong biểu thức tạo).
func (a *App) role(hwnd uintptr, r ctlRole) uintptr {
	if hwnd != 0 {
		if a.roles == nil {
			a.roles = map[uintptr]ctlRole{}
		}
		a.roles[hwnd] = r
	}
	return hwnd
}

// btnKind gán KIỂU owner-draw cho nút vừa tạo.
func (a *App) btnKind(hwnd uintptr, k btnStyle) uintptr {
	if hwnd != 0 {
		if a.btnKinds == nil {
			a.btnKinds = map[uintptr]btnStyle{}
		}
		a.btnKinds[hwnd] = k
	}
	return hwnd
}

// roleOf trả vai trò màu của control (mặc định = roleText).
func (a *App) roleOf(hwnd uintptr) ctlRole {
	if r, ok := a.roles[hwnd]; ok {
		return r
	}
	return roleText
}

// ctlColor quyết định (màu chữ, nền, chế độ nền) cho MỘT control và trả cọ nền — thân chung của
// WM_CTLCOLORSTATIC/EDIT/BTN/LISTBOX của CẢ HAI cửa sổ.
//
// Vì sao phải có (ảnh chụp thật của chủ dự án: "cửa sổ trắng, font hệ thống, nút xám" — và ở shell8b là
// "mọi thứ phải theo ảnh Figma"): Windows vẽ STATIC/EDIT bằng màu hệ thống trừ khi CHA trả lời
// WM_CTLCOLOR*. Không trả lời ⇒ nền trắng/xám giữa cửa sổ kem, lệch cả tông lẫn tông chữ.
func (a *App) ctlColor(hdc, ctrl uintptr) uintptr {
	if hdc == 0 {
		return a.brushWindow
	}
	if ctrl == a.led {
		// ĐÈN = CHẤM TRÒN màu đặc: trả cọ màu đèn (ô STATIC được bo tròn ở paintLed — xem ui.go).
		// Kỹ thuật đã kiểm chứng từ shell4: SetTextColor trên DC của STATIC KHÔNG hiện ra trong ảnh chụp
		// thật, còn cọ nền thì Windows luôn dùng đúng.
		winapi.SetBkMode.Call(hdc, winapi.TRANSPARENT)
		return a.brush(a.ledColorNow())
	}
	fg, bg := colText, colBg
	switch a.roleOf(ctrl) {
	case roleTitle, roleTitleCard:
		// Tiêu đề nhóm: CHỮ TERRACOTTA (#D97757) + nền đúng khối chứa nó (kem hoặc thẻ trắng).
		fg, bg = colTerracotta, colCard
		if a.roleOf(ctrl) == roleTitle {
			bg = colBg
		}
	case roleMutedCtl:
		fg, bg = colTextMuted, colBg
	case roleLabelCard:
		fg, bg = colTextMuted, colCard
	case roleValue:
		fg, bg = colText, colBg
	case roleValueCard:
		fg, bg = colText, colCard
	case roleNoteCard:
		fg, bg = colTerraDeep, colCard
	case roleInput:
		// (P9-shell11 · V2) Ô NHẬP/combo = NỀN FIELD CỦA THIẾT KẾ (kem #F0EEE5) + chữ mực nâu #3D3929 —
		// không còn colCard (trắng tinh) kèm viền lõm 3D của hệ thống. Đây là CÙNG một đường màu cho cả
		// hai cửa sổ (`ctlColor` là thân chung, xem shell10_test) nên màn Cài đặt và cửa sổ chính không
		// thể lệch tông nhau nữa. ĐO: colFieldInk trên colField = 9.95:1 (theme_test khẳng định lại).
		fg, bg = colFieldInk, colField
	case roleLog:
		fg, bg = colLogText, colLogBg
	case roleLogTitle:
		fg, bg = colTerracotta, colLogBg
	case roleLed, roleText:
		fg, bg = colText, colBg
	}
	winapi.SetTextColor.Call(hdc, uintptr(fg))
	winapi.SetBkColor.Call(hdc, uintptr(bg))
	// OPAQUE với ĐÚNG nền của khối chứa control: cửa sổ có WS_CLIPCHILDREN (cha không vẽ dưới con) nên
	// vùng của control phải tự tô kín — nền chữ và cọ trả về PHẢI khớp nhau (không thì thấy viền lạ).
	winapi.SetBkMode.Call(hdc, winapi.OPAQUE)
	return a.brush(bg)
}

// roundRect vẽ một hình chữ nhật BO GÓC bằng bút + cọ ĐANG CHỌN trong DC (token, không tạo GDI object).
// edge = 0 ⇒ KHÔNG viền (chọn NULL_PEN) — dùng cho đèn/thẻ không viền.
func (a *App) roundRect(hdc uintptr, rc winapi.RECT, radius int, fill, edge uint32) {
	oldBr, _, _ := winapi.SelectObject.Call(hdc, a.brush(fill))
	pen := a.nullPen
	if edge != 0 {
		pen = a.pen(edge)
	}
	oldPen, _, _ := winapi.SelectObject.Call(hdc, pen)
	winapi.RoundRect.Call(hdc,
		uintptr(int(rc.Left)), uintptr(int(rc.Top)), uintptr(int(rc.Right)), uintptr(int(rc.Bottom)),
		uintptr(2*radius), uintptr(2*radius))
	winapi.SelectObject.Call(hdc, oldBr)
	winapi.SelectObject.Call(hdc, oldPen)
}

// paintCards vẽ TOÀN BỘ THẺ của cửa sổ chính (gọi từ WM_PAINT, sau BeginPaint). Mỗi thẻ = hình chữ nhật
// bo 10 px: nền trắng + viền #E5E2D9 (thẻ LOG: nền #262624 + viền tối hơn). Không tạo GDI object.
func (a *App) paintCards(hdc uintptr) {
	if hdc == 0 {
		return
	}
	for _, c := range a.cards {
		if c.Dark {
			a.roundRect(hdc, c.Rect, radiusCard, colLogBg, colLogEdge)
			continue
		}
		a.roundRect(hdc, c.Rect, radiusCard, colCard, colCardEdge)
	}
}

// paintContent vẽ TOÀN BỘ nội dung mà VỎ tự vẽ vào một HDC bất kỳ: NỀN (colBg) + 5 THẺ bo góc.
//
// ĐÂY LÀ THÂN CHUNG của hai đường (P9-shell11 · V1):
//
//	· WM_PAINT        — Windows báo "vùng này bẩn", HDC đến từ BeginPaint/EndPaint (vẽ lên màn hình).
//	· WM_PRINTCLIENT  — Windows (hoặc caller) đưa HDC của CHÍNH NÓ và hỏi "vẽ nội dung vào đây" — đây là
//	  đường Windows dùng để giữ/chụp nội dung khi cửa sổ đang bị dời (vòng lặp kéo thanh tiêu đề), khi
//	  dựng ảnh thu nhỏ trên taskbar (Aero Peek), hay khi chạy hoạt ảnh thu/phóng.
//
// VÌ SAO PHẢI LÀ MỘT HÀM: trước shell11 vỏ chỉ có WM_PAINT ⇒ mỗi lần Windows hỏi qua WM_PRINTCLIENT thì
// KHÔNG ai trả lời, nên mọi khung hình do Windows dựng lại đều TRỐNG (chủ dự án thấy đúng hiện tượng:
// kéo cửa sổ mất nội dung tới lúc thả chuột). Hai bản vẽ song song (một cho WM_PAINT, một cho
// WM_PRINTCLIENT) là cách chắc chắn nhất để chúng lệch nhau; ở đây chỉ có MỘT.
//
// KHÔNG gọi Win32 tạo GDI object (mọi cọ/bút đã ở cache từ createGDI) ⇒ đo được < 1 ms cho cả nội dung.
//
// KHÔNG forward WM_PRINTCLIENT sang control con (đã cân nhắc, có lý do):
//
//	· con có lớp riêng và tự trả lời WM_PRINTCLIENT/WM_PRINT của chính nó; DefWindowProc chỉ gửi tiếp cho
//	  con khi caller yêu cầu PRF_CHILDREN (đúng đường Windows dùng) ⇒ vỏ không cần làm hộ;
//	· forward từ trong handler sẽ thêm ~28 SendMessage đồng bộ trên luồng PUMP cho MỖI lượt chụp, và mở
//	  đường tái nhập (WM_PRINTCLIENT của con có thể hỏi lại cha) — hai thứ đều đúng loại rủi ro mà
//	  pumpGuard sinh ra để bắt.
func (a *App) paintContent(hdc uintptr) {
	if hdc == 0 || a.hwnd == 0 {
		return
	}
	winapi.FillClientRect(hdc, a.hwnd, a.brush(colBg))
	a.paintCards(hdc)
}

// paintWindow xử lý WM_PAINT của cửa sổ chính: BeginPaint → paintContent → EndPaint.
// KHÔNG tạo GDI object (mọi cọ/bút đã ở cache), không đọc đĩa/mạng ⇒ rẻ và không làm pump đứng.
func (a *App) paintWindow() {
	if a.hwnd == 0 {
		return
	}
	var ps winapi.PAINTSTRUCT
	hdc := a.callProc(winapi.BeginPaint, callBeginPaint, a.hwnd, winapi.Ptr(unsafe.Pointer(&ps)))
	if hdc == 0 {
		return
	}
	a.paintContent(hdc)
	a.callProc(winapi.EndPaint, callEndPaint, a.hwnd, winapi.Ptr(unsafe.Pointer(&ps)))
}

// printClient trả lời WM_PRINTCLIENT của cửa sổ chính (wparam = HDC do Windows/caller cấp):
// KHÔNG BeginPaint (HDC đã có sẵn và không thuộc hàng đợi vẽ của cửa sổ) — chỉ vẽ nội dung rồi xong.
// Dùng CHUNG paintContent với WM_PAINT ⇒ hai đường không thể lệch nhau (xem chú thích ở paintContent).
func (a *App) printClient(hdc uintptr) {
	a.paintContent(hdc)
}

// printClientBackground trả lời WM_PRINTCLIENT cho cửa sổ mà phần VỎ tự vẽ CHỈ LÀ NỀN (màn Cài đặt:
// toàn bộ "nội dung" của nó là các control con — ô nhập/nút/checklist — và con tự vẽ chính nó).
//
// Vì sao vẫn phải trả lời: nếu để message rơi xuống DefWindowProc, khung hình vỏ dựng lại sẽ lấy nền từ
// cọ LỚP — mà lớp đã để NULL (xem settings.create) ⇒ khung hình nhận nền RÁC/đen. Trả lời bằng đúng cọ
// colBg giữ cho ảnh chụp/thu nhỏ của màn Cài đặt có nền kem của thiết kế; control con được caller lấy
// thêm qua PRF_CHILDREN (DefWindowProc tự gửi WM_PRINT cho từng con), đúng đường Windows dùng.
func (a *App) printClientBackground(hdc, hwnd uintptr) {
	if hdc == 0 || hwnd == 0 {
		return
	}
	winapi.FillClientRect(hdc, hwnd, a.brush(colBg))
}

// paintLed vẽ chấm tròn của đèn trạng thái (thay cho ô chữ nhật của bản cũ): bo tròn bán kính = nửa cạnh.
func (a *App) paintLed(hdc, hwnd uintptr) {
	if hdc == 0 || hwnd == 0 {
		return
	}
	var rc winapi.RECT
	winapi.GetClientRect.Call(hwnd, winapi.Ptr(unsafe.Pointer(&rc)))
	if rc.Right <= rc.Left || rc.Bottom <= rc.Top {
		return
	}
	r := int(rc.Right-rc.Left) / 2
	a.roundRect(hdc, rc, r, a.ledColorNow(), 0)
}

// drawItem vẽ nút owner-draw (BS_OWNERDRAW ⇒ cha nhận WM_DRAWITEM với lparam = *DRAWITEMSTRUCT).
//
// Vì sao cần: nút BS_PUSHBUTTON do Windows vẽ bằng màu hệ thống — đúng lời chê "nút xám" của chủ dự án.
// Ở đây tự tô bằng token theo ảnh Figma: nút chính = terracotta + chữ trắng, nút phụ = trắng + viền mềm,
// nút nhấn mạnh = trắng + viền/chữ terracotta đậm; TẤT CẢ bo 8 px (RoundRect).
// lparam là con trỏ DRAWITEMSTRUCT do Windows cấp (đã là unsafe.Pointer từ đầu — KHÔNG đổi uintptr→
// unsafe.Pointer ở đây: go vet cờ "possible misuse of unsafe.Pointer", và bản thân phép đổi đó cũng dễ
// mất an toàn nếu con trỏ tới từ nguồn khác; xem chú thích ở wndProc).
func (a *App) drawItem(lparam unsafe.Pointer) {
	if lparam == nil {
		return
	}
	di := (*winapi.DRAWITEMSTRUCT)(lparam)
	if di.CtlType != odtButton {
		return
	}
	kind := a.btnKinds[di.HwndItem]
	if kind == btnLed {
		// ĐÈN: chấm tròn màu đặc, KHÔNG viền, không chữ — bỏ qua mọi trạng thái (đèn không bấm được).
		a.paintLed(di.HDC, di.HwndItem)
		return
	}
	disabled := di.ItemState&winapi.ODS_DISABLED != 0
	pressed := di.ItemState&winapi.ODS_SELECTED != 0

	bg, fg, border := colCard, colText, colCardEdge
	switch {
	case disabled:
		// Nút bị tắt: nền chìm nhẹ + chữ mờ — vẫn ĐỌC được là nút, nhưng không tranh chấp với nút bấm được.
		bg, fg, border = colBtnPress, colTextMuted, colCardEdge
	case kind == btnPrimary:
		bg, fg, border = colTerracotta, colOnTerra, colTerracotta
		if pressed {
			bg, border = colTerraDeep, colTerraDeep // bấm: đậm hơn để thấy NGAY (không đổi cỡ ⇒ không nhảy layout)
		}
	case kind == btnDanger:
		bg, fg, border = colCard, colTerraDeep, colTerraDeep
		if pressed {
			bg = colBtnPress
		}
	default:
		if pressed {
			bg = colBtnPress
		}
	}
	rc := di.RcItem
	a.roundRect(di.HDC, rc, radiusBtn, bg, border)
	if pressed || di.ItemState&winapi.ODS_FOCUS != 0 {
		// Viền trong 1 px = dấu "đang có focus / vừa bấm" (a11y: focus phải NHÌN THẤY).
		inner := winapi.RECT{Left: rc.Left + 2, Top: rc.Top + 2, Right: rc.Right - 2, Bottom: rc.Bottom - 2}
		a.roundRect(di.HDC, inner, radiusBtn-2, bg, colRing)
	}
	old, _, _ := winapi.SelectObject.Call(di.HDC, a.font)
	winapi.SetTextColor.Call(di.HDC, uintptr(fg))
	winapi.SetBkMode.Call(di.HDC, winapi.TRANSPARENT)
	text := a.getText(di.HwndItem)
	winapi.DrawTextW.Call(di.HDC,
		winapi.Ptr(unsafe.Pointer(winapi.UTF16(text))),
		^uintptr(0), // -1: chuỗi kết thúc NUL
		winapi.Ptr(unsafe.Pointer(&rc)),
		winapi.DT_CENTER|winapi.DT_VCENTER|winapi.DT_SINGLELINE|winapi.DT_NOPREFIX)
	winapi.SelectObject.Call(di.HDC, old)
}

// applyTitleBar bật chế độ tiêu đề tối qua DWM (DWMWA_USE_IMMERSIVE_DARK_MODE).
func (a *App) applyTitleBar(hwnd uintptr) {
	if hwnd == 0 {
		return
	}
	on := uint32(1)
	for _, attr := range []uintptr{winapi.DWMWA_USE_IMMERSIVE_DARK_MODE, winapi.DWMWA_USE_IMMERSIVE_DARK_MODE_OLD} {
		r := a.callProc(winapi.DwmSetWindowAttribute, callDwmSetWindowAttribute,
			hwnd, attr, winapi.Ptr(unsafe.Pointer(&on)), unsafe.Sizeof(on))
		if r == 0 { // S_OK ⇒ đã áp
			a.darkTitleOK.Store(true)
			a.logToFile(fmt.Sprintf("%s theme: thanh tiêu đề dùng chế độ TỐI (DWM Dark Mode) cho hwnd=%d (attr=%d=1)", ts(), hwnd, attr))
			return
		}
	}
	// Cả hai mã hỏng (Windows quá cũ / không có DWM): KHÔNG phải lỗi chặn — cửa sổ giữ tiêu đề hệ thống.
	a.logToFile(fmt.Sprintf("%s CẢNH BÁO: không đặt được chế độ thanh tiêu đề cho hwnd=%d (đã thử cả %d và %d)",
		ts(), hwnd, winapi.DWMWA_USE_IMMERSIVE_DARK_MODE, winapi.DWMWA_USE_IMMERSIVE_DARK_MODE_OLD))
}

// logStartupTheme ghi ra log những gì theme ĐÃ CHỌN (font nào thật sự có trên máy, bao nhiêu cọ/bút) — để
// lần sau đọc log là biết ngay, không phải đoán.
func (a *App) logStartupTheme() {
	a.logToFile(ts() + " theme: font chữ=" + faceBody + " tiêu đề=" + faceTitle +
		" LOG=" + a.monoF + " · cọ tạo sẵn=" + strconv.Itoa(len(a.brushCache)) +
		" · bút tạo sẵn=" + strconv.Itoa(len(a.penCache)) +
		" · nền cửa sổ=colBg #0E1117 · thẻ=colCard #161B22 bo " + strconv.Itoa(radiusCard) + "px")
}
