//! settings.rs — Settings DTO, strict security validation, and atomic .env persistence.
//! Enforces:
//! - NETWORK: Strictly "Arbitrum One" or "Solana".
//! - Sensitive secrets (`engine::secret_store::SECRET_KEYS`: PRIVATE_KEY/SOLANA_PRIVATE_KEY,
//!   TELEGRAM_BOT_TOKEN, SUPABASE_SERVICE_ROLE_KEY, DASHBOARD_AUTH_TOKEN and RPC URL keys) are
//!   encrypted with Windows DPAPI (`dpapi:<base64>`) before being written to `.env`. Legacy
//!   plaintext `.env` files stay readable; every save migrates them.
//! - Solana network consistently uses `SOLANA_PRIVATE_KEY` (DPAPI) + `SOLANA_RPC_PRIMARY`,
//!   `SOLANA_RPC_FALLBACK_1` (and preserves existing `SOLANA_RPC_FALLBACK_2`); `clear_private_key`
//!   removes both `PRIVATE_KEY` and `SOLANA_PRIVATE_KEY`.
//! - Arbitrum compatibility: `PRIVATE_KEY`, `RPC_URL_PRIMARY`, `RPC_URL_FALLBACK` continue to work.
//! - PRIVATE_KEY/SOLANA_PRIVATE_KEY: Never sent back to UI; masked as "••••••••" when present;
//!   verifies address derivation match (fail-closed).
//! - Desktop Supabase dùng `SUPABASE_ANON_KEY` + RLS (UI/form/DTO); `SUPABASE_SERVICE_ROLE_KEY`
//!   vẫn được đọc/migrate tương thích ngược nhưng không còn là trường mặc định trên UI desktop.
//! - TELEGRAM_BOT_TOKEN & SUPABASE_SERVICE_ROLE_KEY: Masked as "••••••••" on load/save; preserved when unchanged.
//! - DASHBOARD_AUTH_TOKEN & RPC URLs: DPAPI-protected in `.env`, decrypted in RAM when loaded into DTO.
//! - DASHBOARD_HOST: Strictly loopback ("127.0.0.1", "localhost", "::1").
//! - DASHBOARD_AUTH_TOKEN: 32-hex crypto random token generator.
//! - STRATEGY_VERSION: only V4 is accepted; legacy V2/V3/TREND_ONLY/GRID env values normalize to
//!   V4/ROTATION_1D on load and are rejected on save. V4_TARGET_VOL_PCT defaults to 28.0.

/// Hồ sơ chiến lược canonical của runtime V4 (khớp `api::app::CANONICAL_V4_STRATEGY_PROFILE`).
pub const CANONICAL_V4_STRATEGY_PROFILE: &str = "ROTATION_1D";

use std::collections::BTreeMap;
use std::path::Path;

use engine::secret_store;
use rand::RngCore;
use serde::{Deserialize, Serialize};

use crate::envfile::EnvFile;
use crate::keys::{derive_address, is_same_address, validate_address_for_network};
use crate::paths::ProjectPaths;

pub const MASKED_KEY: &str = "••••••••";

/// `true` nếu giá trị là placeholder masked từ UI ("••••••••" hiện tại hoặc "****" kiểu cũ).
pub fn is_masked_secret(value: &str) -> bool {
    let trimmed = unquote_env_value(value);
    trimmed == MASKED_KEY || trimmed == "****"
}

/// Bỏ cặp nháy bao ngoài (nếu có) khi đọc giá trị từ `.env` do người dùng tự sửa.
fn unquote_env_value(raw: &str) -> &str {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 {
        let bytes = trimmed.as_bytes();
        let (first, last) = (bytes[0], bytes[bytes.len() - 1]);
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            return trimmed[1..trimmed.len() - 1].trim();
        }
    }
    trimmed
}

/// Mã hóa một giá trị secret thành `dpapi:<base64>` trước khi ghi `.env`.
/// Giá trị rỗng, masked hoặc đã có tiền tố `dpapi:` được giữ nguyên (idempotent).
/// Thông báo lỗi chỉ chứa tên khóa, không bao giờ chứa giá trị secret.
pub fn protect_secret_for_storage(label: &str, raw: &str) -> Result<String, String> {
    let value = unquote_env_value(raw);
    if value.is_empty() || is_masked_secret(value) || secret_store::is_dpapi(value) {
        return Ok(value.to_string());
    }
    secret_store::protect_secret(value)
        .map_err(|e| format!("Không thể mã hóa {} bằng Windows DPAPI: {}", label, e))
}

/// Giải mã secret `dpapi:<base64>` trong RAM để kiểm tra nội bộ (vd. dẫn xuất địa chỉ ví).
/// Plaintext cũ (file chưa mã hóa) được trả nguyên trạng để tương thích ngược; lỗi DPAPI fail-closed.
fn decrypt_secret_for_use(label: &str, raw: &str) -> Result<String, String> {
    let value = unquote_env_value(raw);
    if value.is_empty() {
        return Ok(String::new());
    }
    if secret_store::is_dpapi(value) {
        secret_store::unprotect_secret(value)
            .map_err(|e| format!("Không thể giải mã {} đã mã hóa DPAPI trong .env: {}", label, e))
    } else {
        Ok(value.to_string())
    }
}

/// Giá trị secret (đã giải mã trong RAM) cho DTO; malformed dpapi trả rỗng thay vì lộ ciphertext.
fn dto_secret_value(env: &EnvFile, key: &str) -> Option<String> {
    let raw = env.get(key)?;
    let value = unquote_env_value(raw);
    if value.is_empty() {
        return Some(String::new());
    }
    if secret_store::is_dpapi(value) {
        secret_store::unprotect_secret(value).ok()
    } else {
        Some(value.to_string())
    }
}

fn first_non_empty_dto(env: &EnvFile, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        dto_secret_value(env, key).filter(|value| !value.trim().is_empty())
    })
}

fn env_value_non_empty(env: &EnvFile, key: &str) -> bool {
    env.get(key)
        .map(|value| !unquote_env_value(value).trim().is_empty())
        .unwrap_or(false)
}

/// Mã hóa mọi secret còn plaintext trong `.env` (kể cả khóa không có trên form) trước khi ghi.
/// Trả `true` nếu có ít nhất một giá trị được mã hóa lại.
fn encrypt_remaining_plaintext_secrets(env: &mut EnvFile) -> Result<bool, String> {
    let mut changed = false;
    for key in secret_store::SECRET_KEYS {
        let Some(current) = env.get_raw(key).map(str::trim).map(str::to_string) else {
            continue;
        };
        let value = unquote_env_value(&current);
        if value.is_empty() || is_masked_secret(value) || secret_store::is_dpapi(value) {
            continue;
        }
        let stored = protect_secret_for_storage(key, value)?;
        env.set(key, &stored);
        changed = true;
    }
    Ok(changed)
}

fn default_paper() -> String {
    "PAPER".to_string()
}

fn default_v4() -> String {
    "V4".to_string()
}

fn default_v4_target_vol() -> String {
    "28.0".to_string()
}

fn default_v4_kelly() -> String {
    "0.35".to_string()
}

fn default_false_str() -> String {
    "false".to_string()
}

fn deserialize_bool_or_string<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct BoolOrStringVisitor;

    impl<'de> serde::de::Visitor<'de> for BoolOrStringVisitor {
        type Value = String;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a boolean or string")
        }

        fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E> {
            Ok(if v { "true" } else { "false" }.to_string())
        }

        fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
            Ok(v.to_string())
        }

        fn visit_string<E>(self, v: String) -> Result<Self::Value, E> {
            Ok(v)
        }

        fn visit_unit<E>(self) -> Result<Self::Value, E> {
            Ok("false".to_string())
        }
    }

    deserializer.deserialize_any(BoolOrStringVisitor)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDto {
    pub network: String,
    pub mode: String,
    pub live_confirm: String,
    pub wallet: String,
    pub has_private_key: bool,
    pub rpc_primary: String,
    pub rpc_fallback: String,
    pub host: String,
    pub port: String,
    pub token: String,
    pub tg_token: String,
    pub tg_chat: String,
    pub max_slippage_bps: String,
    pub max_quote_age_ms: String,
    pub max_feed_dev_bps: String,
    // Additive F13 V3, Multi-RPC & Cloud fields
    pub has_tg_token: bool,
    pub execution_mode: String,
    pub strategy_version: String,
    pub v3_hard_sl_bps: String,
    pub v3_trail_activate_bps: String,
    pub v3_trail_distance_bps: String,
    pub circuit_breaker_sl_streak: String,
    pub circuit_breaker_lock_h: String,
    pub max_gas_usd_per_tx: String,
    pub arb_rpc_primary: String,
    pub arb_rpc_fallback_1: String,
    pub arb_rpc_fallback_2: String,
    pub supabase_url: String,
    pub supabase_service_role_key: String,
    pub has_supabase_key: bool,
    /// Desktop ưu tiên `SUPABASE_ANON_KEY` + RLS (an toàn hơn service_role).
    pub supabase_anon_key: String,
    pub has_supabase_anon_key: bool,
    pub ath_license_key: String,
    pub v3_capital_mode: String,
    pub v3_order_size_pct: String,
    pub v3_trading_pair: String,
    pub v3_strategy_profile: String,
    // Additive V4 strategy & execution fields
    pub v4_target_vol_pct: String,
    pub v4_kelly_fraction: String,
    pub solana_jito_enabled: bool,
    pub enabled_pairs: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSettingsInput {
    pub network: String,
    pub mode: String,
    pub live_confirm: String,
    pub wallet: String,
    pub private_key: String,
    pub rpc_primary: String,
    pub rpc_fallback: String,
    pub host: String,
    pub port: String,
    pub token: String,
    pub tg_token: String,
    pub tg_chat: String,
    pub max_slippage_bps: String,
    pub max_quote_age_ms: String,
    pub max_feed_dev_bps: String,
    // Additive F13 V3, Multi-RPC & Cloud fields
    #[serde(default = "default_paper")]
    pub execution_mode: String,
    #[serde(default = "default_v4")]
    pub strategy_version: String,
    #[serde(default)]
    pub v3_hard_sl_bps: String,
    #[serde(default)]
    pub v3_trail_activate_bps: String,
    #[serde(default)]
    pub v3_trail_distance_bps: String,
    #[serde(default)]
    pub circuit_breaker_sl_streak: String,
    #[serde(default)]
    pub circuit_breaker_lock_h: String,
    #[serde(default)]
    pub max_gas_usd_per_tx: String,
    #[serde(default)]
    pub arb_rpc_primary: String,
    #[serde(default)]
    pub arb_rpc_fallback_1: String,
    #[serde(default)]
    pub arb_rpc_fallback_2: String,
    #[serde(default)]
    pub supabase_url: String,
    #[serde(default)]
    pub supabase_service_role_key: String,
    #[serde(default)]
    pub supabase_anon_key: String,
    #[serde(default)]
    pub ath_license_key: String,
    #[serde(default)]
    pub v3_capital_mode: String,
    #[serde(default)]
    pub v3_order_size_pct: String,
    #[serde(default)]
    pub v3_trading_pair: String,
    #[serde(default)]
    pub v3_strategy_profile: String,
    // Additive V4 strategy & execution fields
    #[serde(default = "default_v4_target_vol")]
    pub v4_target_vol_pct: String,
    #[serde(default = "default_v4_kelly")]
    pub v4_kelly_fraction: String,
    #[serde(
        default = "default_false_str",
        deserialize_with = "deserialize_bool_or_string"
    )]
    pub solana_jito_enabled: String,
    #[serde(default)]
    pub enabled_pairs: String,
}

