package ui

// layout.go — P9-shell10: BỐ CỤC = HÀM THUẦN, ĐẶT LẠI CONTROL KHI CỬA SỔ ĐỔI KÍCH THƯỚC.
//
// VÌ SAO TÁCH RIÊNG (brief VIỆC L2: "tách hàm layout từ code tạo control hiện có"):
//   · `createControls` (cửa sổ chính) và `create` (màn cài đặt) trước đây VỪA tạo control VỪA tự cộng `y`
//     tại chỗ ⇒ bố cục chỉ tồn tại MỘT LẦN lúc tạo, không có cách nào sắp lại khi cửa sổ đổi kích thước
//     (đó chính là "không kéo dãn được" / co là vỡ).
//   · Nay hình học nằm trong hai hàm THUẦN (`computeMainGeom`, `computeSettingsGeom`): không gọi Win32,
//     không đụng đĩa ⇒ test được bằng số (kể cả "resize ảo") mà không cần cửa sổ thật.
//   · Lúc tạo control: bảng hình học là NGUỒN SỰ THẬT (toạ độ tạo = toạ độ trong bảng) và mỗi control được
//     ghi vào `place` (khoá hình học → hwnd). Lúc WM_SIZE chỉ cần tính lại bảng rồi MoveWindow — KHÔNG tạo
//     lại control (tạo lại là mất nội dung ô nhập + hàng chục handle mỗi nhịp kéo chuột).
//
// LUẬT CHI PHÍ: `layoutControls` chỉ gọi SetWindowPos (rẻ) và CHỈ ĐỌC cọ/bút đã tạo sẵn (không GDI object,
// không đọc đĩa) — cùng luật với paint.go. Log của đường kéo dãn bị GIỚI HẠN nhịp (logLayout) vì WM_SIZE
// bắn hàng trăm lần mỗi lượt kéo; ghi log mỗi message là I/O đĩa trên luồng pump.

import (
	"fmt"
	"time"
	"unsafe"

	"athshell/internal/settings"
	"athshell/internal/winapi"
)

// place gắn một control với KHOÁ hình học của nó (khoá do computeMainGeom/computeSettingsGeom sinh ra).
// Nhờ vậy cùng một hàm bố cục phục vụ cả lúc tạo (toạ độ tạo) lẫn lúc resize (MoveWindow).
type place struct {
	key  string
	hwnd uintptr
}

// moveChild đặt lại vị trí/kích thước một control con: KHÔNG đổi thứ tự Z, KHÔNG cướp focus, KHÔNG đánh
// thức cửa sổ (kéo dãn không được làm nhảy focus khỏi ô người dùng đang gõ).
func moveChild(hwnd uintptr, rc winapi.RECT) {
	if hwnd == 0 {
		return
	}
	winapi.SetWindowPos.Call(hwnd, 0,
		uintptr(int(rc.Left)), uintptr(int(rc.Top)),
		uintptr(int(rc.Right-rc.Left)), uintptr(int(rc.Bottom-rc.Top)),
		winapi.SWP_NOZORDER|winapi.SWP_NOACTIVATE)
}

// ---------- KÍCH THƯỚC / VỊ TRÍ CỬA SỔ THEO VÙNG LÀM VIỆC (VIỆC L1) ----------

// windowSizeForClient đổi VÙNG KHÁCH mong muốn → kích thước CỬA SỔ thật (kể cả tiêu đề + viền theo style).
func windowSizeForClient(clientW, clientH int, style uintptr) (int, int) {
	wr := winapi.RECT{Right: int32(clientW), Bottom: int32(clientH)}
	winapi.AdjustWindowRectEx.Call(winapi.Ptr(unsafe.Pointer(&wr)), style, 0, 0)
	w, h := int(wr.Right-wr.Left), int(wr.Bottom-wr.Top)
	if w <= 0 {
		w = clientW
	}
	if h <= 0 {
		h = clientH
	}
	return w, h
}

// capSizeToWorkArea CAP kích thước cửa sổ theo vùng làm việc: giữ nguyên lề `marginX/marginY` (chỗ để người
// dùng còn thấy viền và kéo được) — hàm THUẦN nên test được với vùng làm việc giả (VIỆC L5c).
//
// Vì sao có lề chứ không phải "vừa khít": cửa sổ cao ĐÚNG bằng vùng làm việc thì thanh tiêu đề nằm sát mép
// trên và đáy chạm taskbar — vẫn đúng nhưng khó chịu; lề 60 dọc / 40 ngang là mức đã dùng ở brief.
func capSizeToWorkArea(winW, winH, workW, workH, marginX, marginY int) (int, int) {
	maxW, maxH := workW-marginX, workH-marginY
	if maxW < 200 { // màn hình dị thường: đừng cap về kích thước vô lý
		maxW = workW
	}
	if maxH < 200 {
		maxH = workH
	}
	if winW > maxW {
		winW = maxW
	}
	if winH > maxH {
		winH = maxH
	}
	if winW < 1 {
		winW = 1
	}
	if winH < 1 {
		winH = 1
	}
	return winW, winH
}

// clampPosToWorkArea kéo vị trí cửa sổ vào TRONG vùng làm việc. Vì sao cần: màn cài đặt đặt tại
// `x = mép phải - rộng - 40` rồi CreateWindowExW cộng thêm 60 ⇒ toạ độ thật vượt mép phải (ĐÃ ĐO:
// rect=(594,30)-(1386,782) trên màn 1366 px ⇒ mất 20 px bên phải). Hàm THUẦN theo `work`.
func clampPosToWorkArea(x, y, winW, winH int, work winapi.RECT) (int, int) {
	minX, minY := int(work.Left), int(work.Top)
	maxX, maxY := int(work.Right)-winW, int(work.Bottom)-winH
	if maxX < minX {
		maxX = minX
	}
	if maxY < minY {
		maxY = minY
	}
	if x < minX {
		x = minX
	}
	if x > maxX {
		x = maxX
	}
	if y < minY {
		y = minY
	}
	if y > maxY {
		y = maxY
	}
	return x, y
}

