//! Tiến trình `api` (Axum) — P9-4: phục vụ dashboard React/Vite (tệp tĩnh) + API JSON CHỈ-ĐỌC.
//!
//! Việc của nó:
//! 1. đọc file `.env` (`ARGX_ENV_FILE`, mặc định `argx/.env` ở bố cục dev — hoặc `.env` NGAY CẠNH `.exe`
//!    trong bố cục gói phát hành P9-7) — **CHỈ ĐỌC**, không bao giờ ghi;
//! 2. kiểm LUẬT CỨNG bằng `engine::config` (MODE hợp lệ, `DASHBOARD_HOST` **phải loopback**, token bắt buộc);
//! 3. nối cổng ĐỌC chain (Alloy) + 2 feed công khai — **không ký, không phát**;
//! 4. bind **CHỈ loopback** rồi phục vụ `/health` + `/api/**` (đòi token) + `dashboard/dist/`.
//!
//! Dấu hiệu sẵn sàng cho launcher/gate: dòng `ARGX_API_OK <url>` trên **stdout** — **không kèm token**
//! (token không bao giờ được in ra, kể cả khi lỗi).
//!
//! Nợ đã ghi (không giấu): **failover giữa đường** khi RPC chết lúc đang chạy chưa có (P9-3 mới chọn
//! endpoint lúc khởi động) ⇒ cổng chain hỏng giữa đường sẽ làm các số suy từ chain thành `null` + note,
//! chứ không tự chuyển endpoint. Xem `build/p9/notes_P9-4.md` §5.

#![recursion_limit = "256"]

mod app;
mod feeds;
mod halt;
mod host;
mod ledger;
mod market;
mod offline;
mod status;
mod store;
mod telegram;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::str::FromStr;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use app::{router, ApiCache, AppState};
use engine::chain::allowlist::BroadcastAllowlist;
use engine::chain::bootstrap::{connect, EvmPorts};
use engine::chain::types::ChainReader;
use engine::config::{self, RuntimeConfig};

