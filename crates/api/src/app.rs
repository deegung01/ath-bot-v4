//! Trạng thái + router + xác thực của crate `api` (P9-4).
//!
//! ## Luật cứng được THI HÀNH ở đây
//! - Server **chỉ bind loopback** — việc bind do `main` làm sau khi `engine::config` đã TỪ CHỐI mọi
//!   `DASHBOARD_HOST` không phải loopback (xem `config.rs`: `ALLOWED_BIND_HOSTS`).
//! - Token **chỉ** đi qua header `Authorization: Bearer <token>` (khớp `bearerFromHeader` của oracle):
//!   KHÔNG đọc `?token=`/`?auth=` ⇒ token không rơi vào URL/lịch sử/log. So sánh **hằng thời gian**.
//! - `/health` miễn token và **không** chứa thông tin nhạy cảm.
//! - Không route nào ghi DB; mọi đọc SQLite đi qua `engine::dashboard::store` (mở `READ_ONLY`).
//!
//! ## Vì sao mọi việc nặng chạy trong `spawn_blocking`
//! `engine::chain` (Alloy) và [`crate::feeds::Feeds`] là façade **ĐỒNG BỘ** (tự `block_on`). Gọi chúng
//! trực tiếp trong handler Axum (đang chạy TRONG runtime tokio) ⇒ `block_on` lồng nhau ⇒ **panic**
//! (nợ đã ghi ở `notes_P9-3.md` §5). Vì vậy mọi lời gọi chain/feed được đẩy sang `spawn_blocking`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::{
    extract::{Request, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
use tower::ServiceExt;
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;

use engine::chain::types::ChainReader;
use engine::config::{RuntimeConfig, AUTH_SCHEME};

use crate::feeds::Feeds;

/// Thân lỗi 401 dùng chung cho mọi route `/api/**` (nói RÕ token phải nằm ở header).
pub const UNAUTHORIZED_DETAIL: &str =
    "thiếu/sai token: gửi header `Authorization: Bearer <DASHBOARD_AUTH_TOKEN>` (token KHÔNG bao giờ nằm trong URL)";

/// Allowlist cặp theo mạng (khớp UI `PAIR_CATALOG` + `config/allowlist.solana.json`).
pub const SOLANA_ALLOWED_PAIRS: &[&str] = &[
    "CBBTC-USDT",
    "NVDAX-USDT",
    "SPCX-USDT",
    "ANT-USDT",
    "SOL-USDT",
    "AAPLX-USDT",
    "MSFTX-USDT",
    "TSLAX-USDT",
    "GOOGLX-USDT",
    "AMZNX-USDT",
    "METAX-USDT",
    "SPYX-USDT",
    "QQQX-USDT",
    "COINX-USDT",
    "MSTRX-USDT",
    "GLDX-USDT",
    "CRCLX-USDT",
];
pub const ARBITRUM_ALLOWED_PAIRS: &[&str] = &[
    "ETH-USDT",
    "BTC-USDT",
    "SOL-USDT",
    "ARB-USDT",
    "LINK-USDT",
];

pub fn network_is_solana(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "solana" | "sol" | "solana-mainnet"
    )
}

pub fn allowed_pairs_for_network(network: &str) -> &'static [&'static str] {
    if network_is_solana(network) {
        SOLANA_ALLOWED_PAIRS
    } else {
        ARBITRUM_ALLOWED_PAIRS
    }
}

pub fn default_pair_for_network(network: &str) -> &'static str {
    if network_is_solana(network) {
        "SOL-USDT"
    } else {
        "ETH-USDT"
    }
}

/// Chuẩn hoá chặt (uppercase, khớp đúng allowlist của mạng); cặp lạ hoặc cặp mạng khác ⇒ `Err`.
pub fn canonical_pair_for_network(network: &str, raw: &str) -> Result<&'static str, String> {
    let up = raw.trim().to_ascii_uppercase();
    let allowed = allowed_pairs_for_network(network);
    if let Some(pair) = allowed.iter().copied().find(|pair| *pair == up) {
        return Ok(pair);
    }
    let net_label = if network_is_solana(network) {
        "Solana"
    } else {
        "Arbitrum One"
    };
    Err(format!(
        "tradingPair '{}' không được phép trên mạng {} (chỉ cho phép: {})",
        raw.trim(),
        net_label,
        allowed.join(", ")
    ))
}

/// Tham số V3/V4 có thể cập nhật nóng (runtime hot-config) qua `POST /api/config/runtime`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V3RuntimeOverrides {
    pub strategy_version: String,
    pub network: String,
    pub trading_pair: String,
    pub strategy_profile: engine::v3_engine::StrategyProfile,
    pub strategy_profile_label: String,
    pub capital_mode: engine::v3_engine::CapitalMode,
    pub order_size_pct: f64,
    pub hard_sl_bps: f64,
    pub trail_activate_bps: f64,
    pub trail_distance_bps: f64,
    pub max_gas_usd: f64,
    pub target_vol_pct: f64,
    pub kelly_fraction: f64,
    pub solana_jito_enabled: bool,
}

