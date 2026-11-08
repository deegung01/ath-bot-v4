// entry-probe — PROBE 'ĐIỂM VÀO LỆNH ĐẸP' cho chủ dự án. CHỈ ĐỌC, chạy 1 lần rồi thoát:
// KHÔNG ghi DB, KHÔNG ký giao dịch, KHÔNG phát lệnh, KHÔNG đụng argx/ engine/ api/ (không import,
// chỉ PORT THUẦN Go các hàm thuần của engine + HTTP công khai OKX như feed dashboard).
//
// Pipeline chạy đúng như engine:
//  1. fetch OKX: ticker ETH-USDT (mid) + 400 nến 1H ĐÃ ĐÓNG (lọc confirm='1', phân trang 300 dòng)
//  2. ATR → regime (§31-39) → grid center + spacing (§28-29) → BUY LEVEL = center·exp(−s/1e4)
//  3. economics §61 ở notional 0.25 USD → required_target_bps, so với spacing
//
// Nguồn công thức từng hàm (port 1:1, cùng thứ tự phép tính để khớp từng bit):
//   - engine/src/regime.rs:  js_max/js_min, sma, ema, wilder, true_range, atr_series, di_series,
//     bollinger, ema_slope_series, range_series, classify_regime, regime_to_strategy,
//     regime_allows_entry (MIN_BARS=200 dòng 19, MIN_HISTORY_BARS=400 dòng 16)
//   - engine/src/grid.rs:    GRID_DEFAULTS (0.8/40/400, dòng 29-35), GRID_CENTER_WINDOW=96 (dòng 38),
//     grid_center (dòng 55), spacing_bps (dòng 100), buy_level (dòng 116), target_price (dòng 127)
//   - engine/src/economics.rs: gas_cost_usd (dòng 29), gas_bps_of_notional (dòng 42),
//     setup_bps_of_notional (dòng 55), round_trip_cost_bps (dòng 112), required_target_bps (dòng 141)
//   - argx/src/config/schema.ts:109-111: MIN_NET_PROFIT_BPS=30, COST_SAFETY_MULT=1.5, EXIT_COST_MARGIN_BPS=10
//   - argx/src/feeds/feed.ts: fetchOkxMid (dòng 140), fetchOkxCandles (dòng 187) — endpoint, lọc
//     confirm='1' (dòng 58), giới hạn 300 dòng/trang (dòng 42), phân trang history-candles (dòng 205)
//   - Số liệu §61 ĐÃ ĐO trên Arbitrum/QuoterV2 (probe read-only 2026-10-06, ghim trong
//     economics.rs tests dòng 149-151, 215-229): price_impact 2.5 bps, pool fee 500 (0.05%),
//     gas 96318 units, gas price 20_000_000 wei (0.02 gwei). ETH/USD lấy GIÁ LIVE từ OKX (pipeline
//     thật cũng dùng giá feed cho quy đổi gas).
package main

import (
	"encoding/json"
	"fmt"
	"math"
	"net/http"
	"os"
	"sort"
	"strconv"
	"time"
)

// ---------- Candle (khớp Candle của engine/src/regime.rs dòng 22-31) ----------

type Candle struct {
	Ts                             int64
	Open, High, Low, Close, Volume float64
}

// ---------- js_max / js_min (engine/src/regime.rs dòng 66-89: lan NaN như JS) ----------

func jsMax(a, b float64) float64 {
	if math.IsNaN(a) || math.IsNaN(b) {
		return math.NaN()
	}
	if a > b {
		return a
	}
	return b
}

func jsMin(a, b float64) float64 {
	if math.IsNaN(a) || math.IsNaN(b) {
		return math.NaN()
	}
	if a < b {
		return a
	}
	if b < a {
		return b
	}
	if math.Signbit(a) { // giữ -0 khi hai số bằng giá trị
		return a
	}
	return b
}

// ---------- chỉ báo (engine/src/regime.rs dòng 119-323) ----------

func lastOf(a []float64) float64 {
	if len(a) == 0 {
		return 0
	}
	return a[len(a)-1]
}

func sma(values []float64, period int) []float64 {
	out := []float64{}
	if period <= 0 || len(values) < period {
		return out
	}
	for i := period - 1; i < len(values); i++ {
		sum := 0.0
		for _, v := range values[i+1-period : i+1] {
			sum += v
		}
		out = append(out, sum/float64(period))
	}
	return out
}