/// Biến môi trường trỏ tới file cấu hình — cho phép gate/launcher chạy với bản `.env` khác mà KHÔNG sửa
/// `argx/.env` (oracle).
const ENV_FILE_VAR: &str = "ARGX_ENV_FILE";
/// Biến môi trường trỏ tới thư mục build của dashboard (`dashboard/dist`) — cùng mục đích trên.
const DIST_DIR_VAR: &str = "ARGX_DIST_DIR";
/// Đường dẫn file cấu hình trong **bố cục DEV** (chạy từ gốc repo).
const DEV_ENV_PATH: &str = "argx/.env";
/// Tên file cấu hình + thư mục dashboard trong **GÓI PHÁT HÀNH** — nằm NGAY CẠNH `.exe` (P9-7).
const RELEASE_ENV_FILE: &str = ".env";
/// Thư mục con chứa tệp tĩnh của dashboard, tính từ gốc gói phát hành.
const DIST_SUBDIR: &str = "dashboard/dist";
/// Số giây tối đa cho một lần `verify_startup` (eth_chainId). Quá hạn ⇒ cổng chain bị coi là KHÔNG dùng
/// được (dashboard vẫn phải mở: mọi số suy từ chain ⇒ `null` + note, không bịa).
const VERIFY_TIMEOUT_S: u64 = 25;

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Không in bất cứ giá trị nào của `.env` (token/RPC/khoá) — chỉ thông điệp lỗi.
            eprintln!("api: TỪ CHỐI/LỖI — {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_target(false)
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .init();

    let exe_dir = exe_dir();
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let explicit_env = std::env::var("ATH_ENV_FILE")
        .or_else(|_| std::env::var(ENV_FILE_VAR))
        .ok();
    let env_path = pick_env_path(explicit_env.as_deref(), &exe_dir, &cwd);
    let text = std::fs::read_to_string(&env_path).map_err(|error| {
        format!(
            "không đọc được file cấu hình '{}': {error}",
            env_path.display()
        )
    })?;
    let config: RuntimeConfig = config::load_from_env_text(&text)?;
    let env = Arc::new(config::parse_env(&text));

    // Thư mục chứa `.env` = mốc giải đường dẫn tương đối trong `.env` (`DATA_DIR=./data` ⇒ `<base>/data`).
    let base_dir = parent_or_dot(&env_path);

    if config.private_key_present {
        tracing::warn!(
            env_file = %env_path.display(),
            "PRIVATE_KEY KHÁC RỖNG — P9 chỉ ĐỌC; không ký/không phát. Kiểm lại trước khi tính tới LIVE"
        );
    }

    // Cấu hình đã kiểm ⇒ `bind_addr()` chắc chắn là loopback (127.0.0.1 hoặc [::1]).
    let bind_addr = config.dashboard.bind_addr();
    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .map_err(|error| format!("không bind được {bind_addr} (loopback): {error}"))?;

    // --- Cổng ĐỌC chain: nối + verify trong MỘT `spawn_blocking` (Alloy tự `block_on`) --------------
    let (reader, chain_note) = match chain_reader(&config, &env, &base_dir).await {
        Ok(reader) => (reader, None),
        Err(note) => {
            tracing::warn!(note = %note, "cổng ĐỌC chain KHÔNG dùng được — dashboard vẫn mở, số suy từ chain sẽ là null + lý do");
            (
                Arc::new(crate::offline::OfflineChainReader::new(
                    "offline",
                    note.clone(),
                )) as Arc<dyn ChainReader + Send + Sync>,
                Some(note),
            )
        }
    };

    let feeds =
        Arc::new(crate::feeds::Feeds::new().map_err(|error| format!("client feed: {error}"))?);

    // Thư mục tệp tĩnh của dashboard (P9-7): gói phát hành mang `dashboard/dist` NGAY CẠNH `.exe` ⇒ ưu tiên
    // theo thứ tự "cạnh .exe" → "bố cục dev (<repo>/dashboard/dist)" → "theo cwd". Nhờ vậy bản copy sang máy
    // khác vẫn phục vụ được dashboard dù người dùng `cd` tới bất kỳ thư mục nào.
    let explicit_dist = std::env::var("ATH_DIST_DIR")
        .or_else(|_| std::env::var(DIST_DIR_VAR))
        .ok();
    let dist_dir = pick_dist_dir(
        explicit_dist.as_deref(),
        &exe_dir,
        &env_path,
        &cwd,
    );

    let initial_telegram_status = Arc::new(tokio::sync::RwLock::new(telegram::TelegramBotStatus::default()));

    let mut state = AppState {
        token: config.dashboard.token().to_string(),
        config,
        env,
        reader,
        feeds,
        base_dir: Arc::new(base_dir),
        dist_dir: Arc::new(dist_dir),
        started: Instant::now(),
        started_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            .min(i64::MAX as u128) as i64,
        chain_note,
        cache: Arc::new(ApiCache::new()),
        telegram_status: initial_telegram_status,
    };

    let active_telegram_status = crate::telegram::init_telegram_bot(&state);
    state.telegram_status = active_telegram_status;

    tracing::info!(
        host = state.config.dashboard.host(),
        port = state.config.dashboard.port(),
        mode = state.config.mode.as_str(),
        engine_version = engine::VERSION,
        dist = %state.dist_dir.display(),
        "api đã mở cổng — CHỈ loopback, token cho mọi route /api/**"
    );
    // Dấu hiệu sẵn sàng cho launcher/gate. KHÔNG kèm token.
    println!(
        "ATH_API_OK http://{bind_addr} mode={} loopback_only=true",
        state.config.mode.as_str()
    );

    axum::serve(listener, router(state))
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

/// Nối cổng đọc chain + `verify_startup` (đọc `eth_chainId`) trong `spawn_blocking`, có trần thời gian.
///
/// Trả `Err(note)` (chuỗi ĐỌC ĐƯỢC, không chứa URL/khoá) khi: allowlist hỏng, thiếu `RPC_URL_PRIMARY`,
/// kết nối/verify lỗi, hoặc quá [`VERIFY_TIMEOUT_S`].
async fn chain_reader(
    config: &RuntimeConfig,
    env: &std::collections::BTreeMap<String, String>,
    base_dir: &Path,
) -> Result<Arc<dyn ChainReader + Send + Sync>, String> {
    let allowlist_path = crate::market::allowlist_path(env, base_dir);
    let allowlist = load_allowlist(&allowlist_path)?;

    let primary = env
        .get("RPC_URL_PRIMARY")
        .map(String::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "chain_unavailable: .env không khai RPC_URL_PRIMARY".to_string())?
        .to_string();
    let fallback = env
        .get("RPC_URL_FALLBACK")
        .map(String::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);

    let cfg = config.clone();
    let work = tokio::task::spawn_blocking(
        move || -> Result<Arc<dyn ChainReader + Send + Sync>, String> {
            let ports: EvmPorts = connect(&cfg, &primary, fallback.as_deref(), allowlist)
                .map_err(|error| format!("chain_connect_failed: {error}"))?;
            ports
                .verify_startup()
                .map_err(|error| format!("chain_verify_failed: {error}"))?;
            Ok(ports.reader())
        },
    );

    match tokio::time::timeout(Duration::from_secs(VERIFY_TIMEOUT_S), work).await {
        Ok(Ok(Ok(reader))) => Ok(reader),
        Ok(Ok(Err(note))) => Err(note),
        Ok(Err(join)) => Err(format!("chain_unavailable: spawn_blocking lỗi ({join})")),
        Err(_) => Err(format!(
            "chain_unavailable: verify_startup quá {VERIFY_TIMEOUT_S}s (RPC không trả lời) — dashboard chạy ở chế độ không có chain"
        )),
    }
}

/// Đọc `allowlist.arbitrum.json` ⇒ [`BroadcastAllowlist`]. Địa chỉ KHÔNG được dán vào mã (Rule 5/§171):
/// mọi địa chỉ đến từ file allowlist, kể cả địa chỉ bị loại khỏi đích phát (E1).
pub fn load_allowlist(path: &Path) -> Result<BroadcastAllowlist, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("allowlist_unreadable: {error} ({})", path.display()))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| format!("allowlist_invalid_json: {error} ({})", path.display()))?;

    let chain_id = value
        .get("chainId")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| format!("allowlist_thieu_chainId: {}", path.display()))?;

    let mut allowed = Vec::new();
    if let Some(router) = value
        .get("routersV3")
        .and_then(|r| r.get("swapRouter02"))
        .and_then(serde_json::Value::as_str)
    {
        allowed.push(parse_address(router, "routersV3.swapRouter02")?);
    }
    if allowed.is_empty() {
        return Err(format!(
            "allowlist_khong_co_dich_phat: {}.routersV3.swapRouter02 (dưới E1 chỉ router này được phát)",
            path.display()
        ));
    }

    // Có trong file nhưng KHÔNG phải đích phát (E2): giữ riêng để phản hồi nói đúng nguyên nhân.
    let mut not_a_broadcast_target = Vec::new();
    for (label, raw) in [
        (
            "permit2",
            value.get("permit2").and_then(serde_json::Value::as_str),
        ),
        (
            "routers.2.0",
            value
                .get("routers")
                .and_then(|r| r.get("2.0"))
                .and_then(serde_json::Value::as_str),
        ),
    ] {
        if let Some(raw) = raw {
            not_a_broadcast_target.push(parse_address(raw, label)?);
        }
    }

    Ok(BroadcastAllowlist {
        chain_id,
        allowed,
        not_a_broadcast_target,
    })
}

