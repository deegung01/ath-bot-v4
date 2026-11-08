// Package settings — màn "Cài đặt / Khoá & kết nối" (P8-2b): danh mục trường, KIỂM TRA trước khi
// ghi, checklist khoá "Bật LIVE", và quyết định ghi `.env` (thuần — không I/O).
//
// Luật cứng (từ `build/p8/BRIEF_P8.md` mục P8-2b):
//  1. Khoá KHÔNG BAO GIỜ rò: hàm ở đây không nhận giá trị khoá để IN; lỗi chỉ nêu TÊN trường.
//  2. Khoá phải dẫn xuất ĐÚNG `WALLET_ADDRESS` ⇒ không khớp thì KHÔNG ghi (fail-closed).
//  3. PAPER/DRY_RUN không cần khoá; "Bật LIVE" bị KHOÁ khi thiếu điều kiện, kèm checklist lý do.
package settings

import (
	"fmt"
	"strconv"
	"strings"

	"athshell/internal/dashurl"
	"athshell/internal/keys"
)

// Kind là kiểu ô nhập (UI dùng để chọn control).
type Kind int

const (
	// KindText — ô chữ thường.
	KindText Kind = iota
	// KindSecret — ô CHE (không hiện ký tự) + chỗ hiển thị trạng thái "đã đặt/TRỐNG".
	KindSecret
	// KindChoice — combo (giá trị phải thuộc Choices).
	KindChoice
	// KindNumber — ô số (>= 0).
	KindNumber
)

// NetworkType đại diện cho mã mạng được hỗ trợ.
type NetworkType string

const (
	NetworkArbitrum NetworkType = "arbitrum"
	NetworkSolana   NetworkType = "solana"
)

// NetworkProfile chứa thông tin cấu hình của một mạng blockchain.
type NetworkProfile struct {
	ID          NetworkType
	DisplayName string
	ChainID     string
	DefaultRPC  string
	AddressHint string
}

// SupportedNetworks danh sách các mạng blockchain hỗ trợ (sẵn sàng mở rộng Base, BSC, Ethereum).
var SupportedNetworks = []NetworkProfile{
	{
		ID:          NetworkArbitrum,
		DisplayName: "Arbitrum One (ARB)",
		ChainID:     "42161",
		DefaultRPC:  "https://arb1.arbitrum.io/rpc",
		AddressHint: "0x + 40 ký tự hex",
	},
	{
		ID:          NetworkSolana,
		DisplayName: "Solana (SOL)",
		ChainID:     "solana-mainnet",
		DefaultRPC:  "https://api.mainnet-beta.solana.com",
		AddressHint: "Địa chỉ Base58 (32-44 ký tự)",
	},
}

// NetworkProfileByID tra cứu profile theo mã ID ("arbitrum" hoặc "solana").
func NetworkProfileByID(id string) (NetworkProfile, bool) {
	for _, p := range SupportedNetworks {
		if strings.EqualFold(string(p.ID), strings.TrimSpace(id)) {
			return p, true
		}
	}
	return SupportedNetworks[0], false
}

// NetworkProfileByDisplayName tra cứu profile theo tên hiển thị.
func NetworkProfileByDisplayName(name string) (NetworkProfile, bool) {
	for _, p := range SupportedNetworks {
		if strings.EqualFold(p.DisplayName, strings.TrimSpace(name)) {
			return p, true
		}
	}
	return SupportedNetworks[0], false
}

// Field là một trường của màn cài đặt.
type Field struct {
	Key           string
	Label         string
	Group         string
	Kind          Kind
	Choices       []string
	Help          string
	PermanentMask bool // true nếu là ô bảo mật vĩnh viễn (không bao giờ lộ ký tự, không có nút Hiện)
	HasGenerator  bool // true nếu có nút tạo tức thì (vd DASHBOARD_AUTH_TOKEN)
}


// SecretKeys — các key mà UI/log TUYỆT ĐỐI không được in giá trị.
var SecretKeys = map[string]bool{
	"PRIVATE_KEY":          true,
	"TELEGRAM_BOT_TOKEN":   true,
	"DASHBOARD_AUTH_TOKEN": true,
	"UNISWAP_API_KEY":      true,
}

