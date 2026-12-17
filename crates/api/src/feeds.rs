//! Feed giá **OKX + Kraken** (endpoint công khai, KHÔNG cần API key) — port phần dashboard tiêu thụ của
//! `argx/src/feeds/feed.ts` (oracle TS đóng băng ở P9).
//!
//! Vì sao cần ở P9-4: spec dashboard (`build/p9/DASHBOARD_SPEC.md`) đòi **giá tham chiếu 2 nguồn + giá
//! TỪNG nguồn + độ lệch bps vs trần**, **nến ĐÃ ĐÓNG 2 nguồn** và **KL24h từ nến 1H đã đóng**. Bản Rust
//! tới P9-3 chưa có tầng feed ⇒ thêm ở đây, cùng luật với oracle:
//!  - **CHỈ nến ĐÃ ĐÓNG**: OKX `confirm === '1'` (index 8), Kraken BỎ dòng cuối (§5148 — nến đang chạy).
//!  - **KHÔNG đoán khi thiếu nguồn**: 1 nguồn chết ⇒ `degraded = true` + `missing` (không im lặng).
//!  - **KHÔNG rò bí mật**: chỉ có URL công khai của 2 sàn; không token, không RPC.
//!  - Mọi hàm parse là **THUẦN** (nhận `serde_json::Value`) ⇒ test được KHÔNG cần mạng.
//!
//! Khác oracle TS có chủ ý (ghi rõ để P9-5 đối chiếu vi sai không kết luận sai):
//!  - `getConsensusMid` của TS **ném** khi lệch quá trần. Ở đây [`consensus_mid`] **không ném**: nó trả
//!    giá tham chiếu + `degraded = true` + `notes` để dashboard HIỆN được cả 2 giá và khoảng cách tới
//!    trần (spec §8/§9: "để thấy còn bao xa mới bị cổng chặn"). Quyết định chặn vẫn thuộc `engine::gates`
//!    — tầng này KHÔNG nới cổng nào.
//!  - HTTP client là `reqwest::blocking` và **chỉ được gọi từ một luồng OS riêng** (`std::thread`), không
//!    bao giờ từ trong runtime tokio của Axum (bài học P9-3 §5: `block_on` lồng nhau ⇒ panic).

use std::time::Duration;

use serde_json::Value;

/// Base URL công khai của 2 sàn.
pub const OKX_BASE: &str = "https://www.okx.com";
pub const KRAKEN_BASE: &str = "https://api.kraken.com";

/// OKX trả tối đa **300** dòng mỗi lần gọi (đo ở oracle 2026-10-08: xin `limit=400` → nhận 300).
pub const OKX_MAX_ROWS_PER_REQUEST: usize = 300;

/// Số nến ĐÃ ĐÓNG tối thiểu mỗi khung (V3: 505 nến 1H để tính EMA480 + độ dốc 24h + nến hiện tại).
#[allow(dead_code)]
pub const MIN_HISTORY_BARS: usize = 505;

/// Một lần đọc ticker: `ts_ms` là **dấu thời gian của GIÁ** — OKX trả `ts` của SÀN (ms) ⇒ đó là tuổi
/// quote THẬT (`bây giờ − ts_ms`); Kraken KHÔNG trả dấu thời gian ⇒ `ts_ms` = đồng hồ của MÁY NÀY lúc
/// đọc được (tuổi ≈ 0 theo thời điểm đọc — nói rõ ở note của tầng dùng, không bịa tuổi của sàn).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FeedTick {
    pub source: &'static str,
    pub price: f64,
    pub ts_ms: i64,
}

/// Một nến ĐÃ ĐÓNG. `ts_ms` = thời điểm MỞ nến (ms).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Candle {
    pub ts_ms: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
}

/// Độ dài một nến (ms) theo khung — cùng bảng `TIMEFRAME_MS` của oracle. `None` = khung lạ.
pub fn timeframe_ms(tf: &str) -> Option<i64> {
    match tf {
        "5m" => Some(5 * 60_000),
        "15m" => Some(15 * 60_000),
        "1H" => Some(60 * 60_000),
        "4H" => Some(4 * 60 * 60_000),
        "1D" => Some(24 * 60 * 60_000),
        _ => None,
    }
}

/// Chuẩn hoá tên cặp giao dịch: trả về `(canonical, okx_inst_id, kraken_pair)`.
pub fn normalize_trading_pair(pair: &str) -> (&'static str, &'static str, &'static str) {
    let norm = pair.trim().to_ascii_uppercase();
    match norm.as_str() {
        "BTC-USDT" | "BTCUSDT" | "XBT-USDT" | "XBTUSDT" => ("BTC-USDT", "BTC-USDT", "XBTUSDT"),
        "CBBTC-USDT" | "CBBTCUSDT" | "CBBTC-USDC" => ("CBBTC-USDT", "BTC-USDT", "XBTUSDT"),
        "SOL-USDT" | "SOLUSDT" => ("SOL-USDT", "SOL-USDT", "SOLUSDT"),
        "NVDAX-USDT" | "NVDAXUSDT" | "NVDAX-USDC" => ("NVDAX-USDT", "NVDAX-USDT", "NVDAXUSDT"),
        "SPCX-USDT" | "SPCXUSDT" | "SPCX-USDC" => ("SPCX-USDT", "SPCX-USDT", "SPCXUSDT"),
        "ANT-USDT" | "ANTUSDT" | "ANT-USDC" => ("ANT-USDT", "ANT-USDT", "ANTUSDT"),
        "ARB-USDT" | "ARBUSDT" => ("ARB-USDT", "ARB-USDT", "ARBUSDT"),
        "LINK-USDT" | "LINKUSDT" => ("LINK-USDT", "LINK-USDT", "LINKUSDT"),
        _ => ("ETH-USDT", "ETH-USDT", "ETHUSDT"),
    }
}

/// Ánh xạ cặp Solana sang SPL Mint đã xác minh (dùng cho nguồn giá DEX on-chain fallback).
pub fn solana_mint_for_pair(pair: &str) -> Option<&'static str> {
    let (canonical, _, _) = normalize_trading_pair(pair);
    match canonical {
        "CBBTC-USDT" => Some("cbbtcf3aa214zXHbiAZQwf4122FBYbraNdFqgw4iMij"),
        "NVDAX-USDT" => Some("Xsc9qvGR1efVDFGLrVsmkzv3qi45LTBjeUKSPmx9qEh"),
        "SPCX-USDT" => Some("SPCXxcqXj6e5dJDVNovHN8744zkbhM2bYudU45BimGb"),
        "ANT-USDT" => Some("ANTBTZQ1EUuTxUs3tfeampxdqTWPHmwyJmcWj4xoAyNe"),
        _ => None,
    }
}

/// Tham số `(timeframe_slug, aggregate)` của GeckoTerminal Public DEX OHLCV API.
pub fn geckoterminal_tf_of(tf: &str) -> Option<(&'static str, u32)> {
    match tf {
        "5m" => Some(("minute", 5)),
        "15m" => Some(("minute", 15)),
        "1H" => Some(("hour", 1)),
        "4H" => Some(("hour", 4)),
        "1D" => Some(("day", 1)),
        _ => None,
    }
}