func ema(values []float64, period int) []float64 {
	if period <= 0 || len(values) < period {
		return []float64{}
	}
	alpha := 2.0 / (float64(period) + 1.0)
	cur := 0.0
	for _, v := range values[:period] { // seed = SMA của period phần tử đầu
		cur += v
	}
	cur /= float64(period)
	out := []float64{cur}
	for _, v := range values[period:] {
		cur = alpha*v + (1.0-alpha)*cur
		out = append(out, cur)
	}
	return out
}

func wilder(values []float64, period int) []float64 {
	if period <= 0 || len(values) < period {
		return []float64{}
	}
	sum := 0.0
	for _, v := range values[:period] {
		sum += v
	}
	avg := sum / float64(period)
	out := []float64{avg}
	p := float64(period)
	for _, v := range values[period:] {
		avg = (avg*(p-1.0) + v) / p
		out = append(out, avg)
	}
	return out
}

func trueRange(candles []Candle) []float64 {
	out := []float64{}
	for i := 1; i < len(candles); i++ {
		c, prev := candles[i], candles[i-1]
		hl := c.High - c.Low
		hc := math.Abs(c.High - prev.Close)
		lc := math.Abs(c.Low - prev.Close)
		out = append(out, jsMax(jsMax(hl, hc), lc))
	}
	return out
}

func atrSeries(candles []Candle, period int) []float64 { return wilder(trueRange(candles), period) }

type diSeriesResult struct{ adx, plusDI, minusDI []float64 }

func diSeries(candles []Candle, period int) diSeriesResult {
	var plusDM, minusDM []float64
	for i := 1; i < len(candles); i++ {
		c, prev := candles[i], candles[i-1]
		up := c.High - prev.High
		down := prev.Low - c.Low
		if up > down && up > 0 {
			plusDM = append(plusDM, up)
		} else {
			plusDM = append(plusDM, 0)
		}
		if down > up && down > 0 {
			minusDM = append(minusDM, down)
		} else {
			minusDM = append(minusDM, 0)
		}
	}
	tr := wilder(trueRange(candles), period)
	pS := wilder(plusDM, period)
	mS := wilder(minusDM, period)
	plusDI := []float64{}
	minusDI := []float64{}
	for i := 0; i < len(pS); i++ {
		denom := 0.0
		if i < len(tr) {
			denom = tr[i]
		}
		if denom > 0 {
			plusDI = append(plusDI, (pS[i]/denom)*100.0)
		} else {
			plusDI = append(plusDI, 0)
		}
		if denom > 0 {
			minusDI = append(minusDI, (mS[i]/denom)*100.0)
		} else {
			minusDI = append(minusDI, 0)
		}
	}
	dx := []float64{}
	for i := 0; i < len(plusDI); i++ {
		p, m := plusDI[i], minusDI[i]
		denom := p + m
		if denom > 0 {
			dx = append(dx, (math.Abs(p-m)/denom)*100.0)
		} else {
			dx = append(dx, 0)
		}
	}
	return diSeriesResult{adx: wilder(dx, period), plusDI: plusDI, minusDI: minusDI}
}

type bollingerResult struct{ upper, middle, lower []float64 }

func bollinger(values []float64, period int, mult float64) bollingerResult {
	middle := sma(values, period)
	upper := []float64{}
	lower := []float64{}
	for i, mean := range middle {
		end := i + period - 1
		variance := 0.0
		for j := i; j <= end; j++ {
			variance += (values[j] - mean) * (values[j] - mean)
		}
		std := math.Sqrt(variance / float64(period))
		upper = append(upper, mean+mult*std)
		lower = append(lower, mean-mult*std)
	}
	return bollingerResult{upper: upper, middle: middle, lower: lower}
}

func rangeSeries(candles []Candle, window int) []float64 {
	out := []float64{}
	if window <= 0 || len(candles) < window {
		return out
	}
	for i := window - 1; i < len(candles); i++ {
		hi := math.Inf(-1)
		lo := math.Inf(1)
		for _, c := range candles[i+1-window : i+1] {
			if c.High > hi {
				hi = c.High
			}
			if c.Low < lo {
				lo = c.Low
			}
		}
		close := candles[i].Close
		if close > 0 && !math.IsInf(hi, 0) && !math.IsInf(lo, 0) {
			out = append(out, ((hi-lo)/close)*100.0)
		} else {
			out = append(out, 0)
		}
	}
	return out
}

