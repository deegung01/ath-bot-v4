package settings

import (
	"strings"
	"testing"
)

// Khoá thử CÔNG KHAI (Anvil #0) — luật P8-2b: TUYỆT ĐỐI không dùng khoá thật trong test.
const anvilKey0 = "0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80"
const anvilAddr0 = "0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266"

func TestPlanSaveWritesWhenKeyMatchesWallet(t *testing.T) {
	v := PlanSave(SaveInput{
		Draft:   map[string]string{"WALLET_ADDRESS": anvilAddr0, "PRIVATE_KEY": anvilKey0, "MODE": "PAPER"},
		Current: map[string]string{"MODE": "PAPER"},
	})
	if !v.OK() {
		t.Fatalf("phải ghi được, problems=%v", v.Problems)
	}
	if v.Updates["PRIVATE_KEY"] != anvilKey0 {
		t.Fatal("khoá khớp ví phải nằm trong kế hoạch ghi")
	}
	if v.DerivedAddress != anvilAddr0 {
		t.Fatalf("địa chỉ dẫn xuất = %q", v.DerivedAddress)
	}
	if len(v.Warnings) == 0 {
		t.Fatal("MODE=PAPER + có khoá ⇒ phải cảnh báo khoá không được dùng ở chế độ này")
	}
}

func TestPlanSaveRefusesWhenKeyDoesNotMatchWallet(t *testing.T) {
	v := PlanSave(SaveInput{
		Draft:   map[string]string{"PRIVATE_KEY": anvilKey0},
		Current: map[string]string{"WALLET_ADDRESS": "0x70997970C51812dc3A010C7d01b50e0d17dc79C8"},
	})
	if v.OK() {
		t.Fatal("khoá không khớp ví thì PHẢI chặn ghi (P8-2b mục 3)")
	}
	if len(v.Updates) != 0 {
		t.Fatalf("không khớp ⇒ KHÔNG được ghi gì, nhận %v", v.Updates)
	}
	joined := strings.Join(v.Problems, " | ")
	if !strings.Contains(joined, "KHÔNG khớp ví") {
		t.Fatalf("thông báo phải nói rõ không khớp: %q", joined)
	}
	if strings.Contains(joined, anvilKey0) {
		t.Fatal("thông báo lỗi KHÔNG được chứa khoá")
	}
}

func TestPlanSaveRefusesKeyWithEmptyWallet(t *testing.T) {
	v := PlanSave(SaveInput{Draft: map[string]string{"PRIVATE_KEY": anvilKey0}})
	if v.OK() {
		t.Fatal("ví trống + có khoá ⇒ phải chặn")
	}
	if !strings.Contains(strings.Join(v.Problems, " "), "Suy ra địa chỉ từ khoá") {
		t.Fatalf("phải chỉ cách điền ví: %v", v.Problems)
	}
	if v.DerivedAddress != anvilAddr0 {
		t.Fatal("vẫn phải trả địa chỉ dẫn xuất để UI điền hộ")
	}
}

func TestPlanSaveDoesNotWriteGarbageKey(t *testing.T) {
	v := PlanSave(SaveInput{Draft: map[string]string{"PRIVATE_KEY": "khong-phai-khoa"}})
	if v.OK() || len(v.Updates) != 0 {
		t.Fatalf("khoá rác phải bị chặn và không ghi: %+v", v)
	}
}

func TestPlanSaveValidatesFields(t *testing.T) {
	cases := []struct {
		name  string
		draft map[string]string
		want  string
	}{
		{"mode lạ", map[string]string{"MODE": "TURBO"}, "MODE"},
		{"host ngoài loopback", map[string]string{"DASHBOARD_HOST": "0.0.0.0"}, "loopback"},
		{"cổng rác", map[string]string{"DASHBOARD_PORT": "abc"}, "DASHBOARD_PORT"},
		{"cổng quá lớn", map[string]string{"DASHBOARD_PORT": "70000"}, "DASHBOARD_PORT"},
		{"ví sai độ dài", map[string]string{"WALLET_ADDRESS": "0x1234"}, "WALLET_ADDRESS"},
		{"rpc không phải url", map[string]string{"RPC_URL_PRIMARY": "ftp://x"}, "RPC_URL_PRIMARY"},
		{"trần âm", map[string]string{"MIN_ORDER_USD": "-1"}, "MIN_ORDER_USD"},
		{"trần tx không nguyên", map[string]string{"MAX_TX_PER_DAY_MICRO": "1.5"}, "MAX_TX_PER_DAY_MICRO"},
	}
	for _, c := range cases {
		v := PlanSave(SaveInput{Draft: c.draft, Current: map[string]string{}})
		if v.OK() {
			t.Fatalf("%s: phải bị chặn", c.name)
		}
		if !strings.Contains(strings.Join(v.Problems, " "), c.want) {
			t.Fatalf("%s: thông báo phải nêu %q, nhận %v", c.name, c.want, v.Problems)
		}
	}
}

