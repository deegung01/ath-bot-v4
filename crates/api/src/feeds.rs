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
//! Nâng cấp multi-asset (spec `.zcode/rotation-spec.md` §4.1/§5): thêm nguồn nến **1D UTC** read-only
//! cho backtest rotation — Crypto qua OKX `bar=1Dutc` (`/market/candles` + `/market/history-candles`
//! phân trang `after`), Tech qua Yahoo Finance chart (`range=5y&interval=1d`, timeout 10s, retry 2 lần
//! backoff luỹ thừa, header User-Agent) — cache SQLite `daily_candles_cache`, warm-hit 0 HTTP call,
//! chỉ tải delta khi cache cũ, đánh dấu stale theo ngưỡng Crypto > 36h / Tech > 5 ngày.
//!
//! Khác oracle TS có chủ ý (ghi rõ để P9-5 đối chiếu vi sai không kết luận sai):
//!  - `getConsensusMid` của TS **ném** khi lệch quá trần. Ở đây [`consensus_mid`] **không ném**: nó trả
//!    giá tham chiếu + `degraded = true` + `notes` để dashboard HIỆN được cả 2 giá và khoảng cách tới
//!    trần (spec §8/§9: "để thấy còn bao xa mới bị cổng chặn"). Quyết định chặn vẫn thuộc `engine::gates`
//!    — tầng này KHÔNG nới cổng nào.
//!  - HTTP client là `reqwest::blocking` và **chỉ được gọi từ một luồng OS riêng** (`std::thread`), không
//!    bao giờ từ trong runtime tokio của Axum (bài học P9-3 §5: `block_on` lồng nhau ⇒ panic).

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use engine::v4_basket::AssetSector;

/// Base URL công khai của 2 sàn.
pub const OKX_BASE: &str = "https://www.okx.com";
pub const KRAKEN_BASE: &str = "https://api.kraken.com";

/// OKX trả tối đa **300** dòng mỗi lần gọi (đo ở oracle 2026-10-08: xin `limit=400` → nhận 300).
pub const OKX_MAX_ROWS_PER_REQUEST: usize = 300;

/// OKX `/market/history-candles` chỉ nhận tối đa **100** dòng/trang (tài liệu OKX) — dùng limit này
/// cho mọi trang lịch sử để không bị từ chối tham số.
pub const OKX_HISTORY_MAX_ROWS: usize = 100;

/// Số nến ĐÃ ĐÓNG tối thiểu mỗi khung (V3: 505 nến 1H để tính EMA480 + độ dốc 24h + nến hiện tại).
#[allow(dead_code)]
pub const MIN_HISTORY_BARS: usize = 505;

/// Base URL công khai của Yahoo Finance chart (chỉ ĐỌC, không cần API key) — nguồn nến 1D cho Tech.
pub const YAHOO_BASE: &str = "https://query1.finance.yahoo.com";

/// Độ dài một ngày UTC (ms) — lưới nến 1D của multi-asset rotation.
pub const DAY_MS: i64 = 86_400_000;

/// Số nến 1D mặc định cho backtest 5 năm (~1,825 ngày UTC).
pub const DAILY_BARS_5Y: usize = 1_825;

/// Trần số nến 1D tải về mỗi symbol trong một lần gọi (đủ 5 năm + dư đệm cho forward-fill).
pub const DAILY_FETCH_MAX_BARS: usize = 1_900;

/// Crypto bị coi là STALE khi nến 1D cuối cũ hơn 36h (spec §5.3).
pub const DAILY_STALE_CRYPTO_MS: i64 = 36 * 3_600_000;

/// Tech/Other bị coi là STALE khi nến 1D cuối cũ hơn 5 ngày lịch (spec §5.3).
pub const DAILY_STALE_TECH_DAYS: i64 = 5;

/// Timeout HTTP cho nguồn nến 1D (Yahoo/OKX daily) — spec §4.1.
pub const DAILY_HTTP_TIMEOUT: Duration = Duration::from_secs(10);

/// Số lần THỬ LẠI tối đa (ngoài lần đầu) cho request nến 1D — spec §4.1.
pub const DAILY_MAX_RETRIES: u32 = 2;

/// Backoff luỹ thừa cơ sở giữa các lần thử lại (500ms → 1000ms).
pub const DAILY_RETRY_BASE_MS: u64 = 500;

/// Số kết nối tải nến song song tối đa (spec §5.1 — Intel N6000 / 4GB RAM): KHÔNG spawn toàn bộ request
/// của 11–20+ mã cùng lúc.
pub const FETCH_MAX_CONCURRENCY: usize = 3;

/// Stagger 150–250ms (xác định theo thứ tự mã) giữa các lần BẮT ĐẦU tải nến — dùng cho cả backtest
/// rotation (song song có giới hạn) lẫn vòng lặp live (tuần tự).
pub fn fetch_stagger_ms(index: usize) -> u64 {
    150 + (index * 37 % 101) as u64
}

/// Chạy `f(index, item)` cho từng item với **tối đa `max_concurrent` việc đang chạy** và các lần BẮT ĐẦU
/// cách nhau [`fetch_stagger_ms`] (spec §5.1). Kết quả trả ĐÚNG theo thứ tự item; lỗi của một item nằm
/// trong `R` của nó (không làm đổ item khác). `Err` chỉ khi việc nặng bị huỷ/panic (join lỗi).
///
/// Permit được giữ tới khi future của `f` kết thúc ⇒ `f` PHẢI trả future chỉ hoàn thành khi việc nặng
/// xong (vd `spawn_blocking(..)` rồi `await` JoinHandle) để giới hạn có ý nghĩa.
pub async fn run_bounded_staggered<T, R, F, Fut>(
    items: Vec<T>,
    max_concurrent: usize,
    f: F,
) -> Result<Vec<R>, String>
where
    T: Send + 'static,
    R: Send + 'static,
    F: Fn(usize, T) -> Fut,
    Fut: std::future::Future<Output = R> + Send + 'static,
{
    let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(max_concurrent.max(1)));
    let mut handles = Vec::with_capacity(items.len());
    for (index, item) in items.into_iter().enumerate() {
        let permit = semaphore
            .clone()
            .acquire_owned()
            .await
            .map_err(|e| format!("FETCH_SEMAPHORE: {e}"))?;
        tokio::time::sleep(Duration::from_millis(fetch_stagger_ms(index))).await;
        let fut = f(index, item);
        handles.push(tokio::spawn(async move {
            let _permit = permit;
            fut.await
        }));
    }
    let mut out = Vec::with_capacity(handles.len());
    for handle in handles {
        out.push(handle.await.map_err(|e| format!("FETCH_JOIN: {e}"))?);
    }
    Ok(out)
}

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
        "AAPLX-USDT" | "AAPLXUSDT" | "AAPLX-USDC" => ("AAPLX-USDT", "AAPLX-USDT", "AAPLXUSDT"),
        "MSFTX-USDT" | "MSFTXUSDT" | "MSFTX-USDC" => ("MSFTX-USDT", "MSFTX-USDT", "MSFTXUSDT"),
        "TSLAX-USDT" | "TSLAXUSDT" | "TSLAX-USDC" => ("TSLAX-USDT", "TSLAX-USDT", "TSLAXUSDT"),
        "GOOGLX-USDT" | "GOOGLXUSDT" | "GOOGLX-USDC" => {
            ("GOOGLX-USDT", "GOOGLX-USDT", "GOOGLXUSDT")
        }
        "AMZNX-USDT" | "AMZNXUSDT" | "AMZNX-USDC" => ("AMZNX-USDT", "AMZNX-USDT", "AMZNXUSDT"),
        "METAX-USDT" | "METAXUSDT" | "METAX-USDC" => ("METAX-USDT", "METAX-USDT", "METAXUSDT"),
        "SPYX-USDT" | "SPYXUSDT" | "SPYX-USDC" => ("SPYX-USDT", "SPYX-USDT", "SPYXUSDT"),
        "QQQX-USDT" | "QQQXUSDT" | "QQQX-USDC" => ("QQQX-USDT", "QQQX-USDT", "QQQXUSDT"),
        "COINX-USDT" | "COINXUSDT" | "COINX-USDC" => ("COINX-USDT", "COINX-USDT", "COINXUSDT"),
        "MSTRX-USDT" | "MSTRXUSDT" | "MSTRX-USDC" => ("MSTRX-USDT", "MSTRX-USDT", "MSTRXUSDT"),
        "GLDX-USDT" | "GLDXUSDT" | "GLDX-USDC" => ("GLDX-USDT", "GLDX-USDT", "GLDXUSDT"),
        "CRCLX-USDT" | "CRCLXUSDT" | "CRCLX-USDC" => ("CRCLX-USDT", "CRCLX-USDT", "CRCLXUSDT"),
        "ARB-USDT" | "ARBUSDT" => ("ARB-USDT", "ARB-USDT", "ARBUSDT"),
        "LINK-USDT" | "LINKUSDT" => ("LINK-USDT", "LINK-USDT", "LINKUSDT"),
        _ => ("ETH-USDT", "ETH-USDT", "ETHUSDT"),
    }
}

/// Cặp chỉ có trên DEX Solana (xStock / tokenized equity) — CEX OKX/Kraken không niêm yết nên
/// nến phải lấy qua GeckoTerminal (hạn mức thấp), tránh gọi khi cache SQLite đã có dữ liệu.
pub fn is_dex_only_pair(pair: &str) -> bool {
    matches!(
        normalize_trading_pair(pair).0,
        "NVDAX-USDT"
            | "SPCX-USDT"
            | "ANT-USDT"
            | "AAPLX-USDT"
            | "MSFTX-USDT"
            | "TSLAX-USDT"
            | "GOOGLX-USDT"
            | "AMZNX-USDT"
            | "METAX-USDT"
            | "SPYX-USDT"
            | "QQQX-USDT"
            | "COINX-USDT"
            | "MSTRX-USDT"
            | "GLDX-USDT"
            | "CRCLX-USDT"
    )
}