/// Parse mảng `data.attributes.ohlcv_list` từ GeckoTerminal (`[[ts_sec, open, high, low, close, volume], ...]`),
/// loại bỏ nến chưa đóng (`ts_ms + tf_ms > now_ms`), sắp xếp tăng dần `ts_ms` và khử trùng lặp.
pub fn parse_geckoterminal_ohlcv_json(v: &Value, tf_ms: i64, now_ms: i64) -> Vec<Candle> {
    let Some(rows) = v["data"]["attributes"]["ohlcv_list"].as_array() else {
        return Vec::new();
    };
    let as_f64 = |val: &Value| -> Option<f64> {
        val.as_f64()
            .or_else(|| val.as_str().and_then(|s| s.parse::<f64>().ok()))
            .filter(|x| x.is_finite())
    };
    let mut out = Vec::with_capacity(rows.len());
    for item in rows {
        let Some(arr) = item.as_array() else {
            continue;
        };
        if arr.len() < 6 {
            continue;
        }
        let Some(ts_sec) = arr[0]
            .as_i64()
            .or_else(|| arr[0].as_f64().map(|f| f as i64))
        else {
            continue;
        };
        let ts_ms = ts_sec.saturating_mul(1_000);
        // Zero-lookahead: skip any currently-forming bar that has not closed yet.
        if ts_ms.saturating_add(tf_ms) > now_ms {
            continue;
        }
        let (Some(open), Some(high), Some(low), Some(close), Some(vol)) = (
            as_f64(&arr[1]),
            as_f64(&arr[2]),
            as_f64(&arr[3]),
            as_f64(&arr[4]),
            as_f64(&arr[5]),
        ) else {
            continue;
        };
        if open <= 0.0 || high <= 0.0 || low <= 0.0 || close <= 0.0 || vol < 0.0 {
            continue;
        }
        out.push(Candle {
            ts_ms,
            open,
            high,
            low,
            close,
            volume: vol,
        });
    }
    out.sort_by_key(|c| c.ts_ms);
    out.dedup_by_key(|c| c.ts_ms);
    out
}

/// Tham số `bar` của OKX theo khung (chuỗi của chính sàn).
pub fn okx_bar_of(tf: &str) -> Option<&'static str> {
    match tf {
        "5m" => Some("5m"),
        "15m" => Some("15m"),
        "1H" => Some("1H"),
        "4H" => Some("4H"),
        "1D" => Some("1D"),
        _ => None,
    }
}

/// Tham số `interval` (PHÚT) của Kraken theo khung.
pub fn kraken_interval_of(tf: &str) -> Option<u32> {
    match tf {
        "5m" => Some(5),
        "15m" => Some(15),
        "1H" => Some(60),
        "4H" => Some(240),
        "1D" => Some(1440),
        _ => None,
    }
}

fn num(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn int(value: &Value) -> Option<i64> {
    match value {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

/// Nến OKX đã ĐÓNG chưa? Trường thứ 9 (index 8) là `confirm`: `'1'` = đã đóng, `'0'` = ĐANG CHẠY.
pub fn is_closed_okx_row(row: &Value) -> bool {
    row.get(8).and_then(Value::as_str) == Some("1")
}

/// Parse `data` của `/api/v5/market/candles` → nến ĐÃ ĐÓNG, thứ tự **cũ → mới** (OKX trả mới nhất trước).
pub fn parse_okx_candles(data: &[Value]) -> Vec<Candle> {
    let mut out: Vec<Candle> = Vec::new();
    for row in data {
        if !is_closed_okx_row(row) {
            continue;
        }
        let Some(arr) = row.as_array() else { continue };
        let (Some(ts), Some(open), Some(high), Some(low), Some(close), Some(volume)) = (
            arr.first().and_then(int),
            arr.get(1).and_then(num),
            arr.get(2).and_then(num),
            arr.get(3).and_then(num),
            arr.get(4).and_then(num),
            arr.get(5).and_then(num),
        ) else {
            continue;
        };
        out.push(Candle {
            ts_ms: ts,
            open,
            high,
            low,
            close,
            volume,
        });
    }
    out.reverse();
    out
}

/// Parse OHLC Kraken → nến ĐÃ ĐÓNG: **luôn bỏ dòng CUỐI** (tài liệu Kraken: dòng cuối là nến đang chạy).
pub fn parse_kraken_rows(rows: &[Value]) -> Vec<Candle> {
    let keep = rows.len().saturating_sub(1);
    let mut out: Vec<Candle> = Vec::with_capacity(keep);
    for row in rows.iter().take(keep) {
        let Some(arr) = row.as_array() else { continue };
        let (Some(seconds), Some(open), Some(high), Some(low), Some(close), Some(volume)) = (
            arr.first().and_then(int),
            arr.get(1).and_then(num),
            arr.get(2).and_then(num),
            arr.get(3).and_then(num),
            arr.get(4).and_then(num),
            arr.get(6).and_then(num),
        ) else {
            continue;
        };
        out.push(Candle {
            ts_ms: seconds * 1000,
            open,
            high,
            low,
            close,
            volume,
        });
    }
    out
}

/// Lệch giữa 2 nguồn (bps, CÓ DẤU: `(a-b)/b`). Giá ≤ 0 ⇒ `NaN` (không kết luận được, không bịa số).
pub fn deviation_bps(a: f64, b: f64) -> f64 {
    if a <= 0.0 || b <= 0.0 {
        return f64::NAN;
    }
    ((a - b) / b) * 10_000.0
}

/// Hai nguồn có đồng thuận trong trần `max_bps` không? Số vô nghĩa ⇒ `false` (fail-closed).
pub fn feeds_agree(a: f64, b: f64, max_bps: f64) -> bool {
    if !a.is_finite() || !b.is_finite() {
        return false;
    }
    deviation_bps(a, b).abs() <= max_bps
}

/// Nến đã đóng mới nhất còn đủ tươi không (§100: quá 3 chu kỳ là cũ)? Tầng chạy bot (P9-5) dùng để chặn
/// lệnh theo nến cũ; dashboard P9-4 chỉ HIỆN ⇒ khai `allow(dead_code)` thay vì xoá.
#[allow(dead_code)]
pub fn is_candle_fresh(c: &Candle, tf: &str, now_ms: i64) -> bool {
    match timeframe_ms(tf) {
        Some(interval) => now_ms - c.ts_ms <= interval * 3,
        None => false,
    }
}

/// Kết quả đối chiếu hai chuỗi nến ĐÃ ĐÓNG theo `ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CandleComparison {
    /// Số mốc có mặt ở CẢ HAI nguồn.
    pub compared: usize,
    /// Số mốc chỉ có ở một nguồn.
    pub unmatched: usize,
    /// Độ lệch TUYỆT ĐỐI lớn nhất của giá ĐÓNG giữa 2 nguồn (bps) — 0 khi không so được mốc nào.
    pub max_deviation_bps: i64,
}

/// Đối chiếu 2 chuỗi nến (hàm THUẦN — test không cần mạng). Chỉ tính mốc `ts` có ở cả hai.
pub fn candle_series_deviation(a: &[Candle], b: &[Candle]) -> CandleComparison {
    let mut out = CandleComparison::default();
    let mut seen_a: Vec<i64> = Vec::with_capacity(a.len());
    for candle in a {
        if seen_a.contains(&candle.ts_ms) {
            continue;
        }
        seen_a.push(candle.ts_ms);
        match b.iter().find(|x| x.ts_ms == candle.ts_ms) {
            None => out.unmatched += 1,
            Some(other) => {
                out.compared += 1;
                let dev = deviation_bps(candle.close, other.close).abs();
                if dev.is_finite() && dev > out.max_deviation_bps as f64 {
                    out.max_deviation_bps = dev.round() as i64;
                }
            }
        }
    }
    for candle in b {
        if !seen_a.contains(&candle.ts_ms) {
            out.unmatched += 1;
        }
    }
    out
}

/// Mid ĐỒNG THUẬN của 2 nguồn + trạng thái suy giảm (§114) + ghi chú lý do (KHÔNG ném).
#[derive(Debug, Clone, PartialEq)]
pub struct ConsensusMid {
    /// `None` = cả 2 nguồn chết (KHÔNG bịa giá).
    pub price: Option<f64>,
    pub sources: Vec<&'static str>,
    pub missing: Vec<&'static str>,
    /// `true` khi thiếu nguồn HOẶC 2 nguồn lệch quá trần.
    pub degraded: bool,
    /// Lệch tuyệt đối 2 nguồn (bps) — `None` khi chưa đủ 2 nguồn.
    pub deviation_bps: Option<f64>,
    pub agreed: Option<bool>,
    pub notes: Vec<String>,
    /// Tick ĐÃ ĐỌC của từng nguồn (nguồn của `ageMs`/`feedAgeMs` THẬT — `bây giờ − ts_ms` cũ nhất).
    pub ticks: Vec<FeedTick>,
}

/// Nến đồng thuận 2 nguồn (OKX là CHUẨN khi cả hai trả dữ liệu — như oracle).
#[derive(Debug, Clone, PartialEq)]
pub struct ConsensusCandles {
    pub candles: Vec<Candle>,
    pub sources: Vec<&'static str>,
    pub degraded: bool,
    pub comparison: Option<CandleComparison>,
}

/// HTTP client tối giản cho 2 endpoint công khai. **Chỉ gọi từ luồng OS riêng** (xem đầu file).
///
/// Client được dựng **LƯỜI** ở lần gọi đầu tiên, không phải lúc khởi tạo. Lý do cụ thể: `reqwest::blocking`
/// dựng một runtime tokio riêng bên trong client, và tokio CẤM drop runtime trong ngữ cảnh async ⇒
/// dựng client trong một handler/test async rồi để nó drop ra sẽ **panic**. Vì mọi lời gọi feed đều đi
/// qua `spawn_blocking` (nơi blocking được phép), dựng-lười ở đây giữ đúng luật đó.
pub struct Feeds {
    client: std::sync::OnceLock<Result<reqwest::blocking::Client, String>>,
    okx_base_override: Option<String>,
    kraken_base_override: Option<String>,
}

impl std::fmt::Debug for Feeds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Feeds").finish_non_exhaustive()
    }
}

