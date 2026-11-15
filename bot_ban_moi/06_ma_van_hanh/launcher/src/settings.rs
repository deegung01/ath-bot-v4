//! settings.rs — Settings DTO, strict security validation, and atomic .env persistence.
//! Enforces:
//! - NETWORK: Strictly "Arbitrum One" or "Solana".
//! - PRIVATE_KEY: Never sent back to UI; masked as "••••••••" when present; verifies address derivation match (fail-closed).
//! - DASHBOARD_HOST: Strictly loopback ("127.0.0.1", "localhost", "::1").
//! - DASHBOARD_AUTH_TOKEN: 32-hex crypto random token generator.

use std::collections::BTreeMap;
use std::path::Path;

use rand::RngCore;
use serde::{Deserialize, Serialize};

use crate::envfile::EnvFile;
use crate::keys::{derive_address, is_same_address, validate_address_for_network};

pub const MASKED_KEY: &str = "••••••••";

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
}

pub fn generate_auth_token() -> String {
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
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

    let has_private_key = env
        .get("PRIVATE_KEY")
        .map(|k| !k.trim().is_empty())
        .unwrap_or(false);

    let default_rpc = if network == "Solana" {
        "https://api.mainnet-beta.solana.com"
    } else {
        "https://arb1.arbitrum.io/rpc"
    };

    SettingsDto {
        network: network.to_string(),
        mode: mode.to_string(),
        live_confirm: env.get("LIVE_CONFIRM").unwrap_or("").to_string(),
        wallet: env.get("WALLET_ADDRESS").unwrap_or("").to_string(),
        has_private_key,
        rpc_primary: env.get("RPC_URL_PRIMARY").unwrap_or(default_rpc).to_string(),
        rpc_fallback: env.get("RPC_URL_FALLBACK").unwrap_or("").to_string(),
        host: env.get("DASHBOARD_HOST").unwrap_or("127.0.0.1").to_string(),
        port: env.get("DASHBOARD_PORT").unwrap_or("8787").to_string(),
        token: env.get("DASHBOARD_AUTH_TOKEN").unwrap_or("").to_string(),
        tg_token: env.get("TELEGRAM_BOT_TOKEN").unwrap_or("").to_string(),
        tg_chat: env.get("TELEGRAM_CHAT_ID").unwrap_or("").to_string(),
        max_slippage_bps: env.get("MAX_SLIPPAGE_BPS").unwrap_or("100").to_string(),
        max_quote_age_ms: env.get("MAX_QUOTE_AGE_MS").unwrap_or("5000").to_string(),
        max_feed_dev_bps: env
            .get("MAX_FEED_QUOTE_DEVIATION_BPS")
            .unwrap_or("150")
            .to_string(),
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

    let priv_key = input.private_key.trim();
    let is_new_key = !priv_key.is_empty() && priv_key != MASKED_KEY;
    if is_new_key {
        let derived = derive_address(net, priv_key)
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
    }

    let rpc_primary = input.rpc_primary.trim();
    if !rpc_primary.is_empty()
        && !rpc_primary.starts_with("http://")
        && !rpc_primary.starts_with("https://")
    {
        return Err("RPC_URL_PRIMARY phải bắt đầu bằng http:// hoặc https://".to_string());
    }
    let rpc_fallback = input.rpc_fallback.trim();
    if !rpc_fallback.is_empty()
        && !rpc_fallback.starts_with("http://")
        && !rpc_fallback.starts_with("https://")
    {
        return Err("RPC_URL_FALLBACK phải bắt đầu bằng http:// hoặc https://".to_string());
    }

    if !input.max_slippage_bps.trim().is_empty() {
        let v: u32 = input
            .max_slippage_bps
            .trim()
            .parse()
            .map_err(|_| "MAX_SLIPPAGE_BPS phải là số nguyên 1..=5000".to_string())?;
        if !(1..=5000).contains(&v) {
            return Err("MAX_SLIPPAGE_BPS phải nằm trong khoảng 1..=5000".to_string());
        }
    }
    if !input.max_quote_age_ms.trim().is_empty() {
        let v: u32 = input
            .max_quote_age_ms
            .trim()
            .parse()
            .map_err(|_| "MAX_QUOTE_AGE_MS phải là số nguyên 500..=60000".to_string())?;
        if !(500..=60000).contains(&v) {
            return Err("MAX_QUOTE_AGE_MS phải nằm trong khoảng 500..=60000".to_string());
        }
    }
    if !input.max_feed_dev_bps.trim().is_empty() {
        let v: u32 = input
            .max_feed_dev_bps
            .trim()
            .parse()
            .map_err(|_| "MAX_FEED_QUOTE_DEVIATION_BPS phải là số nguyên 1..=5000".to_string())?;
        if !(1..=5000).contains(&v) {
            return Err("MAX_FEED_QUOTE_DEVIATION_BPS phải nằm trong khoảng 1..=5000".to_string());
        }
    }

    if mode == "LIVE" {
        if wallet.is_empty() {
            return Err("Chế độ LIVE bắt buộc phải có WALLET_ADDRESS!".to_string());
        }
        if rpc_primary.is_empty() {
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
    updates.insert("WALLET_ADDRESS".to_string(), wallet.to_string());
    if is_new_key {
        updates.insert("PRIVATE_KEY".to_string(), priv_key.to_string());
    }
    updates.insert("LIVE_CONFIRM".to_string(), input.live_confirm.trim().to_string());
    updates.insert("RPC_URL_PRIMARY".to_string(), rpc_primary.to_string());
    updates.insert("RPC_URL_FALLBACK".to_string(), rpc_fallback.to_string());
    updates.insert("DASHBOARD_HOST".to_string(), host.to_string());
    updates.insert("DASHBOARD_PORT".to_string(), port_num.to_string());
    updates.insert("DASHBOARD_AUTH_TOKEN".to_string(), input.token.trim().to_string());
    updates.insert("TELEGRAM_BOT_TOKEN".to_string(), input.tg_token.trim().to_string());
    updates.insert("TELEGRAM_CHAT_ID".to_string(), input.tg_chat.trim().to_string());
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

    env.set_many(&updates);
    let backup = env.save_atomic(true)?;
    Ok(match backup {
        Some(p) => format!("Đã lưu .env thành công (backup: {})", p.display()),
        None => "Đã lưu .env thành công".to_string(),
    })
}

pub fn clear_private_key(env_path: &Path) -> Result<String, String> {
    let mut env = EnvFile::load(env_path)?;
    env.remove("PRIVATE_KEY");
    let backup = env.save_atomic(true)?;
    Ok(match backup {
        Some(p) => format!("Đã xoá PRIVATE_KEY khỏi .env (backup: {})", p.display()),
        None => "Đã xoá PRIVATE_KEY khỏi .env".to_string(),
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

        inp = base_input();
        inp.tg_token = "123:abc".to_string();
        inp.rpc_fallback = "https://fallback.example.com".to_string();
        assert!(validate_and_save_settings(&path, &inp).is_ok());
        assert_eq!(load_settings_dto(&path).tg_token, "123:abc");

        inp.tg_token = "".to_string();
        inp.rpc_fallback = "".to_string();
        assert!(validate_and_save_settings(&path, &inp).is_ok());
        let dto = load_settings_dto(&path);
        assert_eq!(dto.tg_token, "");
        assert_eq!(dto.rpc_fallback, "");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