fn parse_address(raw: &str, label: &str) -> Result<engine::Address, String> {
    engine::Address::from_str(raw.trim())
        .map_err(|error| format!("allowlist_dia_chi_sai ({label}): {error}"))
}

/// Tắt êm khi có Ctrl+C (launcher gửi tín hiệu khi người dùng bấm "Dừng bot").
async fn shutdown_signal() {
    if let Err(error) = tokio::signal::ctrl_c().await {
        tracing::warn!("không đăng ký được tín hiệu Ctrl+C: {error}");
    }
}

// ───────────────────────── P9-7: tự tìm `.env` + `dashboard/dist` khi nằm trong GÓI PHÁT HÀNH ──────────────

/// Thư mục chứa file `.exe` đang chạy (`None` ⇒ `.`). Dùng để tìm cấu hình + dashboard của gói phát hành.
fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Thư mục cha; đường dẫn không có cha (vd `.env`) ⇒ `.` (giữ nguyên hành vi cũ của `main`).
fn parent_or_dot(path: &Path) -> PathBuf {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Chọn file cấu hình. Thứ tự (P9-7 giữ nguyên bố cục dev + thêm bố cục gói phát hành):
/// 1. `ARGX_ENV_FILE` (gate/launcher chỉ định) — thắng tất cả, kể cả khi không tồn tại (lỗi phải nói đúng
///    cái người gọi đã chỉ);
/// 2. `<cwd>/argx/.env` — bố cục DEV, KHÔNG đổi hành vi cũ;
/// 3. `<thư mục .exe>/.env` — bố cục GÓI PHÁT HÀNH (`.env` cạnh `.exe`);
/// 4. không có cái nào ⇒ trả về (2) để thông điệp lỗi nói đúng thứ đang thiếu ở bố cục dev.
fn pick_env_path(explicit: Option<&str>, exe_dir: &Path, cwd: &Path) -> PathBuf {
    if let Some(raw) = explicit.map(str::trim).filter(|value| !value.is_empty()) {
        return PathBuf::from(raw);
    }
    let ath_dev = cwd.join("ath_bot/.env");
    if ath_dev.is_file() {
        return ath_dev;
    }
    let dev = cwd.join(DEV_ENV_PATH);
    if dev.is_file() {
        return dev;
    }
    let release = exe_dir.join(RELEASE_ENV_FILE);
    if release.is_file() {
        return release;
    }
    dev
}

/// Chọn thư mục tệp tĩnh của dashboard `dashboard/dist`. Thứ tự:
/// 1. `ATH_DIST_DIR` / `ARGX_DIST_DIR` (gate chỉ định);
/// 2. `<thư mục .exe>/dashboard/dist` hoặc `07_dashboard/dist` — GÓI PHÁT HÀNH;
/// 3. `<repo>/dashboard/dist` hoặc `<repo>/07_dashboard/dist` suy từ vị trí `.env` — bố cục DEV;
/// 4. `<cwd>/dashboard/dist` hoặc `<cwd>/07_dashboard/dist`;
/// 5. không có cái nào ⇒ trả về (3): `ServeDir` trả 404 và dashboard nói rõ, KHÔNG bịa thư mục.
fn pick_dist_dir(explicit: Option<&str>, exe_dir: &Path, env_path: &Path, cwd: &Path) -> PathBuf {
    if let Some(raw) = explicit.map(str::trim).filter(|value| !value.is_empty()) {
        return PathBuf::from(raw);
    }
    for sub in &[DIST_SUBDIR, "07_dashboard/dist"] {
        let beside_exe = exe_dir.join(sub);
        if beside_exe.is_dir() {
            return beside_exe;
        }
    }
    for sub in &[DIST_SUBDIR, "07_dashboard/dist"] {
        let repo_dist = parent_or_dot(&parent_or_dot(env_path)).join(sub);
        if repo_dist.is_dir() {
            return repo_dist;
        }
    }
    for sub in &[DIST_SUBDIR, "07_dashboard/dist"] {
        let cwd_dist = cwd.join(sub);
        if cwd_dist.is_dir() {
            return cwd_dist;
        }
    }
    parent_or_dot(&parent_or_dot(env_path)).join(DIST_SUBDIR)
}

#[cfg(test)]
mod tests_p9_7 {
    use super::*;

    /// Thư mục tạm riêng cho mỗi test (dọn trước khi dùng để kết quả không phụ thuộc lượt chạy trước).
    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("argx-p9-7-main-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// RĂNG: GÓI PHÁT HÀNH phải tìm ra `.env` + `dashboard/dist` nằm CẠNH `.exe` khi `cwd` là chỗ khác.
    /// Đây là mắt xích đúng của "copy sang máy khác là chạy"; đảo thứ tự ưu tiên (vd xét cwd trước) ⇒ ĐỎ.
    #[test]
    fn goi_phat_hanh_tim_thay_env_va_dist_canh_exe_du_cwd_khac() {
        let root = scratch("release");
        let exe = root.join("dist-release");
        let elsewhere = root.join("cho-khac");
        std::fs::create_dir_all(exe.join("dashboard").join("dist")).unwrap();
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::write(exe.join(".env"), "MODE=PAPER\r\n").unwrap();
        std::fs::write(
            exe.join("dashboard").join("dist").join("index.html"),
            "<html>",
        )
        .unwrap();

        assert_eq!(
            pick_env_path(None, &exe, &elsewhere),
            exe.join(".env"),
            "phải lấy `.env` cạnh `.exe` khi cwd không có `argx/.env`"
        );
        assert_eq!(
            pick_dist_dir(None, &exe, &exe.join(".env"), &elsewhere),
            exe.join("dashboard").join("dist"),
            "phải lấy `dashboard/dist` cạnh `.exe` khi cwd không có dashboard"
        );
    }

    /// RĂNG: BỐ CỤC DEV không đổi hành vi — `argx/.env` theo cwd + `<repo>/dashboard/dist` vẫn thắng, kể cả
    /// khi có thêm một `.env` cạnh `.exe` (tình huống có thật: ngồi trong repo mà bản phát hành nằm ở
    /// `target/release/`). Xét "cạnh .exe" trước "argx/.env" ⇒ ĐỎ.
    #[test]
    fn bo_cuc_dev_giu_nguyen_hanh_vi() {
        let repo = scratch("dev");
        let exe = repo.join("target").join("release");
        std::fs::create_dir_all(repo.join("argx")).unwrap();
        std::fs::create_dir_all(repo.join("dashboard").join("dist")).unwrap();
        std::fs::create_dir_all(&exe).unwrap();
        std::fs::write(repo.join("argx").join(".env"), "MODE=PAPER\r\n").unwrap();
        std::fs::write(repo.join("dashboard").join("dist").join("index.html"), "x").unwrap();
        // `.env` "lạc" cạnh `.exe`: KHÔNG được thắng `argx/.env` của repo.
        std::fs::write(exe.join(".env"), "MODE=LIVE\r\n").unwrap();

        let env_path = pick_env_path(None, &exe, &repo);
        assert_eq!(env_path, repo.join("argx").join(".env"));
        assert_eq!(
            pick_dist_dir(None, &exe, &env_path, &repo),
            repo.join("dashboard").join("dist")
        );
    }

    /// RĂNG: `ARGX_ENV_FILE`/`ARGX_DIST_DIR` phải THẮNG mọi suy đoán (gate và launcher dùng 2 biến này để
    /// chạy với cấu hình riêng mà không đụng `.env` thật).
    #[test]
    fn bien_moi_truong_chi_dinh_thang_tat_ca() {
        let root = scratch("explicit");
        let exe = root.join("exe");
        std::fs::create_dir_all(exe.join("dashboard").join("dist")).unwrap();
        std::fs::write(exe.join(".env"), "MODE=PAPER\r\n").unwrap();
        assert_eq!(
            pick_env_path(Some("  ben-ngoai.env  "), &exe, &root),
            PathBuf::from("ben-ngoai.env")
        );
        assert_eq!(
            pick_dist_dir(Some("ben-ngoai/dist"), &exe, &exe.join(".env"), &root),
            PathBuf::from("ben-ngoai/dist")
        );
        // Rỗng/toàn khoảng trắng ⇒ coi như KHÔNG chỉ định (không được trả về chuỗi rỗng).
        assert_eq!(
            pick_env_path(Some("   "), &exe, &root),
            exe.join(".env"),
            "chuỗi rỗng không phải chỉ định hợp lệ"
        );
    }

    /// RĂNG: thiếu TẤT CẢ ⇒ trả đường dẫn bố cục dev (thông điệp lỗi phải nói đúng cái đang thiếu), KHÔNG
    /// panic và KHÔNG trỏ vào một thư mục "nghe hợp lý" nhưng không có thật.
    #[test]
    fn thieu_tat_ca_thi_bao_dung_duong_dan_dev() {
        let empty = scratch("empty");
        let env_path = pick_env_path(None, &empty, &empty);
        assert_eq!(env_path, empty.join(DEV_ENV_PATH));
        assert_eq!(
            pick_dist_dir(None, &empty, &env_path, &empty),
            empty.join(DIST_SUBDIR)
        );
    }

    /// `base_dir` của gói phát hành = thư mục `.exe` (mốc cho `DATA_DIR=./data`) — không phải thư mục cha
    /// của nó (bẫy: dùng nhầm `parent()` hai lần sẽ đẩy dữ liệu ra ngoài thư mục phát hành).
    #[test]
    fn base_dir_cua_goi_phat_hanh_la_thu_muc_exe() {
        let exe = PathBuf::from("C:/x/dist-release");
        let env_path = exe.join(RELEASE_ENV_FILE);
        assert_eq!(parent_or_dot(&env_path), exe);
        assert_eq!(parent_or_dot(Path::new(".env")), PathBuf::from("."));
    }
}