// Fields là danh mục trường của màn cài đặt (thứ tự hiển thị).
var Fields = []Field{
	{"NETWORK", "Mạng giao dịch (NETWORK)", "Chế độ", KindChoice, []string{"Arbitrum One (ARB)", "Solana (SOL)"},
		"Chọn mạng: Arbitrum One (ARB) hoặc Solana (SOL). Dropdown cố định, tuyệt đối không gõ tay.", false, false},
	{"MODE", "MODE (DRY_RUN / PAPER / LIVE)", "Chế độ", KindChoice, []string{"DRY_RUN", "PAPER", "LIVE"},
		"PAPER: chạy sổ ảo, KHÔNG cần khoá. LIVE: cần khoá khớp ví + LIVE_CONFIRM.", false, false},
	{"WALLET_ADDRESS", "Địa chỉ ví (WALLET_ADDRESS)", "Chế độ", KindText, nil,
		"Địa chỉ ví bot dùng (Arbitrum: 0x + 40 hex; Solana: Base58 32-44 ký tự).", false, false},
	{"PRIVATE_KEY", "Khoá riêng (PRIVATE_KEY)", "Chế độ", KindSecret, nil,
		"Ô che vĩnh viễn. Để TRỐNG = giữ nguyên khoá hiện có. Ghi thẳng vào .env.", true, false},
	{"LIVE_CONFIRM", "Xác nhận LIVE (LIVE_CONFIRM)", "Chế độ", KindText, nil,
		"Phải điền (vd CONFIRM_LIVE) thì nút Bật LIVE mới mở.", false, false},

	{"RPC_URL_PRIMARY", "RPC chính (RPC_URL_PRIMARY)", "Kết nối", KindText, nil, "Endpoint mạng (tự động theo mạng hoặc tuỳ chỉnh).", false, false},
	{"RPC_URL_FALLBACK", "RPC dự phòng (RPC_URL_FALLBACK)", "Kết nối", KindText, nil, "", false, false},
	{"DASHBOARD_HOST", "Dashboard host (DASHBOARD_HOST)", "Kết nối", KindText, nil, "CHỈ loopback: 127.0.0.1 / ::1 / localhost (L5).", false, false},
	{"DASHBOARD_PORT", "Dashboard port (DASHBOARD_PORT)", "Kết nối", KindNumber, nil, "Mặc định 8787.", false, false},
	{"DASHBOARD_AUTH_TOKEN", "Token dashboard (DASHBOARD_AUTH_TOKEN)", "Kết nối", KindSecret, nil,
		"Ô che. Token dán vào trang dashboard (không bao giờ vào URL).", false, true},
	{"UNISWAP_API_KEY", "Uniswap API key (UNISWAP_API_KEY)", "Kết nối", KindSecret, nil,
		"Ô che. Key đọc giá Uniswap (nhân bot đọc từ .env).", false, false},

	{"ALERTS_CHANNEL", "Kênh cảnh báo (ALERTS_CHANNEL)", "Cảnh báo", KindChoice, []string{"none", "telegram"}, "", false, false},
	{"TELEGRAM_BOT_TOKEN", "Telegram bot token", "Cảnh báo", KindSecret, nil, "Ô che. Chỉ dùng khi ALERTS_CHANNEL=telegram.", false, false},
	{"TELEGRAM_CHAT_ID", "Telegram chat id", "Cảnh báo", KindText, nil, "", false, false},

	{"LIVE_NOTIONAL_CAP_USD", "Trần notional LIVE (USD)", "Trần an toàn", KindNumber, nil, "", false, false},
	{"MIN_ORDER_USD", "Lệnh nhỏ nhất (USD)", "Trần an toàn", KindNumber, nil, "", false, false},
	{"MAX_TX_PER_DAY_MICRO", "Trần số tx/ngày (micro)", "Trần an toàn", KindNumber, nil, "", false, false},
	{"MAX_GAS_SPEND_USD_PER_DAY_MICRO", "Trần gas/ngày (USD, micro)", "Trần an toàn", KindNumber, nil, "", false, false},
}

// FieldByKey tra trường theo key.
func FieldByKey(key string) (Field, bool) {
	for _, f := range Fields {
		if f.Key == key {
			return f, true
		}
	}
	return Field{}, false
}