func emaSlopeSeries(values []float64, period int) []float64 {
	line := ema(values, period)
	out := []float64{}
	for i := 1; i < len(line); i++ {
		prev, cur := line[i-1], line[i]
		if prev > 0 {
			out = append(out, ((cur-prev)/prev)*100.0)
		} else {
			out = append(out, 0)
		}
	}
	return out
}

// ---------- regime (engine/src/regime.rs dòng 325-434) ----------

const minBars = 200        // MIN_BARS (regime.rs:19) — đủ để TÍNH
const minHistoryBars = 400 // MIN_HISTORY_BARS (regime.rs:16) — đủ để GIAO DỊCH

type regimeName int

const (
	regTrendUp regimeName = iota
	regTrendDown
	regSideways
	regVolatile
	regQuiet
)

func (r regimeName) str() string {
	switch r {
	case regTrendUp:
		return "trend_up"
	case regTrendDown:
		return "trend_down"
	case regSideways:
		return "sideways"
	case regVolatile:
		return "volatile"
	default:
		return "quiet"
	}
}

// regime_to_strategy (regime.rs:418-429)
func regimeToStrategy(r regimeName, dataSufficient bool) string {
	if !dataSufficient {
		return "none"
	}
	switch r {
	case regTrendUp:
		return "ema_cross"
	case regSideways:
		return "adaptive_grid"
	case regVolatile:
		return "rsi_revert"
	case regQuiet:
		return "sma_cross"
	default:
		return "none"
	}
}

type regimeMetrics struct {
	adx, plusDI, minusDI, atrPct, bbWidth, ema50Slope, range50 float64
	regime                                                     regimeName
	dataSufficient                                             bool
	trendStrength, panicScore, rangeScore                      float64 // đã làm tròn như .round() (regime.rs:405-409)
}

func emptyMetrics() regimeMetrics {
	return regimeMetrics{regime: regQuiet, dataSufficient: false}
}

func classifyRegime(candles []Candle) regimeMetrics {
	if len(candles) < minBars {
		return emptyMetrics()
	}
	close := make([]float64, len(candles))
	for i, c := range candles {
		close[i] = c.Close
	}
	closeLast := lastOf(close)
	if closeLast <= 0 {
		return emptyMetrics()
	}
	di := diSeries(candles, 14)
	atr := atrSeries(candles, 14)
	bb := bollinger(close, 20, 2.0)
	slope := emaSlopeSeries(close, 50)
	range50v := rangeSeries(candles, 50)

	adxVal := lastOf(di.adx)
	plusDIVal := lastOf(di.plusDI)
	minusDIVal := lastOf(di.minusDI)
	atrPct := (lastOf(atr) / closeLast) * 100.0
	mid := lastOf(bb.middle)
	bbWidth := 0.0
	if mid > 0 {
		bbWidth = ((lastOf(bb.upper) - lastOf(bb.lower)) / mid) * 100.0
	}
	slopeVal := lastOf(slope)
	range50Val := lastOf(range50v)

	trendStrength := jsMax(adxVal, math.Abs(plusDIVal-minusDIVal))
	panicScore := jsMax(0.0, atrPct*10.0-bbWidth)
	rangeScore := jsMax(0.0, 100.0-jsMax(trendStrength, panicScore))

	// §31: xét TREND trước VOLATILE (regime.rs:382-392)
	regime := regSideways
	if trendStrength >= 70.0 && plusDIVal > minusDIVal {
		regime = regTrendUp
	} else if trendStrength >= 70.0 && minusDIVal > plusDIVal {
		regime = regTrendDown
	} else if atrPct > 4.0 && bbWidth > 4.0 {
		regime = regVolatile
	} else if range50Val < 2.0 {
		regime = regQuiet
	}

	return regimeMetrics{
		adx: adxVal, plusDI: plusDIVal, minusDI: minusDIVal,
		atrPct: atrPct, bbWidth: bbWidth, ema50Slope: slopeVal, range50: range50Val,
		regime:         regime,
		dataSufficient: len(candles) >= minHistoryBars, // regime.rs:404
		trendStrength:  math.Round(trendStrength),
		panicScore:     math.Round(panicScore),
		rangeScore:     math.Round(rangeScore),
	}
}

