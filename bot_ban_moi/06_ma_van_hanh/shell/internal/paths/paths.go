// Package paths — tìm GỐC dự án ATH Bot, file cấu hình, và NHÂN RUST (`argx.exe`).
//
// Vỏ chạy được ở HAI bố cục (P9-7 thêm bố cục thứ hai):
//   - DEV:       `<gốc repo>/shell/bin/argx-shell.exe`, cấu hình `<gốc repo>/argx/.env`,
//     nhân Rust ở `<gốc repo>/target/release/api.exe`;
//   - PHÁT HÀNH: `<gói>/argx-shell.exe` + `<gói>/argx.exe` + `<gói>/.env` + `<gói>/dashboard/dist`
//     (copy cả thư mục sang máy khác là chạy, KHÔNG cần Rust/Node).
//
// ⇒ Gốc phải được TÌM theo sự tồn tại của file cấu hình, không hardcode đường dẫn của máy nào.
package paths

import (
	"os"
	"path/filepath"
)

// EnvFileName là tên file cấu hình trong GÓI PHÁT HÀNH (nằm ngay cạnh `.exe`).
const EnvFileName = ".env"

// Root là các đường dẫn của một dự án ATH Bot đã tìm thấy.
type Root struct {
	// Dir là gốc dự án (chứa `argx/` + `shell/` ở bố cục dev; là chính thư mục phát hành ở bố cục P9-7).
	Dir string
	// ArgxDir là nơi bot để dữ liệu/cấu hình: `<Dir>/argx` (dev) hoặc `<Dir>` (phát hành).
	ArgxDir string
	// EnvPath là file cấu hình: `<Dir>/argx/.env` (dev) hoặc `<Dir>/.env` (phát hành).
	EnvPath string
}

// Find tìm gốc dự án: bắt đầu từ thư mục chạy (và thư mục chứa .exe), đi lên tối đa `up` cấp, nhận
// thư mục đầu tiên có `argx/.env`. `override` (nếu khác rỗng) được ưu tiên tuyệt đối.
func Find(override string, extra ...string) (Root, bool) {
	if override != "" {
		return from(override)
	}
	starts := []string{}
	if exe, err := os.Executable(); err == nil {
		starts = append(starts, filepath.Dir(exe))
	}
	if wd, err := os.Getwd(); err == nil {
		starts = append(starts, wd)
	}
	starts = append(starts, extra...)
	for _, s := range starts {
		cur := s
		for i := 0; i < 5; i++ {
			if r, ok := from(cur); ok {
				return r, true
			}
			parent := filepath.Dir(cur)
			if parent == cur {
				break
			}
			cur = parent
		}
	}
	return Root{}, false
}

// from nhận `dir` làm gốc nếu nó chứa file cấu hình.
//
// Bố cục DEV được xét TRƯỚC: nếu đảo thứ tự, một `.env` "lạc" ở gốc repo sẽ che mất `argx/.env` thật —
// đúng loại lỗi "chạy nhầm cấu hình" mà P8 đã phải bịt (khoá trong file này, checklist lại đọc file kia).
func from(dir string) (Root, bool) {
	abs, err := filepath.Abs(dir)
	if err != nil {
		return Root{}, false
	}
	athEnv := filepath.Join(abs, "ath_bot", ".env")
	if isFile(athEnv) {
		return Root{Dir: abs, ArgxDir: filepath.Join(abs, "ath_bot"), EnvPath: athEnv}, true
	}
	devEnv := filepath.Join(abs, "argx", ".env")
	if isFile(devEnv) {
		return Root{Dir: abs, ArgxDir: filepath.Join(abs, "argx"), EnvPath: devEnv}, true
	}
	releaseEnv := filepath.Join(abs, EnvFileName)
	if isFile(releaseEnv) {
		// GÓI PHÁT HÀNH: `.env` nằm ngay cạnh `.exe` ⇒ gốc = chính thư mục đó, nên `DATA_DIR=./data`
		// rơi vào TRONG thư mục phát hành (không ghi ra Desktop/Documents của máy đích).
		return Root{Dir: abs, ArgxDir: abs, EnvPath: releaseEnv}, true
	}
	return Root{}, false
}

// Exists trả true nếu đường dẫn tồn tại (dùng để kiểm `dist/...` đã build chưa).
func Exists(path string) bool {
	_, err := os.Stat(path)
	return err == nil
}

// isFile trả true nếu đường dẫn tồn tại và KHÔNG phải thư mục.
func isFile(path string) bool {
	st, err := os.Stat(path)
	return err == nil && !st.IsDir()
}

// CoreExeCandidates liệt kê các vị trí có thể có NHÂN RUST, theo thứ tự ưu tiên:
//
//  1. `<shellExeDir>/ath_bot.exe` / `ath.exe` / `argx.exe` — gói phát hành;
//  2. `<root.Dir>/ath_bot.exe` / `ath.exe` / `argx.exe`     — gói phát hành khi vỏ nằm trong thư mục con;
//  3. `<root.Dir>/target/release/api.exe`                   — bố cục DEV (`cargo build --release -p api`).
//
// Trả DANH SÁCH theo thứ tự đó để thông báo lỗi nói đúng chỗ đã thử, không nói chung chung.
func CoreExeCandidates(root Root, shellExeDir string) []string {
	candidates := []string{}
	if shellExeDir != "" {
		candidates = append(candidates,
			filepath.Join(shellExeDir, "ath_bot.exe"),
			filepath.Join(shellExeDir, "ath.exe"),
			filepath.Join(shellExeDir, "argx.exe"),
		)
	}
	if root.Dir != "" {
		candidates = append(candidates,
			filepath.Join(root.Dir, "ath_bot.exe"),
			filepath.Join(root.Dir, "ath.exe"),
			filepath.Join(root.Dir, "argx.exe"),
			filepath.Join(root.Dir, "target", "release", "api.exe"),
		)
	}
	return candidates
}

// FindCoreExe trả đường dẫn nhân Rust đầu tiên TỒN TẠI, kèm danh sách đã thử (theo thứ tự ưu tiên).
// Không tìm thấy ⇒ trả `""` + danh sách đó (vỏ hiện nguyên danh sách cho người dùng).
func FindCoreExe(root Root, shellExeDir string) (found string, probed []string) {
	probed = CoreExeCandidates(root, shellExeDir)
	for _, candidate := range probed {
		if isFile(candidate) {
			return candidate, probed
		}
	}
	return "", probed
}
