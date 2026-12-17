//! **CÔNG TẮC DỪNG của NGƯỜI VẬN HÀNH** (§L12 + F.10 dòng 5362-5372 của spec) — hàm THUẦN + một phép ĐỌC đĩa.
//!
//! Ba đường bật công tắc (spec F.10 "three independent paths"):
//!  1. `KILL_SWITCH=true` trong `.env` (hiệu lực từ chu kỳ kế tiếp; restart mới xoá được);
//!  2. file `HALT` **HIỆN DIỆN** trong `DATA_DIR` (`HALT_FILE`, mặc định `./data/HALT`) — tức thời, không
//!     cần restart, không cần sửa cấu hình;
//!  3. `POST /halt` có xác thực trên loopback — đường này CHỈ GHI file của (2) (xem `api`), nên bản thân
//!     module này không cần biết HTTP.
//!
//! (Đường thứ tư của L12 — "stop the service" — là việc của người vận hành/watchdog, không phải mã.)
//!
//! ## Ngữ nghĩa port NGUYÊN từ oracle TS (chỉ đọc)
//! - `argx/src/cli/paper.ts:921` — `const halted = () => cfg.killSwitch || existsSync(cfg.haltFile)`:
//!   **hiện diện** của file là đủ, KHÔNG đọc nội dung (nội dung là ghi chú cho người, không phải cờ).
//! - `argx/src/cli/paper.ts:922` — `stopReason() = killSwitch ? 'kill_switch' : 'halt'`: khi CẢ HAI cùng
//!   bật thì lý do là `kill_switch` (tất định, không phụ thuộc thứ tự kiểm).
//! - `argx/src/config/schema.ts:40` — `bool = z.enum(['true','false']).transform(v => v === 'true')`:
//!   **STRICT**. `KILL_SWITCH` thiếu ⇒ `false`; giá trị khác `true`/`false` ⇒ **cấu hình không hợp lệ**
//!   (§170 "reject at startup"). Cố tình KHÔNG nhận `1`/`TRUE`/`yes`: một cấu hình mơ hồ ở đúng chỗ này
//!   nghĩa là "bot chạy trong khi người vận hành tưởng nó đã dừng".
//!
//! ## Tác dụng (CHỐT của chủ dự án, xem `build/p9/notes_killrecovery.md` §1)
//! Công tắc chặn **MỌI quyết định giao dịch — ENTRY, TARGET/TRAIL/PROTECTIVE exit** — ngay đầu pipeline
//! (và cả ở tầng runner: không chu kỳ nào chạy). Nặng hơn cả breaker lớp INTEGRITY (§89), vì đây là lệnh
//! dừng của CON NGƯỜI. Ghi nhận lệch với câu chữ L12/F.10 (*"PROTECTIVE exits stay allowed…"*) đã nêu rõ
//! trong notes: bản TS chạy đúng như bản Rust này (halt ⇒ không chu kỳ nào chạy).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Khoá `.env` bật công tắc (spec §169 dòng 196 + `argx/.env:20`).
pub const KILL_SWITCH_ENV: &str = "KILL_SWITCH";
/// Khoá `.env` chỉ đường dẫn file HALT (spec §169 dòng 4450 + `argx/.env:104`).
pub const HALT_FILE_ENV: &str = "HALT_FILE";
/// Đường dẫn mặc định của file HALT — đúng `HALT_FILE` của `argx/src/config/schema.ts:174`.
pub const DEFAULT_HALT_FILE: &str = "./data/HALT";
/// **Mã lý do §108** dùng CHUNG cho tầng pipeline và tầng runner khi công tắc đang bật.
///
/// Vì sao một mã chung: người vận hành chỉ cần một chuỗi để tìm trong log/DB, và "không có nhánh im lặng"
/// (§108) đòi mọi lần dừng phải có mã. Mã này nằm trong `NEVER_RETRY_CODES` (thử lại khi đang bị dừng là
/// vô nghĩa) nhưng **KHÔNG** nằm trong `ALERT_ON_STOP_CODES`: chuông dành cho sự cố BOT tự gặp, còn đây là
/// việc người vận hành CHỦ ĐỘNG làm — rung chuông cho chính họ là tạo tiếng ồn làm mất giá trị chuông thật.
pub const CODE_KILL_SWITCH: &str = "KILL_SWITCH";

/// Lỗi cấu hình của công tắc — cùng luật fail-closed với [`crate::config::ConfigError`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KillSwitchError {
    /// `KILL_SWITCH` khác `true`/`false` (kể cả chuỗi rỗng) ⇒ KHÔNG đoán, từ chối.
    #[error(
        "KILL_SWITCH=\"{0}\" không hợp lệ: chỉ nhận `true` hoặc `false` (thiếu khoá = false). \
         Cấu hình mơ hồ ở công tắc dừng là thứ không được phép đoán (§170, L12)."
    )]
    InvalidBool(String),
}

