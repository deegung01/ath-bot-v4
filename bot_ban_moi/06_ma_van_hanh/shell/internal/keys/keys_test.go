package keys

import (
	"encoding/hex"
	"strings"
	"testing"
)

// Vector lấy từ viem (argx/node_modules) — đối chứng HAI cài đặt độc lập, không tự chấm bài của mình.
const anvilKey0 = "0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80"
const anvilKey1 = "0x59c6995e998f97a5a0044966f0945389dc9e86dae88c7a8412f4603b6b78690d"
const anvilKey2 = "0x5de4111afa1a4b94908f83103eb1f1706367c2e68ca870fc3fb9a804cdab365a"

func TestKeccak256Vectors(t *testing.T) {
	cases := []struct{ in, want string }{
		{"", "c5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470"},
		{"abc", "4e03657aea45a94fc7d47ba826c8d667c0d1e6e33a64a036ec44f58fa12d6c45"},
		{"The quick brown fox jumps over the lazy dog", "4d741b6f1eb29cb2a9b9911c82f56fa8d73b04959d3d9d222895df6c0b28aa15"},
		// >1 khối (rate = 136 byte) — chứng minh vòng hấp thụ nhiều khối + đệm pad10*1 đúng.
		{strings.Repeat("a", 136), "a6c4d403279fe3e0af03729caada8374b5ca54d8065329a3ebcaeb4b60aa386e"},
		{strings.Repeat("a", 300), "5b7e0e47a96f32a88b4f14ca177982790807c40e1a105742ba0fc1babe1ef826"},
	}
	for _, c := range cases {
		h := Keccak256([]byte(c.in))
		got := hex.EncodeToString(h[:])
		if got != c.want {
			t.Fatalf("keccak256(%q)\n got %s\nwant %s", c.in, got, c.want)
		}
	}
}

func TestDeriveAddressFromWellKnownTestKeys(t *testing.T) {
	cases := []struct{ key, want string }{
		{anvilKey0, "0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266"},
		{anvilKey1, "0x70997970C51812dc3A010C7d01b50e0d17dc79C8"},
		{anvilKey2, "0x3C44CdDdB6a900fa2b585dd299e03d12FA4293BC"},
	}
	for _, c := range cases {
		got, err := AddressFromKeyHex(c.key)
		if err != nil {
			t.Fatalf("AddressFromKeyHex(%s): %v", c.key[:10]+"…", err)
		}
		if got != c.want {
			t.Fatalf("khoá %s ⇒ %s; muốn %s", c.key[:10]+"…", got, c.want)
		}
	}
}

func TestPublicKeyIsOnCurveAndCompresses(t *testing.T) {
	k, err := ParsePrivateKey(anvilKey0)
	if err != nil {
		t.Fatal(err)
	}
	pub := UncompressedPublicKey(k)
	if len(pub) != 65 || pub[0] != 0x04 {
		t.Fatalf("khoá công khai không phải dạng 0x04‖X‖Y: len=%d first=%#x", len(pub), pub[0])
	}
	pt := &Point{X: mustHex(hex.EncodeToString(pub[1:33])), Y: mustHex(hex.EncodeToString(pub[33:65]))}
	if !IsOnCurve(pt) {
		t.Fatal("điểm công khai không nằm trên secp256k1 ⇒ số học sai")
	}
	// 2·G phải khác G và vẫn trên đường cong.
	dbl := pointDouble(G)
	if !IsOnCurve(dbl) || dbl.X.Cmp(G.X) == 0 {
		t.Fatal("pointDouble sai")
	}
	// (N)·G = điểm vô cực — bậc của nhóm.
	if !ScalarMult(N, G).isInfinity() {
		t.Fatal("N·G phải là điểm vô cực")
	}
}

