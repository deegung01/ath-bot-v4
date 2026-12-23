//! app.rs — Main WebView2 desktop window for ATH-Bot Desktop Launcher (`tao` + `wry`).
//! Bridges the Obsidian Pro HTML/CSS/JS UI to `ProcessManager`, `ProjectPaths`,
//! `EnvFile`, `keys`, and `settings` via IPC + periodic state push.

use std::fs;
use std::path::Path;
use std::ptr;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::WindowBuilder;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use wry::{WebView, WebViewBuilder};

use crate::connectivity::{
    parse_http_url, run_connectivity_tests, winhttp_request, TestConnectivityInput,
};
use crate::envfile::EnvFile;
use crate::keys::derive_address;
use crate::paths::ProjectPaths;
use crate::process::{ProcessManager, ProcessStatus};
use crate::settings::{
    clear_private_key, ensure_first_run_env, generate_auth_token, load_settings_dto,
    normalize_host, validate_and_save_settings, SaveSettingsInput, MASKED_KEY,
};

/// Timeout xin one-time code từ API local (loopback) khi mở Dashboard bằng trình duyệt ngoài.
const AUTH_CODE_REQUEST_TIMEOUT_MS: i32 = 1_500;

#[derive(Debug)]
enum UserEvent {
    PollTick,
    IpcMessage(String),
    ConnectivityResult(String),
    LogLine(String),
}

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum IpcCommand {
    Init,
    StartBot,
    StopBot,
    RestartBot,
    OpenDashboard,
    CopyToken,
    LoadSettings,
    GenToken,
    DeriveAddress {
        network: String,
        #[serde(rename = "privateKey")]
        private_key: String,
    },
    SaveSettings(SaveSettingsInput),
    ClearPrivateKey,
    TestConnectivity(TestConnectivityInput),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StatePayload {
    status: &'static str,
    status_text: String,
    network: String,
    mode: String,
    host: String,
    port: String,
    wallet: String,
    has_private_key: bool,
    log_seq: u64,
    logs: Vec<String>,
}

#[derive(Clone)]
struct CachedEnv {
    network: String,
    mode: String,
    host: String,
    port: String,
    wallet: String,
    has_private_key: bool,
}

struct AppState {
    process: ProcessManager,
    paths: ProjectPaths,
    last_log_seq: u64,
    last_status_key: String,
    cached_env_mtime: Option<SystemTime>,
    cached_env: Option<CachedEnv>,
}

pub fn run_app() {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("ATH Bot — Control Center")
        .with_inner_size(LogicalSize::new(980.0, 740.0))
        .with_min_inner_size(LogicalSize::new(780.0, 600.0))
        .build(&event_loop)
        .expect("Failed to create launcher window");

    let paths = ProjectPaths::discover();
    let initial_auth_token = auth_token_from_env_file(&paths.env_path);
    let init_script = webview_auth_token_init_script(&initial_auth_token);

    let ipc_proxy = proxy.clone();
    let webview: WebView = WebViewBuilder::new()
        .with_html(include_str!("ui.html"))
        // Token Dashboard chỉ nằm trong RAM renderer WebView2 (`window.__ATH_AUTH_TOKEN__`),
        // không ghi localStorage, không nằm trong URL/history.
        .with_initialization_script(&init_script)
        .with_ipc_handler(move |req| {
            let _ = ipc_proxy.send_event(UserEvent::IpcMessage(req.body().clone()));
        })
        .build(&window)
        .expect("Failed to initialize Edge WebView2");

    let state = Arc::new(Mutex::new(AppState {
        process: ProcessManager::new(),
        paths,
        last_log_seq: u64::MAX,
        last_status_key: String::new(),
        cached_env_mtime: None,
        cached_env: None,
    }));

    // 250ms background ticker for live log & process status updates
    let tick_proxy = proxy.clone();
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(250));
        if tick_proxy.send_event(UserEvent::PollTick).is_err() {
            break;
        }
    });

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if let Ok(mut st) = state.lock() {
                    let _ = st.process.stop();
                }
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(UserEvent::PollTick) => {
                push_state(&state, &webview, false);
            }
            Event::UserEvent(UserEvent::IpcMessage(raw)) => {
                handle_ipc(&raw, &state, &webview, &proxy);
            }
            Event::UserEvent(UserEvent::ConnectivityResult(json)) => {
                let _ = webview.evaluate_script(&format!(
                    "window.__ATH_ON_CONNECTIVITY_TEST__({});",
                    json
                ));
            }
            Event::UserEvent(UserEvent::LogLine(line)) => {
                if let Ok(st) = state.lock() {
                    st.process.add_log(&line);
                }
            }
            _ => {}
        }
    });
}

