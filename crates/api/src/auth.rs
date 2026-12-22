//! Xác thực phiên ngắn hạn cho Dashboard (Phase 2.2).
//!
//! - `POST /api/auth/issue-code` (Bearer token): tạo **one-time code** sống 30 giây, lưu trong RAM.
//! - `POST /api/auth/exchange`: đổi code lấy **session cookie** `HttpOnly; SameSite=Strict; Path=/`
//!   dùng một lần (code bị xóa sau khi đổi), TTL ngắn hạn. Token/code KHÔNG bao giờ ghi log.
//! - [`require_token`](crate::app::require_token) chấp nhận `Authorization: Bearer` như cũ **hoặc**
//!   cookie session hợp lệ; code/token không xuất hiện trên URL.

use std::collections::HashMap;

use axum::{
    extract::State,
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::json;

use crate::app::{ok_json, require_bearer, AppState};

/// Tên cookie phiên dashboard.
pub const AUTH_SESSION_COOKIE: &str = "ath_session";
/// Thời hạn one-time code (ms) — spec Phase 2.2: 30 giây.
pub const AUTH_CODE_TTL_MS: i64 = 30_000;
/// Thời hạn session token ngắn hạn (ms).
pub const AUTH_SESSION_TTL_MS: i64 = 30 * 60 * 1_000;

/// Kho code/session trong RAM của tiến trình API (không ghi đĩa, không log).
#[derive(Debug, Default)]
pub struct AuthState {
    /// one-time code -> expires_at_ms
    pub codes: HashMap<String, i64>,
    /// session token -> expires_at_ms
    pub sessions: HashMap<String, i64>,
}

impl AuthState {
    fn prune(&mut self, now_ms: i64) {
        self.codes.retain(|_, exp| *exp > now_ms);
        self.sessions.retain(|_, exp| *exp > now_ms);
    }

    /// Tạo one-time code mới sống [`AUTH_CODE_TTL_MS`] ms.
    pub fn issue_code(&mut self, now_ms: i64) -> (String, i64) {
        self.prune(now_ms);
        let code = random_hex(24);
        let expires_at_ms = now_ms.saturating_add(AUTH_CODE_TTL_MS);
        self.codes.insert(code.clone(), expires_at_ms);
        (code, expires_at_ms)
    }

    /// Đổi code thành session token ngắn hạn; code bị xóa ngay (dùng 1 lần). `None` nếu code
    /// không tồn tại / đã dùng / hết hạn.
    pub fn exchange_code(&mut self, raw_code: &str, now_ms: i64) -> Option<(String, i64)> {
        self.prune(now_ms);
        let code = raw_code.trim();
        if code.is_empty() {
            return None;
        }
        let expires_at = self.codes.remove(code)?;
        if expires_at <= now_ms {
            return None;
        }
        let token = random_hex(48);
        let session_expires = now_ms.saturating_add(AUTH_SESSION_TTL_MS);
        self.sessions.insert(token.clone(), session_expires);
        Some((token, session_expires))
    }

    /// `true` nếu session token còn tồn tại trong RAM và chưa hết hạn.
    pub fn is_valid_session(&mut self, token: &str, now_ms: i64) -> bool {
        self.prune(now_ms);
        let trimmed = token.trim();
        if trimmed.is_empty() {
            return false;
        }
        self.sessions
            .get(trimmed)
            .is_some_and(|expires_at| *expires_at > now_ms)
    }
}

/// Sinh chuỗi hex ngẫu nhiên đủ dài cho one-time code/session token. Nguồn entropy: CSPRNG của HĐH
/// qua `rand::rngs::OsRng` (`getrandom`), tuyệt đối không dùng `RandomState`/đồng hồ/bộ đếm/PID.
pub fn random_hex(bytes: usize) -> String {
    use rand::rngs::OsRng;
    use rand::RngCore;

    let mut raw = vec![0u8; bytes];
    OsRng.fill_bytes(&mut raw);
    let mut out = String::with_capacity(bytes.saturating_mul(2));
    for byte in raw {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Lấy giá trị cookie theo tên từ header `Cookie` (không phân biệt thứ tự, trim nháy bao ngoài).
pub fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    for value in headers.get_all(header::COOKIE).iter() {
        let Ok(raw) = value.to_str() else {
            continue;
        };
        for part in raw.split(';') {
            let Some((key, val)) = part.trim().split_once('=') else {
                continue;
            };
            if key.trim() == name {
                let trimmed = val.trim().trim_matches('"').trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
    }
    None
}

/// `POST /api/auth/issue-code` — cần Bearer token. Trả one-time code sống 30 giây (RAM).
pub async fn issue_code_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(resp) = require_bearer(&state, &headers) {
        return resp;
    }
    let now_ms = state.now_ms();
    let (code, expires_at_ms) = {
        let mut auth = state
            .auth
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        auth.issue_code(now_ms)
    };
    let mut response = ok_json(json!({
        "ok": true,
        "code": code,
        "expiresAtMs": expires_at_ms,
        "expiresInSec": AUTH_CODE_TTL_MS / 1000,
    }));
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    );
    response
}

#[derive(Debug, Default, Deserialize)]
pub struct ExchangeCodeRequest {
    #[serde(default, alias = "oneTimeCode", alias = "authCode")]
    pub code: String,
}

/// `POST /api/auth/exchange` — đổi one-time code lấy session cookie `HttpOnly; SameSite=Strict`.
pub async fn exchange_code_handler(
    State(state): State<AppState>,
    Json(body): Json<ExchangeCodeRequest>,
) -> Response {
    let now_ms = state.now_ms();
    let exchanged = {
        let mut auth = state
            .auth
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        auth.exchange_code(&body.code, now_ms)
    };
    let Some((token, expires_at_ms)) = exchanged else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({
                "error": "invalid_code",
                "detail": "mã đổi phiên không hợp lệ, đã dùng hoặc đã hết hạn",
            })),
        )
            .into_response();
    };
    let same_site = if state.cloud_mode {
        // Cloud dashboard cross-origin (Vercel -> Render) cần cookie Secure + SameSite=None.
        "SameSite=None; Secure"
    } else {
        "SameSite=Strict"
    };
    let cookie = format!(
        "{AUTH_SESSION_COOKIE}={token}; HttpOnly; {same_site}; Path=/; Max-Age={}",
        AUTH_SESSION_TTL_MS / 1000
    );
    let mut response = ok_json(json!({
        "ok": true,
        "expiresAtMs": expires_at_ms,
        "expiresInSec": AUTH_SESSION_TTL_MS / 1000,
    }));
    let headers = response.headers_mut();
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        headers.insert(header::SET_COOKIE, value);
    }
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn random_hex_returns_lowercase_hex_of_requested_length() {
        for bytes in [0usize, 1, 16, 24, 48] {
            let value = random_hex(bytes);
            assert_eq!(value.len(), bytes * 2, "bytes={bytes}");
            assert!(
                value
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                "không phải hex thường: {value}"
            );
        }
    }

    #[test]
    fn random_hex_values_differ_between_calls() {
        let mut seen = HashSet::new();
        for _ in 0..32 {
            assert!(
                seen.insert(random_hex(24)),
                "CSPRNG sinh giá trị trùng lặp"
            );
        }
        assert_eq!(seen.len(), 32);
        assert_ne!(random_hex(48), random_hex(48));
    }
}
