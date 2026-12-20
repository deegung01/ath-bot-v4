//! Bảo mật secret của Desktop API (Phase 2.1).
//!
//! - Đọc `.env` có giá trị `dpapi:<base64>` ⇒ giải mã **trong RAM** qua `engine::secret_store`;
//!   plaintext cũ vẫn đọc được để tương thích ngược nhưng bị đánh dấu cảnh báo
//!   [`engine::secret_store::PLAINTEXT_SECRET_DETECTED`] (không bao giờ log giá trị).
//! - Desktop (`CLOUD_MODE=false`) có `SUPABASE_SERVICE_ROLE_KEY` ⇒ cảnh báo rủi ro cao
//!   `serviceRoleInDesktop`; hỗ trợ `SUPABASE_ANON_KEY` + RLS.
//! - `POST /api/security/encrypt-secrets`: mã hóa tại chỗ các secret còn plaintext trong file `.env`
//!   đang dùng thành `dpapi:...`, cập nhật cờ cảnh báo trong `AppState`. Chấp nhận Bearer token
//!   hoặc session cookie HttpOnly (`require_token`) để nút "Mã hóa secret ngay" hoạt động cả khi
//!   Dashboard mở bằng trình duyệt ngoài qua one-time code.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use axum::{
    extract::State,
    http::HeaderMap,
    response::Response,
};
use serde_json::{json, Value};

use crate::app::{bad_request, blocking, ok_json, require_token, server_error, AppState};

/// Mã cảnh báo rủi ro cao khi `SUPABASE_SERVICE_ROLE_KEY` xuất hiện ở chế độ desktop.
pub const SERVICE_ROLE_IN_DESKTOP_CODE: &str = "SERVICE_ROLE_IN_DESKTOP";
/// Tên khoá env Supabase anon (được hỗ trợ thay cho service_role trên desktop).
pub const SUPABASE_ANON_KEY_ENV: &str = "SUPABASE_ANON_KEY";

/// Trạng thái cảnh báo bảo mật của tiến trình API — chỉ chứa **tên khoá**, không bao giờ chứa giá trị.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityStatus {
    /// Tên các khoá secret còn lưu plaintext trong `.env` (desktop).
    pub plaintext_secret_keys: Vec<String>,
    /// `true` khi desktop phát hiện `SUPABASE_SERVICE_ROLE_KEY` (không nên dùng; ưu tiên anon + RLS).
    pub service_role_in_desktop: bool,
    /// `true` khi có `SUPABASE_ANON_KEY` (hợp lệ cho desktop + RLS).
    pub supabase_anon_key_configured: bool,
    /// `true` khi tiến trình có đường dẫn file `.env` đang dùng (có thể mã hóa tại chỗ).
    pub env_path_configured: bool,
    /// Chế độ vận hành lúc chụp trạng thái (`true` = cloud).
    pub cloud_mode: bool,
}

fn env_non_empty(env: &BTreeMap<String, String>, key: &str) -> bool {
    env.get(key)
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
        || std::env::var(key)
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
}

impl SecurityStatus {
    /// Dựng trạng thái từ env **THÔ** (trước khi giải mã) để phát hiện plaintext chính xác.
    pub fn from_raw_env(
        raw_env: &BTreeMap<String, String>,
        cloud_mode: bool,
        env_path_configured: bool,
    ) -> Self {
        let plaintext_secret_keys = if cloud_mode {
            // Cloud: secret là biến môi trường runtime (không có file .env để mã hóa DPAPI).
            Vec::new()
        } else {
            let mut keys: Vec<String> = engine::secret_store::detect_plaintext_secrets(raw_env)
                .into_iter()
                .map(|warning| warning.key)
                .collect();
            keys.sort();
            keys.dedup();
            keys
        };
        Self {
            plaintext_secret_keys,
            service_role_in_desktop: !cloud_mode
                && env_non_empty(raw_env, "SUPABASE_SERVICE_ROLE_KEY"),
            supabase_anon_key_configured: env_non_empty(raw_env, SUPABASE_ANON_KEY_ENV),
            env_path_configured,
            cloud_mode,
        }
    }

    pub fn plaintext_detected(&self) -> bool {
        !self.plaintext_secret_keys.is_empty()
    }

    /// Payload an toàn cho Dashboard (`/api/status`, `/api/config/summary`): camelCase, chỉ tên khoá.
    pub fn to_json(&self) -> Value {
        let mut warnings: Vec<Value> = self
            .plaintext_secret_keys
            .iter()
            .map(|key| {
                json!({
                    "code": engine::secret_store::PLAINTEXT_SECRET_DETECTED,
                    "key": key,
                    "severity": "warning",
                    "message": format!(
                        "{}: {} đang lưu plaintext trong .env. {}",
                        engine::secret_store::PLAINTEXT_SECRET_DETECTED,
                        key,
                        engine::secret_store::ENCRYPT_SECRETS_HINT
                    ),
                })
            })
            .collect();
        if self.service_role_in_desktop {
            warnings.push(json!({
                "code": SERVICE_ROLE_IN_DESKTOP_CODE,
                "key": "SUPABASE_SERVICE_ROLE_KEY",
                "severity": "high",
                "message": "SUPABASE_SERVICE_ROLE_KEY đang được cấu hình trong chế độ desktop — rủi ro cao. Nên dùng SUPABASE_ANON_KEY + Row Level Security (RLS).",
            }));
        }
        json!({
            "plaintextSecretsDetected": self.plaintext_detected(),
            "plaintextSecretKeys": self.plaintext_secret_keys,
            "serviceRoleInDesktop": self.service_role_in_desktop,
            "supabaseAnonKeyConfigured": self.supabase_anon_key_configured,
            "envFileConfigured": self.env_path_configured,
            "encryptionAvailable": cfg!(windows),
            "cloudMode": self.cloud_mode,
            "warnings": warnings,
        })
    }
}

