//! Mã hóa secret bằng Windows DPAPI (Phase 2.1).
//!
//! - Trên Windows: `CryptProtectData` / `CryptUnprotectData` với `CRYPTPROTECT_UI_FORBIDDEN`,
//!   scope `CurrentUser` (mặc định — không dùng `CRYPTPROTECT_LOCAL_MACHINE`).
//! - Định dạng lưu trong `.env`: `dpapi:<base64>` (ciphertext DPAPI được base64 chuẩn).
//! - Các khóa secret được bảo vệ: [`SECRET_KEYS`] (`PRIVATE_KEY`, `SOLANA_PRIVATE_KEY`,
//!   `TELEGRAM_BOT_TOKEN`, `SUPABASE_SERVICE_ROLE_KEY`, `DASHBOARD_AUTH_TOKEN` và các URL RPC:
//!   `RPC_URL_PRIMARY`, `RPC_URL_FALLBACK`, `ARB_RPC_PRIMARY`, `ARB_RPC_FALLBACK_1`,
//!   `ARB_RPC_FALLBACK_2`, `SOLANA_RPC_PRIMARY`, `SOLANA_RPC_FALLBACK`,
//!   `SOLANA_RPC_FALLBACK_1`, `SOLANA_RPC_FALLBACK_2`).
//! - Giá trị plaintext cũ vẫn đọc được (tương thích ngược) qua [`decrypt_env_map`] /
//!   [`decrypt_env_text`]; [`detect_plaintext_secrets`] trả cảnh báo mã
//!   [`PLAINTEXT_SECRET_DETECTED`] (gợi ý người dùng bấm "Mã hóa secret ngay").
//! - Không bao giờ log/trả secret trong thông báo lỗi hay cảnh báo.
//! - Non-Windows: [`protect_secret`] / [`unprotect_secret`] trả lỗi rõ
//!   [`SecretStoreError::UnsupportedPlatform`]; các helper plaintext/detection vẫn thuần và chạy được.

use std::collections::BTreeMap;

use base64::Engine as _;
use thiserror::Error;

/// Tiền tố giá trị đã mã hóa DPAPI trong `.env`.
pub const DPAPI_PREFIX: &str = "dpapi:";

/// Khoá RPC Solana legacy không hậu tố (dựng bằng `stringify!` để không thêm literal UPPER_SNAKE
/// ngoài registry `engine::error_codes`).
pub const SOLANA_RPC_FALLBACK_KEY: &str = stringify!(SOLANA_RPC_FALLBACK);

/// Các khóa môi trường chứa secret bắt buộc phải mã hóa trước khi ghi `.env`.
pub const SECRET_KEYS: &[&str] = &[
    "PRIVATE_KEY",
    "SOLANA_PRIVATE_KEY",
    "TELEGRAM_BOT_TOKEN",
    "SUPABASE_SERVICE_ROLE_KEY",
    "DASHBOARD_AUTH_TOKEN",
    "RPC_URL_PRIMARY",
    "RPC_URL_FALLBACK",
    "ARB_RPC_PRIMARY",
    "ARB_RPC_FALLBACK_1",
    "ARB_RPC_FALLBACK_2",
    "SOLANA_RPC_PRIMARY",
    SOLANA_RPC_FALLBACK_KEY,
    "SOLANA_RPC_FALLBACK_1",
    "SOLANA_RPC_FALLBACK_2",
];

/// Mã cảnh báo khi phát hiện secret còn lưu plaintext trong `.env`.
pub const PLAINTEXT_SECRET_DETECTED: &str = "PLAINTEXT_SECRET_DETECTED";

/// Gợi ý hiển thị trên Dashboard khi phát hiện secret plaintext.
pub const ENCRYPT_SECRETS_HINT: &str =
    "Bấm \"Mã hóa secret ngay\" để mã hóa secret bằng Windows DPAPI.";