// ---------- CỬA SỔ CHÍNH ----------

// mainStyleBits là style của cửa sổ chính — MỘT nguồn cho cả CreateWindowExW lẫn AdjustWindowRectEx
// (tính kích thước/threshold min). VIỆC L2: WS_THICKFRAME (kéo dãn bằng viền — DefWindowProc lo);
// VIỆC L3: WS_MAXIMIZEBOX (nút phóng to). WS_CLIPCHILDREN (P9-shell8b): cha KHÔNG vẽ đè control con.
func mainStyleBits() uintptr {
	return uintptr(winapi.WS_OVERLAPPED | winapi.WS_CAPTION | winapi.WS_SYSMENU |
		winapi.WS_MINIMIZEBOX | winapi.WS_MAXIMIZEBOX | winapi.WS_THICKFRAME | winapi.WS_CLIPCHILDREN)
}

// mainStatusKeys là 6 dòng nhãn/giá trị của thẻ TRẠNG THÁI (thứ tự hiển thị; khoá hình học dựa vào tên này).
var mainStatusKeys = []string{"BOT", "MODE", "TIER", "EQUITY", "VỐN", "DASHBOARD"}

// mainMetrics là bộ số đo dọc của bố cục cửa sổ chính. HAI mức:
//
//	· design  — đúng ảnh Figma đã duyệt (dùng khi vùng khách đủ cao);
//	· compact — bản thu gọn (VIỆC L1): màn hình 1366×768 có vùng làm việc chỉ 738 px ⇒ cửa sổ bị cap còn
//	  ~678 px (vùng khách ~647) trong khi bố cục design cần 732 px mới đủ vùng LOG tối thiểu 80 px. Không
//	  thu gọn thì thẻ LOG (và cả thẻ NÂNG CAO) tràn ra ngoài vùng khách — đúng loại "cắt đáy" đã gặp.
type mainMetrics struct {
	topMargin, bottomMargin, gapCards, cardPadTop, cardPadBot int
	groupTitleH, rowH, headerH, btnH, btnGapX, logMin         int
}

var (
	mainMetricsDesign = mainMetrics{topMargin: 10, bottomMargin: 10, gapCards: 8, cardPadTop: 12, cardPadBot: 14,
		groupTitleH: 20, rowH: 22, headerH: 38, btnH: 40, btnGapX: 10, logMin: 80}
	mainMetricsCompact = mainMetrics{topMargin: 8, bottomMargin: 8, gapCards: 6, cardPadTop: 8, cardPadBot: 8,
		groupTitleH: 18, rowH: 20, headerH: 38, btnH: 40, btnGapX: 8, logMin: 56}
)

// mainGeom là kết quả hình học của cửa sổ chính (THUẦN — không đụng Win32).
type mainGeom struct {
	W, H      int
	compact   bool // đã dùng bộ số thu gọn chưa
	cards     []cardRect
	rects     map[string]winapi.RECT
	logH      int  // chiều cao vùng LOG theo kích thước này
	needH     int  // vùng khách CAO TỐI THIỂU để vùng LOG đạt mức tối thiểu (dùng cho WM_GETMINMAXINFO)
	overflow  bool // vùng khách thấp hơn needH ⇒ bố cục phải chấp nhận tràn (đã log rõ)
	logTopY   int
	cardCount int
}

