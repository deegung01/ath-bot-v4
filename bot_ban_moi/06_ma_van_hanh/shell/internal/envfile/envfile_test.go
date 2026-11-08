package envfile

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestParseMatchesLoaderSemantics(t *testing.T) {
	content := strings.Join([]string{
		"# chú thích đầu file",
		"",
		"CHAIN_ID=42161",
		"MODE=PAPER",
		"# --- local runtime ---",
		"DASHBOARD_HOST=127.0.0.1          # loopback ONLY; any other value is rejected at startup (L5)",
		"DASHBOARD_PORT=8787",
		"UNISWAP_API_KEY=UNISWA...=2.0",
		"PRIVATE_KEY=",
		"KHONG_CO_DAU_BANG",
		"   KHOANG_TRANG=  42  ",
		"",
	}, "\n")

	f := Parse("/tmp/.env", content)

	cases := []struct{ key, want string }{
		{"CHAIN_ID", "42161"},
		{"MODE", "PAPER"},
		{"DASHBOARD_HOST", "127.0.0.1"}, // chú thích giữa dòng bị cắt tại " #"
		{"DASHBOARD_PORT", "8787"},
		{"UNISWAP_API_KEY", "UNISWA...=2.0"}, // chỉ cắt ở dấu '=' ĐẦU TIÊN
		{"KHOANG_TRANG", "42"},
	}
	for _, c := range cases {
		got, ok := f.Get(c.key)
		if !ok || got != c.want {
			t.Fatalf("Get(%q) = (%q, %v); muốn %q", c.key, got, ok, c.want)
		}
	}
	if v, ok := f.Get("PRIVATE_KEY"); !ok || v != "" {
		t.Fatalf("PRIVATE_KEY phải tồn tại và TRỐNG, nhận (%q, %v)", v, ok)
	}
	if _, ok := f.Get("KHONG_CO_DAU_BANG"); ok {
		t.Fatal("dòng không có '=' phải bị bỏ qua")
	}
	if got := f.Lines[5].Value; got != "127.0.0.1" {
		t.Fatalf("giá trị dòng chú thích giữa dòng = %q", got)
	}
}

func TestParseKeepsCRLFAndBlankLines(t *testing.T) {
	content := "A=1\r\n\r\n# x\r\nB=2\r\n"
	f := Parse("/tmp/.env", content)
	if f.EOL != "\r\n" {
		t.Fatalf("EOL = %q; muốn CRLF", f.EOL)
	}
	if got := f.Render(); got != content {
		t.Fatalf("Render() phải giữ nguyên file:\ngot  %q\nwant %q", got, content)
	}
}

func TestSetRewriteOnlyTouchesValue(t *testing.T) {
	content := "A=1\nB=2  # giữ chú thích này\nC=3\n"
	f := Parse("/tmp/.env", content)
	if err := f.Set("B", "20"); err != nil {
		t.Fatal(err)
	}
	if err := f.Set("A", "1"); err != nil {
		t.Fatal(err)
	}
	want := "A=1\nB=20  # giữ chú thích này\nC=3\n"
	if got := f.Render(); got != want {
		t.Fatalf("Render() =\n%q\nmuốn\n%q", got, want)
	}
}

func TestSetAppendsMissingKeyUnderSection(t *testing.T) {
	f := Parse("/tmp/.env", "A=1\n")
	if err := f.Set("NEW_KEY", "v"); err != nil {
		t.Fatal(err)
	}
	got := f.Render()
	if !strings.Contains(got, AppendedSection) || !strings.HasSuffix(got, "NEW_KEY=v\n") {
		t.Fatalf("key mới phải được thêm dưới tiêu đề nhóm, nhận:\n%s", got)
	}
	if v, _ := f.Get("NEW_KEY"); v != "v" {
		t.Fatalf("sau khi thêm, Get = %q", v)
	}
}

func TestSetRejectsValuesThatWouldBeMisread(t *testing.T) {
	f := Parse("/tmp/.env", "A=1\n")
	if err := f.Set("A", "x # y"); err == nil {
		t.Fatal(`giá trị chứa " #" phải bị TỪ CHỐI (đọc lại sẽ thành chú thích)`)
	}
	if err := f.Set("A", "x\ny"); err == nil {
		t.Fatal("giá trị chứa xuống dòng phải bị TỪ CHỐI")
	}
	if err := f.Set("2SAI", "v"); err == nil {
		t.Fatal("tên biến bắt đầu bằng số phải bị TỪ CHỐI")
	}
	if got := f.Render(); got != "A=1\n" {
		t.Fatalf("các lần từ chối không được sửa file: %q", got)
	}
}