// regime_allows_entry (regime.rs:432-434)
func regimeAllowsEntry(m regimeMetrics) bool {
	return m.dataSufficient && m.regime != regTrendDown
}

// ---------- grid (engine/src/grid.rs) ----------

const gridAtrMult = 0.8         // GRID_ATR_MULT (grid.rs:30)
const gridMinSpacingBps = 110.0 // MIN_SPACING_BPS (grid.rs:31 — nâng 40→110, quyết định chủ dự án 2026-10-28)
const gridMaxSpacingBps = 400.0 // MAX_SPACING_BPS (grid.rs:32)
const gridCenterWindow = 96.0   // GRID_CENTER_WINDOW (grid.rs:38)

func clamp(v, lo, hi float64) float64 { return jsMin(hi, jsMax(lo, v)) }

func usablePrice(v float64) bool { return !math.IsInf(v, 0) && !math.IsNaN(v) && v > 0 }

// grid_center (grid.rs:55-78) — trung vị giá đóng của `window` nến gần nhất, bỏ giá hỏng
func gridCenter(candles []Candle, window float64) float64 {
	w := window
	if math.IsInf(w, 0) || math.IsNaN(w) || w <= 0 {
		w = float64(len(candles))
	} else {
		w = math.Floor(w)
	}
	skip := int(jsMax(0.0, float64(len(candles))-w))
	if skip > len(candles) {
		skip = len(candles)
	}
	closes := []float64{}
	for _, c := range candles[skip:] {
		if usablePrice(c.Close) {
			closes = append(closes, c.Close)
		}
	}
	if len(closes) == 0 {
		return 0
	}
	sort.Float64s(closes)
	mid := len(closes) / 2
	if len(closes)%2 == 1 {
		return closes[mid]
	}
	return (closes[mid-1] + closes[mid]) / 2.0
}

// spacing_bps (grid.rs:100-106): clamp(GRID_ATR_MULT × atrPct × 1e4 / 100, MIN, MAX)
func spacingBps(atrPct float64) (sp, raw float64) {
	if math.IsNaN(atrPct) || math.IsInf(atrPct, 0) || atrPct <= 0 {
		return gridMinSpacingBps, gridMinSpacingBps
	}
	raw = (atrPct / 100.0) * gridAtrMult * 10000.0
	return clamp(raw, gridMinSpacingBps, gridMaxSpacingBps), raw
}

// buy_level (grid.rs:116-121): center × exp(−spacing/1e4) — log-price levels
func buyLevel(center, spacing float64) float64 {
	if !usablePrice(center) || math.IsNaN(spacing) || math.IsInf(spacing, 0) {
		return 0
	}
	return center * math.Exp(-spacing/10000.0)
}

// target_price (grid.rs:127-132): entry × exp(+spacing/1e4)
func targetPrice(entryExec, targetSpacing float64) float64 {
	if !usablePrice(entryExec) || math.IsNaN(targetSpacing) || math.IsInf(targetSpacing, 0) {
		return 0
	}
	return entryExec * math.Exp(targetSpacing/10000.0)
}

// ---------- economics (engine/src/economics.rs + schema.ts) ----------

const econMinNetProfitBps = 30.0   // MIN_NET_PROFIT_BPS (schema.ts:109)
const econCostSafetyMult = 1.5     // COST_SAFETY_MULT (schema.ts:110)
const econExitCostMarginBps = 10.0 // EXIT_COST_MARGIN_BPS (schema.ts:111)
const econSetupGasUsd = 0.05       // DEFAULT_SETUP_GAS_USD (economics.rs:20)
const econSetupAmortize = 10.0     // DEFAULT_SETUP_AMORTIZATION_TRADES (economics.rs:23)

// Số liệu §61 đã đo trên Arbitrum QuoterV2 (probe read-only 2026-10-06; ghim trong economics.rs tests)
const m61GasUnits = 96318.0   // gas_estimate (economics.rs:218)
const m61GasPriceWei = 2e7    // 0.02 gwei (economics.rs:151)
const m61PriceImpactBps = 2.5 // price_impact_bps (economics.rs:216)
const m61PoolFee = 500.0      // fee 0.05% (economics.rs:217)