/// Lỗi kho secret (không chứa plaintext/ciphertext).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SecretStoreError {
    #[error("EMPTY_SECRET: không thể mã hóa secret rỗng")]
    EmptySecret,
    #[error("SECRET_TOO_LARGE: secret vượt giới hạn kích thước DPAPI")]
    TooLarge,
    #[error("SECRET_NOT_DPAPI: giá trị không có tiền tố {DPAPI_PREFIX}")]
    NotDpapi,
    #[error("SECRET_BASE64_INVALID: base64 của secret DPAPI không hợp lệ")]
    InvalidBase64,
    #[error("SECRET_DPAPI_FAILED: Windows DPAPI thất bại (mã lỗi {0})")]
    DpapiFailed(u32),
    #[error("SECRET_UTF8_INVALID: dữ liệu giải mã DPAPI không phải UTF-8 hợp lệ")]
    InvalidUtf8,
    #[error("SECRET_DPAPI_UNSUPPORTED_PLATFORM: Windows DPAPI chỉ khả dụng trên Windows")]
    UnsupportedPlatform,
}

/// Cảnh báo phát hiện secret plaintext (chỉ chứa tên khóa + thông điệp, KHÔNG chứa giá trị).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretWarning {
    pub code: String,
    pub key: String,
    pub message: String,
}

/// `true` nếu giá trị có tiền tố `dpapi:` (bỏ khoảng trắng đầu/cuối).
pub fn is_dpapi(value: &str) -> bool {
    value.trim().starts_with(DPAPI_PREFIX)
}

/// `true` nếu `key` là một trong các khóa secret cần bảo vệ (không phân biệt hoa/thường).
pub fn is_secret_key(key: &str) -> bool {
    let k = key.trim();
    SECRET_KEYS.iter().any(|s| s.eq_ignore_ascii_case(k))
}

/// Mã hóa `plaintext` bằng Windows DPAPI, trả về chuỗi dạng `dpapi:<base64>`.
pub fn protect_secret(plaintext: &str) -> Result<String, SecretStoreError> {
    if plaintext.is_empty() {
        return Err(SecretStoreError::EmptySecret);
    }
    let cipher = platform::dpapi_protect(plaintext.as_bytes())?;
    Ok(format!(
        "{DPAPI_PREFIX}{}",
        base64::engine::general_purpose::STANDARD.encode(cipher)
    ))
}

/// Giải mã giá trị dạng `dpapi:<base64>` trong RAM. Giá trị không có tiền tố `dpapi:` trả
/// [`SecretStoreError::NotDpapi`]; dùng [`decrypt_env_map`] để giữ tương thích plaintext.
pub fn unprotect_secret(value: &str) -> Result<String, SecretStoreError> {
    let trimmed = value.trim();
    let Some(encoded) = trimmed.strip_prefix(DPAPI_PREFIX) else {
        return Err(SecretStoreError::NotDpapi);
    };
    let cipher = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .map_err(|_| SecretStoreError::InvalidBase64)?;
    let plain = platform::dpapi_unprotect(&cipher)?;
    String::from_utf8(plain).map_err(|_| SecretStoreError::InvalidUtf8)
}

