//! process.rs — Windows Job Object supervision, child process lifecycle, and circular log buffer.
//! Enforces:
//! - Spawning with CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP
//! - Job Object with JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
//! - 400-line circular log ring buffer
//! - Readiness detection via stdout scan & loopback GET /health
//! - Clean termination without orphans

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, ErrorKind};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW};

pub const MAX_LOG_LINES: usize = 400;

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ProcessStatus {
    Stopped,
    Starting,
    Running { pid: u32, port: u16 },
    Error(String),
}

pub struct ProcessManager {
    child: Option<Child>,
    job_handle: HANDLE,
    logs: Arc<Mutex<VecDeque<String>>>,
    log_seq: Arc<AtomicU64>,
    status: Arc<Mutex<ProcessStatus>>,
    ready: Arc<AtomicBool>,
}

impl ProcessManager {
    pub fn new() -> Self {
        Self {
            child: None,
            job_handle: 0,
            logs: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_LOG_LINES))),
            log_seq: Arc::new(AtomicU64::new(0)),
            status: Arc::new(Mutex::new(ProcessStatus::Stopped)),
            ready: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn get_logs(&self) -> Vec<String> {
        let lock = self.logs.lock().unwrap();
        lock.iter().cloned().collect()
    }

    pub fn get_log_seq(&self) -> u64 {
        self.log_seq.load(Ordering::Acquire)
    }

    pub fn get_status(&self) -> ProcessStatus {
        let lock = self.status.lock().unwrap();
        lock.clone()
    }

    #[allow(dead_code)]
    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::SeqCst)
    }

    pub fn add_log(&self, msg: &str) {
        push_log(&self.logs, &self.log_seq, msg.to_string());
    }

    pub fn start(
        &mut self,
        exe_path: &PathBuf,
        work_dir: &PathBuf,
        env_path: &Path,
        port: u16,
    ) -> Result<(), String> {
        // Anti-double-launch: check if already running internally
        {
            let lock = self.status.lock().unwrap();
            if let ProcessStatus::Running { .. } | ProcessStatus::Starting = *lock {
                return Err("Tiến trình backend đang chạy hoặc đang khởi động".to_string());
            }
        }

        // Clean up any leftover child/job handle from a prior Error state before restart
        if self.child.is_some() || self.job_handle != 0 {
            self.terminate_child_and_job();
        }

        // Anti-double-launch: check if port is already occupied
        if is_port_in_use(port) {
            return Err(format!(
                "Cổng {} đã có ứng dụng khác đang chiếm giữ (có thể bot đã chạy từ trước)",
                port
            ));
        }

        if !exe_path.is_file() {
            return Err(format!("Không tìm thấy tệp thực thi: {}", exe_path.display()));
        }

        self.add_log(&format!(
            "[Vỏ] Đang khởi chạy: {} (thư mục: {})",
            exe_path.display(),
            work_dir.display()
        ));

        // Create Win32 Job Object with KILL_ON_JOB_CLOSE
        let job = unsafe { create_kill_on_close_job()? };
        self.job_handle = job;

        // Spawn child process with CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP
        // Backend phải đọc đúng file .env mà launcher đang dùng (kể cả khi cwd khác bố cục dev).
        let mut cmd = backend_command(exe_path, work_dir, env_path);

        let mut child = cmd.spawn().map_err(|e| {
            unsafe { CloseHandle(job) };
            self.job_handle = 0;
            format!("Không thể khởi chạy backend: {}", e)
        })?;

        let pid = child.id();

        // Assign child process to Job Object
        let child_raw_handle = child.as_raw_handle() as HANDLE;
        let assign_ok = unsafe { AssignProcessToJobObject(job, child_raw_handle) };
        if assign_ok == 0 {
            self.add_log("[Vỏ] CẢNH BÁO: Không thể gán tiến trình vào Job Object");
        } else {
            self.add_log(&format!("[Vỏ] Đã gắn tiến trình (PID {}) vào Job Object", pid));
        }

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        self.child = Some(child);
        self.ready.store(false, Ordering::SeqCst);
        *self.status.lock().unwrap() = ProcessStatus::Starting;

        let target_addr = Arc::new(Mutex::new(SocketAddr::new(
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            port,
        )));

        // Spawn background reader thread for stdout (discovers loopback bind address, never bypasses /health)
        let logs_stdout = Arc::clone(&self.logs);
        let seq_stdout = Arc::clone(&self.log_seq);
        let addr_stdout = Arc::clone(&target_addr);
        if let Some(out) = stdout {
            thread::spawn(move || {
                let reader = BufReader::new(out);
                for line in reader.lines().map_while(Result::ok) {
                    if let Some(addr) = parse_readiness_line(&line) {
                        *addr_stdout.lock().unwrap() = addr;
                    }
                    push_log(&logs_stdout, &seq_stdout, line);
                }
            });
        }

        // Spawn background reader thread for stderr
        let logs_stderr = Arc::clone(&self.logs);
        let seq_stderr = Arc::clone(&self.log_seq);
        if let Some(err) = stderr {
            thread::spawn(move || {
                let reader = BufReader::new(err);
                for line in reader.lines().map_while(Result::ok) {
                    push_log(&logs_stderr, &seq_stderr, format!("[LỖI] {}", line));
                }
            });
        }

        // Spawn fail-closed readiness polling thread (HTTP GET /health)
        let status_clone = Arc::clone(&self.status);
        let ready_clone = Arc::clone(&self.ready);
        let logs_poll = Arc::clone(&self.logs);
        let seq_poll = Arc::clone(&self.log_seq);
        thread::spawn(move || {
            supervise_startup(
                status_clone,
                ready_clone,
                target_addr,
                logs_poll,
                seq_poll,
                pid,
                Duration::from_secs(15),
                Duration::from_millis(250),
            );
        });

        Ok(())
    }

    fn terminate_child_and_job(&mut self) {
        if let Some(ref mut child) = self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.child = None;

        if self.job_handle != 0 {
            unsafe {
                TerminateJobObject(self.job_handle, 1);
                CloseHandle(self.job_handle);
            }
            self.job_handle = 0;
        }

        self.ready.store(false, Ordering::SeqCst);
    }

    pub fn stop(&mut self) -> Result<(), String> {
        self.add_log("[Vỏ] Đang yêu cầu dừng tiến trình backend...");
        self.terminate_child_and_job();
        *self.status.lock().unwrap() = ProcessStatus::Stopped;
        self.add_log("[Vỏ] Tiến trình backend đã dừng hẳn");
        Ok(())
    }

    pub fn poll_exit(&mut self) {
        let mut cleanup_hung_error = false;
        if let Some(ref mut child) = self.child {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let code = status.code().unwrap_or(-1);
                    self.add_log(&format!("[Vỏ] Tiến trình backend kết thúc với mã: {}", code));
                    self.child = None;
                    if self.job_handle != 0 {
                        unsafe { CloseHandle(self.job_handle) };
                        self.job_handle = 0;
                    }
                    self.ready.store(false, Ordering::SeqCst);
                    let mut st = self.status.lock().unwrap();
                    match *st {
                        ProcessStatus::Starting => {
                            *st = ProcessStatus::Error(format!(
                                "Tiến trình backend thoát sớm khi khởi động (mã {})",
                                code
                            ));
                        }
                        ProcessStatus::Running { .. } => {
                            *st = ProcessStatus::Stopped;
                        }
                        ProcessStatus::Stopped | ProcessStatus::Error(_) => {}
                    }
                }
                Ok(None) => {
                    if matches!(*self.status.lock().unwrap(), ProcessStatus::Error(_)) {
                        cleanup_hung_error = true;
                    }
                }
                Err(e) => {
                    self.add_log(&format!("[Vỏ] Lỗi kiểm tra tiến trình: {}", e));
                }
            }
        }
        if cleanup_hung_error {
            self.terminate_child_and_job();
        }
    }
}

