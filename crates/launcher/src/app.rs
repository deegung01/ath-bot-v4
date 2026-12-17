//! app.rs — Main WebView2 desktop window for ATH-Bot Desktop Launcher (`tao` + `wry`).
//! Bridges the Obsidian Pro HTML/CSS/JS UI to `ProcessManager`, `ProjectPaths`,
//! `EnvFile`, `keys`, and `settings` via IPC + periodic state push.

use std::fs;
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

use crate::connectivity::{run_connectivity_tests, TestConnectivityInput};
use crate::envfile::EnvFile;
use crate::keys::derive_address;
use crate::paths::ProjectPaths;
use crate::process::{ProcessManager, ProcessStatus};
use crate::settings::{
    clear_private_key, ensure_first_run_env, generate_auth_token, load_settings_dto,
    normalize_host, validate_and_save_settings, SaveSettingsInput, MASKED_KEY,
};

#[derive(Debug)]
enum UserEvent {
    PollTick,
    IpcMessage(String),
    ConnectivityResult(String),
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

    let ipc_proxy = proxy.clone();
    let webview: WebView = WebViewBuilder::new()
        .with_html(include_str!("ui.html"))
        .with_ipc_handler(move |req| {
            let _ = ipc_proxy.send_event(UserEvent::IpcMessage(req.body().clone()));
        })
        .build(&window)
        .expect("Failed to initialize Edge WebView2");

    let state = Arc::new(Mutex::new(AppState {
        process: ProcessManager::new(),
        paths: ProjectPaths::discover(),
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
                        "[OK] Đã tự khởi tạo cấu hình lần đầu (.env + API Token bảo mật 32-hex) — sẵn sàng bấm Khởi động!",
                    ),
                    Ok(false) => {}
                    Err(e) => st
                        .process
                        .add_log(&format!("[CẢNH BÁO] Khởi tạo .env lần đầu thất bại: {}", e)),
                }
            }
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
            let env_path = if let Ok(st) = state.lock() {
                let _ = ensure_first_run_env(&st.paths);
                st.paths.env_path.clone()
            } else {
                return;
            };
            let dto = load_settings_dto(&env_path);
            if let Ok(json) = serde_json::to_string(&dto.token) {
                let _ =
                    webview.evaluate_script(&format!("window.__ATH_ON_COPY_TOKEN__({});", json));
            }
            if let Ok(st) = state.lock() {
                open_dashboard(&st);
                st.process.add_log(
                    "[OK] Đã tự chép API Token vào Clipboard — nhấn Ctrl+V vào ô Token trên Web Dashboard để đăng nhập.",
                );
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
            st.cached_env_mtime = mtime;
            st.cached_env = Some(CachedEnv {
                network: env.get("NETWORK").unwrap_or("Arbitrum One").to_string(),
                mode: env.get("MODE").unwrap_or("PAPER").to_string(),
                host: env.get("DASHBOARD_HOST").unwrap_or("127.0.0.1").to_string(),
                port: env.get("DASHBOARD_PORT").unwrap_or("8787").to_string(),
                wallet: env.get("WALLET_ADDRESS").unwrap_or("").to_string(),
                has_private_key: env
                    .get("PRIVATE_KEY")
                    .map(|k| !k.trim().is_empty())
                    .unwrap_or(false),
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

    if let Err(e) = st.process.start(&core_exe, &work_dir, port) {
        st.process.add_log(&format!("[LỖI] {}", e));
    }
}

fn open_dashboard(st: &AppState) {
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

    let base_url = if host == "::1" {
        format!("http://[::1]:{}/", port)
    } else {
        format!("http://{}:{}/", host, port)
    };

    let auth_token = env.get("DASHBOARD_AUTH_TOKEN").unwrap_or("").trim();
    let url = if auth_token.is_empty() {
        base_url.clone()
    } else {
        format!("{}#token={}", base_url, auth_token)
    };

    st.process.add_log(&format!(
        "[Vỏ] Mở trình duyệt mặc định: {}{}",
        base_url,
        if auth_token.is_empty() { "" } else { " (tự động đăng nhập)" }
    ));

    thread::spawn(move || {
        let wide_op: Vec<u16> = "open\0".encode_utf16().collect();
        let wide_url: Vec<u16> = format!("{}\0", url).encode_utf16().collect();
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