func TestPlanSaveSecretBlankKeepsCurrentValue(t *testing.T) {
	v := PlanSave(SaveInput{
		Draft:   map[string]string{"PRIVATE_KEY": "   ", "DASHBOARD_AUTH_TOKEN": ""},
		Current: map[string]string{"PRIVATE_KEY": anvilKey0},
	})
	if len(v.Updates) != 0 {
		t.Fatalf("ô che để trống = GIỮ NGUYÊN, không ghi gì; nhận %v", v.Updates)
	}
	if len(v.Removals) != 0 {
		t.Fatalf("không được coi là xoá khoá: %v", v.Removals)
	}
}

func TestPlanSaveNonSecretBlankClearsValue(t *testing.T) {
	v := PlanSave(SaveInput{
		Draft:   map[string]string{"LIVE_CONFIRM": ""},
		Current: map[string]string{"LIVE_CONFIRM": "CONFIRM_LIVE"},
	})
	if !v.OK() {
		t.Fatalf("problems=%v", v.Problems)
	}
	if v.Updates["LIVE_CONFIRM"] != "" {
		t.Fatalf("ô thường xoá trắng ⇒ ghi giá trị rỗng, nhận %q", v.Updates["LIVE_CONFIRM"])
	}
	if len(v.Removals) != 1 || v.Removals[0] != "LIVE_CONFIRM" {
		t.Fatalf("phải ghi nhận việc xoá: %v", v.Removals)
	}
}

func TestPlanSaveTelegramRequiresTokenAndChatID(t *testing.T) {
	v := PlanSave(SaveInput{Draft: map[string]string{"ALERTS_CHANNEL": "telegram"}, Current: map[string]string{"ALERTS_CHANNEL": "none"}})
	if v.OK() {
		t.Fatal("ALERTS_CHANNEL=telegram thiếu token/chat id ⇒ phải chặn")
	}
	v2 := PlanSave(SaveInput{
		Draft:   map[string]string{"ALERTS_CHANNEL": "telegram"},
		Current: map[string]string{"TELEGRAM_BOT_TOKEN": "123:abc", "TELEGRAM_CHAT_ID": "42"},
	})
	if !v2.OK() {
		t.Fatalf("đủ token/chat id phải qua: %v", v2.Problems)
	}
}

func TestLiveChecklistBlocksAndUnblocks(t *testing.T) {
	empty := LiveChecklist(LiveInput{Current: map[string]string{}})
	if LiveReady(empty) {
		t.Fatal("thiếu mọi thứ ⇒ nút Bật LIVE phải bị KHOÁ")
	}
	reasons := strings.Join(Reasons(empty), " | ")
	for _, want := range []string{"LIVE_CONFIRM", "PRIVATE_KEY", "Khoá khớp ví", "RPC_URL_PRIMARY", "OUTBOUND_ALLOWLIST"} {
		if !strings.Contains(reasons, want) {
			t.Fatalf("checklist phải nêu lý do %q, nhận %q", want, reasons)
		}
	}

	full := LiveChecklist(LiveInput{
		Current: map[string]string{
			"LIVE_CONFIRM":       "CONFIRM_LIVE",
			"PRIVATE_KEY":        anvilKey0,
			"RPC_URL_PRIMARY":    "https://arb1.arbitrum.io/rpc",
			"OUTBOUND_ALLOWLIST": "rpc,uniswap_api,market_data,telegram",
		},
		KeyStatus: "EOA", KeyMatchesWallet: "true",
	})
	if !LiveReady(full) {
		t.Fatalf("đủ điều kiện ⇒ phải mở được, còn chặn: %v", Reasons(full))
	}
}

