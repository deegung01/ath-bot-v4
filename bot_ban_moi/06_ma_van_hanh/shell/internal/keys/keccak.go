// Package keys — phần MÃ HOÁ của màn "Khoá & kết nối" (P8-2b).
//
// Vì sao tự viết thay vì kéo thư viện ngoài: (a) brief yêu cầu ưu tiên thư viện Go thuần/bé và
// binary phải nhẹ, không kéo runtime; (b) chỉ cần ĐÚNG hai phép tính: keccak-256 và nhân vô hướng
// trên secp256k1 — đủ để tái tạo ngữ nghĩa `assertSignerMatches` của nhân bot (secp256k1 + keccak).
// Không có phụ thuộc mạng, không có module ngoài `stdlib`.
//
// Bất biến an toàn: package này chỉ nhận khoá QUA THAM SỐ, KHÔNG ghi log, KHÔNG lưu, KHÔNG in.
package keys

import (
	"encoding/binary"
	"math/bits"
)

// keccakF1600 — hoán vị Keccak-f[1600] (24 vòng), lane xếp theo chỉ số x + 5*y.
var keccakRoundConstants = [24]uint64{
	0x0000000000000001, 0x0000000000008082, 0x800000000000808a, 0x8000000080008000,
	0x000000000000808b, 0x0000000080000001, 0x8000000080008081, 0x8000000000008009,
	0x000000000000008a, 0x0000000000000088, 0x0000000080008009, 0x000000008000000a,
	0x000000008000808b, 0x800000000000008b, 0x8000000000008089, 0x8000000000008003,
	0x8000000000008002, 0x8000000000000080, 0x000000000000800a, 0x800000008000000a,
	0x8000000080008081, 0x8000000000008080, 0x0000000080000001, 0x8000000080008008,
}

// rho[x][y] — độ xoay của bước ρ (cùng quy ước chỉ số với hoán vị ở trên).
var keccakRho = [5][5]uint{
	{0, 36, 3, 41, 18},
	{1, 44, 10, 45, 2},
	{62, 6, 43, 15, 61},
	{28, 55, 25, 21, 56},
	{27, 20, 39, 8, 14},
}

func keccakF1600(a *[25]uint64) {
	var c, d [5]uint64
	var b [25]uint64
	for round := 0; round < 24; round++ {
		// θ
		for x := 0; x < 5; x++ {
			c[x] = a[x] ^ a[x+5] ^ a[x+10] ^ a[x+15] ^ a[x+20]
		}
		for x := 0; x < 5; x++ {
			d[x] = c[(x+4)%5] ^ bits.RotateLeft64(c[(x+1)%5], 1)
		}
		for x := 0; x < 5; x++ {
			for y := 0; y < 5; y++ {
				a[x+5*y] ^= d[x]
			}
		}
		// ρ và π
		for x := 0; x < 5; x++ {
			for y := 0; y < 5; y++ {
				b[y+5*((2*x+3*y)%5)] = bits.RotateLeft64(a[x+5*y], int(keccakRho[x][y]))
			}
		}
		// χ
		for x := 0; x < 5; x++ {
			for y := 0; y < 5; y++ {
				a[x+5*y] = b[x+5*y] ^ (^b[(x+1)%5+5*y] & b[(x+2)%5+5*y])
			}
		}
		// ι
		a[0] ^= keccakRoundConstants[round]
	}
}

// Keccak256 là keccak-256 "Ethereum" (rate 136 byte, pad 0x01…0x80 — KHÁC SHA3-256 dùng 0x06).
func Keccak256(data []byte) [32]byte {
	const rate = 136 // (1600 - 512) / 8
	var state [25]uint64

	buf := make([]byte, 0, len(data)+rate)
	buf = append(buf, data...)
	// pad10*1 của Keccak (không phải SHA-3): thêm 0x01 rồi 0x00… rồi 0x80 byte cuối.
	padLen := rate - (len(buf) % rate)
	if padLen == 1 {
		buf = append(buf, 0x81)
	} else {
		buf = append(buf, 0x01)
		for i := 0; i < padLen-2; i++ {
			buf = append(buf, 0x00)
		}
		buf = append(buf, 0x80)
	}

	for off := 0; off < len(buf); off += rate {
		for i := 0; i < rate/8; i++ {
			state[i] ^= binary.LittleEndian.Uint64(buf[off+i*8 : off+i*8+8])
		}
		keccakF1600(&state)
	}

	var out [32]byte
	for i := 0; i < 4; i++ {
		binary.LittleEndian.PutUint64(out[i*8:i*8+8], state[i])
	}
	return out
}
