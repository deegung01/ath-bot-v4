//! Chỉ báo HOST của dashboard (§107 "Local runtime" + §166) — port `argx/src/dashboard/status_host.ts`.
//!
//! Nguyên tắc: **chỉ đọc những gì thật sự đọc được từ đĩa**. Nhân bot chưa có nguồn cho chỉ báo nào ⇒
//! `None` + một dòng `notes` — KHÔNG bịa `0`/`true` cho đủ danh sách (bài học B10: số không nguồn = lỗi).
//!
//! Ba chỉ báo được THI HÀNH thật ở đây (không chỉ khai báo):
//!  - `SERVICE_RUNNING` **suy từ nhịp tim** (`HEARTBEAT_FILE` + `HEARTBEAT_MAX_AGE_MS`), không phải hằng
//!    `true` — W1 của P8-4: nhân bot chết mà dashboard vẫn báo RUNNING là lớp lỗi bị bịt ở lượt đó.
//!  - `DISK_FREE` đọc **thật** bằng `GetDiskFreeSpaceExW` (Windows) — không dùng crate ngoài; máy chạy
//!    bot chỉ còn ~12 GB nên con số này phải có nguồn thật, và `None` khi không đọc được.
//!  - `dbSizeBytes`/`walSizeBytes` lấy từ `metadata` của file DB + `-wal` (0 byte ⇒ WAL chưa tồn tại).

use std::path::Path;
use std::time::Duration;

use serde_json::{json, Map, Value};

use crate::app::AppState;

/// Trần thời gian một lần probe `eth_chainId` (quá hạn ⇒ endpoint được coi là KHÔNG sống).
pub const RPC_PROBE_TIMEOUT_S: u64 = 5;

/// Endpoint RPC nào đang được hỏi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RpcEndpoint {
    Primary,
    Fallback,
    Fallback2,
}

/// Kết quả probe MỘT endpoint: (sống, độ trễ ms — `Some` khi đã đo, kể cả khi lỗi nhanh).
pub type RpcProbeResult = (bool, Option<i64>);

/// Kết quả probe các endpoint của MỘT lượt dựng `/api/status`. `None` = chưa probe (không khai URL
/// trong `.env`, hoặc client lỗi) ⇒ payload giữ `null` + note (KHÔNG bịa `false`).
#[derive(Debug, Clone, Copy, Default)]
pub struct RpcProbe {
    pub primary: Option<RpcProbeResult>,
    pub fallback: Option<RpcProbeResult>,
    pub fallback2: Option<RpcProbeResult>,
}

impl RpcProbe {
    pub fn is_empty(&self) -> bool {
        self.primary.is_none() && self.fallback.is_none() && self.fallback2.is_none()
    }
}

/// Client probe (dựng **LƯỜI** — cùng lý do `Feeds`: `reqwest::blocking` tự dựng runtime tokio,
/// drop trong ngữ cảnh async ⇒ panic; probe CHỈ được gọi trong `spawn_blocking`).
fn probe_client() -> Result<&'static reqwest::blocking::Client, String> {
    static CLIENT: std::sync::OnceLock<Result<reqwest::blocking::Client, String>> =
        std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(RPC_PROBE_TIMEOUT_S))
                .user_agent("argx-dashboard/0.1 (read-only local observer)")
                .build()
                .map_err(|e| format!("RPC_PROBE_CLIENT: {e}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

fn resolve_probe_url(state: &AppState, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        state
            .env_str(key)
            .map(str::to_string)
            .or_else(|| {
                std::env::var(key)
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            })
    })
}