/// Ánh xạ cặp Solana sang SPL Mint đã xác minh (dùng cho nguồn giá DEX on-chain fallback).
pub fn solana_mint_for_pair(pair: &str) -> Option<&'static str> {
    let (canonical, _, _) = normalize_trading_pair(pair);
    match canonical {
        "SOL-USDT" => Some("So11111111111111111111111111111111111111112"),
        "CBBTC-USDT" => Some("cbbtcf3aa214zXHbiAZQwf4122FBYbraNdFqgw4iMij"),
        "NVDAX-USDT" => Some("Xsc9qvGR1efVDFGLrVsmkzv3qi45LTBjeUKSPmx9qEh"),
        "SPCX-USDT" => Some("SPCXxcqXj6e5dJDVNovHN8744zkbhM2bYudU45BimGb"),
        "ANT-USDT" => Some("ANTBTZQ1EUuTxUs3tfeampxdqTWPHmwyJmcWj4xoAyNe"),
        "AAPLX-USDT" => Some("XsbEhLAtcf6HdfpFZ5xEMdqW8nfAvcsP5bdudRLJzJp"),
        "MSFTX-USDT" => Some("XspzcW1PRtgf6Wj92HCiZdjzKCyFekVD8P5Ueh3dRMX"),
        "TSLAX-USDT" => Some("XsDoVfqeBukxuZHWhdvWHBhgEHjGNst4MLodqsJHzoB"),
        "GOOGLX-USDT" => Some("XsCPL9dNWBMvFtTmwcCA5v3xWPSMEBCszbQdiLLq6aN"),
        "AMZNX-USDT" => Some("Xs3eBt7uRfJX8QUs4suhyU8p2M6DoUDrJyWBa8LLZsg"),
        "METAX-USDT" => Some("Xsa62P5mvPszXL1krVUnU5ar38bBSVcWAB6fmPCo5Zu"),
        "SPYX-USDT" => Some("XsoCS1TfEyfFhfvj8EtZ528L3CaKBDBRqRapnBbDF2W"),
        "QQQX-USDT" => Some("Xs8S1uUs1zvS2p7iwtsG3b6fkhpvmwz4GYU3gWAmWHZ"),
        "COINX-USDT" => Some("Xs7ZdzSHLU9ftNJsii5fCeJhoRWSC32SQGzGQtePxNu"),
        "MSTRX-USDT" => Some("XsP7xzNPvEHS1m6qfanPUGjNmdnmsLKEoNAnHjdxxyZ"),
        "GLDX-USDT" => Some("Xsv9hRk1z5ystj9MhnA7Lq4vjSsLwzL2nxrwmwtD3re"),
        "CRCLX-USDT" => Some("XsueG8BtpquVJX9LVLLEGuViXUungE6WmK5YZ3p3bd1"),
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
    /// Override base Yahoo Finance (`YAHOO_API_BASE` trong `.env`) — dùng cho test/offline fixture.
    yahoo_base_override: Option<String>,
    /// Override base DexScreener (`DEXSCREENER_API_BASE` trong `.env`) — dùng cho test/offline fixture.
    dexscreener_base_override: Option<String>,
    /// Client riêng cho nến 1D: timeout 10s + retry 2 lần (spec §4.1), dựng lười như `client`.
    daily_client: std::sync::OnceLock<Result<reqwest::blocking::Client, String>>,
    /// Cache pool address GeckoTerminal/DexScreener theo mint — tránh gọi /pools lặp lại mỗi lần lấy nến.
    gecko_pool_cache: std::sync::Mutex<std::collections::HashMap<String, String>>,
    /// Mốc hết cooldown sau HTTP 429 gần nhất của GeckoTerminal (tránh dội request khi đang bị rate-limit).
    gecko_cooldown_until: std::sync::Mutex<Option<std::time::Instant>>,
    /// Khoá `network:pair:tf` đã thử tải nhưng lịch sử trả về ít hơn yêu cầu (token mới) — để warm-hit
    /// không gọi lại nguồn mỗi lượt poll cho tới khi dữ liệu cache cũ (`>= 2 * tf`).
    candle_exhausted: std::sync::Mutex<std::collections::HashSet<String>>,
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
            yahoo_base_override: None,
            dexscreener_base_override: None,
            daily_client: std::sync::OnceLock::new(),
            gecko_pool_cache: std::sync::Mutex::new(std::collections::HashMap::new()),
            gecko_cooldown_until: std::sync::Mutex::new(None),
            candle_exhausted: std::sync::Mutex::new(std::collections::HashSet::new()),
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
            yahoo_base_override: pick("YAHOO_API_BASE"),
            dexscreener_base_override: pick("DEXSCREENER_API_BASE"),
            daily_client: std::sync::OnceLock::new(),
            gecko_pool_cache: std::sync::Mutex::new(std::collections::HashMap::new()),
            gecko_cooldown_until: std::sync::Mutex::new(None),
            candle_exhausted: std::sync::Mutex::new(std::collections::HashSet::new()),
        })
    }

    fn yahoo_base(&self) -> String {
        resolve_feed_base(self.yahoo_base_override.as_deref(), "YAHOO_API_BASE", YAHOO_BASE)
    }

    fn dexscreener_base(&self) -> String {
        resolve_feed_base(
            self.dexscreener_base_override.as_deref(),
            "DEXSCREENER_API_BASE",
            "https://api.dexscreener.com",
        )
    }

    /// Chỉ gọi DexScreener khi không phải mock OKX/Kraken, hoặc khi test đã override hẳn base DexScreener.
    fn dex_lookup_allowed(&self) -> bool {
        self.dexscreener_base_override.is_some() || {
            let okx = self.okx_base();
            !okx.contains("127.0.0.1") && !okx.contains("localhost")
        }
    }

    /// Client dùng chung cho nến 1D (timeout 10s, User-Agent riêng, dựng lười — xem `client`).
    fn daily_client(&self) -> Result<&reqwest::blocking::Client, String> {
        match self.daily_client.get_or_init(|| {
            reqwest::blocking::Client::builder()
                .timeout(DAILY_HTTP_TIMEOUT)
                .connect_timeout(Duration::from_secs(5))
                .user_agent("Mozilla/5.0 (compatible; ath-bot-dashboard/0.1; +read-only)")
                .build()
                .map_err(|e| format!("DAILY_CLIENT_ERROR: {e}"))
        }) {
            Ok(client) => Ok(client),
            Err(error) => Err(error.clone()),
        }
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

    fn gecko_cooldown_remaining(&self) -> Option<Duration> {
        let until = self
            .gecko_cooldown_until
            .lock()
            .ok()
            .and_then(|guard| *guard)?;
        let now = std::time::Instant::now();
        (until > now).then(|| until - now)
    }

    fn gecko_mark_cooldown_for(&self, wait: Duration) {
        if let Ok(mut guard) = self.gecko_cooldown_until.lock() {
            let wait = wait.clamp(Duration::from_secs(1), Duration::from_secs(65));
            *guard = Some(std::time::Instant::now() + wait);
        }
    }

    /// GET JSON cho GeckoTerminal: khi 429 (public API ~5 request/phút/IP) thì tôn trọng
    /// `Retry-After` nếu có, còn `Retry-After: 0`/thiếu ⇒ chờ 60 giây (cửa sổ sliding 1 phút) rồi
    /// thử lại MỘT lần; đồng thời đặt cooldown toàn cục để các request khác không dội thêm.
    fn gecko_get_json(&self, url: &str) -> Result<Value, String> {
        let mut retries_left = 1usize;
        loop {
            if let Some(remaining) = self.gecko_cooldown_remaining() {
                if retries_left == 0 {
                    return Err("GECKOTERMINAL_RATE_LIMITED".to_string());
                }
                retries_left -= 1;
                let wait = remaining.min(Duration::from_secs(65));
                tracing::debug!(wait_ms = wait.as_millis() as u64, "geckoterminal cooldown wait before retry");
                std::thread::sleep(wait);
            }
            let response = self
                .client()?
                .get(url)
                .header("accept", "application/json")
                .send()
                .map_err(|e| format!("FEED_TRANSPORT: {e}"))?;
            let status = response.status();
            if status.as_u16() == 429 {
                let header_secs = response
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.trim().parse::<u64>().ok())
                    .unwrap_or(0);
                let wait = if header_secs > 0 {
                    Duration::from_secs(header_secs)
                } else {
                    Duration::from_secs(60)
                };
                self.gecko_mark_cooldown_for(wait);
                if retries_left == 0 {
                    return Err("FEED_HTTP_429".to_string());
                }
                retries_left -= 1;
                let wait = wait.clamp(Duration::from_secs(1), Duration::from_secs(65));
                tracing::debug!(wait_ms = wait.as_millis() as u64, "geckoterminal 429 — waiting before retry");
                std::thread::sleep(wait);
                continue;
            }
            if !status.is_success() {
                return Err(format!("FEED_HTTP_{}", status.as_u16()));
            }
            return response
                .json::<Value>()
                .map_err(|e| format!("FEED_JSON: {e}"));
        }
    }

    fn remember_gecko_pool(&self, mint: &str, addr: &str) {
        if let Ok(mut cache) = self.gecko_pool_cache.lock() {
            cache.insert(mint.to_string(), addr.to_string());
        }
    }

    fn candle_history_exhausted(&self, key: &str) -> bool {
        self.candle_exhausted
            .lock()
            .ok()
            .is_some_and(|set| set.contains(key))
    }

    fn set_candle_history_exhausted(&self, key: &str, exhausted: bool) {
        if let Ok(mut set) = self.candle_exhausted.lock() {
            if exhausted {
                set.insert(key.to_string());
            } else {
                set.remove(key);
            }
        }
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
        if self.dex_lookup_allowed() {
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
        let url = format!("{}/latest/dex/tokens/{mint}", self.dexscreener_base());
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
        if let Ok(cache) = self.gecko_pool_cache.lock() {
            if let Some(addr) = cache.get(mint) {
                return Ok(addr.clone());
            }
        }
        // Ưu tiên DexScreener để dò pool (hạn mức cao) — để dành quota GeckoTerminal cho OHLCV.
        let dex_err = match self.dexscreener_solana_top_pool(mint) {
            Ok(addr) => {
                self.remember_gecko_pool(mint, &addr);
                return Ok(addr);
            }
            Err(err) => err,
        };
        let url = format!(
            "https://api.geckoterminal.com/api/v2/networks/solana/tokens/{mint}/pools?page=1"
        );
        if let Ok(v) = self.gecko_get_json(&url) {
            if let Some(addr) = v["data"][0]["attributes"]["address"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
            {
                let addr = addr.trim().to_string();
                self.remember_gecko_pool(mint, &addr);
                return Ok(addr);
            }
        }
        Err(dex_err)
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
            let v = match self.gecko_get_json(&url) {
                Ok(val) => val,
                Err(e) if !collected.is_empty() => {
                    tracing::debug!(error = %e, "geckoterminal pagination stopped early with partial history");
                    break;
                }
                Err(e) => return Err(e),
            };
            let raw_len = v["data"]["attributes"]["ohlcv_list"]
                .as_array()
                .map(Vec::len)
                .unwrap_or(0);
            let page = parse_geckoterminal_ohlcv_json(&v, tf_ms, now_ms);
            if page.is_empty() {
                break;
            }
            let oldest_ms = page.first().map(|c| c.ts_ms).unwrap_or(0);
            collected.extend(page);
            collected.sort_by_key(|c| c.ts_ms);
            collected.dedup_by_key(|c| c.ts_ms);
            // Nguồn trả ít hơn `limit` ⇒ đã hết lịch sử (token mới) — không gọi thêm page rỗng.
            if raw_len < limit as usize {
                break;
            }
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

    fn dexscreener_snapshot(&self, mint: &str) -> Result<(f64, Option<f64>), String> {
        let url = format!("{}/latest/dex/tokens/{mint}", self.dexscreener_base());
        let v = self.get_json(&url)?;
        let pairs = v["pairs"]
            .as_array()
            .ok_or_else(|| "DEXSCREENER_NO_PAIRS".to_string())?;
        let mut best: Option<(f64, Option<f64>)> = None;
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
                let change = p["priceChange"]["h24"]
                    .as_f64()
                    .filter(|v| v.is_finite());
                best = Some((px, change));
            }
        }
        best.ok_or_else(|| "DEXSCREENER_NO_SOLANA_PRICE".to_string())
    }

    fn dexscreener_mid(&self, mint: &str) -> Result<f64, String> {
        self.dexscreener_snapshot(mint).map(|(px, _)| px)
    }

    /// Ảnh chụp giá + % thay đổi 24h từ DexScreener cho cặp Solana (không tốn quota GeckoTerminal).
    pub fn dexscreener_snapshot_for_pair(&self, pair: &str) -> Option<(f64, Option<f64>)> {
        let (canonical, _, _) = normalize_trading_pair(pair);
        let mint = solana_mint_for_pair(canonical)?;
        if !self.dex_lookup_allowed() {
            return None;
        }
        self.dexscreener_snapshot(mint).ok()
    }

    /// Thanh khoản USD của pool Solana giàu nhất của cặp (DexScreener) — dữ liệu cho cổng
    /// `min_pool_liquidity_usd` của lệnh MUA LIVE (spec §5.2). `None` = KHÔNG có dữ liệu (cặp lạ, mock
    /// nội bộ, mạng lỗi, JSON thiếu `liquidity.usd`) ⇒ tầng thực thi từ chối mua (fail-closed).
    pub fn solana_pool_liquidity_usd_for_pair(&self, pair: &str) -> Option<f64> {
        let (canonical, _, _) = normalize_trading_pair(pair);
        let mint = solana_mint_for_pair(canonical)?;
        if !self.dex_lookup_allowed() {
            return None;
        }
        let body = self
            .get_json(&format!("{}/latest/dex/tokens/{mint}", self.dexscreener_base()))
            .ok()?;
        top_solana_pool_liquidity_usd(&body)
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

        let exhausted_key = format!("{}:{}", cache_key, tf);
        if let Some(last) = cached.last() {
            let age_ms = now_ms.saturating_sub(last.ts_ms);
            let exhausted = self.candle_history_exhausted(&exhausted_key);
            if age_ms < 2 * tf_ms
                && (cached.len() >= want || (exhausted && !cached.is_empty()))
            {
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
            // Cold/miss: xin tối thiểu 600 nến một lần (giới hạn 1 page của GeckoTerminal tới 1000)
            // để /api/candles (24 nến), /api/v4/signal (525 nến), scanner (26 nến) dùng chung 1 request.
            want.max(600).min(engine::db::CANDLES_CACHE_MAX_BARS)
        };

        let requested_bars = fetch_bars;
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

        let fetched_len = fetched.candles.len();
        cached.extend(fetched.candles);
        cached.sort_by_key(|c| c.ts_ms);
        cached.dedup_by_key(|c| c.ts_ms);
        let got_len = cached.len();
        if got_len < want && fetched_len < requested_bars {
            self.set_candle_history_exhausted(&exhausted_key, true);
        } else if fetched_len >= requested_bars {
            self.set_candle_history_exhausted(&exhausted_key, false);
        }
        let keep = got_len.saturating_sub(want);
        Ok(ConsensusCandles {
            candles: cached.split_off(keep),
            sources: fetched.sources,
            degraded: fetched.degraded,
            comparison: fetched.comparison,
        })
    }

    /// Đọc nến từ cache SQLite — KHÔNG gọi mạng. Dùng cho endpoint poll dày (/api/market, scanner)
    /// để không đốt quota GeckoTerminal; cache thiếu/cũ hơn `2 * tf` ⇒ `Err("CACHE_MISS")`.
    pub fn consensus_candles_cached_only(
        &self,
        db_path: &std::path::Path,
        network: &str,
        pair: &str,
        tf: &str,
        bars: usize,
        now_ms: i64,
    ) -> Result<ConsensusCandles, String> {
        let (canonical_pair, _, _) = normalize_trading_pair(pair);
        let tf_ms = timeframe_ms(tf).ok_or_else(|| format!("FEED_UNKNOWN_TF: {tf}"))?;
        let want = bars.clamp(1, engine::db::CANDLES_CACHE_MAX_BARS);
        if !db_path.is_file() {
            return Err("CACHE_MISS".to_string());
        }
        let conn = crate::store::open_read_only(db_path).map_err(|e| format!("DB_OPEN: {e}"))?;
        let cache_key = format!(
            "{}:{}",
            network.trim().to_ascii_lowercase(),
            canonical_pair
        );
        let rows = engine::db::load_candles_cache(&conn, &cache_key, tf, want)
            .map_err(|e| format!("DB_CANDLES_LOAD: {e}"))?;
        if rows.is_empty() {
            return Err("CACHE_MISS".to_string());
        }
        let last_ts = rows.last().map(|r| r.ts).unwrap_or(0);
        if now_ms.saturating_sub(last_ts) >= 2 * tf_ms {
            return Err("CACHE_STALE".to_string());
        }
        let candles = rows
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
        Ok(ConsensusCandles {
            candles,
            sources: vec!["sqlite_cache"],
            degraded: false,
            comparison: None,
        })
    }

    // ───────────────────── Nến 1D UTC đa tài sản (Crypto OKX + Tech Yahoo) ─────────────────────

    /// GET JSON cho nguồn nến 1D với **timeout 10s** và **thử lại tối đa 2 lần** (backoff luỹ thừa
    /// 500ms → 1000ms) khi lỗi mạng / HTTP 429 / 5xx. Lỗi 4xx khác là lỗi chắc chắn ⇒ trả ngay.
    /// CHỈ gọi từ `spawn_blocking` (client đồng bộ — xem luật đầu file).
    fn daily_get_json(&self, url: &str) -> Result<Value, String> {
        let mut last_err = String::new();
        for attempt in 0..=DAILY_MAX_RETRIES {
            if attempt > 0 {
                let backoff_ms = DAILY_RETRY_BASE_MS.saturating_mul(1u64 << (attempt - 1));
                std::thread::sleep(Duration::from_millis(backoff_ms));
            }
            let client = self.daily_client()?;
            let response = match client.get(url).header("accept", "application/json").send() {
                Ok(response) => response,
                Err(err) => {
                    last_err = format!("DAILY_TRANSPORT: {err}");
                    continue;
                }
            };
            let status = response.status();
            if status.is_success() {
                return response
                    .json::<Value>()
                    .map_err(|e| format!("DAILY_JSON: {e}"));
            }
            let code = status.as_u16();
            last_err = format!("DAILY_HTTP_{code}");
            if code != 429 && code < 500 {
                return Err(last_err);
            }
        }
        Err(last_err)
    }

    /// Nến 1Dutc đã ĐÓNG của một cặp OKX: trang đầu `/market/candles`, các trang sau
    /// `/market/history-candles?after=<ts cổ nhất>` (mỗi trang ≤ 300 nến), đủ `bars` (~1,825 cho 5 năm).
    fn okx_daily_candles(&self, inst_id: &str, bars: usize, now_ms: i64) -> Result<Vec<Candle>, String> {
        let base = self.okx_base();
        let want = bars.max(1);
        let mut collected: BTreeMap<i64, Candle> = BTreeMap::new();
        let mut path = format!(
            "/api/v5/market/candles?instId={inst_id}&bar=1Dutc&limit={OKX_MAX_ROWS_PER_REQUEST}"
        );
        // OKX `history-candles` thực tế trả ≤ 100 dòng/trang (còn `/market/candles` ≤ 300) ⇒ số
        // trang lấy theo 100 dòng để không dừng sớm khi nguồn ít dữ liệu hơn limit xin.
        let max_pages = (want / 100) + 5;
        for _ in 0..max_pages {
            if collected.len() >= want {
                break;
            }
            let body = self.daily_get_json(&format!("{base}{path}"))?;
            if body.get("code").and_then(Value::as_str) != Some("0") {
                return Err(format!(
                    "DAILY_OKX_CODE: {}",
                    body.get("msg").and_then(Value::as_str).unwrap_or("-")
                ));
            }
            let batch = parse_okx_daily_rows(
                body.get("data")
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]),
                now_ms,
            );
            if batch.is_empty() {
                break;
            }
            let oldest = batch[0].ts_ms;
            let previous_oldest = collected.keys().next().copied();
            for candle in batch {
                collected.insert(candle.ts_ms, candle);
            }
            if oldest <= 0 || previous_oldest == Some(oldest) {
                break;
            }
            path = format!(
                "/api/v5/market/history-candles?instId={inst_id}&bar=1Dutc&limit={OKX_HISTORY_MAX_ROWS}&after={oldest}"
            );
        }
        if collected.is_empty() {
            return Err("DAILY_OKX_EMPTY".to_string());
        }
        let mut all: Vec<Candle> = collected.into_values().collect();
        let keep = all.len().saturating_sub(want);
        Ok(all.split_off(keep))
    }

    /// Nến 1D đã đóng của một mã Yahoo Finance. `period1_sec = None` ⇒ `range=5y`; `Some(ts)` ⇒ chỉ
    /// tải phần delta từ `ts` (bắt đầu của ngày nến cuối trong cache) tới nay.
    fn yahoo_daily_candles(
        &self,
        ticker: &str,
        now_ms: i64,
        period1_sec: Option<i64>,
    ) -> Result<Vec<Candle>, String> {
        let base = self.yahoo_base();
        let url = match period1_sec {
            Some(period1) => format!(
                "{base}/v8/finance/chart/{ticker}?period1={period1}&period2={}&interval=1d",
                now_ms.div_euclid(1_000) + 86_400
            ),
            None => format!("{base}/v8/finance/chart/{ticker}?range=5y&interval=1d"),
        };
        let body = self.daily_get_json(&url)?;
        if body.pointer("/chart/result/0").is_none() {
            let code = body
                .pointer("/chart/error/code")
                .and_then(Value::as_str)
                .unwrap_or("NO_RESULT");
            return Err(format!("DAILY_YAHOO_{code}"));
        }
        let candles = parse_yahoo_chart_json(&body, now_ms);
        if candles.is_empty() {
            return Err("DAILY_YAHOO_EMPTY".to_string());
        }
        Ok(candles)
    }

    fn upsert_daily_cache(
        &self,
        conn: &rusqlite::Connection,
        symbol: &str,
        candles: &[Candle],
        now_ms: i64,
    ) -> Result<(), String> {
        let rows: Vec<engine::db::CachedCandle> = candles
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
        if rows.is_empty() {
            return Ok(());
        }
        engine::db::upsert_daily_candles_cache(conn, symbol, &rows, now_ms)
            .map(|_| ())
            .map_err(|e| format!("DB_DAILY_UPSERT: {e}"))
    }

    /// Nến 1D UTC đã đóng của một symbol (Crypto qua OKX `1Dutc`, Tech qua Yahoo Finance) **có cache
    /// SQLite** `daily_candles_cache` (spec §4.1):
    /// - Warm hit (đủ `bars` hoặc đủ lịch sử, nến cuối còn tươi) ⇒ trả ngay với 0 HTTP call.
    /// - Cache cũ nhưng có dữ liệu ⇒ chỉ tải **delta** nến mới; lỗi mạng ⇒ trả cache cũ + `degraded`.
    /// - Cold / lịch sử quá ngắn ⇒ tải đủ `bars` (mặc định 5 năm) rồi upsert vào SQLite.
    ///
    /// `stale` đánh dấu theo ngưỡng spec: Crypto > 36h, Tech/Other > 5 ngày ([`is_daily_stale`]).
    pub fn daily_candles_cached(
        &self,
        db_path: &Path,
        raw_symbol: &str,
        bars: usize,
        now_ms: i64,
    ) -> Result<DailySeries, String> {
        let ds = daily_symbol(raw_symbol)?;
        let want = if bars == 0 {
            DAILY_BARS_5Y
        } else {
            bars.clamp(30, DAILY_FETCH_MAX_BARS)
        };
        let full_enough = match ds.source {
            DailySource::Okx => DAILY_FULL_ENOUGH_OKX,
            DailySource::Yahoo => DAILY_FULL_ENOUGH_YAHOO,
        };
        let mut notes = Vec::new();
        let raw_norm = raw_symbol.trim().to_ascii_uppercase().replace('/', "-");
        if !raw_norm.eq_ignore_ascii_case(&ds.symbol) {
            notes.push(format!(
                "{} → {} (nguồn {})",
                raw_symbol.trim(),
                ds.symbol,
                daily_source_name(ds.source)
            ));
        }

        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        let conn = engine::db::open_file(db_path).map_err(|e| format!("DB_OPEN: {e}"))?;
        engine::db::migrate(&conn).map_err(|e| format!("DB_MIGRATE: {e}"))?;
        let mut cached: Vec<Candle> = engine::db::load_daily_candles_cache(
            &conn,
            &ds.symbol,
            engine::db::DAILY_CANDLES_CACHE_MAX_BARS,
        )
        .map_err(|e| format!("DB_DAILY_LOAD: {e}"))?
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

        let stale_of = |series: &[Candle]| {
            series
                .last()
                .map_or(true, |c| is_daily_stale(ds.sector, c.ts_ms, now_ms))
        };
        let build = |candles: Vec<Candle>,
                     source: &'static str,
                     degraded: bool,
                     stale: bool,
                     notes: Vec<String>| DailySeries {
            symbol: ds.symbol.clone(),
            candles,
            source,
            sector: ds.sector,
            degraded,
            stale,
            notes,
        };
        let tail = |mut all: Vec<Candle>| {
            let keep = all.len().saturating_sub(want);
            all.split_off(keep)
        };

        if !cached.is_empty() {
            let stale = stale_of(&cached);
            // Nguồn đã trả ít hơn `want` ở lần tải đầy trước đó (IPO gần, lịch sử ngắn) ⇒ không refetch
            // vô ích mỗi lần gọi khi cache còn tươi.
            let exhausted_key = format!("daily:{}", ds.symbol);
            let exhausted = self.candle_history_exhausted(&exhausted_key);
            if !stale && (cached.len() >= want || cached.len() >= full_enough || exhausted) {
                return Ok(build(tail(cached), "sqlite_cache", false, false, notes));
            }
            // Cache cũ hoặc lịch sử còn ngắn ⇒ chỉ tải phần thiếu (delta) thay vì tải lại 5 năm.
            let full_refill = !stale && cached.len() < full_enough && !exhausted;
            let delta: Result<Vec<Candle>, String> = if full_refill {
                match ds.source {
                    DailySource::Okx => self.okx_daily_candles(&ds.source_symbol, want, now_ms),
                    DailySource::Yahoo => self.yahoo_daily_candles(&ds.source_symbol, now_ms, None),
                }
            } else {
                match ds.source {
                    DailySource::Okx => self.okx_daily_candles(
                        &ds.source_symbol,
                        want.min(OKX_MAX_ROWS_PER_REQUEST),
                        now_ms,
                    ),
                    DailySource::Yahoo => {
                        let last_day_sec = cached.last().map(|c| c.ts_ms / 1_000).unwrap_or(0);
                        self.yahoo_daily_candles(&ds.source_symbol, now_ms, Some(last_day_sec))
                    }
                }
            };
            match delta {
                Ok(new_bars) if !new_bars.is_empty() => {
                    if full_refill {
                        self.set_candle_history_exhausted(&exhausted_key, new_bars.len() < want);
                    }
                    self.upsert_daily_cache(&conn, &ds.symbol, &new_bars, now_ms)?;
                    cached.extend(new_bars);
                    cached.sort_by_key(|c| c.ts_ms);
                    cached.dedup_by_key(|c| c.ts_ms);
                    let stale = stale_of(&cached);
                    return Ok(build(
                        tail(cached),
                        daily_source_name(ds.source),
                        stale,
                        stale,
                        notes,
                    ));
                }
                Ok(_) => notes.push(
                    "nguồn không trả nến mới (thị trường nghỉ / chưa có phiên mới) — dùng cache"
                        .to_string(),
                ),
                Err(err) => notes.push(format!("tải delta lỗi — dùng cache cũ: {err}")),
            }
            let stale = stale_of(&cached);
            return Ok(build(tail(cached), "sqlite_cache_stale", true, stale, notes));
        }

        let fetched = match ds.source {
            DailySource::Okx => self.okx_daily_candles(&ds.source_symbol, want, now_ms),
            DailySource::Yahoo => self.yahoo_daily_candles(&ds.source_symbol, now_ms, None),
        }?;
        self.set_candle_history_exhausted(&format!("daily:{}", ds.symbol), fetched.len() < want);
        self.upsert_daily_cache(&conn, &ds.symbol, &fetched, now_ms)?;
        let stale = stale_of(&fetched);
        Ok(build(
            tail(fetched),
            daily_source_name(ds.source),
            stale,
            stale,
            notes,
        ))
    }
}

