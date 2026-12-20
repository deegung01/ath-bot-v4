//! connectivity.rs — Pure WinHTTP (Windows OS SChannel) 1-click connectivity probe.
//! Checks Arbitrum/Solana RPC nodes, Telegram Bot getMe, and optional Supabase PostgREST
//! concurrently on background threads without adding any external HTTP/TLS crates.
//! Security invariants:
//! - Resolves MASKED_KEY ("••••••••") against .env in memory only; never exposes secrets to UI/logs.
//! - Sanitizes all RPC/Supabase targets to host[:port] only (strips paths, queries, API keys).
//! - Disables HTTP redirects and caps response body reads at 64 KiB.

use std::collections::HashSet;
use std::ffi::c_void;
use std::path::Path;
use std::ptr;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::{
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_ADDREQ_FLAG_ADD, WINHTTP_ADDREQ_FLAG_REPLACE,
    WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};

use crate::envfile::EnvFile;
use crate::settings::MASKED_KEY;

const PROBE_TIMEOUT_MS: i32 = 5_000;
const MAX_RESPONSE_BYTES: usize = 64 * 1024;
const ERROR_INVALID_PARAMETER: u32 = 87;

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TestConnectivityInput {
    #[serde(default)]
    pub network: String,
    #[serde(default)]
    pub rpc_primary: String,
    #[serde(default)]
    pub rpc_fallback: String,
    #[serde(default)]
    pub arb_rpc_primary: String,
    #[serde(default)]
    pub arb_rpc_fallback_1: String,
    #[serde(default)]
    pub arb_rpc_fallback_2: String,
    #[serde(default)]
    pub tg_token: String,
    #[serde(default)]
    pub tg_chat: String,
    #[serde(default)]
    pub supabase_url: String,
    #[serde(default)]
    pub supabase_anon_key: String,
    #[serde(default)]
    pub supabase_service_role_key: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectivityItem {
    pub label: String,
    pub target: String,
    pub status: String,
    pub ok: bool,
    pub latency_ms: Option<u64>,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectivityReport {
    pub all_ok: bool,
    pub ok_count: usize,
    pub fail_count: usize,
    pub skip_count: usize,
    pub summary: String,
    pub items: Vec<ConnectivityItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUrl {
    pub is_https: bool,
    pub host: String,
    pub port: u16,
    pub path_and_query: String,
}

impl ParsedUrl {
    pub fn sanitize_host(&self) -> String {
        let default_port = if self.is_https { 443 } else { 80 };
        let host_fmt = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        if self.port == default_port {
            host_fmt
        } else {
            format!("{}:{}", host_fmt, self.port)
        }
    }
}

pub fn parse_http_url(raw: &str) -> Result<ParsedUrl, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("URL trống".to_string());
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("URL chứa khoảng trắng hoặc ký tự điều khiển".to_string());
    }

    let (is_https, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, r)
    } else {
        return Err("URL phải bắt đầu bằng http:// hoặc https://".to_string());
    };

    let (authority, path_and_query) = match rest.find(['/', '?', '#']) {
        Some(idx) => {
            let auth = &rest[..idx];
            let tail = &rest[idx..];
            let clean_tail = tail.split('#').next().unwrap_or("");
            let path = if clean_tail.is_empty() {
                "/".to_string()
            } else if clean_tail.starts_with('?') {
                format!("/{}", clean_tail)
            } else {
                clean_tail.to_string()
            };
            (auth, path)
        }
        None => (rest, "/".to_string()),
    };

    if authority.is_empty() || authority.contains('@') {
        return Err("Tên miền không hợp lệ".to_string());
    }

    let default_port = if is_https { 443 } else { 80 };
    let (host, port) = if let Some(after_bracket) = authority.strip_prefix('[') {
        let end_bracket = after_bracket
            .find(']')
            .ok_or_else(|| "Địa chỉ IPv6 thiếu ']'".to_string())?;
        let ipv6_host = &after_bracket[..end_bracket];
        if ipv6_host.is_empty() {
            return Err("Tên miền trống".to_string());
        }
        let remainder = &after_bracket[end_bracket + 1..];
        let p = if remainder.is_empty() {
            default_port
        } else if let Some(port_str) = remainder.strip_prefix(':') {
            parse_port(port_str)?
        } else {
            return Err("Cổng không hợp lệ".to_string());
        };
        (ipv6_host.to_string(), p)
    } else if let Some(colon) = authority.rfind(':') {
        let h = &authority[..colon];
        let port_str = &authority[colon + 1..];
        if h.is_empty() {
            return Err("Tên miền trống".to_string());
        }
        (h.to_string(), parse_port(port_str)?)
    } else {
        (authority.to_string(), default_port)
    };

    Ok(ParsedUrl {
        is_https,
        host,
        port,
        path_and_query,
    })
}