impl V3RuntimeOverrides {
    pub fn from_env_map(env: &BTreeMap<String, String>) -> Self {
        let cfg = engine::v3_engine::V3Config::from_env(env);
        let strategy_version = env
            .get("STRATEGY_VERSION")
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| {
                if s.eq_ignore_ascii_case("V3") {
                    "V3".to_string()
                } else {
                    "V4".to_string()
                }
            })
            .unwrap_or_else(|| "V4".to_string());
        let net = engine::config::Network::parse(
            env.get("NETWORK").map(String::as_str),
            env.get("CHAIN_ID").map(String::as_str),
        );
        let net_str = net.as_str();
        let default_pair = default_pair_for_network(net_str);
        let pair_raw = env
            .get("TRADING_PAIR")
            .or_else(|| env.get("V3_TRADING_PAIR"))
            .map(String::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(default_pair);
        let canonical_pair = canonical_pair_for_network(net_str, pair_raw).unwrap_or(default_pair);
        let strategy_profile = env
            .get("STRATEGY_PROFILE")
            .or_else(|| env.get("V3_STRATEGY_PROFILE"))
            .and_then(|s| engine::v3_engine::StrategyProfile::from_str(s))
            .unwrap_or(cfg.strategy_profile);
        let profile_label = strategy_profile.as_str().to_string();
        let target_vol_pct = env
            .get("V4_TARGET_VOL_PCT")
            .and_then(|s| s.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(18.0)
            .clamp(5.0, 60.0);
        let kelly_fraction = env
            .get("V4_KELLY_FRACTION")
            .and_then(|s| s.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(0.35)
            .clamp(0.05, 1.0);
        let solana_jito_enabled = env
            .get("SOLANA_JITO_ENABLED")
            .map(|s| s.trim().eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        Self {
            strategy_version,
            network: net.as_str().to_string(),
            trading_pair: canonical_pair.to_string(),
            strategy_profile,
            strategy_profile_label: profile_label,
            capital_mode: cfg.capital_mode,
            order_size_pct: cfg.order_size_pct.clamp(0.05, 0.95),
            hard_sl_bps: cfg.hard_sl_bps.clamp(100.0, 1500.0),
            trail_activate_bps: cfg.trail_activate_bps.clamp(100.0, 2000.0),
            trail_distance_bps: cfg.trail_distance_bps.clamp(100.0, 1500.0),
            max_gas_usd: cfg.max_gas_usd_per_tx.clamp(0.005, 1.0),
            target_vol_pct,
            kelly_fraction,
            solana_jito_enabled,
        }
    }

    pub fn network_enum(&self) -> engine::config::Network {
        engine::config::Network::parse(Some(self.network.as_str()), None)
    }

    pub fn normalized_strategy_version(&self) -> &'static str {
        // Chiến lược V2/V3/V4 1H cũ đã bị xóa; runtime luôn chạy V4 rotation 1D.
        "V4"
    }

    /// Nạp từ `.env` rồi ghi đè từ bảng SQLite `runtime_config` (ưu tiên SQLite > .env > mặc định V4).
    pub fn load_with_sqlite(env: &BTreeMap<String, String>, db_path: &std::path::Path) -> Self {
        let mut base = Self::from_env_map(env);
        if !db_path.is_file() {
            return base;
        }
        let Ok(conn) = engine::db::open_file(db_path) else {
            return base;
        };
        let _ = engine::db::migrate(&conn);
        if let Ok(Some(row)) = engine::db::get_runtime_config(&conn, "runtime_overrides") {
            if let Ok(saved) = serde_json::from_str::<Self>(&row.value_json) {
                base = saved;
            }
        }
        // Also allow granular individual keys if present
        // Ép canonical V4: giá trị V2/V3 cũ trong SQLite/.env được migrate khi khởi động.
        base.strategy_version = "V4".to_string();
        base.strategy_profile = engine::v3_engine::StrategyProfile::Hybrid;
        base.strategy_profile_label = "HYBRID".to_string();
        if let Ok(Some(row)) = engine::db::get_runtime_config(&conn, "network") {
            if let Ok(v) = serde_json::from_str::<String>(&row.value_json) {
                base.network = engine::config::Network::parse(Some(&v), None)
                    .as_str()
                    .to_string();
            }
        }
        if let Ok(Some(row)) = engine::db::get_runtime_config(&conn, "trading_pair") {
            if let Ok(v) = serde_json::from_str::<String>(&row.value_json) {
                let (canonical, _, _) = crate::feeds::normalize_trading_pair(&v);
                base.trading_pair = canonical.to_string();
            }
        }
        // Fail-closed: saved state (kể cả row cũ) phải tuân allowlist của mạng; nếu lệch ⇒ về cặp mặc định.
        let net_str = base.network_enum().as_str();
        base.network = net_str.to_string();
        base.trading_pair = canonical_pair_for_network(net_str, &base.trading_pair)
            .unwrap_or_else(|_| default_pair_for_network(net_str))
            .to_string();
        base.strategy_version = "V4".to_string();
        base.strategy_profile = engine::v3_engine::StrategyProfile::Hybrid;
        base.strategy_profile_label = "HYBRID".to_string();
        base
    }

    /// Kiểm tra cặp hiện hành thuộc allowlist của mạng hiện hành (fail-closed).
    pub fn validate_trading_pair(&self) -> Result<&'static str, String> {
        canonical_pair_for_network(self.network_enum().as_str(), &self.trading_pair)
    }

    pub fn persist_to_sqlite(
        &self,
        db_path: &std::path::Path,
        now_ms: i64,
    ) -> Result<(), String> {
        self.validate_trading_pair()
            .map_err(|e| format!("RUNTIME_CONFIG_PAIR_INVALID: {e}"))?;
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("DB_DIR_CREATE: {e}"))?;
            }
        }
        let conn = engine::db::open_file(db_path).map_err(|e| format!("DB_OPEN: {e}"))?;
        engine::db::migrate(&conn).map_err(|e| format!("DB_MIGRATE: {e}"))?;
        let full_json =
            serde_json::to_string(self).map_err(|e| format!("JSON_SERIALIZE: {e}"))?;
        engine::db::set_runtime_config(&conn, "runtime_overrides", &full_json, now_ms)
            .map_err(|e| format!("DB_RUNTIME_CONFIG: {e}"))?;
        let ver_json = serde_json::to_string(self.normalized_strategy_version())
            .map_err(|e| format!("JSON_SERIALIZE: {e}"))?;
        let net_json = serde_json::to_string(self.network_enum().as_str())
            .map_err(|e| format!("JSON_SERIALIZE: {e}"))?;
        let pair_json = serde_json::to_string(&self.trading_pair)
            .map_err(|e| format!("JSON_SERIALIZE: {e}"))?;
        let _ = engine::db::set_runtime_config(&conn, "strategy_version", &ver_json, now_ms);
        let _ = engine::db::set_runtime_config(&conn, "network", &net_json, now_ms);
        let _ = engine::db::set_runtime_config(&conn, "trading_pair", &pair_json, now_ms);
        Ok(())
    }

    pub fn apply_to_v3_config(&self, cfg: &mut engine::v3_engine::V3Config) {
        cfg.strategy_profile = self.strategy_profile;
        cfg.capital_mode = self.capital_mode;
        cfg.order_size_pct = self.order_size_pct.clamp(0.05, 0.95);
        cfg.hard_sl_bps = self.hard_sl_bps.clamp(100.0, 1500.0);
        cfg.trail_activate_bps = self.trail_activate_bps.clamp(100.0, 2000.0);
        cfg.trail_distance_bps = self.trail_distance_bps.clamp(100.0, 1500.0);
        cfg.max_gas_usd_per_tx = self.max_gas_usd.clamp(0.005, 1.0);
    }
}

/// Trạng thái WFO job đang chạy hoặc mới hoàn thành gần nhất trong bộ nhớ tiến trình.
pub struct ActiveWfoJob {
    pub job_id: String,
    pub pair: String,
    pub status: String,
    pub progress_pct: Arc<std::sync::atomic::AtomicUsize>,
    pub started_ms: i64,
    pub updated_ms: i64,
    pub result: Option<Value>,
    pub error: Option<String>,
}