/// Probe MỘT endpoint RPC bằng `eth_chainId` (POST JSON-RPC). URL lấy từ `.env`, **KHÔNG bao giờ**
/// lọt vào payload/log (payload host bị test chặn chuỗi `http`).
///
/// Trả `None` khi `.env` không khai URL (không có gì để probe — không bịa `false`); trả
/// `Some((sống, ms))` khi đã hỏi thật: sống = response HTTP OK + JSON-RPC `result` là chuỗi `0x…`.
pub fn probe_rpc(state: &AppState, endpoint: RpcEndpoint) -> Option<RpcProbeResult> {
    let keys: &[&str] = match endpoint {
        RpcEndpoint::Primary => &["ARB_RPC_PRIMARY", "RPC_URL_PRIMARY"],
        RpcEndpoint::Fallback => &["ARB_RPC_FALLBACK_1", "RPC_URL_FALLBACK"],
        RpcEndpoint::Fallback2 => &["ARB_RPC_FALLBACK_2"],
    };
    let url = resolve_probe_url(state, keys)?;
    let client = probe_client().ok()?;
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "eth_chainId", "params": [] });
    let start = std::time::Instant::now();
    let alive = client
        .post(&url)
        .json(&body)
        .send()
        .ok()
        .and_then(|response| response.error_for_status().ok())
        .and_then(|response| response.json::<Value>().ok())
        .and_then(|value| {
            value
                .get("result")
                .and_then(Value::as_str)
                .map(String::from)
        })
        .is_some_and(|result| result.starts_with("0x"));
    let elapsed = start.elapsed().as_millis().min(i64::MAX as u128) as i64;
    Some((alive, Some(elapsed)))
}

/// Đầu vào của một lần đọc chỉ báo host.
#[derive(Debug, Clone)]
pub struct HostInputs {
    pub data_dir: std::path::PathBuf,
    pub db_path: std::path::PathBuf,
    pub heartbeat_file: std::path::PathBuf,
    /// `HEARTBEAT_MAX_AGE_MS` — cùng ngưỡng watchdog dùng (không bịa hằng số mới).
    pub heartbeat_max_age_ms: i64,
    pub backup_dir: std::path::PathBuf,
    /// `BACKUP_INTERVAL_HOURS` — `None` khi `.env` không khai ⇒ `nextDueAtMs = None` (không bịa kỳ hạn).
    pub backup_interval_hours: Option<f64>,
    pub watchdog_enabled: bool,
    pub now_ms: i64,
    pub started_at_ms: i64,
    /// Thời điểm lần đọc chain THÀNH CÔNG gần nhất (KHÔNG phải URL RPC — bí mật không đi vào payload).
    pub rpc_last_ok_at_ms: Option<i64>,
    /// Kết quả probe các endpoint RPC của lượt này (`None` = chưa probe ⇒ `null` + note).
    pub rpc_probe: RpcProbe,
    /// Telemetry đã lọc bí mật từ `FailoverChainReader` (nếu có).
    pub failover_telemetry: Option<engine::chain::FailoverTelemetry>,
}

fn file_mtime_ms(path: &Path) -> Option<i64> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    let dur = modified
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    Some(dur.as_millis().min(i64::MAX as u128) as i64)
}

fn file_size_bytes(path: &Path) -> Option<i64> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    Some(meta.len().min(i64::MAX as u64) as i64)
}

/// File MỚI NHẤT trong `dir` (bản backup gần nhất) — `None` nếu thư mục trống/không đọc được.
pub fn newest_file_in(dir: &Path) -> Option<(i64, i64)> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut best: Option<(i64, i64)> = None;
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let Ok(modified) = meta.modified() else {
            continue;
        };
        let mtime = modified
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            .min(i64::MAX as u128) as i64;
        if best.is_none_or(|(best_mtime, _)| mtime > best_mtime) {
            best = Some((mtime, meta.len().min(i64::MAX as u64) as i64));
        }
    }
    best
}