pub fn generate_auth_token() -> String {
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

/// 1-Click first-run bootstrap: nếu chưa có `.env`, sao chép từ `.env.example` (hoặc tạo cấu hình PAPER
/// Arbitrum mặc định như `.env.example`), đồng thời tự sinh `DASHBOARD_AUTH_TOKEN` 32-hex nếu đang trống hoặc < 16 ký tự.
pub fn ensure_first_run_env(paths: &ProjectPaths) -> Result<bool, String> {
    let mut created = false;
    if !paths.env_path.is_file() {
        let example = paths
            .env_path
            .parent()
            .map(|p| p.join(".env.example"))
            .filter(|p| p.is_file())
            .or_else(|| {
                let cand = paths.root_dir.join(".env.example");
                if cand.is_file() {
                    Some(cand)
                } else {
                    None
                }
            });
        if let Some(parent) = paths.env_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Không thể tạo thư mục chứa .env: {}", e))?;
            }
        }
        if let Some(src) = example {
            std::fs::copy(&src, &paths.env_path).map_err(|e| {
                format!(
                    "Không thể sao chép {} -> {}: {}",
                    src.display(),
                    paths.env_path.display(),
                    e
                )
            })?;
        } else {
            // Cùng hồ sơ mặc định với `.env.example` (Arbitrum One · PAPER · không dùng key legacy).
            let minimal = "NETWORK=Arbitrum One\r\nCHAIN_ID=42161\r\nMODE=PAPER\r\nEXECUTION_MODE=PAPER\r\nLIVE_CONFIRM=\r\nSTRATEGY_VERSION=V4\r\nV4_TIMEFRAME=4H\r\nV4_TARGET_VOL_PCT=28\r\nV4_KELLY_FRACTION=0.35\r\nENABLED_PAIRS=ETH-USDT,BTC-USDT\r\nV3_TRADING_PAIR=ETH-USDT\r\nRPC_URL_PRIMARY=https://arbitrum-one-rpc.publicnode.com\r\nRPC_URL_FALLBACK=https://arb1.arbitrum.io/rpc\r\nARB_RPC_PRIMARY=https://arbitrum-one-rpc.publicnode.com\r\nARB_RPC_FALLBACK_1=https://arb1.arbitrum.io/rpc\r\nARB_RPC_FALLBACK_2=https://1rpc.io/arb\r\nSOLANA_RPC_PRIMARY=https://api.mainnet-beta.solana.com\r\nSOLANA_RPC_FALLBACK_1=https://solana-rpc.publicnode.com\r\nDASHBOARD_HOST=127.0.0.1\r\nDASHBOARD_PORT=8787\r\nALLOWLIST_PATH=config/allowlist.arbitrum.json\r\nDATA_DIR=./data\r\nLOG_DIR=./data/logs\r\n";
            std::fs::write(&paths.env_path, minimal)
                .map_err(|e| format!("Không thể tạo .env mặc định: {}", e))?;
        }
        created = true;
    }

    let mut env = EnvFile::load(&paths.env_path)?;
    let needs_token = match dto_secret_value(&env, "DASHBOARD_AUTH_TOKEN") {
        Some(token) => token.trim().chars().count() < 16,
        None => true,
    };
    if needs_token {
        let token = generate_auth_token();
        let mut updates = BTreeMap::new();
        updates.insert(
            "DASHBOARD_AUTH_TOKEN".to_string(),
            protect_secret_for_storage("DASHBOARD_AUTH_TOKEN", &token)?,
        );
        env.set_many(&updates);
    }
    // Mã hóa các secret template còn plaintext (RPC URL keys trong .env example/minimal) trước khi ghi.
    let encrypted_legacy = encrypt_remaining_plaintext_secrets(&mut env)?;
    if created || needs_token || encrypted_legacy {
        env.save_atomic(false)?;
    }
    Ok(created || needs_token || encrypted_legacy)
}

/// Danh sách cặp được phép theo mạng (đồng bộ với UI `PAIR_CATALOG` và `config/allowlist.solana.json`).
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
pub const ARBITRUM_ALLOWED_PAIRS: &[&str] = &["ETH-USDT", "BTC-USDT"];
// Không giới hạn cứng số cặp luân chuyển: người dùng được chọn tất cả cặp trong allowlist của mạng.

pub fn allowed_pairs_for_network(network: &str) -> &'static [&'static str] {
    if network.trim().eq_ignore_ascii_case("Solana") {
        SOLANA_ALLOWED_PAIRS
    } else {
        ARBITRUM_ALLOWED_PAIRS
    }
}

pub fn default_pair_for_network(network: &str) -> &'static str {
    if network.trim().eq_ignore_ascii_case("Solana") {
        "CBBTC-USDT"
    } else {
        "ETH-USDT"
    }
}

/// Chuẩn hoá + kiểm tra `V3_TRADING_PAIR` theo allowlist của mạng đang chọn.
/// Rỗng ⇒ cặp mặc định của mạng; cặp lạ hoặc thuộc mạng khác ⇒ lỗi tiếng Việt rõ ràng.
pub fn validate_pair_for_network(network: &str, raw: &str) -> Result<&'static str, String> {
    let up = raw.trim().to_ascii_uppercase();
    if up.is_empty() {
        return Ok(default_pair_for_network(network));
    }
    let allowed = allowed_pairs_for_network(network);
    allowed
        .iter()
        .copied()
        .find(|pair| *pair == up)
        .ok_or_else(|| {
            let net_label = if network.trim().eq_ignore_ascii_case("Solana") {
                "Solana"
            } else {
                "Arbitrum One"
            };
            format!(
                "V3_TRADING_PAIR '{}' không được phép trên mạng {} (chỉ cho phép: {})",
                up,
                net_label,
                allowed.join(", ")
            )
        })
}

/// Kiểm tra chuỗi `ENABLED_PAIRS`: tách dấu phẩy, chuẩn hoá uppercase, mỗi phần tử phải thuộc
/// allowlist của mạng, loại trùng. Rỗng ⇒ `Ok(vec![])`.
pub fn validate_enabled_pairs_for_network(
    network: &str,
    raw: &str,
) -> Result<Vec<String>, String> {
    let allowed = allowed_pairs_for_network(network);
    let net_label = if network.trim().eq_ignore_ascii_case("Solana") {
        "Solana"
    } else {
        "Arbitrum One"
    };
    let mut out: Vec<String> = Vec::new();
    for part in raw.split(',') {
        let up = part.trim().to_ascii_uppercase();
        if up.is_empty() {
            continue;
        }
        let canonical = allowed.iter().copied().find(|pair| *pair == up).ok_or_else(|| {
            format!(
                "ENABLED_PAIRS chứa cặp '{}' không được phép trên mạng {} (chỉ cho phép: {})",
                up,
                net_label,
                allowed.join(", ")
            )
        })?;
        if !out.iter().any(|existing| existing == canonical) {
            out.push(canonical.to_string());
        }
    }
    Ok(out)
}

pub fn normalize_network(raw: &str) -> Result<&'static str, String> {
    match raw.trim() {
        "Arbitrum One" => Ok("Arbitrum One"),
        "Solana" => Ok("Solana"),
        other => Err(format!(
            "Mạng '{}' không hợp lệ: chỉ chấp nhận 'Arbitrum One' hoặc 'Solana'",
            other
        )),
    }
}

pub fn normalize_host(raw: &str) -> Result<&'static str, String> {
    match raw.trim() {
        "" | "127.0.0.1" => Ok("127.0.0.1"),
        "localhost" => Ok("localhost"),
        "::1" => Ok("::1"),
        other => Err(format!(
            "DASHBOARD_HOST='{}' bị từ chối: chỉ cho phép loopback (127.0.0.1, localhost, ::1)",
            other
        )),
    }
}

fn validate_http_url(label: &str, raw: &str) -> Result<(), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .ok_or_else(|| format!("{} phải bắt đầu bằng http:// hoặc https://", label))?;
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!("{} không được chứa khoảng trắng", label));
    }
    let authority = rest.split('/').next().unwrap_or("");
    let authority = authority.split('?').next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err(format!("{} có tên miền không hợp lệ", label));
    }
    Ok(())
}

fn rpc_url_is_arbitrum(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    lower.contains("arbitrum") || lower.contains("//arb1.") || lower.contains("1rpc.io/arb")
}

fn rpc_url_is_solana(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    lower.contains("solana") || lower.contains("mainnet-beta")
}

/// Chặn RPC của mạng khác bị lưu nhầm (vd chọn Solana nhưng RPC vẫn là Arbitrum).
fn validate_rpc_for_network(network: &str, label: &str, raw: &str) -> Result<(), String> {
    validate_http_url(label, raw)?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    if network.trim().eq_ignore_ascii_case("Solana") {
        if rpc_url_is_arbitrum(trimmed) {
            return Err(format!(
                "{} '{}' không hợp lệ cho mạng Solana (đang là RPC Arbitrum/EVM) — hãy dùng endpoint Solana",
                label, trimmed
            ));
        }
    } else if rpc_url_is_solana(trimmed) && !rpc_url_is_arbitrum(trimmed) {
        return Err(format!(
            "{} '{}' không hợp lệ cho mạng {} (đang là RPC Solana) — hãy dùng endpoint Arbitrum",
            label,
            trimmed,
            network.trim()
        ));
    }
    Ok(())
}

fn parse_f64_range(label: &str, raw: &str, min: f64, max: f64) -> Result<(), String> {
    let t = raw.trim();
    if t.is_empty() {
        return Ok(());
    }
    let v: f64 = t
        .parse()
        .map_err(|_| format!("{} phải là số trong khoảng {}..={}", label, min, max))?;
    if !v.is_finite() || v < min || v > max {
        return Err(format!("{} phải nằm trong khoảng {}..={}", label, min, max));
    }
    Ok(())
}

fn parse_u64_range(label: &str, raw: &str, min: u64, max: u64) -> Result<(), String> {
    let t = raw.trim();
    if t.is_empty() {
        return Ok(());
    }
    let v: u64 = t
        .parse()
        .map_err(|_| format!("{} phải là số nguyên {}..={}", label, min, max))?;
    if v < min || v > max {
        return Err(format!("{} phải nằm trong khoảng {}..={}", label, min, max));
    }
    Ok(())
}

pub fn load_settings_dto(env_path: &Path) -> SettingsDto {
    let env = EnvFile::load(env_path)
        .unwrap_or_else(|_| EnvFile::parse(env_path.to_path_buf(), ""));

    let raw_net = env.get("NETWORK").unwrap_or("Arbitrum One");
    let network = if raw_net.to_lowercase().contains("sol") {
        "Solana"
    } else {
        "Arbitrum One"
    };

    let mode = match env.get("MODE").unwrap_or("PAPER").to_uppercase().as_str() {
        "LIVE" => "LIVE",
        "DRY_RUN" => "DRY_RUN",
        _ => "PAPER",
    };

    let execution_mode = match env
        .get("EXECUTION_MODE")
        .unwrap_or(mode)
        .trim()
        .to_uppercase()
        .as_str()
    {
        "LIVE" => "LIVE",
        "DRY_RUN" => "DRY_RUN",
        _ => "PAPER",
    };

    // Legacy V2/V3 values are normalized safely to V4 on load (V4-only runtime).
    let strategy_version = "V4";

    let has_private_key = if network == "Solana" {
        env_value_non_empty(&env, "SOLANA_PRIVATE_KEY")
            || env_value_non_empty(&env, "PRIVATE_KEY")
    } else {
        env_value_non_empty(&env, "PRIVATE_KEY")
    };

    let has_tg_token = env_value_non_empty(&env, "TELEGRAM_BOT_TOKEN");

    let has_supabase_key = env_value_non_empty(&env, "SUPABASE_SERVICE_ROLE_KEY");
    let supabase_anon_key = env
        .get("SUPABASE_ANON_KEY")
        .unwrap_or("")
        .trim()
        .to_string();
    let has_supabase_anon_key = !supabase_anon_key.is_empty();

    let default_rpc = if network == "Solana" {
        "https://api.mainnet-beta.solana.com"
    } else {
        "https://arbitrum-one-rpc.publicnode.com"
    };

    let arb_rpc_primary = first_non_empty_dto(&env, &["ARB_RPC_PRIMARY", "RPC_URL_PRIMARY"])
        .unwrap_or_else(|| "https://arbitrum-one-rpc.publicnode.com".to_string());

    let (rpc_primary, rpc_fallback) = if network == "Solana" {
        let primary = first_non_empty_dto(&env, &["SOLANA_RPC_PRIMARY", "RPC_URL_PRIMARY"])
            .unwrap_or_else(|| default_rpc.to_string());
        let fallback = first_non_empty_dto(
            &env,
            &[
                "SOLANA_RPC_FALLBACK_1",
                "SOLANA_RPC_FALLBACK",
                "RPC_URL_FALLBACK",
                "SOLANA_RPC_FALLBACK_2",
            ],
        )
        .unwrap_or_default();
        (primary, fallback)
    } else {
        let primary = first_non_empty_dto(&env, &["RPC_URL_PRIMARY"])
            .unwrap_or_else(|| default_rpc.to_string());
        let fallback = first_non_empty_dto(&env, &["RPC_URL_FALLBACK"]).unwrap_or_default();
        (primary, fallback)
    };

    SettingsDto {
        network: network.to_string(),
        mode: mode.to_string(),
        live_confirm: env.get("LIVE_CONFIRM").unwrap_or("").to_string(),
        wallet: env.get("WALLET_ADDRESS").unwrap_or("").to_string(),
        has_private_key,
        rpc_primary,
        rpc_fallback,
        host: env.get("DASHBOARD_HOST").unwrap_or("127.0.0.1").to_string(),
        port: env.get("DASHBOARD_PORT").unwrap_or("8787").to_string(),
        token: dto_secret_value(&env, "DASHBOARD_AUTH_TOKEN").unwrap_or_default(),
        tg_token: if has_tg_token {
            MASKED_KEY.to_string()
        } else {
            String::new()
        },
        tg_chat: env.get("TELEGRAM_CHAT_ID").unwrap_or("").to_string(),
        max_slippage_bps: env.get("MAX_SLIPPAGE_BPS").unwrap_or("50").to_string(),
        max_quote_age_ms: env.get("MAX_QUOTE_AGE_MS").unwrap_or("5000").to_string(),
        max_feed_dev_bps: env
            .get("MAX_FEED_QUOTE_DEVIATION_BPS")
            .unwrap_or("150")
            .to_string(),
        has_tg_token,
        execution_mode: execution_mode.to_string(),
        strategy_version: strategy_version.to_string(),
        v3_hard_sl_bps: env.get("V3_HARD_SL_BPS").unwrap_or("350").to_string(),
        v3_trail_activate_bps: env.get("V3_TRAIL_ACTIVATE_BPS").unwrap_or("400").to_string(),
        v3_trail_distance_bps: env.get("V3_TRAIL_DISTANCE_BPS").unwrap_or("300").to_string(),
        circuit_breaker_sl_streak: env
            .get("CIRCUIT_BREAKER_SL_STREAK")
            .unwrap_or("2")
            .to_string(),
        circuit_breaker_lock_h: env.get("CIRCUIT_BREAKER_LOCK_H").unwrap_or("72").to_string(),
        max_gas_usd_per_tx: env.get("MAX_GAS_USD_PER_TX").unwrap_or("0.025").to_string(),
        arb_rpc_primary,
        arb_rpc_fallback_1: dto_secret_value(&env, "ARB_RPC_FALLBACK_1")
            .unwrap_or_else(|| "https://arb1.arbitrum.io/rpc".to_string()),
        arb_rpc_fallback_2: dto_secret_value(&env, "ARB_RPC_FALLBACK_2")
            .unwrap_or_else(|| "https://1rpc.io/arb".to_string()),
        supabase_url: env.get("SUPABASE_URL").unwrap_or("").to_string(),
        supabase_service_role_key: if has_supabase_key {
            MASKED_KEY.to_string()
        } else {
            String::new()
        },
        has_supabase_key,
        supabase_anon_key,
        has_supabase_anon_key,
        ath_license_key: env.get("ATH_LICENSE_KEY").unwrap_or("").to_string(),
        v3_capital_mode: if env
            .get("V3_CAPITAL_MODE")
            .map(|v| v.trim().eq_ignore_ascii_case("MANUAL"))
            .unwrap_or(false)
        {
            "MANUAL".to_string()
        } else {
            "AUTO".to_string()
        },
        v3_order_size_pct: env
            .get("V3_ORDER_SIZE_PCT")
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("0.95")
            .to_string(),
        v3_trading_pair: {
            let raw = env.get("V3_TRADING_PAIR").unwrap_or("").trim();
            validate_pair_for_network(network, raw)
                .unwrap_or_else(|_| default_pair_for_network(network))
                .to_string()
        },
        // Legacy TREND_ONLY/GRID/SPOT_GRID/HYBRID normalized safely to canonical ROTATION_1D (V4-only runtime).
        v3_strategy_profile: CANONICAL_V4_STRATEGY_PROFILE.to_string(),
        v4_target_vol_pct: env
            .get("V4_TARGET_VOL_PCT")
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("28.0")
            .to_string(),
        v4_kelly_fraction: env
            .get("V4_KELLY_FRACTION")
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("0.35")
            .to_string(),
        solana_jito_enabled: env
            .get("SOLANA_JITO_ENABLED")
            .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes"))
            .unwrap_or(false),
        enabled_pairs: env.get("ENABLED_PAIRS").unwrap_or("").trim().to_string(),
    }
}