func TestLiveChecklistWarnsOnContractWalletButDoesNotBlock(t *testing.T) {
	base := map[string]string{
		"LIVE_CONFIRM": "CONFIRM_LIVE", "PRIVATE_KEY": anvilKey0,
		"RPC_URL_PRIMARY": "https://x", "OUTBOUND_ALLOWLIST": "rpc,uniswap_api,market_data,telegram",
	}
	for _, status := range []string{"EIP7702", "CONTRACT"} {
		checks := LiveChecklist(LiveInput{Current: base, KeyStatus: status, KeyMatchesWallet: "true"})
		if !LiveReady(checks) {
			t.Fatalf("%s: đây là CẢNH BÁO, không phải chặn: %v", status, Reasons(checks))
		}
		found := false
		for _, c := range checks {
			if !c.OK && strings.Contains(c.Detail, "CẢNH BÁO") {
				found = true
			}
		}
		if !found {
			t.Fatalf("%s: phải có cảnh báo đọc được", status)
		}
	}
}

func TestAllowlistCheck(t *testing.T) {
	if ok, _ := allowlistOK("rpc,uniswap_api,market_data,telegram"); !ok {
		t.Fatal("đủ 4 đích phải OK")
	}
	ok, detail := allowlistOK("rpc")
	if ok || !strings.Contains(detail, "uniswap_api") {
		t.Fatalf("thiếu đích phải nêu rõ: ok=%v detail=%q", ok, detail)
	}
	if ok, _ := allowlistOK(""); ok {
		t.Fatal("allowlist rỗng phải hỏng")
	}
}

func TestSecretStatusTextNeverRevealsKey(t *testing.T) {
	if got := SecretStatusText(""); got != "TRỐNG" {
		t.Fatalf("trạng thái rỗng = %q", got)
	}
	if got := SecretStatusText("    # required whenever MODE != DRY_RUN"); !strings.Contains(got, "chú thích") {
		t.Fatalf("giá trị chỉ có chú thích phải được nói RÕ là TRỐNG, nhận %q", got)
	}
	got := SecretStatusText(anvilKey0)
	if strings.Contains(got, anvilKey0) || strings.Contains(got, "ac0974") {
		t.Fatalf("KHÔNG được lộ khoá: %q", got)
	}
	if !strings.Contains(got, "ff80") {
		t.Fatalf("chỉ được hiện 4 ký tự cuối: %q", got)
	}
}

func TestFieldsCoverBriefList(t *testing.T) {
	want := []string{
		"NETWORK", "MODE", "WALLET_ADDRESS", "PRIVATE_KEY", "RPC_URL_PRIMARY", "RPC_URL_FALLBACK",
		"DASHBOARD_HOST", "DASHBOARD_PORT", "DASHBOARD_AUTH_TOKEN", "ALERTS_CHANNEL",
		"TELEGRAM_BOT_TOKEN", "TELEGRAM_CHAT_ID", "LIVE_CONFIRM",
		"LIVE_NOTIONAL_CAP_USD", "MIN_ORDER_USD", "MAX_TX_PER_DAY_MICRO", "MAX_GAS_SPEND_USD_PER_DAY_MICRO",
	}
	for _, k := range want {
		f, ok := FieldByKey(k)
		if !ok {
			t.Fatalf("màn cài đặt thiếu trường %s (thiếu là vi phạm P8-2b)", k)
		}
		if f.Label == "" || f.Group == "" {
			t.Fatalf("%s: thiếu nhãn/nhóm", k)
		}
		if k == "PRIVATE_KEY" || k == "DASHBOARD_AUTH_TOKEN" || k == "TELEGRAM_BOT_TOKEN" {
			if !IsSecret(k) || f.Kind != KindSecret {
				t.Fatalf("%s phải là ô CHE (KindSecret)", k)
			}
		}
		if k == "PRIVATE_KEY" && !f.PermanentMask {
			t.Fatalf("PRIVATE_KEY phải có PermanentMask = true")
		}
		if k == "DASHBOARD_AUTH_TOKEN" && !f.HasGenerator {
			t.Fatalf("DASHBOARD_AUTH_TOKEN phải có HasGenerator = true")
		}
	}
}