// computeMainGeomWith tính bố cục cửa sổ chính theo bộ số `m` cho vùng khách w×h (hàm THUẦN).
func computeMainGeomWith(m mainMetrics, w, h int) mainGeom {
	g := mainGeom{W: w, H: h, rects: make(map[string]winapi.RECT, 32)}
	put := func(key string, x, y, cw, ch int) {
		g.rects[key] = winapi.RECT{Left: int32(x), Top: int32(y), Right: int32(x + cw), Bottom: int32(y + ch)}
	}
	cardW := w - cardMarginX*2
	if cardW < 120 {
		cardW = 120 // cửa sổ bị co dưới mức tối thiểu: giữ bố cục dương, không sinh toạ độ âm
	}
	innerX := cardMarginX + cardPadX
	innerW := cardW - 2*cardPadX
	if innerW < 80 {
		innerW = 80
	}
	y := m.topMargin

	// ---- ĐẦU CỬA SỔ: đèn + tiêu đề + phụ đề ----
	put("led", cardMarginX+2, y+6, ledSize, ledSize)
	put("head.title", innerX, y, innerW, 20)
	put("head.sub", innerX, y+19, innerW, 18)
	y += m.headerH + m.gapCards

	// ---- THẺ 1: TRẠNG THÁI (6 cặp nhãn/giá trị + dòng nhắc) ----
	cardTop := y
	put("c1.title", innerX, y+m.cardPadTop, innerW, m.groupTitleH)
	y += m.cardPadTop + m.groupTitleH
	for _, k := range mainStatusKeys {
		put("c1.lbl."+k, innerX, y+2, labelColW, 18)
		put("c1.val."+k, innerX+labelColW, y+2, innerW-labelColW, 18)
		y += m.rowH
	}
	put("c1.note", innerX, y+2, innerW, 20)
	y += m.rowH + m.cardPadBot
	g.cards = append(g.cards, newCard(cardMarginX, cardTop, cardW, y, false))
	y += m.gapCards

	// ---- THẺ 2: CHẠY / DỪNG (lưới 2×2) ----
	cardTop = y
	put("c2.title", innerX, y+m.cardPadTop, innerW, m.groupTitleH)
	y += m.cardPadTop + m.groupTitleH
	btnW := (innerW - m.btnGapX) / 2
	if btnW < 40 {
		btnW = 40
	}
	put("c2.btn.dash", innerX, y, btnW, m.btnH)
	put("c2.btn.start", innerX+btnW+m.btnGapX, y, btnW, m.btnH)
	y += m.btnH + m.btnGapX
	put("c2.btn.stop", innerX, y, btnW, m.btnH)
	put("c2.btn.refresh", innerX+btnW+m.btnGapX, y, btnW, m.btnH)
	y += m.btnH + m.btnGapX
	y += m.cardPadBot - m.btnGapX
	g.cards = append(g.cards, newCard(cardMarginX, cardTop, cardW, y, false))
	y += m.gapCards

	// ---- THẺ 3: KHOÁ & KẾT NỐI ----
	cardTop = y
	put("c3.title", innerX, y+m.cardPadTop, innerW, m.groupTitleH)
	y += m.cardPadTop + m.groupTitleH
	put("c3.btn.settings", innerX, y, innerW, m.btnH)
	y += m.btnH + m.cardPadBot
	g.cards = append(g.cards, newCard(cardMarginX, cardTop, cardW, y, false))
	y += m.gapCards

	// ---- THẺ 4: NÂNG CAO ----
	cardTop = y
	put("c4.title", innerX, y+m.cardPadTop, innerW, m.groupTitleH)
	y += m.cardPadTop + m.groupTitleH
	put("c4.btn.exit", innerX, y, innerW, m.btnH)
	y += m.btnH + m.cardPadBot
	g.cards = append(g.cards, newCard(cardMarginX, cardTop, cardW, y, false))
	y += m.gapCards

	// ---- THẺ 5: LOG (thẻ tối; đây là phần KÉO DÃN theo chiều cao) ----
	cardTop = y
	put("c5.title", innerX, y+m.cardPadTop, innerW, m.groupTitleH)
	logTop := y + m.cardPadTop + m.groupTitleH
	g.logTopY = logTop
	// needH độc lập với h (chỉ phụ thuộc bộ số) ⇒ dùng được cho WM_GETMINMAXINFO.
	g.needH = logTop + m.logMin + m.cardPadBot + m.bottomMargin
	logH := h - m.bottomMargin - m.cardPadBot - logTop
	if logH < m.logMin {
		logH = m.logMin
		g.overflow = true
	}
	put("c5.log", innerX, logTop, innerW, logH)
	y = logTop + logH + m.cardPadBot
	g.cards = append(g.cards, newCard(cardMarginX, cardTop, cardW, y, true))
	g.logH = logH
	g.cardCount = len(g.cards)
	return g
}

// computeMainGeom chọn bộ số theo CHIỀU CAO vùng khách: đủ cao ⇒ giữ đúng thiết kế; thiếu ⇒ thu gọn
// (vẫn giữ toàn bộ 5 thẻ + vùng LOG tối thiểu bên trong cửa sổ). Hàm THUẦN.
func computeMainGeom(w, h int) mainGeom {
	g := computeMainGeomWith(mainMetricsDesign, w, h)
	full := computeMainGeomWith(mainMetricsCompact, w, h)
	if g.overflow && full.needH < g.needH {
		full.compact = true
		return full
	}
	return g
}

// mainMinTrack trả KÍCH THƯỚC CỬA SỔ tối thiểu (kể cả viền) cho cửa sổ chính — dùng ở WM_GETMINMAXINFO
// (VIỆC L1/L2: "không co xấu"). Bề rộng tối thiểu = mainMinW; chiều cao tối thiểu = mức mà bố cục THU GỌN
// còn đủ chỗ (needH), nhưng không thấp hơn mainMinH. Hàm THUẦN theo các hằng số thiết kế.
func mainMinTrack() (int, int) {
	need := computeMainGeomWith(mainMetricsCompact, mainMinW, 0).needH
	if need < mainMinH {
		need = mainMinH
	}
	return windowSizeForClient(mainMinW, need, mainStyleBits())
}

// layoutControls tính lại bố cục cửa sổ chính theo vùng khách (winW, winH) rồi ĐẶT LẠI mọi control.
// Gọi ở: (1) cuối createControls — lần đặt đầu tiên; (2) WM_SIZE (kéo dãn viền / thu nhỏ / PHÓNG TO).
func (a *App) layoutControls(winW, winH int) mainGeom {
	if winW <= 0 || winH <= 0 || len(a.place) == 0 {
		return mainGeom{} // WM_SIZE trong lúc CreateWindowExW (chưa có control) hoặc cửa sổ thu nhỏ (khách 0×0)
	}
	g := computeMainGeom(winW, winH)
	a.cards = g.cards
	for _, p := range a.place {
		if rc, ok := g.rects[p.key]; ok {
			moveChild(p.hwnd, rc)
		}
	}
	a.layoutW, a.layoutH = winW, winH
	a.layoutRuns.Add(1)
	a.logLayout(g)
	// Thẻ bo góc do CHA vẽ trong WM_PAINT ⇒ bố cục mới phải được vẽ lại (WS_CLIPCHILDREN: con tự vẽ vùng con).
	winapi.Redraw(a.hwnd)
	return g
}

