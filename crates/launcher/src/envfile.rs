//! envfile.rs — Safe, atomic parser and updater for `.env`.
//! Preserves comments, order, line endings, and creates timestamped backups (.env.bak.<timestamp>).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Debug)]
pub struct Line {
    pub raw: String,
    pub key: String,
    pub value: String,
}

#[derive(Clone, Debug)]
pub struct EnvFile {
    pub path: PathBuf,
    pub lines: Vec<Line>,
    pub eol: &'static str,
    pub final_eol: bool,
    pub append_start: Option<usize>,
}

impl EnvFile {
    pub fn parse(path: PathBuf, content: &str) -> Self {
        let eol = if content.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let final_eol = content.ends_with('\n');
        let normalized = content.replace("\r\n", "\n");
        let body = normalized.trim_end_matches('\n');

        let mut lines = Vec::new();
        if !body.is_empty() {
            for raw in body.split('\n') {
                let (key, val) = split_line(raw);
                lines.push(Line {
                    raw: raw.to_string(),
                    key,
                    value: val,
                });
            }
        }

        Self {
            path,
            lines,
            eol,
            final_eol,
            append_start: None,
        }
    }

    pub fn load<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        let p = path.as_ref().to_path_buf();
        if !p.exists() {
            return Ok(Self {
                path: p,
                lines: Vec::new(),
                eol: "\r\n",
                final_eol: true,
                append_start: None,
            });
        }
        let content = fs::read_to_string(&p).map_err(|e| format!("Không đọc được {}: {}", p.display(), e))?;
        Ok(Self::parse(p, &content))
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        for ln in &self.lines {
            if ln.key == key {
                return Some(&ln.value);
            }
        }
        None
    }

    pub fn set(&mut self, key: &str, value: &str) {
        let key_trim = key.trim();
        let val_trim = value.trim();

        // Check if key already exists
        for ln in &mut self.lines {
            if ln.key == key_trim {
                ln.value = val_trim.to_string();
                let (_prefix, comment) = split_value_and_comment(&ln.raw);
                if let Some(comm) = comment {
                    ln.raw = format!("{}={}{}", key_trim, val_trim, comm);
                } else {
                    ln.raw = format!("{}={}", key_trim, val_trim);
                }
                return;
            }
        }

        // Key doesn't exist, append it
        if self.append_start.is_none() {
            self.append_start = Some(self.lines.len());
            self.lines.push(Line {
                raw: "# --- thêm bởi vỏ ATH Bot ---".to_string(),
                key: String::new(),
                value: String::new(),
            });
        }

        self.lines.push(Line {
            raw: format!("{}={}", key_trim, val_trim),
            key: key_trim.to_string(),
            value: val_trim.to_string(),
        });
    }

    pub fn set_many(&mut self, updates: &BTreeMap<String, String>) {
        for (k, v) in updates {
            self.set(k, v);
        }
    }

    pub fn remove(&mut self, key: &str) {
        let key_trim = key.trim();
        self.lines.retain(|ln| ln.key != key_trim);
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        for (i, ln) in self.lines.iter().enumerate() {
            if i > 0 {
                out.push_str(self.eol);
            }
            out.push_str(&ln.raw);
        }
        if self.final_eol && !out.is_empty() {
            out.push_str(self.eol);
        }
        out
    }

    /// Save atomically: write to temp file, optionally backup, then rename over target.
    pub fn save_atomic(&self, backup: bool) -> Result<Option<PathBuf>, String> {
        let dir = self
            .path
            .parent()
            .ok_or_else(|| "Đường dẫn không có thư mục cha".to_string())?;

        let pid = std::process::id();
        let temp_filename = format!(".env.tmp-{}", pid);
        let temp_path = dir.join(&temp_filename);

        let rendered = self.render();
        fs::write(&temp_path, rendered.as_bytes())
            .map_err(|e| format!("Không ghi được file tạm {}: {}", temp_path.display(), e))?;

        let mut backup_path_opt = None;
        if backup && self.path.exists() {
            let stamp = format_timestamp_now();
            let bpath = dir.join(format!("{}.bak.{}", self.path.file_name().unwrap().to_string_lossy(), stamp));
            // Không bao giờ để secret plaintext rơi vào file backup: nếu bản cũ còn plaintext thì ghi
            // backup đã mã hóa DPAPI (hoặc bỏ qua backup nếu không mã hóa được — fail-safe).
            let old_bytes = match fs::read(&self.path) {
                Ok(bytes) => bytes,
                Err(e) => {
                    let _ = fs::remove_file(&temp_path);
                    return Err(format!("Lỗi đọc bản cũ để sao lưu {}: {}", self.path.display(), e));
                }
            };
            let sanitized_backup: Option<Vec<u8>> = match std::str::from_utf8(&old_bytes) {
                Ok(old_text)
                    if !engine::secret_store::detect_plaintext_secrets_in_text(old_text).is_empty() =>
                {
                    match engine::secret_store::encrypt_env_text(old_text) {
                        Ok(encrypted) => Some(encrypted.into_bytes()),
                        Err(_) => None,
                    }
                }
                _ => Some(old_bytes),
            };
            if let Some(content) = sanitized_backup {
                if let Err(e) = fs::write(&bpath, &content) {
                    let _ = fs::remove_file(&temp_path);
                    return Err(format!("Lỗi tạo bản sao lưu {}: {}", bpath.display(), e));
                }
                backup_path_opt = Some(bpath);
            }
        }

        if let Err(e) = fs::rename(&temp_path, &self.path) {
            let _ = fs::remove_file(&temp_path);
            return Err(format!("Không thể cập nhật {}: {}", self.path.display(), e));
        }

        Ok(backup_path_opt)
    }
}