fn handle_ipc(
    raw: &str,
    state: &Arc<Mutex<AppState>>,
    webview: &WebView,
    proxy: &EventLoopProxy<UserEvent>,
) {
    let cmd: IpcCommand = match serde_json::from_str(raw) {
        Ok(c) => c,
        Err(e) => {
            if let Ok(st) = state.lock() {
                st.process.add_log(&format!("[Vỏ] Lỗi IPC JSON: {}", e));
            }
            return;
        }
    };

    match cmd {
        IpcCommand::Init => {
            if let Ok(st) = state.lock() {
                match ensure_first_run_env(&st.paths) {
                    Ok(true) => st.process.add_log(
                        "[OK] Đã tự khởi tạo cấu hình lần đầu (.env + mã kết nối bảo mật 32-hex) — sẵn sàng bấm “Bắt đầu bot”!",
                    ),
                    Ok(false) => {}
                    Err(e) => st
                        .process
                        .add_log(&format!("[CẢNH BÁO] Khởi tạo .env lần đầu thất bại: {}", e)),
                }
            }
            sync_webview_auth_token(state, webview);
            push_state(state, webview, true);
        }
        IpcCommand::StartBot => {
            if let Ok(mut st) = state.lock() {
                if let Err(e) = ensure_first_run_env(&st.paths) {
                    st.process
                        .add_log(&format!("[CẢNH BÁO] Khởi tạo .env lần đầu thất bại: {}", e));
                }
                start_bot(&mut st);
            }
            sync_webview_auth_token(state, webview);
            push_state(state, webview, true);
        }
        IpcCommand::StopBot => {
            if let Ok(mut st) = state.lock() {
                let _ = st.process.stop();
            }
            push_state(state, webview, true);
        }
        IpcCommand::RestartBot => {
            if let Ok(mut st) = state.lock() {
                let _ = st.process.stop();
                thread::sleep(Duration::from_millis(400));
                start_bot(&mut st);
            }
            push_state(state, webview, true);
        }
        IpcCommand::OpenDashboard => {
            // Không tự chép token vào Clipboard khi mở Dashboard; chỉ nút “Chép mã kết nối” (CopyToken) mới chép.
            // Bot chưa chạy ⇒ nhắc bấm “Bắt đầu bot” thay vì mở cổng chưa có dịch vụ.
            if let Ok(st) = state.lock() {
                let _ = ensure_first_run_env(&st.paths);
                let ready = matches!(
                    st.process.get_status(),
                    ProcessStatus::Running { .. } | ProcessStatus::Starting
                );
                if ready {
                    open_dashboard(&st, proxy);
                    st.process.add_log(
                        "[Vỏ] Đang mở Dashboard — chỉ chép mã kết nối vào Clipboard khi bấm nút “Chép mã kết nối”.",
                    );
                } else {
                    st.process.add_log(
                        "[CẢNH BÁO] Bot chưa chạy — bấm “Bắt đầu bot” trước khi bấm “Mở Dashboard”.",
                    );
                }
            }
            push_state(state, webview, true);
        }
        IpcCommand::CopyToken => {
            let env_path = state.lock().unwrap().paths.env_path.clone();
            let dto = load_settings_dto(&env_path);
            if let Ok(json) = serde_json::to_string(&dto.token) {
                let _ = webview.evaluate_script(&format!("window.__ATH_ON_COPY_TOKEN__({});", json));
            }
        }
        IpcCommand::LoadSettings => {
            let env_path = if let Ok(st) = state.lock() {
                let _ = ensure_first_run_env(&st.paths);
                st.paths.env_path.clone()
            } else {
                return;
            };
            let dto = load_settings_dto(&env_path);
            if let Ok(json) = serde_json::to_string(&dto) {
                let _ = webview.evaluate_script(&format!("window.__ATH_ON_SETTINGS__({});", json));
            }
        }
        IpcCommand::GenToken => {
            let token = generate_auth_token();
            if let Ok(json) = serde_json::to_string(&token) {
                let _ = webview.evaluate_script(&format!("window.__ATH_ON_TOKEN__({});", json));
            }
        }
        IpcCommand::DeriveAddress {
            network,
            private_key,
        } => {
            let trimmed = private_key.trim();
            let resp = if trimmed.is_empty() || trimmed == MASKED_KEY {
                serde_json::json!({
                    "ok": false,
                    "error": "Cần nhập khoá riêng mới vào ô để suy ra địa chỉ ví."
                })
            } else {
                match derive_address(&network, trimmed) {
                    Ok(address) => serde_json::json!({
                        "ok": true,
                        "network": network,
                        "address": address
                    }),
                    Err(e) => serde_json::json!({
                        "ok": false,
                        "error": e
                    }),
                }
            };
            let _ = webview.evaluate_script(&format!("window.__ATH_ON_DERIVE__({});", resp));
        }
        IpcCommand::SaveSettings(input) => {
            let env_path = state.lock().unwrap().paths.env_path.clone();
            let resp = match validate_and_save_settings(&env_path, &input) {
                Ok(msg) => serde_json::json!({ "ok": true, "message": msg }),
                Err(err) => serde_json::json!({ "ok": false, "message": err }),
            };
            let _ = webview.evaluate_script(&format!("window.__ATH_ON_SAVE_RESULT__({});", resp));
            sync_webview_auth_token(state, webview);
            push_state(state, webview, true);
        }
        IpcCommand::ClearPrivateKey => {
            let env_path = state.lock().unwrap().paths.env_path.clone();
            let resp = match clear_private_key(&env_path) {
                Ok(msg) => serde_json::json!({ "ok": true, "clearedKey": true, "message": msg }),
                Err(err) => serde_json::json!({ "ok": false, "message": err }),
            };
            let _ = webview.evaluate_script(&format!("window.__ATH_ON_SAVE_RESULT__({});", resp));
            push_state(state, webview, true);
        }
        IpcCommand::TestConnectivity(input) => {
            let env_path = state.lock().unwrap().paths.env_path.clone();
            let state_bg = Arc::clone(state);
            let proxy_bg = proxy.clone();
            thread::spawn(move || {
                let report = run_connectivity_tests(&env_path, &input);
                if let Ok(st) = state_bg.lock() {
                    st.process.add_log(&format!("[Vỏ] {}", report.summary));
                }
                if let Ok(json) = serde_json::to_string(&report) {
                    let _ = proxy_bg.send_event(UserEvent::ConnectivityResult(json));
                }
            });
        }
    }
}