// onSize xử lý WM_SIZE của cửa sổ chính: cập nhật kích thước vùng khách THẬT rồi sắp lại control.
// Dùng LOWORD/HIWORD(lparam) (kích thước vùng khách MỚI do Windows cho sẵn) thay vì GetClientRect:
// rẻ hơn và luôn khớp message đang xử lý.
func (a *App) onSize(wparam uintptr, lparam unsafe.Pointer) {
	w, h := winapi.LoWord(uintptr(lparam)), winapi.HiWord(uintptr(lparam))
	if wparam == winapi.SIZE_MINIMIZED || w <= 0 || h <= 0 {
		return // thu nhỏ: vùng khách 0×0 — tính bố cục lúc này là vô nghĩa (và bố cục cũ giữ nguyên khi mở lại)
	}
	a.clientW, a.clientH = w, h
	if !a.layoutReady {
		return // WM_SIZE đến trong lúc createControls đang chạy
	}
	a.layoutControls(w, h)
}

// onMinMaxInfo xử lý WM_GETMINMAXINFO: chặn cửa sổ co nhỏ hơn mức bố cục dùng được (VIỆC L1/L2).
// CHỈ ghi PtMinTrackSize — Windows đã điền các trường khác bằng giá trị mặc định của nó.
func (a *App) onMinMaxInfo(lparam unsafe.Pointer) {
	if lparam == nil {
		return
	}
	minW, minH := mainMinTrack()
	mmi := (*winapi.MINMAXINFO)(lparam)
	mmi.PtMinTrackSize = winapi.POINT{X: int32(minW), Y: int32(minH)}
}

// logLayout ghi MỘT dòng về bố cục sau mỗi thay đổi — GIỚI HẠN NHỊP 400 ms: WM_SIZE bắn hàng trăm lần mỗi
// lượt kéo chuột, ghi log từng message là I/O đĩa trên luồng pump (đúng loại việc pumpGuard sinh ra để bắt).
func (a *App) logLayout(g mainGeom) {
	now := time.Now()
	if !a.layoutLogAt.IsZero() && now.Sub(a.layoutLogAt) < 400*time.Millisecond {
		return
	}
	a.layoutLogAt = now
	mode := "thiết kế"
	if g.compact {
		mode = "THU GỌN"
	}
	a.logToFile(fmt.Sprintf("%s bố cục lại (%s): vùng khách %dx%d · %d thẻ · vùng LOG cao %d px (cần tối thiểu %d px)%s",
		ts(), mode, g.W, g.H, g.cardCount, g.logH, g.needH,
		map[bool]string{true: " — CẢNH BÁO: vùng khách thấp hơn mức cần, đáy bố cục bị cắt", false: ""}[g.overflow]))
}

// ---------- MÀN CÀI ĐẶT ----------

// settingsRefClientH là VÙNG KHÁCH ĐO ĐƯỢC trên máy chủ dự án cho màn Cài đặt (SỐ ĐO, không phải ước lượng):
// cửa sổ xin vùng khách 812×752 nhưng bị CAP theo vùng làm việc 1366×738 + lề 60 dọc ⇒ cửa sổ 828×678 ⇒
// vùng khách 795×639 (log THẬT: "cài đặt bố cục: vùng khách 795x639", build/p9/*.log 2026-10-27 18:08).
// P9-shell12 (design node 38:2) lấy ĐÚNG con số này làm TRẦN cho chiều cao nội dung: bố cục phải VỪA khung,
// không phải cuộn (bố cục cũ 966 px ⇒ phải cuộn 327 px, checklist + 2 hàng nút nằm ngoài cửa sổ).
const settingsRefClientH = 639

// settingsMetrics là số đo của form Cài đặt (P9-shell12 · design node 38:2: nhóm = THẺ, hàng gọn 24 px).
//
// Ngân sách chiều cao (đã TÍNH, không phải cảm nhận — xem notes_shell12.md):
//
//	 6 lề trên + 16 tiêu đề + 2 + 14 mô tả + 5 = 43
//	+ 4 thẻ nhóm (3+5+3+2 hàng, mỗi thẻ 4+16+2 + hàng*24 + 4) = 98+146+98+74
//	+ 5 khoảng giữa 5 khối (6 mối × 5)                 = 25
//	+ thẻ checklist (4+16+2+60+4)                      = 86
//	+ hàng nút 30 + 5 + dòng thông báo 16 + 5 lề dưới  = 56
//	⇒ 43 + 416 + 25 + 86 + 56 = 626 px ≤ 639 px (đã kiểm bằng test shell12).
type settingsMetrics struct {
	// vùng đầu: tiêu đề + MỘT dòng mô tả bảo mật (đã rút gọn còn một dòng — xem settings.go)
	marginX, marginY int
	titleH, titleGap int
	descH, descGap   int
	// thẻ NHÓM: padding trong thẻ + dòng tiêu đề nhóm + khoảng giữa hai thẻ
	cardPadX, cardPadTop, cardPadBot int
	groupTitleH, groupTitleGap       int
	gapCards                         int
	// MỘT hàng nhập (24 px theo brief); rowTextH/rowTextDy canh chữ trong hàng
	rowH, rowTextH, rowTextDy int
	// hàng ĐƠN: [nhãn labelW][ô editW][giá trị mẫu phần còn lại]
	labelW, labelGap  int
	editW             int
	sampleGap         int
	// hàng ô BÍ MẬT: [nhãn][ô][Hiện][trạng thái]
	secretEditW, showGap, showW, statusGap int
	// hàng ĐÔI (2 trường cạnh nhau — brief: "gộp MODE+LIVE_CONFIRM 1 hàng" khi thiếu chỗ)
	pairGap, pairLabelW, pairEditW int
	// thẻ CHECKLIST (thẻ TỐI)
	clTitleH, clTitleGap, clH int
	// hàng NÚT cuối + dòng thông báo
	btnRowH, btnGap, msgGap, msgH int
}