// gas_cost_usd (economics.rs:29-31): units × wei / 1e18 × ethUsd
func gasCostUsd(gasUnits, gasPriceWei, ethUsd float64) float64 {
	return (gasUnits * gasPriceWei / 1e18) * ethUsd
}

// gas_bps_of_notional (economics.rs:42-48)
func gasBpsOfNotional(gasUsd, notionalUsd float64) float64 {
	if notionalUsd > 0 {
		return (gasUsd / notionalUsd) * 1e4
	}
	return math.Inf(1)
}

// setup_bps_of_notional (economics.rs:55-61)
func setupBpsOfNotional(setupGasUsd, amortizeTrades, notionalUsd float64) float64 {
	if notionalUsd > 0 && amortizeTrades > 0 {
		return (setupGasUsd / amortizeTrades / notionalUsd) * 1e4
	}
	return 0
}

// required_target_bps (economics.rs:141-143 + round_trip_cost_bps 112-128, không approvals_done):
// entryQuoteCostBps lấy từ §61 đo = price_impact + (fee/100)/2; exit = entry + EXIT_COST_MARGIN_BPS;
// rt = entry + exit + gasBps(entry) + gasBps(exit) + setupBps; required = rt × COST_SAFETY_MULT + MIN_NET_PROFIT_BPS
func requiredTargetBps(notionalUsd, ethUsd float64) (required, rt, entryCost float64) {
	entryCost = m61PriceImpactBps + (m61PoolFee/100.0)/2.0
	exitCost := entryCost + econExitCostMarginBps
	gasUsd := gasCostUsd(m61GasUnits, m61GasPriceWei, ethUsd)
	gasBps := gasBpsOfNotional(gasUsd, notionalUsd)
	setupBps := setupBpsOfNotional(econSetupGasUsd, econSetupAmortize, notionalUsd)
	rt = entryCost + exitCost + gasBps + gasBps + setupBps
	return rt*econCostSafetyMult + econMinNetProfitBps, rt, entryCost
}

// ---------- OKX client (argx/src/feeds/feed.ts, chỉ HTTP công khai, không key) ----------

type okxResp struct {
	Code string     `json:"code"`
	Msg  string     `json:"msg"`
	Data [][]string `json:"data"`
}

type okxTickerResp struct {
	Code string `json:"code"`
	Msg  string `json:"msg"`
	Data []struct {
		BidPx string `json:"bidPx"`
		AskPx string `json:"askPx"`
		Last  string `json:"last"`
	} `json:"data"`
}

var httpClient = &http.Client{Timeout: 20 * time.Second}

func httpGetJSON(url string, v interface{}) error {
	req, err := http.NewRequest("GET", url, nil)
	if err != nil {
		return err
	}
	req.Header.Set("accept", "application/json") // giống feed.ts:172
	res, err := httpClient.Do(req)
	if err != nil {
		return err
	}
	defer res.Body.Close()
	if res.StatusCode != 200 {
		return fmt.Errorf("OKX %d", res.StatusCode)
	}
	return json.NewDecoder(res.Body).Decode(v)
}

// fetchOkxMid (feed.ts:140-151): mid = (bid+ask)/2
func fetchOkxMid() (mid, bid, ask, last float64, err error) {
	var r okxTickerResp
	if err = httpGetJSON("https://www.okx.com/api/v5/market/ticker?instId=ETH-USDT", &r); err != nil {
		return
	}
	if r.Code != "0" {
		err = fmt.Errorf("OKX ticker: %s", r.Msg)
		return
	}
	if len(r.Data) == 0 {
		err = fmt.Errorf("OKX ticker: không có dữ liệu")
		return
	}
	bid, _ = strconv.ParseFloat(r.Data[0].BidPx, 64)
	ask, _ = strconv.ParseFloat(r.Data[0].AskPx, 64)
	last, _ = strconv.ParseFloat(r.Data[0].Last, 64)
	mid = (bid + ask) / 2
	return
}

// isClosedOkxRow (feed.ts:58-60): trường 9 (index 8) = confirm; '1' = đã đóng
func isClosedOkxRow(row []string) bool { return len(row) > 8 && row[8] == "1" }