impl Drop for ProcessManager {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

unsafe fn create_kill_on_close_job() -> Result<HANDLE, String> {
    let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
    if job == 0 {
        return Err("CreateJobObjectW thất bại".to_string());
    }

    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;

    let res = SetInformationJobObject(
        job,
        JobObjectExtendedLimitInformation,
        &info as *const _ as _,
        std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
    );

    if res == 0 {
        CloseHandle(job);
        return Err("SetInformationJobObject thất bại".to_string());
    }

    Ok(job)
}

fn is_port_in_use(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_ok()
}

/// Chuyển đường dẫn `.env` thành đường dẫn tuyệt đối (rel ⇒ ghép cwd hiện tại).
pub(crate) fn absolute_env_file_path(env_path: &Path) -> Option<PathBuf> {
    if env_path.as_os_str().is_empty() {
        return None;
    }
    if env_path.is_absolute() {
        Some(env_path.to_path_buf())
    } else {
        std::env::current_dir()
            .ok()
            .map(|cwd| cwd.join(env_path))
    }
}

/// Gắn `ARGX_ENV_FILE` (đường dẫn tuyệt đối) cho tiến trình backend con.
pub(crate) fn configure_backend_env_file(cmd: &mut Command, env_path: &Path) {
    if let Some(abs) = absolute_env_file_path(env_path) {
        cmd.env("ARGX_ENV_FILE", abs);
    }
}

/// Lệnh khởi chạy backend với đúng `.env` của launcher hiện tại (không discover lại).
fn backend_command(exe_path: &Path, work_dir: &Path, env_path: &Path) -> Command {
    let mut cmd = Command::new(exe_path);
    cmd.current_dir(work_dir);
    cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    configure_backend_env_file(&mut cmd, env_path);
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    cmd
}

const MAX_HEALTH_RESPONSE_BYTES: usize = 8192;

pub(crate) fn parse_readiness_line(line: &str) -> Option<SocketAddr> {
    let after = line
        .find("ATH_API_OK ")
        .map(|idx| &line[idx + "ATH_API_OK ".len()..])
        .or_else(|| {
            line.find("ARGX_API_OK ")
                .map(|idx| &line[idx + "ARGX_API_OK ".len()..])
        })?;

    let token = after.split_whitespace().next()?;
    let host_port = token.strip_prefix("http://")?.trim_end_matches('/');
    let normalized = if let Some(port_part) = host_port.strip_prefix("localhost:") {
        format!("127.0.0.1:{}", port_part)
    } else {
        host_port.to_string()
    };

    let addr: SocketAddr = normalized.parse().ok()?;
    if addr.ip().is_loopback() {
        Some(addr)
    } else {
        None
    }
}

fn parse_content_length(headers: &str) -> Result<Option<usize>, ()> {
    for line in headers.lines().skip(1) {
        if let Some((name, val)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                let len: usize = val.trim().parse().map_err(|_| ())?;
                return Ok(Some(len));
            }
        }
    }
    Ok(None)
}