/// Trạng thái chia sẻ của API.
#[derive(Clone)]
pub struct AppState {
    /// Token xác thực — **không** được in ra log/payload (chỉ dùng để so sánh).
    pub token: String,
    /// Cấu hình đã kiểm (MODE + loopback + token bắt buộc).
    pub config: RuntimeConfig,
    /// Toàn bộ `key=value` thô của file `.env` (đọc QUA `engine::config::parse_env`).
    /// Vì sao cần: `RuntimeConfig` chỉ giữ phần LUẬT CỨNG; các tham số vận hành
    /// (`MIN_ORDER_USD`, `MAX_FEED_QUOTE_DEVIATION_BPS`, …) dashboard phải HIỆN ĐƯỢC đúng số của
    /// `.env` chứ không được bịa mặc định.
    pub env: Arc<BTreeMap<String, String>>,
    /// Cổng đọc chain (Alloy, CHỈ-ĐỌC) — hoặc mock khi không nối được RPC (xem `main`).
    pub reader: Arc<dyn ChainReader + Send + Sync>,
    /// Multi-RPC failover reader (nếu cấu hình ít nhất 1 RPC endpoint).
    pub failover: Option<Arc<engine::chain::FailoverChainReader>>,
    /// Client feed công khai OKX + Kraken.
    pub feeds: Arc<Feeds>,
    /// Thư mục chứa file `.env` (`argx/`) — mốc để giải đường dẫn TƯƠNG ĐỐI trong `.env`.
    pub base_dir: Arc<PathBuf>,
    /// Thư mục build của dashboard (`dashboard/dist`) do API phục vụ tĩnh.
    pub dist_dir: Arc<PathBuf>,
    pub started: Instant,
    pub started_ms: i64,
    /// Lý do cổng chain không dùng được (nếu có) — mọi số suy từ chain sẽ `null` + note này.
    pub chain_note: Option<String>,
    /// Cache TTL cho các endpoint đọc ngoài (market/status/candles) — dashboard poll nhiều lần/giây,
    /// cache cắt phần lớn lời gọi HTTP ngoài (bài học orchestrator 2026-10-22: KHÔNG spawn thread,
    /// KHÔNG đụng borrow — chỉ nhớ kết quả đã dựng trong vài giây).
    pub cache: Arc<ApiCache>,
    /// Trạng thái Telegram bot 2 chiều cục bộ (R3).
    pub telegram_status: crate::telegram::SharedTelegramStatus,
    /// Chế độ triển khai (`CLOUD_MODE=true` trên Render/Cloud vs `false` trên Local Desktop).
    pub cloud_mode: bool,
    /// Trạng thái bản quyền thương mại hiện tại.
    pub license: Arc<tokio::sync::RwLock<crate::license::LicenseInfo>>,
    /// Cấu hình V3/V4 có thể cập nhật nóng qua `GET`/`POST /api/config/runtime`.
    pub runtime_v3: Arc<tokio::sync::RwLock<V3RuntimeOverrides>>,
    /// Allowlist Arbitrum One đã nạp (nếu có).
    pub arbitrum_allowlist: Option<Arc<engine::chain::allowlist::ArbitrumAllowlistConfig>>,
    /// Allowlist Solana Mainnet đã nạp (nếu có).
    pub solana_allowlist: Option<Arc<engine::chain::allowlist::SolanaAllowlist>>,
    /// Client Solana RPC (tạo khi có endpoint hợp lệ; giữ `None` nếu lỗi cấu hình).
    pub solana_client: Option<
        Arc<engine::chain::solana::SolanaChainClient<engine::chain::solana::HttpSolanaTransport>>,
    >,
    /// Ghi chú lỗi/trạng thái khởi tạo Solana RPC (không chứa bí mật).
    pub solana_note: Option<String>,
    /// Làn nonce Arbitrum dùng chung cho LIVE worker.
    pub arbitrum_nonce_lane: Arc<std::sync::Mutex<Option<engine::chain::nonce::NonceLane>>>,
    /// Cờ khoá đơn luồng WFO (1 job tại một thời điểm — N6000 4GB RAM guard).
    pub wfo_active: Arc<std::sync::atomic::AtomicBool>,
    /// Trạng thái WFO job hiện tại.
    pub wfo_job: Arc<tokio::sync::RwLock<Option<ActiveWfoJob>>>,
    /// Đánh thức worker nền ngay khi `/api/config/runtime` đổi cấu hình.
    pub worker_wakeup: Arc<tokio::sync::Notify>,
}

/// Một slot cache: (thời điểm nạp, khoá (vd `tf/bars`), payload JSON). `tokio::sync::Mutex` để giữ
/// lock QUA `await` khi dựng lại (single-flight: 100 request song song ⇒ chỉ 1 lần build, 99 còn lại
/// chờ rồi ăn cache — chống stampede mà không spawn thread nào).
pub type CacheSlot = tokio::sync::Mutex<Option<(Instant, String, Value)>>;

/// Các slot cache của API (mỗi endpoint một slot — khoá riêng, không tranh chấp chéo).
#[derive(Debug)]
pub struct ApiCache {
    pub market: CacheSlot,
    pub status: CacheSlot,
    pub candles: CacheSlot,
    pub scanner: CacheSlot,
    pub v3_signal: CacheSlot,
    pub v4_signal: CacheSlot,
}

impl ApiCache {
    pub fn new() -> Self {
        Self {
            market: CacheSlot::default(),
            status: CacheSlot::default(),
            candles: CacheSlot::default(),
            scanner: CacheSlot::default(),
            v3_signal: CacheSlot::default(),
            v4_signal: CacheSlot::default(),
        }
    }
}

/// TTL cache đọc từ `.env` (`DASHBOARD_CACHE_TTL_MS`, ms, ≥0); thiếu/sai ⇒ 2500 ms (2,5 s —
/// khoảng giữa 2-3 s của bài học orchestrator).
fn cache_ttl(state: &AppState) -> Duration {
    let ms = state
        .env_i64("DASHBOARD_CACHE_TTL_MS")
        .filter(|ttl| *ttl >= 0)
        .unwrap_or(2_500);
    Duration::from_millis(ms as u64)
}

/// Phục vụ một endpoint ĐỌC có cache: hit ⇒ trả payload đã nhớ (gắn `servedFromCache` + `cacheAgeMs`
/// để payload trung thành nói nguồn của mình); miss ⇒ dựng lại (MỘT requester duy nhất giữ lock khi
/// build — single-flight), lỗi KHÔNG được cache (request sau tự thử lại).
pub async fn serve_cached<F, Fut>(
    state: &AppState,
    slot: &CacheSlot,
    key: String,
    build: F,
) -> Response
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<Value, Response>>,
{
    serve_cached_live(state, slot, key, build, |_| {}).await
}