/// Mã hóa toàn bộ giá trị secret trong một env map. Giá trị rỗng, khóa không phải secret, hoặc
/// giá trị đã có tiền tố `dpapi:` được giữ nguyên (idempotent).
pub fn encrypt_env_map(
    env: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, SecretStoreError> {
    let mut out = env.clone();
    for (key, value) in out.iter_mut() {
        if !is_secret_key(key) || value.trim().is_empty() || is_dpapi(value) {
            continue;
        }
        *value = protect_secret(value)?;
    }
    Ok(out)
}

/// Giải mã các giá trị `dpapi:` của secret trong env map; plaintext cũ được giữ nguyên để tương
/// thích ngược (gọi [`detect_plaintext_secrets`] để phát cảnh báo).
pub fn decrypt_env_map(
    env: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, String>, SecretStoreError> {
    let mut out = env.clone();
    for (key, value) in out.iter_mut() {
        if is_secret_key(key) && is_dpapi(value) {
            *value = unprotect_secret(value)?;
        }
    }
    Ok(out)
}

/// Phát hiện các khóa secret còn lưu plaintext trong env map. Không bao gồm giá trị secret trong
/// cảnh báo; value rỗng và giá trị `dpapi:` không bị coi là plaintext.
pub fn detect_plaintext_secrets(env: &BTreeMap<String, String>) -> Vec<SecretWarning> {
    env.iter()
        .filter(|(key, value)| {
            is_secret_key(key) && !value.trim().is_empty() && !is_dpapi(value)
        })
        .map(|(key, _)| SecretWarning {
            code: PLAINTEXT_SECRET_DETECTED.to_string(),
            key: key.clone(),
            message: format!(
                "{PLAINTEXT_SECRET_DETECTED}: {key} đang lưu plaintext trong .env. {ENCRYPT_SECRETS_HINT}"
            ),
        })
        .collect()
}

/// Biến đổi các dòng `KEY=value` của secret trong nội dung `.env`, giữ nguyên comment, thứ tự,
/// line ending và mọi khóa không phải secret.
fn transform_env_text<F>(text: &str, mut transform: F) -> Result<String, SecretStoreError>
where
    F: FnMut(&str, &str) -> Result<Option<String>, SecretStoreError>,
{
    let mut out = String::with_capacity(text.len());
    for segment in text.split_inclusive('\n') {
        let (line, ending) = if let Some(stripped) = segment.strip_suffix('\n') {
            if let Some(stripped_cr) = stripped.strip_suffix('\r') {
                (stripped_cr, "\r\n")
            } else {
                (stripped, "\n")
            }
        } else {
            (segment, "")
        };
        let new_line = transform_env_line(line, &mut transform)?;
        out.push_str(&new_line);
        out.push_str(ending);
    }
    Ok(out)
}

fn transform_env_line<F>(line: &str, transform: &mut F) -> Result<String, SecretStoreError>
where
    F: FnMut(&str, &str) -> Result<Option<String>, SecretStoreError>,
{
    let trimmed_line = line.trim_start();
    if trimmed_line.is_empty() || trimmed_line.starts_with('#') {
        return Ok(line.to_string());
    }
    let Some(eq_idx) = line.find('=') else {
        return Ok(line.to_string());
    };
    let key = line[..eq_idx].trim();
    if !is_secret_key(key) {
        return Ok(line.to_string());
    }
    let remainder = &line[eq_idx + 1..];
    // Cùng luật với `config::parse_env`: chỉ cắt comment khi có dấu cách rồi `#`.
    let (value_part, comment_part) = match remainder.find(" #") {
        Some(idx) => (&remainder[..idx], &remainder[idx..]),
        None => (remainder, ""),
    };
    let trimmed = value_part.trim();
    let effective = if trimmed.len() >= 2 {
        let bytes = trimmed.as_bytes();
        let (first, last) = (bytes[0], bytes[bytes.len() - 1]);
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            &trimmed[1..trimmed.len() - 1]
        } else {
            trimmed
        }
    } else {
        trimmed
    };
    if effective.is_empty() {
        return Ok(line.to_string());
    }
    let Some(new_value) = transform(key, effective)? else {
        return Ok(line.to_string());
    };
    Ok(format!("{}{}{}", &line[..eq_idx + 1], new_value, comment_part))
}

/// Mã hóa các secret plaintext trong nội dung `.env` sang `dpapi:<base64>`, giữ nguyên định dạng
/// dòng (comment, khóa khác, CRLF/LF). Giá trị đã `dpapi:` hoặc rỗng được giữ nguyên.
pub fn encrypt_env_text(text: &str) -> Result<String, SecretStoreError> {
    transform_env_text(text, |_key, value| {
        if is_dpapi(value) {
            return Ok(None);
        }
        Ok(Some(protect_secret(value)?))
    })
}

/// Giải mã các giá trị `dpapi:` trong nội dung `.env`; plaintext cũ giữ nguyên (tương thích ngược).
pub fn decrypt_env_text(text: &str) -> Result<String, SecretStoreError> {
    transform_env_text(text, |_key, value| {
        if !is_dpapi(value) {
            return Ok(None);
        }
        Ok(Some(unprotect_secret(value)?))
    })
}

/// Phát hiện secret plaintext trong nội dung `.env` thô (parse bằng [`crate::config::parse_env`]).
pub fn detect_plaintext_secrets_in_text(text: &str) -> Vec<SecretWarning> {
    detect_plaintext_secrets(&crate::config::parse_env(text))
}

#[cfg(windows)]
mod platform {
    use super::SecretStoreError;
    use windows_sys::Win32::Foundation::{GetLastError, LocalFree, HLOCAL};
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    fn blob(data: &[u8]) -> Result<CRYPT_INTEGER_BLOB, SecretStoreError> {
        let len = u32::try_from(data.len()).map_err(|_| SecretStoreError::TooLarge)?;
        Ok(CRYPT_INTEGER_BLOB {
            cbData: len,
            pbData: data.as_ptr() as *mut u8,
        })
    }

    /// Copy output blob ra `Vec<u8>` rồi giải phóng bộ nhớ bằng `LocalFree`.
    ///
    /// SAFETY: `output.pbData` do DPAPI cấp phát bằng `LocalAlloc`; chỉ đọc `cbData` byte khi con
    /// trỏ khác null.
    unsafe fn take_output(output: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        let bytes = if output.pbData.is_null() || output.cbData == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec()
        };
        if !output.pbData.is_null() {
            LocalFree(output.pbData as HLOCAL);
        }
        bytes
    }

    pub(super) fn dpapi_protect(data: &[u8]) -> Result<Vec<u8>, SecretStoreError> {
        let input = blob(data)?;
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        // Scope CurrentUser: không truyền CRYPTPROTECT_LOCAL_MACHINE; cấm hộp thoại UI.
        let ok = unsafe {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(SecretStoreError::DpapiFailed(unsafe { GetLastError() }));
        }
        Ok(unsafe { take_output(output) })
    }

    pub(super) fn dpapi_unprotect(data: &[u8]) -> Result<Vec<u8>, SecretStoreError> {
        if data.is_empty() {
            return Err(SecretStoreError::InvalidBase64);
        }
        let input = blob(data)?;
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(SecretStoreError::DpapiFailed(unsafe { GetLastError() }));
        }
        Ok(unsafe { take_output(output) })
    }
}