fn parse_port(s: &str) -> Result<u16, String> {
    let p: u16 = s
        .parse()
        .map_err(|_| "Số cổng không hợp lệ".to_string())?;
    if p == 0 {
        return Err("Số cổng phải >= 1".to_string());
    }
    Ok(p)
}

struct WinHttpHandle(*mut c_void);

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn format_winhttp_error(code: u32) -> String {
    let reason = match code {
        12002 => "hết thời gian chờ (timeout)",
        12007 => "không phân giải được DNS",
        12029 => "không thể kết nối tới máy chủ",
        12030 => "kết nối bị đóng đột ngột",
        12038 | 12044 | 12045 | 12175 => "lỗi chứng chỉ/TLS",
        12152 => "phản hồi HTTP không hợp lệ",
        _ => "lỗi mạng WinHTTP",
    };
    format!("WinHTTP {} ({})", code, reason)
}

pub fn winhttp_request(
    method: &str,
    url: &ParsedUrl,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    timeout_ms: i32,
) -> Result<(u16, Vec<u8>), String> {
    let agent = to_wide_null("ATH-Bot-Launcher/1.0");
    let mut raw_session = unsafe {
        WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            ptr::null(),
            ptr::null(),
            0,
        )
    };
    if raw_session.is_null() && unsafe { GetLastError() } == ERROR_INVALID_PARAMETER {
        raw_session = unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                ptr::null(),
                ptr::null(),
                0,
            )
        };
    }
    if raw_session.is_null() {
        return Err(format_winhttp_error(unsafe { GetLastError() }));
    }
    let session = WinHttpHandle(raw_session);

    unsafe {
        WinHttpSetTimeouts(session.0, timeout_ms, timeout_ms, timeout_ms, timeout_ms);
    }

    let wide_host = to_wide_null(&url.host);
    let raw_conn = unsafe { WinHttpConnect(session.0, wide_host.as_ptr(), url.port, 0) };
    if raw_conn.is_null() {
        return Err(format_winhttp_error(unsafe { GetLastError() }));
    }
    let conn = WinHttpHandle(raw_conn);

    let wide_method = to_wide_null(method);
    let wide_path = to_wide_null(&url.path_and_query);
    let flags = if url.is_https { WINHTTP_FLAG_SECURE } else { 0 };
    let raw_req = unsafe {
        WinHttpOpenRequest(
            conn.0,
            wide_method.as_ptr(),
            wide_path.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            flags,
        )
    };
    if raw_req.is_null() {
        return Err(format_winhttp_error(unsafe { GetLastError() }));
    }
    let req = WinHttpHandle(raw_req);

    // Disable redirects to prevent SSRF / token forwarding on 3xx
    let redirect_policy: u32 = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
    unsafe {
        WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_REDIRECT_POLICY,
            &redirect_policy as *const u32 as *const c_void,
            std::mem::size_of::<u32>() as u32,
        );
    }

    for (k, v) in headers {
        let header_line = format!("{}: {}\r\n", k, v);
        let wide_hdr = to_wide_null(&header_line);
        let hdr_len = (wide_hdr.len().saturating_sub(1)) as u32;
        let ok = unsafe {
            WinHttpAddRequestHeaders(
                req.0,
                wide_hdr.as_ptr(),
                hdr_len,
                WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
            )
        };
        if ok == 0 {
            return Err(format_winhttp_error(unsafe { GetLastError() }));
        }
    }

    let (body_ptr, body_len) = match body {
        Some(b) if !b.is_empty() => (b.as_ptr() as *const c_void, b.len() as u32),
        _ => (ptr::null(), 0),
    };

    let sent = unsafe {
        WinHttpSendRequest(req.0, ptr::null(), 0, body_ptr, body_len, body_len, 0)
    };
    if sent == 0 {
        return Err(format_winhttp_error(unsafe { GetLastError() }));
    }

    let received = unsafe { WinHttpReceiveResponse(req.0, ptr::null_mut()) };
    if received == 0 {
        return Err(format_winhttp_error(unsafe { GetLastError() }));
    }

    let mut status_code: u32 = 0;
    let mut status_size: u32 = std::mem::size_of::<u32>() as u32;
    let q_ok = unsafe {
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            &mut status_code as *mut u32 as *mut c_void,
            &mut status_size,
            ptr::null_mut(),
        )
    };
    if q_ok == 0 {
        return Err(format_winhttp_error(unsafe { GetLastError() }));
    }

    let mut out = Vec::new();
    loop {
        let mut avail: u32 = 0;
        let avail_ok = unsafe { WinHttpQueryDataAvailable(req.0, &mut avail) };
        if avail_ok == 0 {
            return Err(format_winhttp_error(unsafe { GetLastError() }));
        }
        if avail == 0 || out.len() >= MAX_RESPONSE_BYTES {
            break;
        }
        let remaining = MAX_RESPONSE_BYTES - out.len();
        let to_read = (avail as usize).min(remaining).min(8192);
        let mut buf = vec![0u8; to_read];
        let mut read: u32 = 0;
        let read_ok = unsafe {
            WinHttpReadData(
                req.0,
                buf.as_mut_ptr() as *mut c_void,
                to_read as u32,
                &mut read,
            )
        };
        if read_ok == 0 {
            return Err(format_winhttp_error(unsafe { GetLastError() }));
        }
        if read == 0 {
            break;
        }
        out.extend_from_slice(&buf[..read as usize]);
    }

    Ok((status_code as u16, out))
}