func TestPlanSaveNetworkSelection(t *testing.T) {
	// 1. Chọn Arbitrum One
	vArb := PlanSave(SaveInput{
		Draft: map[string]string{
			"NETWORK":        "Arbitrum One (ARB)",
			"WALLET_ADDRESS": anvilAddr0,
		},
		Current: map[string]string{},
	})
	if !vArb.OK() {
		t.Fatalf("Chọn Arbitrum phải hợp lệ: %v", vArb.Problems)
	}
	if vArb.Updates["NETWORK"] != "arbitrum" || vArb.Updates["CHAIN_ID"] != "42161" {
		t.Fatalf("Updates cho Arbitrum không đúng: %v", vArb.Updates)
	}
	if vArb.Updates["RPC_URL_PRIMARY"] != "https://arb1.arbitrum.io/rpc" {
		t.Fatalf("RPC_URL_PRIMARY mặc định Arbitrum không đúng: %v", vArb.Updates)
	}

	// 2. Chọn Solana
	solAddr := "9WzDXwBbmkg8ZTbNMqUxvQRAyrZzDsGYdLVL9zYtAWWM"
	vSol := PlanSave(SaveInput{
		Draft: map[string]string{
			"NETWORK":        "Solana (SOL)",
			"WALLET_ADDRESS": solAddr,
		},
		Current: map[string]string{},
	})
	if !vSol.OK() {
		t.Fatalf("Chọn Solana phải hợp lệ: %v", vSol.Problems)
	}
	if vSol.Updates["NETWORK"] != "solana" || vSol.Updates["CHAIN_ID"] != "solana-mainnet" {
		t.Fatalf("Updates cho Solana không đúng: %v", vSol.Updates)
	}
	if vSol.Updates["RPC_URL_PRIMARY"] != "https://api.mainnet-beta.solana.com" {
		t.Fatalf("RPC_URL_PRIMARY mặc định Solana không đúng: %v", vSol.Updates)
	}

	// 3. Sai định dạng ví theo mạng
	vBadArb := PlanSave(SaveInput{
		Draft: map[string]string{
			"NETWORK":        "Arbitrum One (ARB)",
			"WALLET_ADDRESS": solAddr, // Solana Base58 ví trên Arbitrum
		},
	})
	if vBadArb.OK() {
		t.Fatalf("Ví Solana trên mạng Arbitrum phải bị từ chối")
	}

	vBadSol := PlanSave(SaveInput{
		Draft: map[string]string{
			"NETWORK":        "Solana (SOL)",
			"WALLET_ADDRESS": anvilAddr0, // EVM 0x ví trên Solana
		},
	})
	if vBadSol.OK() {
		t.Fatalf("Ví EVM trên mạng Solana phải bị từ chối")
	}
}

// ───────────────── B1 (lượt P8-4): "ô MODE + nút Lưu" KHÔNG được là cửa thứ hai mở LIVE ─────────────────
//
// Bằng chứng trước khi sửa (probe của reviewer trên bản copy): PlanSave(Draft{MODE:"LIVE"}, Current{MODE:"PAPER"})
// ⇒ OK()=true, Problems=[], chỉ có Warnings ⇒ `.env` bị ghi MODE=LIVE dù thiếu mọi điều kiện.
// Đây là hợp đồng mới: mode HIỆU LỰC = LIVE ⇒ phải chạy ĐÚNG bộ điều kiện chặn của checklist.

/** Current "đủ điều kiện LIVE" (khoá Anvil #0 CÔNG KHAI khớp ví của nó). */
func liveReadyCurrent() map[string]string {
	return map[string]string{
		"MODE":               "LIVE",
		"LIVE_CONFIRM":       "CONFIRM_LIVE",
		"PRIVATE_KEY":        anvilKey0,
		"WALLET_ADDRESS":     anvilAddr0,
		"RPC_URL_PRIMARY":    "https://arb1.arbitrum.io/rpc",
		"OUTBOUND_ALLOWLIST": "rpc,uniswap_api,market_data,telegram",
	}
}

func TestPlanSaveRefusesLiveWithoutConditions(t *testing.T) {
	// Ca của reviewer: chỉ gõ MODE=LIVE vào form rồi bấm Lưu, .env hiện tại là PAPER và trống hết.
	v := PlanSave(SaveInput{
		Draft:   map[string]string{"MODE": "LIVE"},
		Current: map[string]string{"MODE": "PAPER"},
	})
	if v.OK() {
		t.Fatalf("MODE=LIVE thiếu điều kiện ⇒ PHẢI chặn ghi (fail-closed), problems=%v warnings=%v", v.Problems, v.Warnings)
	}
	if len(v.Updates) != 0 {
		t.Fatalf("chặn ⇒ KHÔNG được ghi gì, nhận %v", v.Updates)
	}
	if len(v.Removals) != 0 {
		t.Fatalf("chặn ⇒ không được xoá gì, nhận %v", v.Removals)
	}
	joined := strings.Join(v.Problems, " | ")
	for _, want := range []string{"LIVE_CONFIRM", "PRIVATE_KEY", "RPC_URL_PRIMARY", "OUTBOUND_ALLOWLIST"} {
		if !strings.Contains(joined, want) {
			t.Fatalf("thông báo phải nêu điều kiện còn thiếu %q, nhận %q", want, joined)
		}
	}
}

