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
mod auth;
mod execution;
mod feeds;
mod halt;
mod host;
mod ledger;
mod license;
mod market;
mod offline;
mod security;
mod status;
mod store;
mod supabase;
mod telegram;
mod v3_live;
mod v4_live;
mod v4_worker;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::str::FromStr;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use app::{router, ApiCache, AppState};
use engine::chain::allowlist::BroadcastAllowlist;
use engine::chain::types::ChainReader;
use engine::chain::{resolve_rpc_endpoints, FailoverChainReader, DEFAULT_RECOVERY_COOLDOWN};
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
    let cloud_mode = std::env::var("CLOUD_MODE")
        .map(|v| v.trim().eq_ignore_ascii_case("true") || v.trim() == "1")
        .unwrap_or(false);
    let env_path = pick_env_path(explicit_env.as_deref(), &exe_dir, &cwd);
    let text = if cloud_mode && !env_path.exists() {
        std::env::vars()
            .filter(|(k, v)| !k.contains('=') && !v.contains('\n') && !v.contains('\r'))
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        std::fs::read_to_string(&env_path).map_err(|error| {
            format!(
                "không đọc được file cấu hình '{}': {error}",
                env_path.display()
            )
        })?
    };
    let env_path_for_state = if cloud_mode && !env_path.exists() {
        None
    } else {
        Some(env_path.clone())
    };
    // Thư mục chứa `.env` = mốc giải đường dẫn tương đối trong `.env` (`DATA_DIR=./data` ⇒ `<base>/data`).
    let base_dir = if cloud_mode && !env_path.exists() {
        cwd.clone()
    } else {
        parent_or_dot(&env_path)
    };
    // Xác định network hiệu lực từ runtime override SQLite TRƯỚC khi áp fallback Solana (hot-switch
    // sang Solana chỉ ghi SQLite, không sửa `.env NETWORK=...`).
    let raw_env_for_override = config::parse_env(&text);
    let data_dir_early = match raw_env_for_override
        .get("DATA_DIR")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        Some(raw) if Path::new(raw).is_absolute() => PathBuf::from(raw),
        Some(raw) => base_dir.join(raw),
        None => base_dir.join("data"),
    };
    let pre_runtime_overrides = crate::app::V3RuntimeOverrides::load_with_sqlite(
        &raw_env_for_override,
        &data_dir_early.join("argx.db"),
    );
    let effective_network = pre_runtime_overrides.network_enum();
    let (config, env_map, security_status) = prepare_runtime_env(
        &text,
        cloud_mode,
        env_path_for_state.is_some(),
        Some(effective_network),
    )
    .map_err(|error| error.to_string())?;
    if !security_status.plaintext_secret_keys.is_empty() {
        tracing::warn!(
            code = engine::secret_store::PLAINTEXT_SECRET_DETECTED,
            keys = ?security_status.plaintext_secret_keys,
            "secret còn lưu plaintext trong .env — bấm 'Mã hóa secret ngay' (POST /api/security/encrypt-secrets)"
        );
    }
    if security_status.service_role_in_desktop {
        tracing::warn!(
            code = crate::security::SERVICE_ROLE_IN_DESKTOP_CODE,
            "SUPABASE_SERVICE_ROLE_KEY đang cấu hình trong chế độ desktop — rủi ro cao; dùng SUPABASE_ANON_KEY + RLS"
        );
    }
    let env = Arc::new(env_map);
    if config.mode == config::Mode::Live && !config::live_confirmed(&env) {
        // Spec rotation §5.3: LIVE chỉ có hiệu lực khi có biến xác nhận rõ ràng. Thiếu `LIVE_CONFIRM`
        // ⇒ worker KHÔNG dựng ngữ cảnh ký/phát (mọi lệnh bị `LIVE_GUARD_BLOCKED`) — nói rõ chứ không im.
        tracing::warn!(
            "MODE=LIVE nhưng LIVE_CONFIRM != CONFIRM_LIVE — chưa xác nhận Live: bot KHÔNG ký/phát lệnh nào (fail-closed)"
        );
    }

    if config.private_key_present {
        tracing::warn!(
            env_file = %env_path.display(),
            "PRIVATE_KEY/SOLANA_PRIVATE_KEY KHÁC RỖNG — API chỉ ĐỌC; không ký/không phát. Kiểm lại trước khi tính tới LIVE"
        );
    }

    // Local mặc định: bind CHỈ loopback; Cloud Edition (CLOUD_MODE=true trên Render): bind 0.0.0.0:$PORT.
    let bind_addr = if cloud_mode {
        let port = std::env::var("PORT")
            .ok()
            .and_then(|p| p.trim().parse::<u16>().ok())
            .unwrap_or(10_000);
        format!("0.0.0.0:{port}")
    } else {
        config.dashboard.bind_addr()
    };
    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .map_err(|error| format!("không bind được {bind_addr} (loopback): {error}"))?;

    // --- Cổng ĐỌC chain: nối + verify trong MỘT `spawn_blocking` (Alloy tự `block_on`) --------------
    let (reader, failover, chain_note) = match chain_reader(&config, &env, &base_dir).await {
        Ok((reader, failover)) => (reader, Some(failover), None),
        Err(note) => {
            tracing::warn!(note = %note, "cổng ĐỌC chain KHÔNG dùng được — dashboard vẫn mở, số suy từ chain sẽ là null + lý do");
            (
                Arc::new(crate::offline::OfflineChainReader::new(
                    "offline",
                    note.clone(),
                )) as Arc<dyn ChainReader + Send + Sync>,
                None,
                Some(note),
            )
        }
    };

    let feeds = Arc::new(
        crate::feeds::Feeds::from_env_map(&env).map_err(|error| format!("client feed: {error}"))?,
    );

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
    let initial_license = license::resolve_initial_license(&env, cloud_mode);
    let initial_runtime_v3 = pre_runtime_overrides;

    let arb_al_path = crate::market::allowlist_path(&env, &base_dir);
    let arbitrum_allowlist = engine::chain::allowlist::load_arbitrum_allowlist_file(&arb_al_path)
        .ok()
        .map(Arc::new);
    let sol_al_path = solana_allowlist_path(&env, &base_dir);
    let solana_allowlist = engine::chain::allowlist::load_solana_allowlist_file(&sol_al_path)
        .ok()
        .map(Arc::new);
    let (solana_client, solana_note) =
        solana_client_init_for_network(&env, Some(effective_network)).await;
    if let Some(ref sn) = solana_note {
        tracing::warn!(note = %sn, "Solana RPC chưa sẵn sàng — dashboard vẫn mở (fail-open)");
    }

    let mut state = AppState {
        token: config.dashboard.token().to_string(),
        config,
        env,
        reader,
        failover,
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
        cloud_mode,
        license: Arc::new(tokio::sync::RwLock::new(initial_license)),
        runtime_v3: Arc::new(tokio::sync::RwLock::new(initial_runtime_v3.clone())),
        arbitrum_allowlist,
        solana_allowlist,
        solana_client,
        solana_note,
        arbitrum_nonce_lane: Arc::new(std::sync::Mutex::new(None)),
        wfo_job: Arc::new(tokio::sync::RwLock::new(None)),
        worker_wakeup: Arc::new(tokio::sync::Notify::new()),
        env_path: env_path_for_state,
        security: Arc::new(std::sync::RwLock::new(security_status)),
        auth: Arc::new(std::sync::Mutex::new(crate::auth::AuthState::default())),
        mutation_rate: Arc::new(std::sync::Mutex::new(crate::app::MutationRateLimiter::default())),
        auth_exchange_rate: Arc::new(std::sync::Mutex::new(crate::app::MutationRateLimiter::default())),
    };

    let active_telegram_status = crate::telegram::init_telegram_bot(&state);
    state.telegram_status = active_telegram_status;
    crate::v4_worker::spawn_strategy_worker(state.clone());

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
    _config: &RuntimeConfig,
    env: &std::collections::BTreeMap<String, String>,
    base_dir: &Path,
) -> Result<(Arc<dyn ChainReader + Send + Sync>, Arc<FailoverChainReader>), String> {
    let allowlist_path = crate::market::allowlist_path(env, base_dir);
    let allowlist = load_allowlist(&allowlist_path)?;
    if allowlist.chain_id != engine::chain::types::CHAIN_ID_ARBITRUM {
        return Err(format!(
            "chain_unavailable: allowlist chainId={} != {}",
            allowlist.chain_id,
            engine::chain::types::CHAIN_ID_ARBITRUM
        ));
    }

    let mut effective_env = env.clone();
    for key in [
        "ARB_RPC_PRIMARY",
        "RPC_URL_PRIMARY",
        "ARB_RPC_FALLBACK_1",
        "RPC_URL_FALLBACK",
        "ARB_RPC_FALLBACK_2",
        "RPC_RECOVERY_COOLDOWN_MS",
    ] {
        let missing_or_empty = effective_env
            .get(key)
            .map(|v| v.trim().is_empty())
            .unwrap_or(true);
        if missing_or_empty {
            if let Ok(val) = std::env::var(key) {
                let trimmed = val.trim();
                if !trimmed.is_empty() {
                    effective_env.insert(key.to_string(), trimmed.to_string());
                }
            }
        }
    }

    let endpoints = resolve_rpc_endpoints(&effective_env);
    if endpoints.is_empty() {
        return Err("chain_unavailable: .env không khai ARB_RPC_PRIMARY / RPC_URL_PRIMARY".to_string());
    }

    let cooldown_ms = effective_env
        .get("RPC_RECOVERY_COOLDOWN_MS")
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(|ms| ms.max(100))
        .unwrap_or(DEFAULT_RECOVERY_COOLDOWN.as_millis() as u64);

    let chain_id = allowlist.chain_id;
    let work = tokio::task::spawn_blocking(
        move || -> Result<(Arc<dyn ChainReader + Send + Sync>, Arc<FailoverChainReader>), String> {
            let failover = Arc::new(
                FailoverChainReader::new(endpoints, chain_id, Duration::from_millis(cooldown_ms))
                    .map_err(|error| format!("chain_connect_failed: {}", error.message))?,
            );
            failover
                .verify_startup()
                .map_err(|error| format!("chain_verify_failed: {}", error.message))?;
            let reader: Arc<dyn ChainReader + Send + Sync> = failover.clone();
            Ok((reader, failover))
        },
    );

    match tokio::time::timeout(Duration::from_secs(VERIFY_TIMEOUT_S), work).await {
        Ok(Ok(Ok(pair))) => Ok(pair),
        Ok(Ok(Err(note))) => Err(note),
        Ok(Err(join)) => Err(format!("chain_unavailable: spawn_blocking lỗi ({join})")),
        Err(_) => Err(format!(
            "chain_unavailable: verify_startup quá {VERIFY_TIMEOUT_S}s (RPC không trả lời) — dashboard chạy ở chế độ không có chain"
        )),
    }
}

