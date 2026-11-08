package keys

import (
	"crypto/ed25519"
	"fmt"
	"strings"
)

// IsValidSolanaAddress kiểm tra một chuỗi có phải là địa chỉ ví Solana hợp lệ:
// - Độ dài chuỗi từ 32 đến 44 ký tự Base58.
// - Chỉ chứa ký tự trong bảng Base58.
// - Khi giải mã Base58 trả về đúng 32 bytes (public key ed25519).
func IsValidSolanaAddress(addr string) bool {
	s := strings.TrimSpace(addr)
	if len(s) < 32 || len(s) > 44 {
		return false
	}
	bytes, err := DecodeBase58(s)
	if err != nil {
		return false
	}
	return len(bytes) == 32
}

// ValidateAddressForNetwork kiểm tra tính hợp lệ của địa chỉ ví dựa theo mạng (arbitrum hoặc solana).
func ValidateAddressForNetwork(network, address string) error {
	addr := strings.TrimSpace(address)
	if addr == "" {
		return fmt.Errorf("địa chỉ ví trống")
	}

	net := strings.ToLower(strings.TrimSpace(network))
	if net == "solana" {
		if !IsValidSolanaAddress(addr) {
			return fmt.Errorf("địa chỉ ví Solana không hợp lệ (phải là Base58 32-44 ký tự, giải mã đúng 32 byte)")
		}
		return nil
	}

	// Mặc định hoặc Arbitrum One (EVM)
	_, err := NormalizeAddress(addr)
	if err != nil {
		return fmt.Errorf("địa chỉ ví EVM/Arbitrum không hợp lệ: %w", err)
	}
	return nil
}

// SolanaAddressFromKeyBase58 suy địa chỉ công khai từ private key Solana dạng Base58.
// Hỗ trợ cả private key 64 byte (keypair) và 32 byte (seed).
func SolanaAddressFromKeyBase58(keyStr string) (string, error) {
	k := strings.TrimSpace(keyStr)
	if k == "" {
		return "", fmt.Errorf("khoá riêng Solana trống")
	}
	data, err := DecodeBase58(k)
	if err != nil {
		return "", fmt.Errorf("khoá riêng Solana không phải Base58 hợp lệ: %w", err)
	}
	if len(data) == 64 {
		// Keypair chuẩn Solana: 32 bytes seed + 32 bytes pubkey
		pub := data[32:64]
		return EncodeBase58(pub), nil
	} else if len(data) == 32 {
		// 32-byte seed: suy ra ed25519 public key
		priv := ed25519.NewKeyFromSeed(data)
		pub := priv.Public().(ed25519.PublicKey)
		return EncodeBase58(pub), nil
	}
	return "", fmt.Errorf("độ dài khoá Solana không hợp lệ: mong muốn 32 hoặc 64 byte, nhận %d byte", len(data))
}