/// Như [`serve_cached`], nhưng cho phép **GHI ĐÈ vài trường LIVE** lên payload trước khi trả
/// (`decorate`), trên CẢ đường cache HIT lẫn MISS.
///
/// Vì sao cần: một số trường của `/api/status` KHÔNG phải số liệu "đắt" mà là **trạng thái tức thời**
/// — `halted`/`haltFilePresent` của công tắc dừng (§L12: thả file HALT là phải có hiệu lực NGAY).
/// Nếu chúng chỉ được dựng lúc build payload thì TTL cache (`DASHBOARD_CACHE_TTL_MS`) biến `halted`
/// thành số liệu CŨ: người vận hành bấm `POST /api/halt` rồi mở dashboard lại thấy `halted=false`
/// trong 2,5 s — đúng loại mâu thuẫn "hai câu trả lời cho cùng một khái niệm" mà crate này cấm.
///
/// Payload ĐÃ CACHE vẫn là bản CHƯA trang trí ⇒ mỗi request tự áp lại trạng thái LIVE của chính nó,
/// không có cửa sổ nào trả trạng thái cũ.
pub async fn serve_cached_live<F, Fut, D>(
    state: &AppState,
    slot: &CacheSlot,
    key: String,
    build: F,
    decorate: D,
) -> Response
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<Value, Response>>,
    D: FnOnce(&mut Value),
{
    let ttl = cache_ttl(state);
    let mut guard = slot.lock().await;
    if let Some((at, cached_key, value)) = guard.as_ref() {
        if *cached_key == key && at.elapsed() < ttl {
            let mut hit = value.clone();
            if let Some(object) = hit.as_object_mut() {
                object.insert("servedFromCache".to_string(), Value::Bool(true));
                object.insert(
                    "cacheAgeMs".to_string(),
                    json!(at.elapsed().as_millis().min(i64::MAX as u128) as i64),
                );
            }
            decorate(&mut hit);
            return ok_json(hit);
        }
    }
    match build().await {
        Ok(value) => {
            *guard = Some((Instant::now(), key, value.clone()));
            let mut fresh = value;
            decorate(&mut fresh);
            ok_json(fresh)
        }
        Err(response) => response,
    }
}

impl AppState {
    /// Đồng hồ của MÁY NÀY (ms) — mọi `generatedAtMs`/`ageMs` trong payload dùng đúng thời điểm này.
    pub fn now_ms(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            .min(i64::MAX as u128) as i64
    }

    /// Số ms kể từ lúc dựng state (`/health`).
    pub fn uptime_ms(&self) -> i64 {
        self.started.elapsed().as_millis().min(i64::MAX as u128) as i64
    }

    /// Giá trị thô của `.env` (đã cắt comment cuối dòng ở `parse_env`), `None` khi không khai.
    pub fn env_str(&self, key: &str) -> Option<&str> {
        self.env
            .get(key)
            .map(String::as_str)
            .map(str::trim)
            .filter(|v| !v.is_empty())
    }

    /// Số nguyên từ `.env`; khai sai định dạng ⇒ `None` (KHÔNG đoán).
    pub fn env_i64(&self, key: &str) -> Option<i64> {
        self.env_str(key).and_then(|v| v.trim().parse::<i64>().ok())
    }

    /// Số thực từ `.env`; khai sai định dạng ⇒ `None`.
    pub fn env_f64(&self, key: &str) -> Option<f64> {
        self.env_str(key).and_then(|v| v.trim().parse::<f64>().ok())
    }

    /// Thư mục dữ liệu (`DATA_DIR`) — đường dẫn tương đối tính từ `base_dir` (`argx/`).
    pub fn data_dir(&self) -> PathBuf {
        resolve_dir(self.env_str("DATA_DIR"), &self.base_dir, "data")
    }

    /// File SQLite của bot (`<DATA_DIR>/argx.db`).
    pub fn db_path(&self) -> PathBuf {
        self.data_dir().join("argx.db")
    }

    /// Báo cáo lượt chạy (`<DATA_DIR>/paper-summary.json`).
    pub fn report_path(&self) -> PathBuf {
        self.data_dir().join("paper-summary.json")
    }

    /// File heartbeat (`HEARTBEAT_FILE`, mặc định `<DATA_DIR>/heartbeat.json`).
    pub fn heartbeat_file(&self) -> PathBuf {
        match self.env_str("HEARTBEAT_FILE") {
            Some(raw) => resolve_dir(Some(raw), &self.base_dir, "data/heartbeat.json"),
            None => self.data_dir().join("heartbeat.json"),
        }
    }

    /// Đường dẫn file HALT của `.env`, giải theo thư mục chứa `.env` — **cùng luật của lõi**
    /// (`engine::kill_switch::resolve_halt_file`, port `load.ts:384`), KHÔNG có bản sao thứ hai ở API.
    pub fn halt_file(&self) -> PathBuf {
        engine::kill_switch::resolve_halt_file(self.env_str("HALT_FILE"), &self.base_dir)
    }

    /// Công tắc dừng (§L12) của LƯỢT ĐỌC NÀY: cờ `.env` + file HALT (dò LIVE).
    ///
    /// Cờ `.env` lấy từ [`RuntimeConfig::kill_switch`] — đã parse **STRICT** lúc nạp cấu hình
    /// (`engine::kill_switch::parse_kill_switch`), nên ở đây không còn đường nào cho `KILL_SWITCH=1`
    /// lọt qua dưới dạng "truthy"; parse lại lần nữa chỉ tạo thêm một nhánh lỗi vô nghĩa.
    pub fn kill_switch(&self) -> engine::kill_switch::KillSwitch {
        engine::kill_switch::KillSwitch::probe(
            self.config.kill_switch,
            self.halt_file().display().to_string(),
        )
    }
}