fn split_line(raw: &str) -> (String, String) {
    let s = raw.trim();
    if s.is_empty() || s.starts_with('#') {
        return (String::new(), String::new());
    }
    let eq = match s.find('=') {
        Some(pos) => pos,
        None => return (String::new(), String::new()),
    };
    let key = s[..eq].trim();
    if key.is_empty() {
        return (String::new(), String::new());
    }
    let mut val = s[eq + 1..].trim();
    if let Some(h) = val.find(" #") {
        val = val[..h].trim();
    }
    (key.to_string(), val.to_string())
}

fn split_value_and_comment(raw: &str) -> (String, Option<String>) {
    let eq = match raw.find('=') {
        Some(pos) => pos,
        None => return (raw.to_string(), None),
    };
    let rest = &raw[eq + 1..];
    if let Some(h) = rest.find(" #") {
        let comment = &rest[h..];
        (raw[..eq + 1].to_string(), Some(comment.to_string()))
    } else {
        (raw[..eq + 1].to_string(), None)
    }
}

fn format_timestamp_now() -> String {
    use std::time::UNIX_EPOCH;
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = dur.as_secs();

    // Compute YYYYMMDD_HHMMSS in UTC
    let (year, month, day, hour, min, sec) = secs_to_utc_datetime(secs);
    format!("{:04}{:02}{:02}_{:02}{:02}{:02}", year, month, day, hour, min, sec)
}

fn secs_to_utc_datetime(secs: u64) -> (u32, u32, u32, u32, u32, u32) {
    let sec = (secs % 60) as u32;
    let min = ((secs / 60) % 60) as u32;
    let hour = ((secs / 3600) % 24) as u32;
    let days = (secs / 86400) as i64;

    // Days since Jan 1 1970 to year, month, day (simplified Gregorian)
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = (yoe as i64 + era * 400) as u32;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };

    (y, m, d, hour, min, sec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_and_render() {
        let content = "# Header comment\r\nNETWORK=Arbitrum One\r\nMODE=PAPER # Virtual ledger\r\n";
        let mut ef = EnvFile::parse(PathBuf::from(".env"), content);
        assert_eq!(ef.get("NETWORK"), Some("Arbitrum One"));
        assert_eq!(ef.get("MODE"), Some("PAPER"));

        ef.set("NETWORK", "Solana");
        assert_eq!(ef.get("NETWORK"), Some("Solana"));
        ef.set("NEW_KEY", "12345");

        let rendered = ef.render();
        assert!(rendered.contains("NETWORK=Solana"));
        assert!(rendered.contains("MODE=PAPER # Virtual ledger"));
        assert!(rendered.contains("NEW_KEY=12345"));
    }

    #[test]
    fn test_atomic_save_and_backup() {
        let temp_dir = std::env::temp_dir().join(format!("ath_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&temp_dir);
        let env_file = temp_dir.join(".env");

        fs::write(&env_file, b"MODE=PAPER\r\n").unwrap();

        let mut ef = EnvFile::load(&env_file).unwrap();
        ef.set("MODE", "DRY_RUN");

        let backup = ef.save_atomic(true).unwrap();
        assert!(backup.is_some());
        let bpath = backup.unwrap();
        assert!(bpath.exists());
        assert_eq!(fs::read_to_string(&bpath).unwrap(), "MODE=PAPER\r\n");

        let updated = fs::read_to_string(&env_file).unwrap();
        assert!(updated.contains("MODE=DRY_RUN"));

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[cfg(windows)]
    #[test]
    fn test_atomic_save_never_writes_plaintext_secrets_to_backup() {
        let temp_dir = std::env::temp_dir().join(format!("ath_test_bak_{}", std::process::id()));
        let _ = fs::create_dir_all(&temp_dir);
        let env_file = temp_dir.join(".env");
        let plain = "0xplain-backup-secret-key";
        fs::write(
            &env_file,
            format!("MODE=PAPER\r\nPRIVATE_KEY={plain}\r\nTELEGRAM_BOT_TOKEN=123:tg-secret\r\n"),
        )
        .unwrap();

        let mut ef = EnvFile::load(&env_file).unwrap();
        let protected = engine::secret_store::protect_secret(plain).unwrap();
        ef.set("PRIVATE_KEY", &protected);
        let backup = ef.save_atomic(true).unwrap().expect("phải có backup");
        let backup_text = fs::read_to_string(&backup).unwrap();
        assert!(!backup_text.contains(plain), "backup không được chứa plaintext secret");
        assert!(!backup_text.contains("123:tg-secret"));
        assert!(backup_text.contains(engine::secret_store::DPAPI_PREFIX));
        assert!(
            engine::secret_store::detect_plaintext_secrets_in_text(&backup_text).is_empty(),
            "backup phải sạch plaintext"
        );
        let _ = fs::remove_dir_all(&temp_dir);
    }
}