pub fn validate_and_save_settings(env_path: &Path, input: &SaveSettingsInput) -> Result<String, String> {
    let net = normalize_network(&input.network)?;
    let host = normalize_host(&input.host)?;

    let mode = match input.mode.trim().to_uppercase().as_str() {
        "LIVE" => "LIVE",
        "DRY_RUN" => "DRY_RUN",
        "PAPER" => "PAPER",
        other => return Err(format!("MODE '{}' không hợp lệ", other)),
    };

    let execution_mode = match input.execution_mode.trim().to_uppercase().as_str() {
        "" | "PAPER" => "PAPER",
        "DRY_RUN" => "DRY_RUN",
        "LIVE" => "LIVE",
        other => return Err(format!("EXECUTION_MODE '{}' không hợp lệ", other)),
    };

    let strategy_version = match input.strategy_version.trim().to_ascii_uppercase().as_str() {
        "" | "V4" => "V4",
        other @ ("V2" | "V3") => {
            return Err(format!(
                "STRATEGY_VERSION '{}' đã ngừng hỗ trợ: chỉ chấp nhận V4",
                other
            ))
        }
        other => {
            return Err(format!(
                "STRATEGY_VERSION '{}' không hợp lệ: chỉ chấp nhận V4",
                other
            ))
        }
    };

    let v3_trading_pair = validate_pair_for_network(net, &input.v3_trading_pair)?;
    let enabled_pairs = if input.enabled_pairs.trim().is_empty() {
        Vec::new()
    } else {
        validate_enabled_pairs_for_network(net, &input.enabled_pairs)?
    };

    let v3_strategy_profile = match input.v3_strategy_profile.trim().to_ascii_uppercase().as_str() {
        "" | "ROTATION_1D" => CANONICAL_V4_STRATEGY_PROFILE,
        other @ ("HYBRID" | "TREND_ONLY" | "GRID" | "SPOT_GRID") => {
            return Err(format!(
                "V3_STRATEGY_PROFILE '{}' đã ngừng hỗ trợ: chỉ chấp nhận ROTATION_1D",
                other
            ))
        }
        other => {
            return Err(format!(
                "V3_STRATEGY_PROFILE '{}' không hợp lệ: chỉ chấp nhận ROTATION_1D",
                other
            ))
        }
    };

    let port_num: u16 = input
        .port
        .trim()
        .parse()
        .map_err(|_| "DASHBOARD_PORT phải là số nguyên 1..=65535".to_string())?;
    if port_num == 0 {
        return Err("DASHBOARD_PORT phải >= 1".to_string());
    }

    let wallet = input.wallet.trim();
    if !wallet.is_empty() {
        validate_address_for_network(net, wallet)
            .map_err(|e| format!("Địa chỉ ví không hợp lệ: {}", e))?;
    }

    let priv_key_raw = input.private_key.trim();
    let key_label = if net == "Solana" {
        "SOLANA_PRIVATE_KEY"
    } else {
        "PRIVATE_KEY"
    };
    let priv_key_plain: Option<String> = if priv_key_raw.is_empty() || is_masked_secret(priv_key_raw) {
        None
    } else if secret_store::is_dpapi(unquote_env_value(priv_key_raw)) {
        // Cho phép client gửi lại giá trị đã mã hóa: giải mã trong RAM chỉ để kiểm tra ví.
        Some(decrypt_secret_for_use(key_label, priv_key_raw)?)
    } else {
        Some(unquote_env_value(priv_key_raw).to_string())
    };
    let is_new_key = priv_key_plain.is_some();

    // Khoá hiện có theo mạng: Solana đọc SOLANA_PRIVATE_KEY (fallback PRIVATE_KEY legacy);
    // Arbitrum giữ PRIVATE_KEY. Giá trị trả về kèm tên khoá nguồn để migrate legacy Solana.
    let existing_key_entry: Option<(&'static str, String)> = EnvFile::load(env_path).ok().and_then(|f| {
        let key_names: &[&'static str] = if net == "Solana" {
            &["SOLANA_PRIVATE_KEY", "PRIVATE_KEY"]
        } else {
            &["PRIVATE_KEY"]
        };
        key_names.iter().find_map(|key_name| {
            f.get_raw(key_name)
                .map(|raw| unquote_env_value(raw).trim().to_string())
                .filter(|value| !value.is_empty())
                .map(|value| (*key_name, value))
        })
    });
    let existing_key_plain: Option<String> = match existing_key_entry.as_ref() {
        Some((source_key, raw)) => Some(decrypt_secret_for_use(source_key, raw)?),
        None => None,
    };

    if let Some(new_key) = priv_key_plain.as_deref() {
        let derived = derive_address(net, new_key)
            .map_err(|e| format!("Khoá riêng không hợp lệ: {}", e))?;

        if wallet.is_empty() {
            return Err(format!(
                "WALLET_ADDRESS đang trống. Hãy nhấn 'Suy ra địa chỉ' ({}) trước khi lưu.",
                derived
            ));
        }

        if !is_same_address(net, &derived, wallet) {
            return Err(format!(
                "KHOÁ KHÔNG KHỚP VÍ! Khoá dẫn xuất ra {}, nhưng WALLET_ADDRESS là {}. Từ chối lưu.",
                derived, wallet
            ));
        }
    } else if let Some(existing_key) = existing_key_plain.as_deref() {
        // Khoá cũ có thể còn plaintext (file cũ) hoặc đã `dpapi:` — giải mã trong RAM rồi kiểm tra.
        // Fail-closed khi đổi mạng mà khoá cũ vẫn nằm trong .env: khoá phải dẫn xuất ra đúng ví mới.
        let derived = derive_address(net, existing_key)
            .map_err(|e| format!("Khoá riêng đang lưu không dùng được cho mạng {}: {}", net, e))?;
        if wallet.is_empty() || !is_same_address(net, &derived, wallet) {
            return Err(format!(
                "Khoá riêng đang lưu trong .env không khớp mạng {} / ví hiện tại. Hãy nhập khoá riêng mới hoặc xoá khoá trước khi đổi mạng.",
                net
            ));
        }
    }

    let rpc_primary = input.rpc_primary.trim();
    let rpc_primary_label = if net == "Solana" {
        "SOLANA_RPC_PRIMARY"
    } else {
        "RPC_URL_PRIMARY"
    };
    validate_rpc_for_network(net, rpc_primary_label, rpc_primary)?;
    let rpc_fallback = input.rpc_fallback.trim();
    let rpc_fallback_label = if net == "Solana" {
        "SOLANA_RPC_FALLBACK_1"
    } else {
        "RPC_URL_FALLBACK"
    };
    validate_rpc_for_network(net, rpc_fallback_label, rpc_fallback)?;
    let arb_rpc_primary = input.arb_rpc_primary.trim();
    validate_rpc_for_network("Arbitrum One", "ARB_RPC_PRIMARY", arb_rpc_primary)?;
    let arb_rpc_fallback_1 = input.arb_rpc_fallback_1.trim();
    validate_rpc_for_network("Arbitrum One", "ARB_RPC_FALLBACK_1", arb_rpc_fallback_1)?;
    let arb_rpc_fallback_2 = input.arb_rpc_fallback_2.trim();
    validate_rpc_for_network("Arbitrum One", "ARB_RPC_FALLBACK_2", arb_rpc_fallback_2)?;
    let supabase_url = input.supabase_url.trim().trim_end_matches('/');
    validate_http_url("SUPABASE_URL", supabase_url)?;
    let supabase_anon_key = input.supabase_anon_key.trim();
    if supabase_anon_key
        .chars()
        .any(|c| c == '\r' || c == '\n' || c.is_control())
    {
        return Err("SUPABASE_ANON_KEY chứa ký tự không hợp lệ".to_string());
    }

    parse_u64_range("MAX_SLIPPAGE_BPS", &input.max_slippage_bps, 1, 5000)?;
    parse_u64_range("MAX_QUOTE_AGE_MS", &input.max_quote_age_ms, 500, 60000)?;
    parse_u64_range("MAX_FEED_QUOTE_DEVIATION_BPS", &input.max_feed_dev_bps, 10, 5000)?;

    parse_f64_range("V3_HARD_SL_BPS", &input.v3_hard_sl_bps, 50.0, 5000.0)?;
    parse_f64_range("V3_TRAIL_ACTIVATE_BPS", &input.v3_trail_activate_bps, 50.0, 5000.0)?;
    parse_f64_range("V3_TRAIL_DISTANCE_BPS", &input.v3_trail_distance_bps, 50.0, 5000.0)?;
    parse_u64_range("CIRCUIT_BREAKER_SL_STREAK", &input.circuit_breaker_sl_streak, 1, 20)?;
    parse_u64_range("CIRCUIT_BREAKER_LOCK_H", &input.circuit_breaker_lock_h, 1, 720)?;
    parse_f64_range("MAX_GAS_USD_PER_TX", &input.max_gas_usd_per_tx, 0.001, 10.0)?;
    parse_f64_range("V3_ORDER_SIZE_PCT", &input.v3_order_size_pct, 0.05, 0.95)?;
    parse_f64_range("V4_TARGET_VOL_PCT", &input.v4_target_vol_pct, 5.0, 60.0)?;
    parse_f64_range("V4_KELLY_FRACTION", &input.v4_kelly_fraction, 0.05, 1.0)?;

    let solana_jito_enabled = match input.solana_jito_enabled.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => "true",
        "" | "false" | "0" | "no" => "false",
        other => {
            return Err(format!(
                "SOLANA_JITO_ENABLED '{}' không hợp lệ (chỉ true hoặc false)",
                other
            ))
        }
    };

    if mode == "LIVE" || execution_mode == "LIVE" {
        if wallet.is_empty() {
            return Err("Chế độ LIVE bắt buộc phải có WALLET_ADDRESS!".to_string());
        }
        if rpc_primary.is_empty() && arb_rpc_primary.is_empty() {
            return Err("Chế độ LIVE bắt buộc phải có RPC_URL_PRIMARY!".to_string());
        }
        if input.live_confirm.trim() != "CONFIRM_LIVE" {
            return Err(
                "Để bật chế độ LIVE, phải nhập chính xác 'CONFIRM_LIVE' vào ô Xác nhận LIVE."
                    .to_string(),
            );
        }
    }

    let mut env = EnvFile::load(env_path)?;
    let mut updates = BTreeMap::new();
    updates.insert("NETWORK".to_string(), net.to_string());
    updates.insert("MODE".to_string(), mode.to_string());
    updates.insert("EXECUTION_MODE".to_string(), execution_mode.to_string());
    updates.insert("STRATEGY_VERSION".to_string(), strategy_version.to_string());
    updates.insert("WALLET_ADDRESS".to_string(), wallet.to_string());
    if is_new_key {
        // Mã hóa DPAPI trước khi ghi; giá trị đã `dpapi:` được giữ nguyên (không mã hóa hai lần).
        // Solana ghi SOLANA_PRIVATE_KEY; Arbitrum giữ PRIVATE_KEY.
        updates.insert(
            key_label.to_string(),
            protect_secret_for_storage(key_label, priv_key_raw)?,
        );
    } else if net == "Solana" {
        // Legacy Solana dùng PRIVATE_KEY: migrate sang SOLANA_PRIVATE_KEY (giữ PRIVATE_KEY để
        // tương thích ngược; clear_private_key sẽ xóa cả hai).
        if let Some((source_key, _)) = existing_key_entry.as_ref() {
            if *source_key == "PRIVATE_KEY" {
                if let Some(existing_key) = existing_key_plain.as_deref() {
                    updates.insert(
                        "SOLANA_PRIVATE_KEY".to_string(),
                        protect_secret_for_storage("SOLANA_PRIVATE_KEY", existing_key)?,
                    );
                }
            }
        }
    }
    updates.insert("LIVE_CONFIRM".to_string(), input.live_confirm.trim().to_string());
    // RPC URL keys là secret keys (DPAPI). Generic RPC_URL_* luôn được đồng bộ theo mạng đang chọn
    // để backend/legacy fallback không dùng lại endpoint của mạng khác.
    let stored_rpc_primary = protect_secret_for_storage("RPC_URL_PRIMARY", rpc_primary)?;
    let stored_rpc_fallback = protect_secret_for_storage("RPC_URL_FALLBACK", rpc_fallback)?;
    updates.insert("RPC_URL_PRIMARY".to_string(), stored_rpc_primary);
    updates.insert("RPC_URL_FALLBACK".to_string(), stored_rpc_fallback);
    let clear_solana_fallback_2 = if net == "Solana" {
        let stored_sol_primary = protect_secret_for_storage("SOLANA_RPC_PRIMARY", rpc_primary)?;
        let stored_sol_fallback =
            protect_secret_for_storage("SOLANA_RPC_FALLBACK_1", rpc_fallback)?;
        updates.insert("SOLANA_RPC_PRIMARY".to_string(), stored_sol_primary);
        updates.insert(
            "SOLANA_RPC_FALLBACK_1".to_string(),
            stored_sol_fallback.clone(),
        );
        // Đồng bộ alias legacy SOLANA_RPC_FALLBACK (không hậu tố) với fallback hiện tại.
        updates.insert("SOLANA_RPC_FALLBACK".to_string(), stored_sol_fallback);
        rpc_fallback.is_empty()
    } else {
        false
    };
    updates.insert(
        "ARB_RPC_PRIMARY".to_string(),
        protect_secret_for_storage("ARB_RPC_PRIMARY", arb_rpc_primary)?,
    );
    updates.insert(
        "ARB_RPC_FALLBACK_1".to_string(),
        protect_secret_for_storage("ARB_RPC_FALLBACK_1", arb_rpc_fallback_1)?,
    );
    updates.insert(
        "ARB_RPC_FALLBACK_2".to_string(),
        protect_secret_for_storage("ARB_RPC_FALLBACK_2", arb_rpc_fallback_2)?,
    );
    updates.insert("SUPABASE_URL".to_string(), supabase_url.to_string());
    updates.insert("SUPABASE_ANON_KEY".to_string(), supabase_anon_key.to_string());
    updates.insert(
        "ATH_LICENSE_KEY".to_string(),
        input.ath_license_key.trim().to_ascii_uppercase(),
    );
    let cap_mode = if input.v3_capital_mode.trim().eq_ignore_ascii_case("MANUAL") {
        "MANUAL"
    } else {
        "AUTO"
    };
    updates.insert("V3_CAPITAL_MODE".to_string(), cap_mode.to_string());
    updates.insert("V3_TRADING_PAIR".to_string(), v3_trading_pair.to_string());
    updates.insert(
        "V3_STRATEGY_PROFILE".to_string(),
        v3_strategy_profile.to_string(),
    );
    if !input.v3_order_size_pct.trim().is_empty() {
        updates.insert(
            "V3_ORDER_SIZE_PCT".to_string(),
            input.v3_order_size_pct.trim().to_string(),
        );
    }
    updates.insert("DASHBOARD_HOST".to_string(), host.to_string());
    updates.insert("DASHBOARD_PORT".to_string(), port_num.to_string());
    updates.insert(
        "DASHBOARD_AUTH_TOKEN".to_string(),
        protect_secret_for_storage("DASHBOARD_AUTH_TOKEN", input.token.trim())?,
    );

    let tg_token = input.tg_token.trim();
    if !is_masked_secret(tg_token) {
        updates.insert(
            "TELEGRAM_BOT_TOKEN".to_string(),
            protect_secret_for_storage("TELEGRAM_BOT_TOKEN", tg_token)?,
        );
    }
    updates.insert("TELEGRAM_CHAT_ID".to_string(), input.tg_chat.trim().to_string());

    let sb_key = input.supabase_service_role_key.trim();
    if !is_masked_secret(sb_key) {
        updates.insert(
            "SUPABASE_SERVICE_ROLE_KEY".to_string(),
            protect_secret_for_storage("SUPABASE_SERVICE_ROLE_KEY", sb_key)?,
        );
    }

    if !input.max_slippage_bps.trim().is_empty() {
        updates.insert("MAX_SLIPPAGE_BPS".to_string(), input.max_slippage_bps.trim().to_string());
    }
    if !input.max_quote_age_ms.trim().is_empty() {
        updates.insert("MAX_QUOTE_AGE_MS".to_string(), input.max_quote_age_ms.trim().to_string());
    }
    if !input.max_feed_dev_bps.trim().is_empty() {
        updates.insert(
            "MAX_FEED_QUOTE_DEVIATION_BPS".to_string(),
            input.max_feed_dev_bps.trim().to_string(),
        );
    }
    if !input.v3_hard_sl_bps.trim().is_empty() {
        updates.insert("V3_HARD_SL_BPS".to_string(), input.v3_hard_sl_bps.trim().to_string());
    }
    if !input.v3_trail_activate_bps.trim().is_empty() {
        updates.insert(
            "V3_TRAIL_ACTIVATE_BPS".to_string(),
            input.v3_trail_activate_bps.trim().to_string(),
        );
    }
    if !input.v3_trail_distance_bps.trim().is_empty() {
        updates.insert(
            "V3_TRAIL_DISTANCE_BPS".to_string(),
            input.v3_trail_distance_bps.trim().to_string(),
        );
    }
    if !input.circuit_breaker_sl_streak.trim().is_empty() {
        updates.insert(
            "CIRCUIT_BREAKER_SL_STREAK".to_string(),
            input.circuit_breaker_sl_streak.trim().to_string(),
        );
    }
    if !input.circuit_breaker_lock_h.trim().is_empty() {
        updates.insert(
            "CIRCUIT_BREAKER_LOCK_H".to_string(),
            input.circuit_breaker_lock_h.trim().to_string(),
        );
    }
    if !input.max_gas_usd_per_tx.trim().is_empty() {
        updates.insert(
            "MAX_GAS_USD_PER_TX".to_string(),
            input.max_gas_usd_per_tx.trim().to_string(),
        );
    }

    let target_vol = input.v4_target_vol_pct.trim();
    updates.insert(
        "V4_TARGET_VOL_PCT".to_string(),
        if target_vol.is_empty() {
            "28.0".to_string()
        } else {
            target_vol.to_string()
        },
    );
    let kelly = input.v4_kelly_fraction.trim();
    updates.insert(
        "V4_KELLY_FRACTION".to_string(),
        if kelly.is_empty() {
            "0.35".to_string()
        } else {
            kelly.to_string()
        },
    );
    updates.insert(
        "SOLANA_JITO_ENABLED".to_string(),
        solana_jito_enabled.to_string(),
    );
    if !enabled_pairs.is_empty() {
        updates.insert("ENABLED_PAIRS".to_string(), enabled_pairs.join(","));
    }

    env.set_many(&updates);
    if clear_solana_fallback_2 {
        env.remove("SOLANA_RPC_FALLBACK_2");
    }

    // Bảo đảm MỌI secret còn plaintext trong `.env` (kể cả SOLANA_PRIVATE_KEY không có trong form,
    // hoặc giá trị cũ được preserve khi UI gửi masked) đều được mã hóa DPAPI trước khi ghi.
    encrypt_remaining_plaintext_secrets(&mut env)?;

    let backup = env.save_atomic(true)?;
    Ok(match backup {
        Some(p) => format!("Đã lưu .env thành công (backup: {})", p.display()),
        None => "Đã lưu .env thành công".to_string(),
    })
}