/// Đọc `KILL_SWITCH` theo ĐÚNG luật oracle: thiếu khoá ⇒ `false`; `true`/`false` (khớp từng ký tự, sau khi
/// trim) ⇒ giá trị; còn lại ⇒ [`KillSwitchError::InvalidBool`].
pub fn parse_kill_switch(raw: Option<&str>) -> Result<bool, KillSwitchError> {
    match raw.map(str::trim) {
        None => Ok(false),
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        Some(other) => Err(KillSwitchError::InvalidBool(other.to_string())),
    }
}

/// Giải `HALT_FILE` theo thư mục chứa `.env` (`base`) — đúng luật `load.ts:384`
/// (`isAbsolute ? raw : resolve(raw)`) và CÙNG quy ước với các đường dẫn khác của crate
/// (`DATA_DIR`/`HEARTBEAT_FILE`/`BACKUP_DIR` đều tính từ thư mục `.env`).
pub fn resolve_halt_file(raw: Option<&str>, base: &Path) -> PathBuf {
    let text = match raw.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => value,
        None => DEFAULT_HALT_FILE,
    };
    let path = Path::new(text);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

/// Dựng [`KillSwitch`] từ bản đồ `.env` đã parse (dùng cho tầng gọi ở `api`).
pub fn from_env_map(
    map: &BTreeMap<String, String>,
    base: &Path,
) -> Result<KillSwitch, KillSwitchError> {
    let env_on = parse_kill_switch(map.get(KILL_SWITCH_ENV).map(String::as_str))?;
    let halt_file = resolve_halt_file(map.get(HALT_FILE_ENV).map(String::as_str), base);
    Ok(KillSwitch::probe(env_on, halt_file.display().to_string()))
}

/// Lý do dừng — tất định khi cả hai đường cùng bật (oracle `stopReason()`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// `KILL_SWITCH=true` trong `.env` (ưu tiên cao nhất — không tự xoá được, phải sửa `.env`).
    KillSwitch,
    /// File `HALT` hiện diện (xoá file là xong — `POST/DELETE` của `api`).
    Halt,
}

impl StopReason {
    /// Chuỗi ĐÚNG như oracle (`'kill_switch' | 'halt'`).
    pub fn as_str(self) -> &'static str {
        match self {
            StopReason::KillSwitch => "kill_switch",
            StopReason::Halt => "halt",
        }
    }

    /// Nhãn HIỂN THỊ cho `/api/status` (§166) — SCREAMING_SNAKE như mọi chỉ báo khác của dashboard.
    pub fn label(self) -> &'static str {
        match self {
            StopReason::KillSwitch => "KILL_SWITCH",
            StopReason::Halt => "HALT",
        }
    }
}

/// Trạng thái công tắc của MỘT lượt đọc: cờ `.env` + đường dẫn file HALT + kết quả phép dò file.
///
/// `halt_present` được ĐO một lần ở [`KillSwitch::probe`] (không tự dò lại trong `halted()`): cùng một
/// quyết định giao dịch phải nhìn thấy CÙNG một trạng thái, nếu không thì "bật công tắc giữa chu kỳ" có thể
/// cho ra hai câu trả lời khác nhau trong cùng một chu kỳ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KillSwitch {
    /// `KILL_SWITCH=true` trong `.env`.
    pub env_on: bool,
    /// Đường dẫn file HALT đã giải theo thư mục `.env`.
    pub halt_file: String,
    /// File HALT có mặt NGAY LÚC dò không.
    pub halt_present: bool,
}

impl KillSwitch {
    /// Dò file HALT (phép ĐỌC ĐĨA duy nhất của module) rồi dựng trạng thái.
    pub fn probe(env_on: bool, halt_file: impl Into<String>) -> Self {
        let halt_file = halt_file.into();
        let halt_present = Path::new(&halt_file).exists();
        KillSwitch {
            env_on,
            halt_file,
            halt_present,
        }
    }

    /// Trạng thái "không có gì bật" với đường dẫn cho trước (dùng cho test/tham số mặc định).
    pub fn idle(halt_file: impl Into<String>) -> Self {
        KillSwitch {
            env_on: false,
            halt_file: halt_file.into(),
            halt_present: false,
        }
    }

    /// `halted = killSwitch || existsSync(haltFile)` — **hàm quyết định** của cả hai tầng.
    pub fn halted(&self) -> bool {
        // oracle TS (`paper.ts:921`): `halted() = cfg.killSwitch || existsSync(cfg.haltFile)` —
        // dò LIVE mỗi lần gọi: người vận hành thả file HALT giữa phiên phải có hiệu lực NGAY,
        // không cần restart. `halt_present` (đo lúc probe) chỉ dùng cho hiển thị.
        self.env_on || Path::new(&self.halt_file).exists()
    }