/// Có private key đã lưu theo mạng: Solana ưu tiên `SOLANA_PRIVATE_KEY` (fallback `PRIVATE_KEY`).
fn env_has_private_key(network: &str, env: &EnvFile) -> bool {
    let non_empty = |key: &str| {
        env.get(key)
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false)
    };
    if network.trim().eq_ignore_ascii_case("solana") {
        non_empty("SOLANA_PRIVATE_KEY") || non_empty("PRIVATE_KEY")
    } else {
        non_empty("PRIVATE_KEY")
    }
}

fn push_state(state: &Arc<Mutex<AppState>>, webview: &WebView, force: bool) {
    let payload_opt = {
        let mut st = match state.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        st.process.poll_exit();

        let log_seq = st.process.get_log_seq();
        let proc_status = st.process.get_status();
        let (status, status_text) = match &proc_status {
            ProcessStatus::Running { pid, port } => {
                ("running", format!("Đang chạy (PID {}, :{})", pid, port))
            }
            ProcessStatus::Starting => ("starting", "Đang khởi động...".to_string()),
            ProcessStatus::Stopped => ("stopped", "Đã dừng".to_string()),
            ProcessStatus::Error(e) => ("error", format!("Lỗi: {}", e)),
        };

        let mtime = fs::metadata(&st.paths.env_path)
            .and_then(|m| m.modified())
            .ok();
        if force || st.cached_env.is_none() || mtime != st.cached_env_mtime {
            let env = EnvFile::load(&st.paths.env_path)
                .unwrap_or_else(|_| EnvFile::parse(st.paths.env_path.clone(), ""));
            let network_label = env.get("NETWORK").unwrap_or("Arbitrum One").to_string();
            let has_private_key = env_has_private_key(&network_label, &env);
            st.cached_env_mtime = mtime;
            st.cached_env = Some(CachedEnv {
                network: network_label,
                mode: env.get("MODE").unwrap_or("PAPER").to_string(),
                host: env.get("DASHBOARD_HOST").unwrap_or("127.0.0.1").to_string(),
                port: env.get("DASHBOARD_PORT").unwrap_or("8787").to_string(),
                wallet: env.get("WALLET_ADDRESS").unwrap_or("").to_string(),
                has_private_key,
            });
        }
        let cenv = st.cached_env.as_ref().unwrap().clone();

        let status_key = format!(
            "{}|{}|{}|{}|{}|{}|{}|{}",
            status,
            status_text,
            cenv.network,
            cenv.mode,
            cenv.host,
            cenv.port,
            cenv.wallet,
            cenv.has_private_key
        );

        if !force && log_seq == st.last_log_seq && status_key == st.last_status_key {
            None
        } else {
            let logs = st.process.get_logs();
            st.last_log_seq = log_seq;
            st.last_status_key = status_key;
            Some(StatePayload {
                status,
                status_text,
                network: cenv.network,
                mode: cenv.mode,
                host: cenv.host,
                port: cenv.port,
                wallet: cenv.wallet,
                has_private_key: cenv.has_private_key,
                log_seq,
                logs,
            })
        }
    };

    if let Some(payload) = payload_opt {
        if let Ok(json) = serde_json::to_string(&payload) {
            let _ = webview.evaluate_script(&format!("window.__ATH_ON_STATE__({});", json));
        }
    }
}