pub(crate) fn is_healthy_http_response(raw: &[u8]) -> bool {
    let sep = match raw.windows(4).position(|w| w == b"\r\n\r\n") {
        Some(idx) => idx,
        None => return false,
    };

    let headers = match std::str::from_utf8(&raw[..sep]) {
        Ok(h) => h,
        Err(_) => return false,
    };

    let status_line = match headers.lines().next() {
        Some(l) => l.trim_end_matches('\r'),
        None => return false,
    };

    if !status_line.starts_with("HTTP/1.") || status_line.split_whitespace().nth(1) != Some("200") {
        return false;
    }

    let body = &raw[sep + 4..];
    let payload = match parse_content_length(headers) {
        Ok(Some(len)) => {
            if len > MAX_HEALTH_RESPONSE_BYTES || body.len() < len {
                return false;
            }
            &body[..len]
        }
        Ok(None) => body,
        Err(()) => return false,
    };

    match serde_json::from_slice::<Value>(payload) {
        Ok(val) => val.get("ok").and_then(|v| v.as_bool()) == Some(true),
        Err(_) => false,
    }
}

pub(crate) fn probe_health_addr(addr: SocketAddr) -> bool {
    use std::io::{Read, Write};
    let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_millis(300)) {
        Ok(s) => s,
        Err(_) => return false,
    };

    let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(300)));

    let req = format!(
        "GET /health HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
        addr
    );
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }

    let mut buf = Vec::with_capacity(512);
    let mut chunk = [0u8; 512];
    loop {
        if buf.len() >= MAX_HEALTH_RESPONSE_BYTES {
            break;
        }
        let max_read = std::cmp::min(chunk.len(), MAX_HEALTH_RESPONSE_BYTES - buf.len());
        match stream.read(&mut chunk[..max_read]) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if let Some(sep) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    if let Ok(headers) = std::str::from_utf8(&buf[..sep]) {
                        match parse_content_length(headers) {
                            Ok(Some(len)) => {
                                if len > MAX_HEALTH_RESPONSE_BYTES {
                                    return false;
                                }
                                if buf.len() - (sep + 4) >= len {
                                    break;
                                }
                            }
                            Ok(None) => {}
                            Err(()) => return false,
                        }
                    }
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }

    is_healthy_http_response(&buf)
}

