package paths

import (
	"os"
	"path/filepath"
	"testing"
)

// scratch tạo thư mục tạm riêng cho mỗi test (dọn trước để kết quả không phụ thuộc lượt chạy trước).
func scratch(t *testing.T, tag string) string {
	t.Helper()
	dir := filepath.Join(os.TempDir(), "argx-paths-"+tag)
	if err := os.RemoveAll(dir); err != nil {
		t.Fatalf("dọn thư mục tạm: %v", err)
	}
	if err := os.MkdirAll(dir, 0o755); err != nil {
		t.Fatalf("tạo thư mục tạm: %v", err)
	}
	return dir
}

func writeFile(t *testing.T, path, content string) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		t.Fatalf("tạo thư mục cho %s: %v", path, err)
	}
	if err := os.WriteFile(path, []byte(content), 0o644); err != nil {
		t.Fatalf("ghi %s: %v", path, err)
	}
}

// RĂNG: `.env` ở gốc thư mục (bố cục GÓI PHÁT HÀNH) phải được nhận là gốc, với ArgxDir = chính thư mục
// đó — nhờ vậy `DATA_DIR=./data` rơi vào TRONG gói chứ không ra Desktop của máy đích.
// Không nhận `.env` ở gốc (chỉ nhận `argx/.env`) ⇒ test này ĐỎ, và bản phát hành không tìm ra cấu hình.
func TestFromNhanBoCucGoiPhatHanh(t *testing.T) {
	dir := scratch(t, "release")
	writeFile(t, filepath.Join(dir, EnvFileName), "MODE=PAPER\r\n")

	root, ok := from(dir)
	if !ok {
		t.Fatalf("phải nhận %s làm gốc (có %s)", dir, EnvFileName)
	}
	if root.Dir != dir || root.ArgxDir != dir {
		t.Errorf("gốc/argxDir sai: Dir=%q ArgxDir=%q (mong đợi cả hai = %q)", root.Dir, root.ArgxDir, dir)
	}
	if root.EnvPath != filepath.Join(dir, EnvFileName) {
		t.Errorf("EnvPath sai: %q", root.EnvPath)
	}
}

// RĂNG: bố cục DEV phải THẮNG khi cả hai tồn tại — một `.env` "lạc" ở gốc repo không được che `argx/.env`
// (chạy nhầm cấu hình = loại lỗi P8 đã bịt). Đảo thứ tự trong `from` ⇒ test này ĐỎ.
func TestFromUuTienBoCucDev(t *testing.T) {
	dir := scratch(t, "both")
	writeFile(t, filepath.Join(dir, "argx", ".env"), "MODE=PAPER\r\n")
	writeFile(t, filepath.Join(dir, EnvFileName), "MODE=LIVE\r\n")

	root, ok := from(dir)
	if !ok {
		t.Fatalf("phải nhận %s làm gốc", dir)
	}
	if root.EnvPath != filepath.Join(dir, "argx", ".env") {
		t.Fatalf("phải lấy `argx/.env` (dev), đang lấy %q", root.EnvPath)
	}
	if root.ArgxDir != filepath.Join(dir, "argx") {
		t.Fatalf("ArgxDir dev phải là `<gốc>/argx`, đang là %q", root.ArgxDir)
	}
}

// RĂNG: thư mục KHÔNG có cấu hình ⇒ không nhận (không được "đoán bừa" một thư mục trông hợp lý).
func TestFromKhongNhanThuMucRong(t *testing.T) {
	dir := scratch(t, "empty")
	if _, ok := from(dir); ok {
		t.Fatalf("thư mục rỗng không được nhận làm gốc")
	}
	// Thư mục `argx` RỖNG cũng không tính (thiếu file `.env`).
	writeFile(t, filepath.Join(dir, "argx", "khac.txt"), "x")
	if _, ok := from(dir); ok {
		t.Fatalf("`argx/` rỗng không được nhận làm gốc")
	}
}