#[cfg(windows)]
/// `%` dung lượng CÒN TRỐNG của volume chứa `path`, làm tròn 2 chữ số (`None` = không đọc được).
pub fn disk_free_pct(path: &Path) -> Option<f64> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            directory: *const u16,
            free_available_to_caller: *mut u64,
            total_number_of_bytes: *mut u64,
            total_number_of_free_bytes: *mut u64,
        ) -> i32;
    }

    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
    // SAFETY: con trỏ hợp lệ (mảng u16 kết thúc bằng NUL + 3 biến u64 trên stack); `GetDiskFreeSpaceExW`
    // chỉ GHI vào 3 con trỏ đó khi trả về khác 0.
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut free) };
    if ok == 0 || total == 0 {
        return None;
    }
    let _ = avail;
    Some(((free as f64 / total as f64) * 100.0 * 100.0).round() / 100.0)
}

#[cfg(not(windows))]
/// Trên nền tảng không phải Windows: chưa có đường đọc `statfs` không-crate ⇒ `None` (không bịa số).
pub fn disk_free_pct(_path: &Path) -> Option<f64> {
    None
}

/// Đọc chỉ báo host + `notes` giải thích mọi trường `None`.
pub fn read_host_indicators(input: &HostInputs) -> (Value, Vec<String>) {
    let mut notes: Vec<String> = Vec::new();

    let heartbeat_mtime = file_mtime_ms(&input.heartbeat_file);
    if heartbeat_mtime.is_none() {
        notes.push(
            "heartbeat: chưa có file nhịp tim của nhân bot ⇒ HEARTBEAT_AGE = null".to_string(),
        );
    }
    let heartbeat_age_ms = heartbeat_mtime.map(|mtime| (input.now_ms - mtime).max(0));
    // W1 (P8-4): SERVICE_RUNNING SUY TỪ nhịp tim, không được là hằng `true`.
    let service_running = heartbeat_age_ms.map(|age| age <= input.heartbeat_max_age_ms);
    if service_running.is_none() {
        notes.push(format!(
            "service_running: chưa có file nhịp tim ({}) ⇒ null (không có nguồn trạng thái service)",
            input.heartbeat_file.display()
        ));
    }

    let free = disk_free_pct(&input.data_dir);
    if free.is_none() {
        notes.push(format!(
            "disk: không đọc được dung lượng trống của {} ⇒ DISK_FREE = null",
            input.data_dir.display()
        ));
    }

    let last_backup = newest_file_in(&input.backup_dir);
    if last_backup.is_none() {
        notes.push(format!(
            "backup: chưa có bản backup nào trong {} ⇒ BACKUP = null",
            input.backup_dir.display()
        ));
    }

    notes.push(
        "clock_skew: cần giờ máy chủ RPC để so ⇒ CLOCK_SKEW = null (không bịa 0)".to_string(),
    );
    notes.push(
        "watchdog/watcher: nhân bot chưa có file trạng thái watchdog (§107 nợ) ⇒ armed/restarts24h = null"
            .to_string(),
    );
    if input.rpc_probe.is_empty() && input.failover_telemetry.is_none() {
        notes.push(
            "rpc: lượt này CHƯA probe được endpoint nào (không khai URL trong .env hoặc client lỗi) ⇒ primaryUp/fallbackUp = null"
                .to_string(),
        );
    }
    notes.push(
        "egress: nhân bot CHƯA có bộ đếm EGRESS_VIOLATION (§107/L4 nợ) ⇒ giá trị = null, không bịa 0"
            .to_string(),
    );
    if !input.watchdog_enabled {
        notes.push("watchdog: .env không bật WATCHDOG ⇒ enabled = false".to_string());
    }

    let rpc_json = build_rpc_json(input);

    let backup_interval = input.backup_interval_hours;
    let indicators = json!({
        "serviceRunning": service_running,
        "uptimeMs": (input.now_ms - input.started_at_ms).max(0),
        "lastExitCode": Value::Null,
        "heartbeatAgeMs": heartbeat_age_ms,
        "heartbeatFile": input.heartbeat_file.display().to_string(),
        "diskFreePct": free,
        "dbSizeBytes": file_size_bytes(&input.db_path),
        "walSizeBytes": file_size_bytes(Path::new(&format!("{}-wal", input.db_path.display()))),
        "clockSkewMs": Value::Null,
        "watchdog": {
            "enabled": input.watchdog_enabled,
            "armed": Value::Null,
            "restarts24h": Value::Null,
            "note": "chưa có file trạng thái watchdog trong nhân bot"
        },
        "backup": {
            "lastOkAtMs": last_backup.map(|(mtime, _)| mtime),
            "lastSizeBytes": last_backup.map(|(_, size)| size),
            "nextDueAtMs": match (last_backup, backup_interval) {
                (Some((mtime, _)), Some(hours)) => Value::from(mtime + (hours * 3_600_000.0) as i64),
                _ => Value::Null,
            }
        },
        "rpc": rpc_json,
        "egressViolations": Value::Null
    });
    let _ = Map::<String, Value>::new();
    (indicators, notes)
}