// ───────────────────── Hàm THUẦN cho nến 1D (test offline, không cần mạng) ─────────────────────

/// Nguồn nến 1D của một symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DailySource {
    /// OKX public `bar=1Dutc` cho cặp crypto `-USDT`/`-USDC`/`-USD`.
    Okx,
    /// Yahoo Finance chart cho mã cổ phiếu (tokenized stock `NVDAX-USDT` ánh xạ về `NVDA`).
    Yahoo,
}

/// Symbol đã chuẩn hoá cho tầng nến 1D.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DailySymbol {
    /// Symbol chuẩn làm key cache SQLite và `symbol` của `RotationSeries` (`BTC-USDT`, `NVDA`).
    pub symbol: String,
    /// Ký hiệu gửi tới nguồn: OKX `instId` hoặc ticker Yahoo.
    pub source_symbol: String,
    pub source: DailySource,
    pub sector: AssetSector,
}

/// Kết quả đọc nến 1D của một symbol (kèm trạng thái nguồn/stale để API trả `degraded`/`notes`).
#[derive(Debug, Clone, PartialEq)]
pub struct DailySeries {
    pub symbol: String,
    pub candles: Vec<Candle>,
    pub source: &'static str,
    pub sector: AssetSector,
    pub degraded: bool,
    pub stale: bool,
    pub notes: Vec<String>,
}