#[allow(dead_code)]
pub fn probe_health(port: u16) -> bool {
    probe_health_addr(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port))
}

pub(crate) fn supervise_startup(
    status: Arc<Mutex<ProcessStatus>>,
    ready: Arc<AtomicBool>,
    target_addr: Arc<Mutex<SocketAddr>>,
    logs: Arc<Mutex<VecDeque<String>>>,
    log_seq: Arc<AtomicU64>,
    pid: u32,
    timeout: Duration,
    poll_interval: Duration,
) {
    let start = Instant::now();

    while start.elapsed() < timeout {
        if !matches!(*status.lock().unwrap(), ProcessStatus::Starting) {
            return;
        }

        let addr = *target_addr.lock().unwrap();
        if probe_health_addr(addr) {
            ready.store(true, Ordering::SeqCst);
            let mut transitioned = false;
            {
                let mut st = status.lock().unwrap();
                if matches!(*st, ProcessStatus::Starting) {
                    *st = ProcessStatus::Running {
                        pid,
                        port: addr.port(),
                    };
                    transitioned = true;
                }
            }
            if transitioned {
                push_log(
                    &logs,
                    &log_seq,
                    format!("[Vỏ] Backend đã sẵn sàng tại http://{}/", addr),
                );
            }
            return;
        }

        thread::sleep(poll_interval);
    }

    let mut timed_out = false;
    {
        let mut st = status.lock().unwrap();
        if matches!(*st, ProcessStatus::Starting) {
            *st = ProcessStatus::Error(format!(
                "Backend không phản hồi /health (timeout {}s)",
                timeout.as_secs().max(1)
            ));
            timed_out = true;
        }
    }
    if timed_out {
        push_log(
            &logs,
            &log_seq,
            "[LỖI] Backend không phản hồi /health — dừng khởi động (fail-closed)".to_string(),
        );
    }
}

