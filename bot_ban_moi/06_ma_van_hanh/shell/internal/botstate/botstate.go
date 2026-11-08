// Package botstate — suy TRẠNG THÁI hiển thị của đèn (MODE · tier · equity · bot chạy/dừng) từ
// những nguồn THẬT ĐỌC ĐƯỢC, không bịa số:
//
//  1. `argx/.env`                      → MODE, đường dẫn DATA_DIR/LOG_DIR, ngưỡng tier, MIN_ORDER_USD;
//  2. `<DATA_DIR>/paper-summary.json`  → báo cáo lượt chạy gần nhất (runId, stoppedBy, equity cuối);
//  3. `<LOG_DIR>/paper.log` (dòng JSON `paper_status`) → deployableUsd/equity/decision của chu kỳ gần nhất;
//  4. tiến trình con do vỏ quản lý      → bot đang chạy / đã dừng + mã thoát.
//
// Trường nào không có nguồn thì để RỖNG kèm ghi chú — không thay bằng 0/giá trị đoán (bài học B10).
package botstate

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strconv"
	"strings"

	"athshell/internal/envfile"
)

// Summary ánh xạ các trường CẦN THIẾT của `<DATA_DIR>/paper-summary.json`.
type Summary struct {
	Mode             string         `json:"mode"`
	RunID            string         `json:"runId"`
	StartedAtMs      int64          `json:"startedAtMs"`
	FinishedAtMs     int64          `json:"finishedAtMs"`
	StoppedBy        string         `json:"stoppedBy"`
	CyclesRequested  int            `json:"cyclesRequested"`
	CyclesRun        int            `json:"cyclesRun"`
	Decisions        map[string]int `json:"decisions"`
	Alerts           int            `json:"alerts"`
	WroteCycles      int            `json:"wroteCycles"`
	Trades           int            `json:"trades"`
	InitialEquityUsd float64        `json:"initialEquityUsd"`
	FinalEquityUsd   float64        `json:"finalEquityUsd"`
}

// LoadSummary đọc báo cáo lượt chạy gần nhất.
func LoadSummary(path string) (*Summary, error) {
	raw, err := os.ReadFile(path)
	if err != nil {
		return nil, err
	}
	var s Summary
	if err := json.Unmarshal(raw, &s); err != nil {
		return nil, fmt.Errorf("paper-summary.json hỏng: %w", err)
	}
	return &s, nil
}

// StatusLine là các trường vỏ dùng từ dòng log JSON `paper_status`.
type StatusLine struct {
	AtMs          string
	Mode          string
	CycleID       string
	GasReady      *bool
	MicroMode     *bool
	DeployableUsd *float64
	EquityUsd     *float64
	Decision      string
	RiskState     string
	QuoteAgeMs    *float64
}

// LastStatus quét ngược các dòng log, trả dòng `paper_status` CUỐI CÙNG đọc được (nil nếu không có).
// Dòng không phải JSON / JSON thiếu trường bị BỎ QUA (không làm hỏng cả vòng quét).
func LastStatus(lines []string) *StatusLine {
	for i := len(lines) - 1; i >= 0; i-- {
		line := strings.TrimSpace(lines[i])
		if !strings.HasPrefix(line, "{") {
			continue
		}
		var raw struct {
			TS            string   `json:"ts"`
			Event         string   `json:"event"`
			Mode          string   `json:"mode"`
			CycleID       string   `json:"cycleId"`
			GasReady      *bool    `json:"gasReady"`
			MicroMode     *bool    `json:"microMode"`
			DeployableUsd *float64 `json:"deployableUsd"`
			EquityUsd     *float64 `json:"equityUsd"`
			Decision      string   `json:"decision"`
			RiskState     string   `json:"riskState"`
			QuoteAgeMs    *float64 `json:"quoteAgeMs"`
		}
		if err := json.Unmarshal([]byte(line), &raw); err != nil {
			continue
		}
		if raw.Event != "paper_status" {
			continue
		}
		return &StatusLine{
			AtMs:          raw.TS,
			Mode:          raw.Mode,
			CycleID:       raw.CycleID,
			GasReady:      raw.GasReady,
			MicroMode:     raw.MicroMode,
			DeployableUsd: raw.DeployableUsd,
			EquityUsd:     raw.EquityUsd,
			Decision:      raw.Decision,
			RiskState:     raw.RiskState,
			QuoteAgeMs:    raw.QuoteAgeMs,
		}
	}
	return nil
}