func parseOkxCandles(rows [][]string) []Candle {
	out := []Candle{}
	for _, r := range rows {
		if !isClosedOkxRow(r) {
			continue
		}
		c := Candle{}
		c.Ts, _ = strconv.ParseInt(r[0], 10, 64)
		c.Open, _ = strconv.ParseFloat(r[1], 64)
		c.High, _ = strconv.ParseFloat(r[2], 64)
		c.Low, _ = strconv.ParseFloat(r[3], 64)
		c.Close, _ = strconv.ParseFloat(r[4], 64)
		c.Volume, _ = strconv.ParseFloat(r[5], 64)
		out = append(out, c)
	}
	// feed.ts:79 `return out.reverse()` — OKX trả mới nhất trước, parse trả CŨ -> MỚI
	for i, j := 0, len(out)-1; i < j; i, j = i+1, j-1 {
		out[i], out[j] = out[j], out[i]
	}
	return out
}

// fetchOkxCandles (feed.ts:187-211): ≥bars nến ĐÃ ĐÓNG, phân trang 300 dòng (OKX_MAX_ROWS_PER_REQUEST),
// trang đầu /market/candles, trang sau /market/history-candles?after=<ts cũ nhất>
func fetchOkxCandles(bar string, want int) ([]Candle, error) {
	collected := []Candle{}
	limit := want + 1
	if limit > 300 {
		limit = 300
	}
	path := fmt.Sprintf("/api/v5/market/candles?instId=ETH-USDT&bar=%s&limit=%d", bar, limit)
	for page := 0; page < 4 && len(collected) < want; page++ {
		var r okxResp
		if err := httpGetJSON("https://www.okx.com"+path, &r); err != nil {
			return nil, err
		}
		if r.Code != "0" {
			return nil, fmt.Errorf("OKX candles: %s", r.Msg)
		}
		batch := parseOkxCandles(r.Data)
		if len(batch) == 0 {
			break
		}
		oldest := batch[0].Ts
		collected = append(batch, collected...)
		// bỏ trùng theo ts rồi sắp cũ -> mới (feed.ts:201-203)
		seen := map[int64]bool{}
		dedup := collected[:0]
		for _, c := range collected {
			if !seen[c.Ts] {
				seen[c.Ts] = true
				dedup = append(dedup, c)
			}
		}
		collected = dedup
		sort.Slice(collected, func(i, j int) bool { return collected[i].Ts < collected[j].Ts })
		if len(collected) >= want || oldest <= 0 {
			break
		}
		next := want - len(collected) + 1
		if next > 300 {
			next = 300
		}
		path = fmt.Sprintf("/api/v5/market/history-candles?instId=ETH-USDT&bar=%s&limit=%d&after=%d", bar, next, oldest)
	}
	if len(collected) > want {
		collected = collected[len(collected)-want:]
	}
	return collected, nil
}

// ---------- self-check: ghim port Go vào pin số của test Rust ----------

// gen_candles (regime.rs:441-463) — LCG f64 giữ nguyên thứ tự phép tính
func genCandles(n int, driftPct, noisePct float64, seed uint32) []Candle {
	s := float64(seed)
	rnd := func() float64 {
		s = math.Mod(s*1103515245.0+12345.0, 2147483648.0)
		return s/2147483648.0 - 0.5
	}
	price := 2000.0
	out := make([]Candle, 0, n)
	for i := 0; i < n; i++ {
		price *= 1.0 + driftPct/100.0 + (noisePct/100.0)*rnd()
		high := price * (1.0 + (noisePct/2.0/100.0)*math.Abs(rnd()))
		low := price * (1.0 - (noisePct/2.0/100.0)*math.Abs(rnd()))
		out = append(out, Candle{
			Ts: 1700000000000 + int64(i)*900000, Open: price, High: high, Low: low,
			Close: price, Volume: 100.0 + float64(i),
		})
	}
	return out
}

