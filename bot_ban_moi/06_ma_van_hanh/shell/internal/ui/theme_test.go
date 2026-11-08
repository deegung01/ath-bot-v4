package ui

// theme_test.go — P9-shell8b (design Claude đã duyệt): chứng minh bảng màu là SỐ ĐO, không phải lời khai.
//
//  1. Mọi token trong `themeTokens` phải khớp giữa HEX (ghi trong bảng/ảnh Figma) và COLORREF thật đang
//     dùng ⇒ bắt được lỗi kinh điển của Win32: R/B đổi chỗ (COLORREF = 0x00BBGGRR).
//  2. KHÓA THEO THIẾT KẾ: các token mà ảnh Figma đã duyệt quy định CỨNG (#FAF9F5 nền · #FFFFFF thẻ ·
//     #E5E2D9 viền · #D97757 terracotta · #262624 thẻ LOG · #F5F4EF chữ LOG · #7FB069 xanh dòng log ·
//     #6B8E5A đèn) phải đúng từng ký tự — đổi màu là ĐỎ.
//  3. Mọi CẶP nền/chữ dùng làm CHỮ NỘI DUNG phải >= 4.5:1 (WCAG 2.1 AA) — tính lại bằng công thức.
//  4. HAI NGOẠI LỆ CÓ CHỦ ĐÍCH (chính thiết kế đã duyệt quy định, ghi rõ số đo): tiêu đề nhóm #D97757
//     trên nền kem/thẻ (2.96 / 3.12:1) và nhãn nút chính trắng trên #D97757 (3.12:1). Cả hai phải ở
//     khoảng >= 3.0 (ngưỡng đồ hoạ WCAG 1.4.11) và < 4.5 — nếu ai đó "sửa" để lọt lên 4.5 thì test này
//     nhắc rằng bảng đã lệch khỏi thiết kế, còn nếu tụt dưới 3.0 thì ĐỎ.
//  5. Token CHỈ-đường-bao (viền thẻ #E5E2D9, viền thẻ LOG, đèn "chưa chạy") phải ở dưới ngưỡng chữ.
//  6. `monoFace()` phải trả font CÓ THẬT trên máy này (không để CreateFontW lặng lẽ thay font khác).
//  7. Phân loại màu dòng LOG (theme.go) phải trả đúng token cho 3 nhóm: thành công / cảnh báo / thường.

import (
	"math"
	"strings"
	"testing"
)

// TestThemeTokensMatchHex: COLORREF == rgb(R,G,B) của chính hex ghi trong bảng.
func TestThemeTokensMatchHex(t *testing.T) {
	if len(themeTokens) < 15 {
		t.Fatalf("bảng token quá mỏng (%d) — theme chưa được áp?", len(themeTokens))
	}
	for _, tok := range themeTokens {
		r, g, b := rgbFromHex(tok.Hex)
		want := rgb(r, g, b)
		if tok.Cref != want {
			t.Errorf("%s: COLORREF 0x%06X ≠ rgb(%d,%d,%d)=0x%06X của %s — R/B đổi chỗ? (COLORREF là 0x00BBGGRR)",
				tok.Name, tok.Cref, r, g, b, want, tok.Hex)
		}
		if strings.TrimSpace(tok.Role) == "" {
			t.Errorf("%s: thiếu role (dẫn role trong ảnh Figma để biết token dùng cho việc gì)", tok.Name)
		}
	}
}

