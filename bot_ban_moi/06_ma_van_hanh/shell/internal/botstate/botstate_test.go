package botstate

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

const logSample = `
not json at all
{"ts":"2026-10-14T10:01:23.612Z","level":"info","event":"paper_run_start","service":"argx-paper","mode":"PAPER","runId":"paper-x"}
{"ts":"2026-10-14T10:01:26.083Z","level":"info","event":"paper_status","service":"argx-paper","mode":"PAPER","cycleId":"c1","gasReady":true,"microMode":true,"deployableUsd":3.248473,"riskState":"normal","quoteAgeMs":2470,"equityUsd":3.2,"decision":"INSUFFICIENT_ECONOMIC_EDGE"}
{"ts":"2026-10-14T10:02:45.853Z","level":"info","event":"paper_status","service":"argx-paper","mode":"PAPER","cycleId":"c2","gasReady":false,"microMode":true,"deployableUsd":3.5,"riskState":"normal","quoteAgeMs":2421,"equityUsd":3.5,"decision":"NO_POOL"}
{"ts":"2026-10-14T10:02:45.854Z","level":"info","event":"paper_run_summary","mode":"PAPER","stoppedBy":"cycles_done"}
`

func TestLastStatusTakesLastPaperStatusLine(t *testing.T) {
	st := LastStatus(strings.Split(logSample, "\n"))
	if st == nil {
		t.Fatal("phải bóc được dòng paper_status")
	}
	if st.CycleID != "c2" || st.Decision != "NO_POOL" {
		t.Fatalf("phải lấy dòng CUỐI CÙNG, nhận cycle=%q decision=%q", st.CycleID, st.Decision)
	}
	if st.DeployableUsd == nil || *st.DeployableUsd != 3.5 {
		t.Fatalf("deployableUsd = %v", st.DeployableUsd)
	}
	if st.GasReady == nil || *st.GasReady {
		t.Fatal("gasReady phải là false theo dòng cuối")
	}
	if LastStatus([]string{"rác", "", "{}"}) != nil {
		t.Fatal("không có dòng paper_status ⇒ phải trả nil (không bịa)")
	}
}

func TestTierOfMatchesBotRule(t *testing.T) {
	th := DefaultThresholds()
	cases := []struct {
		usd  float64
		want string
	}{
		{0, "T0"}, {2.99, "T0"}, {3.00, "T1"}, {25, "T1"}, {25.01, "T2"},
		{250, "T2"}, {250.01, "T3"}, {2500, "T3"}, {2500.01, "T4"},
	}
	for _, c := range cases {
		if got := TierOf(c.usd, th); got != c.want {
			t.Fatalf("TierOf(%.2f) = %s; muốn %s", c.usd, got, c.want)
		}
	}
}

func TestThresholdsFromEnvUsesValuesAndDefaults(t *testing.T) {
	env := map[string]string{"MIN_ORDER_USD": "5", "TIER_T1_MAX_USD": "50"}
	get := func(k string) (string, bool) { v, ok := env[k]; return v, ok }
	th := ThresholdsFromEnv(get)
	if th.MinOrderUsd != 5 || th.T1MaxUsd != 50 || th.T2MaxUsd != 250 || th.T3MaxUsd != 2500 {
		t.Fatalf("ngưỡng đọc sai: %+v", th)
	}
	env["TIER_T2_MAX_USD"] = "rác"
	th = ThresholdsFromEnv(get)
	if th.T2MaxUsd != 250 {
		t.Fatalf("giá trị rác phải rơi về mặc định, nhận %+v", th)
	}
}

func TestBuildLights(t *testing.T) {
	status := LastStatus(strings.Split(logSample, "\n"))
	summary := &Summary{Mode: "PAPER", RunID: "paper-x", StoppedBy: "cycles_done", CyclesRun: 2, CyclesRequested: 2, FinalEquityUsd: 3.5}
	code := 0
	l := Build(Inputs{
		Mode: "PAPER", Thresholds: DefaultThresholds(), Summary: summary, Status: status,
		BotRunning: false, BotExitCode: &code, DashboardUp: false,
	})
	if l.Tier != "T1" || l.EquityUsd == nil || *l.EquityUsd != 3.5 {
		t.Fatalf("đèn sai: tier=%q equity=%v", l.Tier, l.EquityUsd)
	}
	if l.EquitySource == "" || l.TierNote == "" {
		t.Fatal("đèn phải nói RÕ nguồn số liệu (không có số mồ côi)")
	}
	if l.BotRunning {
		t.Fatal("bot phải hiện ĐANG DỪNG")
	}
}

