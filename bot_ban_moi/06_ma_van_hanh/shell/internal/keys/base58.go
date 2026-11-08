package keys

import (
	"bytes"
	"errors"
	"math/big"
)

// Base58Alphabet là bảng ký tự Base58 chuẩn của Bitcoin và Solana.
const Base58Alphabet = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz"

var (
	bigZero = big.NewInt(0)
	big58   = big.NewInt(58)
)

// EncodeBase58 mã hoá mảng byte thành chuỗi Base58.
func EncodeBase58(input []byte) string {
	if len(input) == 0 {
		return ""
	}

	// Đếm số byte 0 ở đầu (được mã hoá thành '1' trong Base58)
	zeroCount := 0
	for zeroCount < len(input) && input[zeroCount] == 0 {
		zeroCount++
	}

	num := new(big.Int).SetBytes(input)
	var encoded []byte

	mod := new(big.Int)
	for num.Cmp(bigZero) > 0 {
		num.DivMod(num, big58, mod)
		encoded = append(encoded, Base58Alphabet[mod.Int64()])
	}

	// Đảo ngược chuỗi kết quả vì các số dư được thêm từ hàng đơn vị
	for i, j := 0, len(encoded)-1; i < j; i, j = i+1, j-1 {
		encoded[i], encoded[j] = encoded[j], encoded[i]
	}

	// Thêm các ký tự '1' tương ứng với các byte 0 ở đầu
	prefix := bytes.Repeat([]byte{Base58Alphabet[0]}, zeroCount)
	return string(append(prefix, encoded...))
}

// DecodeBase58 giải mã chuỗi Base58 thành mảng byte.
func DecodeBase58(input string) ([]byte, error) {
	if len(input) == 0 {
		return nil, errors.New("chuỗi base58 trống")
	}

	// Đếm số ký tự '1' ở đầu
	zeroCount := 0
	for zeroCount < len(input) && input[zeroCount] == Base58Alphabet[0] {
		zeroCount++
	}

	num := big.NewInt(0)
	for _, c := range input {
		idx := -1
		for i := 0; i < len(Base58Alphabet); i++ {
			if rune(Base58Alphabet[i]) == c {
				idx = i
				break
			}
		}
		if idx == -1 {
			return nil, errors.New("ký tự không thuộc bảng Base58")
		}
		num.Mul(num, big58)
		num.Add(num, big.NewInt(int64(idx)))
	}

	rawBytes := num.Bytes()
	result := make([]byte, zeroCount+len(rawBytes))
	copy(result[zeroCount:], rawBytes)
	return result, nil
}