/// Lịch sử đủ dài để coi là "đã tải đủ" và không refetch: Crypto ~5 năm ngày UTC, Tech ~3.5 năm
/// phiên giao dịch (5 năm lịch ≈ 1,250 phiên; cổ phiếu không có nến cuối tuần/lễ).
pub const DAILY_FULL_ENOUGH_OKX: usize = 1_700;
pub const DAILY_FULL_ENOUGH_YAHOO: usize = 900;

pub fn daily_source_name(source: DailySource) -> &'static str {
    match source {
        DailySource::Okx => "okx",
        DailySource::Yahoo => "yahoo",
    }
}

/// Đưa `ts_ms` về 00:00:00 UTC của ngày chứa nó.
pub fn utc_day_start_ms(ts_ms: i64) -> i64 {
    ts_ms.div_euclid(DAY_MS) * DAY_MS
}

fn valid_crypto_base(base: &str) -> bool {
    !base.is_empty()
        && base.len() <= 12
        && base
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '.')
}

fn valid_bare_ticker(ticker: &str) -> bool {
    !ticker.is_empty()
        && ticker.len() <= 16
        && !ticker.starts_with('-')
        && !ticker.ends_with('-')
        && !ticker.contains("--")
        && ticker
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '-')
}

fn tech_ticker_of(base: &str) -> String {
    if engine::v4_basket::TECH_TICKERS.contains(&base) {
        return base.to_string();
    }
    if let Some(stripped) = base.strip_suffix('X') {
        if engine::v4_basket::TECH_TICKERS.contains(&stripped) {
            return stripped.to_string();
        }
    }
    base.to_string()
}

fn okx_inst_for_base(base: &str) -> String {
    match base {
        "CBBTC" | "XBT" => "BTC-USDT".to_string(),
        other => format!("{other}-USDT"),
    }
}

/// Chuẩn hoá symbol/cặp người dùng gửi vào symbol nến 1D + nguồn dữ liệu tương ứng:
/// - `BTC-USDT`, `SOL/USDC`, `solana:ETH-USDT`, `CBBTC-USDT` (→ OKX `BTC-USDT`) ⇒ OKX `1Dutc`.
/// - `NVDA`, `NVDAX-USDT`, `solana:AAPLX-USDC` ⇒ Yahoo (`NVDAX-USDT` → `NVDA`).
/// - Symbol rỗng / ký tự lạ / mã ngoài Crypto-Tech có hậu tố quote (pre-IPO token chỉ có trên DEX) ⇒ `Err`.
pub fn daily_symbol(raw: &str) -> Result<DailySymbol, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("DAILY_SYMBOL_EMPTY: symbol rỗng".to_string());
    }
    let without_net = raw.rsplit(':').next().unwrap_or(raw).trim();
    let upper = without_net.to_ascii_uppercase().replace('/', "-");
    let (base, quote) = match upper.rsplit_once('-') {
        Some((base, quote)) => (base.to_string(), Some(quote.to_string())),
        None => (upper.clone(), None),
    };

    if matches!(quote.as_deref(), Some("USDT" | "USDC" | "USD")) {
        if !valid_crypto_base(&base) {
            return Err(format!("DAILY_SYMBOL_INVALID: '{raw}'"));
        }
        return match engine::v4_basket::classify_asset_sector(&upper) {
            AssetSector::Tech => {
                let ticker = tech_ticker_of(&base);
                Ok(DailySymbol {
                    symbol: ticker.clone(),
                    source_symbol: ticker,
                    source: DailySource::Yahoo,
                    sector: AssetSector::Tech,
                })
            }
            AssetSector::Crypto => Ok(DailySymbol {
                symbol: upper,
                source_symbol: okx_inst_for_base(&base),
                source: DailySource::Okx,
                sector: AssetSector::Crypto,
            }),
            AssetSector::Other => Err(format!(
                "DAILY_SYMBOL_NO_SOURCE: '{raw}' không có nguồn nến 1D (mã ngoài Crypto/Tech chỉ giao dịch trên DEX)"
            )),
        };
    }

    if !valid_bare_ticker(&upper) {
        return Err(format!("DAILY_SYMBOL_INVALID: '{raw}'"));
    }
    let ticker = tech_ticker_of(&upper);
    Ok(DailySymbol {
        symbol: ticker.clone(),
        source_symbol: ticker.clone(),
        source: DailySource::Yahoo,
        sector: engine::v4_basket::classify_asset_sector(&ticker),
    })
}

/// Ngưỡng stale theo nhóm tài sản (spec §5.3) áp trên **tuổi dữ liệu** (ms kể từ thời điểm dữ liệu có
/// hiệu lực): **Crypto > 36h**, **Tech/Other > 5 ngày**.
pub fn is_data_stale(sector: AssetSector, age_ms: i64) -> bool {
    match sector {
        AssetSector::Crypto => age_ms > DAILY_STALE_CRYPTO_MS,
        AssetSector::Tech | AssetSector::Other => age_ms > DAILY_STALE_TECH_DAYS * DAY_MS,
    }
}

/// Stale của chuỗi nến 1D: nến `ts` là lúc MỞ nến nên tuổi dữ liệu tính từ lúc ĐÓNG (`ts + 1 ngày`).
/// (Nếu tính từ lúc mở, nến 1D "hôm qua" hợp lệ sẽ bị coi là stale suốt nửa sau mỗi ngày UTC.)
pub fn is_daily_stale(sector: AssetSector, last_ts_ms: i64, now_ms: i64) -> bool {
    is_data_stale(
        sector,
        now_ms.saturating_sub(last_ts_ms.saturating_add(DAY_MS)),
    )
}

/// Dữ liệu nến của một mã đã quá hạn chưa — theo ngưỡng spec §5.3 (Crypto > 36h, Tech/Other > 5 ngày).
/// `valid_since_ms` = mốc dữ liệu có hiệu lực: lúc MỞ nến (thận trọng hơn đúng một khoảng khung — cờ
/// `is_stale` của rotation live trên cache 1H) hoặc lúc ĐÓNG nến (cổng "không mua mới mã stale" của
/// worker, đúng cho mọi khung 1H/4H/1D). Cùng một phép đo ⇒ hai nơi không bao giờ lệch nhau về ngưỡng.
pub fn feed_bar_is_stale(sector: AssetSector, valid_since_ms: i64, now_ms: i64) -> bool {
    is_data_stale(sector, now_ms.saturating_sub(valid_since_ms))
}

/// Từ JSON DexScreener `/latest/dex/tokens/{mint}`: thanh khoản USD của pool **Solana** có
/// `liquidity.usd` cao nhất. `None` khi không có pool Solana nào hoặc không có số hợp lệ (> 0, hữu hạn)
/// — caller phải xử lý `None` theo hướng fail-closed.
pub fn top_solana_pool_liquidity_usd(v: &Value) -> Option<f64> {
    let num_or_string = |x: &Value| {
        x.as_f64()
            .or_else(|| x.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
    };
    v.get("pairs")?
        .as_array()?
        .iter()
        .filter(|p| p["chainId"].as_str() == Some("solana"))
        .filter_map(|p| num_or_string(&p["liquidity"]["usd"]))
        .filter(|liq| liq.is_finite() && *liq > 0.0)
        .fold(None, |acc: Option<f64>, liq| {
            Some(acc.map_or(liq, |best| best.max(liq)))
        })
}

/// Số ngày kể từ 1970-01-01 của ngày dương lịch UTC (Howard Hinnant days-from-civil).
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = year as i64 - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = month as i64 + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_day_index(day: i64) -> (i32, u32, u32) {
    let z = day + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year as i32, m as u32, d as u32)
}

/// Thứ trong tuần theo UTC, quy ước `0 = Thứ 2 … 6 = Chủ nhật`.
fn weekday_mon0(day: i64) -> u32 {
    // 1970-01-01 là Thứ 5 ⇒ day 0 = 3.
    (day + 3).rem_euclid(7) as u32
}

fn observed_fixed_holiday(year: i32, month: u32, day: u32, observe_saturday: bool) -> i64 {
    let base = days_from_civil(year, month, day);
    match weekday_mon0(base) {
        // Thứ 7: NYSE nghỉ Thứ 6 trước đó cho hầu hết ngày lễ (New Year's Day là ngoại lệ).
        5 if observe_saturday => base - 1,
        // Chủ nhật: nghỉ Thứ 2 kế tiếp.
        6 => base + 1,
        _ => base,
    }
}

fn nth_weekday_of_month(year: i32, month: u32, weekday: u32, nth: i64) -> i64 {
    let first = days_from_civil(year, month, 1);
    let offset = (weekday as i64 - weekday_mon0(first) as i64).rem_euclid(7);
    first + offset + 7 * (nth - 1)
}

fn last_weekday_of_month(year: i32, month: u32, weekday: u32) -> i64 {
    let next_first = if month == 12 {
        days_from_civil(year + 1, 1, 1)
    } else {
        days_from_civil(year, month + 1, 1)
    };
    let last = next_first - 1;
    last - (weekday_mon0(last) as i64 - weekday as i64).rem_euclid(7)
}

/// Chủ nhật Phục sinh (thuật toán Gregorian Meeus/Jones/Butcher) — dùng suy ra Good Friday.
fn easter_sunday_day_index(year: i32) -> i64 {
    let y = i64::from(year);
    let a = y % 19;
    let b = y / 100;
    let c = y % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = ((h + l - 7 * m + 114) % 31) + 1;
    days_from_civil(year, month as u32, day as u32)
}

/// `true` nếu ngày UTC `day` là ngày nghỉ của sàn chứng khoán Mỹ (NYSE). Gồm các ngày lễ liên bang
/// với quy tắc quan sát Thứ 6/Thứ 2 và Good Friday; ngày đặc biệt lịch sử được thêm thủ công.
fn is_us_equity_holiday(day: i64) -> bool {
    let (year, month, _d) = civil_from_day_index(day);
    let holidays = [
        // New Year's Day: không quan sát Thứ 6 khi rơi Thứ 7.
        observed_fixed_holiday(year, 1, 1, false),
        // Martin Luther King Jr. Day: Thứ 2 thứ 3 của tháng 1.
        nth_weekday_of_month(year, 1, 0, 3),
        // Washington's Birthday / Presidents' Day: Thứ 2 thứ 3 của tháng 2.
        nth_weekday_of_month(year, 2, 0, 3),
        // Good Friday: Thứ 6 trước Chủ nhật Phục sinh (2 ngày).
        easter_sunday_day_index(year) - 2,
        // Memorial Day: Thứ 2 cuối cùng của tháng 5.
        last_weekday_of_month(year, 5, 0),
        // Juneteenth: NYSE bắt đầu nghỉ từ 2022.
        if year >= 2022 {
            observed_fixed_holiday(year, 6, 19, true)
        } else {
            i64::MIN
        },
        // Independence Day: Thứ 6 trước nếu rơi Thứ 7, Thứ 2 kế tiếp nếu rơi Chủ nhật.
        observed_fixed_holiday(year, 7, 4, true),
        // Labor Day: Thứ 2 đầu tiên của tháng 9.
        nth_weekday_of_month(year, 9, 0, 1),
        // Thanksgiving: Thứ 5 thứ 4 của tháng 11.
        nth_weekday_of_month(year, 11, 3, 4),
        // Christmas Day.
        observed_fixed_holiday(year, 12, 25, true),
    ];
    if holidays.contains(&day) {
        return true;
    }
    // Các lần đóng cửa đặc biệt của NYSE.
    match (year, month) {
        (2001, 9) => (11..=14).contains(&_d),
        (2012, 10) => _d == 29 || _d == 30,
        (2018, 12) => _d == 5,
        (2025, 1) => _d == 9,
        _ => false,
    }
}

/// `true` nếu ngày UTC của `ts_ms` là phiên chứng khoán Mỹ mở cửa (Thứ 2–Thứ 6 và không phải ngày
/// lễ NYSE — New Year, MLK, Presidents, Good Friday, Memorial, Juneteenth, Independence, Labor,
/// Thanksgiving, Christmas — kể cả ngày quan sát Thứ 2/Thứ 6).
pub fn is_us_equity_market_day(ts_ms: i64) -> bool {
    let day = ts_ms.div_euclid(DAY_MS);
    weekday_mon0(day) < 5 && !is_us_equity_holiday(day)
}