/// Giải một đường dẫn tương đối trong `.env` theo `base_dir`; `None`/rỗng ⇒ `<base_dir>/<fallback>`.
fn resolve_dir(raw: Option<&str>, base: &std::path::Path, fallback: &str) -> PathBuf {
    let raw = raw.unwrap_or(fallback).trim();
    let path = std::path::Path::new(raw);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

/// Router của API: `/health` (miễn token) + `/api/**` (đòi token) + tệp tĩnh dashboard ở gốc `/`.
///
/// Tầng CÔNG TẮC DỪNG (§L12/F.10, xem [`crate::halt`]) nằm ở đây — bốn route, **tất cả đều đòi token**
/// kể cả hai alias `/halt` + `/resume` đúng tên spec: một endpoint dừng KHÔNG xác thực là cửa cho bất
/// kỳ tiến trình nào trên máy chặn bot, tức biến chính cơ chế an toàn thành vũ khí.
pub fn router(state: AppState) -> Router {
    let dist = state.dist_dir.as_path().to_path_buf();
    let static_service = ServeDir::new(dist).append_index_html_on_directories(true);

    Router::new()
        .route("/health", get(crate::status::health_handler))
        .route("/api/status", get(crate::status::status_handler))
        .route("/api/market", get(crate::market::market_handler))
        .route("/api/market/scanner", get(crate::v3_live::market_scanner_handler))
        .route("/api/candles", get(crate::market::candles_handler))
        .route("/api/ledger", get(crate::ledger::ledger_handler))
        .route("/api/trades", get(crate::ledger::trades_handler))
        .route("/api/cycles", get(crate::ledger::cycles_handler))
        .route("/api/decisions", get(crate::ledger::decisions_handler))
        .route("/api/alerts", get(crate::ledger::alerts_handler))
        .route("/api/telegram/status", get(crate::telegram::telegram_status_handler))
        .route("/api/v3/signal", get(crate::v3_live::v3_signal_handler))
        .route("/api/v3/backtest", get(crate::v3_live::v3_backtest_handler))
        .route("/api/v4/signal", get(crate::v4_live::v4_signal_handler))
        .route("/api/v4/portfolio", get(crate::v4_live::v4_portfolio_handler))
        .route(
            "/api/v4/portfolio/presets",
            get(crate::v4_live::v4_portfolio_presets_handler),
        )
        .route(
            "/api/v4/portfolio/evaluate-basket",
            post(crate::v4_live::v4_portfolio_evaluate_basket_handler),
        )
        .route("/api/v4/backtest", post(crate::v4_live::v4_backtest_handler))
        .route("/api/v4/wfo", post(crate::v4_live::v4_wfo_start_handler))
        .route("/api/v4/wfo/{job_id}", get(crate::v4_live::v4_wfo_status_handler))
        .route("/api/orders", get(crate::v4_live::orders_handler))
        .route("/api/license/status", get(crate::license::license_status_handler))
        .route("/api/license/activate", post(crate::license::license_activate_handler))
        .route("/api/service/info", get(crate::license::service_info_handler))
        .route("/api/support/diagnostics", get(crate::license::support_diagnostics_handler))
        .route("/api/fleet/instances", get(crate::license::fleet_instances_handler))
        .route("/api/config/summary", get(crate::license::config_summary_handler))
        .route(
            "/api/config/runtime",
            get(crate::license::config_runtime_get_handler)
                .post(config_runtime_post_guarded),
        )
        .route("/api/execution/readiness", get(crate::v3_live::execution_readiness_handler))
        .route("/api/paper/reset", post(crate::v3_live::paper_reset_handler))
        // Công tắc dừng: `/api/halt` = GHI file HALT (POST) và XOÁ nó (DELETE); `/api/resume` = XOÁ.
        // `/halt` + `/resume` là alias ĐÚNG TÊN spec (§L12 "POST /halt") — cùng handler, cùng luật token.
        .route(
            "/api/halt",
            post(crate::halt::halt_handler).delete(crate::halt::resume_handler),
        )
        .route("/api/resume", post(crate::halt::resume_handler))
        .route("/halt", post(crate::halt::halt_handler))
        .route("/resume", post(crate::halt::resume_handler))
        .fallback(move |request: Request| {
            let service = static_service.clone();
            async move { static_or_404(service, request).await }
        })
        .layer(axum::middleware::from_fn(cloud_cors_middleware))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// `POST /api/config/runtime` — lớp chặn allowlist cặp theo mạng runtime ĐÍCH trước khi handler gốc
/// (`license::config_runtime_handler`) kịp sửa state/DB. Từ chối bằng HTTP 400 + thông điệp tiếng Việt
/// rõ ràng khi `tradingPair` không thuộc mạng (kể cả khi request đổi `network` cùng lúc hoặc chỉ đổi
/// `network` mà cặp hiện tại không hợp lệ với mạng mới).
pub async fn config_runtime_post_guarded(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(mut patch): Json<crate::license::RuntimeConfigPatch>,
) -> Response {
    if let Some(resp) = require_token(&state, &headers) {
        return resp;
    }

    let current = state.runtime_v3.read().await.clone();
    let target_net = match patch.network.as_deref() {
        Some(raw) => {
            let low = raw.trim().to_ascii_lowercase();
            if low == "solana" || low == "sol" {
                engine::config::Network::Solana
            } else if low == "arbitrum" || low == "arb" || low == "arbitrum one" {
                engine::config::Network::Arbitrum
            } else {
                return bad_request(
                    "invalid_runtime_config",
                    "network chỉ hỗ trợ arbitrum hoặc solana",
                );
            }
        }
        None => current.network_enum(),
    };
    let target_net_str = target_net.as_str();

    match patch.trading_pair.as_deref() {
        Some(raw) => match canonical_pair_for_network(target_net_str, raw) {
            Ok(canonical) => patch.trading_pair = Some(canonical.to_string()),
            Err(detail) => return bad_request("invalid_runtime_config", detail),
        },
        None => {
            if let Err(detail) = canonical_pair_for_network(target_net_str, &current.trading_pair) {
                return bad_request(
                    "invalid_runtime_config",
                    format!(
                        "Không thể chuyển mạng sang {}: {}",
                        target_net_str, detail
                    ),
                );
            }
        }
    }

    crate::license::config_runtime_handler(State(state), headers, Json(patch)).await
}

async fn cloud_cors_middleware(
    request: Request,
    next: axum::middleware::Next,
) -> Response {
    let origin = std::env::var("CORS_ALLOWED_ORIGIN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let Some(allowed_origin) = origin else {
        return next.run(request).await;
    };

    let is_preflight = request.method() == axum::http::Method::OPTIONS;
    let mut response = if is_preflight {
        StatusCode::NO_CONTENT.into_response()
    } else {
        next.run(request).await
    };

    let headers = response.headers_mut();
    if let Ok(val) = axum::http::HeaderValue::from_str(&allowed_origin) {
        headers.insert(axum::http::header::ACCESS_CONTROL_ALLOW_ORIGIN, val);
    }
    headers.insert(
        axum::http::header::ACCESS_CONTROL_ALLOW_HEADERS,
        axum::http::HeaderValue::from_static("Authorization, Content-Type"),
    );
    headers.insert(
        axum::http::header::ACCESS_CONTROL_ALLOW_METHODS,
        axum::http::HeaderValue::from_static("GET, POST, DELETE, OPTIONS"),
    );
    response
}

/// Phục vụ tệp tĩnh nếu có; còn lại trả **404 JSON** `{error, detail}` (route sai phải nói rõ, không im).
async fn static_or_404(service: ServeDir, request: Request) -> Response {
    let path = request.uri().path().to_string();
    match service.oneshot(request).await {
        Ok(response) if response.status() != StatusCode::NOT_FOUND => response.into_response(),
        _ => (
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": "not_found",
                "detail": format!(
                    "không có route/tệp `{path}` — API: /health, /api/{{status,market,candles,ledger,trades,cycles,decisions,alerts,orders,telegram/status,v4/signal,v4/portfolio,v4/backtest,config/runtime}}, \
                     POST/DELETE /api/halt, POST /api/resume, POST /halt, POST /resume"
                )
            })),
        )
            .into_response(),
    }
}