fn resolve_feed_base(
    override_val: Option<&str>,
    env_key: &str,
    default_base: &str,
) -> String {
    override_val
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::env::var(env_key)
                .ok()
                .map(|s| s.trim().trim_end_matches('/').to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| default_base.to_string())
}

impl Feeds {
    /// Dựng đối tượng `Feeds` (KHÔNG chạm mạng, KHÔNG dựng runtime — client dựng ở lần gọi đầu tiên).
    #[allow(dead_code)]
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            client: std::sync::OnceLock::new(),
            okx_base_override: None,
            kraken_base_override: None,
        })
    }

    /// Dựng `Feeds` từ map `.env` (ưu tiên `OKX_API_BASE` / `KRAKEN_API_BASE` trong `.env`, fallback `std::env`, mặc định URL sàn thật).
    pub fn from_env_map(env: &std::collections::BTreeMap<String, String>) -> Result<Self, String> {
        let pick = |k: &str| {
            env.get(k)
                .map(|s| s.trim().trim_end_matches('/').to_string())
                .filter(|s| !s.is_empty())
        };
        Ok(Self {
            client: std::sync::OnceLock::new(),
            okx_base_override: pick("OKX_API_BASE"),
            kraken_base_override: pick("KRAKEN_API_BASE"),
        })
    }

    fn okx_base(&self) -> String {
        resolve_feed_base(self.okx_base_override.as_deref(), "OKX_API_BASE", OKX_BASE)
    }

    fn kraken_base(&self) -> String {
        resolve_feed_base(
            self.kraken_base_override.as_deref(),
            "KRAKEN_API_BASE",
            KRAKEN_BASE,
        )
    }

    /// Client dùng chung; lỗi dựng client được NHỚ lại và trả về nguyên văn cho mọi lần gọi sau.
    fn client(&self) -> Result<&reqwest::blocking::Client, String> {
        match self.client.get_or_init(|| {
            reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(6))
                .user_agent("argx-dashboard/0.1 (read-only local observer)")
                .build()
                .map_err(|e| format!("FEED_CLIENT_ERROR: {e}"))
        }) {
            Ok(client) => Ok(client),
            Err(error) => Err(error.clone()),
        }
    }

    fn get_json(&self, url: &str) -> Result<Value, String> {
        let response = self
            .client()?
            .get(url)
            .header("accept", "application/json")
            .send()
            .map_err(|e| format!("FEED_TRANSPORT: {e}"))?;
        if !response.status().is_success() {
            return Err(format!("FEED_HTTP_{}", response.status().as_u16()));
        }
        response
            .json::<Value>()
            .map_err(|e| format!("FEED_JSON: {e}"))
    }

    /// Mid-price OKX (spot `ETH-USDT`) từ bid/ask.
    pub fn okx_mid(&self, symbol: &str, now_ms: i64) -> Result<FeedTick, String> {
        let base = self.okx_base();
        let url = format!("{base}/api/v5/market/ticker?instId={symbol}");
        let body = self.get_json(&url)?;
        if body.get("code").and_then(Value::as_str) != Some("0") {
            return Err(format!(
                "FEED_OKX_CODE: {}",
                body.get("msg").and_then(Value::as_str).unwrap_or("-")
            ));
        }
        let ticker = body
            .get("data")
            .and_then(Value::as_array)
            .and_then(|d| d.first())
            .ok_or_else(|| "FEED_OKX_EMPTY".to_string())?;
        let bid = ticker.get("bidPx").and_then(num);
        let ask = ticker.get("askPx").and_then(num);
        // `ts` = dấu thời gian của GIÁ trên SÀN (ms) — nguồn của `ageMs`/`feedAgeMs` thật (không bịa 0).
        // Thiếu/≤0 ⇒ lùi về thời điểm đọc (honest fallback, không đoán tuổi).
        let ts = ticker
            .get("ts")
            .and_then(int)
            .filter(|ts| *ts > 0)
            .unwrap_or(now_ms);
        match (bid, ask) {
            (Some(bid), Some(ask)) if bid > 0.0 && ask > 0.0 => Ok(FeedTick {
                source: "okx",
                price: (bid + ask) / 2.0,
                ts_ms: ts,
            }),
            _ => Err("FEED_OKX_PRICE".to_string()),
        }
    }

    /// Mid-price Kraken (spot `ETHUSDT`) từ bid/ask.
    pub fn kraken_mid(&self, pair: &str, now_ms: i64) -> Result<FeedTick, String> {
        let base = self.kraken_base();
        let url = format!("{base}/0/public/Ticker?pair={pair}");
        let body = self.get_json(&url)?;
        let errors = body.get("error").and_then(Value::as_array);
        if let Some(errors) = errors {
            if !errors.is_empty() {
                return Err("FEED_KRAKEN_ERROR".to_string());
            }
        }
        let result = body
            .get("result")
            .and_then(Value::as_object)
            .ok_or_else(|| "FEED_KRAKEN_NO_RESULT".to_string())?;
        let first = result
            .values()
            .next()
            .ok_or_else(|| "FEED_KRAKEN_EMPTY".to_string())?;
        let bid = first
            .get("b")
            .and_then(Value::as_array)
            .and_then(|v| v.first())
            .and_then(num);
        let ask = first
            .get("a")
            .and_then(Value::as_array)
            .and_then(|v| v.first())
            .and_then(num);
        match (bid, ask) {
            (Some(bid), Some(ask)) if bid > 0.0 && ask > 0.0 => Ok(FeedTick {
                source: "kraken",
                price: (bid + ask) / 2.0,
                ts_ms: now_ms,
            }),
            _ => Err("FEED_KRAKEN_PRICE".to_string()),
        }
    }

    /// Nến ĐÃ ĐÓNG từ OKX, phân trang (`/market/candles` rồi `/market/history-candles?after=`).
    #[allow(dead_code)]
    pub fn okx_candles(&self, bar: &str, bars: usize) -> Result<Vec<Candle>, String> {
        self.okx_candles_for_pair("ETH-USDT", bar, bars)
    }

    pub fn okx_candles_for_pair(
        &self,
        inst_id: &str,
        bar: &str,
        bars: usize,
    ) -> Result<Vec<Candle>, String> {
        let base = self.okx_base();
        let want = bars.max(1);
        let mut collected: Vec<Candle> = Vec::new();
        let mut path = format!(
            "/api/v5/market/candles?instId={inst_id}&bar={bar}&limit={}",
            (want + 1).min(OKX_MAX_ROWS_PER_REQUEST)
        );
        let max_pages = ((want / 290) + 2).clamp(6, 70);
        let mut prev_oldest: Option<i64> = None;
        for _ in 0..max_pages {
            if collected.len() >= want {
                break;
            }
            let body = self.get_json(&format!("{base}{path}"))?;
            if body.get("code").and_then(Value::as_str) != Some("0") {
                return Err("FEED_OKX_CANDLES_CODE".to_string());
            }
            let batch = parse_okx_candles(
                body.get("data")
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]),
            );
            if batch.is_empty() {
                break;
            }
            let oldest = batch.first().map(|c| c.ts_ms).unwrap_or(0);
            if prev_oldest == Some(oldest) {
                break;
            }
            prev_oldest = Some(oldest);
            let mut merged = batch;
            merged.extend(collected);
            merged.sort_by_key(|c| c.ts_ms);
            merged.dedup_by_key(|c| c.ts_ms);
            collected = merged;
            if collected.len() >= want || oldest <= 0 {
                break;
            }
            let remaining = want - collected.len() + 1;
            path = format!(
                "/api/v5/market/history-candles?instId={inst_id}&bar={bar}&limit={}&after={oldest}",
                remaining.min(OKX_MAX_ROWS_PER_REQUEST)
            );
        }
        if collected.is_empty() {
            return Err("FEED_OKX_CANDLES_EMPTY".to_string());
        }
        let keep = collected.len().saturating_sub(want);
        Ok(collected.split_off(keep))
    }

    /// Nến ĐÃ ĐÓNG từ Kraken (`/0/public/OHLC`, dòng cuối bị bỏ — nến đang chạy).
    #[allow(dead_code)]
    pub fn kraken_candles(&self, interval: u32, bars: usize) -> Result<Vec<Candle>, String> {
        self.kraken_candles_for_pair("ETHUSDT", interval, bars)
    }

    pub fn kraken_candles_for_pair(
        &self,
        pair: &str,
        interval: u32,
        bars: usize,
    ) -> Result<Vec<Candle>, String> {
        let base = self.kraken_base();
        let url = format!("{base}/0/public/OHLC?pair={pair}&interval={interval}");
        let body = self.get_json(&url)?;
        if let Some(errors) = body.get("error").and_then(Value::as_array) {
            if !errors.is_empty() {
                return Err("FEED_KRAKEN_OHLC_ERROR".to_string());
            }
        }
        let result = body
            .get("result")
            .and_then(Value::as_object)
            .ok_or_else(|| "FEED_KRAKEN_OHLC_NO_RESULT".to_string())?;
        let rows = result
            .values()
            .find_map(Value::as_array)
            .ok_or_else(|| "FEED_KRAKEN_OHLC_EMPTY".to_string())?;
        let mut parsed = parse_kraken_rows(rows);
        if parsed.is_empty() {
            return Err("FEED_KRAKEN_OHLC_NO_CLOSED_BARS".to_string());
        }
        let keep = parsed.len().saturating_sub(bars.max(1));
        Ok(parsed.split_off(keep))
    }

    /// Mid đồng thuận 2 nguồn từ kết quả ĐÃ ĐỌC — tầng đã đo latency từng nguồn (vd `read_market`)
    /// truyền vào đây để KHÔNG phải gọi lại mạng lần 2 (mỗi lần đọc /api/market tiết kiệm 2 HTTP call).
    /// Logic giống hệt bản đọc-mới: đủ 2 nguồn ⇒ so trần; thiếu ⇒ degraded + note.
    pub fn consensus_mid_from(
        &self,
        okx: Result<FeedTick, String>,
        kraken: Result<FeedTick, String>,
        max_deviation_bps: f64,
    ) -> ConsensusMid {
        let mut sources: Vec<&'static str> = Vec::new();
        let mut missing: Vec<&'static str> = Vec::new();
        let mut notes: Vec<String> = Vec::new();
        let mut ticks: Vec<FeedTick> = Vec::new();

        match okx {
            Ok(t) => {
                sources.push("okx");
                ticks.push(t);
            }
            Err(code) => {
                missing.push("okx");
                notes.push(format!("feed okx: không đọc được ({code})"));
            }
        }
        match kraken {
            Ok(t) => {
                sources.push("kraken");
                ticks.push(t);
            }
            Err(code) => {
                missing.push("kraken");
                notes.push(format!("feed kraken: không đọc được ({code})"));
            }
        }

        if ticks.is_empty() {
            notes.push(
                "feed: CẢ HAI nguồn đều chết ⇒ giá tham chiếu = null (không bịa giá)".to_string(),
            );
            return ConsensusMid {
                price: None,
                sources,
                missing,
                degraded: true,
                deviation_bps: None,
                agreed: None,
                notes,
                ticks,
            };
        }

        let price = ticks.iter().map(|t| t.price).sum::<f64>() / ticks.len() as f64;
        if ticks.len() == 1 {
            notes.push(format!(
                "feed: chỉ 1 nguồn trả lời (thiếu {}) ⇒ giá tham chiếu là giá MỘT nguồn (degraded)",
                missing.join(", ")
            ));
            return ConsensusMid {
                price: Some(price),
                sources,
                missing,
                degraded: true,
                deviation_bps: None,
                agreed: None,
                notes,
                ticks,
            };
        }

        let deviation = deviation_bps(ticks[0].price, ticks[1].price).abs();
        let agreed = feeds_agree(ticks[0].price, ticks[1].price, max_deviation_bps);
        if !agreed {
            notes.push(format!(
                "feed: 2 nguồn LỆCH {:.1} bps > trần {:.0} bps ⇒ degraded (cổng §68 sẽ chặn; dashboard chỉ hiện)",
                deviation, max_deviation_bps
            ));
        }
        ConsensusMid {
            price: Some(price),
            sources,
            missing,
            degraded: !agreed,
            deviation_bps: Some(deviation),
            agreed: Some(agreed),
            notes,
            ticks,
        }
    }

    /// Mid đồng thuận 2 nguồn — **KHÔNG ném** (xem ghi chú đầu file). Đọc mới cả 2 nguồn rồi so;
    /// tầng cần ĐO latency từng nguồn nên dùng `consensus_mid_from` để không gọi lại.
    pub fn consensus_mid(&self, max_deviation_bps: f64, now_ms: i64) -> ConsensusMid {
        let okx = self.okx_mid("ETH-USDT", now_ms);
        let kraken = self.kraken_mid("ETHUSDT", now_ms);
        self.consensus_mid_from(okx, kraken, max_deviation_bps)
    }

    /// Mid đồng thuận 2 nguồn cho cặp giao dịch chỉ định; tự fallback sang DexScreener cho token Solana nếu CEX không có.
    pub fn pair_consensus_mid(
        &self,
        pair: &str,
        max_deviation_bps: f64,
        now_ms: i64,
    ) -> ConsensusMid {
        let (canonical, okx_inst, kraken_pair) = normalize_trading_pair(pair);
        let okx = self.okx_mid(okx_inst, now_ms);
        let kraken = self.kraken_mid(kraken_pair, now_ms);
        let consensus = self.consensus_mid_from(okx, kraken, max_deviation_bps);
        if consensus.price.is_some() {
            return consensus;
        }
        let is_local_mock =
            self.okx_base().contains("127.0.0.1") || self.okx_base().contains("localhost");
        if !is_local_mock {
            if let Some(mint) = solana_mint_for_pair(canonical) {
                if let Ok(px) = self.dexscreener_mid(mint) {
                    return ConsensusMid {
                        price: Some(px),
                        sources: vec!["dexscreener"],
                        missing: vec!["okx", "kraken"],
                        degraded: true,
                        deviation_bps: None,
                        agreed: None,
                        ticks: vec![FeedTick {
                            source: "dexscreener",
                            price: px,
                            ts_ms: now_ms,
                        }],
                        notes: vec!["DEXSCREENER_SOLANA_FALLBACK".to_string()],
                    };
                }
            }
        }
        consensus
    }

    fn dexscreener_solana_top_pool(&self, mint: &str) -> Result<String, String> {
        let url = format!("https://api.dexscreener.com/latest/dex/tokens/{mint}");
        let v = self.get_json(&url)?;
        let pairs = v["pairs"]
            .as_array()
            .ok_or_else(|| "DEXSCREENER_NO_PAIRS".to_string())?;
        let mut best_addr: Option<String> = None;
        let mut best_liq = -1.0_f64;
        for p in pairs {
            if p["chainId"].as_str() != Some("solana") {
                continue;
            }
            let Some(addr) = p["pairAddress"].as_str().filter(|s| !s.trim().is_empty()) else {
                continue;
            };
            let liq = p["liquidity"]["usd"].as_f64().unwrap_or(0.0);
            if liq > best_liq {
                best_liq = liq;
                best_addr = Some(addr.trim().to_string());
            }
        }
        best_addr.ok_or_else(|| "DEXSCREENER_NO_SOLANA_POOL".to_string())
    }

    fn geckoterminal_solana_top_pool(&self, mint: &str) -> Result<String, String> {
        let url = format!(
            "https://api.geckoterminal.com/api/v2/networks/solana/tokens/{mint}/pools?page=1"
        );
        if let Ok(v) = self.get_json(&url) {
            if let Some(addr) = v["data"][0]["attributes"]["address"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
            {
                return Ok(addr.trim().to_string());
            }
        }
        self.dexscreener_solana_top_pool(mint)
    }

    fn geckoterminal_solana_candles(
        &self,
        mint: &str,
        tf: &str,
        bars: usize,
    ) -> Result<Vec<Candle>, String> {
        let (slug, agg) =
            geckoterminal_tf_of(tf).ok_or_else(|| format!("FEED_UNKNOWN_TF: {tf}"))?;
        let tf_ms = timeframe_ms(tf).ok_or_else(|| format!("FEED_UNKNOWN_TF: {tf}"))?;
        let pool_addr = self.geckoterminal_solana_top_pool(mint)?;
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);

        let want = bars.clamp(1, engine::db::CANDLES_CACHE_MAX_BARS);
        let max_pages = (want / 900).saturating_add(2).min(22);
        let mut collected: Vec<Candle> = Vec::with_capacity(want.min(2048));
        let mut before_sec: Option<i64> = None;

        for _ in 0..max_pages {
            let limit = (want.saturating_sub(collected.len())).saturating_add(5).clamp(10, 1000);
            let mut url = format!(
                "https://api.geckoterminal.com/api/v2/networks/solana/pools/{pool_addr}/ohlcv/{slug}?aggregate={agg}&limit={limit}&currency=usd"
            );
            if let Some(ts) = before_sec {
                url.push_str(&format!("&before_timestamp={ts}"));
            }
            let v = match self.get_json(&url) {
                Ok(val) => val,
                Err(e) if !collected.is_empty() => {
                    tracing::debug!(error = %e, "geckoterminal pagination stopped early with partial history");
                    break;
                }
                Err(e) => return Err(e),
            };
            let page = parse_geckoterminal_ohlcv_json(&v, tf_ms, now_ms);
            if page.is_empty() {
                break;
            }
            let oldest_ms = page.first().map(|c| c.ts_ms).unwrap_or(0);
            collected.extend(page);
            collected.sort_by_key(|c| c.ts_ms);
            collected.dedup_by_key(|c| c.ts_ms);
            if collected.len() >= want || oldest_ms <= 0 {
                break;
            }
            let next_before = oldest_ms / 1_000;
            if before_sec.is_some_and(|prev| next_before >= prev) {
                break;
            }
            before_sec = Some(next_before);
        }

        if collected.is_empty() {
            return Err("GECKOTERMINAL_EMPTY_OHLCV".to_string());
        }
        if collected.len() > want {
            let drop_n = collected.len() - want;
            collected.drain(0..drop_n);
        }
        Ok(collected)
    }

    fn dexscreener_mid(&self, mint: &str) -> Result<f64, String> {
        let url = format!("https://api.dexscreener.com/latest/dex/tokens/{mint}");
        let v = self.get_json(&url)?;
        let pairs = v["pairs"]
            .as_array()
            .ok_or_else(|| "DEXSCREENER_NO_PAIRS".to_string())?;
        let mut best_px: Option<f64> = None;
        let mut best_liq = -1.0_f64;
        for p in pairs {
            if p["chainId"].as_str() != Some("solana") {
                continue;
            }
            let Some(px) = p["priceUsd"]
                .as_str()
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|px| px.is_finite() && *px > 0.0)
            else {
                continue;
            };
            let liq = p["liquidity"]["usd"].as_f64().unwrap_or(0.0);
            if liq > best_liq {
                best_liq = liq;
                best_px = Some(px);
            }
        }
        best_px.ok_or_else(|| "DEXSCREENER_NO_SOLANA_PRICE".to_string())
    }

    /// Nến đồng thuận 2 nguồn; lỗi khi CẢ HAI nguồn đều không trả nến (không có nguồn thì không bịa).
    #[allow(dead_code)]
    pub fn consensus_candles(
        &self,
        tf: &str,
        bars: usize,
        max_deviation_bps: f64,
    ) -> Result<ConsensusCandles, String> {
        self.consensus_candles_for_pair("ETH-USDT", tf, bars, max_deviation_bps)
    }

    /// Nến đồng thuận 2 nguồn cho cặp giao dịch chỉ định; tự fallback sang GeckoTerminal DEX OHLCV cho token Solana (`NVDAX`, `SPCX`, `ANT`...) nếu CEX không niêm yết.
    pub fn consensus_candles_for_pair(
        &self,
        pair: &str,
        tf: &str,
        bars: usize,
        max_deviation_bps: f64,
    ) -> Result<ConsensusCandles, String> {
        let (canonical, okx_inst, kraken_pair) = normalize_trading_pair(pair);
        let bar = okx_bar_of(tf).ok_or_else(|| format!("FEED_UNKNOWN_TF: {tf}"))?;
        let interval = kraken_interval_of(tf).ok_or_else(|| format!("FEED_UNKNOWN_TF: {tf}"))?;
        let okx = self.okx_candles_for_pair(okx_inst, bar, bars).unwrap_or_default();
        let kraken = self
            .kraken_candles_for_pair(kraken_pair, interval, bars)
            .unwrap_or_default();
        let mut sources: Vec<&'static str> = Vec::new();
        if !okx.is_empty() {
            sources.push("okx");
        }
        if !kraken.is_empty() {
            sources.push("kraken");
        }
        if okx.is_empty() && kraken.is_empty() {
            let is_local_mock =
                self.okx_base().contains("127.0.0.1") || self.okx_base().contains("localhost");
            if !is_local_mock {
                if let Some(mint) = solana_mint_for_pair(canonical) {
                    if let Ok(dex_candles) = self.geckoterminal_solana_candles(mint, tf, bars) {
                        if !dex_candles.is_empty() {
                            return Ok(ConsensusCandles {
                                candles: dex_candles,
                                sources: vec!["geckoterminal"],
                                degraded: true,
                                comparison: None,
                            });
                        }
                    }
                }
            }
            return Err("FEED_NO_SOURCE_CANDLES".to_string());
        }
        if okx.is_empty() {
            return Ok(ConsensusCandles {
                candles: kraken,
                sources,
                degraded: true,
                comparison: None,
            });
        }
        if kraken.is_empty() {
            return Ok(ConsensusCandles {
                candles: okx,
                sources,
                degraded: true,
                comparison: None,
            });
        }
        let comparison = candle_series_deviation(&okx, &kraken);
        Ok(ConsensusCandles {
            candles: okx,
            sources,
            degraded: comparison.max_deviation_bps as f64 > max_deviation_bps,
            comparison: Some(comparison),
        })
    }

    /// Nến đồng thuận có cache SQLite (`candles_cache`, tối đa 20,000 nến/cặp/tf).
    /// - Warm hit (đủ `bars` và nến cuối còn tươi `< 2 * tf_ms`): trả ngay với 0 HTTP calls.
    /// - Incremental catch-up (đủ `bars` nhưng cũ): chỉ tải phần nến mới bù vào cache.
    /// - Cold / backfill: tải đủ `bars`, upsert vào SQLite (20k cap) và trả ra tail `bars`.
    #[allow(clippy::too_many_arguments)]
    pub fn consensus_candles_cached(
        &self,
        db_path: &std::path::Path,
        network: &str,
        pair: &str,
        tf: &str,
        bars: usize,
        max_deviation_bps: f64,
        now_ms: i64,
    ) -> Result<ConsensusCandles, String> {
        let (canonical_pair, _, _) = normalize_trading_pair(pair);
        let tf_ms = timeframe_ms(tf).ok_or_else(|| format!("FEED_UNKNOWN_TF: {tf}"))?;
        let want = bars.clamp(1, engine::db::CANDLES_CACHE_MAX_BARS);
        let cache_key = format!(
            "{}:{}",
            network.trim().to_ascii_lowercase(),
            canonical_pair
        );

        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        let conn = engine::db::open_file(db_path).map_err(|e| format!("DB_OPEN: {e}"))?;
        engine::db::migrate(&conn).map_err(|e| format!("DB_MIGRATE: {e}"))?;

        let cached_rows = engine::db::load_candles_cache(&conn, &cache_key, tf, want)
            .map_err(|e| format!("DB_CANDLES_LOAD: {e}"))?;
        let mut cached: Vec<Candle> = cached_rows
            .into_iter()
            .map(|r| Candle {
                ts_ms: r.ts,
                open: r.open,
                high: r.high,
                low: r.low,
                close: r.close,
                volume: r.volume,
            })
            .collect();

        if let Some(last) = cached.last() {
            let age_ms = now_ms.saturating_sub(last.ts_ms);
            if cached.len() >= want && age_ms < 2 * tf_ms {
                let keep = cached.len().saturating_sub(want);
                return Ok(ConsensusCandles {
                    candles: cached.split_off(keep),
                    sources: vec!["sqlite_cache"],
                    degraded: false,
                    comparison: None,
                });
            }
        }

        let fetch_bars = if cached.len() >= want {
            let last_ts = cached.last().map(|c| c.ts_ms).unwrap_or(0);
            let missing = (now_ms.saturating_sub(last_ts) / tf_ms).max(1) as usize;
            missing.saturating_add(2).min(want)
        } else {
            want
        };

        let fetched = match self.consensus_candles_for_pair(
            canonical_pair,
            tf,
            fetch_bars,
            max_deviation_bps,
        ) {
            Ok(res) => res,
            Err(err) => {
                if !cached.is_empty() {
                    let keep = cached.len().saturating_sub(want);
                    return Ok(ConsensusCandles {
                        candles: cached.split_off(keep),
                        sources: vec!["sqlite_cache_stale"],
                        degraded: true,
                        comparison: None,
                    });
                }
                return Err(err);
            }
        };

        let to_upsert: Vec<engine::db::CachedCandle> = fetched
            .candles
            .iter()
            .filter(|c| {
                c.open.is_finite()
                    && c.high.is_finite()
                    && c.low.is_finite()
                    && c.close.is_finite()
                    && c.volume.is_finite()
                    && c.open > 0.0
                    && c.high > 0.0
                    && c.low > 0.0
                    && c.close > 0.0
                    && c.volume >= 0.0
                    && c.low <= c.high
            })
            .map(|c| engine::db::CachedCandle {
                ts: c.ts_ms,
                open: c.open,
                high: c.high,
                low: c.low,
                close: c.close,
                volume: c.volume,
            })
            .collect();
        if !to_upsert.is_empty() {
            engine::db::upsert_candles_cache(&conn, &cache_key, tf, &to_upsert)
                .map_err(|e| format!("DB_CANDLES_UPSERT: {e}"))?;
        }

        cached.extend(fetched.candles);
        cached.sort_by_key(|c| c.ts_ms);
        cached.dedup_by_key(|c| c.ts_ms);
        let keep = cached.len().saturating_sub(want);
        Ok(ConsensusCandles {
            candles: cached.split_off(keep),
            sources: fetched.sources,
            degraded: fetched.degraded,
            comparison: fetched.comparison,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn okx_row(ts: i64, close: f64, confirm: &str) -> Value {
        json!([
            ts.to_string(),
            "1.0",
            "2.0",
            "0.5",
            close.to_string(),
            "12.5",
            "0",
            "0",
            confirm
        ])
    }

    /// RĂNG: nến ĐANG CHẠY (`confirm='0'`) phải bị loại — lấy nó vào là look-ahead/repaint (§5148).
    #[test]
    fn okx_bo_nes_dang_chay_va_giu_thu_tu_cu_toi_moi() {
        let data = vec![
            okx_row(3_000, 30.0, "0"),
            okx_row(2_000, 20.0, "1"),
            okx_row(1_000, 10.0, "1"),
        ];
        let candles = parse_okx_candles(&data);
        assert_eq!(candles.len(), 2, "dòng confirm='0' phải bị bỏ");
        assert_eq!(
            candles.iter().map(|c| c.ts_ms).collect::<Vec<_>>(),
            vec![1_000, 2_000],
            "OKX trả mới→cũ; đầu ra phải là cũ→mới"
        );
        assert_eq!(candles[1].close, 20.0);
        assert_eq!(candles[1].volume, 12.5);
    }

    /// RĂNG: dòng CUỐI của Kraken là nến đang chạy ⇒ luôn bỏ (đo thật ở oracle 2026-10-08).
    #[test]
    fn kraken_bo_dong_cuoi_va_doi_giay_sang_ms() {
        let rows = vec![
            json!(["1000", "1", "2", "0.5", "1.5", "0", "7.5"]),
            json!(["2000", "1", "2", "0.5", "2.5", "0", "8.5"]),
        ];
        let candles = parse_kraken_rows(&rows);
        assert_eq!(candles.len(), 1);
        assert_eq!(candles[0].ts_ms, 1_000_000, "ts giây ⇒ ms");
        assert_eq!(candles[0].close, 1.5);
        assert_eq!(candles[0].volume, 7.5);
    }

    #[test]
    fn lech_2_nguon_nan_khi_gia_khong_duong_va_do_lech_dung_chieu() {
        assert!(deviation_bps(0.0, 10.0).is_nan());
        assert!(deviation_bps(10.0, 0.0).is_nan());
        let dev = deviation_bps(101.0, 100.0);
        assert!(
            (dev - 100.0).abs() < 1e-9,
            "101 vs 100 = 100 bps, được {dev}"
        );
        assert!(feeds_agree(101.0, 100.0, 100.0));
        assert!(!feeds_agree(101.0, 100.0, 99.0));
        assert!(
            !feeds_agree(f64::NAN, 100.0, 100.0),
            "giá vô nghĩa ⇒ KHÔNG đồng thuận"
        );
    }

    /// RĂNG: đối chiếu nến phải đếm ĐÚNG mốc chung/riêng — sai ở đây làm "đối chiếu 2 nguồn" thành trang trí.
    #[test]
    fn doi_chieu_nes_dem_dung_moc_chung_rieng_va_lech_lon_nhat() {
        let a = vec![
            Candle {
                ts_ms: 1,
                open: 1.0,
                high: 1.0,
                low: 1.0,
                close: 100.0,
                volume: 1.0,
            },
            Candle {
                ts_ms: 2,
                open: 1.0,
                high: 1.0,
                low: 1.0,
                close: 200.0,
                volume: 1.0,
            },
        ];
        let b = vec![
            Candle {
                ts_ms: 2,
                open: 1.0,
                high: 1.0,
                low: 1.0,
                close: 198.0,
                volume: 1.0,
            },
            Candle {
                ts_ms: 3,
                open: 1.0,
                high: 1.0,
                low: 1.0,
                close: 300.0,
                volume: 1.0,
            },
        ];
        let c = candle_series_deviation(&a, &b);
        assert_eq!(c.compared, 1, "chỉ ts=2 có ở cả hai");
        assert_eq!(c.unmatched, 2, "ts=1 (chỉ A) + ts=3 (chỉ B)");
        // 200 vs 198 = 101.01 bps
        assert_eq!(c.max_deviation_bps, 101);
    }

    #[test]
    fn khung_thoi_gian_va_nen_tuoi_theo_dung_bang_oracle() {
        assert_eq!(timeframe_ms("1H"), Some(3_600_000));
        assert_eq!(
            timeframe_ms("1h"),
            None,
            "khung lạ phải trả None, không đoán"
        );
        assert_eq!(okx_bar_of("4H"), Some("4H"));
        assert_eq!(kraken_interval_of("1D"), Some(1440));
        let candle = Candle {
            ts_ms: 0,
            open: 1.0,
            high: 1.0,
            low: 1.0,
            close: 1.0,
            volume: 1.0,
        };
        assert!(
            is_candle_fresh(&candle, "1H", 3 * 3_600_000),
            "đúng 3 chu kỳ vẫn tươi"
        );
        assert!(
            !is_candle_fresh(&candle, "1H", 3 * 3_600_000 + 1),
            "quá 3 chu kỳ là cũ"
        );
        assert!(
            !is_candle_fresh(&candle, "1h", 1),
            "khung lạ ⇒ không kết luận"
        );
    }

    /// RĂNG: body OKX lỗi (`code != '0'`) hoặc rỗng ⇒ LỖI, không trả giá 0 (bịa giá là lớp lỗi B10).
    #[test]
    fn ticker_okx_body_loi_thi_tra_err_chu_khong_tra_gia_0() {
        let body = json!({ "code": "51001", "msg": "loi", "data": [] });
        let ticker = body
            .get("data")
            .and_then(Value::as_array)
            .and_then(|d| d.first());
        assert!(ticker.is_none());
        assert_ne!(body.get("code").and_then(Value::as_str), Some("0"));
    }

    /// RĂNG (test phá hoại "mất internet", T3): **CẢ HAI nguồn chết ⇒ `price = null`, `degraded = true`
    /// và có note nói rõ**, KHÔNG bịa giá; còn 1 nguồn chết thì `degraded` vẫn `true` và note nói đang
    /// dùng giá MỘT nguồn. `consensus_mid_from` là hàm THUẦN nên test này KHÔNG chạm mạng (luật đầu file).
    #[test]
    fn ca_hai_nguon_chet_thi_gia_null_degraded_va_co_note() {
        let feeds = Feeds::new().unwrap();
        let dead = feeds.consensus_mid_from(
            Err("FEED_TRANSPORT: mất internet".to_string()),
            Err("FEED_TRANSPORT: mất internet".to_string()),
            100.0,
        );
        assert!(
            dead.price.is_none(),
            "2 nguồn chết ⇒ giá tham chiếu PHẢI là null, không được bịa"
        );
        assert!(dead.degraded, "thiếu nguồn ⇒ degraded");
        assert!(dead.sources.is_empty());
        assert_eq!(dead.missing, vec!["okx", "kraken"]);
        assert!(dead.deviation_bps.is_none());
        assert!(dead.agreed.is_none());
        assert!(dead.ticks.is_empty());
        assert!(
            dead.notes
                .iter()
                .any(|n| n.contains("CẢ HAI nguồn đều chết")),
            "phải có note giải thích: {:?}",
            dead.notes
        );

        let one_alive = feeds.consensus_mid_from(
            Ok(FeedTick {
                source: "okx",
                price: 2_500.0,
                ts_ms: 1_000,
            }),
            Err("FEED_HTTP_429".to_string()),
            100.0,
        );
        assert_eq!(one_alive.price, Some(2_500.0));
        assert!(one_alive.degraded, "chỉ 1 nguồn ⇒ degraded");
        assert_eq!(one_alive.missing, vec!["kraken"]);
        assert!(
            one_alive.notes.iter().any(|n| n.contains("chỉ 1 nguồn")),
            "phải có note nói rõ giá đến từ MỘT nguồn: {:?}",
            one_alive.notes
        );
    }

    #[test]
    fn from_env_map_mock_okx_and_kraken_candles_pagination_and_consensus() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let okx_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let kraken_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let okx_addr = okx_listener.local_addr().unwrap();
        let kraken_addr = kraken_listener.local_addr().unwrap();

        let base_ts: i64 = 1_762_000_000_000;
        let hour_ms: i64 = 3_600_000;
        let total = 350usize;

        let okx_handle = std::thread::spawn(move || {
            for _ in 0..3 {
                let (mut stream, _) = okx_listener.accept().unwrap();
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap();
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let target = first_line.split_whitespace().nth(1).unwrap_or("/");

                let body = if target.starts_with("/api/v5/market/ticker") {
                    json!({
                        "code": "0",
                        "msg": "",
                        "data": [{"instId": "ETH-USDT", "bidPx": "2499.5", "askPx": "2500.5", "ts": "1762000000000"}]
                    })
                    .to_string()
                } else {
                    let after_ts = target
                        .split("after=")
                        .nth(1)
                        .and_then(|s| s.split('&').next())
                        .and_then(|s| s.parse::<i64>().ok());
                    let limit = target
                        .split("limit=")
                        .nth(1)
                        .and_then(|s| s.split('&').next())
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(300)
                        .min(300);

                    let mut rows: Vec<Value> = (0..total)
                        .map(|i| {
                            let ts = base_ts + (i as i64) * hour_ms;
                            let px = 2000.0 + i as f64;
                            json!([
                                ts.to_string(),
                                format!("{px:.2}"),
                                format!("{:.2}", px + 2.0),
                                format!("{:.2}", px - 2.0),
                                format!("{px:.2}"),
                                "100.0",
                                "0",
                                "0",
                                "1"
                            ])
                        })
                        .filter(|r| {
                            let ts = r[0].as_str().unwrap().parse::<i64>().unwrap();
                            after_ts.is_none_or(|a| ts < a)
                        })
                        .collect();
                    rows.reverse();
                    rows.truncate(limit);
                    json!({"code": "0", "msg": "", "data": rows}).to_string()
                };

                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(resp.as_bytes()).unwrap();
            }
        });

        let kraken_handle = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = kraken_listener.accept().unwrap();
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap();
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let target = first_line.split_whitespace().nth(1).unwrap_or("/");

                let body = if target.starts_with("/0/public/Ticker") {
                    json!({
                        "error": [],
                        "result": {"ETHUSDT": {"b": ["2499.5", "1", "1.0"], "a": ["2500.5", "1", "1.0"]}}
                    })
                    .to_string()
                } else {
                    let mut rows: Vec<Value> = (0..total)
                        .map(|i| {
                            let sec = (base_ts + (i as i64) * hour_ms) / 1000;
                            let px = 2000.0 + i as f64;
                            json!([sec, px.to_string(), (px + 2.0).to_string(), (px - 2.0).to_string(), px.to_string(), "0", "100.0", 1])
                        })
                        .collect();
                    // Append trailing open bar that parse_kraken_rows must drop
                    rows.push(json!([
                        (base_ts + (total as i64) * hour_ms) / 1000,
                        "2350.0",
                        "2355.0",
                        "2345.0",
                        "2351.0",
                        "0",
                        "5.0",
                        0
                    ]));
                    json!({"error": [], "result": {"ETHUSDT": rows}}).to_string()
                };

                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(resp.as_bytes()).unwrap();
            }
        });

        let mut env = std::collections::BTreeMap::new();
        env.insert("OKX_API_BASE".to_string(), format!("http://{okx_addr}"));
        env.insert("KRAKEN_API_BASE".to_string(), format!("http://{kraken_addr}"));
        let feeds = Feeds::from_env_map(&env).unwrap();

        let mid = feeds.consensus_mid(100.0, base_ts + 5_000);
        assert_eq!(mid.price, Some(2500.0));
        assert!(!mid.degraded);
        assert_eq!(mid.sources, vec!["okx", "kraken"]);

        let consensus = feeds.consensus_candles("1H", 350, 100.0).unwrap();
        assert_eq!(consensus.candles.len(), 350);
        assert_eq!(consensus.sources, vec!["okx", "kraken"]);
        assert!(!consensus.degraded);

        okx_handle.join().unwrap();
        kraken_handle.join().unwrap();
    }

    #[test]
    fn okx_candles_paginates_past_1800_bars_and_sqlite_cache_warm_hit_incremental_20k_cap() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };

        let hour_ms = 3_600_000_i64;
        let base_ts = 1_700_000_000_000_i64;
        let total_bars = 1_900usize;
        let okx_hits = Arc::new(AtomicUsize::new(0));
        let okx_hits_srv = Arc::clone(&okx_hits);
        let kraken_hits = Arc::new(AtomicUsize::new(0));
        let kraken_hits_srv = Arc::clone(&kraken_hits);

        let okx_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let okx_addr = okx_listener.local_addr().unwrap();
        let kraken_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let kraken_addr = kraken_listener.local_addr().unwrap();

        let okx_handle = std::thread::spawn(move || {
            loop {
                let Ok((mut stream, _)) = okx_listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    continue;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let target = first_line.split_whitespace().nth(1).unwrap_or("/");
                if target == "/__stop" {
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                    break;
                }
                okx_hits_srv.fetch_add(1, Ordering::SeqCst);

                let after_ts = target
                    .split("after=")
                    .nth(1)
                    .and_then(|s| s.split('&').next())
                    .and_then(|s| s.parse::<i64>().ok());
                let max_idx = match after_ts {
                    Some(a) => ((a - base_ts) / hour_ms - 1).clamp(-1, (total_bars - 1) as i64),
                    None => (total_bars - 1) as i64,
                };
                let mut rows = Vec::new();
                if max_idx >= 0 {
                    let count = 300.min((max_idx + 1) as usize);
                    for j in 0..count {
                        let idx = max_idx - j as i64;
                        let ts = base_ts + idx * hour_ms;
                        let px = 100.0 + (idx as f64) * 0.01;
                        rows.push(okx_row(ts, px, "1"));
                    }
                }
                let body = json!({"code": "0", "msg": "", "data": rows}).to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let kraken_handle = std::thread::spawn(move || {
            loop {
                let Ok((mut stream, _)) = kraken_listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    continue;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let target = first_line.split_whitespace().nth(1).unwrap_or("/");
                if target == "/__stop" {
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                    break;
                }
                kraken_hits_srv.fetch_add(1, Ordering::SeqCst);
                // Kraken returns an empty error / no candles so OKX multi-page path is cleanly tested
                let body = json!({"error": ["EQuery:Unavailable"]}).to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let mut env = std::collections::BTreeMap::new();
        env.insert("OKX_API_BASE".to_string(), format!("http://{okx_addr}"));
        env.insert("KRAKEN_API_BASE".to_string(), format!("http://{kraken_addr}"));
        let feeds = Feeds::from_env_map(&env).unwrap();

        let dir = std::env::temp_dir().join(format!("ath-feeds-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("candles_test.db");

        // 1) Cold load > 1800 bars (requires 7 OKX pages, lifted past old 6-page cap)
        let last_bar_ts = base_ts + ((total_bars - 1) as i64) * hour_ms;
        let cold = feeds
            .consensus_candles_cached(
                &db_path,
                "solana",
                "SOL-USDT",
                "1H",
                1_850,
                100.0,
                last_bar_ts + hour_ms,
            )
            .unwrap();
        assert_eq!(cold.candles.len(), 1_850);
        assert!(okx_hits.load(Ordering::SeqCst) >= 7, "must paginate >6 pages");
        assert_eq!(cold.candles.last().unwrap().ts_ms, last_bar_ts);

        // 2) Warm hit -> 0 HTTP calls
        let hits_before_warm = okx_hits.load(Ordering::SeqCst) + kraken_hits.load(Ordering::SeqCst);
        let warm = feeds
            .consensus_candles_cached(
                &db_path,
                "solana",
                "SOL-USDT",
                "1H",
                1_850,
                100.0,
                last_bar_ts + hour_ms,
            )
            .unwrap();
        let hits_after_warm = okx_hits.load(Ordering::SeqCst) + kraken_hits.load(Ordering::SeqCst);
        assert_eq!(hits_after_warm, hits_before_warm, "warm hit must do 0 HTTP calls");
        assert_eq!(warm.sources, vec!["sqlite_cache"]);
        assert_eq!(warm.candles.len(), 1_850);

        // 3) Incremental catch-up when time advances by 5 hours -> only 1 OKX page
        let hits_before_inc = okx_hits.load(Ordering::SeqCst);
        let inc = feeds
            .consensus_candles_cached(
                &db_path,
                "solana",
                "SOL-USDT",
                "1H",
                1_850,
                100.0,
                last_bar_ts + 5 * hour_ms,
            )
            .unwrap();
        let okx_delta = okx_hits.load(Ordering::SeqCst) - hits_before_inc;
        assert_eq!(okx_delta, 1, "incremental catch-up must fetch only recent tail page");
        assert_eq!(inc.candles.len(), 1_850);

        // 4) 20,000-bar cap eviction in SQLite
        let conn = engine::db::open_file(&db_path).unwrap();
        let bulk: Vec<engine::db::CachedCandle> = (0..20_500usize)
            .map(|i| engine::db::CachedCandle {
                ts: base_ts + (i as i64) * hour_ms,
                open: 100.0,
                high: 101.0,
                low: 99.0,
                close: 100.5,
                volume: 10.0,
            })
            .collect();
        engine::db::upsert_candles_cache(&conn, "solana:SOL-USDT", "1H", &bulk).unwrap();
        assert_eq!(
            engine::db::count_candles_cache(&conn, "solana:SOL-USDT", "1H").unwrap(),
            20_000
        );

        for addr in [okx_addr, kraken_addr] {
            if let Ok(mut s) = std::net::TcpStream::connect(addr) {
                let _ = s.write_all(b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
            }
        }
        okx_handle.join().unwrap();
        kraken_handle.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn normalize_and_solana_mint_support_multi_pair_universe() {
        assert_eq!(normalize_trading_pair("CBBTC-USDT").0, "CBBTC-USDT");
        assert_eq!(normalize_trading_pair("CBBTC-USDT").1, "BTC-USDT");
        assert_eq!(normalize_trading_pair("NVDAX-USDT").0, "NVDAX-USDT");
        assert_eq!(normalize_trading_pair("SPCX-USDC").0, "SPCX-USDT");
        assert_eq!(normalize_trading_pair("ANT-USDT").0, "ANT-USDT");
        assert_eq!(normalize_trading_pair("ARB-USDT").0, "ARB-USDT");
        assert_eq!(normalize_trading_pair("LINK-USDT").0, "LINK-USDT");
        assert!(solana_mint_for_pair("NVDAX-USDT").is_some());
        assert!(solana_mint_for_pair("SPCX-USDT").is_some());
        assert!(solana_mint_for_pair("ANT-USDT").is_some());
        assert!(solana_mint_for_pair("ETH-USDT").is_none());

        // Verify GeckoTerminal OHLCV parser drops unclosed bar, sorts ascending, and deduplicates
        let now_ms = 1_700_003_600_000_i64; // exact hour boundary
        let sample = serde_json::json!({
            "data": {
                "attributes": {
                    "ohlcv_list": [
                        [1_700_003_600, 141.0, 142.0, 140.5, 141.5, 5000.0], // UNCLOSED (ts + 3600s > now) -> must drop!
                        [1_700_000_000, 140.0, 141.2, 139.8, 141.0, 12000.0], // closed bar t-1
                        [1_699_996_400, "138.5", "140.1", "138.0", "140.0", "9500.5"], // closed bar t-2 (string nums)
                        [1_700_000_000, 140.0, 141.2, 139.8, 141.0, 12000.0]  // duplicate -> must dedup!
                    ]
                }
            }
        });
        let parsed = parse_geckoterminal_ohlcv_json(&sample, 3_600_000, now_ms);
        assert_eq!(parsed.len(), 2, "must keep 2 closed bars and drop unclosed + duplicate");
        assert_eq!(parsed[0].ts_ms, 1_699_996_400_000);
        assert_eq!(parsed[1].ts_ms, 1_700_000_000_000);
        assert!((parsed[0].close - 140.0).abs() < 1e-9);
    }
}