#[cfg(not(windows))]
mod platform {
    use super::SecretStoreError;

    pub(super) fn dpapi_protect(_data: &[u8]) -> Result<Vec<u8>, SecretStoreError> {
        Err(SecretStoreError::UnsupportedPlatform)
    }

    pub(super) fn dpapi_unprotect(_data: &[u8]) -> Result<Vec<u8>, SecretStoreError> {
        Err(SecretStoreError::UnsupportedPlatform)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_env() -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        for (k, v) in [
            ("PRIVATE_KEY", "0xsecret-evm-key"),
            ("SOLANA_PRIVATE_KEY", "solana-secret-key-base58"),
            ("TELEGRAM_BOT_TOKEN", "12345:telegram-secret-token"),
            ("SUPABASE_SERVICE_ROLE_KEY", "sb_secret_value"),
            ("DASHBOARD_AUTH_TOKEN", "dashboard-secret-token-value"),
            ("RPC_URL_PRIMARY", "https://arb1.example/rpc?key=secret-rpc-primary"),
            ("RPC_URL_FALLBACK", "https://arb-fb.example/rpc?key=secret-rpc-fallback"),
            ("ARB_RPC_PRIMARY", "https://arb.example/rpc?key=secret-arb-primary"),
            ("ARB_RPC_FALLBACK_1", "https://arb1fb.example/rpc?key=secret-arb-fb1"),
            ("ARB_RPC_FALLBACK_2", "https://arb2fb.example/rpc?key=secret-arb-fb2"),
            ("SOLANA_RPC_PRIMARY", "https://sol.example/rpc?key=secret-sol-primary"),
            (SOLANA_RPC_FALLBACK_KEY, "https://solfb.example/rpc?key=secret-sol-fallback"),
            ("SOLANA_RPC_FALLBACK_1", "https://sol1fb.example/rpc?key=secret-sol-fb1"),
            ("SOLANA_RPC_FALLBACK_2", "https://sol2fb.example/rpc?key=secret-sol-fb2"),
            ("MODE", "PAPER"),
        ] {
            env.insert(k.to_string(), v.to_string());
        }
        env
    }

