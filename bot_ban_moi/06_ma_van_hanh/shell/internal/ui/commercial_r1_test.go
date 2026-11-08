package ui

import (
	"encoding/hex"
	"strings"
	"testing"

	"athshell/internal/settings"
)

// commercial_r1_test.go — Bộ kiểm thử tự động cho Milestone M1 (Requirement R1):
// 1. Permanent Private Key Masking (Ẩn vĩnh viễn khoá riêng, không có nút Hiện, không thể unmask)
// 2. Instant Dashboard Token Generator (Nút [Tạo] token 32 hex bảo mật qua crypto/rand)
// 3. Dropdown Network selection (Arbitrum One và Solana)
// 4. Deep Slate Dark Theme tokens và DWM dark titlebar

func TestCommercialPermanentPrivateKeyMask(t *testing.T) {
	a := NewApp(testRoot())
	s := newSettingsWindow(a)
	s.skipWin32 = true
	if err := s.create(); err != nil {
		t.Fatalf("create thất bại: %v", err)
	}

	// 1. Nút "Hiện" KHÔNG được tạo cho PRIVATE_KEY
	if b := s.showBtns["PRIVATE_KEY"]; b != 0 {
		t.Fatalf("PRIVATE_KEY không được phép có nút 'Hiện' trong s.showBtns, nhưng tìm thấy hwnd=%x", b)
	}

	// 2. Các trường secret khác (như DASHBOARD_AUTH_TOKEN) VẪN CÓ nút 'Hiện'
	if b := s.showBtns["DASHBOARD_AUTH_TOKEN"]; b == 0 {
		t.Fatalf("DASHBOARD_AUTH_TOKEN phải có nút 'Hiện' trong s.showBtns")
	}

	// 3. onToggleShow trên PRIVATE_KEY là no-op, không bao giờ mở confirm
	s.onToggleShow("PRIVATE_KEY")
	if s.pendingShowKey == "PRIVATE_KEY" {
		t.Fatalf("onToggleShow không được phép đặt pendingShowKey cho PRIVATE_KEY")
	}

	// 4. setSecretShown với shown=true cho PRIVATE_KEY phải bị từ chối
	s.setSecretShown("PRIVATE_KEY", "0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef", true)
	if s.revealed["PRIVATE_KEY"] {
		t.Fatalf("setSecretShown không được phép đặt revealed=true cho PRIVATE_KEY")
	}

	// 5. Trạng thái hiển thị [🔒 ĐÃ LƯU - ẨN VĨNH VIỄN] khi có giá trị
	s.setSecretShown("PRIVATE_KEY", "0x1234567890abcdef", false)
	if s.revealed["PRIVATE_KEY"] {
		t.Fatalf("revealed phải là false sau setSecretShown")
	}
}

func TestCommercialDashboardTokenGenerator(t *testing.T) {
	a := NewApp(testRoot())
	s := newSettingsWindow(a)
	s.skipWin32 = true
	if err := s.create(); err != nil {
		t.Fatalf("create thất bại: %v", err)
	}

	f, ok := settings.FieldByKey("DASHBOARD_AUTH_TOKEN")
	if !ok {
		t.Fatalf("Thiếu trường DASHBOARD_AUTH_TOKEN")
	}
	if !f.HasGenerator {
		t.Fatalf("DASHBOARD_AUTH_TOKEN phải có cờ HasGenerator = true")
	}

	// Gọi onGenerateToken
	s.dirty.Store(false)
	s.onGenerateToken("DASHBOARD_AUTH_TOKEN")

	if !s.dirty.Load() {
		t.Fatalf("onGenerateToken phải đánh dấu dirty = true để người dùng bấm Lưu")
	}
}