fn push_log(logs: &Arc<Mutex<VecDeque<String>>>, seq: &Arc<AtomicU64>, msg: String) {
    let mut lock = logs.lock().unwrap();
    if lock.len() >= MAX_LOG_LINES {
        lock.pop_front();
    }
    lock.push_back(msg);
    seq.fetch_add(1, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{Ipv6Addr, TcpListener};

    #[test]
    fn test_configure_backend_env_file_passes_absolute_argx_env_file() {
        let cwd = std::env::current_dir().unwrap();
        let relative = PathBuf::from("argx").join(".env");
        let expected = cwd.join(&relative);

        assert_eq!(absolute_env_file_path(&relative), Some(expected.clone()));
        assert!(absolute_env_file_path(&relative).unwrap().is_absolute());

        let already_abs = cwd.join("release").join(".env");
        assert_eq!(absolute_env_file_path(&already_abs), Some(already_abs.clone()));
        assert_eq!(absolute_env_file_path(Path::new("")), None);

        let mut cmd = Command::new("ath_bot.exe");
        configure_backend_env_file(&mut cmd, &relative);
        let found: Vec<(String, Option<PathBuf>)> = cmd
            .get_envs()
            .filter(|(key, _)| key.to_string_lossy() == "ARGX_ENV_FILE")
            .map(|(key, value)| {
                (
                    key.to_string_lossy().into_owned(),
                    value.map(PathBuf::from),
                )
            })
            .collect();
        assert_eq!(
            found,
            vec![("ARGX_ENV_FILE".to_string(), Some(expected))],
            "backend con phải nhận ARGX_ENV_FILE tuyệt đối"
        );

        let mut abs_cmd = Command::new("ath_bot.exe");
        configure_backend_env_file(&mut abs_cmd, &already_abs);
        let abs_found = abs_cmd
            .get_envs()
            .find(|(key, _)| key.to_string_lossy() == "ARGX_ENV_FILE")
            .and_then(|(_, value)| value.map(PathBuf::from));
        assert_eq!(abs_found, Some(already_abs.clone()));

        // Đường production `ProcessManager::start` dùng `backend_command` với env_path của AppState
        // (không gọi lại ProjectPaths::discover ⇒ không lệch .env khi có ARGX_ENV_FILE).
        let cmd = backend_command(
            Path::new("ath_bot.exe"),
            Path::new("."),
            &already_abs,
        );
        let production_found = cmd
            .get_envs()
            .find(|(key, _)| key.to_string_lossy() == "ARGX_ENV_FILE")
            .and_then(|(_, value)| value.map(PathBuf::from));
        assert_eq!(production_found, Some(already_abs));
    }

    #[test]
    fn test_parse_readiness_line_ath_argx_ipv6_and_reject_non_loopback() {
        assert_eq!(
            parse_readiness_line("ATH_API_OK http://127.0.0.1:8787 mode=PAPER loopback_only=true"),
            Some(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 8787))
        );
        assert_eq!(
            parse_readiness_line("ATH_API_OK http://[::1]:9001 mode=PAPER"),
            Some(SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 9001))
        );
        assert_eq!(
            parse_readiness_line("ATH_API_OK http://localhost:8787"),
            Some(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 8787))
        );
        assert_eq!(
            parse_readiness_line("ARGX_API_OK http://127.0.0.1:8788"),
            Some(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 8788))
        );
        assert_eq!(parse_readiness_line("ATH_API_OK http://0.0.0.0:8787"), None);
        assert_eq!(parse_readiness_line("ATH_API_OK https://127.0.0.1:8787"), None);
        assert_eq!(parse_readiness_line("random log line"), None);
    }

    #[test]
    fn test_is_healthy_http_response_strict_status_and_json() {
        assert!(is_healthy_http_response(
            b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"ok\":true,\"local\":true,\"uptimeMs\":5}"
        ));
        assert!(is_healthy_http_response(
            b"HTTP/1.1 200 OK\r\nContent-Length: 12\r\n\r\n{\"ok\": true}"
        ));
        assert!(!is_healthy_http_response(
            b"HTTP/1.1 500 Internal Server Error\r\n\r\n{\"ok\":true}"
        ));
        assert!(!is_healthy_http_response(
            b"HTTP/1.1 200 OK\r\n\r\n{\"ok\":false}"
        ));
        assert!(!is_healthy_http_response(
            b"HTTP/1.1 200 OK\r\n\r\nnot-json"
        ));
        assert!(!is_healthy_http_response(b"HTTP/1.1 200 OK {\"ok\":true}"));
    }

    #[test]
    fn test_probe_health_addr_handles_fragmented_large_200_500_and_timeout() {
        // 1. Fragmented >256-byte response returning HTTP 200 {"ok":true}
        let listener_ok = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr_ok = listener_ok.local_addr().unwrap();
        let handle_ok = thread::spawn(move || {
            let (mut stream, _) = listener_ok.accept().unwrap();
            let mut req_buf = [0u8; 256];
            let _ = stream.read(&mut req_buf);
            let padding = "x".repeat(300);
            let body = "{\"ok\":true,\"uptimeMs\":1}";
            let headers = format!(
                "HTTP/1.1 200 OK\r\nX-Pad: {}\r\nContent-Length: {}\r\n\r\n",
                padding,
                body.len()
            );
            stream.write_all(headers.as_bytes()).unwrap();
            stream.flush().unwrap();
            thread::sleep(Duration::from_millis(20));
            stream.write_all(body.as_bytes()).unwrap();
            stream.flush().unwrap();
        });
        assert!(probe_health_addr(addr_ok));
        handle_ok.join().unwrap();

        // 2. HTTP 500 with {"ok":true} must fail
        let listener_500 = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr_500 = listener_500.local_addr().unwrap();
        let handle_500 = thread::spawn(move || {
            let (mut stream, _) = listener_500.accept().unwrap();
            let mut req_buf = [0u8; 256];
            let _ = stream.read(&mut req_buf);
            let resp = "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 11\r\n\r\n{\"ok\":true}";
            stream.write_all(resp.as_bytes()).unwrap();
        });
        assert!(!probe_health_addr(addr_500));
        handle_500.join().unwrap();

        // 3. Closed port must fail
        let dead_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let dead_addr = dead_listener.local_addr().unwrap();
        drop(dead_listener);
        assert!(!probe_health_addr(dead_addr));
    }

    #[test]
    fn test_supervise_startup_fail_closed_on_timeout_and_500_even_if_stdout_ready() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_srv = Arc::clone(&stop_flag);
        let srv = thread::spawn(move || {
            listener.set_nonblocking(true).unwrap();
            while !stop_srv.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let mut req_buf = [0u8; 256];
                        let _ = stream.read(&mut req_buf);
                        let resp =
                            "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 11\r\n\r\n{\"ok\":true}";
                        let _ = stream.write_all(resp.as_bytes());
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });

        let status = Arc::new(Mutex::new(ProcessStatus::Starting));
        let ready = Arc::new(AtomicBool::new(false));
        let target_addr = Arc::new(Mutex::new(addr));
        let logs = Arc::new(Mutex::new(VecDeque::new()));
        let log_seq = Arc::new(AtomicU64::new(0));

        // Simulate stdout readiness arriving without healthy /health
        assert_eq!(
            parse_readiness_line(&format!("ATH_API_OK http://{} mode=PAPER", addr)),
            Some(addr)
        );

        supervise_startup(
            Arc::clone(&status),
            Arc::clone(&ready),
            target_addr,
            Arc::clone(&logs),
            log_seq,
            4242,
            Duration::from_millis(160),
            Duration::from_millis(40),
        );

        stop_flag.store(true, Ordering::SeqCst);
        srv.join().unwrap();

        assert!(!ready.load(Ordering::SeqCst));
        let final_status = status.lock().unwrap().clone();
        assert!(matches!(final_status, ProcessStatus::Error(_)));
        let log_lines: Vec<String> = logs.lock().unwrap().iter().cloned().collect();
        assert!(log_lines.iter().any(|l| l.contains("[LỖI]")));
    }

    #[test]
    fn test_supervise_startup_transitions_to_running_on_200_ok_true() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut req_buf = [0u8; 256];
            let _ = stream.read(&mut req_buf);
            let resp = "HTTP/1.1 200 OK\r\nContent-Length: 11\r\n\r\n{\"ok\":true}";
            stream.write_all(resp.as_bytes()).unwrap();
        });

        let status = Arc::new(Mutex::new(ProcessStatus::Starting));
        let ready = Arc::new(AtomicBool::new(false));
        let target_addr = Arc::new(Mutex::new(addr));
        let logs = Arc::new(Mutex::new(VecDeque::new()));
        let log_seq = Arc::new(AtomicU64::new(0));

        supervise_startup(
            Arc::clone(&status),
            Arc::clone(&ready),
            target_addr,
            Arc::clone(&logs),
            log_seq,
            7777,
            Duration::from_secs(1),
            Duration::from_millis(30),
        );

        srv.join().unwrap();

        assert!(ready.load(Ordering::SeqCst));
        assert_eq!(
            *status.lock().unwrap(),
            ProcessStatus::Running {
                pid: 7777,
                port: addr.port()
            }
        );
    }
}
