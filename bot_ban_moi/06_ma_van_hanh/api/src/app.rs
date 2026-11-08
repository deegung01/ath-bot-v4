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
    extract::Request,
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
}

/// Một slot cache: (thời điểm nạp, khoá (vd `tf/bars`), payload JSON). `tokio::sync::Mutex` để giữ
/// lock QUA `await` khi dựng lại (single-flight: 100 request song song ⇒ chỉ 1 lần build, 99 còn lại
/// chờ rồi ăn cache — chống stampede mà không spawn thread nào).
pub type CacheSlot = tokio::sync::Mutex<Option<(Instant, String, Value)>>;

/// Ba slot cache của API (mỗi endpoint một slot — khoá riêng, không tranh chấp chéo).
#[derive(Debug)]
pub struct ApiCache {
    pub market: CacheSlot,
    pub status: CacheSlot,
    pub candles: CacheSlot,
}

impl ApiCache {
    pub fn new() -> Self {
        Self {
            market: CacheSlot::default(),
            status: CacheSlot::default(),
            candles: CacheSlot::default(),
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
        .route("/api/candles", get(crate::market::candles_handler))
        .route("/api/ledger", get(crate::ledger::ledger_handler))
        .route("/api/trades", get(crate::ledger::trades_handler))
        .route("/api/cycles", get(crate::ledger::cycles_handler))
        .route("/api/decisions", get(crate::ledger::decisions_handler))
        .route("/api/alerts", get(crate::ledger::alerts_handler))
        .route("/api/telegram/status", get(crate::telegram::telegram_status_handler))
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
        .layer(TraceLayer::new_for_http())
        .with_state(state)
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
                    "không có route/tệp `{path}` — API: /health, /api/{{status,market,candles,ledger,trades,cycles,decisions,alerts}}, \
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
        let config = load_from_env_text(ENV_TEXT).expect("cấu hình test phải hợp lệ");
        let env = Arc::new(engine::config::parse_env(ENV_TEXT));
        AppState {
            token: config.dashboard.token().to_string(),
            config,
            env,
            reader: Arc::new(OfflineChainReader::new(
                "mock-test",
                "chain: mock trong test",
            )),
            feeds: Arc::new(Feeds::new().expect("client feed")),
            base_dir: Arc::new(PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../argx"
            ))),
            dist_dir: Arc::new(PathBuf::from("dashboard/dist")),
            started: Instant::now(),
            started_ms: 1_000,
            chain_note: Some("chain: mock trong test".to_string()),
            cache: Arc::new(ApiCache::new()),
            telegram_status: Arc::new(tokio::sync::RwLock::new(crate::telegram::TelegramBotStatus::default())),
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
