package keys

import (
	"encoding/hex"
	"fmt"
	"math/big"
	"strings"
)

// AddressLength là số ký tự hex của một địa chỉ Ethereum (không kể "0x").
const AddressLength = 40

// ParsePrivateKey đọc khoá riêng: chấp nhận `0x` + 1..64 ký tự hex; phải nằm trong [1, N-1].
//
// Khoá NGẮN hơn 64 hex được PAD SỐ 0 vào TRƯỚC đến đủ 64 — chuẩn big.Int SetString (big.Int bỏ số 0
// đầu nên `abc123` ≡ `000…abc123`). Vẫn NGHIÊM với hex sai: ký tự không phải hex, chuỗi rỗng, dài
// hơn 64, hoặc giá trị ngoài [1, N-1] ⇒ TỪ CHỐI (chỉ pad-zero chuỗi ĐÚNG hex, không "sửa" hex sai).
func ParsePrivateKey(raw string) (*big.Int, error) {
	s := strings.TrimSpace(raw)
	if s == "" {
		return nil, fmt.Errorf("khoá riêng trống")
	}
	if strings.HasPrefix(s, "0x") || strings.HasPrefix(s, "0X") {
		s = s[2:]
	}
	if s == "" {
		return nil, fmt.Errorf("khoá riêng trống")
	}
	if len(s) > 64 {
		return nil, fmt.Errorf("khoá riêng quá dài: tối đa %d ký tự hex (nhận %d)", 64, len(s))
	}
	// Pad SỐ 0 vào TRƯỚC tới đủ 64 hex (1..64 đều nhận); padding không đổi giá trị big.Int.
	s = strings.Repeat("0", 64-len(s)) + s
	if _, err := hex.DecodeString(s); err != nil {
		return nil, fmt.Errorf("khoá riêng có ký tự không phải hex")
	}
	k, ok := new(big.Int).SetString(s, 16)
	if !ok {
		return nil, fmt.Errorf("khoá riêng không đọc được")
	}
	if k.Sign() == 0 || k.Cmp(N) >= 0 {
		return nil, fmt.Errorf("khoá riêng ngoài khoảng hợp lệ 1..N-1 của secp256k1")
	}
	return k, nil
}

// UncompressedPublicKey trả khoá công khai dạng 65 byte (0x04 ‖ X ‖ Y).
func UncompressedPublicKey(privateKey *big.Int) []byte {
	pt := ScalarMult(privateKey, G)
	out := make([]byte, 65)
	out[0] = 0x04
	pt.X.FillBytes(out[1:33])
	pt.Y.FillBytes(out[33:65])
	return out
}

// AddressBytes trả 20 byte địa chỉ Ethereum: 12 byte cuối của keccak256(pub[1:]).
func AddressBytes(privateKey *big.Int) []byte {
	pub := UncompressedPublicKey(privateKey)
	hash := Keccak256(pub[1:])
	return hash[12:32]
}

// EIP55Checksum chuyển địa chỉ (0x + 40 hex) sang dạng có checksum EIP-55.
func EIP55Checksum(address string) (string, error) {
	lower, err := normalizeAddress(address)
	if err != nil {
		return "", err
	}
	hash := Keccak256([]byte(lower))
	out := []byte("0x" + lower)
	for i := 0; i < AddressLength; i++ {
		c := lower[i]
		if c < 'a' || c > 'f' {
			continue
		}
		nibble := hash[i/2]
		if i%2 == 0 {
			nibble >>= 4
		} else {
			nibble &= 0x0f
		}
		if nibble >= 8 {
			out[2+i] = c - 32
		}
	}
	return string(out), nil
}

func normalizeAddress(address string) (string, error) {
	s := strings.TrimSpace(address)
	if strings.HasPrefix(s, "0x") || strings.HasPrefix(s, "0X") {
		s = s[2:]
	}
	if len(s) != AddressLength {
		return "", fmt.Errorf("địa chỉ ví phải có %d ký tự hex (nhận %d)", AddressLength, len(s))
	}
	if _, err := hex.DecodeString(s); err != nil {
		return "", fmt.Errorf("địa chỉ ví có ký tự không phải hex")
	}
	return strings.ToLower(s), nil
}

// NormalizeAddress trả địa chỉ thường (chữ thường, có 0x) — dùng để so khớp KHÔNG phân biệt hoa thường.
func NormalizeAddress(address string) (string, error) {
	lower, err := normalizeAddress(address)
	if err != nil {
		return "", err
	}
	return "0x" + lower, nil
}

// AddressFromKeyHex suy địa chỉ (có checksum EIP-55) từ khoá riêng dạng chuỗi hex.
func AddressFromKeyHex(keyHex string) (string, error) {
	k, err := ParsePrivateKey(keyHex)
	if err != nil {
		return "", err
	}
	return EIP55Checksum("0x" + hex.EncodeToString(AddressBytes(k)))
}

// SameAddress so hai địa chỉ KHÔNG phân biệt hoa thường.
func SameAddress(a, b string) bool {
	na, err1 := NormalizeAddress(a)
	nb, err2 := NormalizeAddress(b)
	if err1 != nil || err2 != nil {
		return false
	}
	return na == nb
}

// ClassifyCode phân loại mã trả về của `eth_getCode` cho một địa chỉ ví (§P8-2b mục 3).
//   - "0x"        ⇒ ví EOA thường (bot ký được)
//   - "0xef0100…" ⇒ uỷ nhiệm EIP-7702 (ví hợp đồng — CẢNH BÁO, không dùng để ký như EOA)
//   - còn lại     ⇒ hợp đồng (CẢNH BÁO)
func ClassifyCode(code string) string {
	c := strings.TrimSpace(code)
	switch {
	case c == "" || c == "0x":
		return "EOA"
	case strings.HasPrefix(strings.ToLower(c), "0xef0100"):
		return "EIP7702"
	default:
		return "CONTRACT"
	}
}
