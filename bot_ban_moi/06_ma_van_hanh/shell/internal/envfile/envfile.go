// Package envfile — đọc/ghi `argx/.env` mà KHÔNG phá file.
//
// Vì sao phải có package riêng: `.env` là nơi chứa BÍ MẬT và là file nhân bot đọc lúc khởi động.
// Một lần ghi ẩu (mất dòng, mất chú thích, sai kiểu xuống dòng, ghi nửa vời khi tiến trình bị tắt)
// là mất tiền hoặc làm bot không khởi động được. Nên: đọc theo ĐÚNG ngữ nghĩa `src/config/load.ts`,
// ghi thì giữ nguyên từng byte của mọi dòng không liên quan, và ghi NGUYÊN TỬ (file tạm + rename).
//
// Ngữ nghĩa ĐỌC (trùng `argx/src/config/load.ts`):
//   - bỏ dòng trống và dòng bắt đầu bằng '#' (sau khi trim);
//   - tách tại dấu '=' ĐẦU TIÊN; key/value đều trim;
//   - cắt chú thích giữa dòng tại " #" ĐẦU TIÊN (chỉ khi có dấu cách trước '#');
//   - dòng không có '=' bị bỏ qua.
package envfile

import (
	"fmt"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"time"
)

const (
	// BackupStampLayout khớp tên backup đã có trong repo (vd `.env.bak.20261014_161143`).
	BackupStampLayout = "20060102_150405"
	// BackupSuffix là hậu tố của file sao lưu.
	BackupSuffix = ".bak."
	// AppendedSection là tiêu đề chèn trước nhóm key do vỏ thêm vào (khi key chưa có trong file).
	AppendedSection = "# --- thêm bởi vỏ ATH Bot (P8-2b) ---"
)

// Line là một dòng của `.env` (KHÔNG kèm ký tự xuống dòng).
type Line struct {
	Raw   string // nguyên văn, không kèm EOL
	Key   string // "" nếu là dòng trống/chú thích/không có '='
	Value string // giá trị đã bóc chú thích giữa dòng + trim
}

// File là `.env` đã bóc tách, giữ nguyên thứ tự dòng gốc.
type File struct {
	Path     string
	Lines    []Line
	EOL      string // "\r\n" hoặc "\n"
	finalEOL bool   // file gốc kết thúc bằng ký tự xuống dòng
	// appendStart = chỉ số dòng đầu tiên do vỏ THÊM vào (-1 nếu chưa thêm dòng nào).
	appendStart int
}

// splitLine bóc (key, value) của một dòng theo ngữ nghĩa `load.ts`.
func splitLine(raw string) (string, string) {
	s := strings.TrimSpace(raw)
	if s == "" || strings.HasPrefix(s, "#") {
		return "", ""
	}
	eq := strings.Index(s, "=")
	if eq < 0 {
		return "", ""
	}
	key := strings.TrimSpace(s[:eq])
	if key == "" {
		return "", ""
	}
	val := strings.TrimSpace(s[eq+1:])
	if h := strings.Index(val, " #"); h >= 0 {
		val = strings.TrimSpace(val[:h])
	}
	return key, val
}

// Parse bóc tách nội dung `.env` (hàm THUẦN — test được, không chạm đĩa).
func Parse(path, content string) *File {
	eol := "\n"
	if strings.Contains(content, "\r\n") {
		eol = "\r\n"
	}
	normalized := strings.ReplaceAll(content, "\r\n", "\n")
	finalEOL := strings.HasSuffix(normalized, "\n")
	body := strings.TrimSuffix(normalized, "\n")

	f := &File{Path: path, EOL: eol, finalEOL: finalEOL, appendStart: -1}
	if body == "" {
		return f
	}
	for _, raw := range strings.Split(body, "\n") {
		key, val := splitLine(raw)
		f.Lines = append(f.Lines, Line{Raw: raw, Key: key, Value: val})
	}
	return f
}

// Load đọc `.env` từ đĩa.
func Load(path string) (*File, error) {
	raw, err := os.ReadFile(path)
	if err != nil {
		return nil, fmt.Errorf("không đọc được %s: %w", path, err)
	}
	return Parse(path, string(raw)), nil
}

// Get trả giá trị HIỆU LỰC của key (lần xuất hiện CUỐI — giống map ghi đè của `load.ts`).
func (f *File) Get(key string) (string, bool) {
	idx := f.indexOf(key)
	if idx < 0 {
		return "", false
	}
	return f.Lines[idx].Value, true
}