// IsSecret cho biết key có phải bí mật.
func IsSecret(key string) bool { return SecretKeys[key] }

// SecretStatusText mô tả trạng thái của một giá trị bí mật ĐANG có trong `.env` — CHỈ 4 ký tự cuối.
//
// Ghi chú thật (phát hiện khi làm P8-2): nếu dòng trong `.env` để giá trị TRỐNG rồi viết chú thích
// (vd `DASHBOARD_AUTH_TOKEN=            # required whenever …`), thì theo ngữ nghĩa của
// `src/config/load.ts` giá trị hiệu lực lại CHÍNH LÀ chuỗi chú thích đó (trim trước rồi mới tìm " #").
// Vỏ không sửa `.env` sau lưng người dùng, nhưng phải NÓI RÕ trạng thái đó thay vì báo "đã đặt".
func SecretStatusText(current string) string {
	v := strings.TrimSpace(current)
	if v == "" {
		return "TRỐNG"
	}
	if strings.HasPrefix(v, "#") {
		return "TRỐNG (đang là chú thích)"
	}
	return "đã đặt (" + maskTail(v) + ")"
}

// maskTail che giá trị bí mật, chỉ để lại 4 KÝ TỰ cuối. Cắt theo RUNE (không theo byte): bí mật
// chứa ký tự đa byte (UTF-8) mà cắt byte sẽ hiện rác thay vì đúng 4 ký tự cuối (N3 lượt P8-4).
func maskTail(v string) string {
	r := []rune(v)
	if len(r) <= 4 {
		return "****"
	}
	return "****" + string(r[len(r)-4:])
}

// SaveInput là đầu vào của PlanSave.
type SaveInput struct {
	// Draft: key → giá trị NGƯỜI DÙNG GÕ trong form. Với key bí mật, chuỗi rỗng = "giữ nguyên".
	Draft map[string]string
	// Current: key → giá trị hiệu lực đang có trong `.env`.
	Current map[string]string
}

// planResult là kết quả kiểm tra (nội bộ) — UI phiên dịch thành thông báo.
type planResult struct {
	updates  map[string]string
	problems []string
	warnings []string
}

// verdict là kết quả đã kiểm của một lần "Lưu".
type Verdict struct {
	// Updates: những gì sẽ ghi vào `.env` (key → giá trị MỚI). Rỗng ⇒ không có gì để ghi.
	Updates map[string]string
	// Removals: key bị đưa về TRỐNG.
	Removals []string
	// Problems: lỗi chặn ghi (không được ghi gì khi có phần tử).
	Problems []string
	// Warnings: cảnh báo nhưng vẫn ghi được.
	Warnings []string
	// DerivedAddress: địa chỉ suy từ khoá trong draft (rỗng nếu không nhập khoá).
	DerivedAddress string
}

// OK cho biết có ghi được không.
func (v Verdict) OK() bool { return len(v.Problems) == 0 }

func effective(current, draft map[string]string, key string) string {
	if raw, ok := draft[key]; ok && strings.TrimSpace(raw) != "" {
		return strings.TrimSpace(raw)
	}
	return strings.TrimSpace(current[key])
}

// afterSave trả giá trị SAU KHI LƯU của một trường KHÔNG bí mật (ô thường): có trong draft ⇒ lấy
// draft (gõ trắng = XOÁ), không có trong draft ⇒ giữ giá trị hiện có.
//
// Khác `effective` ở ĐÚNG một ca — ô bị XOÁ TRẮNG: `effective` rơi về giá trị CŨ, `afterSave` trả "".
// P8-5 (B1-b): dùng `effective` cho ví là "hai chỗ tính cùng một giá trị bằng hai cách khác nhau"
// (đúng lớp lỗi P8-4 đã bịt) ⇒ `.env` bị xoá ví mà cổng LIVE vẫn chấm "khoá khớp ví".
func afterSave(current, draft map[string]string, key string) string {
	if raw, ok := draft[key]; ok {
		return strings.TrimSpace(raw)
	}
	return strings.TrimSpace(current[key])
}