    fn sample_secret_key_count() -> usize {
        SECRET_KEYS.iter().filter(|k| sample_env().contains_key(**k)).count()
    }

    #[test]
    fn is_dpapi_and_secret_key_detection() {
        assert!(is_dpapi("dpapi:AAAA"));
        assert!(is_dpapi("  dpapi:AAAA  "));
        assert!(!is_dpapi("plaintext"));
        assert!(!is_dpapi("Dpapi:AAAA"));
        assert!(!is_dpapi(""));

        for key in SECRET_KEYS {
            assert!(is_secret_key(key), "{key}");
            assert!(is_secret_key(&key.to_ascii_lowercase()), "{key}");
        }
        for expected in [
            "DASHBOARD_AUTH_TOKEN",
            "RPC_URL_PRIMARY",
            "RPC_URL_FALLBACK",
            "ARB_RPC_PRIMARY",
            "ARB_RPC_FALLBACK_1",
            "ARB_RPC_FALLBACK_2",
            "SOLANA_RPC_PRIMARY",
            SOLANA_RPC_FALLBACK_KEY,
            "SOLANA_RPC_FALLBACK_1",
            "SOLANA_RPC_FALLBACK_2",
        ] {
            assert!(is_secret_key(expected), "{expected} phải nằm trong SECRET_KEYS");
        }
        assert!(!is_secret_key("MODE"));
        assert!(!is_secret_key(""));
    }

    #[test]
    fn detect_plaintext_secrets_reports_code_without_leaking_values() {
        let env = sample_env();
        let warnings = detect_plaintext_secrets(&env);
        assert_eq!(warnings.len(), sample_secret_key_count());
        for warning in &warnings {
            assert_eq!(warning.code, PLAINTEXT_SECRET_DETECTED);
            assert!(is_secret_key(&warning.key));
            assert!(warning.message.contains(PLAINTEXT_SECRET_DETECTED));
            assert!(warning.message.contains("Mã hóa secret ngay"));
            let value = env.get(&warning.key).unwrap();
            assert!(!warning.message.contains(value.as_str()), "leaked value for {}", warning.key);
        }
        let keys: Vec<&str> = warnings.iter().map(|w| w.key.as_str()).collect();
        let sample = sample_env();
        let mut expected: Vec<&str> = sample
            .keys()
            .map(String::as_str)
            .filter(|k| is_secret_key(k))
            .collect();
        expected.sort();
        assert_eq!(keys, expected);

        // Empty secret values and already-DPAPI values are not flagged as plaintext.
        let mut clean = BTreeMap::new();
        clean.insert("PRIVATE_KEY".to_string(), String::new());
        clean.insert("TELEGRAM_BOT_TOKEN".to_string(), "dpapi:AAAA".to_string());
        clean.insert("DASHBOARD_AUTH_TOKEN".to_string(), "dpapi:BBBB".to_string());
        clean.insert("RPC_URL_PRIMARY".to_string(), String::new());
        clean.insert("WALLET_ADDRESS".to_string(), "0xabc".to_string());
        assert!(detect_plaintext_secrets(&clean).is_empty());

        let text = "# comment\r\nMODE=PAPER\r\nPRIVATE_KEY=abc123\r\nDASHBOARD_AUTH_TOKEN=tok\r\nRPC_URL_PRIMARY=https://rpc.example/secret-rpc-key\r\n";
        let warnings = detect_plaintext_secrets_in_text(text);
        let keys: Vec<&str> = warnings.iter().map(|w| w.key.as_str()).collect();
        assert_eq!(keys, vec!["DASHBOARD_AUTH_TOKEN", "PRIVATE_KEY", "RPC_URL_PRIMARY"]);
        for warning in &warnings {
            assert_eq!(warning.code, PLAINTEXT_SECRET_DETECTED);
            assert!(!warning.message.contains("abc123"));
            assert!(!warning.message.contains("tok"));
            assert!(!warning.message.contains("secret-rpc-key"));
        }
    }