func TestBuildWithoutSourcesDoesNotInventNumbers(t *testing.T) {
	l := Build(Inputs{Mode: "", Thresholds: DefaultThresholds()})
	if l.Tier != "" {
		t.Fatalf("không có dữ liệu ⇒ tier phải RỖNG, nhận %q", l.Tier)
	}
	if l.EquityUsd != nil {
		t.Fatalf("không có nguồn equity ⇒ phải nil, nhận %v", *l.EquityUsd)
	}
	if len(l.Notes) == 0 {
		t.Fatal("phải có ghi chú vì sao thiếu dữ liệu")
	}
}

func TestBuildFlagsT0(t *testing.T) {
	v := 1.5
	l := Build(Inputs{Mode: "PAPER", Thresholds: DefaultThresholds(), Status: &StatusLine{DeployableUsd: &v}})
	if l.Tier != "T0" {
		t.Fatalf("tier = %q", l.Tier)
	}
	joined := strings.Join(l.Notes, " | ")
	if !strings.Contains(joined, "T0") {
		t.Fatalf("phải có ghi chú T0 không vào lệnh, nhận %q", joined)
	}
}

func TestLoadSummaryAndTailLines(t *testing.T) {
	dir := t.TempDir()
	sumPath := filepath.Join(dir, "paper-summary.json")
	if err := os.WriteFile(sumPath, []byte(`{"mode":"PAPER","runId":"r1","stoppedBy":"cycles_done","cyclesRun":2,"finalEquityUsd":3.248473}`), 0o600); err != nil {
		t.Fatal(err)
	}
	s, err := LoadSummary(sumPath)
	if err != nil {
		t.Fatal(err)
	}
	if s.Mode != "PAPER" || s.FinalEquityUsd != 3.248473 || s.StoppedBy != "cycles_done" {
		t.Fatalf("summary đọc sai: %+v", s)
	}
	if _, err := LoadSummary(filepath.Join(dir, "khong-ton-tai.json")); err == nil {
		t.Fatal("file thiếu phải trả lỗi")
	}
	if err := os.WriteFile(filepath.Join(dir, "hong.json"), []byte("{hong"), 0o600); err != nil {
		t.Fatal(err)
	}
	if _, err := LoadSummary(filepath.Join(dir, "hong.json")); err == nil {
		t.Fatal("JSON hỏng phải trả lỗi")
	}

	logPath := filepath.Join(dir, "paper.log")
	if err := os.WriteFile(logPath, []byte(logSample), 0o600); err != nil {
		t.Fatal(err)
	}
	lines, err := TailLines(logPath, 3, 4096)
	if err != nil {
		t.Fatal(err)
	}
	if len(lines) != 3 {
		t.Fatalf("TailLines trả %d dòng; muốn 3", len(lines))
	}
	lines2, err := TailLines(logPath, 100, 80)
	if err != nil {
		t.Fatal(err)
	}
	for _, l := range lines2 {
		if strings.HasPrefix(l, "at all") || strings.HasPrefix(l, "json") {
			t.Fatalf("đuôi file cắt giữa dòng phải bị bỏ: %q", l)
		}
	}
}

// TestTailRealBotLog — đối chứng trên log THẬT của nhân bot (chỉ đọc).
func TestTailRealBotLog(t *testing.T) {
	path := filepath.Join("..", "..", "..", "argx", "data", "logs", "paper.log")
	if _, err := os.Stat(path); err != nil {
		t.Skipf("không thấy %s", path)
	}
	lines, err := TailLines(path, 200, 1<<20)
	if err != nil {
		t.Fatal(err)
	}
	if LastStatus(lines) == nil {
		t.Skip("log thật hiện chưa có dòng paper_status")
	}
	if st := LastStatus(lines); st.Mode != "PAPER" {
		t.Fatalf("mode trong log thật = %q", st.Mode)
	}
}