/// Phân giải secret để thăm dò kết nối: giá trị masked lấy từ `.env`, nếu là `dpapi:` thì giải mã
/// trong RAM (lỗi giải mã ⇒ rỗng, fail-closed, không lộ ciphertext ra request/log).
fn resolve_secret(raw: &str, env: &EnvFile, key: &str) -> String {
    let trimmed = raw.trim();
    let value = if trimmed == MASKED_KEY {
        env.get(key).unwrap_or("").trim().to_string()
    } else {
        trimmed.to_string()
    };
    if engine::secret_store::is_dpapi(&value) {
        engine::secret_store::unprotect_secret(&value).unwrap_or_default()
    } else {
        value
    }
}

fn probe_rpc(label: &str, raw_url: &str, is_solana: bool) -> ConnectivityItem {
    let parsed = match parse_http_url(raw_url) {
        Ok(p) => p,
        Err(e) => {
            return ConnectivityItem {
                label: label.to_string(),
                target: "(URL không hợp lệ)".to_string(),
                status: "fail".to_string(),
                ok: false,
                latency_ms: None,
                detail: e,
            };
        }
    };
    let target = parsed.sanitize_host();
    let payload: &[u8] = if is_solana {
        br#"{"jsonrpc":"2.0","id":1,"method":"getHealth"}"#
    } else {
        br#"{"jsonrpc":"2.0","method":"eth_chainId","params":[],"id":1}"#
    };

    let t0 = Instant::now();
    match winhttp_request(
        "POST",
        &parsed,
        &[("Content-Type", "application/json")],
        Some(payload),
        PROBE_TIMEOUT_MS,
    ) {
        Ok((status, body)) => {
            let latency_ms = t0.elapsed().as_millis() as u64;
            if status != 200 {
                return ConnectivityItem {
                    label: label.to_string(),
                    target,
                    status: "fail".to_string(),
                    ok: false,
                    latency_ms: Some(latency_ms),
                    detail: format!("HTTP {}", status),
                };
            }
            let json: serde_json::Value = match serde_json::from_slice(&body) {
                Ok(v) => v,
                Err(_) => {
                    return ConnectivityItem {
                        label: label.to_string(),
                        target,
                        status: "fail".to_string(),
                        ok: false,
                        latency_ms: Some(latency_ms),
                        detail: "Phản hồi JSON-RPC không hợp lệ".to_string(),
                    };
                }
            };
            if let Some(err_obj) = json.get("error") {
                let code = err_obj.get("code").and_then(|c| c.as_i64()).unwrap_or(-1);
                return ConnectivityItem {
                    label: label.to_string(),
                    target,
                    status: "fail".to_string(),
                    ok: false,
                    latency_ms: Some(latency_ms),
                    detail: format!("RPC trả về lỗi (code {})", code),
                };
            }
            if is_solana {
                let res_str = json.get("result").and_then(|r| r.as_str()).unwrap_or("");
                if res_str == "ok" {
                    ConnectivityItem {
                        label: label.to_string(),
                        target,
                        status: "ok".to_string(),
                        ok: true,
                        latency_ms: Some(latency_ms),
                        detail: "Solana RPC khỏe (ok)".to_string(),
                    }
                } else {
                    ConnectivityItem {
                        label: label.to_string(),
                        target,
                        status: "fail".to_string(),
                        ok: false,
                        latency_ms: Some(latency_ms),
                        detail: "Solana RPC chưa sẵn sàng".to_string(),
                    }
                }
            } else {
                let chain_hex = json
                    .get("result")
                    .and_then(|r| r.as_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if chain_hex == "0xa4b1" {
                    ConnectivityItem {
                        label: label.to_string(),
                        target,
                        status: "ok".to_string(),
                        ok: true,
                        latency_ms: Some(latency_ms),
                        detail: "chainId 42161 (Arbitrum One)".to_string(),
                    }
                } else {
                    ConnectivityItem {
                        label: label.to_string(),
                        target,
                        status: "fail".to_string(),
                        ok: false,
                        latency_ms: Some(latency_ms),
                        detail: format!("Sai chainId: '{}' (cần 0xa4b1)", chain_hex),
                    }
                }
            }
        }
        Err(e) => ConnectivityItem {
            label: label.to_string(),
            target,
            status: "fail".to_string(),
            ok: false,
            latency_ms: Some(t0.elapsed().as_millis() as u64),
            detail: e,
        },
    }
}

fn probe_telegram_with_base(base_url: &str, token: &str, chat_id: &str) -> ConnectivityItem {
    let tok = token.trim();
    if tok.is_empty() {
        return ConnectivityItem {
            label: "TELEGRAM".to_string(),
            target: "api.telegram.org".to_string(),
            status: "skipped".to_string(),
            ok: false,
            latency_ms: None,
            detail: "Chưa cấu hình TELEGRAM_BOT_TOKEN".to_string(),
        };
    }
    if tok.chars().any(|c| c.is_whitespace() || c.is_control() || c == '/' || c == '?' || c == '#') {
        return ConnectivityItem {
            label: "TELEGRAM".to_string(),
            target: "api.telegram.org".to_string(),
            status: "fail".to_string(),
            ok: false,
            latency_ms: None,
            detail: "Định dạng TELEGRAM_BOT_TOKEN không hợp lệ".to_string(),
        };
    }

    let full_url = format!("{}/bot{}/getMe", base_url.trim_end_matches('/'), tok);
    let parsed = match parse_http_url(&full_url) {
        Ok(p) => p,
        Err(e) => {
            return ConnectivityItem {
                label: "TELEGRAM".to_string(),
                target: "api.telegram.org".to_string(),
                status: "fail".to_string(),
                ok: false,
                latency_ms: None,
                detail: e,
            };
        }
    };
    let target = parsed.sanitize_host();
    let t0 = Instant::now();
    match winhttp_request("GET", &parsed, &[], None, PROBE_TIMEOUT_MS) {
        Ok((status, body)) => {
            let latency_ms = t0.elapsed().as_millis() as u64;
            if status == 401 || status == 404 {
                return ConnectivityItem {
                    label: "TELEGRAM".to_string(),
                    target,
                    status: "fail".to_string(),
                    ok: false,
                    latency_ms: Some(latency_ms),
                    detail: format!("Token không hợp lệ hoặc bị từ chối (HTTP {})", status),
                };
            }
            if !(200..=299).contains(&status) {
                return ConnectivityItem {
                    label: "TELEGRAM".to_string(),
                    target,
                    status: "fail".to_string(),
                    ok: false,
                    latency_ms: Some(latency_ms),
                    detail: format!("HTTP {}", status),
                };
            }
            let json: serde_json::Value = match serde_json::from_slice(&body) {
                Ok(v) => v,
                Err(_) => {
                    return ConnectivityItem {
                        label: "TELEGRAM".to_string(),
                        target,
                        status: "fail".to_string(),
                        ok: false,
                        latency_ms: Some(latency_ms),
                        detail: "Phản hồi Telegram không hợp lệ".to_string(),
                    };
                }
            };
            if json.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                let username = json
                    .get("result")
                    .and_then(|r| r.get("username"))
                    .and_then(|u| u.as_str())
                    .unwrap_or("bot");
                let chat_note = if chat_id.trim().is_empty() {
                    "chưa điền Chat ID"
                } else {
                    "Chat ID đã đặt"
                };
                ConnectivityItem {
                    label: "TELEGRAM".to_string(),
                    target,
                    status: "ok".to_string(),
                    ok: true,
                    latency_ms: Some(latency_ms),
                    detail: format!("@{} ({})", username, chat_note),
                }
            } else {
                ConnectivityItem {
                    label: "TELEGRAM".to_string(),
                    target,
                    status: "fail".to_string(),
                    ok: false,
                    latency_ms: Some(latency_ms),
                    detail: "Telegram từ chối xác thực bot".to_string(),
                }
            }
        }
        Err(e) => ConnectivityItem {
            label: "TELEGRAM".to_string(),
            target,
            status: "fail".to_string(),
            ok: false,
            latency_ms: Some(t0.elapsed().as_millis() as u64),
            detail: e,
        },
    }
}