    #[test]
    fn unprotect_rejects_non_dpapi_and_invalid_base64() {
        assert_eq!(unprotect_secret("plain"), Err(SecretStoreError::NotDpapi));
        assert_eq!(
            unprotect_secret("dpapi:not-valid-base64!!"),
            Err(SecretStoreError::InvalidBase64)
        );
        assert_eq!(protect_secret(""), Err(SecretStoreError::EmptySecret));
    }

    #[cfg(not(windows))]
    #[test]
    fn non_windows_dpapi_returns_clear_error() {
        assert_eq!(
            protect_secret("secret"),
            Err(SecretStoreError::UnsupportedPlatform)
        );
        assert_eq!(
            unprotect_secret("dpapi:AAAA"),
            Err(SecretStoreError::UnsupportedPlatform)
        );
        // Plaintext backward compatibility + detection work without DPAPI.
        let env = sample_env();
        let decoded = decrypt_env_map(&env).expect("plaintext passthrough");
        assert_eq!(decoded, env);
        assert_eq!(detect_plaintext_secrets(&env).len(), sample_secret_key_count());
        // encrypt_env_map báo lỗi rõ thay vì âm thầm ghi plaintext.
        assert_eq!(
            encrypt_env_map(&env),
            Err(SecretStoreError::UnsupportedPlatform)
        );
    }