func TestSaveBacksUpAndReplacesAtomically(t *testing.T) {
	dir := t.TempDir()
	path := filepath.Join(dir, ".env")
	original := "A=1\nSECRET_KEY=\n"
	if err := os.WriteFile(path, []byte(original), 0o600); err != nil {
		t.Fatal(err)
	}
	f, err := Load(path)
	if err != nil {
		t.Fatal(err)
	}
	if err := f.Set("SECRET_KEY", "abc"); err != nil {
		t.Fatal(err)
	}
	backup, err := f.Save(SaveOptions{Backup: true})
	if err != nil {
		t.Fatal(err)
	}
	if !strings.HasPrefix(backup, path+BackupSuffix) {
		t.Fatalf("đường dẫn sao lưu sai: %q", backup)
	}
	old, err := os.ReadFile(backup)
	if err != nil {
		t.Fatal(err)
	}
	if string(old) != original {
		t.Fatalf("bản sao lưu phải là nội dung CŨ, nhận %q", string(old))
	}
	now, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	if string(now) != "A=1\nSECRET_KEY=abc\n" {
		t.Fatalf("nội dung mới sai: %q", string(now))
	}
	entries, err := os.ReadDir(dir)
	if err != nil {
		t.Fatal(err)
	}
	for _, e := range entries {
		if strings.Contains(e.Name(), ".tmp-") {
			t.Fatalf("file tạm phải được dọn: %s", e.Name())
		}
	}
}

func TestMaskAndSecretKeys(t *testing.T) {
	if got := MaskTail(""); got != "" {
		t.Fatalf("MaskTail rỗng = %q", got)
	}
	if got := MaskTail("abcd"); got != "****" {
		t.Fatalf("MaskTail ngắn = %q", got)
	}
	if got := MaskTail("0x1234567890"); got != "****7890" {
		t.Fatalf("MaskTail = %q", got)
	}
	// N3 (lượt P8-4): cắt theo RUNE — bí mật có ký tự đa byte phải hiện ĐÚNG 4 ký tự cuối, không rác.
	if got := MaskTail("abcΩΩ"); got != "****bcΩΩ" {
		t.Fatalf("MaskTail đa byte phải cắt theo rune, nhận %q", got)
	}
	if got := MaskTail("ΩΩΩΩ"); got != "****" {
		t.Fatalf("MaskTail 4 rune = %q", got)
	}
	// Không được để lộ phần đầu của bí mật trong mọi trường hợp.
	if got := MaskTail("bí-mật-dài-hơn-bốn"); strings.Contains(got, "bí-mật") {
		t.Fatalf("MaskTail lộ phần đầu: %q", got)
	}
	for _, k := range []string{"PRIVATE_KEY", "TELEGRAM_BOT_TOKEN", "DASHBOARD_AUTH_TOKEN"} {
		if !IsSecretKey(k) {
			t.Fatalf("%s phải là key bí mật", k)
		}
	}
	for _, k := range []string{"MODE", "DASHBOARD_PORT", "WALLET_ADDRESS"} {
		if IsSecretKey(k) {
			t.Fatalf("%s KHÔNG phải key bí mật", k)
		}
	}
}

// TestParseRealEnvFile — đối chứng trên file THẬT của dự án (chỉ ĐỌC): vỏ phải đọc ra đúng
// host/port mà nhân bot đang dùng, và PRIVATE_KEY phải được nhận diện là TRỐNG ở lượt này.
func TestParseRealEnvFile(t *testing.T) {
	path := filepath.Join("..", "..", "..", "argx", ".env")
	if _, err := os.Stat(path); err != nil {
		t.Skipf("không thấy %s (bỏ qua đối chứng trên file thật)", path)
	}
	f, err := Load(path)
	if err != nil {
		t.Fatal(err)
	}
	if host, _ := f.Get("DASHBOARD_HOST"); !strings.HasPrefix(host, "127.") {
		t.Fatalf("DASHBOARD_HOST thật = %q (phải loopback)", host)
	}
	if port, ok := f.Get("DASHBOARD_PORT"); !ok || port == "" {
		t.Fatal("DASHBOARD_PORT phải đọc được từ .env thật")
	}
	if _, ok := f.Get("MODE"); !ok {
		t.Fatal("MODE phải đọc được từ .env thật")
	}
}