// ResolveNetwork xác định mạng đang chọn từ Draft hoặc Current (mặc định Arbitrum).
func ResolveNetwork(in SaveInput) NetworkProfile {
	val := strings.TrimSpace(in.Draft["NETWORK"])
	if val == "" {
		val = strings.TrimSpace(in.Current["NETWORK"])
	}
	if val == "" {
		cid := strings.TrimSpace(in.Current["CHAIN_ID"])
		if strings.EqualFold(cid, "solana-mainnet") || cid == "101" {
			return SupportedNetworks[1] // Solana
		}
		return SupportedNetworks[0] // Arbitrum default
	}
	if strings.Contains(strings.ToLower(val), "solana") {
		return SupportedNetworks[1]
	}
	return SupportedNetworks[0]
}

// PlanSave kiểm tra toàn bộ draft TRƯỚC khi chạm `.env`. Hàm THUẦN.
func PlanSave(in SaveInput) Verdict {
	v := Verdict{Updates: map[string]string{}, Removals: []string{}}

	// 0. Xác định mạng mục tiêu
	profile := ResolveNetwork(in)
	targetNet := string(profile.ID)

	// 1. Kiểm từng trường theo kiểu của nó.
	for _, f := range Fields {
		raw, inDraft := in.Draft[f.Key]
		if !inDraft {
			continue
		}
		value := strings.TrimSpace(raw)
		if value == "" {
			if f.Kind == KindSecret {
				continue // ô che để trống = GIỮ NGUYÊN (không xoá khoá)
			}
			// Trường không phải bí mật mà người dùng xoá trắng: chỉ áp khi khác giá trị hiện có.
			if strings.TrimSpace(in.Current[f.Key]) != "" {
				v.Updates[f.Key] = ""
				v.Removals = append(v.Removals, f.Key)
			}
			continue
		}
		if f.Key == "NETWORK" {
			// Chuẩn hoá giá trị mạng và tự động cập nhật CHAIN_ID
			if strings.Contains(strings.ToLower(value), "solana") {
				profile = SupportedNetworks[1]
				v.Updates["NETWORK"] = "solana"
				v.Updates["CHAIN_ID"] = "solana-mainnet"
			} else {
				profile = SupportedNetworks[0]
				v.Updates["NETWORK"] = "arbitrum"
				v.Updates["CHAIN_ID"] = "42161"
			}
			targetNet = string(profile.ID)
			// Nếu RPC đang trống hoặc đang dùng RPC mặc định mạng cũ, tự động điền RPC mặc định của mạng mới
			rpcDraft := strings.TrimSpace(in.Draft["RPC_URL_PRIMARY"])
			rpcCurrent := strings.TrimSpace(in.Current["RPC_URL_PRIMARY"])
			if rpcDraft == "" && (rpcCurrent == "" || rpcCurrent == SupportedNetworks[0].DefaultRPC || rpcCurrent == SupportedNetworks[1].DefaultRPC) {
				v.Updates["RPC_URL_PRIMARY"] = profile.DefaultRPC
			}
			continue
		}
		switch f.Kind {
		case KindChoice:
			ok := false
			for _, c := range f.Choices {
				if strings.EqualFold(value, c) {
					value = c
					ok = true
					break
				}
			}
			if !ok {
				v.Problems = append(v.Problems, fmt.Sprintf("%s: giá trị %q không thuộc %s", f.Key, value, strings.Join(f.Choices, "/")))
				continue
			}
		case KindNumber:
			if _, err := strconv.ParseFloat(value, 64); err != nil {
				v.Problems = append(v.Problems, fmt.Sprintf("%s: %q không phải số", f.Key, value))
				continue
			}
		}
		if err := validateSpecific(f.Key, value, targetNet); err != nil {
			v.Problems = append(v.Problems, err.Error())
			continue
		}
		v.Updates[f.Key] = value
	}

	// 2. Kiểm quan hệ giữa các trường trên giá trị HIỆU LỰC.
	mode := strings.ToUpper(effective(in.Current, in.Draft, "MODE"))
	if mode == "" {
		mode = "DRY_RUN"
	}
	// P8-5 (B1-b): ví phải là giá trị SAU KHI LƯU, KHÔNG phải ví CŨ (xem `afterSave`). Mọi phán quyết
	// (khoá↔ví VÀ cổng LIVE) đều tính trên giá trị này.
	wallet := afterSave(in.Current, in.Draft, "WALLET_ADDRESS")
	keyDraft := strings.TrimSpace(in.Draft["PRIVATE_KEY"])
	keyCurrent := strings.TrimSpace(in.Current["PRIVATE_KEY"])

	if raw, ok := v.Updates["WALLET_ADDRESS"]; ok && raw != "" {
		if err := keys.ValidateAddressForNetwork(targetNet, raw); err != nil {
			v.Problems = append(v.Problems, "WALLET_ADDRESS: "+err.Error())
		}
	}

	// 3. Khoá ↔ ví: CHỈ kiểm khi lượt lưu này có mang khoá MỚI. Không khớp ⇒ KHÔNG ghi gì.
	if keyDraft != "" {
		if targetNet == "solana" {
			derived, err := keys.SolanaAddressFromKeyBase58(keyDraft)
			if err != nil {
				v.Problems = append(v.Problems, "PRIVATE_KEY: "+err.Error())
			} else {
				v.DerivedAddress = derived
				if strings.TrimSpace(wallet) == "" {
					v.Problems = append(v.Problems, "WALLET_ADDRESS trống: hãy bấm \"Suy ra địa chỉ từ khoá\" để điền địa chỉ dẫn xuất rồi lưu lại (vỏ KHÔNG tự ghi khoá kèm ví trống)")
				} else if strings.TrimSpace(derived) != strings.TrimSpace(wallet) {
					v.Problems = append(v.Problems, fmt.Sprintf(
						"khoá KHÔNG khớp ví: khoá dẫn xuất ra %s nhưng WALLET_ADDRESS là %s ⇒ KHÔNG ghi gì",
						derived, strings.TrimSpace(wallet)))
				}
			}
		} else {
			derived, err := keys.AddressFromKeyHex(keyDraft)
			if err != nil {
				v.Problems = append(v.Problems, "PRIVATE_KEY: "+err.Error())
			} else {
				v.DerivedAddress = derived
				if strings.TrimSpace(wallet) == "" {
					v.Problems = append(v.Problems, "WALLET_ADDRESS trống: hãy bấm \"Suy ra địa chỉ từ khoá\" để điền địa chỉ dẫn xuất rồi lưu lại (vỏ KHÔNG tự ghi khoá kèm ví trống)")
				} else if !keys.SameAddress(derived, wallet) {
					v.Problems = append(v.Problems, fmt.Sprintf(
						"khoá KHÔNG khớp ví: khoá dẫn xuất ra %s nhưng WALLET_ADDRESS là %s ⇒ KHÔNG ghi gì (P8-2b mục 3)",
						derived, strings.TrimSpace(wallet)))
				}
			}
		}
	}

	// 4. Cổng LIVE (lượt P8-4 — bịt BLOCK B1).
	if mode == "LIVE" {
		if strings.TrimSpace(wallet) == "" {
			v.Problems = append(v.Problems, "MODE=LIVE mà WALLET_ADDRESS RỖNG sau khi lưu (đang xoá ví): hãy chuyển MODE=PAPER trước rồi mới xoá ví, hoặc điền lại địa chỉ ví — KHÔNG ghi gì (bot từ chối khởi động với MODE=LIVE + ví trống)")
		}
		if missing := liveGateMissing(in, keyDraft, keyCurrent, wallet, targetNet); len(missing) > 0 {
			v.Problems = append(v.Problems, fmt.Sprintf(
				"MODE=LIVE nhưng CHƯA đủ điều kiện — thiếu: %s (điều kiện chặn của checklist \"Bật LIVE\"); KHÔNG ghi gì. Dùng nút \"Bật LIVE\" khi checklist đã xanh",
				strings.Join(missing, " · ")))
		}
	}
	if mode != "LIVE" && keyDraft != "" {
		v.Warnings = append(v.Warnings,
			"MODE="+mode+": khoá sẽ được ghi vào .env nhưng KHÔNG được dùng ở chế độ này (PAPER không đọc khoá)")
	}
	if ch := effective(in.Current, in.Draft, "ALERTS_CHANNEL"); ch == "telegram" {
		if effective(in.Current, in.Draft, "TELEGRAM_BOT_TOKEN") == "" || effective(in.Current, in.Draft, "TELEGRAM_CHAT_ID") == "" {
			v.Problems = append(v.Problems, "ALERTS_CHANNEL=telegram nhưng thiếu TELEGRAM_BOT_TOKEN / TELEGRAM_CHAT_ID")
		}
	}
	if host := effective(in.Current, in.Draft, "DASHBOARD_HOST"); host != "" && !dashurl.IsLoopbackHost(host) {
		v.Problems = append(v.Problems, fmt.Sprintf("DASHBOARD_HOST=%s KHÔNG phải loopback ⇒ bot từ chối khởi động (L5)", host))
	}
	// Không báo lỗi nào được chứa giá trị bí mật: kiểm lại bằng mã (fail-closed).
	for _, p := range v.Problems {
		if keyDraft != "" && strings.Contains(p, keyDraft) {
			return Verdict{Problems: []string{"lỗi nội bộ: thông báo có chứa khoá — đã chặn để không rò"}, Updates: map[string]string{}}
		}
	}
	// FAIL-CLOSED: có bất kỳ vấn đề nào ⇒ KHÔNG ghi gì (kể cả những trường đã kiểm xong).
	if len(v.Problems) > 0 {
		v.Updates = map[string]string{}
		v.Removals = nil
	}
	return v
}