/// Kiểm token của request. `Some(response 401)` = TỪ CHỐI (kèm JSON `{error, detail}`).
pub fn require_token(state: &AppState, headers: &HeaderMap) -> Option<Response> {
    if authorized(headers, Some(state.token.as_str())) {
        return None;
    }
    Some(
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "unauthorized", "detail": UNAUTHORIZED_DETAIL })),
        )
            .into_response(),
    )
}

/// Thân lỗi 400 (tham số sai) — UI hiện chữ ngay cạnh chỗ gây lỗi.
pub fn bad_request(code: &str, detail: impl Into<String>) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "error": code, "detail": detail.into() })),
    )
        .into_response()
}

/// Thân lỗi 502 (nguồn dữ liệu hỏng) — cùng hình dạng `{error, detail}`.
pub fn bad_gateway(code: &str, detail: impl Into<String>) -> Response {
    (
        StatusCode::BAD_GATEWAY,
        Json(json!({ "error": code, "detail": detail.into() })),
    )
        .into_response()
}

/// Thân lỗi 500 (ghi/đọc trạng thái cục bộ thất bại) — cùng hình dạng `{error, detail}`.
///
/// Vì sao cần phân biệt với 502: `bad_gateway` là "nguồn NGOÀI hỏng" (RPC/feed), còn đây là "máy này
/// không ghi/xoá được file trạng thái" (`POST /api/halt` không tạo được file HALT) — người vận hành
/// phải biết công tắc CHƯA bật, chứ không được nhận 200 rồi tưởng bot đã dừng.
pub fn server_error(code: &str, detail: impl Into<String>) -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({ "error": code, "detail": detail.into() })),
    )
        .into_response()
}

/// JSON 200 (dùng chung cho mọi handler).
pub fn ok_json(value: serde_json::Value) -> Response {
    (StatusCode::OK, Json(value)).into_response()
}

/// Xác thực: CHỈ nhận token từ header, so sánh hằng-thời-gian; token cấu hình rỗng ⇒ từ chối tất.
pub fn authorized(headers: &HeaderMap, expected: Option<&str>) -> bool {
    let Some(expected) = expected.filter(|token| !token.is_empty()) else {
        return false;
    };
    let Some(raw) = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    let Some(provided) = bearer_from_header(raw) else {
        return false;
    };
    constant_time_eq(provided.as_bytes(), expected.as_bytes())
}

/// Trích token từ header `Authorization: Bearer <token>` — scheme không phân biệt hoa/thường (RFC 7235),
/// token rỗng ⇒ không hợp lệ. Khớp `bearerFromHeader` của oracle TS.
pub fn bearer_from_header(value: &str) -> Option<&str> {
    let (scheme, rest) = value.trim().split_once(char::is_whitespace)?;
    if !scheme.eq_ignore_ascii_case(AUTH_SCHEME) {
        return None;
    }
    let token = rest.trim();
    if token.is_empty() {
        None
    } else {
        Some(token)
    }
}

/// So sánh hằng-thời-gian: luôn duyệt hết `expected` ⇒ độ dài khác nhau cũng không thoát sớm.
pub fn constant_time_eq(provided: &[u8], expected: &[u8]) -> bool {
    let mut diff = provided.len() ^ expected.len();
    for (index, byte) in expected.iter().enumerate() {
        diff |= usize::from(provided.get(index).copied().unwrap_or(0) ^ byte);
    }
    diff == 0
}