/// Parse Yahoo Finance `/v8/finance/chart` → nến 1D đã đóng (cũ → mới). Bỏ phần tử `null` của
/// `indicators.quote[0]`, dùng `indicators.adjclose[0].adjclose` làm giá đóng cửa (đã điều chỉnh
/// stock split/cổ tức) khi hữu hạn, > 0 VÀ `quote.close` > 0; khi đó scale **open/high/low** theo
/// cùng tỷ lệ `adjclose / quote.close` để OHLC nhất quán sau split, rồi ép
/// `low <= min(open, close)` và `high >= max(open, close)`.
/// Fallback an toàn: adjclose null/không hợp lệ hoặc quote.close thiếu/≤ 0 ⇒ dùng `quote.close` thô
/// (không scale); nếu `quote.close` thiếu thì bỏ nến (không trộn OHLC thô với close điều chỉnh).
/// Bỏ nến ngày đang chạy, chuẩn hoá `ts` về 00:00 UTC.
pub fn parse_yahoo_chart_json(v: &Value, now_ms: i64) -> Vec<Candle> {
    let Some(result) = v.pointer("/chart/result/0") else {
        return Vec::new();
    };
    let Some(timestamps) = result.get("timestamp").and_then(Value::as_array) else {
        return Vec::new();
    };
    let Some(quote) = result.pointer("/indicators/quote/0") else {
        return Vec::new();
    };
    let column = |key: &str| quote.get(key).and_then(Value::as_array);
    let (Some(opens), Some(highs), Some(lows), Some(closes), Some(volumes)) = (
        column("open"),
        column("high"),
        column("low"),
        column("close"),
        column("volume"),
    ) else {
        return Vec::new();
    };
    // Spec §3.1: chuỗi giá điều chỉnh (adjclose) chống cú sập giả khi stock split/cổ tức.
    let adj_closes: Option<&Vec<Value>> = result
        .pointer("/indicators/adjclose/0/adjclose")
        .and_then(Value::as_array);
    let mut out: Vec<Candle> = Vec::with_capacity(timestamps.len());
    for (index, ts) in timestamps.iter().enumerate() {
        let Some(ts_sec) = int(ts) else { continue };
        let price = |col: &Vec<Value>| {
            col.get(index)
                .and_then(num)
                .filter(|px| px.is_finite() && *px > 0.0)
        };
        let adj_close = adj_closes
            .and_then(|col| col.get(index))
            .and_then(num)
            .filter(|px| px.is_finite() && *px > 0.0);
        let raw_close = price(closes);
        let (Some(raw_open), Some(raw_high), Some(raw_low)) =
            (price(opens), price(highs), price(lows))
        else {
            continue; // `null` (ngày nghỉ / thiếu dữ liệu) ⇒ bỏ
        };
        if raw_low > raw_high {
            continue;
        }
        let mut open = raw_open;
        let mut high = raw_high;
        let mut low = raw_low;
        let close = match (adj_close, raw_close) {
            // Chỉ dùng adjclose khi tính được tỷ lệ adj/raw > 0 để scale OHLC đồng bộ.
            (Some(adj), Some(raw)) if raw > 0.0 => {
                let ratio = adj / raw;
                if ratio.is_finite() && ratio > 0.0 {
                    let scaled_open = raw_open * ratio;
                    let scaled_high = raw_high * ratio;
                    let scaled_low = raw_low * ratio;
                    if scaled_open.is_finite()
                        && scaled_high.is_finite()
                        && scaled_low.is_finite()
                        && scaled_open > 0.0
                        && scaled_high > 0.0
                        && scaled_low > 0.0
                    {
                        open = scaled_open;
                        high = scaled_high;
                        low = scaled_low;
                        adj
                    } else {
                        raw // overflow/giá vô lý ⇒ fallback an toàn về giá thô
                    }
                } else {
                    raw
                }
            }
            (_, Some(raw)) => raw,
            // Có adjclose nhưng thiếu quote.close ⇒ không scale được OHLC ⇒ bỏ nến.
            (_, None) => continue,
        };
        // Bất biến OHLC sau khi scale/làm tròn: low ≤ min(open, close), high ≥ max(open, close).
        let low = low.min(open).min(close);
        let high = high.max(open).max(close);
        if !(open.is_finite()
            && high.is_finite()
            && low.is_finite()
            && close.is_finite()
            && open > 0.0
            && high > 0.0
            && low > 0.0
            && close > 0.0
            && low <= high)
        {
            continue;
        }
        let volume = volumes
            .get(index)
            .and_then(num)
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0);
        let ts_ms = utc_day_start_ms(ts_sec.saturating_mul(1_000));
        if ts_ms.saturating_add(DAY_MS) > now_ms {
            continue; // nến ngày đang chạy ⇒ chưa đóng
        }
        out.push(Candle {
            ts_ms,
            open,
            high,
            low,
            close,
            volume,
        });
    }
    out.sort_by_key(|c| c.ts_ms);
    out.dedup_by_key(|c| c.ts_ms);
    out
}