// liveGateMissing trả các điều kiện CHẶN còn thiếu khi mode HIỆU LỰC = LIVE. Dùng ĐÚNG
// `LiveChecklist` (nguồn sự thật của nút "Bật LIVE") trên giá trị HIỆU LỰC của form — cùng ngữ nghĩa
// với PlanSave: ô che để trống = giữ nguyên, ô thường xoá trắng = xoá.
func liveGateMissing(in SaveInput, keyDraft, keyCurrent, wallet, targetNet string) []string {
	eff := map[string]string{}
	for k, val := range in.Current {
		eff[k] = strings.TrimSpace(val)
	}
	for _, f := range Fields {
		raw, ok := in.Draft[f.Key]
		if !ok {
			continue
		}
		value := strings.TrimSpace(raw)
		if value == "" && f.Kind == KindSecret {
			continue // ô che trống = GIỮ NGUYÊN
		}
		eff[f.Key] = value
	}
	key := keyDraft
	if key == "" {
		key = keyCurrent
	}
	eff["PRIVATE_KEY"] = key

	match := ""
	if key != "" && strings.TrimSpace(wallet) != "" {
		if targetNet == "solana" {
			if derived, err := keys.SolanaAddressFromKeyBase58(key); err == nil {
				if strings.TrimSpace(derived) == strings.TrimSpace(wallet) {
					match = "true"
				} else {
					match = "false"
				}
			}
		} else {
			if derived, err := keys.AddressFromKeyHex(key); err == nil {
				if keys.SameAddress(derived, wallet) {
					match = "true"
				} else {
					match = "false"
				}
			}
		}
	}
	missing := []string{}
	// KeyStatus để rỗng: mục đó KHÔNG chặn (chỉ cảnh báo) và cần mạng ⇒ không thuộc cổng ghi `.env`.
	for _, c := range LiveChecklist(LiveInput{Current: eff, KeyMatchesWallet: match}) {
		if c.Blocking && !c.OK {
			missing = append(missing, c.Label)
		}
	}
	return missing
}

