package ui

import (
	"math"
	"os"
	"path/filepath"
	"strings"
)

// rgb đổi (r, g, b) thành COLORREF của Win32 (0x00BBGGRR — ĐỌC NGƯỢC với hex RGB).
func rgb(r, g, b uint32) uint32 {
	return (r & 0xFF) | ((g & 0xFF) << 8) | ((b & 0xFF) << 16)
}

// theme.go — BẢNG TOKEN MÀU + FONT + BÁN KÍNH BO GÓC của vỏ.
//
// Commercial Enterprise Edition: Deep Slate Dark Theme chuyên nghiệp theo tiêu chuẩn phần mềm
// giao dịch crypto thương mại (Bloomberg, TradingView, Binance Desktop).
// Bảng màu tối than chì `#0E1117`, card `#161B22`, viền `#2B313A`, chữ trắng sáng `#F0F6FC`,
// nút chính xanh công nghệ `#38B6FF`, đèn trạng thái `#0ECB81` / `#F6465D`.
//
// LUẬT: **MÀU CHỈ SỐNG Ở FILE NÀY**. Không một hex nào rải trong ui.go/settings.go — mọi chỗ dùng TÊN token.
// COLORREF của Win32 là 0x00BBGGRR — ĐỌC NGƯỢC với hex RGB (#RRGGBB). Vì vậy mọi token đi qua rgb().

var (
	// colBg — nền cửa sổ (tối than chì). Deep Slate: #0E1117.
	colBg = rgb(0x0E, 0x11, 0x17)
	// colCard — nền thẻ chứa nội dung: #161B22.
	colCard = rgb(0x16, 0x1B, 0x22)
	// colCardEdge — viền thẻ/nút phụ: #2B313A.
	colCardEdge = rgb(0x2B, 0x31, 0x3A)
	// colBtnPress — nền nút khi bấm (active state): #21262D.
	colBtnPress = rgb(0x21, 0x26, 0x2D)
	// colField — nền ô nhập và combobox: #1E242C.
	colField = rgb(0x1E, 0x24, 0x2C)
	// colFieldInk — chữ trong ô nhập: #F0F6FC.
	colFieldInk = rgb(0xF0, 0xF6, 0xFC)
	// colText — chữ chính trắng sáng: #F0F6FC.
	colText = rgb(0xF0, 0xF6, 0xFC)
	// colTextMuted — nhãn / phụ đề: #8B949E.
	colTextMuted = rgb(0x8B, 0x94, 0x9E)
	// colTerracotta — màu nhấn chính (nút Chạy bot, tiêu đề nhóm): xanh công nghệ #38B6FF.
	colTerracotta = rgb(0x38, 0xB6, 0xFF)
	// colTerraDeep — màu nhấn hover / viền focus: #1F6FEB.
	colTerraDeep = rgb(0x1F, 0x6F, 0xEB)
	// colOnTerra — chữ trên nút chính #38B6FF: than chì #0E1117 (contrast > 8.0:1).
	colOnTerra = rgb(0x0E, 0x11, 0x17)
	// colDanger — đỏ san hô cho dừng bot/lỗi/cảnh báo: #F6465D.
	colDanger = rgb(0xF6, 0x46, 0x5D)
	// colRing — viền focus: #38B6FF.
	colRing = rgb(0x38, 0xB6, 0xFF)

	// ---- VÙNG LOG (thẻ tối chuyên dụng) ----
	// colLogBg #12161A: nền vùng log.
	colLogBg = rgb(0x12, 0x16, 0x1A)
	// colLogText — chữ log mặc định: #F0F6FC.
	colLogText = rgb(0xF0, 0xF6, 0xFC)
	// colLogGreen — dòng log thành công ngọc lục bảo: #0ECB81.
	colLogGreen = rgb(0x0E, 0xCB, 0x81)
	// colLogAmber — dòng log cảnh báo hổ phách: #F3BA2F.
	colLogAmber = rgb(0xF3, 0xBA, 0x2F)
	// colLogEdge — viền thẻ log: #2B313A.
	colLogEdge = rgb(0x2B, 0x31, 0x3A)

	// Đèn trạng thái LED (chấm tròn)
	colLedOn   = rgb(0x0E, 0xCB, 0x81) // LED xanh ngọc lục bảo #0ECB81 — bot đang chạy
	colLedOff  = colDanger             // LED đỏ san hô #F6465D — đã dừng / lỗi
	colLedIdle = rgb(0x6E, 0x76, 0x81) // LED xám #6E7681 — chờ chạy
)

// themeToken là một dòng của bảng đối chiếu (tên · hex · role · COLORREF thật đang dùng).
type themeToken struct {
	Name string
	Hex  string
	Role string
	Cref uint32
}