// Thresholds là các ngưỡng tier (mặc định trùng `src/config/schema.ts`).
type Thresholds struct {
	MinOrderUsd float64
	T1MaxUsd    float64
	T2MaxUsd    float64
	T3MaxUsd    float64
}

// DefaultThresholds — mặc định của dự án khi `.env` không khai.
func DefaultThresholds() Thresholds {
	return Thresholds{MinOrderUsd: 3.00, T1MaxUsd: 25, T2MaxUsd: 250, T3MaxUsd: 2500}
}

// ThresholdsFromEnv đọc ngưỡng tier từ `.env`; thiếu thì dùng mặc định (ghi chú lại ở tầng UI).
func ThresholdsFromEnv(get func(string) (string, bool)) Thresholds {
	th := DefaultThresholds()
	apply := func(key string, dst *float64) {
		if raw, ok := get(key); ok {
			if v, err := strconv.ParseFloat(strings.TrimSpace(raw), 64); err == nil && v > 0 {
				*dst = v
			}
		}
	}
	apply("MIN_ORDER_USD", &th.MinOrderUsd)
	apply("TIER_T1_MAX_USD", &th.T1MaxUsd)
	apply("TIER_T2_MAX_USD", &th.T2MaxUsd)
	apply("TIER_T3_MAX_USD", &th.T3MaxUsd)
	return th
}

// TierOf — CÙNG quy tắc `resolveTier` của nhân bot (`src/tiers/tier.ts`).
func TierOf(deployableUsd float64, th Thresholds) string {
	switch {
	case deployableUsd < th.MinOrderUsd:
		return "T0"
	case deployableUsd <= th.T1MaxUsd:
		return "T1"
	case deployableUsd <= th.T2MaxUsd:
		return "T2"
	case deployableUsd <= th.T3MaxUsd:
		return "T3"
	default:
		return "T4"
	}
}

// TailLines trả `n` dòng cuối của file (đuôi file nếu file lớn hơn `maxBytes`).
func TailLines(path string, n, maxBytes int) ([]string, error) {
	fh, err := os.Open(path)
	if err != nil {
		return nil, err
	}
	defer fh.Close()
	st, err := fh.Stat()
	if err != nil {
		return nil, err
	}
	size := st.Size()
	start := int64(0)
	if size > int64(maxBytes) {
		start = size - int64(maxBytes)
	}
	if _, err := fh.Seek(start, 0); err != nil {
		return nil, err
	}
	buf := make([]byte, size-start)
	if _, err := fh.Read(buf); err != nil && err.Error() != "EOF" {
		return nil, err
	}
	text := strings.ReplaceAll(string(buf), "\r\n", "\n")
	lines := strings.Split(text, "\n")
	if start > 0 && len(lines) > 0 {
		lines = lines[1:] // dòng đầu có thể bị cắt giữa chừng
	}
	if len(lines) > n {
		lines = lines[len(lines)-n:]
	}
	return lines, nil
}

// DataDirFromEnv — `DATA_DIR` trong `.env` là đường dẫn TƯƠNG ĐỐI so với `argx/`.
func DataDirFromEnv(get func(string) (string, bool), argxDir string, key, fallback string) string {
	if raw, ok := get(key); ok && strings.TrimSpace(raw) != "" {
		p := strings.TrimSpace(raw)
		if filepath.IsAbs(p) {
			return filepath.Clean(p)
		}
		return filepath.Clean(filepath.Join(argxDir, p))
	}
	return filepath.Clean(filepath.Join(argxDir, fallback))
}