    /// Lý do dừng; CHỈ gọi khi [`KillSwitch::halted`] là `true` (đường `.env` thắng).
    pub fn stop_reason(&self) -> Option<StopReason> {
        // LIVE như `halted()` (oracle `existsSync` mỗi lần gọi) — nếu không, `label()`
        // báo "IDLE" trong khi `halted()` đã true ⇒ mâu thuẫn giữa hai đường (bug bắt được
        // bởi test `cong_tac_dung_thi_khong_chay_chu_ky_va_khong_goi_cong`).
        if self.env_on {
            Some(StopReason::KillSwitch)
        } else if Path::new(&self.halt_file).exists() {
            Some(StopReason::Halt)
        } else {
            None
        }
    }

    /// Nhãn cho `/api/status` (§166): `KILL_SWITCH` | `HALT` | `IDLE`.
    pub fn label(&self) -> &'static str {
        match self.stop_reason() {
            Some(reason) => reason.label(),
            None => "IDLE",
        }
    }

    /// Mã lý do §108 của lượt đọc này (`KILL_SWITCH` khi đang bị dừng, `None` khi đang chạy).
    pub fn reason_code(&self) -> Option<&'static str> {
        if self.halted() {
            Some(CODE_KILL_SWITCH)
        } else {
            None
        }
    }

    /// GHI file HALT (đường số 3 của L12 — `POST /halt`). Tạo cả thư mục cha; trả `Ok(false)` khi file
    /// **đã** tồn tại (idempotent — bấm hai lần không phải lỗi).
    pub fn engage_halt_file(&self) -> std::io::Result<bool> {
        let path = Path::new(&self.halt_file);
        if path.exists() {
            return Ok(false);
        }
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        // Nội dung là GHI CHÚ cho người vận hành (nguồn sự thật là sự HIỆN DIỆN của file, đúng oracle).
        std::fs::write(
            path,
            "HALT — công tắc dừng (§L12): sự HIỆN DIỆN của tệp này chặn MỌI quyết định giao dịch \
             (entry + mọi loại exit). Xoá tệp (POST /api/resume hoặc DELETE /api/halt) để chạy lại.\n",
        )?;
        Ok(true)
    }

    /// XOÁ file HALT (`POST /resume`). Trả `Ok(true)` khi lần gọi này thực sự xoá được file; `Ok(false)`
    /// khi không có gì để xoá. **KHÔNG** tự xoá `KILL_SWITCH` của `.env` (đúng L12: *"the bot never un-halts
    /// itself"* — chỉ người sửa `.env` mới gỡ được đường đó).
    pub fn release_halt_file(&self) -> std::io::Result<bool> {
        let path = Path::new(&self.halt_file);
        match std::fs::remove_file(path) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ath-killswitch-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// RĂNG: `KILL_SWITCH` STRICT như oracle (`z.enum(['true','false'])`). Nếu ai đó nới thành "truthy"
    /// (`1`, `TRUE`, `yes`…), test này ĐỎ — và đó đúng là điều phải xảy ra: công tắc dừng không được đoán.
    #[test]
    fn kill_switch_chi_nhan_true_false() {
        assert_eq!(parse_kill_switch(None), Ok(false), "thiếu khoá ⇒ false");
        assert_eq!(parse_kill_switch(Some("true")), Ok(true));
        assert_eq!(
            parse_kill_switch(Some(" false ")),
            Ok(false),
            "trim rồi mới so"
        );
        for bad in ["1", "0", "True", "trUe", "yes", "on", "", " true false "] {
            assert_eq!(
                parse_kill_switch(Some(bad)),
                Err(KillSwitchError::InvalidBool(bad.trim().to_string())),
                "{bad:?} phải bị TỪ CHỐI (không đoán ý); lỗi mang giá trị đã trim như .env đọc"
            );
        }
    }

    /// §L12: **hiện diện** của file HALT là đủ (không đọc nội dung) — và xoá file là hết dừng.
    #[test]
    fn file_halt_hiendien_la_du_va_xoa_la_het_dung() {
        let dir = temp_dir("file");
        let ks = KillSwitch::probe(false, dir.join("HALT").display().to_string());
        assert!(!ks.halted());
        assert_eq!(ks.stop_reason(), None);
        assert_eq!(ks.label(), "IDLE");
        assert_eq!(ks.reason_code(), None);

        // Đường 3 của L12: endpoint `POST /halt` = GHI file này (idempotent).
        assert!(ks.engage_halt_file().unwrap(), "lần đầu tạo được file");
        assert!(
            !ks.engage_halt_file().unwrap(),
            "bấm lần hai KHÔNG phải lỗi và KHÔNG ghi lại"
        );
        let after = KillSwitch::probe(false, dir.join("HALT").display().to_string());
        assert!(after.halted(), "file hiện diện ⇒ đang dừng");
        assert_eq!(after.stop_reason(), Some(StopReason::Halt));
        assert_eq!(after.label(), "HALT");
        assert_eq!(after.reason_code(), Some("KILL_SWITCH"));

        // File có nội dung GHI CHÚ vẫn chỉ được đánh giá bằng SỰ HIỆN DIỆN (đúng oracle `existsSync`).
        std::fs::write(dir.join("HALT"), "").unwrap();
        assert!(KillSwitch::probe(false, dir.join("HALT").display().to_string()).halted());

        assert!(after.release_halt_file().unwrap(), "lần đầu xoá được");
        assert!(
            !after.release_halt_file().unwrap(),
            "xoá lần hai ⇒ false, KHÔNG lỗi"
        );
        assert!(!KillSwitch::probe(false, dir.join("HALT").display().to_string()).halted());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Cả hai đường cùng bật ⇒ lý do là `kill_switch` (tất định, đúng `stopReason()` của oracle).
    #[test]
    fn ca_hai_duong_cung_bat_thi_ly_do_la_kill_switch() {
        let dir = temp_dir("both");
        let ks = KillSwitch::probe(true, dir.join("HALT").display().to_string());
        ks.engage_halt_file().unwrap();
        let both = KillSwitch::probe(true, dir.join("HALT").display().to_string());
        assert!(both.halted());
        assert_eq!(both.stop_reason(), Some(StopReason::KillSwitch));
        assert_eq!(both.stop_reason().unwrap().as_str(), "kill_switch");
        assert_eq!(both.label(), "KILL_SWITCH");

        // Gỡ file KHÔNG gỡ được đường `.env` (L12: "the bot never un-halts itself").
        assert!(both.release_halt_file().unwrap());
        let still = KillSwitch::probe(true, dir.join("HALT").display().to_string());
        assert!(
            still.halted(),
            "KILL_SWITCH=true vẫn dừng dù file đã bị xoá"
        );
        assert_eq!(still.stop_reason(), Some(StopReason::KillSwitch));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `HALT_FILE` tương đối ⇒ tính theo thư mục `.env` (cùng quy ước `DATA_DIR`/`HEARTBEAT_FILE`);
    /// tuyệt đối ⇒ giữ nguyên (đúng `load.ts:384`).
    #[test]
    fn halt_file_tuong_doi_tinh_theo_thu_muc_env() {
        let base = Path::new("argx");
        assert_eq!(
            resolve_halt_file(None, base),
            PathBuf::from("argx").join(DEFAULT_HALT_FILE)
        );
        assert_eq!(
            resolve_halt_file(Some("  ./data/HALT  "), base),
            PathBuf::from("argx").join("./data/HALT")
        );
        assert_eq!(
            resolve_halt_file(Some(""), base),
            PathBuf::from("argx").join(DEFAULT_HALT_FILE),
            "chuỗi rỗng ⇒ dùng mặc định, KHÔNG tạo đường dẫn rỗng"
        );
        assert_eq!(
            resolve_halt_file(Some("C:/tuyet-doi/HALT"), base),
            PathBuf::from("C:/tuyet-doi/HALT")
        );
    }

    /// Đọc từ bản đồ `.env` đã parse: khoá thiếu + `KILL_SWITCH=false` ⇒ chạy; giá trị lạ ⇒ LỖI (fail-closed).
    #[test]
    fn from_env_map_dung_luat_va_tu_choi_gia_tri_la() {
        let dir = temp_dir("envmap");
        let base = dir.as_path();
        let missing = BTreeMap::new();
        let ks = from_env_map(&missing, base).unwrap();
        assert!(!ks.halted());
        assert_eq!(
            ks.halt_file,
            resolve_halt_file(None, base).display().to_string()
        );

        let mut off = BTreeMap::new();
        off.insert(KILL_SWITCH_ENV.to_string(), "false".to_string());
        off.insert(HALT_FILE_ENV.to_string(), "HALT".to_string());
        let ks = from_env_map(&off, base).unwrap();
        assert!(!ks.halted());
        assert_eq!(ks.halt_file, base.join("HALT").display().to_string());

        let mut bad = BTreeMap::new();
        bad.insert(KILL_SWITCH_ENV.to_string(), "True".to_string());
        assert_eq!(
            from_env_map(&bad, base).unwrap_err(),
            KillSwitchError::InvalidBool("True".to_string())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