// themeTokens là bảng đối chiếu token Deep Slate Dark Theme.
var themeTokens = []themeToken{
	{"colBg", "#0E1117", "Deep Slate Dark — nền cửa sổ than chì", colBg},
	{"colCard", "#161B22", "Surface Card — thẻ và panel", colCard},
	{"colCardEdge", "#2B313A", "Card Border — viền thẻ/nút phụ", colCardEdge},
	{"colBtnPress", "#21262D", "Active Button — nền nút phụ khi bấm", colBtnPress},
	{"colField", "#1E242C", "Field Background — nền ô nhập và dropdown", colField},
	{"colFieldInk", "#F0F6FC", "Field Text — chữ trong ô nhập", colFieldInk},
	{"colText", "#F0F6FC", "Primary Text — chữ chính trắng sáng", colText},
	{"colTextMuted", "#8B949E", "Muted Text — nhãn và phụ đề", colTextMuted},
	{"colTerracotta", "#38B6FF", "Primary Action — xanh công nghệ (nút chính, tiêu đề nhóm)", colTerracotta},
	{"colTerraDeep", "#1F6FEB", "Primary Deep — viền nút chính focus/hover", colTerraDeep},
	{"colOnTerra", "#0E1117", "Text on Primary — chữ trên nền nút chính", colOnTerra},
	{"colDanger", "#F6465D", "Danger — đỏ san hô cho lỗi/dừng bot", colDanger},
	{"colRing", "#38B6FF", "Focus Ring — viền focus", colRing},
	{"colLogBg", "#12161A", "Log Surface — nền vùng log", colLogBg},
	{"colLogText", "#F0F6FC", "Log Text — chữ log mặc định", colLogText},
	{"colLogGreen", "#0ECB81", "Log Success — dòng log thành công xanh ngọc", colLogGreen},
	{"colLogAmber", "#F3BA2F", "Log Warning — dòng log cảnh báo hổ phách", colLogAmber},
	{"colLogEdge", "#2B313A", "Log Border — viền thẻ log", colLogEdge},
	{"colLedOn", "#0ECB81", "LED On — bot đang chạy", colLedOn},
	{"colLedOff", "#F6465D", "LED Off — đã dừng / lỗi", colLedOff},
	{"colLedIdle", "#6E7681", "LED Idle — chưa chạy", colLedIdle},
}

// ---- HÌNH HỌC (token thiết kế: bán kính bo góc) ----
//
// Thẻ bo 10 px, nút bo 8 px (đúng ảnh Figma). RoundRect nhận "đường kính elip" nên phải NHÂN 2 ở nơi vẽ —
// để ở đây dưới dạng BÁN KÍNH.
const (
	radiusCard = 10 // thẻ nhóm + thẻ LOG của CỬA SỔ CHÍNH
	radiusBtn  = 8  // nút owner-draw
	cardBorder = 1  // độ dày viền thẻ/nút (bút 1 px)

	// (P9-shell12 · design node 38:2) MÀN CÀI ĐẶT dùng bán kính riêng của nó:
	//   · radiusGroupCard = 8 — thẻ NHÓM trắng bo 8 (thiết kế màn Cài đặt, khác 10 px của thẻ cửa sổ chính);
	//   · radiusField     = 4 — Ô NHẬP bo 4 (viền #E5E2D9 do CHA vẽ quanh control 1 px — xem paint.go
	//     paintSettingsContent; KHÔNG dùng WS_BORDER vì nó vẽ viền bằng màu hệ thống, không ra #E5E2D9).
	radiusGroupCard = 8
	radiusField     = 4
)

// ---- FONT ----
//
// Luật như shell4/shell6: MỌI font của cả vỏ (cửa sổ chính + Cài đặt) tạo MỘT LẦN trong CreateWindow, dùng
// chung cho mọi control — không bao giờ tạo font trong lúc xử lý message (mỗi font là một handle GDI + I/O
// nạp font). Số lượng ĐÚNG 3 (chữ thường / tiêu đề Semibold / mono cho vùng LOG), test audit khẳng định.
const (
	fontPtBody  = 9  // Segoe UI 9pt — chữ thường, nhãn, giá trị
	fontPtTitle = 10 // Segoe UI Semibold 10pt — tiêu đề nhóm + tiêu đề cửa sổ
	fontPtMono  = 9  // mono 9pt — vùng LOG (canh cột)

	// Chiều cao truyền cho CreateFontW: SỐ ÂM = chiều cao KÝ TỰ (bỏ phần leading của ô) và tự theo DPI.
	fontBodyH  = -12
	fontTitleH = -13
	fontMonoH  = -12

	// faceBody/faceTitle: Segoe UI có đủ ký tự tiếng Việt (vỏ dùng tiếng Việt toàn bộ) — đúng yêu cầu
	// "font Segoe UI (labels)" của brief.
	faceBody  = "Segoe UI"
	faceTitle = "Segoe UI" // weight 600 (SEMIBOLD) ⇒ chính là "Segoe UI Semibold"
	// faceMonoFallback: Consolas CÓ trên mọi Windows từ Vista ⇒ luôn là đường lui an toàn.
	faceMonoFallback = "Consolas"
)