var setMet = settingsMetrics{
	marginX: 14, marginY: 5,
	titleH: 16, titleGap: 2,
	descH: 14, descGap: 5,
	cardPadX: 10, cardPadTop: 4, cardPadBot: 4,
	groupTitleH: 16, groupTitleGap: 2,
	gapCards: 5,
	rowH: 24, rowTextH: 16, rowTextDy: 4,
	labelW: 132, labelGap: 6,
	editW: 320,
	sampleGap: 6,
	secretEditW: 250, showGap: 8, showW: 46, statusGap: 8,
	pairGap: 12, pairLabelW: 96, pairEditW: 130,
	clTitleH: 16, clTitleGap: 2, clH: 60,
	btnRowH: 30, btnGap: 6, msgGap: 5, msgH: 16,
}

// settingsRowPairs là các CẶP trường dùng CHUNG một hàng (mỗi cặp tiết kiệm 24 px).
//
// Vì sao phải có: 17 trường × 24 px + thẻ + checklist + nút = 715 px > 639 px vùng khách ĐO ĐƯỢC (mục
// settingsRefClientH) kể cả khi đã bỏ mọi khoảng thừa ⇒ nếu để 17 hàng thì phải cuộn, trái yêu cầu design.
// Brief chỉ định cặp đầu (MODE+LIVE_CONFIRM); ba cặp còn lại là cùng một biện pháp áp cho các trường NGẮN,
// CÙNG NHÓM, KHÔNG BÍ MẬT (ô bí mật có nút "Hiện" + dòng trạng thái riêng nên không gộp được).
var settingsRowPairs = [][2]string{
	{"MODE", "LIVE_CONFIRM"},
	{"DASHBOARD_HOST", "DASHBOARD_PORT"},
	{"ALERTS_CHANNEL", "TELEGRAM_CHAT_ID"},
	{"LIVE_NOTIONAL_CAP_USD", "MIN_ORDER_USD"},
	{"MAX_TX_PER_DAY_MICRO", "MAX_GAS_SPEND_USD_PER_DAY_MICRO"},
}

// settingsRow là MỘT hàng của form: một trường (J < 0) hoặc HAI trường cạnh nhau (I và J).
type settingsRow struct {
	Group string
	I, J  int
}

// settingsRows dựng BẢNG HÀNG từ danh mục trường + bảng cặp — hàm THUẦN, dùng CHUNG cho hình học
// (computeSettingsGeom) và lúc tạo control (settings.create) nên hai bên không thể lệch nhau.
func settingsRows(fields []settings.Field) []settingsRow {
	idx := map[string]int{}
	for i, f := range fields {
		idx[f.Key] = i
	}
	firstOf := map[int]int{} // chỉ số trường ĐẦU của cặp → chỉ số trường thứ hai
	partner := map[int]bool{}
	for _, p := range settingsRowPairs {
		i, ok1 := idx[p[0]]
		j, ok2 := idx[p[1]]
		if !ok1 || !ok2 || i == j {
			continue // cặp cấu hình cho key không có trong danh mục: bỏ qua, KHÔNG làm vỡ bố cục
		}
		if fields[i].Group != fields[j].Group {
			continue // gộp khác nhóm = hàng nằm ngoài thẻ của nhóm ⇒ không gộp
		}
		if fields[i].Kind == settings.KindSecret || fields[j].Kind == settings.KindSecret {
			continue // hàng bí mật có nút "Hiện" + trạng thái riêng
		}
		if _, dup := firstOf[i]; dup {
			continue
		}
		if partner[i] || partner[j] {
			continue // một trường chỉ được nằm trong MỘT cặp
		}
		firstOf[i] = j
		partner[j] = true
	}
	rows := make([]settingsRow, 0, len(fields))
	for i, f := range fields {
		if partner[i] {
			continue // đã vẽ cùng trường đầu của cặp
		}
		if j, ok := firstOf[i]; ok {
			rows = append(rows, settingsRow{Group: f.Group, I: i, J: j})
			continue
		}
		rows = append(rows, settingsRow{Group: f.Group, I: i, J: -1})
	}
	return rows
}

// settingsGeom là hình học của form Cài đặt theo TOẠ ĐỘ NỘI DUNG (y tính từ đầu form, chưa trừ vị trí cuộn).
//
// Cards: THẺ NHÓM (trắng, bo 8) + thẻ checklist (tối) do CHA vẽ trong WM_PAINT/WM_PRINTCLIENT;
// Frames: khung Ô NHẬP (bo 4, viền #E5E2D9) — control con thụt vào 1 px nên viền còn nhìn thấy.
type settingsGeom struct {
	W        int // bề rộng VÙNG KHÁCH dùng để tính (đã trừ thanh cuộn)
	ContentH int // tổng chiều cao nội dung (dùng làm dải cuộn)
	rects    map[string]winapi.RECT
	Cards    []cardRect
	Frames   []winapi.RECT
}