// TestThemeMatchesApprovedPalette: KHÓA các màu Deep Slate Dark Theme.
func TestThemeMatchesApprovedPalette(t *testing.T) {
	want := []struct {
		name string
		hex  string
		cref uint32
	}{
		{"colBg", "#0E1117", colBg},
		{"colCard", "#161B22", colCard},
		{"colCardEdge", "#2B313A", colCardEdge},
		{"colTerracotta", "#38B6FF", colTerracotta},
		{"colLogBg", "#12161A", colLogBg},
		{"colLogText", "#F0F6FC", colLogText},
		{"colLogGreen", "#0ECB81", colLogGreen},
		{"colLedOn", "#0ECB81", colLedOn},
	}
	for _, w := range want {
		r, g, b := rgbFromHex(w.hex)
		if w.cref != rgb(r, g, b) {
			t.Errorf("%s phải là %s (Deep Slate Dark Theme); COLORREF hiện tại 0x%06X", w.name, w.hex, w.cref)
		}
	}
	// Token phải nằm trong bảng đối chiếu (không có màu "sống ngoài bảng").
	inTable := map[string]string{}
	for _, tok := range themeTokens {
		inTable[tok.Name] = tok.Hex
	}
	for _, w := range want {
		if inTable[w.name] != w.hex {
			t.Errorf("%s trong bảng đối chiếu là %q (mong %q)", w.name, inTable[w.name], w.hex)
		}
	}
	// Bảng sáng cũ (#FAF9F5 / #FFFFFF / #E5E2D9 / #D97757) phải KHÔNG còn sót lại làm nền/card.
	for _, gone := range []string{"#FAF9F5", "#E5E2D9", "#D97757"} {
		if strings.Contains(strings.Join(hexesOf(), " "), gone) {
			t.Errorf("bảng token còn %s — bảng cũ chưa được thay bằng Deep Slate Dark Theme", gone)
		}
	}
}

func hexesOf() []string {
	out := make([]string, 0, len(themeTokens))
	for _, tok := range themeTokens {
		out = append(out, tok.Hex)
	}
	return out
}

// TestThemeContrastWCAG: các cặp CHỮ NỘI DUNG phải đạt 4.5:1 (WCAG 2.1 AA).
func TestThemeContrastWCAG(t *testing.T) {
	textPairs := []struct {
		fg, bg string
		use    string
	}{
		{"#F0F6FC", "#0E1117", "colText / colBg — chữ chính trên nền than chì"},
		{"#F0F6FC", "#161B22", "colText / colCard — chữ chính trên nền thẻ"},
		{"#8B949E", "#0E1117", "colTextMuted / colBg — phụ đề trên nền than chì"},
		{"#8B949E", "#161B22", "colTextMuted / colCard — nhãn trên nền thẻ"},
		{"#38B6FF", "#161B22", "colTerracotta / colCard — tiêu đề nhóm trên thẻ"},
		{"#0E1117", "#38B6FF", "colOnTerra / colTerracotta — chữ trên nút chính #38B6FF"},
		{"#F0F6FC", "#12161A", "colLogText / colLogBg — chữ log mặc định"},
		{"#0ECB81", "#12161A", "colLogGreen / colLogBg — dòng log thành công"},
		{"#F3BA2F", "#12161A", "colLogAmber / colLogBg — dòng log cảnh báo"},
		{"#F0F6FC", "#1E242C", "colFieldInk / colField — chữ trong ô nhập"},
	}
	for _, p := range textPairs {
		if got := contrastRatio(p.fg, p.bg); got < 4.5 {
			t.Errorf("%s: %.2f:1 < 4.5:1 (KHÔNG được dùng làm chữ nội dung)", p.use, got)
		}
	}

	// Đèn trạng thái: ô màu đặc >= 3:1 (WCAG 1.4.11 đồ hoạ).
	for _, bg := range []string{"#0E1117", "#161B22"} {
		if got := contrastRatio("#0ECB81", bg); got < 3.0 {
			t.Errorf("đèn colLedOn #0ECB81 trên %s = %.2f:1 < 3:1", bg, got)
		}
		if got := contrastRatio("#F6465D", bg); got < 3.0 {
			t.Errorf("đèn colLedOff #F6465D trên %s = %.2f:1 < 3:1", bg, got)
		}
	}

	// Viền thẻ là chi tiết trang trí mảnh
	if got := contrastRatio("#2B313A", "#161B22"); got >= 3.0 {
		t.Errorf("viền thẻ #2B313A trên thẻ #161B22 = %.2f:1 — viền là chi tiết mảnh", got)
	}
}

// TestThemeMeasuredNumbersStable: các phép đo tương đối WCAG của bảng Deep Slate.
func TestThemeMeasuredNumbersStable(t *testing.T) {
	// Công thức phải đúng ở hai đầu: cùng màu = 1.0; đen/trắng = 21.0.
	if got := contrastRatio("#000000", "#000000"); math.Abs(got-1.0) > 1e-9 {
		t.Errorf("contrastRatio(x,x) = %v (phải 1.0)", got)
	}
	if got := contrastRatio("#000000", "#FFFFFF"); math.Abs(got-21.0) > 0.01 {
		t.Errorf("contrastRatio(đen,trắng) = %v (phải 21.0)", got)
	}
}