// Keys trả danh sách key hiệu lực (giữ thứ tự xuất hiện, bỏ trùng).
func (f *File) Keys() []string {
	seen := map[string]bool{}
	out := []string{}
	for _, ln := range f.Lines {
		if ln.Key == "" || seen[ln.Key] {
			continue
		}
		seen[ln.Key] = true
		out = append(out, ln.Key)
	}
	return out
}

func (f *File) indexOf(key string) int {
	idx := -1
	for i, ln := range f.Lines {
		if ln.Key == key {
			idx = i
		}
	}
	return idx
}

// ValidateKey kiểm tên biến: giống `[A-Za-z_][A-Za-z0-9_]*`.
func ValidateKey(key string) error {
	if key == "" {
		return fmt.Errorf("tên biến rỗng")
	}
	for i, r := range key {
		ok := r == '_' || (r >= 'A' && r <= 'Z') || (r >= 'a' && r <= 'z') || (i > 0 && r >= '0' && r <= '9')
		if !ok {
			return fmt.Errorf("tên biến %q không hợp lệ (chỉ A-Z a-z 0-9 _ , không bắt đầu bằng số)", key)
		}
	}
	return nil
}

// ValidateValue chặn giá trị sẽ bị hiểu SAI khi đọc lại (xuống dòng, hoặc chuỗi " #" bị coi là
// chú thích) — thà từ chối còn hơn ghi vào rồi bot đọc ra giá trị khác.
func ValidateValue(value string) error {
	if strings.ContainsAny(value, "\r\n") {
		return fmt.Errorf("giá trị chứa ký tự xuống dòng")
	}
	if strings.Contains(value, " #") {
		return fmt.Errorf(`giá trị chứa " #" — khi đọc lại sẽ bị cắt thành chú thích`)
	}
	return nil
}

// Set đổi giá trị của key: chỉ thay ĐÚNG phần giá trị, giữ nguyên phần chú thích giữa dòng, giữ
// nguyên MỌI dòng khác. Key chưa có ⇒ thêm vào cuối file (dưới tiêu đề nhóm của vỏ).
func (f *File) Set(key, value string) error {
	if err := ValidateKey(key); err != nil {
		return err
	}
	value = strings.TrimSpace(value)
	if err := ValidateValue(value); err != nil {
		return fmt.Errorf("%s: %w", key, err)
	}
	idx := f.indexOf(key)
	if idx < 0 {
		if f.appendStart < 0 {
			f.appendStart = len(f.Lines)
			if len(f.Lines) > 0 && strings.TrimSpace(f.Lines[len(f.Lines)-1].Raw) != "" {
				f.Lines = append(f.Lines, Line{Raw: ""})
			}
			f.Lines = append(f.Lines, Line{Raw: AppendedSection})
		}
		raw := key + "=" + value
		f.Lines = append(f.Lines, Line{Raw: raw, Key: key, Value: value})
		return nil
	}
	raw := f.Lines[idx].Raw
	prefix, tail := splitRawValue(raw)
	f.Lines[idx].Raw = prefix + value + tail
	f.Lines[idx].Value = value
	return nil
}

// splitRawValue tách một dòng `KEY=<giá trị><khoảng trắng># chú thích` thành phần ĐẦU (tới hết dấu
// '=' ĐẦU TIÊN) và phần ĐUÔI giữ nguyên từng ký tự (khoảng trắng + chú thích, rỗng nếu không có).
// Quy ước "chú thích" giống hệt `load.ts`: chỉ tính khi '#' đứng sau khoảng trắng.
func splitRawValue(raw string) (string, string) {
	eq := strings.Index(raw, "=")
	if eq < 0 {
		return raw, ""
	}
	rest := raw[eq+1:]
	hash := -1
	for i := 1; i < len(rest); i++ {
		if rest[i] == '#' && (rest[i-1] == ' ' || rest[i-1] == '	') {
			hash = i
			break
		}
	}
	if hash < 0 {
		return raw[:eq+1], ""
	}
	ws := hash
	for ws > 0 && (rest[ws-1] == ' ' || rest[ws-1] == '	') {
		ws--
	}
	return raw[:eq+1], rest[ws:]
}

// SetMany áp nhiều thay đổi theo thứ tự TÊN BIẾN (kết quả tất định, dễ so diff).
func (f *File) SetMany(updates map[string]string) error {
	keys := make([]string, 0, len(updates))
	for k := range updates {
		keys = append(keys, k)
	}
	sortStrings(keys)
	for _, k := range keys {
		if err := f.Set(k, updates[k]); err != nil {
			return err
		}
	}
	return nil
}