// computeSettingsGeom tính hình học form Cài đặt cho danh mục trường `fields` và bề rộng vùng khách w —
// THUẦN, KHÔNG gọi Win32 (test "resize ảo" được).
//
// P9-shell12 (design node 38:2): mỗi NHÓM là một THẺ TRẮNG bo 8 (do cha vẽ — `g.Cards`), mỗi hàng cao ĐÚNG
// `rowH` = 24 px, ô nhập có KHUNG do cha vẽ (`g.Frames`) và một dòng "giá trị mẫu" bên phải. Thứ tự hàng
// lấy từ `settingsRows` — CÙNG nguồn với create() ⇒ toạ độ tạo control = toạ độ trong bảng này, và bảng
// tính lại lúc resize/cuộn cũng khớp từng control.
func computeSettingsGeom(fields []settings.Field, w int) settingsGeom {
	m := setMet
	g := settingsGeom{W: w, rects: make(map[string]winapi.RECT, 4*len(fields)+24)}
	put := func(key string, x, y, cw, ch int) {
		g.rects[key] = winapi.RECT{Left: int32(x), Top: int32(y), Right: int32(x + cw), Bottom: int32(y + ch)}
	}
	// putFrame ghi khung Ô NHẬP: bản thân khung vào bảng hình học VÀ vào `g.Frames` để cha vẽ (bo 4, viền
	// #E5E2D9). Control con được đặt THỤT VÀO 1 px (xem put* bên dưới) nên viền của cha vẫn nhìn thấy.
	putFrame := func(key string, x, y, cw, ch int) {
		put(key, x, y, cw, ch)
		g.Frames = append(g.Frames, g.rects[key])
	}
	contentW := w
	if contentW < setW {
		contentW = setW // hẹp hơn mức thiết kế: giữ bố cục gốc (bề rộng tối thiểu của cửa sổ chặn việc này)
	}
	fullW := contentW - m.marginX*2
	cardW := fullW
	innerX := m.marginX + m.cardPadX
	innerW := cardW - 2*m.cardPadX
	if innerW < 240 {
		innerW = 240 // cửa sổ hẹp dị thường: giữ bố cục DƯƠNG, không sinh toạ độ chồng nhau
	}

	y := m.marginY
	put("title", m.marginX, y, fullW, m.titleH)
	y += m.titleH + m.titleGap
	put("desc", m.marginX, y, fullW, m.descH)
	y += m.descH + m.descGap

	// putSingle: MỘT trường trên hàng ĐƠN — [nhãn labelW][ô][giá trị mẫu]; riêng ô BÍ MẬT:
	// [nhãn][ô secretEditW][nút Hiện][trạng thái] (đúng đặc tả brief: mask •••••••• + nút Hiện).
	putSingle := func(i int, f settings.Field, y int) {
		put(fmt.Sprintf("f%d.lbl", i), innerX, y+m.rowTextDy, m.labelW, m.rowTextH)
		cx := innerX + m.labelW + m.labelGap
		switch {
		case f.Kind == settings.KindSecret:
			if f.PermanentMask {
				// Ô khoá riêng ẩn vĩnh viễn: KHÔNG có nút "Hiện", status là [🔒 ẨN VĨNH VIỄN]
				putFrame(fmt.Sprintf("f%d.frame", i), cx, y, m.secretEditW, m.rowH)
				put(fmt.Sprintf("f%d.ctl", i), cx+1, y+1, m.secretEditW-2, m.rowH-2)
				st := cx + m.secretEditW + m.showGap
				put(fmt.Sprintf("f%d.status", i), st, y+m.rowTextDy, max(innerX+innerW-st, 80), m.rowTextH)
			} else if f.HasGenerator {
				// Ô có nút Tạo token: [ô][Tạo][Hiện][trạng thái]
				editW := m.secretEditW - m.showW - m.showGap
				putFrame(fmt.Sprintf("f%d.frame", i), cx, y, editW, m.rowH)
				put(fmt.Sprintf("f%d.ctl", i), cx+1, y+1, editW-2, m.rowH-2)
				gx := cx + editW + m.showGap
				put(fmt.Sprintf("f%d.gen", i), gx, y+1, m.showW, m.rowH-2)
				sx := gx + m.showW + m.showGap
				put(fmt.Sprintf("f%d.show", i), sx, y+1, m.showW, m.rowH-2)
				st := sx + m.showW + m.statusGap
				put(fmt.Sprintf("f%d.status", i), st, y+m.rowTextDy, max(innerX+innerW-st, 40), m.rowTextH)
			} else {
				putFrame(fmt.Sprintf("f%d.frame", i), cx, y, m.secretEditW, m.rowH)
				put(fmt.Sprintf("f%d.ctl", i), cx+1, y+1, m.secretEditW-2, m.rowH-2)
				sx := cx + m.secretEditW + m.showGap
				put(fmt.Sprintf("f%d.show", i), sx, y+1, m.showW, m.rowH-2)
				st := sx + m.showW + m.statusGap
				put(fmt.Sprintf("f%d.status", i), st, y+m.rowTextDy, max(innerX+innerW-st, 40), m.rowTextH)
			}
		case f.Kind == settings.KindChoice:
			// COMBOBOX giữ NATIVE (P9-shell11): chiều cao = độ mở danh sách, ĐÚNG 200 px như bản trước ⇒
			// hành vi xổ xuống không đổi; combo tự vẽ viền của nó nên KHÔNG có "frame" của cha.
			put(fmt.Sprintf("f%d.ctl", i), cx, y, m.editW, 200)
			sx := cx + m.editW + m.sampleGap
			put(fmt.Sprintf("f%d.sample", i), sx, y+m.rowTextDy, max(innerX+innerW-sx, 40), m.rowTextH)
		default:
			putFrame(fmt.Sprintf("f%d.frame", i), cx, y, m.editW, m.rowH)
			put(fmt.Sprintf("f%d.ctl", i), cx+1, y+1, m.editW-2, m.rowH-2)
			sx := cx + m.editW + m.sampleGap
			put(fmt.Sprintf("f%d.sample", i), sx, y+m.rowTextDy, max(innerX+innerW-sx, 40), m.rowTextH)
		}
	}

	// putHalf: một NỬA của hàng ĐÔI — [nhãn pairLabelW][ô pairEditW][giá trị mẫu] trong khe rộng `slot` từ x.
	putHalf := func(i int, f settings.Field, x, y, slot int) {
		put(fmt.Sprintf("f%d.lbl", i), x, y+m.rowTextDy, m.pairLabelW, m.rowTextH)
		cx := x + m.pairLabelW + m.labelGap
		if f.Kind == settings.KindChoice {
			put(fmt.Sprintf("f%d.ctl", i), cx, y, m.pairEditW, 200)
		} else {
			putFrame(fmt.Sprintf("f%d.frame", i), cx, y, m.pairEditW, m.rowH)
			put(fmt.Sprintf("f%d.ctl", i), cx+1, y+1, m.pairEditW-2, m.rowH-2)
		}
		sx := cx + m.pairEditW + m.sampleGap
		put(fmt.Sprintf("f%d.sample", i), sx, y+m.rowTextDy, max(x+slot-sx, 40), m.rowTextH)
	}

	// Vòng lặp THẺ: mỗi lần ĐỔI NHÓM là mở một thẻ mới; thẻ được ĐÓNG khi hàng kế tiếp đổi nhóm (hoặc hết).
	rows := settingsRows(fields)
	lastGroup := ""
	gi := 0
	cardTop := 0
	for k, row := range rows {
		if row.Group != lastGroup {
			if gi > 0 {
				y += m.gapCards // khoảng giữa hai thẻ (thẻ đầu đi ngay sau vùng đầu)
			}
			lastGroup = row.Group
			cardTop = y
			put(fmt.Sprintf("g%d.title", gi), innerX, y+m.cardPadTop, innerW, m.groupTitleH)
			y += m.cardPadTop + m.groupTitleH + m.groupTitleGap
			gi++
		}
		if row.J < 0 {
			putSingle(row.I, fields[row.I], y)
		} else {
			slot := (innerW - m.pairGap) / 2
			putHalf(row.I, fields[row.I], innerX, y, slot)
			putHalf(row.J, fields[row.J], innerX+innerW-slot, y, slot)
		}
		y += m.rowH
		if k+1 == len(rows) || rows[k+1].Group != row.Group {
			y += m.cardPadBot
			g.Cards = append(g.Cards, newCard(m.marginX, cardTop, cardW, y, false))
		}
	}

	// Thẻ CHECKLIST (TỐI — cùng tông vùng LOG cửa sổ chính): tiêu đề + vùng đọc cuộn được.
	y += m.gapCards
	cardTop = y
	put("cl.title", innerX, y+m.cardPadTop, innerW, m.clTitleH)
	y += m.cardPadTop + m.clTitleH + m.clTitleGap
	put("cl.edit", innerX, y, innerW, m.clH)
	y += m.clH + m.cardPadBot
	g.Cards = append(g.Cards, newCard(m.marginX, cardTop, cardW, y, true))

	// Hàng NÚT cuối (mọi nút owner-draw, bo 8 — nhãn/id xem settingsButtonRow) + dòng thông báo.
	y += m.gapCards
	nBtn := len(settingsButtonRow)
	btnW := (innerW - (nBtn-1)*m.btnGap) / nBtn
	if btnW < 40 {
		btnW = 40
	}
	bx := innerX
	for i := 0; i < nBtn; i++ {
		put(fmt.Sprintf("b.%d", i), bx, y, btnW, m.btnRowH)
		bx += btnW + m.btnGap
	}
	y += m.btnRowH + m.msgGap
	put("msg", m.marginX, y, fullW, m.msgH)
	y += m.msgH + m.marginY
	g.ContentH = y
	return g
}