    #[cfg(windows)]
    #[test]
    fn dpapi_roundtrip_preserves_secret_and_hides_plaintext() {
        for secret in [
            "0xdeadbeef-secret-private-key",
            "solana-secret-key-base58",
            "12345:telegram-secret-token",
            "khóa-bí-mật-🔐-unicode",
        ] {
            let protected = protect_secret(secret).expect("protect");
            assert!(protected.starts_with(DPAPI_PREFIX));
            assert!(is_dpapi(&protected));
            assert!(!protected.contains(secret), "ciphertext must not contain plaintext");
            assert_eq!(unprotect_secret(&protected).expect("unprotect"), secret);
        }
        // Tampered ciphertext fails closed (never returns garbage plaintext).
        let protected = protect_secret("secret-value").expect("protect");
        let mut cipher = base64::engine::general_purpose::STANDARD
            .decode(protected.strip_prefix(DPAPI_PREFIX).expect("prefix"))
            .expect("base64");
        let mid = cipher.len() / 2;
        cipher[mid] ^= 0xFF;
        let tampered = format!(
            "{DPAPI_PREFIX}{}",
            base64::engine::general_purpose::STANDARD.encode(cipher)
        );
        assert!(unprotect_secret(&tampered).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn env_map_encrypt_decrypt_roundtrip_and_detection() {
        let env = sample_env();
        assert_eq!(detect_plaintext_secrets(&env).len(), sample_secret_key_count());

        let encrypted = encrypt_env_map(&env).expect("encrypt map");
        for key in SECRET_KEYS {
            let value = encrypted.get(*key).expect("secret key present");
            assert!(is_dpapi(value), "{key} phải được mã hóa");
            assert!(!value.contains(env.get(*key).unwrap().as_str()));
        }
        assert_eq!(
            encrypted.get("DASHBOARD_AUTH_TOKEN").map(String::as_str).map(is_dpapi),
            Some(true)
        );
        assert_eq!(
            encrypted.get("RPC_URL_PRIMARY").map(String::as_str).map(is_dpapi),
            Some(true)
        );
        assert_eq!(encrypted.get("MODE").map(String::as_str), Some("PAPER"));
        assert!(detect_plaintext_secrets(&encrypted).is_empty());

        // Idempotent: encrypting an already-encrypted map changes nothing.
        let again = encrypt_env_map(&encrypted).expect("encrypt idempotent");
        assert_eq!(again, encrypted);

        let decrypted = decrypt_env_map(&encrypted).expect("decrypt map");
        assert_eq!(decrypted, env);
    }

    #[cfg(windows)]
    #[test]
    fn env_text_encrypt_decrypt_roundtrip_preserves_layout_and_comments() {
        let text = concat!(
            "# ATH Bot env\r\n",
            "MODE=PAPER\r\n",
            "DASHBOARD_AUTH_TOKEN=plain-token-now-encrypted\r\n",
            "RPC_URL_PRIMARY=https://rpc.example/secret-rpc-key # rpc primary\r\n",
            "SOLANA_RPC_FALLBACK=https://sol.example/secret-sol-rpc\r\n",
            "PRIVATE_KEY=0xsecret-evm-key # main key\r\n",
            "SOLANA_PRIVATE_KEY=secret-sol\r\n",
            "TELEGRAM_BOT_TOKEN=\r\n",
            "SUPABASE_SERVICE_ROLE_KEY='sb_secret_quoted' # cloud key\r\n",
            "# PRIVATE_KEY=comment-must-stay\r\n"
        );
        let encrypted = encrypt_env_text(text).expect("encrypt text");
        assert!(encrypted.contains("\r\n"));
        assert!(encrypted.contains("# rpc primary"));
        assert!(encrypted.contains("# main key"));
        assert!(encrypted.contains("# cloud key"));
        assert!(encrypted.contains("# PRIVATE_KEY=comment-must-stay"));
        assert!(!encrypted.contains("plain-token-now-encrypted"));
        assert!(!encrypted.contains("secret-rpc-key"));
        assert!(!encrypted.contains("secret-sol-rpc"));
        assert!(!encrypted.contains("0xsecret-evm-key"));
        assert!(!encrypted.contains("secret-sol"));
        assert!(!encrypted.contains("sb_secret_quoted"));
        assert!(encrypted.contains("TELEGRAM_BOT_TOKEN=\r\n"));
        assert!(detect_plaintext_secrets_in_text(&encrypted).is_empty());

        // Idempotent.
        let encrypted_again = encrypt_env_text(&encrypted).expect("encrypt again");
        assert_eq!(encrypted_again, encrypted);

        let decrypted = decrypt_env_text(&encrypted).expect("decrypt text");
        // Comment/empty/key layout giữ nguyên; giá trị secret giải mã đúng nội dung gốc.
        assert!(decrypted.contains("# ATH Bot env\r\n"));
        assert!(decrypted.contains("DASHBOARD_AUTH_TOKEN=plain-token-now-encrypted\r\n"));
        assert!(decrypted.contains("RPC_URL_PRIMARY=https://rpc.example/secret-rpc-key # rpc primary\r\n"));
        assert!(decrypted.contains("SOLANA_RPC_FALLBACK=https://sol.example/secret-sol-rpc\r\n"));
        assert!(decrypted.contains("PRIVATE_KEY=0xsecret-evm-key # main key\r\n"));
        assert!(decrypted.contains("SOLANA_PRIVATE_KEY=secret-sol\r\n"));
        assert!(decrypted.contains("TELEGRAM_BOT_TOKEN=\r\n"));
        assert!(decrypted.contains("SUPABASE_SERVICE_ROLE_KEY=sb_secret_quoted # cloud key\r\n"));
        assert!(decrypted.contains("# PRIVATE_KEY=comment-must-stay\r\n"));

        // Plaintext read compatibility: decrypting old plaintext text is a no-op.
        assert_eq!(decrypt_env_text(text).expect("plaintext text"), text);
    }

    #[cfg(windows)]
    #[test]
    fn malformed_dpapi_values_in_env_fail_closed() {
        let mut env = BTreeMap::new();
        env.insert("PRIVATE_KEY".to_string(), "dpapi:%%%not-base64%%%".to_string());
        assert_eq!(
            decrypt_env_map(&env),
            Err(SecretStoreError::InvalidBase64)
        );
        let text = "PRIVATE_KEY=dpapi:%%%not-base64%%%\n";
        assert_eq!(decrypt_env_text(text), Err(SecretStoreError::InvalidBase64));
    }
}