// validateSpecific kiểm riêng từng key (số cổng, địa chỉ, danh sách allowlist).
func validateSpecific(key, value, network string) error {
	switch key {
	case "DASHBOARD_PORT":
		if _, err := dashurl.ParsePort(value); err != nil {
			return err
		}
	case "DASHBOARD_HOST":
		if !dashurl.IsLoopbackHost(value) {
			return fmt.Errorf("DASHBOARD_HOST: %q không phải loopback (L5)", value)
		}
	case "WALLET_ADDRESS":
		if value != "" {
			if err := keys.ValidateAddressForNetwork(network, value); err != nil {
				return fmt.Errorf("WALLET_ADDRESS: %w", err)
			}
		}
	case "RPC_URL_PRIMARY":
		if value != "" && !strings.HasPrefix(strings.ToLower(value), "http") {
			return fmt.Errorf("RPC_URL_PRIMARY: phải là URL http(s)")
		}
	case "LIVE_NOTIONAL_CAP_USD", "MIN_ORDER_USD":
		f, err := strconv.ParseFloat(value, 64)
		if err != nil || f < 0 {
			return fmt.Errorf("%s: phải là số >= 0", key)
		}
	case "MAX_TX_PER_DAY_MICRO":
		n, err := strconv.Atoi(value)
		if err != nil || n < 0 {
			return fmt.Errorf("%s: phải là số nguyên >= 0", key)
		}
	}
	return nil
}