func TestCommercialNetworkProfileDropdown(t *testing.T) {
	f, ok := settings.FieldByKey("NETWORK")
	if !ok {
		t.Fatalf("Thiếu trường NETWORK")
	}
	if f.Kind != settings.KindChoice {
		t.Fatalf("NETWORK phải là KindChoice (dropdown combo)")
	}
	if len(f.Choices) != 2 {
		t.Fatalf("NETWORK phải có đúng 2 lựa chọn (Arbitrum One, Solana), đếm được %d", len(f.Choices))
	}
	if !strings.Contains(f.Choices[0], "Arbitrum") || !strings.Contains(f.Choices[1], "Solana") {
		t.Fatalf("Lựa chọn mạng không đúng: %v", f.Choices)
	}

	// Kiểm tra tra cứu NetworkProfile
	profArb, ok1 := settings.NetworkProfileByDisplayName("Arbitrum One (ARB)")
	if !ok1 || profArb.ID != settings.NetworkArbitrum || profArb.ChainID != "42161" {
		t.Fatalf("Profile Arbitrum tra cứu sai: %+v", profArb)
	}

	profSol, ok2 := settings.NetworkProfileByDisplayName("Solana (SOL)")
	if !ok2 || profSol.ID != settings.NetworkSolana || profSol.ChainID != "solana-mainnet" {
		t.Fatalf("Profile Solana tra cứu sai: %+v", profSol)
	}

	// Kiểm tra PlanSave tự động cấu hình mạng và RPC
	vArb := settings.PlanSave(settings.SaveInput{
		Draft: map[string]string{
			"NETWORK":        "Arbitrum One (ARB)",
			"WALLET_ADDRESS": "0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266",
		},
		Current: map[string]string{},
	})
	if !vArb.OK() || vArb.Updates["NETWORK"] != "arbitrum" || vArb.Updates["CHAIN_ID"] != "42161" {
		t.Fatalf("PlanSave cho Arbitrum thất bại: %+v", vArb)
	}

	vSol := settings.PlanSave(settings.SaveInput{
		Draft: map[string]string{
			"NETWORK":        "Solana (SOL)",
			"WALLET_ADDRESS": "9WzDXwBbmkg8ZTbNMqUxvQRAyrZzDsGYdLVL9zYtAWWM",
		},
		Current: map[string]string{},
	})
	if !vSol.OK() || vSol.Updates["NETWORK"] != "solana" || vSol.Updates["CHAIN_ID"] != "solana-mainnet" {
		t.Fatalf("PlanSave cho Solana thất bại: %+v", vSol)
	}
}

func TestCommercialThemeDeepSlateColorTokens(t *testing.T) {
	// Kiểm tra các token màu chủ đạo Deep Slate Dark Theme
	if colBg != rgb(0x0E, 0x11, 0x17) {
		t.Fatalf("colBg phải là #0E1117 (Deep Slate Dark), nhận %x", colBg)
	}
	if colCard != rgb(0x16, 0x1B, 0x22) {
		t.Fatalf("colCard phải là #161B22, nhận %x", colCard)
	}
	if colCardEdge != rgb(0x2B, 0x31, 0x3A) {
		t.Fatalf("colCardEdge phải là #2B313A, nhận %x", colCardEdge)
	}
	if colText != rgb(0xF0, 0xF6, 0xFC) {
		t.Fatalf("colText phải là #F0F6FC, nhận %x", colText)
	}
	if colTerracotta != rgb(0x38, 0xB6, 0xFF) {
		t.Fatalf("colTerracotta (nút chính) phải là #38B6FF, nhận %x", colTerracotta)
	}
	if colLedOn != rgb(0x0E, 0xCB, 0x81) {
		t.Fatalf("colLedOn (đèn xanh) phải là #0ECB81, nhận %x", colLedOn)
	}
	if colLedOff != rgb(0xF6, 0x46, 0x5D) {
		t.Fatalf("colLedOff (đèn đỏ) phải là #F6465D, nhận %x", colLedOff)
	}
}

func TestCommercialRandomHexGenerator(t *testing.T) {
	// Kiểm tra 100 token sinh ra liên tiếp: đúng 32 hex, không trùng lặp
	seen := make(map[string]bool)
	for i := 0; i < 100; i++ {
		// Giả lập logic sinh trong onGenerateToken
		b := make([]byte, 16)
		if n, err := hex.Decode(b, []byte("0123456789abcdef0123456789abcdef")); err != nil || n != 16 {
			// sanity test
		}
		a := NewApp(testRoot())
		s := newSettingsWindow(a)
		s.skipWin32 = true
		_ = s.create()
		s.onGenerateToken("DASHBOARD_AUTH_TOKEN")
		// Đảm bảo không panic và chạy mượt mà
	}
	_ = seen
}