fn env_non_empty(env: &std::collections::BTreeMap<String, String>, key: &str) -> bool {
    env.get(key)
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
}

/// Chuẩn bị cấu hình + env map đã giải mã cho runtime:
/// - chụp cảnh báo plaintext trên env thô, giải mã `dpapi:` trong RAM (gồm token + RPC URL keys);
/// - dựng `RuntimeConfig` từ text ĐÃ giải mã để `DASHBOARD_AUTH_TOKEN` trong `config` là plaintext
///   (Bearer auth vẫn hoạt động khi `.env` lưu token dạng dpapi);
/// - với network Solana, áp fallback `SOLANA_PRIVATE_KEY` ← `PRIVATE_KEY` và
///   `SOLANA_RPC_PRIMARY`/`SOLANA_RPC_FALLBACK_1` ← `RPC_URL_*`.
fn prepare_runtime_env(
    text: &str,
    cloud_mode: bool,
    env_path_configured: bool,
    effective_network: Option<config::Network>,
) -> Result<
    (
        RuntimeConfig,
        std::collections::BTreeMap<String, String>,
        crate::security::SecurityStatus,
    ),
    String,
> {
    let raw_env_map = config::parse_env(text);
    let (mut decrypted_env_map, security_status) =
        crate::security::prepare_env(&raw_env_map, cloud_mode, env_path_configured)
            .map_err(|error| format!("env_secret_prepare_failed: {error}"))?;
    let decrypted_text = engine::secret_store::decrypt_env_text(text)
        .map_err(|error| format!("env_secret_decrypt_failed: {error}"))?;
    let mut config: RuntimeConfig =
        config::load_from_env_text(&decrypted_text).map_err(|error| error.to_string())?;
    let effective = effective_network.unwrap_or(config.network);
    if let Some(network) = effective_network {
        config.network = network;
    }
    if matches!(effective, config::Network::Solana) {
        apply_solana_env_fallbacks(&mut decrypted_env_map);
        if env_non_empty(&decrypted_env_map, "SOLANA_PRIVATE_KEY") {
            config.private_key_present = true;
        }
    }
    Ok((config, decrypted_env_map, security_status))
}

