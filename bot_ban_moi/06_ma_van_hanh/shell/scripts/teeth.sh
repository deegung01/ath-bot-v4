#!/usr/bin/env bash
# teeth.sh — BẰNG CHỨNG "TEST CÓ RĂNG" cho vỏ Go (bản copy: đảo hành vi ⇒ test phải ĐỎ).
#
# Cách làm (theo BRIEF_TEMPLATE §3): copy `shell/` sang scratch, mỗi ca MỘT phép đảo nhỏ về hành vi
# SAI, chạy `go test ./...`, ghi lại SỐ TEST ĐỎ + tên; sau đó KHÔI PHỤC bản nguyên rồi sang ca kế.
# Không sửa file thật trong dự án.
set -uo pipefail
export PATH="$HOME/go-toolchain/go/bin:$PATH"
PROJ="C:/Users/Admin/Documents/local bot trade"
BASE="$HOME/AppData/Local/hermes/profiles/code/cache/scratch/p8-2/teeth"
OUT="$HOME/AppData/Local/hermes/profiles/code/cache/scratch/p8-2/evidence/teeth-go.txt"
mkdir -p "$(dirname "$OUT")"
rm -rf "$BASE"; mkdir -p "$BASE"
mkdir -p "$BASE/shell"
tar -C "$PROJ/shell" --exclude=bin --exclude=logs -cf - . | tar -C "$BASE/shell" -xf -
cp -r "$BASE/shell" "$BASE/shell-pristine"
cd "$BASE/shell"

echo "=== đối chứng: bản NGUYÊN (kỳ vọng XANH) ===" | tee "$OUT"
go test ./... 2>&1 | tee -a "$OUT" | tail -3

run_case() {
  local name="$1"; shift
  local desc="$1"; shift
  python - "$@" <<'PY'
import sys, pathlib
parts = sys.argv[1:]
for i in range(0, len(parts), 3):
    path, old, new = parts[i], parts[i+1], parts[i+2]
    p = pathlib.Path(path)
    s = p.read_text(encoding='utf-8')
    if old not in s:
        print(f"!! KHÔNG tìm thấy chuỗi để đảo trong {path}")
        sys.exit(3)
    p.write_text(s.replace(old, new, 1), encoding='utf-8')
PY
  if [ $? -ne 0 ]; then echo "CA $name: LỖI áp phép đảo" | tee -a "$OUT"; return; fi
  echo "" | tee -a "$OUT"
  echo "=== CA $name: $desc ===" | tee -a "$OUT"
  go test ./... 2>&1 | grep -E "^(ok|FAIL|---)" | tee -a "$OUT" | tail -20
  local red
  red=$(go test ./... 2>&1 | grep -c "^--- FAIL")
  echo "⇒ CA $name: $red test ĐỎ" | tee -a "$OUT"
  rm -rf "$BASE/shell"; cp -r "$BASE/shell-pristine" "$BASE/shell"
}

run_case T1 "envfile: KHÔNG cắt chú thích giữa dòng (đọc sai .env)" \
  internal/envfile/envfile.go 'if h := strings.Index(val, " #"); h >= 0 {' 'if h := -1; h >= 0 {'
run_case T2 "envfile: Set() ghi đè cả dòng (mất chú thích cuối dòng)" \
  internal/envfile/envfile.go 'prefix, tail := splitRawValue(raw)' 'prefix, tail := raw, ""'
run_case T3 "envfile: Save() KHÔNG sao lưu trước khi ghi" \
  internal/envfile/envfile.go 'if opts.Backup {' 'if false && opts.Backup {'
run_case T4 "dashurl: coi MỌI host là loopback (mở dashboard ra ngoài, phạm L5)" \
  internal/dashurl/dashurl.go 'func IsLoopbackHost(host string) bool {' 'func IsLoopbackHost(host string) bool { return true; // đảo hành vi'
run_case T5 "keys: đệm keccak kiểu SHA-3 (0x06) thay vì keccak (0x01)" \
  internal/keys/keccak.go 'buf = append(buf, 0x01)' 'buf = append(buf, 0x06)'
run_case T6 "keys: lấy SAI 20 byte cuối của hash làm địa chỉ" \
  internal/keys/address.go 'return hash[12:32]' 'return hash[11:31]'
run_case T7 "botstate: lấy dòng paper_status ĐẦU TIÊN thay vì cuối cùng" \
  internal/botstate/botstate.go 'for i := len(lines) - 1; i >= 0; i-- {' 'for i := 0; i < len(lines); i++ {'
run_case T8 "settings: BỎ kiểm khoá↔ví trước khi ghi (lỗi mất tiền)" \
  internal/settings/settings.go '} else if !keys.SameAddress(derived, wallet) {' '} else if false && !keys.SameAddress(derived, wallet) {'
run_case T9 "settings: checklist LIVE luôn XANH (mở nút Bật LIVE khi thiếu điều kiện)" \
  internal/settings/settings.go 'func LiveReady(checks []Check) bool {' 'func LiveReady(checks []Check) bool { return true; // đảo hành vi'

rm -rf "$BASE/shell"; cp -r "$BASE/shell-pristine" "$BASE/shell"
echo "" | tee -a "$OUT"
echo "=== khôi phục bản nguyên rồi chạy lại (kỳ vọng XANH) ===" | tee -a "$OUT"
cd "$BASE/shell" && go test ./... 2>&1 | tee -a "$OUT" | tail -6