func sortStrings(s []string) {
	for i := 1; i < len(s); i++ {
		for j := i; j > 0 && s[j] < s[j-1]; j-- {
			s[j], s[j-1] = s[j-1], s[j]
		}
	}
}

// Render dựng lại nội dung file (đúng EOL gốc, đúng số dòng).
func (f *File) Render() string {
	parts := make([]string, 0, len(f.Lines))
	for _, ln := range f.Lines {
		parts = append(parts, ln.Raw)
	}
	out := strings.Join(parts, f.EOL)
	if f.finalEOL && len(parts) > 0 {
		out += f.EOL
	}
	return out
}

// SaveOptions điều khiển cách ghi.
type SaveOptions struct {
	// Backup = true ⇒ copy `.env` hiện tại sang `.env.bak.<timestamp>` TRƯỚC khi thay thế.
	Backup bool
	// Now cho phép test chốt mốc thời gian của tên backup (mặc định time.Now).
	Now func() time.Time
}

// Save ghi NGUYÊN TỬ: file tạm cùng thư mục → fsync → (sao lưu) → rename đè.
// Trả về đường dẫn file sao lưu (rỗng nếu không sao lưu).
func (f *File) Save(opts SaveOptions) (string, error) {
	if f.Path == "" {
		return "", fmt.Errorf("chưa biết đường dẫn .env")
	}
	dir := filepath.Dir(f.Path)
	tmp := filepath.Join(dir, "."+filepath.Base(f.Path)+".tmp-"+strconv.Itoa(os.Getpid()))
	content := f.Render()
	if err := writeFileSync(tmp, content); err != nil {
		return "", err
	}
	backupPath := ""
	if _, err := os.Stat(f.Path); err == nil {
		if opts.Backup {
			now := time.Now
			if opts.Now != nil {
				now = opts.Now
			}
			backupPath = f.Path + BackupSuffix + now().Format(BackupStampLayout)
			old, err := os.ReadFile(f.Path)
			if err != nil {
				_ = os.Remove(tmp)
				return "", fmt.Errorf("không đọc được bản cũ để sao lưu: %w", err)
			}
			if err := writeFileSync(backupPath, string(old)); err != nil {
				_ = os.Remove(tmp)
				return "", fmt.Errorf("không ghi được bản sao lưu %s: %w", backupPath, err)
			}
		}
	}
	if err := os.Rename(tmp, f.Path); err != nil {
		_ = os.Remove(tmp)
		return "", fmt.Errorf("không thay thế được %s: %w", f.Path, err)
	}
	f.finalEOL = strings.HasSuffix(content, f.EOL)
	return backupPath, nil
}

func writeFileSync(path, content string) error {
	fh, err := os.OpenFile(path, os.O_CREATE|os.O_TRUNC|os.O_WRONLY, 0o600)
	if err != nil {
		return err
	}
	if _, err := fh.WriteString(content); err != nil {
		_ = fh.Close()
		_ = os.Remove(path)
		return err
	}
	if err := fh.Sync(); err != nil {
		_ = fh.Close()
		_ = os.Remove(path)
		return err
	}
	return fh.Close()
}

// MaskTail che giá trị bí mật, chỉ để lại 4 KÝ TỰ cuối (dùng cho phần HIỂN THỊ).
// N3 (lượt P8-4): cắt theo RUNE, không theo byte — bí mật chứa ký tự đa byte (UTF-8) mà cắt byte thì
// phần hiện ra là rác (nửa ký tự) chứ không phải 4 ký tự cuối.
func MaskTail(value string) string {
	if value == "" {
		return ""
	}
	r := []rune(value)
	if len(r) <= 4 {
		return "****"
	}
	return "****" + string(r[len(r)-4:])
}

// IsSecretKey cho biết key nào là bí mật ⇒ UI/log TUYỆT ĐỐI không được in giá trị.
func IsSecretKey(key string) bool {
	upper := strings.ToUpper(key)
	switch upper {
	case "PRIVATE_KEY", "TELEGRAM_BOT_TOKEN", "DASHBOARD_AUTH_TOKEN", "UNISWAP_API_KEY":
		return true
	}
	return strings.HasSuffix(upper, "_SECRET") || strings.HasSuffix(upper, "_PRIVATE_KEY")
}