fn env_trimmed(env: &std::collections::BTreeMap<String, String>, key: &str) -> Option<String> {
    env.get(key)
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// Đồng bộ cấu hình Solana giữa launcher và backend:
/// - `SOLANA_PRIVATE_KEY` (chuẩn) fallback `PRIVATE_KEY` (legacy);
/// - `SOLANA_RPC_PRIMARY` fallback `RPC_URL_PRIMARY`;
/// - `SOLANA_RPC_FALLBACK_1` fallback `SOLANA_RPC_FALLBACK` rồi `RPC_URL_FALLBACK`.
fn apply_solana_env_fallbacks(env: &mut std::collections::BTreeMap<String, String>) {
    if !env_non_empty(env, "SOLANA_PRIVATE_KEY") {
        if let Some(key) = env_trimmed(env, "PRIVATE_KEY") {
            env.insert("SOLANA_PRIVATE_KEY".to_string(), key);
        }
    }
    if !env_non_empty(env, "SOLANA_RPC_PRIMARY") {
        if let Some(rpc) = env_trimmed(env, "RPC_URL_PRIMARY") {
            env.insert("SOLANA_RPC_PRIMARY".to_string(), rpc);
        }
    }
    if !env_non_empty(env, "SOLANA_RPC_FALLBACK_1") {
        let fallback =
            env_trimmed(env, "SOLANA_RPC_FALLBACK").or_else(|| env_trimmed(env, "RPC_URL_FALLBACK"));
        if let Some(rpc) = fallback {
            env.insert("SOLANA_RPC_FALLBACK_1".to_string(), rpc);
        }
    }
}

pub fn solana_allowlist_path(
    env: &std::collections::BTreeMap<String, String>,
    base: &Path,
) -> PathBuf {
    match env
        .get("SOLANA_ALLOWLIST_PATH")
        .map(String::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        Some(raw) => {
            let p = Path::new(raw);
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                base.join(p)
            }
        }
        None => {
            let primary = base.join("config").join("allowlist.solana.json");
            if primary.exists() {
                return primary;
            }
            let flat = base.join("allowlist.solana.json");
            if flat.exists() {
                return flat;
            }
            if let Ok(exe) = std::env::current_exe() {
                if let Some(dir) = exe.parent() {
                    let beside = dir.join("allowlist.solana.json");
                    if beside.exists() {
                        return beside;
                    }
                    let cfg_beside = dir.join("config").join("allowlist.solana.json");
                    if cfg_beside.exists() {
                        return cfg_beside;
                    }
                }
            }
            primary
        }
    }
}