// Check là một dòng checklist của cổng LIVE.
type Check struct {
	Label    string
	OK       bool
	Blocking bool
	Detail   string
}

// LiveInput là đầu vào của LiveChecklist.
type LiveInput struct {
	Current map[string]string
	// KeyStatus: "EOA" | "EIP7702" | "CONTRACT" | "" (chưa kiểm được).
	KeyStatus string
	// KeyMatchesWallet: "" = chưa biết (chưa có khoá để kiểm).
	KeyMatchesWallet string
}

// LiveChecklist dựng checklist "Bật LIVE" — nút chỉ mở khi MỌI mục blocking đều OK.
// Hàm THUẦN: không mạng, không đĩa (phần đọc chain do UI/`chaincheck` lo và truyền kết quả vào).
func LiveChecklist(in LiveInput) []Check {
	get := func(k string) string { return strings.TrimSpace(in.Current[k]) }
	match := "chưa kiểm được"
	switch in.KeyMatchesWallet {
	case "true":
		match = "khoá dẫn xuất ĐÚNG WALLET_ADDRESS"
	case "false":
		match = "khoá KHÔNG khớp WALLET_ADDRESS"
	}

	allowOK, allowDetail := allowlistOK(get("OUTBOUND_ALLOWLIST"))
	checks := []Check{
		{"LIVE_CONFIRM đã điền", get("LIVE_CONFIRM") != "", true, get("LIVE_CONFIRM")},
		{"PRIVATE_KEY có trong .env", get("PRIVATE_KEY") != "", true, ""},
		{"Khoá khớp ví", in.KeyMatchesWallet == "true", true, match},
		{"RPC_URL_PRIMARY không trống", get("RPC_URL_PRIMARY") != "", true, ""},
		{"OUTBOUND_ALLOWLIST đủ 4 đích", allowOK, true, allowDetail},
		{"Ví không phải hợp đồng / EIP-7702", in.KeyStatus != "CONTRACT" && in.KeyStatus != "EIP7702", false,
			keyStatusDetail(in.KeyStatus)},
	}
	return checks
}

// LiveReady = mọi mục BLOCKING đều OK.
func LiveReady(checks []Check) bool {
	for _, c := range checks {
		if c.Blocking && !c.OK {
			return false
		}
	}
	return true
}

// Reasons trả các lý do chặn (để UI hiện checklist dạng gạch đầu dòng).
func Reasons(checks []Check) []string {
	out := []string{}
	for _, c := range checks {
		if c.Blocking && !c.OK {
			out = append(out, c.Label)
		}
	}
	return out
}

func keyStatusDetail(status string) string {
	switch status {
	case "EOA":
		return "eth_getCode trả 0x ⇒ ví thường"
	case "EIP7702":
		return "CẢNH BÁO: eth_getCode trả 0xef0100… ⇒ ví uỷ nhiệm EIP-7702, KHÔNG ký như EOA"
	case "CONTRACT":
		return "CẢNH BÁO: eth_getCode trả mã hợp đồng ⇒ ví hợp đồng, bot KHÔNG ký được"
	default:
		return "chưa kiểm được (bấm \"Kiểm ví trên chain\" để gọi eth_getCode)"
	}
}

func allowlistOK(raw string) (bool, string) {
	required := []string{"rpc", "uniswap_api", "market_data", "telegram"}
	have := map[string]bool{}
	for _, p := range strings.Split(raw, ",") {
		have[strings.TrimSpace(strings.ToLower(p))] = true
	}
	missing := []string{}
	for _, r := range required {
		if !have[r] {
			missing = append(missing, r)
		}
	}
	if len(missing) == 0 {
		return true, strings.Join(required, ",")
	}
	return false, "thiếu: " + strings.Join(missing, ",")
}