// RĂNG: gói phát hành phải tìm ra `argx.exe` NẰM CẠNH vỏ, và ưu tiên nó hơn `target/release/api.exe`
// của bố cục dev (nếu không, bản copy sang máy khác sẽ không chạy nhân Rust nào).
func TestFindCoreExeUuTienCanhVo(t *testing.T) {
	dir := scratch(t, "core-release")
	writeFile(t, filepath.Join(dir, EnvFileName), "MODE=PAPER\r\n")
	releaseExe := filepath.Join(dir, "argx.exe")
	writeFile(t, releaseExe, "MZ gia lap")
	// Cả đường dev cũng có file: KHÔNG được thắng.
	writeFile(t, filepath.Join(dir, "target", "release", "api.exe"), "MZ dev gia lap")

	root, ok := from(dir)
	if !ok {
		t.Fatalf("phải nhận gốc gói phát hành")
	}
	found, probed := FindCoreExe(root, dir)
	if found != releaseExe {
		t.Fatalf("phải chọn %q, đang chọn %q (đã thử: %v)", releaseExe, found, probed)
	}
	if len(probed) != 7 {
		t.Fatalf("danh sách đã thử phải có 7 mục (ath_bot.exe, ath.exe, argx.exe), đang có %d: %v", len(probed), probed)
	}
}

// RĂNG: gói phát hành ưu tiên `ath_bot.exe` hơn `argx.exe`.
func TestFindCoreExeUuTienAthBotCanhVo(t *testing.T) {
	dir := scratch(t, "core-ath-release")
	writeFile(t, filepath.Join(dir, EnvFileName), "MODE=PAPER\r\n")
	athExe := filepath.Join(dir, "ath_bot.exe")
	writeFile(t, athExe, "MZ ath gia lap")
	argxExe := filepath.Join(dir, "argx.exe")
	writeFile(t, argxExe, "MZ argx gia lap")

	root, ok := from(dir)
	if !ok {
		t.Fatalf("phải nhận gốc gói phát hành")
	}
	found, probed := FindCoreExe(root, dir)
	if found != athExe {
		t.Fatalf("phải ưu tiên chọn %q, đang chọn %q (đã thử: %v)", athExe, found, probed)
	}
}

// RĂNG: bố cục DEV vẫn tìm ra `target/release/api.exe` khi không có `ath_bot.exe` hay `argx.exe` cạnh vỏ
// (giữ nguyên khả năng chạy vỏ từ `shell/bin/` trong lúc phát triển).
func TestFindCoreExeBoCucDev(t *testing.T) {
	dir := scratch(t, "core-dev")
	writeFile(t, filepath.Join(dir, "argx", ".env"), "MODE=PAPER\r\n")
	devExe := filepath.Join(dir, "target", "release", "api.exe")
	writeFile(t, devExe, "MZ dev gia lap")

	root, ok := from(dir)
	if !ok {
		t.Fatalf("phải nhận gốc dev")
	}
	shellDir := filepath.Join(dir, "shell", "bin")
	found, _ := FindCoreExe(root, shellDir)
	if found != devExe {
		t.Fatalf("phải chọn %q, đang chọn %q", devExe, found)
	}
}

// RĂNG: không có nhân nào ⇒ trả "" VÀ danh sách đã thử đầy đủ (vỏ hiện nguyên danh sách; nuốt mất danh
// sách = người dùng không biết cần copy file gì).
func TestFindCoreExeKhongThayThiTraDanhSachDaThu(t *testing.T) {
	dir := scratch(t, "core-missing")
	writeFile(t, filepath.Join(dir, "argx", ".env"), "MODE=PAPER\r\n")
	root, _ := from(dir)

	found, probed := FindCoreExe(root, filepath.Join(dir, "shell", "bin"))
	if found != "" {
		t.Fatalf("không có file nào mà vẫn trả %q", found)
	}
	if len(probed) != 7 {
		t.Fatalf("phải trả 7 đường dẫn đã thử, đang %d: %v", len(probed), probed)
	}
	for _, p := range probed {
		if p == "" {
			t.Fatalf("danh sách đã thử chứa chuỗi rỗng: %v", probed)
		}
	}
}

// RĂNG: đường tổng `Find(override)` phải đi đúng vào bố cục phát hành (launcher dùng `--root`), và bỏ qua
// cwd/.exe khi có override.
func TestFindVoiOverrideTroVaoGoiPhatHanh(t *testing.T) {
	dir := scratch(t, "find-release")
	writeFile(t, filepath.Join(dir, EnvFileName), "MODE=PAPER\r\n")
	root, ok := Find(dir)
	if !ok {
		t.Fatalf("Find(%q) phải tìm thấy cấu hình", dir)
	}
	if root.Dir != dir || root.EnvPath != filepath.Join(dir, EnvFileName) {
		t.Fatalf("Find trả sai: %+v", root)
	}
}