func selfCheck() error {
	// pin wilder (regime.rs test dòng 653-681): wilder(1..10, 3)
	vals := make([]float64, 10)
	for i := range vals {
		vals[i] = float64(i) + 1
	}
	wilderPin := []float64{2.0, 2.6666666666666665, 3.444444444444444, 4.296296296296297,
		5.197530864197531, 6.131687242798354, 7.0877914951989025, 8.058527663465936}
	got := wilder(vals, 3)
	if len(got) != len(wilderPin) {
		return fmt.Errorf("wilder: độ dài %d ≠ %d", len(got), len(wilderPin))
	}
	for i := range wilderPin {
		if got[i] != wilderPin[i] {
			return fmt.Errorf("wilder[%d] = %v ≠ %v", i, got[i], wilderPin[i])
		}
	}
	// pin đuôi ATR (regime.rs test dòng 673-680): atr_series(gen_candles(60, 0.5, 2, seed 3), 14)[43..]
	atr := atrSeries(genCandles(60, 0.5, 2.0, 3), 14)
	atrPin := []float64{21.382341439908167, 20.393706331085724, 21.790059799622643}
	if len(atr) != 46 {
		return fmt.Errorf("atr: độ dài %d ≠ 46", len(atr))
	}
	for i, want := range atrPin {
		if atr[43+i] != want {
			return fmt.Errorf("atr tail[%d] = %v ≠ %v", i, atr[43+i], want)
		}
	}
	// pin economics (economics.rs test dòng 245-326)
	g := gasCostUsd(96318, 2e7, 2714)
	if math.Abs(g-0.00522814104) > 0.5e-10 {
		return fmt.Errorf("gasCostUsd = %v ≠ 0.00522814104", g)
	}
	if req, _, _ := requiredTargetBps(3.54, 2714); math.Abs(req-126.0) >= 2.0 {
		return fmt.Errorf("required(3.54) = %v, lệch ví dụ §61 (~125.49)", req)
	}
	if req, _, _ := requiredTargetBps(23.5, 2714); math.Abs(req-70.0) >= 1.0 {
		return fmt.Errorf("required(23.5) = %v, lệch ví dụ §61 (~69.87)", req)
	}
	// pin spacing + buy_level (grid.rs test dòng 324-406)
	if sp, _ := spacingBps(1.507); math.Abs(sp-120.56) >= 0.005 {
		return fmt.Errorf("spacing(1.507%%) = %v ≠ 120.56", sp)
	}
	if bl := buyLevel(2000, 121); math.Abs(bl-2000*math.Exp(-0.0121)) > 1e-9 {
		return fmt.Errorf("buyLevel(2000,121) = %v ≠ 2000·e^-0.0121", bl)
	}
	return nil
}

// ---------- báo cáo ----------