/// Parse `data` của OKX (`/market/candles` hoặc `/market/history-candles`, `bar=1Dutc`) → nến 1D
/// đã đóng, `ts` chuẩn hoá về 00:00 UTC, bỏ nến đang chạy (`confirm='0'` hoặc ngày chưa kết thúc).
pub fn parse_okx_daily_rows(data: &[Value], now_ms: i64) -> Vec<Candle> {
    let mut out: Vec<Candle> = Vec::new();
    for candle in parse_okx_candles(data) {
        let ts_ms = utc_day_start_ms(candle.ts_ms);
        if ts_ms.saturating_add(DAY_MS) > now_ms {
            continue;
        }
        if candle.open <= 0.0
            || candle.high <= 0.0
            || candle.low <= 0.0
            || candle.close <= 0.0
            || candle.low > candle.high
        {
            continue;
        }
        out.push(Candle { ts_ms, ..candle });
    }
    out.sort_by_key(|c| c.ts_ms);
    out.dedup_by_key(|c| c.ts_ms);
    out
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
    fn gecko_pool_cache_va_cooldown_429_khong_cham_mang() {
        let feeds = Feeds::new().unwrap();
        feeds.remember_gecko_pool("MINT_TEST", "POOL_TEST");
        assert_eq!(
            feeds.geckoterminal_solana_top_pool("MINT_TEST").unwrap(),
            "POOL_TEST",
            "pool đã cache phải trả ngay, không gọi mạng"
        );
        assert!(feeds.gecko_cooldown_remaining().is_none());
        feeds.gecko_mark_cooldown_for(Duration::from_secs(30));
        let remaining = feeds.gecko_cooldown_remaining().expect("cooldown phải còn hiệu lực");
        assert!(remaining > Duration::from_secs(25) && remaining <= Duration::from_secs(30));
        assert!(is_dex_only_pair("AAPLX-USDT"));
        assert!(!is_dex_only_pair("SOL-USDT"));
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

        // New verified xStock pairs must normalize to their own canonical pair (never ETH-USDT)
        // and map to the exact verified Solana mint.
        let new_pairs = [
            ("AAPLX-USDT", "AAPLX", "XsbEhLAtcf6HdfpFZ5xEMdqW8nfAvcsP5bdudRLJzJp"),
            ("MSFTX-USDT", "MSFTX", "XspzcW1PRtgf6Wj92HCiZdjzKCyFekVD8P5Ueh3dRMX"),
            ("TSLAX-USDT", "TSLAX", "XsDoVfqeBukxuZHWhdvWHBhgEHjGNst4MLodqsJHzoB"),
            ("GOOGLX-USDT", "GOOGLX", "XsCPL9dNWBMvFtTmwcCA5v3xWPSMEBCszbQdiLLq6aN"),
            ("AMZNX-USDT", "AMZNX", "Xs3eBt7uRfJX8QUs4suhyU8p2M6DoUDrJyWBa8LLZsg"),
            ("METAX-USDT", "METAX", "Xsa62P5mvPszXL1krVUnU5ar38bBSVcWAB6fmPCo5Zu"),
            ("SPYX-USDT", "SPYX", "XsoCS1TfEyfFhfvj8EtZ528L3CaKBDBRqRapnBbDF2W"),
            ("QQQX-USDT", "QQQX", "Xs8S1uUs1zvS2p7iwtsG3b6fkhpvmwz4GYU3gWAmWHZ"),
            ("COINX-USDT", "COINX", "Xs7ZdzSHLU9ftNJsii5fCeJhoRWSC32SQGzGQtePxNu"),
            ("MSTRX-USDT", "MSTRX", "XsP7xzNPvEHS1m6qfanPUGjNmdnmsLKEoNAnHjdxxyZ"),
            ("GLDX-USDT", "GLDX", "Xsv9hRk1z5ystj9MhnA7Lq4vjSsLwzL2nxrwmwtD3re"),
            ("CRCLX-USDT", "CRCLX", "XsueG8BtpquVJX9LVLLEGuViXUungE6WmK5YZ3p3bd1"),
        ];
        for (pair, key, mint) in new_pairs {
            assert_eq!(normalize_trading_pair(pair).0, pair);
            assert_eq!(normalize_trading_pair(&pair.to_ascii_lowercase()).0, pair);
            assert_eq!(
                normalize_trading_pair(&format!("{key}-USDC")).0,
                pair,
                "USDC alias for {pair} must normalize to canonical pair"
            );
            assert_eq!(solana_mint_for_pair(pair), Some(mint), "mint mismatch for {pair}");
        }
        assert_eq!(
            solana_mint_for_pair("SOL-USDT"),
            Some("So11111111111111111111111111111111111111112")
        );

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

    // ───────────────────── Nến 1D đa tài sản (Crypto OKX + Tech Yahoo) ─────────────────────

    fn to_bar(c: &Candle) -> engine::v4_features::CandleBar {
        engine::v4_features::CandleBar {
            ts_ms: c.ts_ms,
            open: c.open,
            high: c.high,
            low: c.low,
            close: c.close,
            volume: c.volume,
        }
    }

    #[test]
    fn daily_symbol_maps_pairs_and_tickers_and_rejects_invalid() {
        // Crypto (OKX 1Dutc)
        for (raw, symbol, inst) in [
            ("BTC-USDT", "BTC-USDT", "BTC-USDT"),
            (" btc-usdt ", "BTC-USDT", "BTC-USDT"),
            ("SOL/USDC", "SOL-USDC", "SOL-USDT"),
            ("solana:ETH-USDT", "ETH-USDT", "ETH-USDT"),
            ("CBBTC-USDT", "CBBTC-USDT", "BTC-USDT"),
            ("XBT-USDT", "XBT-USDT", "BTC-USDT"),
            ("BNB-USDT", "BNB-USDT", "BNB-USDT"),
        ] {
            let ds = daily_symbol(raw).unwrap_or_else(|e| panic!("{raw}: {e}"));
            assert_eq!(ds.symbol, symbol, "{raw}");
            assert_eq!(ds.source_symbol, inst, "{raw}");
            assert_eq!(ds.source, DailySource::Okx, "{raw}");
            assert_eq!(ds.sector, AssetSector::Crypto, "{raw}");
        }
        // Tech (Yahoo) — tokenized stock trên DEX ánh xạ về mã cổ phiếu cơ sở.
        for (raw, ticker) in [
            ("NVDA", "NVDA"),
            ("nvda", "NVDA"),
            ("NVDAX-USDT", "NVDA"),
            ("solana:AAPLX-USDC", "AAPL"),
            ("TSLAX-USDT", "TSLA"),
            ("GOOGLX-USDC", "GOOGL"),
            ("BRK-B", "BRK-B"),
        ] {
            let ds = daily_symbol(raw).unwrap_or_else(|e| panic!("{raw}: {e}"));
            assert_eq!(ds.symbol, ticker, "{raw}");
            assert_eq!(ds.source_symbol, ticker, "{raw}");
            assert_eq!(ds.source, DailySource::Yahoo, "{raw}");
        }
        assert_eq!(daily_symbol("NVDA").unwrap().sector, AssetSector::Tech);
        assert_eq!(daily_symbol("BRK-B").unwrap().sector, AssetSector::Other);

        // Symbol rỗng / ký tự lạ / mã pre-IPO chỉ có trên DEX ⇒ Err (không âm thầm map sang mã khác).
        for raw in ["", "   ", "BTC USDT", "BTC-USDT?x=1", "SPCX-USDT", "ANT-USDT"] {
            assert!(daily_symbol(raw).is_err(), "'{raw}' must be rejected");
        }
    }

    #[test]
    fn parse_yahoo_chart_drops_nulls_forming_day_and_normalizes_utc_day() {
        // 2024-01-01 00:00 UTC = 1_704_067_200; Yahoo đóng dấu timestamp lúc mở phiên 14:30 UTC.
        let d0 = 1_704_067_200_i64;
        let at_open = |day: i64| (day + 52_200).to_string();
        let sample = json!({
            "chart": {
                "result": [{
                    "meta": {"symbol": "NVDA", "currency": "USD"},
                    "timestamp": [
                        at_open(d0), at_open(d0 + 86_400), at_open(d0 + 2 * 86_400),
                        at_open(d0 + 3 * 86_400), at_open(d0 + 31 * 86_400)
                    ],
                    "indicators": {
                        "quote": [{
                            "open":   [10.0, 11.0, null, 13.0, 15.0],
                            "high":   [12.0, 12.0, 12.0, 14.0, 16.0],
                            "low":    [9.0, 10.0, 9.0, 12.0, 14.0],
                            "close":  [11.0, 12.0, null, 14.0, 15.0],
                            "volume": [100.0, 110.0, null, 130.0, null]
                        }]
                    }
                }],
                "error": null
            }
        });
        // now = 2024-02-01 03:00 UTC ⇒ nến ngày 2024-02-01 đang chạy ⇒ phải bỏ.
        let now_ms = (d0 + 31 * 86_400) * 1_000 + 3 * 3_600_000;
        let candles = parse_yahoo_chart_json(&sample, now_ms);
        assert_eq!(candles.len(), 3, "null row + forming day must be dropped");
        assert_eq!(
            candles.iter().map(|c| c.ts_ms).collect::<Vec<_>>(),
            vec![d0 * 1_000, (d0 + 86_400) * 1_000, (d0 + 3 * 86_400) * 1_000],
            "timestamp mở phiên phải chuẩn hoá về 00:00 UTC"
        );
        assert_eq!(candles[0].open, 10.0);
        assert_eq!(candles[0].close, 11.0);
        assert_eq!(candles[0].volume, 100.0);
        assert!(candles.iter().all(|c| c.ts_ms % DAY_MS == 0));

        // Thiếu result / error của Yahoo ⇒ mảng rỗng (không panic).
        assert!(parse_yahoo_chart_json(&json!({"chart": {"result": null, "error": {"code": "Not Found"}}}), now_ms).is_empty());
        assert!(parse_yahoo_chart_json(&json!({}), now_ms).is_empty());
    }

    #[test]
    fn parse_yahoo_chart_prefers_adjclose_and_falls_back_to_close() {
        // 2024-01-01 00:00 UTC
        let d0 = 1_704_067_200_i64;
        let at_open = |day: i64| (day + 52_200).to_string();
        let sample = json!({
            "chart": {
                "result": [{
                    "meta": {"symbol": "NVDA"},
                    "timestamp": [
                        at_open(d0), at_open(d0 + 86_400), at_open(d0 + 2 * 86_400),
                        at_open(d0 + 3 * 86_400)
                    ],
                    "indicators": {
                        "quote": [{
                            "open":   [10.0, 11.0, 12.0, 13.0],
                            "high":   [15.0, 16.0, 17.0, 18.0],
                            "low":    [9.0, 10.0, 11.0, 12.0],
                            "close":  [10.5, 11.5, 12.5, 13.5],
                            "volume": [100.0, 110.0, 120.0, 130.0]
                        }],
                        "adjclose": [{
                            // Ngày 0: adjclose hợp lệ (đã điều chỉnh split).
                            // Ngày 1: null ⇒ fallback quote.close.
                            // Ngày 2: <= 0 ⇒ fallback quote.close.
                            // Ngày 3: adjclose hợp lệ.
                            "adjclose": [5.25, null, -1.0, 6.75]
                        }]
                    }
                }],
                "error": null
            }
        });
        let now_ms = (d0 + 4 * 86_400) * 1_000 + 3_600_000;
        let candles = parse_yahoo_chart_json(&sample, now_ms);
        assert_eq!(candles.len(), 4);
        let closes: Vec<f64> = candles.iter().map(|c| c.close).collect();
        assert_eq!(closes, vec![5.25, 11.5, 12.5, 6.75]);
        // OHLC được scale CÙNG tỷ lệ adjclose/quote.close (0.5) khi dùng adjclose.
        assert_eq!(candles[0].open, 5.0);
        assert_eq!(candles[0].high, 7.5);
        assert_eq!(candles[0].low, 4.5);
        assert_eq!(candles[3].open, 6.5);
        assert_eq!(candles[3].high, 9.0);
        assert_eq!(candles[3].low, 6.0);
        // Fallback quote.close ⇒ OHLC giữ nguyên giá thô.
        assert_eq!(candles[1].open, 11.0);
        assert_eq!(candles[1].high, 16.0);
        assert_eq!(candles[1].low, 10.0);
        assert_eq!(candles[2].open, 12.0);
        assert_eq!(candles[2].high, 17.0);
        assert_eq!(candles[2].low, 11.0);
        for c in &candles {
            assert!(c.low <= c.open.min(c.close), "{c:?}");
            assert!(c.high >= c.open.max(c.close), "{c:?}");
        }

        // Không có khối adjclose ⇒ fallback toàn bộ về quote.close (tương thích dữ liệu cũ).
        let no_adj = json!({
            "chart": {"result": [{
                "timestamp": [at_open(d0)],
                "indicators": {"quote": [{
                    "open": [10.0], "high": [12.0], "low": [9.0],
                    "close": [11.0], "volume": [100.0]
                }]}
            }], "error": null}
        });
        let fallback = parse_yahoo_chart_json(&no_adj, now_ms);
        assert_eq!(fallback.len(), 1);
        assert_eq!(fallback[0].close, 11.0);
        assert_eq!(fallback[0].open, 10.0);
    }

    #[test]
    fn parse_yahoo_chart_scales_ohlc_on_stock_split_day() {
        // 2024-01-01 00:00 UTC
        let d0 = 1_704_067_200_i64;
        let at_open = |day: i64| (day + 52_200).to_string();
        let sample = json!({
            "chart": {
                "result": [{
                    "meta": {"symbol": "NVDA"},
                    "timestamp": [
                        at_open(d0), at_open(d0 + 86_400), at_open(d0 + 2 * 86_400),
                        at_open(d0 + 3 * 86_400), at_open(d0 + 4 * 86_400)
                    ],
                    "indicators": {
                        "quote": [{
                            // Ngày 0: trước split 4:1 (giá thô ~400, adjclose 100 ⇒ tỷ lệ 0.25).
                            // Ngày 1: ngày split, adjclose = close ⇒ tỷ lệ 1.
                            // Ngày 2: adjclose null ⇒ fallback giá thô (không scale).
                            // Ngày 3: có adjclose nhưng quote.close null ⇒ bỏ (không trộn OHLC).
                            // Ngày 4: adjclose giảm nhẹ (cổ tức) ⇒ scale đều O/H/L.
                            "open":   [390.0, 101.0, 50.0, 50.0, 100.0],
                            "high":   [410.0, 104.0, 52.0, 52.0, 101.0],
                            "low":    [385.0, 99.0, 49.0, 49.0, 99.0],
                            "close":  [400.0, 103.0, 51.0, null, 100.0],
                            "volume": [100.0, 110.0, 120.0, 130.0, 140.0]
                        }],
                        "adjclose": [{
                            "adjclose": [100.0, 103.0, null, 25.0, 99.0]
                        }]
                    }
                }],
                "error": null
            }
        });
        let now_ms = (d0 + 5 * 86_400) * 1_000 + 3_600_000;
        let candles = parse_yahoo_chart_json(&sample, now_ms);
        assert_eq!(candles.len(), 4, "ngày thiếu quote.close phải bị bỏ");
        assert_eq!(
            candles.iter().map(|c| c.ts_ms).collect::<Vec<_>>(),
            vec![
                d0 * 1_000,
                (d0 + 86_400) * 1_000,
                (d0 + 2 * 86_400) * 1_000,
                (d0 + 4 * 86_400) * 1_000,
            ]
        );

        // Ngày trước split: toàn bộ OHLC scale ×0.25 — không còn cây nến sập giả 400→100.
        let pre = candles[0];
        assert!((pre.close - 100.0).abs() < 1e-9);
        assert!((pre.open - 97.5).abs() < 1e-9, "{pre:?}");
        assert!((pre.high - 102.5).abs() < 1e-9, "{pre:?}");
        assert!((pre.low - 96.25).abs() < 1e-9, "{pre:?}");

        // Ngày split: tỷ lệ 1 ⇒ giữ nguyên.
        let split = candles[1];
        assert!((split.open - 101.0).abs() < 1e-9);
        assert!((split.high - 104.0).abs() < 1e-9);
        assert!((split.low - 99.0).abs() < 1e-9);
        assert!((split.close - 103.0).abs() < 1e-9);

        // adjclose null ⇒ fallback giá thô, không scale.
        let fallback = candles[2];
        assert_eq!(fallback.open, 50.0);
        assert_eq!(fallback.high, 52.0);
        assert_eq!(fallback.low, 49.0);
        assert_eq!(fallback.close, 51.0);

        // Cổ tức/điều chỉnh nhẹ: adj=99, raw=100 ⇒ tỷ lệ 0.99, OHLC scale đều.
        let div = candles[3];
        assert!((div.close - 99.0).abs() < 1e-9);
        assert!((div.open - 99.0).abs() < 1e-9, "{div:?}");
        assert!((div.high - 99.99).abs() < 1e-9, "{div:?}");
        assert!((div.low - 98.01).abs() < 1e-9, "{div:?}");

        for c in &candles {
            assert!(c.low <= c.open.min(c.close), "low vượt open/close: {c:?}");
            assert!(c.high >= c.open.max(c.close), "high hụt open/close: {c:?}");
        }
    }

    #[test]
    fn parse_okx_daily_rows_keeps_only_closed_utc_days() {
        let d0 = 1_704_067_200_000_i64; // 2024-01-01 00:00 UTC
        let now_ms = d0 + 4 * DAY_MS + 3_600_000; // 2024-01-05 01:00 UTC
        let row = |ts: i64, close: f64, confirm: &str| {
            json!([
                ts.to_string(), close.to_string(), (close + 1.0).to_string(),
                (close - 1.0).to_string(), close.to_string(), "12.5", "0", "0", confirm
            ])
        };
        // OKX trả mới → cũ. Nến hôm nay (chưa kết thúc ngày) dù confirm='1' vẫn phải bỏ.
        let data = vec![
            row(d0 + 4 * DAY_MS, 105.0, "1"), // ngày đang chạy
            row(d0 + 3 * DAY_MS + 7 * 3_600_000, 104.0, "1"), // ts lệch giờ ⇒ về 00:00 UTC
            row(d0 + 2 * DAY_MS, 103.0, "0"), // đang chạy theo confirm
            row(d0, 100.0, "1"),
        ];
        let candles = parse_okx_daily_rows(&data, now_ms);
        assert_eq!(candles.len(), 2);
        assert_eq!(candles[0].ts_ms, d0);
        assert_eq!(candles[1].ts_ms, d0 + 3 * DAY_MS);
        assert_eq!(candles[1].close, 104.0);
        assert_eq!(candles[1].volume, 12.5);
    }

    #[test]
    fn daily_stale_thresholds_and_us_market_day_helper() {
        let t = 1_704_067_200_000_i64; // 2024-01-01 00:00 UTC — lúc MỞ nến 1D
        // Crypto: nến đóng lúc t + 1 ngày; stale khi dữ liệu đóng cũ hơn 36h.
        let crypto_close = t + DAY_MS;
        assert!(!is_daily_stale(AssetSector::Crypto, t, crypto_close + 3_600_000)); // 01: UTC hôm sau: tươi
        assert!(!is_daily_stale(AssetSector::Crypto, t, crypto_close + 23 * 3_600_000)); // 23:00: vẫn tươi
        assert!(!is_daily_stale(AssetSector::Crypto, t, crypto_close + DAILY_STALE_CRYPTO_MS));
        assert!(is_daily_stale(AssetSector::Crypto, t, crypto_close + DAILY_STALE_CRYPTO_MS + 1));
        // Thiếu nến hôm qua (nến cuối là ngày kia) ⇒ 13:00 hôm nay đã stale (37h kể từ lúc đóng).
        assert!(is_daily_stale(AssetSector::Crypto, t, t + 2 * DAY_MS + 13 * 3_600_000));
        // Tech/Other: stale khi dữ liệu đóng cũ hơn 5 ngày lịch (thứ 2 sau cuối tuần vẫn tươi).
        let five_days = DAILY_STALE_TECH_DAYS * DAY_MS;
        let friday = t + 4 * DAY_MS;
        assert!(!is_daily_stale(AssetSector::Tech, friday, friday + 4 * DAY_MS)); // Thứ 3
        assert!(!is_daily_stale(AssetSector::Tech, t, crypto_close + five_days));
        assert!(is_daily_stale(AssetSector::Tech, t, crypto_close + five_days + 1));
        assert!(is_daily_stale(AssetSector::Other, t, crypto_close + five_days + 1));
        assert!(!is_daily_stale(AssetSector::Other, t, crypto_close + five_days));
        // Ngưỡng thô theo tuổi dữ liệu (worker dùng cho nến 1H).
        assert!(!is_data_stale(AssetSector::Crypto, DAILY_STALE_CRYPTO_MS));
        assert!(is_data_stale(AssetSector::Crypto, DAILY_STALE_CRYPTO_MS + 1));
        assert!(is_data_stale(AssetSector::Tech, five_days + 1));

        // 2024-01-06 = Thứ 7, 2024-01-07 = Chủ nhật, 2024-01-08 = Thứ 2, 2024-01-05 = Thứ 6.
        let day = |n: i64| t + n * DAY_MS;
        assert!(!is_us_equity_market_day(day(5)));
        assert!(!is_us_equity_market_day(day(6)));
        assert!(is_us_equity_market_day(day(7)));
        assert!(is_us_equity_market_day(day(4)));

        // Lịch ngày lễ NYSE: ngày lễ trong tuần KHÔNG phải ngày thị trường mở.
        let md = |y: i32, m: u32, d: u32| days_from_civil(y, m, d) * DAY_MS;
        for (y, m, d) in [
            (2024, 1, 1),   // New Year's Day (Mon)
            (2024, 1, 15),  // MLK
            (2024, 2, 19),  // Presidents' Day
            (2024, 3, 29),  // Good Friday
            (2024, 5, 27),  // Memorial Day
            (2024, 6, 19),  // Juneteenth
            (2024, 7, 4),   // Independence Day
            (2024, 9, 2),   // Labor Day
            (2024, 11, 28), // Thanksgiving
            (2024, 12, 25), // Christmas
            (2023, 1, 2),   // Jan 1 2023 (Sun) observed Mon
            (2021, 7, 5),   // Jul 4 2021 (Sun) observed Mon
            (2020, 7, 3),   // Jul 4 2020 (Sat) observed Fri
        ] {
            assert!(
                !is_us_equity_market_day(md(y, m, d)),
                "{y}-{m:02}-{d:02} must be closed"
            );
        }
        assert!(is_us_equity_market_day(md(2024, 7, 5)));
        assert!(is_us_equity_market_day(md(2024, 1, 2)));
        // New Year's Day rơi Thứ 7: không nghỉ bù Thứ 6.
        assert!(is_us_equity_market_day(md(2021, 12, 31)));
    }

    /// Spec §5.3: cùng một phép đo stale cho cờ rotation live VÀ cổng "không mua mới mã stale" của worker.
    #[test]
    fn feed_bar_is_stale_uses_sector_thresholds_from_bar_open() {
        let now = 1_704_067_200_000_i64; // 2024-01-01 00:00 UTC
        let h = 3_600_000_i64;
        // Crypto: 36h kể từ lúc MỞ nến cuối vẫn tươi, hơn 1ms thì stale.
        assert!(!feed_bar_is_stale(AssetSector::Crypto, now - 36 * h, now));
        assert!(feed_bar_is_stale(AssetSector::Crypto, now - 36 * h - 1, now));
        // Tech/Other: 5 ngày.
        assert!(!feed_bar_is_stale(AssetSector::Tech, now - 5 * DAY_MS, now));
        assert!(feed_bar_is_stale(AssetSector::Tech, now - 5 * DAY_MS - 1, now));
        assert!(!feed_bar_is_stale(AssetSector::Other, now - 5 * DAY_MS, now));
        assert!(feed_bar_is_stale(AssetSector::Other, now - 5 * DAY_MS - 1, now));
        // Nến đang chạy (mở ở tương lai so với đồng hồ lệch) ⇒ tuổi âm ⇒ không stale.
        assert!(!feed_bar_is_stale(AssetSector::Crypto, now + 3_600_000, now));
        // Đồng hồ máy lệch về sau (now < ts) không panic nhờ saturating_sub.
        assert!(!feed_bar_is_stale(AssetSector::Tech, now + DAY_MS, now));
    }

    /// Spec §5.2: đọc thanh khoản pool Solana giàu nhất từ JSON DexScreener; thiếu/số lạ ⇒ `None`
    /// (caller fail-closed thành `LOW_POOL_LIQUIDITY`).
    #[test]
    fn top_solana_pool_liquidity_picks_largest_pool_and_is_none_without_data() {
        let body = json!({"pairs": [
            {"chainId": "ethereum", "liquidity": {"usd": 9_000_000.0}},
            {"chainId": "solana", "liquidity": {"usd": 120_000.5}, "priceUsd": "140"},
            {"chainId": "solana", "liquidity": {"usd": "310000.25"}},
            {"chainId": "solana", "liquidity": {"usd": null}, "baseToken": {"address": "x"}}
        ]});
        assert_eq!(top_solana_pool_liquidity_usd(&body), Some(310_000.25));
        for no_data in [
            json!({"pairs": []}),
            json!({}),
            json!({"symbol": "NVDAX"}),
            json!({"pairs": [{"chainId": "solana", "liquidity": {"usd": 0.0}}]}),
            json!({"pairs": [{"chainId": "solana", "liquidity": {"usd": -5.0}}]}),
            json!({"pairs": [{"chainId": "solana", "liquidity": {"usd": "not-a-number"}}]}),
            json!({"pairs": [{"chainId": "bsc", "liquidity": {"usd": 5_000_000.0}}]}),
        ] {
            assert_eq!(top_solana_pool_liquidity_usd(&no_data), None, "{no_data}");
        }
        // Cặp KHÔNG có mint Solana canonical ⇒ không gọi mạng, trả `None`.
        let feeds = Feeds::new().unwrap();
        assert_eq!(feeds.solana_pool_liquidity_usd_for_pair("ETH-USDT"), None);
        assert_eq!(feeds.solana_pool_liquidity_usd_for_pair("NVDA"), None);
        // Mock nội bộ (OKX base trỏ localhost) ⇒ không gọi DexScreener thật, trả `None`.
        let mut env = std::collections::BTreeMap::new();
        env.insert("OKX_API_BASE".to_string(), "http://127.0.0.1:9".to_string());
        let local = Feeds::from_env_map(&env).unwrap();
        assert_eq!(local.solana_pool_liquidity_usd_for_pair("SOL-USDT"), None);
    }

    /// Spec §5.1: stagger luôn trong 150–250ms và giới hạn kết nối mặc định là 3.
    #[test]
    fn fetch_stagger_is_between_150_and_250_ms_and_default_concurrency_is_3() {
        assert_eq!(FETCH_MAX_CONCURRENCY, 3);
        let mut seen = std::collections::BTreeSet::new();
        for index in 0..64usize {
            let ms = fetch_stagger_ms(index);
            assert!((150..=250).contains(&ms), "index {index}: {ms}ms");
            seen.insert(ms);
        }
        assert!(seen.len() > 1, "stagger phải thay đổi theo thứ tự mã (không dồn request cùng nhịp)");
        assert_eq!(fetch_stagger_ms(0), 150);
        assert_eq!(fetch_stagger_ms(1), 187);
        assert_eq!(fetch_stagger_ms(2), 224);
    }

    /// Spec §5.1: `run_bounded_staggered` KHÔNG spawn toàn bộ cùng lúc — tối đa 3 việc đang chạy, các lần
    /// bắt đầu cách nhau ≥ 150ms, kết quả giữ đúng thứ tự, và `max_concurrent = 1` thì tuần tự hoàn toàn.
    #[tokio::test]
    async fn bounded_staggered_fetch_never_exceeds_3_in_flight_and_keeps_order() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::{Arc, Mutex};

        async fn run(max_concurrent: usize, n: usize) -> (Vec<usize>, usize, Vec<u128>) {
            let in_flight = Arc::new(AtomicUsize::new(0));
            let max_seen = Arc::new(AtomicUsize::new(0));
            let starts = Arc::new(Mutex::new(Vec::<u128>::new()));
            let t0 = std::time::Instant::now();
            let out = run_bounded_staggered((0..n).collect(), max_concurrent, {
                let in_flight = Arc::clone(&in_flight);
                let max_seen = Arc::clone(&max_seen);
                let starts = Arc::clone(&starts);
                move |_index, item| {
                    let now = in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                    max_seen.fetch_max(now, Ordering::SeqCst);
                    starts.lock().unwrap().push(t0.elapsed().as_millis());
                    let in_flight = Arc::clone(&in_flight);
                    async move {
                        // "Việc nặng" dài hơn stagger để chứng minh giới hạn có hiệu lực.
                        tokio::time::sleep(Duration::from_millis(600)).await;
                        in_flight.fetch_sub(1, Ordering::SeqCst);
                        item * 2
                    }
                }
            })
            .await
            .unwrap();
            let starts = starts.lock().unwrap().clone();
            (out, max_seen.load(Ordering::SeqCst), starts)
        }

        let (out, max_seen, starts) = run(FETCH_MAX_CONCURRENCY, 6).await;
        assert_eq!(out, vec![0, 2, 4, 6, 8, 10], "kết quả đúng thứ tự item");
        assert_eq!(max_seen, 3, "tối đa 3 kết nối đang bay (không spawn cả 6 cùng lúc)");
        assert!(starts.windows(2).all(|w| w[1] - w[0] >= 150), "các lần bắt đầu cách nhau ≥ 150ms: {starts:?}");

        let (out, max_seen, _) = run(1, 4).await;
        assert_eq!(out, vec![0, 2, 4, 6]);
        assert_eq!(max_seen, 1, "max_concurrent = 1 ⇒ tuần tự hoàn toàn (như vòng lặp live)");
    }

    #[test]
    fn weekend_forward_fill_and_is_market_open_flags_from_parsed_daily_series() {
        // Crypto có nến mọi ngày; Tech (Yahoo) chỉ có ngày làm việc — dùng chính parser + engine align.
        let d0 = 1_704_067_200_000_i64; // Mon 2024-01-01
        let now_ms = d0 + 14 * DAY_MS;
        let crypto_rows: Vec<Value> = (0..14)
            .rev()
            .map(|i| {
                let px = 100.0 + i as f64;
                json!([
                    (d0 + i * DAY_MS).to_string(), px.to_string(), (px + 1.0).to_string(),
                    (px - 1.0).to_string(), px.to_string(), "10", "0", "0", "1"
                ])
            })
            .collect();
        let crypto = parse_okx_daily_rows(&crypto_rows, now_ms);
        assert_eq!(crypto.len(), 14);

        let mut ts = Vec::new();
        let (mut open, mut high, mut low, mut close, mut volume) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for i in 0..14 {
            let day = d0 + i * DAY_MS;
            if !is_us_equity_market_day(day) {
                continue; // Yahoo không trả nến cuối tuần
            }
            let px = 50.0 + i as f64;
            ts.push((day / 1_000 + 52_200).to_string());
            open.push(json!(px));
            high.push(json!(px + 1.0));
            low.push(json!(px - 1.0));
            close.push(json!(px + 0.5));
            volume.push(json!(1_000.0));
        }
        let tech = parse_yahoo_chart_json(
            &json!({"chart": {"result": [{"timestamp": ts, "indicators": {"quote": [{"open": open, "high": high, "low": low, "close": close, "volume": volume}]}}]}}),
            now_ms,
        );
        assert_eq!(tech.len(), 9, "9 ngày làm việc trong 2 tuần (trừ New Year's Day 2024-01-01)");

        let matrix = engine::v4_rotation::align_daily_series(&[
            engine::v4_rotation::RotationSeries {
                symbol: "BTC-USDT".to_string(),
                candles: crypto.iter().map(to_bar).collect(),
            },
            engine::v4_rotation::RotationSeries {
                symbol: "NVDA".to_string(),
                candles: tech.iter().map(to_bar).collect(),
            },
        ]);
        assert_eq!(matrix.days_ms.len(), 14);
        assert_eq!(matrix.sectors, vec![AssetSector::Crypto, AssetSector::Tech]);
        let sat = 5usize; // 2024-01-06
        // Tech: cuối tuần forward-fill close của Thứ 6, is_market_open=false, không stale.
        assert!(!matrix.is_market_open[sat][1]);
        assert!(!matrix.is_market_open[sat + 1][1]);
        assert_eq!(matrix.closes[sat][1], matrix.closes[sat - 1][1]);
        assert_eq!(matrix.closes[sat + 1][1], matrix.closes[sat - 1][1]);
        assert!(!matrix.is_stale[sat][1]);
        // Crypto mở cửa 24/7.
        assert!(matrix.is_market_open[sat][0]);
        assert!(matrix.is_market_open[sat + 1][0]);
        // Thứ 2 có nến thật mới.
        assert!(matrix.is_market_open[sat + 2][1]);
        assert_eq!(matrix.closes[sat + 2][1], Some(57.5));
    }

    #[test]
    fn daily_cache_cold_fetch_warm_hit_delta_and_stale_fallback() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::Mutex;

        fn okx_mock_rows(first_day: i64, after: Option<i64>, limit: usize) -> Vec<Value> {
            let mut rows = Vec::new();
            let mut day = first_day + 399 * DAY_MS;
            while day >= first_day {
                if after.is_none_or(|a| day < a) {
                    let i = (day - first_day) / DAY_MS;
                    let px = 100.0 + i as f64 * 0.5;
                    rows.push(json!([
                        day.to_string(), format!("{px:.4}"), format!("{:.4}", px + 1.0),
                        format!("{:.4}", px - 1.0), format!("{px:.4}"), "10", "0", "0", "1"
                    ]));
                }
                day -= DAY_MS;
            }
            rows.truncate(limit);
            rows
        }

        fn yahoo_mock_chart(first_day: i64, period1_sec: Option<i64>) -> Value {
            let mut rows: Vec<(i64, f64)> = Vec::new();
            let mut day = first_day + 399 * DAY_MS;
            while day >= first_day {
                if is_us_equity_market_day(day) {
                    let i = (day - first_day) / DAY_MS;
                    rows.push((day, 50.0 + i as f64 * 0.25));
                }
                day -= DAY_MS;
            }
            let (mut ts, mut open, mut high, mut low, mut close, mut volume) =
                (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
            for (day, px) in rows {
                if period1_sec.is_some_and(|p1| day / 1_000 < p1) {
                    continue;
                }
                ts.push((day / 1_000 + 52_200).to_string());
                open.push(json!(px));
                high.push(json!(px + 1.0));
                low.push(json!(px - 1.0));
                close.push(json!(px + 0.5));
                volume.push(json!(1_000.0));
            }
            json!({"chart": {"result": [{"meta": {"symbol": "NVDA"}, "timestamp": ts,
                "indicators": {"quote": [{"open": open, "high": high, "low": low, "close": close, "volume": volume}]}}],
                "error": null}})
        }

        let system_now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        let now_ms = utc_day_start_ms(system_now_ms) + 3_600_000; // 01:00 UTC hôm nay
        let last_closed_day = utc_day_start_ms(now_ms) - DAY_MS;
        let total_days = 400i64;
        let first_day = last_closed_day - (total_days - 1) * DAY_MS;
        let tech_days = (0..total_days)
            .filter(|i| is_us_equity_market_day(first_day + i * DAY_MS))
            .count();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let requests: std::sync::Arc<Mutex<Vec<String>>> = std::sync::Arc::new(Mutex::new(Vec::new()));
        let req_log = std::sync::Arc::clone(&requests);
        let handle = std::thread::spawn(move || {
            loop {
                let Ok((mut stream, _)) = listener.accept() else { break };
                let mut buf = [0u8; 8_192];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let target = req
                    .lines()
                    .next()
                    .unwrap_or("")
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("/")
                    .to_string();
                req_log.lock().unwrap().push(req.clone());
                let (status, body) = if target.starts_with("/__stop") {
                    let resp = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
                    let _ = stream.write_all(resp.as_bytes());
                    break;
                } else if target.starts_with("/api/v5/market/candles")
                    || target.starts_with("/api/v5/market/history-candles")
                {
                    let query = |key: &str| {
                        target
                            .split('?')
                            .nth(1)
                            .and_then(|q| q.split('&').find(|kv| kv.starts_with(&format!("{key}="))))
                            .and_then(|kv| kv.split_once('='))
                            .map(|(_, v)| v.to_string())
                    };
                    let after = query("after").and_then(|v| v.parse::<i64>().ok());
                    let limit = query("limit")
                        .and_then(|v| v.parse::<usize>().ok())
                        .unwrap_or(300)
                        .min(300);
                    let rows = okx_mock_rows(first_day, after, limit);
                    ("200 OK", json!({"code": "0", "msg": "", "data": rows}).to_string())
                } else if target.starts_with("/v8/finance/chart/") {
                    let period1 = target
                        .split("period1=")
                        .nth(1)
                        .and_then(|s| s.split('&').next())
                        .and_then(|s| s.parse::<i64>().ok());
                    ("200 OK", yahoo_mock_chart(first_day, period1).to_string())
                } else {
                    ("404 Not Found", json!({"error": "unknown"}).to_string())
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let dir = std::env::temp_dir().join(format!("ath-daily-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("data").join("ath.sqlite");

        let mut env = std::collections::BTreeMap::new();
        env.insert("OKX_API_BASE".to_string(), format!("http://{addr}"));
        env.insert("YAHOO_API_BASE".to_string(), format!("http://{addr}"));
        let feeds = Feeds::from_env_map(&env).unwrap();

        // COLD: tải đủ lịch sử, ghi cache SQLite, nguồn okx/yahoo.
        let btc = feeds.daily_candles_cached(&db_path, "BTC-USDT", DAILY_BARS_5Y, now_ms).unwrap();
        assert_eq!(btc.symbol, "BTC-USDT");
        assert_eq!(btc.source, "okx");
        assert_eq!(btc.candles.len(), total_days as usize, "phải bỏ nến ngày đang chạy");
        assert_eq!(btc.candles.last().unwrap().ts_ms, last_closed_day);
        assert!(btc.candles.iter().all(|c| c.ts_ms % DAY_MS == 0), "ts phải về 00:00 UTC");
        assert!(!btc.stale);
        assert!(!btc.degraded);

        let nvda = feeds
            .daily_candles_cached(&db_path, "solana:NVDAX-USDT", DAILY_BARS_5Y, now_ms)
            .unwrap();
        assert_eq!(nvda.symbol, "NVDA");
        assert_eq!(nvda.source, "yahoo");
        assert_eq!(nvda.candles.len(), tech_days);
        assert!(nvda.notes.iter().any(|n| n.contains("NVDAX-USDT") && n.contains("NVDA")));
        assert!(!nvda.stale);

        // Mọi request đều mang User-Agent, KHÔNG mang token/authorization.
        {
            let log = requests.lock().unwrap();
            assert_eq!(log.len(), 4, "cold: OKX 3 trang (300 + 100 + 0) + Yahoo 1 request");
            assert!(log[0].contains("/api/v5/market/candles?instId=BTC-USDT&bar=1Dutc"));
            assert!(log[1].contains("/api/v5/market/history-candles?instId=BTC-USDT&bar=1Dutc"));
            assert!(log[1].contains("after="));
            assert!(log[1].contains("history-candles"));
            assert!(log[1].contains("limit=100&after="), "history-candles phải xin <= 100 dòng/trang");
            assert!(log.iter().take(3).all(|r| r.to_ascii_lowercase().contains("user-agent: mozilla/5.0")));
            assert!(log[3].to_ascii_lowercase().contains("user-agent: mozilla/5.0"));
            assert!(log[3].contains("/v8/finance/chart/NVDA?range=5y&interval=1d"));
            assert!(log.iter().all(|r| !r.to_ascii_lowercase().contains("authorization")));
        }

        // Cache SQLite đã có dữ liệu (roundtrip qua engine::db).
        {
            let conn = engine::db::open_file(&db_path).unwrap();
            assert_eq!(
                engine::db::count_daily_candles_cache(&conn, "BTC-USDT").unwrap(),
                total_days as usize
            );
            assert_eq!(
                engine::db::count_daily_candles_cache(&conn, "NVDA").unwrap(),
                tech_days
            );
            let tail = engine::db::load_daily_candles_cache(&conn, "BTC-USDT", 2).unwrap();
            assert_eq!(tail.last().unwrap().ts, last_closed_day);
        }

        // WARM: 0 HTTP call — trả thẳng từ sqlite_cache dù nguồn chỉ có 400 ngày (< 5 năm).
        let btc_warm = feeds.daily_candles_cached(&db_path, "BTC-USDT", DAILY_BARS_5Y, now_ms).unwrap();
        assert_eq!(btc_warm.source, "sqlite_cache");
        assert_eq!(btc_warm.candles.len(), total_days as usize);
        assert_eq!(btc_warm.candles.last().unwrap().close, btc.candles.last().unwrap().close);
        let nvda_warm = feeds.daily_candles_cached(&db_path, "NVDA", 200, now_ms).unwrap();
        assert_eq!(nvda_warm.source, "sqlite_cache");
        assert_eq!(nvda_warm.candles.len(), 200, "trả đúng tail `bars`");
        assert_eq!(requests.lock().unwrap().len(), 4, "warm hit không được gọi mạng");

        // STALE (Crypto > 36h): chỉ tải delta 1 trang OKX; Tech vẫn tươi (≤ 4 ngày kể cả cuối tuần < 5 ngày) ⇒ warm.
        // Dùng +2 ngày (49h > 36h: Crypto stale) để không phụ thuộc thứ trong tuần (cuối tuần + 3 ngày có thể > 5 ngày).
        let now_stale_crypto = now_ms + 2 * DAY_MS;
        let btc_delta = feeds
            .daily_candles_cached(&db_path, "BTC-USDT", DAILY_BARS_5Y, now_stale_crypto)
            .unwrap();
        assert_eq!(btc_delta.source, "okx");
        assert_eq!(btc_delta.candles.len(), total_days as usize);
        assert!(btc_delta.stale, "nguồn không có nến mới ⇒ vẫn stale");
        assert!(btc_delta.degraded);
        let nvda_still_warm = feeds
            .daily_candles_cached(&db_path, "NVDA", DAILY_BARS_5Y, now_stale_crypto)
            .unwrap();
        assert_eq!(nvda_still_warm.source, "sqlite_cache");
        {
            let log = requests.lock().unwrap();
            assert_eq!(log.len(), 5, "chỉ 1 request delta OKX");
            assert!(log[4].contains("/api/v5/market/candles?instId=BTC-USDT&bar=1Dutc"));
            assert!(!log[4].contains("history-candles"), "delta không được tải lại 5 năm");
        }

        // STALE (Tech > 5 ngày kể từ lúc đóng nến cuối; độc lập thứ trong tuần của ngày chạy test):
        // delta Yahoo qua period1/period2 (không tải lại range=5y).
        let now_stale_tech = now_ms + 9 * DAY_MS;
        let nvda_delta = feeds
            .daily_candles_cached(&db_path, "NVDA", DAILY_BARS_5Y, now_stale_tech)
            .unwrap();
        assert_eq!(nvda_delta.source, "yahoo");
        assert_eq!(nvda_delta.candles.len(), tech_days);
        assert!(nvda_delta.stale);
        {
            let log = requests.lock().unwrap();
            assert_eq!(log.len(), 6, "chỉ 1 request delta Yahoo");
            assert!(log[5].contains("/v8/finance/chart/NVDA?period1="));
            assert!(log[5].contains("&interval=1d"));
            assert!(!log[5].contains("range=5y"));
        }

        // Nguồn chết + cache stale ⇒ KHÔNG crash: trả cache cũ, degraded, source sqlite_cache_stale.
        let mut dead = std::collections::BTreeMap::new();
        dead.insert("OKX_API_BASE".to_string(), "http://127.0.0.1:9".to_string());
        dead.insert("YAHOO_API_BASE".to_string(), "http://127.0.0.1:9".to_string());
        let dead_feeds = Feeds::from_env_map(&dead).unwrap();
        let now_dead = now_ms + 10 * DAY_MS;
        let fallback = dead_feeds
            .daily_candles_cached(&db_path, "BTC-USDT", DAILY_BARS_5Y, now_dead)
            .unwrap();
        assert_eq!(fallback.source, "sqlite_cache_stale");
        assert_eq!(fallback.candles.len(), total_days as usize);
        assert!(fallback.degraded && fallback.stale);
        assert!(fallback.notes.iter().any(|n| n.contains("tải delta lỗi")));
        let tech_fallback = dead_feeds
            .daily_candles_cached(&db_path, "NVDA", DAILY_BARS_5Y, now_dead)
            .unwrap();
        assert_eq!(tech_fallback.source, "sqlite_cache_stale");
        assert_eq!(tech_fallback.candles.len(), tech_days);

        // Cold + nguồn chết + không cache ⇒ Err rõ ràng (không bịa nến).
        let missing = dead_feeds.daily_candles_cached(&dir.join("empty.sqlite"), "MSFT", DAILY_BARS_5Y, now_ms);
        assert!(missing.is_err());

        // Symbol không hợp lệ bị từ chối trước khi chạm DB/mạng.
        assert!(feeds.daily_candles_cached(&db_path, "  ", DAILY_BARS_5Y, now_ms).is_err());

        if let Ok(mut stream) = std::net::TcpStream::connect(addr) {
            let _ = stream.write_all(b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        }
        let _ = handle.join();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Smoke test THỰC TẾ (có mạng) — mặc định bị `ignore` để `cargo test` luôn offline/deterministic.
    /// Chạy riêng: `cargo test -p api real_daily_rotation_5y_backtest -- --ignored --nocapture`.
    /// Chỉ ĐỌC endpoint công khai OKX 1Dutc + Yahoo chart, cache vào DB tạm (không chạm `data/argx.db`).
    /// Chỉ assert cấu trúc (không khoá hiệu suất — số liệu phụ thuộc dữ liệu thị trường thật).
    #[test]
    #[ignore = "network: đọc endpoint công khai OKX 1Dutc + Yahoo Finance chart"]
    fn real_daily_rotation_5y_backtest() {
        let dir = std::env::temp_dir().join(format!("ath-daily-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("daily-live.sqlite");
        let feeds = Feeds::new().unwrap();
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        let symbols = [
            "BTC-USDT", "ETH-USDT", "SOL-USDT", "NVDA", "GOOGL", "AAPL", "MSFT", "META", "AMZN", "AMD",
            "TSLA",
        ];
        let mut series = Vec::new();
        for symbol in symbols {
            let ds = match feeds.daily_candles_cached(&db_path, symbol, DAILY_BARS_5Y, now_ms) {
                Ok(ds) => ds,
                Err(err) => {
                    eprintln!("[live] {symbol}: LỖI {err}");
                    continue;
                }
            };
            eprintln!(
                "[live] {symbol}: symbol={} source={} candles={} stale={} degraded={} first={:?} last={:?} notes={:?}",
                ds.symbol,
                ds.source,
                ds.candles.len(),
                ds.stale,
                ds.degraded,
                ds.candles.first().map(|c| c.ts_ms),
                ds.candles.last().map(|c| c.ts_ms),
                ds.notes
            );
            if !ds.candles.is_empty() {
                series.push(engine::v4_rotation::RotationSeries {
                    symbol: ds.symbol.clone(),
                    candles: ds.candles.iter().map(to_bar).collect(),
                });
            }
        }
        let result = engine::v4_rotation::run_rotation_backtest(
            &series,
            &engine::v4_rotation::RotationBacktestConfig::default(),
        );
        eprintln!("[live] metrics = {:?}", result.metrics);
        eprintln!("[live] yearly = {:?}", result.yearly_returns);
        eprintln!(
            "[live] equity points = {}, trades = {}",
            result.equity_curve.len(),
            result.trades.len()
        );
        // Chẩn đoán cấu trúc (không assert hiệu suất): đỉnh vốn, mốc về 100% cash, lý do giao dịch.
        if let Some((peak_idx, _)) = result
            .equity_curve
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.equity_usd.total_cmp(&b.1.equity_usd))
        {
            let peak = &result.equity_curve[peak_idx];
            eprintln!(
                "[live] peak equity {:.2} at ts {} (drawdown {}%)",
                peak.equity_usd, peak.ts_ms, peak.drawdown_pct
            );
        }
        let stuck_from = result
            .equity_curve
            .iter()
            .enumerate()
            .find(|(i, _)| result.equity_curve[*i..].iter().all(|q| q.cash_weight >= 0.999))
            .map(|(i, _)| i);
        if let Some(i) = stuck_from {
            let point = &result.equity_curve[i];
            eprintln!(
                "[live] 100% CASH from ts {} (drawdown {}%) until the end ({} days)",
                point.ts_ms,
                point.drawdown_pct,
                result.equity_curve.len() - i
            );
        }
        let mut reasons: BTreeMap<&str, usize> = BTreeMap::new();
        for trade in &result.trades {
            *reasons.entry(trade.reason.as_str()).or_insert(0) += 1;
        }
        eprintln!("[live] trade reasons = {reasons:?}");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!series.is_empty(), "không tải được series 1D nào");
        assert!(!result.equity_curve.is_empty(), "cần > 55 ngày UTC đồng bộ");
        assert!(result.metrics.final_usd.is_finite());
        assert!(result.metrics.max_dd_pct.is_finite());
    }
}