pub fn clear_private_key(env_path: &Path) -> Result<String, String> {
    let mut env = EnvFile::load(env_path)?;
    env.remove("PRIVATE_KEY");
    env.remove("SOLANA_PRIVATE_KEY");
    let backup = env.save_atomic(true)?;
    Ok(match backup {
        Some(p) => format!(
            "Đã xoá PRIVATE_KEY và SOLANA_PRIVATE_KEY khỏi .env (backup: {})",
            p.display()
        ),
        None => "Đã xoá PRIVATE_KEY và SOLANA_PRIVATE_KEY khỏi .env".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_env_path(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ath_settings_test_{}_{}", name, std::process::id()));
        let _ = fs::create_dir_all(&dir);
        dir.join(".env")
    }

    fn base_input() -> SaveSettingsInput {
        SaveSettingsInput {
            network: "Arbitrum One".to_string(),
            mode: "PAPER".to_string(),
            live_confirm: "".to_string(),
            wallet: "0x0000000000000000000000000000000000000001".to_string(),
            private_key: "".to_string(),
            rpc_primary: "https://arb1.arbitrum.io/rpc".to_string(),
            rpc_fallback: "".to_string(),
            host: "127.0.0.1".to_string(),
            port: "8787".to_string(),
            token: "0123456789abcdef0123456789abcdef".to_string(),
            tg_token: "".to_string(),
            tg_chat: "".to_string(),
            max_slippage_bps: "100".to_string(),
            max_quote_age_ms: "5000".to_string(),
            max_feed_dev_bps: "150".to_string(),
            execution_mode: "PAPER".to_string(),
            strategy_version: "V4".to_string(),
            v3_hard_sl_bps: "350".to_string(),
            v3_trail_activate_bps: "400".to_string(),
            v3_trail_distance_bps: "300".to_string(),
            circuit_breaker_sl_streak: "2".to_string(),
            circuit_breaker_lock_h: "72".to_string(),
            max_gas_usd_per_tx: "0.025".to_string(),
            arb_rpc_primary: "https://arb1.arbitrum.io/rpc".to_string(),
            arb_rpc_fallback_1: "https://arbitrum-one-rpc.publicnode.com".to_string(),
            arb_rpc_fallback_2: "https://1rpc.io/arb".to_string(),
            supabase_url: "".to_string(),
            supabase_service_role_key: "".to_string(),
            supabase_anon_key: "".to_string(),
            ath_license_key: "".to_string(),
            v3_capital_mode: "AUTO".to_string(),
            v3_order_size_pct: "0.95".to_string(),
            v3_trading_pair: "ETH-USDT".to_string(),
            v3_strategy_profile: CANONICAL_V4_STRATEGY_PROFILE.to_string(),
            v4_target_vol_pct: "28.0".to_string(),
            v4_kelly_fraction: "0.35".to_string(),
            solana_jito_enabled: "false".to_string(),
            enabled_pairs: "".to_string(),
        }
    }

    #[test]
    fn test_generate_auth_token_is_32_hex() {
        let tok = generate_auth_token();
        assert_eq!(tok.len(), 32);
        assert!(tok.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn test_rejects_invalid_network_and_non_loopback_host() {
        let path = temp_env_path("net_host");
        let mut inp = base_input();
        inp.network = "Ethereum".to_string();
        assert!(validate_and_save_settings(&path, &inp).is_err());

        inp.network = "Solana".to_string();
        inp.host = "0.0.0.0".to_string();
        assert!(validate_and_save_settings(&path, &inp).is_err());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_fail_closed_on_mismatched_private_key() {
        let path = temp_env_path("mismatch");
        let mut inp = base_input();
        // Private key 0x01 derives 0x7E5F4552091A69125d5DfCb7b8C2659029395Bdf, NOT ...0001
        inp.private_key = "0000000000000000000000000000000000000000000000000000000000000001".to_string();
        let err = validate_and_save_settings(&path, &inp).unwrap_err();
        assert!(err.contains("KHOÁ KHÔNG KHỚP VÍ"));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_save_and_clear_private_key() {
        let path = temp_env_path("save_clear");
        let mut inp = base_input();
        inp.private_key = "0000000000000000000000000000000000000000000000000000000000000001".to_string();
        inp.wallet = "0x7E5F4552091A69125d5DfCb7b8C2659029395Bdf".to_string();
        assert!(validate_and_save_settings(&path, &inp).is_ok());

        let dto = load_settings_dto(&path);
        assert!(dto.has_private_key);
        assert_eq!(dto.wallet, "0x7E5F4552091A69125d5DfCb7b8C2659029395Bdf");

        assert!(clear_private_key(&path).is_ok());
        let dto2 = load_settings_dto(&path);
        assert!(!dto2.has_private_key);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_rejects_bad_rpc_and_safety_caps_and_allows_clearing_optionals() {
        let path = temp_env_path("caps_rpc");
        let mut inp = base_input();
        inp.rpc_primary = "ftp://bad-rpc".to_string();
        assert!(validate_and_save_settings(&path, &inp).is_err());

        inp = base_input();
        inp.max_slippage_bps = "99999".to_string();
        assert!(validate_and_save_settings(&path, &inp).is_err());

        for bad_dev in ["1", "9", "NaN", "5001"] {
            inp = base_input();
            inp.max_feed_dev_bps = bad_dev.to_string();
            let err = validate_and_save_settings(&path, &inp).unwrap_err();
            assert!(err.contains("MAX_FEED_QUOTE_DEVIATION_BPS"), "{bad_dev}: {err}");
        }
        inp = base_input();
        inp.max_feed_dev_bps = "10".to_string();
        assert!(validate_and_save_settings(&path, &inp).is_ok());

        inp = base_input();
        inp.tg_token = "123:abc".to_string();
        inp.rpc_fallback = "https://fallback.example.com".to_string();
        assert!(validate_and_save_settings(&path, &inp).is_ok());

        let dto_saved = load_settings_dto(&path);
        assert_eq!(dto_saved.tg_token, MASKED_KEY);
        assert!(dto_saved.has_tg_token);

        // Secret được mã hóa DPAPI trước khi ghi .env; DTO chỉ trả masked.
        let stored_tg = EnvFile::load(&path)
            .unwrap()
            .get_raw("TELEGRAM_BOT_TOKEN")
            .expect("TELEGRAM_BOT_TOKEN must be stored")
            .to_string();
        assert!(secret_store::is_dpapi(&stored_tg), "TELEGRAM_BOT_TOKEN phải được mã hóa DPAPI");
        assert!(!stored_tg.contains("123:abc"));
        assert_eq!(secret_store::unprotect_secret(&stored_tg).unwrap(), "123:abc");
        let stored_rpc_fallback = EnvFile::load(&path)
            .unwrap()
            .get_raw("RPC_URL_FALLBACK")
            .unwrap()
            .to_string();
        assert!(secret_store::is_dpapi(&stored_rpc_fallback), "RPC_URL_FALLBACK phải mã hóa DPAPI");
        assert_eq!(
            secret_store::unprotect_secret(&stored_rpc_fallback).unwrap(),
            "https://fallback.example.com"
        );
        assert_eq!(dto_saved.rpc_fallback, "https://fallback.example.com");

        // Saving MASKED_KEY preserves existing encrypted TELEGRAM_BOT_TOKEN in .env
        inp.tg_token = MASKED_KEY.to_string();
        assert!(validate_and_save_settings(&path, &inp).is_ok());
        assert_eq!(
            EnvFile::load(&path).unwrap().get_raw("TELEGRAM_BOT_TOKEN"),
            Some(stored_tg.as_str())
        );

        inp.tg_token = "".to_string();
        inp.rpc_fallback = "".to_string();
        assert!(validate_and_save_settings(&path, &inp).is_ok());
        let dto = load_settings_dto(&path);
        assert_eq!(dto.tg_token, "");
        assert!(!dto.has_tg_token);
        assert_eq!(dto.rpc_fallback, "");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_v3_supabase_and_multi_rpc_validation_and_masking() {
        let path = temp_env_path("v3_cloud");

        let mut bad = base_input();
        bad.execution_mode = "PROD".to_string();
        assert!(validate_and_save_settings(&path, &bad).is_err());

        bad = base_input();
        bad.strategy_version = "V9".to_string();
        assert!(validate_and_save_settings(&path, &bad).is_err());

        bad = base_input();
        bad.arb_rpc_fallback_1 = "ws://arb1.arbitrum.io".to_string();
        assert!(validate_and_save_settings(&path, &bad).is_err());

        bad = base_input();
        bad.v3_hard_sl_bps = "10".to_string();
        assert!(validate_and_save_settings(&path, &bad).is_err());

        bad = base_input();
        bad.max_gas_usd_per_tx = "0".to_string();
        assert!(validate_and_save_settings(&path, &bad).is_err());

        bad = base_input();
        bad.circuit_breaker_sl_streak = "0".to_string();
        assert!(validate_and_save_settings(&path, &bad).is_err());

        bad = base_input();
        bad.supabase_url = "https://user:pass@evil.supabase.co".to_string();
        assert!(validate_and_save_settings(&path, &bad).is_err());

        // Valid V4 + Cloud save with secret masking
        let mut good = base_input();
        good.supabase_url = "https://demo.supabase.co/".to_string();
        good.supabase_service_role_key = "sb_secret_xyz".to_string();
        good.v3_hard_sl_bps = "325".to_string();
        good.v3_trail_activate_bps = "450".to_string();
        good.v3_trail_distance_bps = "275".to_string();
        good.circuit_breaker_sl_streak = "3".to_string();
        good.circuit_breaker_lock_h = "48".to_string();
        good.max_gas_usd_per_tx = "0.02".to_string();
        assert!(validate_and_save_settings(&path, &good).is_ok());

        let dto = load_settings_dto(&path);
        assert_eq!(dto.execution_mode, "PAPER");
        assert_eq!(dto.strategy_version, "V4");
        assert_eq!(dto.supabase_url, "https://demo.supabase.co");
        assert_eq!(dto.supabase_service_role_key, MASKED_KEY);
        assert!(dto.has_supabase_key);
        assert_eq!(dto.v3_hard_sl_bps, "325");
        assert_eq!(dto.circuit_breaker_lock_h, "48");

        let stored_sb = EnvFile::load(&path)
            .unwrap()
            .get_raw("SUPABASE_SERVICE_ROLE_KEY")
            .expect("SUPABASE_SERVICE_ROLE_KEY must be stored")
            .to_string();
        assert!(secret_store::is_dpapi(&stored_sb), "SUPABASE_SERVICE_ROLE_KEY phải mã hóa DPAPI");
        assert!(!stored_sb.contains("sb_secret_xyz"));
        assert_eq!(secret_store::unprotect_secret(&stored_sb).unwrap(), "sb_secret_xyz");

        // Re-saving with MASKED_KEY preserves encrypted SUPABASE_SERVICE_ROLE_KEY in .env
        good.supabase_service_role_key = MASKED_KEY.to_string();
        assert!(validate_and_save_settings(&path, &good).is_ok());
        assert_eq!(
            EnvFile::load(&path).unwrap().get_raw("SUPABASE_SERVICE_ROLE_KEY"),
            Some(stored_sb.as_str())
        );

        // Clearing with empty string removes secret
        good.supabase_service_role_key = "".to_string();
        assert!(validate_and_save_settings(&path, &good).is_ok());
        let cleared = load_settings_dto(&path);
        assert_eq!(cleared.supabase_service_role_key, "");
        assert!(!cleared.has_supabase_key);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_supabase_anon_key_saved_loaded_and_cleared_for_desktop_rls() {
        let path = temp_env_path("supabase_anon");
        let _ = fs::remove_file(&path);
        fs::write(&path, "NETWORK=Arbitrum One\r\nMODE=PAPER\r\n").unwrap();

        let mut inp = base_input();
        inp.supabase_url = "https://demo.supabase.co".to_string();
        inp.supabase_anon_key = "anon-key-value".to_string();
        assert!(validate_and_save_settings(&path, &inp).is_ok());

        let dto = load_settings_dto(&path);
        assert_eq!(dto.supabase_anon_key, "anon-key-value");
        assert!(dto.has_supabase_anon_key);
        assert_eq!(
            EnvFile::load(&path).unwrap().get("SUPABASE_ANON_KEY"),
            Some("anon-key-value")
        );
        // Anon key là khoá công khai cho RLS (không bị DPAPI/che như service_role).
        assert!(!secret_store::is_dpapi(&dto.supabase_anon_key));

        // Legacy JSON thiếu supabaseAnonKey vẫn đọc được (default rỗng), xoá khi gửi rỗng.
        inp.supabase_anon_key = "".to_string();
        assert!(validate_and_save_settings(&path, &inp).is_ok());
        assert_eq!(
            EnvFile::load(&path).unwrap().get("SUPABASE_ANON_KEY"),
            Some("")
        );
        let cleared = load_settings_dto(&path);
        assert_eq!(cleared.supabase_anon_key, "");
        assert!(!cleared.has_supabase_anon_key);

        // Ký tự điều khiển/newline bị từ chối.
        inp.supabase_anon_key = "anon\ninjected=1".to_string();
        assert!(validate_and_save_settings(&path, &inp).is_err());

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_v3_order_size_pct_validation_and_default() {
        let path = temp_env_path("v3_order_size");

        let mut bad = base_input();
        bad.v3_order_size_pct = "0.04".to_string();
        assert!(validate_and_save_settings(&path, &bad).is_err());

        bad.v3_order_size_pct = "0.96".to_string();
        assert!(validate_and_save_settings(&path, &bad).is_err());

        bad.v3_order_size_pct = "abc".to_string();
        assert!(validate_and_save_settings(&path, &bad).is_err());

        let mut good = base_input();
        good.v3_capital_mode = "MANUAL".to_string();
        good.v3_order_size_pct = "0.50".to_string();
        assert!(validate_and_save_settings(&path, &good).is_ok());

        let dto = load_settings_dto(&path);
        assert_eq!(dto.v3_capital_mode, "MANUAL");
        assert_eq!(dto.v3_order_size_pct, "0.50");

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_v3_trading_pair_and_strategy_profile() {
        let path = temp_env_path("v3_pair_profile");

        let mut bad = base_input();
        bad.v3_trading_pair = "DOGE-USDT".to_string();
        assert!(validate_and_save_settings(&path, &bad).is_err());

        bad = base_input();
        bad.v3_strategy_profile = "AGGRESSIVE".to_string();
        assert!(validate_and_save_settings(&path, &bad).is_err());

        // Legacy strategy profiles are rejected on save with a clear error.
        for legacy in ["HYBRID", "TREND_ONLY", "GRID", "SPOT_GRID"] {
            let mut legacy_inp = base_input();
            legacy_inp.v3_strategy_profile = legacy.to_string();
            let err = validate_and_save_settings(&path, &legacy_inp).unwrap_err();
            assert!(err.contains("V3_STRATEGY_PROFILE"), "{legacy}: {err}");
            assert!(err.contains("ROTATION_1D"), "{legacy}: {err}");
        }

        let mut good = base_input();
        good.v3_trading_pair = "BTC-USDT".to_string();
        good.v3_strategy_profile = "ROTATION_1D".to_string();
        assert!(validate_and_save_settings(&path, &good).is_ok());

        let dto = load_settings_dto(&path);
        assert_eq!(dto.v3_trading_pair, "BTC-USDT");
        assert_eq!(dto.v3_strategy_profile, "ROTATION_1D");

        good.v3_strategy_profile = "".to_string();
        assert!(validate_and_save_settings(&path, &good).is_ok());

        let dto_grid = load_settings_dto(&path);
        assert_eq!(dto_grid.v3_trading_pair, "BTC-USDT");
        assert_eq!(dto_grid.v3_strategy_profile, "ROTATION_1D");

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_v4_defaults_and_legacy_env_backward_compatibility() {
        let path = temp_env_path("v4_defaults");

        // Legacy V3 .env missing STRATEGY_VERSION and all V4 keys -> defaults to V4 / 28.0
        fs::write(&path, "NETWORK=Arbitrum One\nMODE=PAPER\n").unwrap();
        let dto_missing = load_settings_dto(&path);
        assert_eq!(dto_missing.strategy_version, "V4");
        assert_eq!(dto_missing.v3_strategy_profile, "ROTATION_1D");
        assert_eq!(dto_missing.v4_target_vol_pct, "28.0");
        assert_eq!(dto_missing.v4_kelly_fraction, "0.35");
        assert!(!dto_missing.solana_jito_enabled);

        // Legacy V2/V3/HYBRID/TREND_ONLY/GRID values normalize safely to V4/ROTATION_1D on load.
        for legacy_env in [
            "NETWORK=Arbitrum One\nMODE=PAPER\nSTRATEGY_VERSION=V3\n",
            "NETWORK=Arbitrum One\nMODE=PAPER\nSTRATEGY_VERSION=V2\nV3_STRATEGY_PROFILE=TREND_ONLY\n",
            "NETWORK=Arbitrum One\nMODE=PAPER\nV3_STRATEGY_PROFILE=HYBRID\n",
            "NETWORK=Arbitrum One\nMODE=PAPER\nV3_STRATEGY_PROFILE=GRID\n",
            "NETWORK=Arbitrum One\nMODE=PAPER\nV3_STRATEGY_PROFILE=SPOT_GRID\n",
        ] {
            fs::write(&path, legacy_env).unwrap();
            let dto_legacy = load_settings_dto(&path);
            assert_eq!(dto_legacy.strategy_version, "V4", "{legacy_env}");
            assert_eq!(dto_legacy.v3_strategy_profile, "ROTATION_1D", "{legacy_env}");
        }

        // Legacy JSON SaveSettingsInput omitting V4 fields defaults cleanly
        let legacy_json = r#"{
            "network": "Arbitrum One",
            "mode": "PAPER",
            "liveConfirm": "",
            "wallet": "",
            "privateKey": "",
            "rpcPrimary": "https://arb1.arbitrum.io/rpc",
            "rpcFallback": "",
            "host": "127.0.0.1",
            "port": "8787",
            "token": "0123456789abcdef0123456789abcdef",
            "tgToken": "",
            "tgChat": "",
            "maxSlippageBps": "100",
            "maxQuoteAgeMs": "5000",
            "maxFeedDevBps": "150"
        }"#;
        let parsed: SaveSettingsInput = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(parsed.strategy_version, "V4");
        assert_eq!(parsed.v4_target_vol_pct, "28.0");
        assert_eq!(parsed.v4_kelly_fraction, "0.35");
        assert_eq!(parsed.solana_jito_enabled, "false");

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_v4_strategy_version_vol_kelly_jito_validation_and_persistence() {
        let path = temp_env_path("v4_persist");

        // Reject invalid/legacy strategy versions: only V4 is accepted.
        for invalid_ver in ["V1", "V2", "V3", "V5"] {
            let mut bad = base_input();
            bad.strategy_version = invalid_ver.to_string();
            let err = validate_and_save_settings(&path, &bad).unwrap_err();
            assert!(err.contains("STRATEGY_VERSION"), "{invalid_ver}: {err}");
            assert!(err.contains("V4"), "{invalid_ver}: {err}");
        }

        // Reject invalid V4_TARGET_VOL_PCT
        for invalid_vol in ["4.9", "60.1", "NaN", "abc"] {
            let mut bad = base_input();
            bad.v4_target_vol_pct = invalid_vol.to_string();
            assert!(validate_and_save_settings(&path, &bad).is_err());
        }

        // Reject invalid V4_KELLY_FRACTION
        for invalid_kelly in ["0.04", "1.01", "inf"] {
            let mut bad = base_input();
            bad.v4_kelly_fraction = invalid_kelly.to_string();
            assert!(validate_and_save_settings(&path, &bad).is_err());
        }

        // Reject invalid SOLANA_JITO_ENABLED
        let mut bad_jito = base_input();
        bad_jito.solana_jito_enabled = "maybe".to_string();
        assert!(validate_and_save_settings(&path, &bad_jito).is_err());

        // Accept V4 and bool/string jito deserialization
        let mut good = base_input();
        good.strategy_version = "V4".to_string();
        good.v4_target_vol_pct = "22.5".to_string();
        good.v4_kelly_fraction = "0.40".to_string();
        good.solana_jito_enabled = "true".to_string();
        assert!(validate_and_save_settings(&path, &good).is_ok());

        let env = EnvFile::load(&path).unwrap();
        assert_eq!(env.get("STRATEGY_VERSION"), Some("V4"));
        assert_eq!(env.get("V4_TARGET_VOL_PCT"), Some("22.5"));
        assert_eq!(env.get("V4_KELLY_FRACTION"), Some("0.40"));
        assert_eq!(env.get("SOLANA_JITO_ENABLED"), Some("true"));
        assert_eq!(env.get("V3_STRATEGY_PROFILE"), Some("ROTATION_1D"));

        let dto = load_settings_dto(&path);
        assert_eq!(dto.strategy_version, "V4");
        assert_eq!(dto.v4_target_vol_pct, "22.5");
        assert_eq!(dto.v4_kelly_fraction, "0.40");
        assert!(dto.solana_jito_enabled);

        // JSON boolean solanaJitoEnabled deserializes cleanly
        let json_bool = r#"{
            "network": "Solana",
            "mode": "PAPER",
            "liveConfirm": "",
            "wallet": "",
            "privateKey": "",
            "rpcPrimary": "https://api.mainnet-beta.solana.com",
            "rpcFallback": "",
            "host": "127.0.0.1",
            "port": "8787",
            "token": "0123456789abcdef0123456789abcdef",
            "tgToken": "",
            "tgChat": "",
            "maxSlippageBps": "100",
            "maxQuoteAgeMs": "5000",
            "maxFeedDevBps": "150",
            "strategyVersion": "V4",
            "v4TargetVolPct": "25.5",
            "v4KellyFraction": "0.50",
            "solanaJitoEnabled": true
        }"#;
        let parsed_bool: SaveSettingsInput = serde_json::from_str(json_bool).unwrap();
        assert_eq!(parsed_bool.solana_jito_enabled, "true");
        assert!(validate_and_save_settings(&path, &parsed_bool).is_ok());
        assert!(load_settings_dto(&path).solana_jito_enabled);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_v4_live_confirm_and_key_masking_remain_fail_closed() {
        let path = temp_env_path("v4_security");
        let mut inp = base_input();
        inp.strategy_version = "V4".to_string();
        inp.mode = "LIVE".to_string();
        inp.execution_mode = "LIVE".to_string();
        inp.live_confirm = "".to_string();
        let err_confirm = validate_and_save_settings(&path, &inp).unwrap_err();
        assert!(err_confirm.contains("CONFIRM_LIVE"));

        inp.live_confirm = "CONFIRM_LIVE".to_string();
        inp.private_key = "0000000000000000000000000000000000000000000000000000000000000001".to_string();
        let err_key = validate_and_save_settings(&path, &inp).unwrap_err();
        assert!(err_key.contains("KHOÁ KHÔNG KHỚP VÍ"));

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_ensure_first_run_env_bootstraps_and_fills_token_and_multipair() {
        let env_path = temp_env_path("first_run_bootstrap");
        let root = env_path.parent().unwrap().to_path_buf();
        let _ = fs::remove_file(&env_path);
        fs::write(
            root.join(".env.example"),
            "NETWORK=Solana\nMODE=PAPER\nV3_TRADING_PAIR=CBBTC-USDT\nENABLED_PAIRS=CBBTC-USDT,NVDAX-USDT,SPCX-USDT,ANT-USDT\nDASHBOARD_AUTH_TOKEN=\n",
        )
        .unwrap();

        let paths = ProjectPaths {
            root_dir: root.clone(),
            env_path: env_path.clone(),
            core_exe: Some(root.join("ath_bot.exe")),
        };
        let changed = ensure_first_run_env(&paths).unwrap();
        assert!(changed);
        assert!(env_path.is_file());

        let dto = load_settings_dto(&env_path);
        assert_eq!(dto.network, "Solana");
        assert_eq!(dto.v3_trading_pair, "CBBTC-USDT");
        assert_eq!(dto.enabled_pairs, "CBBTC-USDT,NVDAX-USDT,SPCX-USDT,ANT-USDT");
        assert_eq!(dto.token.len(), 32);
        assert_eq!(dto.max_slippage_bps, "50");
        assert_eq!(dto.v4_target_vol_pct, "28.0");
        let stored_token = EnvFile::load(&env_path)
            .unwrap()
            .get_raw("DASHBOARD_AUTH_TOKEN")
            .unwrap()
            .to_string();
        assert!(secret_store::is_dpapi(&stored_token), "token first-run phải lưu dạng dpapi");
        assert!(!stored_token.contains(&dto.token));
        assert_eq!(secret_store::unprotect_secret(&stored_token).unwrap(), dto.token);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_v3_trading_pair_rejects_cross_network_and_unknown_pairs() {
        let path = temp_env_path("pair_allowlist_cross");
        let _ = fs::remove_file(&path);

        // Solana + ETH-USDT (previously accepted cross-network) MUST be rejected.
        let mut sol_bad = base_input();
        sol_bad.network = "Solana".to_string();
        sol_bad.wallet = "".to_string();
        sol_bad.rpc_primary = "https://api.mainnet-beta.solana.com".to_string();
        sol_bad.v3_trading_pair = "ETH-USDT".to_string();
        let err = validate_and_save_settings(&path, &sol_bad).unwrap_err();
        assert!(err.contains("không được phép trên mạng Solana"), "{err}");
        assert!(!path.exists(), "invalid settings must not write .env");

        for bad_pair in ["BTC-USDT", "ARB-USDT", "LINK-USDT", "DOGE-USDT", "SPCX-USDC"] {
            let mut inp = sol_bad.clone();
            inp.v3_trading_pair = bad_pair.to_string();
            let err = validate_and_save_settings(&path, &inp).unwrap_err();
            assert!(err.contains("không được phép trên mạng Solana"), "{bad_pair}: {err}");
            assert!(!path.exists());
        }

        // Arbitrum One + Solana-only / non-executable pairs MUST be rejected.
        for bad_pair in [
            "CBBTC-USDT",
            "NVDAX-USDT",
            "SPCX-USDT",
            "ANT-USDT",
            "AAPLX-USDT",
            "TSLAX-USDT",
            "CRCLX-USDT",
            "SOL-USDT",
            "ARB-USDT",
            "LINK-USDT",
            "DOGE-USDT",
        ] {
            let mut inp = base_input();
            inp.v3_trading_pair = bad_pair.to_string();
            let err = validate_and_save_settings(&path, &inp).unwrap_err();
            assert!(err.contains("không được phép trên mạng Arbitrum One"), "{bad_pair}: {err}");
            assert!(!path.exists());
        }

        // All allowlisted pairs per network are accepted (case-insensitive).
        for pair in SOLANA_ALLOWED_PAIRS {
            let mut inp = sol_bad.clone();
            inp.v3_trading_pair = pair.to_ascii_lowercase();
            assert!(validate_and_save_settings(&path, &inp).is_ok(), "solana pair {pair}");
            assert_eq!(EnvFile::load(&path).unwrap().get("V3_TRADING_PAIR"), Some(*pair));
        }
        for pair in ARBITRUM_ALLOWED_PAIRS {
            let mut inp = base_input();
            inp.v3_trading_pair = pair.to_ascii_lowercase();
            assert!(validate_and_save_settings(&path, &inp).is_ok(), "arbitrum pair {pair}");
            assert_eq!(EnvFile::load(&path).unwrap().get("V3_TRADING_PAIR"), Some(*pair));
        }

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_enabled_pairs_validated_deduped_and_not_overwritten_when_empty() {
        let path = temp_env_path("enabled_pairs_guard");
        let _ = fs::remove_file(&path);

        // Arbitrum: lowercase + duplicates + spaces normalize to canonical deduped list.
        let mut inp = base_input();
        inp.enabled_pairs = " eth-usdt, btc-usdt ,ETH-USDT, eth-usdt ".to_string();
        assert!(validate_and_save_settings(&path, &inp).is_ok());
        assert_eq!(
            EnvFile::load(&path).unwrap().get("ENABLED_PAIRS"),
            Some("ETH-USDT,BTC-USDT")
        );

        // Empty / whitespace-only input MUST NOT overwrite existing ENABLED_PAIRS.
        for empty in ["", "   ", " , , "] {
            inp.enabled_pairs = empty.to_string();
            assert!(validate_and_save_settings(&path, &inp).is_ok());
            assert_eq!(
                EnvFile::load(&path).unwrap().get("ENABLED_PAIRS"),
                Some("ETH-USDT,BTC-USDT"),
                "empty input {empty:?} must keep existing value"
            );
        }

        // Cross-network / unknown / alias pairs (kể cả SOL/ARB/LINK không còn trên Arbitrum) rejected.
        for bad_pairs in [
            "ETH-USDT,CBBTC-USDT",
            "ETH-USDT,NVDAX-USDT",
            "SOL-USDT,SPCX-USDT",
            "ETH-USDT,SOL-USDT",
            "ETH-USDT,ARB-USDT",
            "ETH-USDT,LINK-USDT",
            "ETH-USDT,DOGE-USDT",
            "ETH-USDT,SPCX-USDC",
        ] {
            let mut bad = inp.clone();
            bad.enabled_pairs = bad_pairs.to_string();
            let err = validate_and_save_settings(&path, &bad).unwrap_err();
            assert!(err.contains("ENABLED_PAIRS"), "{bad_pairs}: {err}");
            assert!(err.contains("không được phép trên mạng Arbitrum One"), "{bad_pairs}: {err}");
            assert_eq!(
                EnvFile::load(&path).unwrap().get("ENABLED_PAIRS"),
                Some("ETH-USDT,BTC-USDT")
            );
        }

        // Solana: accepts allowed pairs (up to MAX_ENABLED_PAIRS), rejects Arbitrum-only ETH-USDT.
        let mut sol = base_input();
        sol.network = "Solana".to_string();
        sol.wallet = "".to_string();
        sol.rpc_primary = "https://api.mainnet-beta.solana.com".to_string();
        sol.v3_trading_pair = "CBBTC-USDT".to_string();
        sol.enabled_pairs =
            "cbbtc-usdt, nvdax-usdt, spcx-usdt, ant-usdt, sol-usdt, cbbtc-usdt".to_string();
        assert!(validate_and_save_settings(&path, &sol).is_ok());
        assert_eq!(
            EnvFile::load(&path).unwrap().get("ENABLED_PAIRS"),
            Some("CBBTC-USDT,NVDAX-USDT,SPCX-USDT,ANT-USDT,SOL-USDT")
        );

        // Verified xStock pairs validate, normalize, dedupe; cho phép chọn nhiều cặp (không còn cap 5).
        sol.enabled_pairs =
            " aaplx-usdt, msftx-usdt, tslax-usdt, googlx-usdt, amznx-usdt, aaplx-usdt ".to_string();
        assert!(validate_and_save_settings(&path, &sol).is_ok());
        assert_eq!(
            EnvFile::load(&path).unwrap().get("ENABLED_PAIRS"),
            Some("AAPLX-USDT,MSFTX-USDT,TSLAX-USDT,GOOGLX-USDT,AMZNX-USDT")
        );
        sol.enabled_pairs = "AAPLX-USDT,MSFTX-USDT,TSLAX-USDT,GOOGLX-USDT,AMZNX-USDT,METAX-USDT"
            .to_string();
        assert!(validate_and_save_settings(&path, &sol).is_ok());
        assert_eq!(
            EnvFile::load(&path).unwrap().get("ENABLED_PAIRS"),
            Some("AAPLX-USDT,MSFTX-USDT,TSLAX-USDT,GOOGLX-USDT,AMZNX-USDT,METAX-USDT")
        );
        // Toàn bộ 17 cặp Solana cùng lúc phải lưu được.
        sol.enabled_pairs = SOLANA_ALLOWED_PAIRS.join(",");
        assert!(validate_and_save_settings(&path, &sol).is_ok());
        assert_eq!(
            EnvFile::load(&path).unwrap().get("ENABLED_PAIRS"),
            Some(SOLANA_ALLOWED_PAIRS.join(",").as_str())
        );

        sol.enabled_pairs = "SOL-USDT,ETH-USDT".to_string();
        let err = validate_and_save_settings(&path, &sol).unwrap_err();
        assert!(err.contains("không được phép trên mạng Solana"), "{err}");
        assert_eq!(
            EnvFile::load(&path).unwrap().get("ENABLED_PAIRS"),
            Some(SOLANA_ALLOWED_PAIRS.join(",").as_str())
        );

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn solana_allowlist_covers_all_verified_xstocks_without_rotation_cap() {
        for pair in [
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
        ] {
            assert!(SOLANA_ALLOWED_PAIRS.contains(&pair), "missing Solana pair {pair}");
            assert_eq!(
                validate_pair_for_network("Solana", pair).unwrap(),
                pair,
                "Solana pair {pair} rejected"
            );
        }
        let all_sol = SOLANA_ALLOWED_PAIRS.join(",");
        assert_eq!(
            validate_enabled_pairs_for_network("Solana", &all_sol).unwrap().len(),
            SOLANA_ALLOWED_PAIRS.len()
        );
        assert_eq!(ARBITRUM_ALLOWED_PAIRS, &["ETH-USDT", "BTC-USDT"]);
    }

    #[test]
    fn test_load_settings_dto_pair_fallback_respects_network() {
        let path = temp_env_path("dto_pair_network");
        fs::write(
            &path,
            "NETWORK=Solana\nMODE=PAPER\nV3_TRADING_PAIR=ETH-USDT\n",
        )
        .unwrap();
        let dto = load_settings_dto(&path);
        assert_eq!(dto.network, "Solana");
        assert_eq!(dto.v3_trading_pair, "CBBTC-USDT");

        fs::write(
            &path,
            "NETWORK=Arbitrum One\nMODE=PAPER\nV3_TRADING_PAIR=CBBTC-USDT\n",
        )
        .unwrap();
        let dto_arb = load_settings_dto(&path);
        assert_eq!(dto_arb.v3_trading_pair, "ETH-USDT");

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_save_encrypts_secrets_with_dpapi_and_dto_never_leaks_plaintext() {
        let path = temp_env_path("dpapi_save");
        let _ = fs::remove_file(&path);
        // Legacy .env còn plaintext SOLANA_PRIVATE_KEY (không có trong form) phải được mã hóa khi lưu.
        fs::write(
            &path,
            "NETWORK=Arbitrum One\r\nSOLANA_PRIVATE_KEY=solana-legacy-plain-secret\r\n",
        )
        .unwrap();

        let secret_key = "0000000000000000000000000000000000000000000000000000000000000001";
        let mut inp = base_input();
        inp.private_key = secret_key.to_string();
        inp.wallet = "0x7E5F4552091A69125d5DfCb7b8C2659029395Bdf".to_string();
        inp.token = "0123456789abcdef0123456789abcdef".to_string();
        inp.tg_token = "123:tg-plain-secret".to_string();
        inp.supabase_url = "https://demo.supabase.co".to_string();
        inp.supabase_service_role_key = "sb_secret_plain_key".to_string();
        inp.rpc_primary = "https://arb1.arbitrum.io/rpc".to_string();

        assert!(validate_and_save_settings(&path, &inp).is_ok());
        let env = EnvFile::load(&path).unwrap();

        for (key, expected_plain) in [
            ("PRIVATE_KEY", secret_key),
            ("SOLANA_PRIVATE_KEY", "solana-legacy-plain-secret"),
            ("TELEGRAM_BOT_TOKEN", "123:tg-plain-secret"),
            ("SUPABASE_SERVICE_ROLE_KEY", "sb_secret_plain_key"),
            ("DASHBOARD_AUTH_TOKEN", "0123456789abcdef0123456789abcdef"),
        ] {
            let stored = env.get_raw(key).unwrap_or_else(|| panic!("{key} must be stored"));
            assert!(
                secret_store::is_dpapi(stored),
                "{key} phải được mã hóa dpapi:<base64>, nhận: {}",
                &stored[..stored.len().min(12)]
            );
            assert!(!stored.contains(expected_plain), "{key} không được chứa plaintext");
            assert_eq!(
                secret_store::unprotect_secret(stored).unwrap(),
                expected_plain,
                "{key} roundtrip DPAPI"
            );
        }
        // RPC URL keys giờ cũng là secret-store keys ⇒ mã hóa DPAPI.
        for (key, expected_plain) in [
            ("RPC_URL_PRIMARY", "https://arb1.arbitrum.io/rpc"),
            ("ARB_RPC_PRIMARY", "https://arb1.arbitrum.io/rpc"),
            ("ARB_RPC_FALLBACK_1", "https://arbitrum-one-rpc.publicnode.com"),
            ("ARB_RPC_FALLBACK_2", "https://1rpc.io/arb"),
        ] {
            let stored = env
                .get_raw(key)
                .unwrap_or_else(|| panic!("{key} must be stored"));
            assert!(secret_store::is_dpapi(stored), "{key} phải mã hóa DPAPI");
            assert!(!stored.contains(expected_plain), "{key} không được chứa plaintext");
            assert_eq!(secret_store::unprotect_secret(stored).unwrap(), expected_plain);
        }

        // DTO giải mã token/RPC trong RAM để UI/auth dùng được, không trả ciphertext.
        let dto = load_settings_dto(&path);
        assert!(dto.has_private_key);
        assert!(dto.has_tg_token);
        assert!(dto.has_supabase_key);
        assert_eq!(dto.tg_token, MASKED_KEY);
        assert_eq!(dto.supabase_service_role_key, MASKED_KEY);
        assert_eq!(dto.token, "0123456789abcdef0123456789abcdef");
        assert_eq!(dto.rpc_primary, "https://arb1.arbitrum.io/rpc");
        let dto_json = serde_json::to_string(&dto).unwrap();
        for plain in [
            secret_key,
            "solana-legacy-plain-secret",
            "123:tg-plain-secret",
            "sb_secret_plain_key",
            "dpapi:",
        ] {
            assert!(!dto_json.contains(plain), "DTO leak secret material: {plain}");
        }

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_legacy_plaintext_env_readable_and_migrated_on_next_save() {
        let path = temp_env_path("dpapi_legacy_migrate");
        let _ = fs::remove_file(&path);
        let secret_key = "0000000000000000000000000000000000000000000000000000000000000001";
        fs::write(
            &path,
            format!(
                "NETWORK=Arbitrum One\r\nMODE=PAPER\r\nWALLET_ADDRESS=0x7E5F4552091A69125d5DfCb7b8C2659029395Bdf\r\nPRIVATE_KEY={secret_key}\r\nSOLANA_PRIVATE_KEY=legacy-sol-secret\r\nTELEGRAM_BOT_TOKEN=123:legacy-tg\r\nDASHBOARD_AUTH_TOKEN=legacy-dashboard-token\r\nRPC_URL_PRIMARY=https://arb1.arbitrum.io/rpc\r\n"
            ),
        )
        .unwrap();

        let mut inp = base_input();
        inp.wallet = "0x7E5F4552091A69125d5DfCb7b8C2659029395Bdf".to_string();
        inp.private_key = MASKED_KEY.to_string();
        inp.token = "legacy-dashboard-token".to_string();
        inp.tg_token = MASKED_KEY.to_string();
        inp.supabase_service_role_key = MASKED_KEY.to_string();

        // Đọc/validate khoá plaintext cũ được (tương thích ngược) và tự mã hóa khi lưu.
        assert!(validate_and_save_settings(&path, &inp).is_ok());
        let env_after = EnvFile::load(&path).unwrap();
        for (key, expected_plain) in [
            ("PRIVATE_KEY", secret_key),
            ("SOLANA_PRIVATE_KEY", "legacy-sol-secret"),
            ("TELEGRAM_BOT_TOKEN", "123:legacy-tg"),
            ("DASHBOARD_AUTH_TOKEN", "legacy-dashboard-token"),
            ("RPC_URL_PRIMARY", "https://arb1.arbitrum.io/rpc"),
        ] {
            let stored = env_after.get_raw(key).unwrap();
            assert!(secret_store::is_dpapi(stored), "{key} phải được mã hóa");
            assert_eq!(secret_store::unprotect_secret(stored).unwrap(), expected_plain);
        }
        let stored_private = env_after.get_raw("PRIVATE_KEY").unwrap().to_string();
        let stored_tg = env_after.get_raw("TELEGRAM_BOT_TOKEN").unwrap().to_string();

        // Lưu lại khi UI gửi masked/****: giải mã DPAPI để validate ví, không mã hóa lại (idempotent).
        for masked in [MASKED_KEY, "****"] {
            inp.private_key = masked.to_string();
            inp.tg_token = masked.to_string();
            assert!(validate_and_save_settings(&path, &inp).is_ok());
            let env_again = EnvFile::load(&path).unwrap();
            assert_eq!(env_again.get_raw("PRIVATE_KEY"), Some(stored_private.as_str()));
            assert_eq!(env_again.get_raw("TELEGRAM_BOT_TOKEN"), Some(stored_tg.as_str()));
        }

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_encrypt_helpers_idempotent_skip_empty_masked_and_dpapi() {
        assert_eq!(protect_secret_for_storage("TELEGRAM_BOT_TOKEN", "").unwrap(), "");
        assert_eq!(
            protect_secret_for_storage("TELEGRAM_BOT_TOKEN", MASKED_KEY).unwrap(),
            MASKED_KEY
        );
        assert_eq!(protect_secret_for_storage("TELEGRAM_BOT_TOKEN", "****").unwrap(), "****");

        let protected = protect_secret_for_storage("TELEGRAM_BOT_TOKEN", "123:abc").unwrap();
        assert!(secret_store::is_dpapi(&protected));
        assert!(!protected.contains("123:abc"));
        // Không mã hóa hai lần giá trị đã dpapi.
        assert_eq!(
            protect_secret_for_storage("TELEGRAM_BOT_TOKEN", &protected).unwrap(),
            protected
        );
        assert_eq!(secret_store::unprotect_secret(&protected).unwrap(), "123:abc");

        // Lưu input đã là dpapi: ghi nguyên trạng, không bọc lại lần nữa.
        let path = temp_env_path("dpapi_already");
        let _ = fs::remove_file(&path);
        let mut inp = base_input();
        inp.tg_token = protected.clone();
        assert!(validate_and_save_settings(&path, &inp).is_ok());
        assert_eq!(
            EnvFile::load(&path).unwrap().get_raw("TELEGRAM_BOT_TOKEN"),
            Some(protected.as_str())
        );

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_malformed_dpapi_secret_fails_closed_without_leaking_value() {
        let path = temp_env_path("dpapi_malformed");
        let _ = fs::remove_file(&path);
        let broken = "dpapi:%%%not-base64%%%";
        fs::write(
            &path,
            format!(
                "NETWORK=Arbitrum One\r\nWALLET_ADDRESS=0x7E5F4552091A69125d5DfCb7b8C2659029395Bdf\r\nPRIVATE_KEY={broken}\r\n"
            ),
        )
        .unwrap();
        let mut inp = base_input();
        inp.wallet = "0x7E5F4552091A69125d5DfCb7b8C2659029395Bdf".to_string();
        let err = validate_and_save_settings(&path, &inp).unwrap_err();
        assert!(err.contains("PRIVATE_KEY"), "{err}");
        assert!(!err.contains("%%%"), "error must not leak ciphertext: {err}");
        assert_eq!(
            EnvFile::load(&path).unwrap().get("PRIVATE_KEY"),
            Some(broken),
            "failed validation must not rewrite .env"
        );
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    fn solana_key_and_wallet() -> (String, String) {
        let key = bs58::encode([7u8; 32]).into_string();
        let wallet = derive_address("Solana", &key).unwrap();
        (key, wallet)
    }

    #[test]
    fn test_solana_network_syncs_solana_key_rpc_dpapi_and_clear_removes_both() {
        let path = temp_env_path("solana_sync");
        let _ = fs::remove_dir_all(path.parent().unwrap());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            "NETWORK=Solana\r\nMODE=PAPER\r\nSOLANA_RPC_FALLBACK_2=https://sol-fb2.example/LEGACY_SECRET\r\n",
        )
        .unwrap();

        let (sol_key, sol_wallet) = solana_key_and_wallet();
        let token = "fedcba9876543210fedcba9876543210";
        let primary = "https://api.mainnet-beta.solana.com";
        let fallback = "https://solana-rpc.publicnode.com";
        let mut inp = base_input();
        inp.network = "Solana".to_string();
        inp.wallet = sol_wallet.clone();
        inp.private_key = sol_key.clone();
        inp.rpc_primary = primary.to_string();
        inp.rpc_fallback = fallback.to_string();
        inp.token = token.to_string();
        inp.v3_trading_pair = "CBBTC-USDT".to_string();

        assert!(validate_and_save_settings(&path, &inp).is_ok());
        let env = EnvFile::load(&path).unwrap();
        let raw_sol_key = env.get_raw("SOLANA_PRIVATE_KEY").expect("SOLANA_PRIVATE_KEY").to_string();
        assert!(secret_store::is_dpapi(&raw_sol_key));
        assert!(!raw_sol_key.contains(&sol_key));
        assert_eq!(secret_store::unprotect_secret(&raw_sol_key).unwrap(), sol_key);
        assert_eq!(env.get_raw("PRIVATE_KEY"), None, "Solana không ghi nhầm PRIVATE_KEY");

        for (key, expected_plain) in [
            ("SOLANA_RPC_PRIMARY", primary),
            ("SOLANA_RPC_FALLBACK_1", fallback),
            ("SOLANA_RPC_FALLBACK", fallback),
            ("RPC_URL_PRIMARY", primary),
            ("RPC_URL_FALLBACK", fallback),
            ("DASHBOARD_AUTH_TOKEN", token),
            ("SOLANA_RPC_FALLBACK_2", "https://sol-fb2.example/LEGACY_SECRET"),
        ] {
            let stored = env.get_raw(key).unwrap_or_else(|| panic!("{key} must be stored"));
            assert!(secret_store::is_dpapi(stored), "{key} phải mã hóa DPAPI");
            assert!(!stored.contains(expected_plain), "{key} không được chứa plaintext");
            assert_eq!(secret_store::unprotect_secret(stored).unwrap(), expected_plain);
        }

        let dto = load_settings_dto(&path);
        assert_eq!(dto.network, "Solana");
        assert!(dto.has_private_key);
        assert_eq!(dto.rpc_primary, primary);
        assert_eq!(dto.rpc_fallback, fallback);
        assert_eq!(dto.token, token);

        // Xoá fallback ⇒ xoá luôn fallback_2 cũ để backend không dùng lại endpoint stale.
        inp.rpc_fallback = "".to_string();
        assert!(validate_and_save_settings(&path, &inp).is_ok());
        let env_no_fb = EnvFile::load(&path).unwrap();
        assert_eq!(env_no_fb.get_raw("SOLANA_RPC_FALLBACK_2"), None);
        assert_eq!(env_no_fb.get_raw("SOLANA_RPC_FALLBACK_1"), Some(""));
        assert_eq!(load_settings_dto(&path).rpc_fallback, "");

        // clear_private_key xoá cả PRIVATE_KEY và SOLANA_PRIVATE_KEY.
        fs::write(
            &path,
            format!(
                "NETWORK=Solana\r\nPRIVATE_KEY=legacy-arb-placeholder\r\nSOLANA_PRIVATE_KEY={raw_sol_key}\r\n"
            ),
        )
        .unwrap();
        assert!(clear_private_key(&path).is_ok());
        let env_cleared = EnvFile::load(&path).unwrap();
        assert_eq!(env_cleared.get_raw("PRIVATE_KEY"), None);
        assert_eq!(env_cleared.get_raw("SOLANA_PRIVATE_KEY"), None);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_solana_legacy_env_keys_are_read_and_migrated_without_failing() {
        let path = temp_env_path("solana_legacy");
        let _ = fs::remove_dir_all(path.parent().unwrap());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let (sol_key, sol_wallet) = solana_key_and_wallet();
        let token = "legacy-token-0123456789abcdef";
        let primary = "https://api.mainnet-beta.solana.com";
        let fallback = "https://solana-rpc.publicnode.com";
        fs::write(
            &path,
            format!(
                "NETWORK=Solana\r\nMODE=PAPER\r\nWALLET_ADDRESS={sol_wallet}\r\nPRIVATE_KEY={sol_key}\r\nRPC_URL_PRIMARY={primary}\r\nSOLANA_RPC_FALLBACK={fallback}\r\nDASHBOARD_AUTH_TOKEN={token}\r\n"
            ),
        )
        .unwrap();

        let dto = load_settings_dto(&path);
        assert_eq!(dto.network, "Solana");
        assert!(dto.has_private_key, "fallback PRIVATE_KEY phải được đọc cho Solana");
        assert_eq!(dto.rpc_primary, primary, "fallback RPC_URL_PRIMARY");
        assert_eq!(dto.rpc_fallback, fallback, "fallback SOLANA_RPC_FALLBACK");
        assert_eq!(dto.token, token);

        let mut inp = base_input();
        inp.network = "Solana".to_string();
        inp.wallet = sol_wallet;
        inp.private_key = MASKED_KEY.to_string();
        inp.rpc_primary = dto.rpc_primary.clone();
        inp.rpc_fallback = dto.rpc_fallback.clone();
        inp.token = dto.token.clone();
        inp.v3_trading_pair = "CBBTC-USDT".to_string();
        assert!(validate_and_save_settings(&path, &inp).is_ok());

        let env = EnvFile::load(&path).unwrap();
        for (key, expected_plain) in [
            ("SOLANA_PRIVATE_KEY", sol_key.as_str()),
            ("SOLANA_RPC_PRIMARY", primary),
            ("SOLANA_RPC_FALLBACK_1", fallback),
            ("DASHBOARD_AUTH_TOKEN", token),
        ] {
            let stored = env.get_raw(key).unwrap_or_else(|| panic!("{key} must be stored"));
            assert!(secret_store::is_dpapi(stored), "{key} phải mã hóa DPAPI");
            assert_eq!(secret_store::unprotect_secret(stored).unwrap(), expected_plain);
        }
        // Legacy PRIVATE_KEY vẫn được giữ và mã hóa DPAPI (clear_private_key sẽ xoá cả hai).
        let raw_legacy = env.get_raw("PRIVATE_KEY").expect("legacy PRIVATE_KEY preserved");
        assert!(secret_store::is_dpapi(raw_legacy));
        assert_eq!(secret_store::unprotect_secret(raw_legacy).unwrap(), sol_key);

        let dto_after = load_settings_dto(&path);
        assert_eq!(dto_after.rpc_primary, primary);
        assert_eq!(dto_after.rpc_fallback, fallback);
        assert_eq!(dto_after.token, token);
        assert!(dto_after.has_private_key);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn test_token_and_rpc_dpapi_roundtrip_and_backup_never_leaks_plaintext() {
        let path = temp_env_path("dpapi_backup_roundtrip");
        let _ = fs::remove_dir_all(path.parent().unwrap());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let secret_key = "0000000000000000000000000000000000000000000000000000000000000001";
        let wallet = "0x7E5F4552091A69125d5DfCb7b8C2659029395Bdf";
        let token = "plain-token-0123456789abcdef";
        let rpc_primary = "https://arb1.arbitrum.io/rpc?key=PLAIN_PRIMARY_KEY";
        let rpc_fallback = "https://fallback.example/rpc?key=PLAIN_FALLBACK_KEY";
        let tg = "123:plain-tg-token";
        let sol_rpc = "https://sol.example/rpc?key=PLAIN_SOLANA_KEY";
        fs::write(
            &path,
            format!(
                "NETWORK=Arbitrum One\r\nMODE=PAPER\r\nWALLET_ADDRESS={wallet}\r\nPRIVATE_KEY={secret_key}\r\nDASHBOARD_AUTH_TOKEN={token}\r\nRPC_URL_PRIMARY={rpc_primary}\r\nRPC_URL_FALLBACK={rpc_fallback}\r\nTELEGRAM_BOT_TOKEN={tg}\r\nSOLANA_RPC_PRIMARY={sol_rpc}\r\n"
            ),
        )
        .unwrap();

        let mut inp = base_input();
        inp.wallet = wallet.to_string();
        inp.private_key = MASKED_KEY.to_string();
        inp.token = token.to_string();
        inp.rpc_primary = rpc_primary.to_string();
        inp.rpc_fallback = rpc_fallback.to_string();
        inp.tg_token = MASKED_KEY.to_string();
        assert!(validate_and_save_settings(&path, &inp).is_ok());

        let env = EnvFile::load(&path).unwrap();
        for (key, expected_plain) in [
            ("DASHBOARD_AUTH_TOKEN", token),
            ("RPC_URL_PRIMARY", rpc_primary),
            ("RPC_URL_FALLBACK", rpc_fallback),
            ("PRIVATE_KEY", secret_key),
            ("TELEGRAM_BOT_TOKEN", tg),
            ("SOLANA_RPC_PRIMARY", sol_rpc),
        ] {
            let stored = env.get_raw(key).unwrap_or_else(|| panic!("{key} must be stored"));
            assert!(secret_store::is_dpapi(stored), "{key} phải mã hóa DPAPI");
            assert!(!stored.contains(expected_plain), "{key} lộ plaintext");
            assert_eq!(secret_store::unprotect_secret(stored).unwrap(), expected_plain);
        }

        let dto = load_settings_dto(&path);
        assert_eq!(dto.token, token);
        assert_eq!(dto.rpc_primary, rpc_primary);
        assert_eq!(dto.rpc_fallback, rpc_fallback);
        assert_eq!(dto.tg_token, MASKED_KEY);

        // Backup tạo bởi save_atomic không được chứa plaintext của bất kỳ secret nào.
        let backup_path = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(".env.bak."))
            })
            .expect("phải có backup .env.bak.*");
        let backup_text = fs::read_to_string(&backup_path).unwrap();
        for plain in [secret_key, token, rpc_primary, rpc_fallback, tg, sol_rpc] {
            assert!(!backup_text.contains(plain), "backup lộ plaintext: {plain}");
        }
        assert!(
            engine::secret_store::detect_plaintext_secrets_in_text(&backup_text).is_empty(),
            "backup phải sạch plaintext"
        );
        let backup_decrypted = engine::secret_store::decrypt_env_text(&backup_text).unwrap();
        assert!(backup_decrypted.contains(&format!("DASHBOARD_AUTH_TOKEN={token}")));
        assert!(backup_decrypted.contains(&format!("RPC_URL_PRIMARY={rpc_primary}")));

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