fn probe_supabase(supabase_url: &str, service_key: &str) -> ConnectivityItem {
    let base = supabase_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return ConnectivityItem {
            label: "SUPABASE".to_string(),
            target: "(tuỳ chọn)".to_string(),
            status: "skipped".to_string(),
            ok: false,
            latency_ms: None,
            detail: "Chưa cấu hình SUPABASE_URL (tuỳ chọn)".to_string(),
        };
    }

    let endpoint = format!("{}/rest/v1/", base);
    let parsed = match parse_http_url(&endpoint) {
        Ok(p) => p,
        Err(e) => {
            return ConnectivityItem {
                label: "SUPABASE".to_string(),
                target: "(URL không hợp lệ)".to_string(),
                status: "fail".to_string(),
                ok: false,
                latency_ms: None,
                detail: e,
            };
        }
    };
    let target = parsed.sanitize_host();

    let key = service_key.trim();
    if key.is_empty() {
        return ConnectivityItem {
            label: "SUPABASE".to_string(),
            target,
            status: "fail".to_string(),
            ok: false,
            latency_ms: None,
            detail: "Thiếu SUPABASE_ANON_KEY (hoặc SUPABASE_SERVICE_ROLE_KEY)".to_string(),
        };
    }
    if key.chars().any(|c| c == '\r' || c == '\n' || c.is_control()) {
        return ConnectivityItem {
            label: "SUPABASE".to_string(),
            target,
            status: "fail".to_string(),
            ok: false,
            latency_ms: None,
            detail: "Supabase key chứa ký tự không hợp lệ".to_string(),
        };
    }

    let auth_header = format!("Bearer {}", key);
    let t0 = Instant::now();
    match winhttp_request(
        "GET",
        &parsed,
        &[("apikey", key), ("Authorization", &auth_header)],
        None,
        PROBE_TIMEOUT_MS,
    ) {
        Ok((status, _body)) => {
            let latency_ms = t0.elapsed().as_millis() as u64;
            if (200..=299).contains(&status) {
                ConnectivityItem {
                    label: "SUPABASE".to_string(),
                    target,
                    status: "ok".to_string(),
                    ok: true,
                    latency_ms: Some(latency_ms),
                    detail: format!("PostgREST sẵn sàng (HTTP {})", status),
                }
            } else if status == 401 || status == 403 {
                ConnectivityItem {
                    label: "SUPABASE".to_string(),
                    target,
                    status: "fail".to_string(),
                    ok: false,
                    latency_ms: Some(latency_ms),
                    detail: format!("Supabase key bị từ chối (HTTP {})", status),
                }
            } else {
                ConnectivityItem {
                    label: "SUPABASE".to_string(),
                    target,
                    status: "fail".to_string(),
                    ok: false,
                    latency_ms: Some(latency_ms),
                    detail: format!("HTTP {}", status),
                }
            }
        }
        Err(e) => ConnectivityItem {
            label: "SUPABASE".to_string(),
            target,
            status: "fail".to_string(),
            ok: false,
            latency_ms: Some(t0.elapsed().as_millis() as u64),
            detail: e,
        },
    }
}