/// Chạy một việc CHẶN trong `spawn_blocking`; lỗi join ⇒ `Err` có nhãn (không panic cả tiến trình).
pub async fn blocking<T, F>(label: &'static str, f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    match tokio::task::spawn_blocking(f).await {
        Ok(value) => Ok(value),
        Err(error) => Err(format!("{label}: spawn_blocking lỗi ({error})")),
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use crate::offline::OfflineChainReader;
    use engine::config::load_from_env_text;

    /// `.env` tối thiểu hợp lệ cho test — KHÔNG chứa bí mật thật.
    pub const ENV_TEXT: &str = "MODE=PAPER\r\n\
DASHBOARD_HOST=127.0.0.1          # loopback ONLY\r\n\
DASHBOARD_PORT=8787\r\n\
DASHBOARD_AUTH_TOKEN=token-test-abc123\r\n\
PRIVATE_KEY=\r\n\
RPC_URL_PRIMARY=https://arb1.arbitrum.io/rpc\r\n\
MAX_QUOTE_AGE_MS=5000\r\n\
DEFAULT_SLIPPAGE_BPS=50\r\n\
MAX_SLIPPAGE_BPS=100\r\n\
MAX_FEED_QUOTE_DEVIATION_BPS=100\r\n\
MIN_NET_PROFIT_BPS=30\r\n\
COST_SAFETY_MULT=1.5\r\n\
EXIT_COST_MARGIN_BPS=10\r\n\
SETUP_AMORTIZATION_TRADES=10\r\n\
MIN_ORDER_USD=3.00\r\n\
GAS_RESERVE_TX_COUNT=6\r\n\
GAS_RESERVE_MULTIPLIER=1.5\r\n\
MICRO_MODE_THRESHOLD_USD=25\r\n\
DATA_DIR=./data\r\n\
HEARTBEAT_FILE=./data/heartbeat.json\r\n\
HEARTBEAT_MAX_AGE_MS=90000\r\n\
WATCHDOG_ENABLED=true\r\n";

    /// State cho test HTTP: chain = OFFLINE (mọi lời gọi lỗi, KHÔNG mạng, và `Sync` thật);
    /// `base_dir` = thư mục `argx/` THẬT của dự án để test đọc được allowlist/SQLite/báo cáo thật.
    /// `Feeds` dựng được trong ngữ cảnh async vì client HTTP của nó là **lười** (xem `feeds.rs`): chỉ
    /// dựng khi thật sự gọi mạng, mà mọi lời gọi mạng đều đi qua `spawn_blocking`.
    pub fn test_state() -> AppState {
        state_with_env(ENV_TEXT)
    }

    pub fn state_with_env(env_text: &str) -> AppState {
        let config = load_from_env_text(env_text).expect("cấu hình test phải hợp lệ");
        let env = Arc::new(engine::config::parse_env(env_text));
        let license = crate::license::resolve_initial_license(&env, false);
        let runtime_v3 = V3RuntimeOverrides::from_env_map(&env);
        AppState {
            token: config.dashboard.token().to_string(),
            config,
            env,
            reader: Arc::new(OfflineChainReader::new(
                "mock-test",
                "chain: mock trong test",
            )),
            failover: None,
            feeds: Arc::new(Feeds::new().expect("client feed")),
            base_dir: Arc::new(PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../.."
            ))),
            dist_dir: Arc::new(PathBuf::from("dashboard/dist")),
            started: Instant::now(),
            started_ms: 1_000,
            chain_note: Some("chain: mock trong test".to_string()),
            cache: Arc::new(ApiCache::new()),
            telegram_status: Arc::new(tokio::sync::RwLock::new(crate::telegram::TelegramBotStatus::default())),
            cloud_mode: false,
            license: Arc::new(tokio::sync::RwLock::new(license)),
            runtime_v3: Arc::new(tokio::sync::RwLock::new(runtime_v3)),
            arbitrum_allowlist: None,
            solana_allowlist: None,
            solana_client: None,
            solana_note: Some("solana: mock trong test".to_string()),
            arbitrum_nonce_lane: Arc::new(std::sync::Mutex::new(None)),
            wfo_active: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            wfo_job: Arc::new(tokio::sync::RwLock::new(None)),
            worker_wakeup: Arc::new(tokio::sync::Notify::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::test_state;
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::Request as HttpRequest;
    use serde_json::Value;

    async fn call(router: Router, uri: &str, auth: Option<&str>) -> (StatusCode, Value) {
        let mut builder = HttpRequest::builder().uri(uri);
        if let Some(value) = auth {
            builder = builder.header(header::AUTHORIZATION, value);
        }
        let response = router
            .oneshot(builder.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 512 * 1024).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, body)
    }

    #[tokio::test]
    async fn health_mien_token_va_khong_ro_bi_mat() {
        let app = router(test_state());
        let (status, body) = call(app, "/health", None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["ok"].as_bool(), Some(true));
        assert_eq!(body["local"].as_bool(), Some(true));
        assert!(body["uptimeMs"].as_i64().is_some());
        assert!(!body.to_string().contains("token-test-abc123"));
    }

    /// RĂNG (an ninh): mọi route `/api/**` phải 401 khi thiếu token, 401 khi SAI token, 401 khi token
    /// nằm trong QUERY, và 200 khi đúng token ở header.
    #[tokio::test]
    async fn api_doi_token_va_khong_nhan_token_trong_query() {
        let state = test_state();
        let app = router(state.clone());
        let routes = [
            "/api/status",
            "/api/market",
            "/api/candles",
            "/api/ledger",
            "/api/trades",
            "/api/cycles",
            "/api/decisions",
            "/api/alerts",
        ];
        for route in routes {
            let (status, body) = call(app.clone(), route, None).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "thiếu token: {route}");
            assert_eq!(body["error"].as_str(), Some("unauthorized"));

            let (status, _) = call(app.clone(), route, Some("Bearer sai-token")).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "sai token: {route}");

            let with_query = format!("{route}?token={}", state.token);
            let (status, _) = call(app.clone(), &with_query, None).await;
            assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "token trong query phải bị bỏ qua: {route}"
            );

            let bearer = format!("Bearer {}", state.token);
            let (status, body) = call(app.clone(), route, Some(&bearer)).await;
            assert_eq!(status, StatusCode::OK, "đúng token: {route} — {body}");
        }
    }

    #[tokio::test]
    async fn route_la_tra_404_json_chu_khong_im_lang() {
        let app = router(test_state());
        let bearer = "Bearer token-test-abc123";
        let (status, body) = call(app, "/api/khong-co-route-nay", Some(bearer)).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["error"].as_str(), Some("not_found"));
    }

    async fn post_json(
        router: Router,
        uri: &str,
        auth: Option<&str>,
        body: &str,
    ) -> (StatusCode, Value) {
        let mut builder = HttpRequest::builder()
            .method("POST")
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(value) = auth {
            builder = builder.header(header::AUTHORIZATION, value);
        }
        let response = router
            .oneshot(builder.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 512 * 1024).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, body)
    }

    #[test]
    fn solana_allowlist_covers_verified_xstocks_and_arbitrum_stays_five_pairs() {
        let verified_xstocks = [
            "AAPLX-USDT",
            "MSFTX-USDT",
            "TSLAX-USDT",
            "GOOGLX-USDT",
            "AMZNX-USDT",
            "METAX-USDT",
            "SPYX-USDT",
            "QQQX-USDT",
            "COINX-USDT",
            "MSTRX-USDT",
            "GLDX-USDT",
            "CRCLX-USDT",
        ];
        let sol = allowed_pairs_for_network("solana");
        for pair in verified_xstocks {
            assert!(sol.contains(&pair), "Solana allowlist missing {pair}");
        }
        for pair in ["CBBTC-USDT", "NVDAX-USDT", "SPCX-USDT", "ANT-USDT", "SOL-USDT"] {
            assert!(sol.contains(&pair), "Solana allowlist missing existing {pair}");
        }
        assert_eq!(sol, SOLANA_ALLOWED_PAIRS);

        // Arbitrum allowlist stays at the original 5 pairs; Solana xStocks remain cross-network.
        assert_eq!(
            allowed_pairs_for_network("arbitrum"),
            &["ETH-USDT", "BTC-USDT", "SOL-USDT", "ARB-USDT", "LINK-USDT"]
        );
        for pair in verified_xstocks {
            assert!(
                canonical_pair_for_network("arbitrum", pair).is_err(),
                "{pair} must not be allowed on Arbitrum"
            );
            assert_eq!(canonical_pair_for_network("solana", pair).unwrap(), pair);
        }
    }

    #[tokio::test]
    async fn runtime_config_rejects_cross_network_and_unknown_pair_without_mutating_state_or_db() {
        let dir = std::env::temp_dir().join(format!("ath-app-pair-guard-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let env_text = format!(
            "MODE=PAPER\r\nNETWORK=Arbitrum One\r\nDASHBOARD_HOST=127.0.0.1\r\nDASHBOARD_PORT=8787\r\nDASHBOARD_AUTH_TOKEN=token-test-abc123\r\nDATA_DIR={}\r\nHALT_FILE={}\r\n",
            dir.join("data").display(),
            dir.join("data").join("HALT").display()
        );
        let state = super::test_support::state_with_env(&env_text);
        let app = router(state.clone());
        let bearer = format!("Bearer {}", state.token);

        {
            let rt = state.runtime_v3.read().await;
            assert_eq!(rt.network, "arbitrum");
            assert_eq!(rt.trading_pair, "ETH-USDT");
        }

        // Cross-network pair (Solana-only) on Arbitrum -> 400 + Vietnamese detail.
        let (status, body) = post_json(
            app.clone(),
            "/api/config/runtime",
            Some(&bearer),
            r#"{"tradingPair":"CBBTC-USDT"}"#,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["error"].as_str(), Some("invalid_runtime_config"));
        assert!(
            body["detail"]
                .as_str()
                .unwrap_or("")
                .contains("không được phép trên mạng Arbitrum One"),
            "{body}"
        );

        // Unknown / alias pair rejected (old normalize_trading_pair mapped DOGE-USDT -> ETH-USDT).
        for bad in ["DOGE-USDT", "SPCX-USDC", ""] {
            let (status, body) = post_json(
                app.clone(),
                "/api/config/runtime",
                Some(&bearer),
                &format!(r#"{{"tradingPair":"{bad}"}}"#),
            )
            .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "pair {bad:?}");
            assert_eq!(body["error"].as_str(), Some("invalid_runtime_config"));
            assert!(
                body["detail"]
                    .as_str()
                    .unwrap_or("")
                    .contains("không được phép"),
                "{bad}: {body}"
            );
        }

        // Network-only switch to Solana while current pair is ETH-USDT -> 400 (no cross-network state).
        let (status, body) = post_json(
            app.clone(),
            "/api/config/runtime",
            Some(&bearer),
            r#"{"network":"solana"}"#,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

        // State untouched and DB never written after all rejected requests.
        {
            let rt = state.runtime_v3.read().await;
            assert_eq!(rt.network, "arbitrum");
            assert_eq!(rt.trading_pair, "ETH-USDT");
        }
        assert!(
            !state.db_path().is_file(),
            "rejected hot-config must not create/modify DB"
        );

        // Valid change (network + matching pair) succeeds and persists.
        let (status, body) = post_json(
            app.clone(),
            "/api/config/runtime",
            Some(&bearer),
            r#"{"network":"solana","tradingPair":"CBBTC-USDT"}"#,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        {
            let rt = state.runtime_v3.read().await;
            assert_eq!(rt.network, "solana");
            assert_eq!(rt.trading_pair, "CBBTC-USDT");
        }

        let conn = engine::db::open_file(&state.db_path()).unwrap();
        let before = engine::db::get_runtime_config(&conn, "runtime_overrides")
            .unwrap()
            .map(|row| row.value_json);

        // Cross-network swap after hot-config persisted: Solana + ETH-USDT -> 400, DB/state unchanged.
        let (status, body) = post_json(
            app.clone(),
            "/api/config/runtime",
            Some(&bearer),
            r#"{"tradingPair":"ETH-USDT"}"#,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(
            body["detail"]
                .as_str()
                .unwrap_or("")
                .contains("không được phép trên mạng Solana"),
            "{body}"
        );
        {
            let rt = state.runtime_v3.read().await;
            assert_eq!(rt.network, "solana");
            assert_eq!(rt.trading_pair, "CBBTC-USDT");
        }
        let after = engine::db::get_runtime_config(&conn, "runtime_overrides")
            .unwrap()
            .map(|row| row.value_json);
        assert_eq!(before, after, "rejected request must not modify persisted config");

        // Valid Solana pair still accepted.
        let (status, body) = post_json(
            app.clone(),
            "/api/config/runtime",
            Some(&bearer),
            r#"{"tradingPair":"sol-usdt"}"#,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["tradingPair"], "SOL-USDT");

        // New verified xStock pair accepted via hot-config (case-insensitive canonicalization).
        let (status, body) = post_json(
            app,
            "/api/config/runtime",
            Some(&bearer),
            r#"{"tradingPair":" aaplx-usdt "}"#,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["tradingPair"], "AAPLX-USDT");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn runtime_overrides_enforce_pair_allowlist_per_network() {
        let mut env = BTreeMap::new();
        env.insert("NETWORK".to_string(), "Solana".to_string());
        env.insert("V3_TRADING_PAIR".to_string(), "ETH-USDT".to_string());
        let sol_cross = V3RuntimeOverrides::from_env_map(&env);
        assert_eq!(sol_cross.network, "solana");
        assert_eq!(sol_cross.trading_pair, "SOL-USDT");
        assert_eq!(sol_cross.validate_trading_pair().unwrap(), "SOL-USDT");

        env.insert("NETWORK".to_string(), "Arbitrum One".to_string());
        env.insert("V3_TRADING_PAIR".to_string(), "CBBTC-USDT".to_string());
        let arb_cross = V3RuntimeOverrides::from_env_map(&env);
        assert_eq!(arb_cross.network, "arbitrum");
        assert_eq!(arb_cross.trading_pair, "ETH-USDT");

        let mut ok_env = BTreeMap::new();
        ok_env.insert("NETWORK".to_string(), "Solana".to_string());
        ok_env.insert("V3_TRADING_PAIR".to_string(), " cbbtc-usdt ".to_string());
        let sol_ok = V3RuntimeOverrides::from_env_map(&ok_env);
        assert_eq!(sol_ok.trading_pair, "CBBTC-USDT");

        // persist_to_sqlite fails closed on cross-network pair.
        let dir = std::env::temp_dir().join(format!("ath-rt-persist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("argx.db");
        let mut bad = sol_ok.clone();
        bad.trading_pair = "ETH-USDT".to_string();
        let err = bad.persist_to_sqlite(&db_path, 1_000).unwrap_err();
        assert!(err.contains("RUNTIME_CONFIG_PAIR_INVALID"), "{err}");
        assert!(bad.validate_trading_pair().is_err());

        // load_with_sqlite sanitizes a stale cross-network saved override back to network default.
        let conn = engine::db::open_file(&db_path).unwrap();
        engine::db::migrate(&conn).unwrap();
        let saved_json = serde_json::to_string(&bad).unwrap();
        engine::db::set_runtime_config(&conn, "runtime_overrides", &saved_json, 1_000).unwrap();
        drop(conn);
        let loaded = V3RuntimeOverrides::load_with_sqlite(&ok_env, &db_path);
        assert_eq!(loaded.network, "solana");
        assert_eq!(loaded.trading_pair, "SOL-USDT");
        assert_eq!(loaded.validate_trading_pair().unwrap(), "SOL-USDT");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bearer_from_header_theo_dung_luat_oracle() {
        assert_eq!(bearer_from_header("Bearer abc"), Some("abc"));
        assert_eq!(bearer_from_header("  bearer   abc  "), Some("abc"));
        assert_eq!(bearer_from_header("Bearer"), None);
        assert_eq!(bearer_from_header("Bearer    "), None);
        assert_eq!(bearer_from_header("Token abc"), None);
        assert_eq!(bearer_from_header(""), None);
    }

    #[test]
    fn so_sanh_token_hang_thoi_gian() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"abcd"));
        assert!(!constant_time_eq(b"", b"a"));
        assert!(constant_time_eq(b"", b""));
    }
}