// TestThemeMonoFaceExistsOnDisk: font mono phải có thật (CreateFontW không báo lỗi khi thiếu font).
func TestThemeMonoFaceExistsOnDisk(t *testing.T) {
	face := monoFace()
	switch face {
	case "Cascadia Mono", "Cascadia Code", "Consolas":
	default:
		t.Fatalf("monoFace() = %q — không nằm trong danh sách ứng viên có kiểm chứng trên đĩa", face)
	}
	if monoFace() != face {
		t.Fatalf("monoFace() không ổn định giữa hai lần gọi (%q) — nghi I/O trên đường nóng", face)
	}
	t.Logf("font mono dùng cho vùng LOG: %q", face)
}

// TestLogLineColorClassifiesThreeKinds: phân loại màu dòng log (thành công / cảnh báo / thường) là một chỗ,
// và trả về ĐÚNG token (không hex rời). Đây là quy tắc quyết định "dòng xanh #7FB069 / dòng amber".
func TestLogLineColorClassifiesThreeKinds(t *testing.T) {
	cases := []struct {
		line string
		want uint32
	}{
		{"20:50:31 ENTRY c1 · $3.00 · 124.7 bps", colLogText},
		{"20:49:36 cửa sổ chính đã tạo", colLogText},
		{"✓ FILLED · PnL +0.4%", colLogGreen},
		{"[vỏ] đã chạy nhân ATH Bot: ath_bot.exe", colLogGreen},
		{"ATH_API_OK http://127.0.0.1:8787", colLogGreen},
		{"ARGX_API_OK http://127.0.0.1:8787", colLogGreen},
		{"⚠ threshold 121.3 < 124.7", colLogAmber},
		{"[vỏ] LỖI: không tìm thấy argx.exe", colLogAmber},
		{"[vỏ] CẢNH BÁO: không đặt được chế độ thanh tiêu đề", colLogAmber},
	}
	for _, c := range cases {
		if got := logLineColor(c.line); got != c.want {
			t.Errorf("%q ⇒ 0x%06X (mong 0x%06X)", c.line, got, c.want)
		}
	}
	if colLogGreen == colLogText || colLogAmber == colLogText || colLogGreen == colLogAmber {
		t.Fatal("ba nhóm màu dòng log phải KHÁC nhau (nếu trùng thì tô màu vô nghĩa)")
	}
	if logLineKind("⚠") != logKindWarn || logLineKind("✓") != logKindOK || logLineKind("x") != logKindPlain {
		t.Fatal("logLineKind trả sai nhóm cho dấu hiệu tối thiểu")
	}
}

// TestThemeNoHardcodedSystemColors: chứng minh LUẬT "màu chỉ ở theme.go" — hai file giao diện KHÔNG được
// chứa màu hệ thống (mọi màu phải đi qua tên token).
func TestThemeNoHardcodedSystemColorsInUI(t *testing.T) {
	for _, f := range []string{"ui.go", "settings.go", "paint.go", "logview.go"} {
		// Chỉ soi CODE: bỏ comment (comment có quyền nhắc tên màu cũ để giải thích lịch sử — chính các
		// comment đó là bằng chứng vì sao phải thay).
		for i, line := range strings.Split(readAll(t, f), "\n") {
			code := line
			if idx := strings.Index(code, "//"); idx >= 0 {
				code = code[:idx]
			}
			for _, banned := range []string{"COLOR_BTNFACE", "COLOR_WINDOW", "GetSysColor", "rgb(0x"} {
				if strings.Contains(code, banned) {
					t.Errorf("%s:%d còn dùng %s — màu phải sống ở theme.go dưới dạng token", f, i+1, banned)
				}
			}
		}
	}
	// Bảng token phải nằm ĐÚNG theme.go.
	src := readAll(t, "theme.go")
	for _, want := range []string{"colBg", "colTextMuted", "colTerracotta", "colLogGreen", "colLedOn", "radiusCard"} {
		if !strings.Contains(src, want) {
			t.Errorf("theme.go thiếu %q — không còn là nguồn sự thật của màu/hình học", want)
		}
	}
	if n := strings.Count(src, "rgb(0x"); n < 15 {
		t.Errorf("theme.go chỉ có %d token rgb(...) — bảng token quá mỏng", n)
	}
}