func TestParsePrivateKeyIsStrict(t *testing.T) {
	// Vẫn TỪ CHỐI: rỗng, 0x-trơn, hex sai, quá dài, =0, ≥N (fail-closed không đổi).
	bad := []string{
		"", "0x", "0X", "   ",
		strings.Repeat("g", 64), "0xzz", "0x" + strings.Repeat("g", 64),
		strings.Repeat("f", 65),
		"0x" + strings.Repeat("0", 64),
		"0x" + strings.Repeat("f", 64),
	}
	for _, b := range bad {
		if _, err := ParsePrivateKey(b); err == nil {
			t.Fatalf("khoá %q phải bị TỪ CHỐI", b)
		}
	}
	// Chấp nhận: đủ 64 (có/không 0x), có space, và key NGẮN được pad-0 TRƯỚC (quyết định mới
	// của chủ dự án — "đừng giới hạn ký tự").
	good := []string{
		"ac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80",
		anvilKey0,
		" " + anvilKey0 + " ",
		"abc123",
		"0xabc123",
		strings.Repeat("f", 63),
		"abc",
	}
	for _, g := range good {
		if _, err := ParsePrivateKey(g); err != nil {
			t.Fatalf("khoá %q phải được chấp nhận: %v", g, err)
		}
	}
	// Pad phải ĐÚNG NGHĨA: key ngắn ≡ chính nó với số 0 điền TRƯỚC tới đủ 64.
	for _, short := range []string{"abc123", "0xabc123", "abc", " f "} {
		s := strings.TrimSpace(short)
		s = strings.TrimPrefix(strings.TrimPrefix(s, "0x"), "0X")
		padded := "0x" + strings.Repeat("0", 64-len(s)) + s
		a, err := ParsePrivateKey(short)
		if err != nil {
			t.Fatalf("khoá ngắn %q phải hợp lệ: %v", short, err)
		}
		b, err := ParsePrivateKey(padded)
		if err != nil {
			t.Fatalf("khoá đã pad %q phải hợp lệ: %v", padded, err)
		}
		if a.Cmp(b) != 0 {
			t.Fatalf("pad sai: %q ⇒ %s nhưng %q ⇒ %s", short, a, padded, b)
		}
	}
}

func TestSameAddressAndNormalize(t *testing.T) {
	if !SameAddress("0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266", "0xF39FD6E51AAD88F6F4CE6AB8827279CFFFB92266") {
		t.Fatal("SameAddress phải bỏ qua hoa/thường")
	}
	if SameAddress("0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266", "0x70997970C51812dc3A010C7d01b50e0d17dc79C8") {
		t.Fatal("hai địa chỉ khác nhau không được coi là trùng")
	}
	if _, err := NormalizeAddress("0x123"); err == nil {
		t.Fatal("địa chỉ thiếu ký tự phải bị TỪ CHỐI")
	}
}

func TestEIP55ChecksumMatchesSpec(t *testing.T) {
	// Vector từ EIP-55 (spec).
	cases := []struct{ in, want string }{
		{"0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaed", "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed"},
		{"0xde709f2102306220921060314715629080e2fb77", "0xde709f2102306220921060314715629080e2fb77"},
		{"0xfB6916095ca1df60bB79Ce92cE3Ea74c37c5d359", "0xfB6916095ca1df60bB79Ce92cE3Ea74c37c5d359"},
	}
	for _, c := range cases {
		got, err := EIP55Checksum(c.in)
		if err != nil {
			t.Fatal(err)
		}
		if got != c.want {
			t.Fatalf("EIP55Checksum(%s) = %s; muốn %s", c.in, got, c.want)
		}
	}
	if _, err := EIP55Checksum("0x123"); err == nil {
		t.Fatal("địa chỉ sai độ dài phải bị TỪ CHỐI")
	}
}

func TestClassifyCode(t *testing.T) {
	cases := map[string]string{
		"0x":                         "EOA",
		"":                           "EOA",
		"0xef0100abc":                "EIP7702",
		"0xEF0100abc":                "EIP7702",
		"0x608060405234801561001057": "CONTRACT",
	}
	for code, want := range cases {
		if got := ClassifyCode(code); got != want {
			t.Fatalf("ClassifyCode(%q) = %s; muốn %s", code, got, want)
		}
	}
}