func TestPlanSaveRefusesLiveWhenKeyReplacedByRogueKey(t *testing.T) {
	// MODE=LIVE trong .env, nhưng lượt lưu này mang khoá KHÁC ví ⇒ chặn (không được lợi dụng đường Lưu).
	current := liveReadyCurrent()
	v := PlanSave(SaveInput{
		Draft:   map[string]string{"MODE": "LIVE", "PRIVATE_KEY": "0x59c6995e998f97a5a0044966f0945389dc9e86dae88c7a8412f4603b6b78690d"},
		Current: current,
	})
	if v.OK() {
		t.Fatal("khoá mới không khớp ví + mode LIVE ⇒ phải chặn")
	}
	if len(v.Updates) != 0 {
		t.Fatalf("không được ghi gì: %v", v.Updates)
	}
}

func TestPlanSaveAllowsLiveWhenConditionsMet(t *testing.T) {
	paper := liveReadyCurrent()
	paper["MODE"] = "PAPER"
	// 1. Bật LIVE qua form khi .env đã đủ điều kiện ⇒ ĐƯỢC ghi.
	v := PlanSave(SaveInput{Draft: map[string]string{"MODE": "LIVE"}, Current: paper})
	if !v.OK() {
		t.Fatalf("đủ điều kiện ⇒ phải lưu được, problems=%v", v.Problems)
	}
	if v.Updates["MODE"] != "LIVE" {
		t.Fatalf("phải ghi MODE=LIVE, nhận %v", v.Updates)
	}
	// 2. Đang LIVE, sửa trường KHÁC ⇒ vẫn lưu được (cổng chỉ chặn khi thiếu điều kiện).
	live := liveReadyCurrent()
	other := PlanSave(SaveInput{Draft: map[string]string{"MIN_ORDER_USD": "5"}, Current: live})
	if !other.OK() {
		t.Fatalf("đang LIVE + đủ điều kiện, sửa trường khác phải lưu được: %v", other.Problems)
	}
	// 3. Đang LIVE mà XOÁ LIVE_CONFIRM ⇒ chặn (fail-closed: không tự tay gỡ điều kiện an toàn).
	bad := PlanSave(SaveInput{Draft: map[string]string{"LIVE_CONFIRM": ""}, Current: liveReadyCurrent()})
	if bad.OK() {
		t.Fatal("xoá LIVE_CONFIRM khi mode=LIVE ⇒ phải chặn")
	}
	if len(bad.Updates) != 0 {
		t.Fatalf("chặn ⇒ không ghi gì: %v", bad.Updates)
	}
	// 4. Về PAPER luôn thì không cần điều kiện LIVE.
	back := PlanSave(SaveInput{Draft: map[string]string{"MODE": "PAPER"}, Current: liveReadyCurrent()})
	if !back.OK() {
		t.Fatalf("quay về PAPER phải lưu được: %v", back.Problems)
	}
}

func TestSecretStatusTextMasksByRune(t *testing.T) {
	got := SecretStatusText("khoá-bí-mật-ΩΩΩΩ")
	if !strings.Contains(got, "****ΩΩΩΩ") || !strings.HasSuffix(got, "ΩΩΩΩ)") {
		t.Fatalf("phải che theo RUNE và để đúng 4 ký tự cuối: %q", got)
	}
	if strings.Contains(got, "khoá-bí") {
		t.Fatalf("KHÔNG được lộ phần đầu của bí mật: %q", got)
	}
}

// ───────── B1-b (lượt P8-5): "đang LIVE mà xoá WALLET_ADDRESS" KHÔNG được ghi qua ô Lưu ─────────
//
// Bằng chứng TRƯỚC khi sửa (probe của orchestrator trên bản copy, dán nguyên văn vào brief):
//
//	A1 [draft WALLET_ADDRESS=""] OK=true Problems=[] Updates=map[WALLET_ADDRESS:] Removals=[WALLET_ADDRESS]
//
// ⇒ `.env` còn `MODE=LIVE` với ví RỖNG, mà checklist UI vẫn hiện "khoá khớp ví [x]" (vì cổng chấm
// bằng ví CŨ). Hợp đồng mới: mọi phán quyết của PlanSave tính trên giá trị SAU KHI LƯU ⇒ ví sau lưu
// rỗng + mode LIVE = CHẶN (fail-closed), và thông báo phải nói rõ hướng xử lý.

