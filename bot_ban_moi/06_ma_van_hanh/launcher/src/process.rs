//! process.rs — Windows Job Object supervision, child process lifecycle, and circular log buffer.
//! Enforces:
//! - Spawning with CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP
//! - Job Object with JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
//! - 400-line circular log ring buffer
//! - Readiness detection via stdout scan & loopback GET /health
//! - Clean termination without orphans

use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::net::{SocketAddr, TcpStream};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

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

    pub fn start(&mut self, exe_path: &PathBuf, work_dir: &PathBuf, port: u16) -> Result<(), String> {
        // Anti-double-launch: check if already running internally
        {
            let lock = self.status.lock().unwrap();
            if let ProcessStatus::Running { .. } | ProcessStatus::Starting = *lock {
                return Err("Tiến trình backend đang chạy hoặc đang khởi động".to_string());
            }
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
        let mut cmd = Command::new(exe_path);
        cmd.current_dir(work_dir);
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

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

        // Spawn background reader thread for stdout
        let logs_stdout = Arc::clone(&self.logs);
        let seq_stdout = Arc::clone(&self.log_seq);
        let ready_stdout = Arc::clone(&self.ready);
        if let Some(out) = stdout {
            thread::spawn(move || {
                let reader = BufReader::new(out);
                for line in reader.lines().map_while(Result::ok) {
                    if line.contains("ARGX_API_OK") || line.contains("listening on") || line.contains("API server ready") {
                        ready_stdout.store(true, Ordering::SeqCst);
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

        // Spawn readiness polling thread (HTTP GET /health)
        let status_clone = Arc::clone(&self.status);
        let ready_clone = Arc::clone(&self.ready);
        let logs_poll = Arc::clone(&self.logs);
        let seq_poll = Arc::clone(&self.log_seq);
        thread::spawn(move || {
            let start = Instant::now();
            let mut detected = false;

            while start.elapsed() < Duration::from_secs(15) {
                if ready_clone.load(Ordering::SeqCst) || probe_health(port) {
                    ready_clone.store(true, Ordering::SeqCst);
                    let mut st = status_clone.lock().unwrap();
                    if let ProcessStatus::Starting = *st {
                        *st = ProcessStatus::Running { pid, port };
                    }
                    detected = true;
                    push_log(
                        &logs_poll,
                        &seq_poll,
                        format!("[Vỏ] Backend đã sẵn sàng tại http://127.0.0.1:{}/", port),
                    );
                    break;
                }
                thread::sleep(Duration::from_millis(250));
            }

            if !detected {
                let mut st = status_clone.lock().unwrap();
                if let ProcessStatus::Starting = *st {
                    *st = ProcessStatus::Running { pid, port }; // backend running even if health timeout
                }
            }
        });

        Ok(())
    }

    pub fn stop(&mut self) -> Result<(), String> {
        self.add_log("[Vỏ] Đang yêu cầu dừng tiến trình backend...");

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
        *self.status.lock().unwrap() = ProcessStatus::Stopped;
        self.add_log("[Vỏ] Tiến trình backend đã dừng hẳn");
        Ok(())
    }

    pub fn poll_exit(&mut self) {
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
                    *self.status.lock().unwrap() = ProcessStatus::Stopped;
                }
                Ok(None) => {}
                Err(e) => {
                    self.add_log(&format!("[Vỏ] Lỗi kiểm tra tiến trình: {}", e));
                }
            }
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

pub fn probe_health(port: u16) -> bool {
    use std::io::{Read, Write};
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_millis(300)) {
        Ok(s) => s,
        Err(_) => return false,
    };

    let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(300)));

    let req = format!("GET /health HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n", port);
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }

    let mut buf = [0u8; 256];
    if let Ok(n) = stream.read(&mut buf) {
        let resp = String::from_utf8_lossy(&buf[..n]);
        return resp.contains("200 OK") || resp.contains("\"ok\":true");
    }
    false
}

fn push_log(logs: &Arc<Mutex<VecDeque<String>>>, seq: &Arc<AtomicU64>, msg: String) {
    let mut lock = logs.lock().unwrap();
    if lock.len() >= MAX_LOG_LINES {
        lock.pop_front();
    }
    lock.push_back(msg);
    seq.fetch_add(1, Ordering::Release);
}