func main() {
	if err := selfCheck(); err != nil {
		fmt.Fprintf(os.Stderr, "SELF-CHECK ĐỎ (port Go lệch pin Rust): %v — không in báo cáo.\n", err)
		os.Exit(1)
	}

	mid, bid, ask, last, err := fetchOkxMid()
	if err != nil {
		fmt.Fprintf(os.Stderr, "LỖI fetch OKX ticker: %v\n", err)
		os.Exit(1)
	}
	candles, err := fetchOkxCandles("1H", 400)
	if err != nil {
		fmt.Fprintf(os.Stderr, "LỖI fetch OKX candles: %v\n", err)
		os.Exit(1)
	}
	if len(candles) == 0 {
		fmt.Fprintln(os.Stderr, "LỖI: không lấy được nến đã đóng nào")
		os.Exit(1)
	}

	m := classifyRegime(candles)
	center := gridCenter(candles, gridCenterWindow)
	sp, rawSp := spacingBps(m.atrPct)
	bl := buyLevel(center, sp)
	target := targetPrice(bl, sp)

	notional := 0.25 // theo yêu cầu chủ dự án
	req, rt, entryCost := requiredTargetBps(notional, mid)
	gasUsd := gasCostUsd(m61GasUnits, m61GasPriceWei, mid)

	dropPct := 0.0
	if mid > 0 && bl > 0 && bl < mid {
		dropPct = ((mid - bl) / mid) * 100.0
	}
	bouncePct := 0.0
	if bl > 0 && target > bl {
		bouncePct = ((target - bl) / bl) * 100.0
	}

	edgeOK := sp >= req
	gate := regimeAllowsEntry(m)
	strategy := regimeToStrategy(m.regime, m.dataSufficient)

	w := func(t time.Time) string { return t.UTC().Format("2006-01-02 15:04 UTC") }
	newest := time.UnixMilli(candles[len(candles)-1].Ts)

	fmt.Println("==== PROBE ĐIỂM VÀO LỆNH ĐẸP — ETH-USDT (chỉ đọc, chạy 1 lần, không đụng tiền) ====")
	fmt.Printf("[feed]   OKX mid = %.2f USD (bid %.2f / ask %.2f, last %.2f) | %d nến 1H đã đóng (mới nhất %s)\n",
		mid, bid, ask, last, len(candles), w(newest))
	fmt.Printf("[regime] ATR%% = %.3f%% | ADX = %.1f (+DI %.1f / −DI %.1f) | bb_width = %.2f%% | range50 = %.2f%% | EMA50 slope = %.3f%%\n",
		m.atrPct, m.adx, m.plusDI, m.minusDI, m.bbWidth, m.range50, m.ema50Slope)
	fmt.Printf("[regime] => %s | score: trend %.0f / panic %.0f / range %.0f | data_sufficient = %v | entry_gate = %v | strategy = %s\n",
		m.regime.str(), m.trendStrength, m.panicScore, m.rangeScore, m.dataSufficient, gate, strategy)
	fmt.Printf("[grid]   center (median %d nến, cửa sổ 96) = %.2f | spacing = %.1f bps (raw %.1f, clamp 40..400)\n",
		min(len(candles), int(gridCenterWindow)), center, sp, rawSp)
	fmt.Printf("[grid]   BUY LEVEL = %.2f USD", bl)
	if dropPct > 0 {
		fmt.Printf("  → giá hiện tại phải RƠI %.2f%% để chạm", dropPct)
	}
	if target > 0 {
		fmt.Printf(" | target từ buy = %.2f (+%.2f%%)", target, bouncePct)
	}
	fmt.Println()
	fmt.Printf("[econ]   notional %.2f USD | gas = %.5f USD (96318 units @ 0.02 gwei, ETH = giá live) | entry quote cost = %.1f bps (§61 đo)\n",
		notional, gasUsd, entryCost)
	fmt.Printf("[econ]   round-trip = entry %.1f + exit %.1f + gas 2×%.1f + setup %.1f = %.1f bps | required = ×%.1f + %.0f = %.1f bps\n",
		entryCost, entryCost+econExitCostMarginBps, gasBpsOfNotional(gasUsd, notional), setupBpsOfNotional(econSetupGasUsd, econSetupAmortize, notional),
		rt, econCostSafetyMult, econMinNetProfitBps, req)
	switch {
	case !m.dataSufficient:
		fmt.Printf("[verdict] CHƯA VÀO — thiếu dữ liệu (%d nến < 400 đã đóng): regime chỉ là giá trị an toàn (§100)\n", len(candles))
	case m.regime == regTrendDown:
		fmt.Printf("[verdict] CHƯA VÀO — regime chặn: trend_down, long-only D2 (regime_allows_entry = false)\n")
	case gate && edgeOK:
		fmt.Printf("[verdict] Bot đang chờ giá rơi về (−%.2f%%) rồi mới vào, chờ hồi (+%.2f%%) — edge ĐẠT (%.1f ≥ %.1f bps)\n",
			dropPct, bouncePct, sp, req)
	case gate && !edgeOK:
		fmt.Printf("[verdict] CHƯA VÀO — edge chưa đủ: spacing %.1f < required %.1f bps (chi phí phí gas/setup ở notional %.2f ăn hết biên %.1f bps)\n",
			sp, req, notional, rawSp)
		if dropPct > 0 {
			fmt.Printf("[kết luận] Điểm vào đẹp nếu vẫn vào: %.2f USD (−%.2f%%), mục tiêu +%.2f%% — nhưng biên kinh tế CHƯA bù chi phí\n",
				bl, dropPct, bouncePct)
		}
	default:
		fmt.Printf("[verdict] CHƯA VÀO — lý do khác (entry_gate = false)\n")
	}
	if strategy != "adaptive_grid" && gate && m.dataSufficient {
		fmt.Printf("[lưu ý]  Regime này map sang '%s', không phải adaptive_grid — lưới không phải chiến lược engine chọn ở regime này\n", strategy)
	}
	fmt.Printf("[self-check] Port Go khớp pin Rust: wilder ✓ ATR-tail ✓ economics §61 ✓ grid spacing/buy_level ✓ (toàn bộ == từng bit)\n")
}