fn build_rpc_json(input: &HostInputs) -> Value {
    if let Some(tel) = &input.failover_telemetry {
        let mut endpoints_json = Vec::with_capacity(tel.endpoints.len());
        let mut primary_up: Option<bool> = None;
        let mut primary_lat: Option<i64> = None;
        let mut fallback_up: Option<bool> = None;
        let mut fallback_lat: Option<i64> = None;

        for ep in &tel.endpoints {
            let probe_for_slot = match ep.label.as_str() {
                "primary" => input.rpc_probe.primary,
                "fallback_1" => input.rpc_probe.fallback,
                "fallback_2" => input.rpc_probe.fallback2,
                _ => None,
            };
            let up = ep.up.or_else(|| probe_for_slot.map(|(u, _)| u));
            let latency_ms = ep
                .latency_ms
                .or_else(|| probe_for_slot.and_then(|(_, ms)| ms));

            if ep.label == "primary" {
                primary_up = up;
                primary_lat = latency_ms;
            } else if ep.label == "fallback_1" {
                fallback_up = up;
                fallback_lat = latency_ms;
            }

            endpoints_json.push(json!({
                "label": ep.label,
                "host": ep.host,
                "active": ep.active,
                "up": up,
                "latencyMs": latency_ms,
                "lastOkAtMs": ep.last_ok_at_ms,
                "consecutiveFailures": ep.consecutive_failures,
            }));
        }

        if primary_up.is_none() {
            primary_up = input.rpc_probe.primary.map(|(u, _)| u);
            primary_lat = input.rpc_probe.primary.and_then(|(_, ms)| ms);
        }
        if fallback_up.is_none() {
            fallback_up = input.rpc_probe.fallback.map(|(u, _)| u);
            fallback_lat = input.rpc_probe.fallback.and_then(|(_, ms)| ms);
        }

        json!({
            "activeEndpoint": tel.active_endpoint,
            "activeHost": tel.active_host,
            "endpoints": endpoints_json,
            "primaryUp": primary_up,
            "primaryLatencyMs": primary_lat,
            "fallbackUp": fallback_up,
            "fallbackLatencyMs": fallback_lat,
            "lastOkAtMs": tel.last_ok_at_ms.or(input.rpc_last_ok_at_ms),
            "note": "FailoverChainReader đa điểm nối (chuyển mạch giữa đường khi timeout/429/5xx, ẩn API key)"
        })
    } else {
        json!({
            "activeEndpoint": "offline",
            "activeHost": Value::Null,
            "endpoints": [],
            "primaryUp": input.rpc_probe.primary.map(|(up, _)| json!(up)).unwrap_or(Value::Null),
            "primaryLatencyMs": input.rpc_probe.primary.and_then(|(_, ms)| ms).map(|ms| json!(ms)).unwrap_or(Value::Null),
            "fallbackUp": input.rpc_probe.fallback.map(|(up, _)| json!(up)).unwrap_or(Value::Null),
            "fallbackLatencyMs": input.rpc_probe.fallback.and_then(|(_, ms)| ms).map(|ms| json!(ms)).unwrap_or(Value::Null),
            "lastOkAtMs": input.rpc_last_ok_at_ms,
            "note": "chế độ offline hoặc probe trực tiếp eth_chainId (chưa có FailoverChainReader)"
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("argx-p9-4-host-{tag}-{}", std::process::id()));
        // Windows TÁI DỤNG PID: thư mục còn sót từ tiến trình cũ (cùng PID) khiến test đọc phải
        // file rác của lần chạy trước ⇒ dọn sạch trước khi tạo (hermetic).
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn inputs(dir: &Path, heartbeat_ms: Option<i64>) -> HostInputs {
        let heartbeat = dir.join("heartbeat");
        if let Some(ms) = heartbeat_ms {
            std::fs::write(&heartbeat, b"beat").unwrap();
            filetime_set(&heartbeat, ms);
        }
        HostInputs {
            data_dir: dir.to_path_buf(),
            db_path: dir.join("argx.db"),
            heartbeat_file: heartbeat,
            heartbeat_max_age_ms: 60_000,
            backup_dir: dir.join("backups"),
            backup_interval_hours: Some(24.0),
            watchdog_enabled: true,
            now_ms: 1_000_000,
            started_at_ms: 900_000,
            rpc_last_ok_at_ms: None,
            rpc_probe: RpcProbe::default(),
            failover_telemetry: None,
        }
    }

    /// Đặt mtime lùi về quá khứ không dùng được crate ngoài ⇒ giữ nguyên mtime thật, và coi mtime đó là
    /// "hiện tại" khi tính tuổi (xem `service_running_...`). Hàm này chỉ giữ để lời gọi ở `inputs` đọc
    /// như ý định ban đầu; KHÔNG mạo nhận là đã đặt được mtime.
    fn filetime_set(_path: &Path, _ms: i64) {}

    /// RĂNG: `SERVICE_RUNNING` phải SUY TỪ nhịp tim (không có file ⇒ `null`), không phải hằng `true`.
    #[test]
    fn service_running_suy_tu_nhip_tim_va_null_khi_thieu_file() {
        // 1) Không có file nhịp tim ⇒ null + note (KHÔNG bịa true).
        let dir = scratch("hb");
        let missing = inputs(&dir, None);
        let (value, notes) = read_host_indicators(&missing);
        assert_eq!(
            value["serviceRunning"],
            Value::Null,
            "thiếu nhịp tim ⇒ null (KHÔNG bịa true)"
        );
        assert!(notes.iter().any(|n| n.contains("heartbeat")));

        // 2) Có file nhịp tim TƯƠI: lấy mtime THẬT rồi coi mtime đó là "bây giờ" ⇒ tuổi = 0 ⇒ RUNNING.
        let dir_live = scratch("hb-live");
        let live = inputs(&dir_live, Some(0));
        let mtime = file_mtime_ms(&live.heartbeat_file).expect("file nhịp tim phải có mtime");
        let (alive, _) = read_host_indicators(&HostInputs {
            now_ms: mtime,
            ..live.clone()
        });
        assert_eq!(alive["heartbeatAgeMs"].as_i64(), Some(0));
        assert_eq!(
            alive["serviceRunning"],
            Value::Bool(true),
            "nhịp tim vừa ghi ⇒ còn sống"
        );

        // 3) Cùng file đó nhưng "bây giờ" = mtime + 120 s (> ngưỡng 60 s) ⇒ CHẾT (false).
        let (dead, _) = read_host_indicators(&HostInputs {
            now_ms: mtime + 120_000,
            ..live
        });
        assert_eq!(dead["heartbeatAgeMs"].as_i64(), Some(120_000));
        assert_eq!(
            dead["serviceRunning"],
            Value::Bool(false),
            "nhịp tim cũ ⇒ KHÔNG còn sống"
        );
    }

    /// RĂNG: `DISK_FREE` phải đọc THẬT (Windows) và nằm trong `(0, 100]` — nếu hàm luôn trả `None`,
    /// chỉ báo này biến mất khỏi dashboard mà không ai biết.
    #[test]
    fn disk_free_doc_that_tren_thu_muc_hop_le() {
        let dir = scratch("disk");
        let value = disk_free_pct(&dir);
        #[cfg(windows)]
        {
            let pct = value.expect("GetDiskFreeSpaceExW phải đọc được thư mục có thật");
            assert!(pct > 0.0 && pct <= 100.0, "phần trăm trống vô lý: {pct}");
        }
        #[cfg(not(windows))]
        assert_eq!(value, None);
        assert_eq!(
            disk_free_pct(&dir.join("khong-ton-tai-xyz")),
            None,
            "đường dẫn sai ⇒ None"
        );
    }

    #[test]
    fn newest_file_trong_backup_dir_va_none_khi_thu_muc_trong() {
        let dir = scratch("backup");
        let backups = dir.join("backups");
        std::fs::create_dir_all(&backups).unwrap();
        assert_eq!(
            newest_file_in(&backups),
            None,
            "thư mục trống ⇒ None (không bịa kỳ hạn)"
        );
        std::fs::write(backups.join("a.db"), b"123").unwrap();
        let found = newest_file_in(&backups).expect("có file ⇒ phải thấy");
        assert_eq!(found.1, 3);
        assert_eq!(newest_file_in(&dir.join("khong-co")), None);
    }

    /// RĂNG: probe CÓ kết quả ⇒ `primaryUp/fallbackUp` là BOOL THẬT + độ trễ ms (KHÔNG còn null vĩnh viễn);
    /// probe KHÔNG có kết quả ⇒ vẫn `null` + note (KHÔNG bịa false) — và payload KHÔNG chứa URL.
    #[test]
    fn probe_co_ket_qua_thi_up_la_bool_con_chua_probe_thi_null() {
        let dir = scratch("rpc-probe");
        let (value, notes) = read_host_indicators(&inputs(&dir, None));
        assert_eq!(value["rpc"]["primaryUp"], Value::Null);
        assert_eq!(value["rpc"]["fallbackUp"], Value::Null);
        assert!(
            notes.iter().any(|n| n.contains("primaryUp")),
            "chưa probe phải có note: {notes:?}"
        );

        let mut probed = inputs(&dir, None);
        probed.rpc_probe = RpcProbe {
            primary: Some((true, Some(123))),
            fallback: Some((false, Some(2_000))),
            fallback2: None,
        };
        let (value, _) = read_host_indicators(&probed);
        assert_eq!(value["rpc"]["primaryUp"], Value::Bool(true));
        assert_eq!(value["rpc"]["primaryLatencyMs"].as_i64(), Some(123));
        assert_eq!(value["rpc"]["fallbackUp"], Value::Bool(false));
        assert_eq!(value["rpc"]["fallbackLatencyMs"].as_i64(), Some(2_000));
        assert!(
            !value.to_string().contains("http"),
            "payload host KHÔNG được chứa URL/RPC: {value}"
        );
    }

    #[test]
    fn chi_bao_rpc_va_egress_null_kem_note_chu_khong_bia_0() {
        let dir = scratch("rpc");
        let (value, notes) = read_host_indicators(&inputs(&dir, None));
        assert_eq!(value["rpc"]["primaryUp"], Value::Null);
        assert_eq!(value["rpc"]["fallbackUp"], Value::Null);
        assert_eq!(value["egressViolations"], Value::Null);
        assert_eq!(value["clockSkewMs"], Value::Null);
        assert_eq!(value["uptimeMs"].as_i64(), Some(100_000));
        assert!(
            notes.iter().any(|n| n.contains("egress")),
            "mọi trường null phải có dòng note"
        );
        assert!(
            !value.to_string().contains("http"),
            "payload host KHÔNG được chứa URL/RPC"
        );
    }
}