pub fn run_connectivity_tests(env_path: &Path, input: &TestConnectivityInput) -> ConnectivityReport {
    let env = EnvFile::load(env_path)
        .unwrap_or_else(|_| EnvFile::parse(env_path.to_path_buf(), ""));

    let tg_token = resolve_secret(&input.tg_token, &env, "TELEGRAM_BOT_TOKEN");
    let sb_anon = {
        let resolved = resolve_secret(&input.supabase_anon_key, &env, "SUPABASE_ANON_KEY");
        if resolved.trim().is_empty() {
            env.get("SUPABASE_ANON_KEY").unwrap_or("").trim().to_string()
        } else {
            resolved
        }
    };
    let sb_legacy = resolve_secret(
        &input.supabase_service_role_key,
        &env,
        "SUPABASE_SERVICE_ROLE_KEY",
    );
    let sb_key = if !sb_anon.trim().is_empty() {
        sb_anon
    } else {
        sb_legacy
    };
    let is_solana_net = input.network.to_lowercase().contains("sol");

    let mut rpc_targets: Vec<(&'static str, String, bool)> = Vec::new();
    let mut seen_urls: HashSet<String> = HashSet::new();

    for (label, raw) in [
        ("ARB_RPC_PRIMARY", input.arb_rpc_primary.trim()),
        ("ARB_RPC_FALLBACK_1", input.arb_rpc_fallback_1.trim()),
        ("ARB_RPC_FALLBACK_2", input.arb_rpc_fallback_2.trim()),
    ] {
        if !raw.is_empty() && seen_urls.insert(raw.to_string()) {
            rpc_targets.push((label, raw.to_string(), false));
        }
    }

    for (label, raw) in [
        ("RPC_URL_PRIMARY", input.rpc_primary.trim()),
        ("RPC_URL_FALLBACK", input.rpc_fallback.trim()),
    ] {
        if !raw.is_empty() && seen_urls.insert(raw.to_string()) {
            rpc_targets.push((label, raw.to_string(), is_solana_net));
        }
    }

    let mut items = Vec::new();
    if rpc_targets.is_empty() {
        items.push(ConnectivityItem {
            label: "RPC".to_string(),
            target: "(chưa điền)".to_string(),
            status: "skipped".to_string(),
            ok: false,
            latency_ms: None,
            detail: "Chưa cấu hình URL RPC nào".to_string(),
        });
    }

    let (rpc_items, tg_item, sb_item) = std::thread::scope(|s| {
        let rpc_handles: Vec<_> = rpc_targets
            .iter()
            .map(|(label, url, is_sol)| {
                let lbl = *label;
                let u = url.as_str();
                let sol = *is_sol;
                s.spawn(move || probe_rpc(lbl, u, sol))
            })
            .collect();

        let tg_handle = s.spawn(|| {
            probe_telegram_with_base("https://api.telegram.org", &tg_token, &input.tg_chat)
        });

        let sb_handle = s.spawn(|| probe_supabase(&input.supabase_url, &sb_key));

        let rpcs: Vec<ConnectivityItem> = rpc_handles
            .into_iter()
            .map(|h| h.join().unwrap_or_else(|_| ConnectivityItem {
                label: "RPC".to_string(),
                target: "-".to_string(),
                status: "fail".to_string(),
                ok: false,
                latency_ms: None,
                detail: "Lỗi luồng kiểm tra".to_string(),
            }))
            .collect();

        let tg = tg_handle.join().unwrap_or_else(|_| ConnectivityItem {
            label: "TELEGRAM".to_string(),
            target: "api.telegram.org".to_string(),
            status: "fail".to_string(),
            ok: false,
            latency_ms: None,
            detail: "Lỗi luồng kiểm tra".to_string(),
        });

        let sb = sb_handle.join().unwrap_or_else(|_| ConnectivityItem {
            label: "SUPABASE".to_string(),
            target: "-".to_string(),
            status: "fail".to_string(),
            ok: false,
            latency_ms: None,
            detail: "Lỗi luồng kiểm tra".to_string(),
        });

        (rpcs, tg, sb)
    });

    items.extend(rpc_items);
    items.push(tg_item);
    items.push(sb_item);

    let ok_count = items.iter().filter(|i| i.status == "ok").count();
    let fail_count = items.iter().filter(|i| i.status == "fail").count();
    let skip_count = items.iter().filter(|i| i.status == "skipped").count();
    let all_ok = fail_count == 0 && ok_count > 0;
    let total_checked = ok_count + fail_count;

    let summary = if total_checked == 0 {
        "Chưa có đầu mục nào được cấu hình để kiểm tra.".to_string()
    } else if fail_count == 0 {
        format!(
            "Kiểm tra kết nối: {}/{} đạt{}",
            ok_count,
            total_checked,
            if skip_count > 0 {
                format!(" ({} bỏ qua)", skip_count)
            } else {
                String::new()
            }
        )
    } else {
        format!(
            "Kiểm tra kết nối: {}/{} đạt, {} lỗi{}",
            ok_count,
            total_checked,
            fail_count,
            if skip_count > 0 {
                format!(", {} bỏ qua", skip_count)
            } else {
                String::new()
            }
        )
    };

    ConnectivityReport {
        all_ok,
        ok_count,
        fail_count,
        skip_count,
        summary,
        items,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::{Read, Write};
    use std::net::{Shutdown, TcpListener, TcpStream};
    use std::thread;

    /// Đọc trọn 1 HTTP request (headers + body theo Content-Length) để server mock không đóng
    /// socket khi còn byte chưa đọc (Windows sẽ gửi RST ⇒ WinHTTP 12030).
    fn read_http_request(stream: &mut TcpStream) -> String {
        let mut data = Vec::new();
        let mut buf = [0u8; 1024];
        let header_end = loop {
            let n = stream.read(&mut buf).unwrap_or(0);
            if n == 0 {
                break None;
            }
            data.extend_from_slice(&buf[..n]);
            if let Some(pos) = data.windows(4).position(|window| window == b"\r\n\r\n") {
                break Some(pos + 4);
            }
            if data.len() > 64 * 1024 {
                break None;
            }
        };
        if let Some(header_end) = header_end {
            let headers = String::from_utf8_lossy(&data[..header_end]);
            let content_length = headers
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    if name.trim().eq_ignore_ascii_case("content-length") {
                        value.trim().parse::<usize>().ok()
                    } else {
                        None
                    }
                })
                .unwrap_or(0);
            while data.len() < header_end + content_length {
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break;
                }
                data.extend_from_slice(&buf[..n]);
            }
        }
        String::from_utf8_lossy(&data).into_owned()
    }

    /// Ghi response rồi đóng nửa ghi đúng cách (FIN) thay vì drop ngay gây RST trên Windows.
    fn write_http_response(stream: &mut TcpStream, response: &str) {
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();
        let _ = stream.shutdown(Shutdown::Write);
    }

    #[test]
    fn test_parse_http_url_and_sanitization() {
        let p = parse_http_url("https://arb-mainnet.g.alchemy.com/v2/SECRET_API_KEY?foo=bar").unwrap();
        assert!(p.is_https);
        assert_eq!(p.host, "arb-mainnet.g.alchemy.com");
        assert_eq!(p.port, 443);
        assert_eq!(p.path_and_query, "/v2/SECRET_API_KEY?foo=bar");
        assert_eq!(p.sanitize_host(), "arb-mainnet.g.alchemy.com");

        let p_local = parse_http_url("http://127.0.0.1:8545/rpc?token=abc").unwrap();
        assert!(!p_local.is_https);
        assert_eq!(p_local.sanitize_host(), "127.0.0.1:8545");

        let p_v6 = parse_http_url("http://[::1]:8080/health").unwrap();
        assert_eq!(p_v6.host, "::1");
        assert_eq!(p_v6.port, 8080);
        assert_eq!(p_v6.sanitize_host(), "[::1]:8080");

        assert!(parse_http_url("ftp://example.com").is_err());
        assert!(parse_http_url("https://user:pass@example.com/rpc").is_err());
        assert!(parse_http_url("https://").is_err());
        assert!(parse_http_url("https://bad host.com").is_err());
    }

    #[test]
    fn test_winhttp_local_loopback_rpc_and_telegram_mock() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            for _ in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                let req = read_http_request(&mut stream);

                let (status_line, body) = if req.contains("POST /rpc") {
                    (
                        "HTTP/1.1 200 OK",
                        r#"{"jsonrpc":"2.0","id":1,"result":"0xa4b1"}"#,
                    )
                } else if req.contains("GET /botSECRET_TG_TOKEN/getMe") {
                    (
                        "HTTP/1.1 200 OK",
                        r#"{"ok":true,"result":{"id":1,"is_bot":true,"username":"ath_v3_test_bot"}}"#,
                    )
                } else {
                    (
                        "HTTP/1.1 401 Unauthorized",
                        r#"{"ok":false,"description":"Unauthorized"}"#,
                    )
                };

                let resp = format!(
                    "{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    status_line,
                    body.len(),
                    body
                );
                write_http_response(&mut stream, &resp);
            }
        });

        let base = format!("http://127.0.0.1:{}", addr.port());

        // 1. Mock Arbitrum RPC eth_chainId
        let rpc_res = probe_rpc("ARB_RPC_PRIMARY", &format!("{}/rpc?key=SECRET", base), false);
        assert!(rpc_res.ok, "expected RPC ok, got: {:?}", rpc_res);
        assert_eq!(rpc_res.target, format!("127.0.0.1:{}", addr.port()));
        assert!(!rpc_res.target.contains("SECRET"));
        assert!(rpc_res.detail.contains("42161"));

        // 2. Mock Telegram 200 OK
        let tg_ok = probe_telegram_with_base(&base, "SECRET_TG_TOKEN", "-100123");
        assert!(tg_ok.ok, "expected Telegram ok, got: {:?}", tg_ok);
        assert!(tg_ok.detail.contains("@ath_v3_test_bot"));
        assert!(!tg_ok.detail.contains("SECRET_TG_TOKEN"));

        // 3. Mock Telegram 401 Unauthorized (token must NOT leak)
        let tg_bad = probe_telegram_with_base(&base, "BAD_SECRET_TOK", "");
        assert!(!tg_bad.ok);
        assert_eq!(tg_bad.status, "fail");
        assert!(tg_bad.detail.contains("401"));
        assert!(!tg_bad.detail.contains("BAD_SECRET_TOK"));

        server.join().unwrap();
    }

    #[test]
    fn test_connectivity_resolves_masked_secrets_without_leaking() {
        let dir = std::env::temp_dir().join(format!("ath_conn_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let env_path = dir.join(".env");
        fs::write(
            &env_path,
            "TELEGRAM_BOT_TOKEN=secret_from_env\r\nSUPABASE_ANON_KEY=anon_from_env\r\nSUPABASE_SERVICE_ROLE_KEY=sb_from_env\r\n",
        )
        .unwrap();

        let env = EnvFile::load(&env_path).unwrap();
        assert_eq!(resolve_secret(MASKED_KEY, &env, "TELEGRAM_BOT_TOKEN"), "secret_from_env");
        assert_eq!(
            resolve_secret(MASKED_KEY, &env, "SUPABASE_ANON_KEY"),
            "anon_from_env"
        );
        assert_eq!(
            resolve_secret(MASKED_KEY, &env, "SUPABASE_SERVICE_ROLE_KEY"),
            "sb_from_env"
        );
        assert_eq!(resolve_secret("override_tok", &env, "TELEGRAM_BOT_TOKEN"), "override_tok");
        assert_eq!(resolve_secret("", &env, "TELEGRAM_BOT_TOKEN"), "");

        // Empty input report should skip cleanly without panicking
        let report = run_connectivity_tests(&env_path, &TestConnectivityInput::default());
        assert!(!report.all_ok);
        assert_eq!(report.fail_count, 0);
        assert!(report.skip_count >= 2);

        // Secret đã mã hóa DPAPI được giải mã trong RAM khi probe (không lộ ciphertext ra ngoài).
        let protected = engine::secret_store::protect_secret("secret_dpapi").unwrap();
        fs::write(&env_path, format!("TELEGRAM_BOT_TOKEN={protected}\r\n")).unwrap();
        let env_dpapi = EnvFile::load(&env_path).unwrap();
        assert_eq!(resolve_secret(MASKED_KEY, &env_dpapi, "TELEGRAM_BOT_TOKEN"), "secret_dpapi");
        // Ciphertext hỏng ⇒ rỗng (fail-closed), không trả nguyên chuỗi dpapi.
        fs::write(&env_path, "TELEGRAM_BOT_TOKEN=dpapi:%%%bad%%%\r\n").unwrap();
        let env_bad = EnvFile::load(&env_path).unwrap();
        assert_eq!(resolve_secret(MASKED_KEY, &env_bad, "TELEGRAM_BOT_TOKEN"), "");

        let _ = fs::remove_dir_all(&dir);
    }
}