fn start_bot(st: &mut AppState) {
    let core_exe = match st.paths.core_exe {
        Some(ref p) => p.clone(),
        None => {
            st.process
                .add_log("[LỖI] Không tìm thấy tệp thực thi backend ath_bot.exe");
            return;
        }
    };

    let env = EnvFile::load(&st.paths.env_path)
        .unwrap_or_else(|_| EnvFile::parse(st.paths.env_path.clone(), ""));
    let port: u16 = env
        .get("DASHBOARD_PORT")
        .and_then(|p| p.parse().ok())
        .unwrap_or(8787);

    let work_dir = st
        .paths
        .core_exe
        .as_ref()
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| st.paths.root_dir.clone());

    let env_path = st.paths.env_path.clone();
    if let Err(e) = st.process.start(&core_exe, &work_dir, &env_path, port) {
        st.process.add_log(&format!("[LỖI] {}", e));
    }
}

/// Sinh script inject token Dashboard vào RAM của WebView2 (`window.__ATH_AUTH_TOKEN__`).
/// Token chỉ tồn tại trong bộ nhớ renderer: KHÔNG ghi localStorage/sessionStorage, KHÔNG đưa
/// vào URL/history và không bao giờ được log.
pub fn webview_auth_token_init_script(token: &str) -> String {
    let json = serde_json::to_string(token.trim()).unwrap_or_else(|_| "\"\"".to_string());
    format!("window.__ATH_AUTH_TOKEN__ = {};", json)
}

fn auth_token_from_env_file(env_path: &Path) -> String {
    EnvFile::load(env_path)
        .ok()
        .and_then(|env| {
            env.get("DASHBOARD_AUTH_TOKEN")
                .map(|token| token.trim().to_string())
        })
        .unwrap_or_default()
}

/// Đồng bộ `window.__ATH_AUTH_TOKEN__` khi token trong `.env` thay đổi (first-run / lưu cài đặt).
fn sync_webview_auth_token(state: &Arc<Mutex<AppState>>, webview: &WebView) {
    let token = match state.lock() {
        Ok(st) => auth_token_from_env_file(&st.paths.env_path),
        Err(_) => return,
    };
    let _ = webview.evaluate_script(&webview_auth_token_init_script(&token));
}

fn dashboard_base_url(host: &str, port: u16) -> String {
    if host == "::1" {
        format!("http://[::1]:{}/", port)
    } else {
        format!("http://{}:{}/", host, port)
    }
}

/// URL Dashboard cho trình duyệt ngoài: chỉ chứa one-time `auth_code`, KHÔNG bao giờ chứa Bearer token.
fn dashboard_one_time_url(base_url: &str, code: &str) -> String {
    format!("{}?auth_code={}", base_url, code)
}

fn is_valid_one_time_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 256
        && code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Gọi `POST /api/auth/issue-code` bằng `Authorization: Bearer <token>` (token launcher biết),