#[cfg(test)]
async fn solana_client_init(
    env: &std::collections::BTreeMap<String, String>,
) -> (
    Option<
        Arc<
            engine::chain::solana::SolanaChainClient<
                engine::chain::solana::HttpSolanaTransport,
            >,
        >,
    >,
    Option<String>,
) {
    solana_client_init_for_network(env, None).await
}

async fn solana_client_init_for_network(
    env: &std::collections::BTreeMap<String, String>,
    effective_network: Option<config::Network>,
) -> (
    Option<
        Arc<
            engine::chain::solana::SolanaChainClient<
                engine::chain::solana::HttpSolanaTransport,
            >,
        >,
    >,
    Option<String>,
) {
    let mut effective_env = env.clone();
    for key in [
        "SOLANA_RPC_PRIMARY",
        "SOLANA_RPC_FALLBACK",
        "SOLANA_RPC_FALLBACK_1",
        "SOLANA_RPC_FALLBACK_2",
        "SOLANA_RPC_URL",
        "RPC_URL_PRIMARY",
        "RPC_URL_FALLBACK",
    ] {
        let missing = effective_env
            .get(key)
            .map(|v| v.trim().is_empty())
            .unwrap_or(true);
        if missing {
            if let Ok(val) = std::env::var(key) {
                let trimmed = val.trim();
                if !trimmed.is_empty() {
                    effective_env.insert(key.to_string(), trimmed.to_string());
                }
            }
        }
    }
    let env_network = effective_network.unwrap_or_else(|| {
        config::Network::parse(
            effective_env.get("NETWORK").map(String::as_str),
            effective_env.get("CHAIN_ID").map(String::as_str),
        )
    });
    if matches!(env_network, config::Network::Solana) {
        apply_solana_env_fallbacks(&mut effective_env);
    }

    let endpoints = engine::chain::solana::resolve_solana_rpc_endpoints(&effective_env);
    if endpoints.is_empty() {
        return (
            None,
            Some("solana_unavailable: .env không khai SOLANA_RPC_PRIMARY / SOLANA_RPC_URL".to_string()),
        );
    }

    let work = tokio::task::spawn_blocking(move || {
        let transport = engine::chain::solana::HttpSolanaTransport::new()
            .map_err(|e| format!("solana_transport_error: {}", e.message))?;
        let client = Arc::new(
            engine::chain::solana::SolanaChainClient::new(
                endpoints,
                transport,
            )
            .map_err(|e| format!("solana_client_error: {e}"))?,
        );
        let note = match client.get_slot() {
            Ok(_) => None,
            Err(e) => Some(format!("solana_rpc_unverified: {e}")),
        };
        Ok::<_, String>((client, note))
    });

    match tokio::time::timeout(Duration::from_secs(VERIFY_TIMEOUT_S), work).await {
        Ok(Ok(Ok((client, note)))) => (Some(client), note),
        Ok(Ok(Err(err))) => (None, Some(err)),
        Ok(Err(join)) => (None, Some(format!("solana_spawn_blocking_error: {join}"))),
        Err(_) => (
            None,
            Some(format!("solana_unavailable: verify getSlot quá {VERIFY_TIMEOUT_S}s")),
        ),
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

/// Chọn file cấu hình. Thứ tự:
/// 1. `ARGX_ENV_FILE` (gate/launcher chỉ định) — thắng tất cả, kể cả khi không tồn tại (lỗi phải nói đúng
///    cái người gọi đã chỉ);
/// 2. `<thư mục .exe>/.env` — bố cục GÓI PHÁT HÀNH (`.env` cạnh `.exe`): ưu tiên trước mọi `.env` theo cwd
///    khi tồn tại để bản release không bị lẫn với repo dev;
/// 3. `<cwd>/ath_bot/.env` — bố cục DEV (giữ nguyên hành vi cũ);
/// 4. `<cwd>/argx/.env` — bố cục DEV (giữ nguyên hành vi cũ);
/// 5. không có cái nào ⇒ trả về (4) để thông điệp lỗi nói đúng thứ đang thiếu ở bố cục dev.
fn pick_env_path(explicit: Option<&str>, exe_dir: &Path, cwd: &Path) -> PathBuf {
    if let Some(raw) = explicit.map(str::trim).filter(|value| !value.is_empty()) {
        return PathBuf::from(raw);
    }
    let release = exe_dir.join(RELEASE_ENV_FILE);
    if release.is_file() {
        return release;
    }
    let ath_dev = cwd.join("ath_bot/.env");
    if ath_dev.is_file() {
        return ath_dev;
    }
    let dev = cwd.join(DEV_ENV_PATH);
    if dev.is_file() {
        return dev;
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

    /// RĂNG: BỐ CỤC DEV không đổi hành vi — khi KHÔNG có `.env` cạnh `.exe`, `argx/.env` theo cwd +
    /// `<repo>/dashboard/dist` vẫn thắng (bản release có `.env` cạnh exe sẽ được test riêng ưu tiên
    /// trước cwd). Xét "cạnh .exe" khi không tồn tại ⇒ không được ảnh hưởng dev.
    #[test]
    fn bo_cuc_dev_giu_nguyen_hanh_vi() {
        let repo = scratch("dev");
        let exe = repo.join("target").join("release");
        std::fs::create_dir_all(repo.join("argx")).unwrap();
        std::fs::create_dir_all(repo.join("dashboard").join("dist")).unwrap();
        std::fs::create_dir_all(&exe).unwrap();
        std::fs::write(repo.join("argx").join(".env"), "MODE=PAPER\r\n").unwrap();
        std::fs::write(repo.join("dashboard").join("dist").join("index.html"), "x").unwrap();

        let env_path = pick_env_path(None, &exe, &repo);
        assert_eq!(env_path, repo.join("argx").join(".env"));
        assert_eq!(
            pick_dist_dir(None, &exe, &env_path, &repo),
            repo.join("dashboard").join("dist")
        );
    }

    /// RĂNG: khi chạy release, `<exe_dir>/.env` phải THẮNG `<cwd>/ath_bot/.env` và `<cwd>/argx/.env`.
    #[test]
    fn release_env_canh_exe_thang_cwd_ath_bot_va_argx() {
        let root = scratch("release-priority");
        let exe = root.join("release").join("ATH-Bot");
        let cwd = root.join("work");
        std::fs::create_dir_all(&exe).unwrap();
        std::fs::create_dir_all(cwd.join("ath_bot")).unwrap();
        std::fs::create_dir_all(cwd.join("argx")).unwrap();
        std::fs::write(exe.join(".env"), "MODE=PAPER\r\n").unwrap();
        std::fs::write(cwd.join("ath_bot").join(".env"), "MODE=LIVE\r\n").unwrap();
        std::fs::write(cwd.join("argx").join(".env"), "MODE=DRY_RUN\r\n").unwrap();
        assert_eq!(
            pick_env_path(None, &exe, &cwd),
            exe.join(".env"),
            "release phải ưu tiên .env cạnh exe"
        );
        // Explicit env var vẫn thắng release layout.
        assert_eq!(
            pick_env_path(Some("override.env"), &exe, &cwd),
            PathBuf::from("override.env")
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

    #[tokio::test]
    async fn chain_reader_empty_rpc_preserves_offline_and_failover_recovers_without_secret_leak() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicBool, Ordering};

        let dir = scratch("chain-failover");
        let allowlist_path = dir.join("allowlist.arbitrum.json");
        std::fs::write(
            &allowlist_path,
            r#"{"chainId":42161,"routersV3":{"swapRouter02":"0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45"}}"#,
        )
        .unwrap();

        let mut base_env = std::collections::BTreeMap::new();
        base_env.insert(
            "ALLOWLIST_PATH".to_string(),
            allowlist_path.display().to_string(),
        );
        let cfg = config::load_from_env_text(
            "MODE=PAPER\r\nDASHBOARD_HOST=127.0.0.1\r\nDASHBOARD_PORT=8787\r\nDASHBOARD_AUTH_TOKEN=tok\r\n",
        )
        .unwrap();

        // 1) Empty RPC endpoints -> Err (main falls back to OfflineChainReader)
        let Err(offline_err) = chain_reader(&cfg, &base_env, &dir).await else {
            panic!("expected Err for empty RPC endpoints");
        };
        assert!(offline_err.contains("chain_unavailable"), "{offline_err}");

        // 2) Mock RPC primary + fallback_1 with secret query/path
        let p_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let f_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let p_addr = p_listener.local_addr().unwrap();
        let f_addr = f_listener.local_addr().unwrap();
        let primary_429 = Arc::new(AtomicBool::new(false));
        let p_flag = Arc::clone(&primary_429);

        let spawn_rpc = |listener: TcpListener, flag: Option<Arc<AtomicBool>>| {
            std::thread::spawn(move || loop {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    continue;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                if first_line.contains("/__stop") {
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                    break;
                }
                let body_str = req.split("\r\n\r\n").nth(1).unwrap_or("");
                if flag.as_ref().is_some_and(|f| f.load(Ordering::Acquire)) {
                    let err_body = r#"{"error":"rate limited"}"#;
                    let resp = format!(
                        "HTTP/1.1 429 Too Many Requests\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{err_body}",
                        err_body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    continue;
                }
                let req_json: serde_json::Value = serde_json::from_str(body_str).unwrap_or_default();
                let id = req_json.get("id").cloned().unwrap_or(serde_json::json!(1));
                let method = req_json["method"].as_str().unwrap_or("");
                let result = match method {
                    "eth_chainId" => "0xa4b1",
                    "eth_gasPrice" => "0x5f5e100",
                    _ => "0x0",
                };
                let ok_body = serde_json::json!({"jsonrpc":"2.0","id":id,"result":result}).to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ok_body}",
                    ok_body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            })
        };

        let p_handle = spawn_rpc(p_listener, Some(p_flag));
        let f_handle = spawn_rpc(f_listener, None);

        let mut rpc_env = base_env.clone();
        rpc_env.insert(
            "ARB_RPC_PRIMARY".to_string(),
            format!("http://{p_addr}/v2/SECRET_P_KEY?apikey=HIDE_ME"),
        );
        rpc_env.insert(
            "ARB_RPC_FALLBACK_1".to_string(),
            format!("http://{f_addr}/v2/SECRET_F_KEY?token=HIDE_FB"),
        );
        rpc_env.insert("RPC_RECOVERY_COOLDOWN_MS".to_string(), "150".to_string());

        let (reader, failover) = chain_reader(&cfg, &rpc_env, &dir).await.unwrap();
        assert_eq!(failover.telemetry().active_endpoint, "primary");

        // Trigger HTTP 429 on primary -> mid-flight failover to fallback_1
        primary_429.store(true, Ordering::Release);
        let r_clone = Arc::clone(&reader);
        tokio::task::spawn_blocking(move || r_clone.get_gas_price().unwrap())
            .await
            .unwrap();
        let tel_fb = failover.telemetry();
        assert_eq!(tel_fb.active_endpoint, "fallback_1");
        let tel_json = serde_json::to_string(&tel_fb).unwrap();
        for secret in ["SECRET_P_KEY", "HIDE_ME", "SECRET_F_KEY", "HIDE_FB"] {
            assert!(!tel_json.contains(secret), "secret leaked: {secret}");
        }

        // Restore primary and wait past 150ms cooldown -> recovers to primary
        primary_429.store(false, Ordering::Release);
        tokio::time::sleep(Duration::from_millis(200)).await;
        let r_clone2 = Arc::clone(&reader);
        tokio::task::spawn_blocking(move || r_clone2.get_gas_price().unwrap())
            .await
            .unwrap();
        assert_eq!(failover.telemetry().active_endpoint, "primary");

        // Drop AlloyChainReader's inner Tokio runtime on a blocking thread, not inside async context.
        tokio::task::spawn_blocking(move || drop((reader, failover)))
            .await
            .unwrap();

        for addr in [p_addr, f_addr] {
            if let Ok(mut s) = std::net::TcpStream::connect(addr) {
                let _ = s.write_all(b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
            }
        }
        let _ = p_handle.join();
        let _ = f_handle.join();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn solana_startup_init_verifies_get_slot_and_fails_open_when_offline() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            loop {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    continue;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.contains("/__stop") {
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                    break;
                }
                let ok_body = serde_json::json!({"jsonrpc":"2.0","id":1,"result":310000001u64}).to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ok_body}",
                    ok_body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let mut env = std::collections::BTreeMap::new();
        env.insert(
            "SOLANA_RPC_PRIMARY".to_string(),
            format!("http://{addr}/?api-key=SOL_SECRET_KEY"),
        );
        let (client, note) = solana_client_init(&env).await;
        assert!(client.is_some(), "solana client must initialize");
        assert!(note.is_none(), "healthy getSlot must produce no error note: {note:?}");

        if let Ok(mut s) = std::net::TcpStream::connect(addr) {
            let _ = s.write_all(b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        }
        let _ = handle.join();

        // Missing RPC fails open with note and None client
        let empty_env = std::collections::BTreeMap::new();
        let (c2, n2) = solana_client_init(&empty_env).await;
        assert!(c2.is_none());
        assert!(n2.unwrap().contains("solana_unavailable"));
    }

    #[tokio::test]
    async fn hot_switched_solana_network_in_sqlite_applies_solana_fallbacks_after_restart() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || loop {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            if n == 0 {
                continue;
            }
            let req = String::from_utf8_lossy(&buf[..n]);
            if req.contains("/__stop") {
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                );
                break;
            }
            let ok_body =
                serde_json::json!({"jsonrpc":"2.0","id":1,"result":310000003u64}).to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ok_body}",
                ok_body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        });

        let dir = scratch("hot-switch-solana");
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db_path = dir.join("data").join("argx.db");
        let mut sol_env = std::collections::BTreeMap::new();
        sol_env.insert("NETWORK".to_string(), "Solana".to_string());
        sol_env.insert("V3_TRADING_PAIR".to_string(), "SOL-USDT".to_string());
        let sol_overrides = crate::app::V3RuntimeOverrides::from_env_map(&sol_env);
        sol_overrides.persist_to_sqlite(&db_path, 1_000).unwrap();

        // `.env` vẫn ghi NETWORK=Arbitrum One (hot-switch chỉ ghi SQLite), dùng RPC_URL_PRIMARY legacy.
        let rpc_url = format!("http://{addr}/?api-key=HOT_SECRET");
        let env_text = format!(
            "MODE=PAPER\r\nNETWORK=Arbitrum One\r\nDASHBOARD_HOST=127.0.0.1\r\nDASHBOARD_PORT=8787\r\nDASHBOARD_AUTH_TOKEN=token-hot\r\nDATA_DIR={}\r\nPRIVATE_KEY=legacy-arb-key\r\nRPC_URL_PRIMARY={rpc_url}\r\n",
            dir.join("data").display()
        );
        let raw_env = config::parse_env(&env_text);
        let restarted = crate::app::V3RuntimeOverrides::load_with_sqlite(&raw_env, &db_path);
        let effective = restarted.network_enum();
        assert_eq!(effective, config::Network::Solana);

        let (config, env, _security) =
            prepare_runtime_env(&env_text, false, true, Some(effective)).unwrap();
        assert_eq!(config.network, config::Network::Solana);
        assert_eq!(
            env.get("SOLANA_PRIVATE_KEY").map(String::as_str),
            Some("legacy-arb-key")
        );
        assert_eq!(
            env.get("SOLANA_RPC_PRIMARY").map(String::as_str),
            Some(rpc_url.as_str())
        );
        assert!(config.private_key_present);

        // solana_client_init_for_network dùng effective network (không cần .env NETWORK=Solana).
        let (client_from_effective, note_from_effective) =
            solana_client_init_for_network(&raw_env, Some(effective)).await;
        assert!(
            client_from_effective.is_some(),
            "effective network Solana phải fallback RPC_URL_PRIMARY để init client: {note_from_effective:?}"
        );
        let (client_from_prepared, note_prepared) =
            solana_client_init_for_network(&env, Some(effective)).await;
        assert!(client_from_prepared.is_some(), "{note_prepared:?}");

        if let Ok(mut s) = std::net::TcpStream::connect(addr) {
            let _ = s.write_all(
                b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
            );
        }
        let _ = handle.join();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn solana_client_init_uses_legacy_rpc_url_primary_fallback_for_solana_network() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            loop {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    continue;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.contains("/__stop") {
                    let _ = stream.write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                    );
                    break;
                }
                let ok_body =
                    serde_json::json!({"jsonrpc":"2.0","id":1,"result":310000002u64}).to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{ok_body}",
                    ok_body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        // Legacy Solana config: chỉ có RPC_URL_PRIMARY, không có SOLANA_RPC_PRIMARY.
        let mut env = std::collections::BTreeMap::new();
        env.insert("NETWORK".to_string(), "Solana".to_string());
        env.insert("CHAIN_ID".to_string(), "solana-mainnet".to_string());
        env.insert(
            "RPC_URL_PRIMARY".to_string(),
            format!("http://{addr}/?api-key=LEGACY_SOL_SECRET"),
        );
        let (client, note) = solana_client_init(&env).await;
        assert!(client.is_some(), "fallback RPC_URL_PRIMARY phải khởi tạo được Solana client");
        assert!(note.is_none(), "healthy getSlot must produce no error note: {note:?}");

        if let Ok(mut s) = std::net::TcpStream::connect(addr) {
            let _ = s.write_all(
                b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
            );
        }
        let _ = handle.join();
    }

    #[test]
    fn apply_solana_env_fallbacks_prefers_canonical_keys_and_fills_legacy() {
        let mut env = std::collections::BTreeMap::new();
        env.insert("PRIVATE_KEY".to_string(), "legacy-evm-key".to_string());
        env.insert(
            "RPC_URL_PRIMARY".to_string(),
            "https://legacy.solana.example".to_string(),
        );
        env.insert(
            "RPC_URL_FALLBACK".to_string(),
            "https://legacy.solana-fb.example".to_string(),
        );
        apply_solana_env_fallbacks(&mut env);
        assert_eq!(env.get("SOLANA_PRIVATE_KEY").map(String::as_str), Some("legacy-evm-key"));
        assert_eq!(
            env.get("SOLANA_RPC_PRIMARY").map(String::as_str),
            Some("https://legacy.solana.example")
        );
        assert_eq!(
            env.get("SOLANA_RPC_FALLBACK_1").map(String::as_str),
            Some("https://legacy.solana-fb.example")
        );

        // Canonical keys already present must win over legacy fallbacks.
        let mut canonical = std::collections::BTreeMap::new();
        canonical.insert("PRIVATE_KEY".to_string(), "legacy-evm-key".to_string());
        canonical.insert("SOLANA_PRIVATE_KEY".to_string(), "canonical-sol-key".to_string());
        canonical.insert("RPC_URL_PRIMARY".to_string(), "https://legacy.solana.example".to_string());
        canonical.insert("SOLANA_RPC_PRIMARY".to_string(), "https://solana.example".to_string());
        canonical.insert(
            "SOLANA_RPC_FALLBACK".to_string(),
            "https://solana-fb.example".to_string(),
        );
        canonical.insert(
            "RPC_URL_FALLBACK".to_string(),
            "https://legacy.solana-fb.example".to_string(),
        );
        apply_solana_env_fallbacks(&mut canonical);
        assert_eq!(canonical.get("SOLANA_PRIVATE_KEY").map(String::as_str), Some("canonical-sol-key"));
        assert_eq!(
            canonical.get("SOLANA_RPC_PRIMARY").map(String::as_str),
            Some("https://solana.example")
        );
        assert_eq!(
            canonical.get("SOLANA_RPC_FALLBACK_1").map(String::as_str),
            Some("https://solana-fb.example")
        );
        // SOLANA_RPC_FALLBACK_1 canonical đã có phải thắng cả RPC_URL_FALLBACK legacy.
        canonical.insert(
            "SOLANA_RPC_FALLBACK_1".to_string(),
            "https://canonical-fb1.example".to_string(),
        );
        apply_solana_env_fallbacks(&mut canonical);
        assert_eq!(
            canonical.get("SOLANA_RPC_FALLBACK_1").map(String::as_str),
            Some("https://canonical-fb1.example")
        );
    }

    #[cfg(windows)]
    #[test]
    fn prepare_runtime_env_decrypts_token_and_rpc_and_sets_token_for_auth() {
        let token = "0123456789abcdef0123456789abcdef";
        let rpc = "https://api.mainnet-beta.solana.com";
        let encrypted_token = engine::secret_store::protect_secret(token).unwrap();
        let encrypted_rpc = engine::secret_store::protect_secret(rpc).unwrap();
        let encrypted_key = engine::secret_store::protect_secret("legacy-sol-key").unwrap();
        let text = format!(
            "MODE=PAPER\r\nNETWORK=Solana\r\nCHAIN_ID=solana-mainnet\r\nDASHBOARD_HOST=127.0.0.1\r\nDASHBOARD_PORT=8787\r\nDASHBOARD_AUTH_TOKEN={encrypted_token}\r\nSOLANA_RPC_PRIMARY={encrypted_rpc}\r\nPRIVATE_KEY={encrypted_key}\r\n"
        );
        let (config, env, security) = prepare_runtime_env(&text, false, true, None).unwrap();
        assert_eq!(config.dashboard.token(), token, "auth token trong RuntimeConfig phải được giải mã");
        assert_eq!(env.get("DASHBOARD_AUTH_TOKEN").map(String::as_str), Some(token));
        assert_eq!(env.get("SOLANA_RPC_PRIMARY").map(String::as_str), Some(rpc));
        assert_eq!(env.get("SOLANA_PRIVATE_KEY").map(String::as_str), Some("legacy-sol-key"));
        assert!(config.private_key_present);
        assert!(security.plaintext_secret_keys.is_empty(), "{:?}", security.plaintext_secret_keys);
    }
}