// monoFace trả tên font mono ĐẦU TIÊN thật sự có trên máy này (Cascadia Mono, rồi Consolas).
//
// Vì sao dò ĐĨA thay vì đoán: `CreateFontW` KHÔNG báo lỗi khi không có font — Windows lặng lẽ thay bằng
// font khác (thường là chữ vô hại nhưng mất canh cột), nên "chọn theo cảm giác" là không kiểm chứng được.
// Ở đây kiểm TỆP FONT (một lần, lúc CreateWindow — trước message loop nên không phải I/O trên pump), và
// ghi tên chọn được vào log để lần sau có bằng chứng.
func monoFace() string {
	dirs := []string{
		filepath.Join(os.Getenv("WINDIR"), "Fonts"),
		filepath.Join(os.Getenv("LOCALAPPDATA"), "Microsoft", "Windows", "Fonts"),
	}
	pick := []struct {
		file string
		face string
	}{
		{"CascadiaMono.ttf", "Cascadia Mono"},
		{"CascadiaCode.ttf", "Cascadia Code"},
		{"consola.ttf", faceMonoFallback},
	}
	for _, p := range pick {
		for _, d := range dirs {
			if d == "" {
				continue
			}
			if st, err := os.Stat(filepath.Join(d, p.file)); err == nil && !st.IsDir() {
				return p.face
			}
		}
	}
	return faceMonoFallback
}

// ---- MÀU DÒNG LOG (phân loại → token màu) ----
//
// Thiết kế đã duyệt tô màu THEO DÒNG trong vùng LOG: dòng thành công xanh #7FB069, dòng cảnh báo amber.
// Quy tắc phân loại nằm ở ĐÂY (một chỗ) chứ không rải trong đường ghi log; màu vẫn là token của theme.
// Cố ý SO KHỚP CHUỖI (không dịch nghĩa): vỏ chỉ đọc lại thứ tiến trình con in ra, không tự diễn giải nó.
func logLineColor(line string) uint32 {
	switch logLineKind(line) {
	case logKindOK:
		return colLogGreen
	case logKindWarn:
		return colLogAmber
	default:
		return colLogText
	}
}

const (
	logKindPlain = iota
	logKindOK
	logKindWarn
)

// logLineKind phân loại một dòng log: OK (thành công) / WARN (cảnh báo, lỗi, chờ) / PLAIN.
func logLineKind(line string) int {
	if strings.ContainsAny(line, "⚠✖") {
		return logKindWarn
	}
	for _, w := range []string{"LỖI", "ERROR", "WARN", "CẢNH BÁO", "TỪ CHỐI", "chưa có", "không đọc được"} {
		if strings.Contains(line, w) {
			return logKindWarn
		}
	}
	for _, g := range []string{"✓", "FILLED", "OK", "đã chạy", "đã dừng", "đã tạo xong", "ATH_API_OK", "ARGX_API_OK"} {
		if strings.Contains(line, g) {
			return logKindOK
		}
	}
	return logKindPlain
}

// ---- ĐO TƯƠNG PHẢN (WCAG 2.1) — dùng bởi theme_test.go ----

// rgbFromHex đổi "#RRGGBB" (hoặc "RRGGBB") thành ba thành phần 0..255.
func rgbFromHex(hex string) (uint32, uint32, uint32) {
	h := hex
	if len(h) == 7 && h[0] == '#' {
		h = h[1:]
	}
	if len(h) != 6 {
		return 0, 0, 0
	}
	val := func(i int) uint32 {
		var v uint32
		for _, c := range h[i : i+2] {
			v <<= 4
			switch {
			case c >= '0' && c <= '9':
				v |= uint32(c - '0')
			case c >= 'a' && c <= 'f':
				v |= uint32(c-'a') + 10
			case c >= 'A' && c <= 'F':
				v |= uint32(c-'A') + 10
			}
		}
		return v
	}
	return val(0), val(2), val(4)
}

// relLuminance là độ chói tương đối theo WCAG 2.1 (sRGB → tuyến tính → 0.2126R+0.7152G+0.0722B).
func relLuminance(hex string) float64 {
	r, g, b := rgbFromHex(hex)
	lin := func(c uint32) float64 {
		s := float64(c) / 255.0
		if s <= 0.03928 {
			return s / 12.92
		}
		return math.Pow(s+0.055, 2.4) / math.Pow(1.055, 2.4)
	}
	return 0.2126*lin(r) + 0.7152*lin(g) + 0.0722*lin(b)
}

// contrastRatio là tỉ lệ tương phản WCAG giữa hai màu hex (#RRGGBB), luôn >= 1.
func contrastRatio(a, b string) float64 {
	la, lb := relLuminance(a), relLuminance(b)
	if la < lb {
		la, lb = lb, la
	}
	return (la + 0.05) / (lb + 0.05)
}