/// nhận one-time code sống 30 giây. Thông báo lỗi không chứa token/code.
pub fn request_one_time_auth_code(base_url: &str, bearer_token: &str) -> Result<String, String> {
    let token = bearer_token.trim();
    if token.is_empty() {
        return Err("thiếu DASHBOARD_AUTH_TOKEN".to_string());
    }
    let base = base_url.trim_end_matches('/');
    let endpoint = format!("{}/api/auth/issue-code", base);
    let parsed = parse_http_url(&endpoint)?;
    let auth_header = format!("Bearer {}", token);
    let (status, body) = winhttp_request(
        "POST",
        &parsed,
        &[
            ("Authorization", auth_header.as_str()),
            ("Content-Type", "application/json"),
        ],
        // Endpoint không đọc body; gửi body rỗng tránh server đóng kết nối khi còn byte chưa đọc.
        None,
        AUTH_CODE_REQUEST_TIMEOUT_MS,
    )?;
    if status != 200 {
        return Err(format!("API issue-code trả HTTP {}", status));
    }
    let json: serde_json::Value = serde_json::from_slice(&body)
        .map_err(|_| "phản hồi issue-code không phải JSON hợp lệ".to_string())?;
    let code = json
        .get("code")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|code| !code.is_empty())
        .ok_or_else(|| "phản hồi issue-code thiếu code".to_string())?;
    if !is_valid_one_time_code(code) {
        return Err("mã kết nối một lần không hợp lệ".to_string());
    }
    Ok(code.to_string())
}