/// Chuẩn bị env cho API từ env **THÔ** đã parse:
/// 1. Chụp cảnh báo plaintext / service_role / anon key trên giá trị thô;
/// 2. Giải mã các giá trị `dpapi:` trong RAM bằng `engine::secret_store::decrypt_env_map`.
///
/// Lỗi giải mã DPAPI ⇒ fail-closed (trả `Err` không kèm giá trị secret).
pub fn prepare_env(
    raw_env: &BTreeMap<String, String>,
    cloud_mode: bool,
    env_path_configured: bool,
) -> Result<(BTreeMap<String, String>, SecurityStatus), String> {
    let security = SecurityStatus::from_raw_env(raw_env, cloud_mode, env_path_configured);
    let decrypted = engine::secret_store::decrypt_env_map(raw_env)
        .map_err(|error| format!("SECRET_DECRYPT_FAILED: {error}"))?;
    Ok((decrypted, security))
}

fn write_env_text_atomic(path: &Path, text: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(".env");
    let tmp_path = parent.join(format!(
        ".{file_name}.tmp-{}-{}",
        std::process::id(),
        crate::auth::random_hex(4)
    ));
    std::fs::write(&tmp_path, text.as_bytes())
        .map_err(|error| format!("ENV_TMP_WRITE_FAILED: {error}"))?;
    match std::fs::rename(&tmp_path, path) {
        Ok(()) => Ok(()),
        Err(rename_error) => match std::fs::copy(&tmp_path, path) {
            Ok(_) => {
                let _ = std::fs::remove_file(&tmp_path);
                Ok(())
            }
            Err(copy_error) => {
                let _ = std::fs::remove_file(&tmp_path);
                Err(format!("ENV_WRITE_FAILED: {rename_error}; {copy_error}"))
            }
        },
    }
}

/// `POST /api/security/encrypt-secrets` — Bearer token hoặc session cookie HttpOnly. Mã hóa tại chỗ
/// các secret plaintext trong file `.env` đang dùng thành `dpapi:...`, cập nhật cờ cảnh báo trong
/// `AppState`.
pub async fn encrypt_secrets_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if let Some(resp) = require_token(&state, &headers) {
        return resp;
    }
    let Some(env_path) = state.env_path.clone() else {
        return bad_request(
            "env_path_unavailable",
            "Không có file .env đang dùng để mã hóa secret (cloud mode hoặc state khởi tạo không có env_path).",
        );
    };
    let result = blocking("encrypt_secrets", move || -> Result<(Vec<String>, Vec<String>), String> {
        let text = std::fs::read_to_string(&env_path)
            .map_err(|error| format!("ENV_READ_FAILED: {error}"))?;
        let raw_before = engine::config::parse_env(&text);
        let encrypted_keys: Vec<String> =
            engine::secret_store::detect_plaintext_secrets(&raw_before)
                .into_iter()
                .map(|warning| warning.key)
                .collect();
        let encrypted_text = engine::secret_store::encrypt_env_text(&text)
            .map_err(|error| format!("SECRET_ENCRYPTION_FAILED: {error}"))?;
        write_env_text_atomic(&env_path, &encrypted_text)?;
        let raw_after = engine::config::parse_env(&encrypted_text);
        let remaining: Vec<String> = engine::secret_store::detect_plaintext_secrets(&raw_after)
            .into_iter()
            .map(|warning| warning.key)
            .collect();
        Ok((encrypted_keys, remaining))
    })
    .await;

    match result {
        Ok(Ok((encrypted_keys, remaining_plaintext_keys))) => {
            let updated_security = {
                let mut guard = state
                    .security
                    .write()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                guard.plaintext_secret_keys = remaining_plaintext_keys.clone();
                guard.env_path_configured = state.env_path.is_some();
                guard.service_role_in_desktop = !state.cloud_mode
                    && (state.env_str("SUPABASE_SERVICE_ROLE_KEY").is_some()
                        || std::env::var("SUPABASE_SERVICE_ROLE_KEY")
                            .map(|v| !v.trim().is_empty())
                            .unwrap_or(false));
                guard.supabase_anon_key_configured = state.env_str(SUPABASE_ANON_KEY_ENV).is_some()
                    || std::env::var(SUPABASE_ANON_KEY_ENV)
                        .map(|v| !v.trim().is_empty())
                        .unwrap_or(false);
                guard.to_json()
            };
            // Invalidate status cache so /api/status reflects new security flags immediately.
            *state.cache.status.lock().await = None;
            ok_json(json!({
                "ok": true,
                "encryptedKeys": encrypted_keys,
                "remainingPlaintextKeys": remaining_plaintext_keys,
                "plaintextSecretsDetected": !remaining_plaintext_keys.is_empty(),
                "security": updated_security,
            }))
        }
        Ok(Err(error)) => server_error("secret_encryption_failed", error),
        Err(error) => server_error("secret_encryption_failed", error),
    }
}