func TestPlanSaveRefusesClearingWalletWhileLive(t *testing.T) {
	v := PlanSave(SaveInput{Draft: map[string]string{"WALLET_ADDRESS": ""}, Current: liveReadyCurrent()})
	if v.OK() {
		t.Fatalf("đang LIVE mà xoá WALLET_ADDRESS ⇒ PHẢI chặn (fail-closed), problems=%v updates=%v", v.Problems, v.Updates)
	}
	if len(v.Updates) != 0 {
		t.Fatalf("chặn ⇒ KHÔNG được ghi gì, nhận %v", v.Updates)
	}
	if len(v.Removals) != 0 {
		t.Fatalf("chặn ⇒ KHÔNG được xoá gì, nhận %v", v.Removals)
	}
	joined := strings.Join(v.Problems, " | ")
	for _, want := range []string{"WALLET_ADDRESS", "MODE=PAPER"} {
		if !strings.Contains(joined, want) {
			t.Fatalf("thông báo phải nêu hướng xử lý %q, nhận %q", want, joined)
		}
	}
}

func TestPlanSaveRefusesClearingWalletWhileLiveWithoutWritingOtherFields(t *testing.T) {
	// Cùng lượt Lưu mà còn sửa trường khác: chặn thì chặn CẢ lượt, không ghi "một nửa".
	v := PlanSave(SaveInput{
		Draft:   map[string]string{"WALLET_ADDRESS": "", "MIN_ORDER_USD": "5"},
		Current: liveReadyCurrent(),
	})
	if v.OK() {
		t.Fatalf("xoá ví khi đang LIVE (lượt có sửa trường khác) ⇒ PHẢI chặn, problems=%v", v.Problems)
	}
	if len(v.Updates) != 0 || len(v.Removals) != 0 {
		t.Fatalf("chặn ⇒ không ghi/không xoá GÌ (kể cả MIN_ORDER_USD), updates=%v removals=%v", v.Updates, v.Removals)
	}
}

func TestPlanSaveRefusesNewKeyWithWalletCleared(t *testing.T) {
	// Cửa hở cùng lớp ở nhánh KHOÁ↔VÍ: khoá mới khớp ví CŨ nhưng lượt lưu này XOÁ ví ⇒ ví sau lưu
	// rỗng. Cũ (ví CŨ) ⇒ "khớp" ⇒ ghi khoá vào `.env` đã bị xoá ví ⇒ phải chặn.
	paper := liveReadyCurrent()
	paper["MODE"] = "PAPER"
	v := PlanSave(SaveInput{
		Draft:   map[string]string{"PRIVATE_KEY": anvilKey0, "WALLET_ADDRESS": ""},
		Current: paper,
	})
	if v.OK() {
		t.Fatalf("khoá mới + ví bị xoá ⇒ PHẢI chặn, problems=%v updates=%v", v.Problems, v.Updates)
	}
	if len(v.Updates) != 0 || len(v.Removals) != 0 {
		t.Fatalf("chặn ⇒ không ghi gì, nhận updates=%v removals=%v", v.Updates, v.Removals)
	}
	if !strings.Contains(strings.Join(v.Problems, " "), "Suy ra địa chỉ từ khoá") {
		t.Fatalf("phải chỉ cách điền ví: %v", v.Problems)
	}
}

// Đối chứng KHÔNG chặn oan: ngoài LIVE thì xoá ví là việc bình thường (PAPER/DRY_RUN không dùng ví).
func TestPlanSaveAllowsClearingWalletWhenNotLive(t *testing.T) {
	paper := liveReadyCurrent()
	paper["MODE"] = "PAPER"
	v := PlanSave(SaveInput{Draft: map[string]string{"WALLET_ADDRESS": ""}, Current: paper})
	if !v.OK() {
		t.Fatalf("MODE=PAPER + xoá ví ⇒ phải lưu được (đừng chặn oan): %v", v.Problems)
	}
	if got, ok := v.Updates["WALLET_ADDRESS"]; !ok || got != "" {
		t.Fatalf("phải ghi WALLET_ADDRESS rỗng, nhận %v", v.Updates)
	}
	if len(v.Removals) != 1 || v.Removals[0] != "WALLET_ADDRESS" {
		t.Fatalf("phải ghi nhận việc xoá ví: %v", v.Removals)
	}
}