fn open_dashboard(st: &AppState, proxy: &EventLoopProxy<UserEvent>) {
    let env = EnvFile::load(&st.paths.env_path)
        .unwrap_or_else(|_| EnvFile::parse(st.paths.env_path.clone(), ""));
    let raw_host = env.get("DASHBOARD_HOST").unwrap_or("127.0.0.1");
    let host = match normalize_host(raw_host) {
        Ok(h) => h,
        Err(_) => {
            st.process
                .add_log("[CẢNH BÁO] Từ chối mở URL không thuộc Loopback (Luật bảo mật L5)");
            return;
        }
    };
    let port: u16 = env
        .get("DASHBOARD_PORT")
        .and_then(|p| p.parse().ok())
        .unwrap_or(8787);

    let base_url = dashboard_base_url(host, port);
    let auth_token = env
        .get("DASHBOARD_AUTH_TOKEN")
        .unwrap_or("")
        .trim()
        .to_string();
    let proxy_bg = proxy.clone();

    thread::spawn(move || {
        // Không đưa Bearer token vào URL/history: xin one-time code (30s, dùng 1 lần) qua header
        // Authorization rồi mở `http://loopback:<port>/?auth_code=<code>`.
        let (open_url, log_line) = if auth_token.is_empty() {
            (
                format!("{}?v={}", base_url, env!("CARGO_PKG_VERSION")),
                format!("[Vỏ] Mở trình duyệt mặc định: {}", base_url),
            )
        } else {
            match request_one_time_auth_code(&base_url, &auth_token) {
                Ok(code) => (
                    dashboard_one_time_url(&base_url, &code),
                    format!(
                        "[Vỏ] Mở trình duyệt mặc định: {} (đăng nhập bằng mã kết nối một lần)",
                        base_url
                    ),
                ),
                Err(err) => (
                    base_url.clone(),
                    format!(
                        "[CẢNH BÁO] Không xin được mã kết nối một lần từ API ({}). Mở Dashboard ở chế độ nhập mã kết nối thủ công.",
                        err
                    ),
                ),
            }
        };
        let _ = proxy_bg.send_event(UserEvent::LogLine(log_line));

        let wide_op: Vec<u16> = "open\0".encode_utf16().collect();
        let wide_url: Vec<u16> = format!("{}\0", open_url).encode_utf16().collect();
        unsafe {
            ShellExecuteW(
                0,
                wide_op.as_ptr(),
                wide_url.as_ptr(),
                ptr::null(),
                ptr::null(),
                SW_SHOWNORMAL,
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{Shutdown, TcpListener, TcpStream};

    /// Đọc trọn HTTP request (headers + body) trước khi trả lời để tránh RST/12030 trên Windows.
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

    fn write_http_response(stream: &mut TcpStream, response: &str) {
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();
        let _ = stream.shutdown(Shutdown::Write);
    }

    #[test]
    fn webview_init_script_injects_token_in_ram_only() {
        let script = webview_auth_token_init_script("secret\"to\nken");
        assert!(script.starts_with("window.__ATH_AUTH_TOKEN__ = "));
        assert!(script.contains(r#""secret\"to\nken""#));
        assert_eq!(webview_auth_token_init_script("  abc  "), "window.__ATH_AUTH_TOKEN__ = \"abc\";");
        assert!(!script.contains("localStorage"));
        assert!(!script.contains("sessionStorage"));
        assert!(!script.contains("location"));
        assert!(!script.contains("history"));
    }

    #[test]
    fn one_time_dashboard_url_never_contains_bearer_token() {
        let base = dashboard_base_url("127.0.0.1", 8787);
        assert_eq!(base, "http://127.0.0.1:8787/");
        let url = dashboard_one_time_url(&base, "abc123");
        assert_eq!(url, "http://127.0.0.1:8787/?auth_code=abc123");
        assert!(!url.contains("token="));
        assert!(!url.contains('#'));
        assert_eq!(dashboard_base_url("::1", 8787), "http://[::1]:8787/");
    }

    #[test]
    fn request_one_time_auth_code_sends_bearer_header_and_parses_code() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let req = read_http_request(&mut stream);
            assert!(req.starts_with("POST /api/auth/issue-code "), "{req}");
            assert!(
                req.to_ascii_lowercase()
                    .contains("authorization: bearer test_token_123"),
                "{req}"
            );
            assert!(!req.contains("GET /?token"), "bearer token must not be placed in URL");
            let body = r#"{"ok":true,"code":"abcdef012345","expiresInSec":30}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            write_http_response(&mut stream, &resp);
        });
        let base = format!("http://127.0.0.1:{}/", addr.port());
        let code = request_one_time_auth_code(&base, "test_token_123").unwrap();
        assert_eq!(code, "abcdef012345");
        server.join().unwrap();
    }

    #[test]
    fn request_one_time_auth_code_rejects_http_error_and_bad_code_without_leaking_token() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            for response in [
                (
                    "HTTP/1.1 401 Unauthorized",
                    r#"{"error":"unauthorized"}"#,
                ),
                (
                    "HTTP/1.1 200 OK",
                    r#"{"ok":true,"code":"bad code&inject=1"}"#,
                ),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let _req = read_http_request(&mut stream);
                let resp = format!(
                    "{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    response.0,
                    response.1.len(),
                    response.1
                );
                write_http_response(&mut stream, &resp);
            }
        });
        let base = format!("http://127.0.0.1:{}/", addr.port());
        let err_401 = request_one_time_auth_code(&base, "SUPER_SECRET_BEARER").unwrap_err();
        assert_eq!(err_401, "API issue-code trả HTTP 401");
        assert!(!err_401.contains("SUPER_SECRET_BEARER"));
        let err_bad = request_one_time_auth_code(&base, "SUPER_SECRET_BEARER").unwrap_err();
        assert_eq!(err_bad, "mã kết nối một lần không hợp lệ");
        assert!(!err_bad.contains("SUPER_SECRET_BEARER"));
        server.join().unwrap();
    }

    #[test]
    fn state_private_key_flag_tracks_solana_key_and_falls_back_to_legacy() {
        let sol_only = EnvFile::parse(
            std::path::PathBuf::from(".env"),
            "NETWORK=Solana\r\nSOLANA_PRIVATE_KEY=sol-secret\r\nPRIVATE_KEY=\r\n",
        );
        assert!(env_has_private_key("Solana", &sol_only));
        assert!(
            !env_has_private_key("Arbitrum One", &sol_only),
            "Arbitrum chỉ đọc PRIVATE_KEY, không lấy nhầm SOLANA_PRIVATE_KEY"
        );

        let sol_legacy = EnvFile::parse(
            std::path::PathBuf::from(".env"),
            "NETWORK=Solana\r\nPRIVATE_KEY=legacy-secret\r\n",
        );
        assert!(env_has_private_key("Solana", &sol_legacy));

        let arb = EnvFile::parse(
            std::path::PathBuf::from(".env"),
            "NETWORK=Arbitrum One\r\nPRIVATE_KEY=evm-secret\r\n",
        );
        assert!(env_has_private_key("Arbitrum One", &arb));

        let empty = EnvFile::parse(std::path::PathBuf::from(".env"), "NETWORK=Solana\r\n");
        assert!(!env_has_private_key("Solana", &empty));
    }
}