// ---------- THANH CUỘN DỌC CỦA MÀN CÀI ĐẶT ----------

// updateVScrollBar đặt dải cuộn dọc cho cửa sổ theo (chiều cao nội dung, chiều cao khung, vị trí hiện tại).
// SIF_DISABLENOSCROLL: thanh cuộn LUÔN hiện ⇒ bề rộng vùng khách không nhảy giữa hai trạng thái.
func updateVScrollBar(hwnd uintptr, contentH, viewH, pos int) {
	if hwnd == 0 {
		return
	}
	nMax := contentH - 1
	if nMax < 1 {
		nMax = 1
	}
	si := winapi.SCROLLINFO{
		CbSize: uint32(unsafe.Sizeof(winapi.SCROLLINFO{})),
		FMask:  winapi.SIF_ALL | winapi.SIF_DISABLENOSCROLL,
		NMin:   0,
		NMax:   int32(nMax),
		NPage:  uint32(viewH),
		NPos:   int32(pos),
	}
	winapi.SetScrollInfo.Call(hwnd, uintptr(winapi.SB_VERT), winapi.Ptr(unsafe.Pointer(&si)), 1)
}

// settingsStyleBits là style của màn cài đặt — MỘT nguồn cho CreateWindowExW + AdjustWindowRectEx.
// VIỆC L2: WS_THICKFRAME (kéo dãn); VIỆC L3: WS_MAXIMIZEBOX; WS_VSCROLL: form dài hơn màn hình nên phải
// cuộn được (ĐO ĐƯỢC: nội dung tới y=985 trong vùng khách 713 px ⇒ checklist + mọi nút hành động nằm ngoài).
//
// (P9-shell12) + WS_CLIPCHILDREN: màn Cài đặt NAY tự vẽ (nền + THẺ NHÓM + KHUNG Ô NHẬP trong WM_PAINT)
// nên nó cần ĐÚNG bất biến đã ghi trong paint.go/ctlColor: cha KHÔNG vẽ đè vùng của control con (thiếu bit
// này thì lượt vẽ của cha quét qua cả ô nhập/nút và để lại vệt cho tới khi con tự vẽ lại).
func settingsStyleBits() uintptr {
	return uintptr(winapi.WS_OVERLAPPED | winapi.WS_CAPTION | winapi.WS_SYSMENU |
		winapi.WS_MINIMIZEBOX | winapi.WS_MAXIMIZEBOX | winapi.WS_THICKFRAME | winapi.WS_VSCROLL |
		winapi.WS_CLIPCHILDREN)
}