func TestBase58EncodeDecode(t *testing.T) {
	cases := []struct {
		hexStr string
		b58    string
	}{
		{"", ""},
		{"00", "1"},
		{"0000", "11"},
		{"61", "2g"},
		{"626262", "a3gV"},
		{"636363", "aPEr"},
		{"73696d706c792061207465737420737472696e67", "2cFupjhnEsSn5BonWhR71L4uh6jG"},
		{"00eb15231a44d60420fa0003f8b1e0129e00b3360b", "14GxRPcaXPgWdfZaMeWes1BJWVJ6v"},
	}

	for _, c := range cases {
		var raw []byte
		if c.hexStr != "" {
			var err error
			raw, err = hex.DecodeString(c.hexStr)
			if err != nil {
				t.Fatalf("decode hex %q: %v", c.hexStr, err)
			}
		}
		encoded := EncodeBase58(raw)
		if encoded != c.b58 {
			t.Fatalf("EncodeBase58(%s) = %q; want %q", c.hexStr, encoded, c.b58)
		}
		if c.b58 != "" {
			decoded, err := DecodeBase58(c.b58)
			if err != nil {
				t.Fatalf("DecodeBase58(%s) error: %v", c.b58, err)
			}
			if hex.EncodeToString(decoded) != c.hexStr {
				t.Fatalf("DecodeBase58(%s) = %x; want %s", c.b58, decoded, c.hexStr)
			}
		}
	}

	// Invalid characters (0, O, I, l)
	invalid := []string{"0", "O", "I", "l", "hello_world"}
	for _, inv := range invalid {
		if _, err := DecodeBase58(inv); err == nil {
			t.Fatalf("DecodeBase58(%q) must fail", inv)
		}
	}
}

func TestSolanaAddressValidation(t *testing.T) {
	validAddresses := []string{
		"11111111111111111111111111111111", // System Program (32 bytes of zeros)
		"So11111111111111111111111111111111111111112", // Wrapped SOL
		"9WzDXwBbmkg8ZTbNMqUxvQRAyrZzDsGYdLVL9zYtAWWM",
		"TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA", // Token Program
	}
	for _, addr := range validAddresses {
		if !IsValidSolanaAddress(addr) {
			t.Fatalf("IsValidSolanaAddress(%q) must be true", addr)
		}
		if err := ValidateAddressForNetwork("solana", addr); err != nil {
			t.Fatalf("ValidateAddressForNetwork('solana', %q) failed: %v", addr, err)
		}
	}

	invalidAddresses := []string{
		"",
		"111",                                            // too short
		"0x11111111111111111111111111111111",            // contains '0'
		"So11111111111111111111111111111111111111112222", // too long
		"9WzDXwBbmkg8ZTbNMqUxvQRAyrZzDsGYdLVL9zYtAWW0", // contains '0'
		"9WzDXwBbmkg8ZTbNMqUxvQRAyrZzDsGYdLVL9zYtAWWO", // contains 'O'
		"9WzDXwBbmkg8ZTbNMqUxvQRAyrZzDsGYdLVL9zYtAWWI", // contains 'I'
		"9WzDXwBbmkg8ZTbNMqUxvQRAyrZzDsGYdLVL9zYtAWWl", // contains 'l'
	}
	for _, addr := range invalidAddresses {
		if IsValidSolanaAddress(addr) {
			t.Fatalf("IsValidSolanaAddress(%q) must be false", addr)
		}
		if err := ValidateAddressForNetwork("solana", addr); err == nil {
			t.Fatalf("ValidateAddressForNetwork('solana', %q) must fail", addr)
		}
	}

	// Arbitrum address validation
	validArb := "0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266"
	if err := ValidateAddressForNetwork("arbitrum", validArb); err != nil {
		t.Fatalf("ValidateAddressForNetwork('arbitrum', %q) failed: %v", validArb, err)
	}
	// Wrong network cross-checks: EVM address on Solana network fails
	if err := ValidateAddressForNetwork("solana", validArb); err == nil {
		t.Fatalf("ValidateAddressForNetwork('solana', EVM address) must fail")
	}
	// Solana address on Arbitrum network fails
	if err := ValidateAddressForNetwork("arbitrum", "9WzDXwBbmkg8ZTbNMqUxvQRAyrZzDsGYdLVL9zYtAWWM"); err == nil {
		t.Fatalf("ValidateAddressForNetwork('arbitrum', Solana address) must fail")
	}
}