// Lights là TOÀN BỘ dữ liệu đèn trạng thái của cửa sổ chính (đã là chuỗi sẵn để UI vẽ).
type Lights struct {
	Mode          string
	Tier          string
	TierNote      string
	EquityUsd     *float64
	EquitySource  string
	DeployableUsd *float64
	BotRunning    bool
	BotPID        int
	BotUptimeMs   int64
	BotExitCode   *int
	LastRun       *Summary
	DashboardUp   bool
	Notes         []string
	LastCycleAtMs string
	LastDecision  string
}

// Inputs là đầu vào của Build (thuần — test được không cần tiến trình/đĩa).
type Inputs struct {
	Mode             string
	Thresholds       Thresholds
	Summary          *Summary
	Status           *StatusLine
	BotRunning       bool
	BotPID           int
	BotUptimeMs      int64
	BotExitCode      *int
	DashboardUp      bool
	DataDir          string
	SummaryLoadError string
}

// Build gộp các nguồn thành dữ liệu đèn. KHÔNG gọi mạng, KHÔNG đọc đĩa.
func Build(in Inputs) Lights {
	l := Lights{
		Mode:          in.Mode,
		Tier:          "",
		BotRunning:    in.BotRunning,
		BotPID:        in.BotPID,
		BotUptimeMs:   in.BotUptimeMs,
		BotExitCode:   in.BotExitCode,
		LastRun:       in.Summary,
		DashboardUp:   in.DashboardUp,
		TierNote:      "chưa có dữ liệu",
		EquitySource:  "",
		LastDecision:  "",
		LastCycleAtMs: "",
	}
	if l.Mode == "" {
		l.Mode = "(chưa khai trong .env)"
		l.Notes = append(l.Notes, "MODE chưa khai trong argx/.env ⇒ bot sẽ từ chối khởi động (fail-closed)")
	}
	if in.Status != nil && in.Status.DeployableUsd != nil {
		l.DeployableUsd = in.Status.DeployableUsd
		l.Tier = TierOf(*in.Status.DeployableUsd, in.Thresholds)
		l.TierNote = fmt.Sprintf("suy từ vốn triển khai $%.4f (dòng paper_status gần nhất)", *in.Status.DeployableUsd)
		l.LastDecision = in.Status.Decision
		l.LastCycleAtMs = in.Status.AtMs
	} else {
		l.TierNote = "chưa có dòng paper_status trong log ⇒ chưa suy được tier"
	}
	if in.Status != nil && in.Status.EquityUsd != nil {
		v := *in.Status.EquityUsd
		l.EquityUsd = &v
		l.EquitySource = "dòng paper_status gần nhất"
	} else if in.Summary != nil {
		v := in.Summary.FinalEquityUsd
		l.EquityUsd = &v
		l.EquitySource = "paper-summary.json (lượt chạy gần nhất)"
	}
	if in.SummaryLoadError != "" {
		l.Notes = append(l.Notes, in.SummaryLoadError)
	}
	if l.Tier == "T0" {
		l.Notes = append(l.Notes, "Tier T0: vốn triển khai dưới MIN_ORDER_USD ⇒ nhân bot KHÔNG vào lệnh")
	}
	return l
}

// botInvocation mô tả lệnh chạy nhân bot (đọc/hiển thị, không tự chạy).
type botInvocation struct {
	Program string
	Args    []string
	Dir     string
}

func (b botInvocation) String() string {
	return b.Program + " " + strings.Join(b.Args, " ")
}

// EnvFromFile tiện cho test: bọc `envfile.File.Get`.
func EnvFromFile(f *envfile.File) func(string) (string, bool) {
	return func(key string) (string, bool) { return f.Get(key) }
}