// settingsMinTrack trả kích thước CỬA SỔ tối thiểu của màn cài đặt: bề rộng giữ đúng bố cục form (nếu hẹp
// hơn thì cột nhãn/ô nhập bị chồng), chiều cao đủ để thấy vài dòng (phần cao hơn đã có thanh cuộn).
func settingsMinTrack() (int, int) {
	return windowSizeForClient(setW+setScrollSlack, settingsMinClientH, settingsStyleBits())
}

// layoutControls tính lại hình học form theo vùng khách (w, h) rồi ĐẶT LẠI mọi control theo VỊ TRÍ CUỘN.
// Gọi ở: (1) cuối create(); (2) WM_SIZE; (3) WM_VSCROLL/WM_MOUSEWHEEL. Chỉ SetWindowPos ⇒ không tạo GDI
// object, không đọc đĩa (bản headless chỉ TÍNH hình học, không gọi Win32).
func (s *settingsWindow) layoutControls(w, h int) {
	if w <= 0 || h <= 0 {
		return
	}
	s.lastW, s.lastH = w, h
	g := computeSettingsGeom(s.fields, w)
	s.geom = g
	if s.skipWin32 {
		return
	}
	maxOff := g.ContentH - h
	if maxOff < 0 {
		maxOff = 0
	}
	if s.off > maxOff {
		s.off = maxOff
	}
	if s.off < 0 {
		s.off = 0
	}
	off := int32(s.off)
	for _, p := range s.place {
		if rc, ok := g.rects[p.key]; ok {
			rc.Top -= off
			rc.Bottom -= off
			moveChild(p.hwnd, rc)
		}
	}
	updateVScrollBar(s.hwnd, g.ContentH, h, s.off)
	// (P9-shell12) THẺ NHÓM + KHUNG Ô NHẬP + nền do CHA vẽ (WM_PAINT) ⇒ mỗi lần sắp lại/cuộn phải yêu cầu
	// vẽ lại vùng khách, nếu không khung cũ nằm lại ở vị trí cũ (control con thì SetWindowPos đã lo phần nó).
	winapi.Redraw(s.hwnd)
	s.runs.Add(1)
	s.logLayout()
}

// onSize xử lý WM_SIZE của màn cài đặt (kéo dãn viền / thu nhỏ / PHÓNG TO): sắp lại form theo kích thước mới.
func (s *settingsWindow) onSize(wparam uintptr, lparam unsafe.Pointer) {
	w, h := winapi.LoWord(uintptr(lparam)), winapi.HiWord(uintptr(lparam))
	if wparam == winapi.SIZE_MINIMIZED || w <= 0 || h <= 0 {
		return
	}
	if !s.layoutReady {
		return
	}
	s.layoutControls(w, h)
}

// onMinMaxInfo chặn màn cài đặt co nhỏ hơn mức bố cục dùng được (VIỆC L1/L2).
func (s *settingsWindow) onMinMaxInfo(lparam unsafe.Pointer) {
	if lparam == nil {
		return
	}
	minW, minH := settingsMinTrack()
	mmi := (*winapi.MINMAXINFO)(lparam)
	mmi.PtMinTrackSize = winapi.POINT{X: int32(minW), Y: int32(minH)}
}

// onVScroll cuộn form theo WM_VSCROLL (mọi mã: từng dòng / từng trang / kéo thanh trượt / đầu / cuối).
func (s *settingsWindow) onVScroll(wparam uintptr) {
	if !s.layoutReady {
		return
	}
	line := setMet.rowH
	page := s.lastH - 2*line
	if page < line {
		page = line
	}
	switch int(wparam & 0xFFFF) {
	case winapi.SB_LINEUP:
		s.off -= line
	case winapi.SB_LINEDOWN:
		s.off += line
	case winapi.SB_PAGEUP:
		s.off -= page
	case winapi.SB_PAGEDOWN:
		s.off += page
	case winapi.SB_TOP:
		s.off = 0
	case winapi.SB_BOTTOM:
		s.off = 1 << 24 // sẽ bị kẹp về mức cuối trong layoutControls
	case winapi.SB_THUMBTRACK, winapi.SB_THUMBPOSITION:
		s.off = int(int16(uint16(wparam >> 16))) // nTrackPos (16 bit) — nội dung form < 32k px
	default:
		return
	}
	s.layoutControls(s.lastW, s.lastH)
}

// onWheel cuộn form theo bánh chuột (delta/120 = số nấc; dương = lăn LÊN ⇒ nội dung đi xuống).
func (s *settingsWindow) onWheel(wparam uintptr) {
	if !s.layoutReady {
		return
	}
	notches := int(int16(uint16(wparam>>16))) / 120
	if notches == 0 {
		return
	}
	s.off -= notches * 3 * setMet.rowH
	s.layoutControls(s.lastW, s.lastH)
}

// logLayout ghi một dòng về lần cuộn/sắp lại gần nhất — GIỚI HẠN NHỊP 500 ms (WM_VSCROLL bắn liên tục
// trong lúc kéo thanh trượt; ghi log từng message là I/O đĩa trên luồng pump).
func (s *settingsWindow) logLayout() {
	now := time.Now()
	if !s.layoutLogAt.IsZero() && now.Sub(s.layoutLogAt) < 500*time.Millisecond {
		return
	}
	s.layoutLogAt = now
	s.app.logToFile(fmt.Sprintf("%s cài đặt: cuộn/sắp lại — vùng khách %dx%d · nội dung cao %d px · vị trí cuộn %d (lần sắp lại thứ %d)",
		ts(), s.lastW, s.lastH, s.geom.ContentH, s.off, s.runs.Load()))
}
