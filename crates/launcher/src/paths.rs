//! paths.rs — Project root, `.env`, and backend binary (`ath_bot.exe`) discovery.

use std::env;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct ProjectPaths {
    pub root_dir: PathBuf,
    pub env_path: PathBuf,
    pub core_exe: Option<PathBuf>,
}

impl ProjectPaths {
    pub fn discover() -> Self {
        Self::discover_with_env(|key| env::var(key).ok())
    }

    /// Cho phép test inject biến môi trường; production đi qua `discover()`.
    fn discover_with_env<F>(get_env: F) -> Self
    where
        F: Fn(&str) -> Option<String>,
    {
        let mut starts = Vec::new();
        if let Ok(exe) = env::current_exe() {
            if let Some(parent) = exe.parent() {
                starts.push(parent.to_path_buf());
            }
        }
        if let Ok(cwd) = env::current_dir() {
            starts.push(cwd);
        }

        // 0. Explicit override (cùng thứ tự API `pick_env_path`: ARGX_ENV_FILE rồi ATH_ENV_FILE).
        let explicit_env = get_env("ARGX_ENV_FILE")
            .or_else(|| get_env("ATH_ENV_FILE"))
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());

        // 1. Try to find .env (or .env.example on clean 1-click first run)
        let mut root_dir = starts
            .first()
            .cloned()
            .or_else(|| env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let mut env_path = root_dir.join(".env");

        if let Some(raw) = explicit_env {
            let raw_path = PathBuf::from(raw);
            env_path = if raw_path.is_absolute() {
                raw_path
            } else {
                env::current_dir()
                    .unwrap_or_else(|_| PathBuf::from("."))
                    .join(raw_path)
            };
            root_dir = env_path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .map(|parent| parent.to_path_buf())
                .unwrap_or_else(|| env_path.clone());
        } else {
            'outer: for start in &starts {
                let mut cur = start.clone();
                for _ in 0..6 {
                    // Check release layout first: .env (or .env.example) co-located next to exe
                    let rel_env = cur.join(".env");
                    if rel_env.is_file() || cur.join(".env.example").is_file() {
                        root_dir = cur.clone();
                        env_path = rel_env;
                        break 'outer;
                    }
                    // Check dev layout: ath_bot/.env or argx/.env
                    let dev_ath = cur.join("ath_bot").join(".env");
                    if dev_ath.is_file() {
                        root_dir = cur.clone();
                        env_path = dev_ath;
                        break 'outer;
                    }
                    let dev_argx = cur.join("argx").join(".env");
                    if dev_argx.is_file() {
                        root_dir = cur.clone();
                        env_path = dev_argx;
                        break 'outer;
                    }
                    if let Some(parent) = cur.parent() {
                        if parent == cur {
                            break;
                        }
                        cur = parent.to_path_buf();
                    } else {
                        break;
                    }
                }
            }
        }

        // 2. Find core backend binary (ath_bot.exe)
        let mut core_candidates = Vec::new();
        if let Ok(exe) = env::current_exe() {
            if let Some(parent) = exe.parent() {
                core_candidates.push(parent.join("ath_bot.exe"));
                core_candidates.push(parent.join("ath.exe"));
                core_candidates.push(parent.join("argx.exe"));
            }
        }
        core_candidates.push(root_dir.join("ath_bot.exe"));
        core_candidates.push(root_dir.join("ath.exe"));
        core_candidates.push(root_dir.join("argx.exe"));
        core_candidates.push(root_dir.join("target").join("release").join("api.exe"));
        core_candidates.push(root_dir.join("target").join("release").join("ath_bot.exe"));
        core_candidates.push(root_dir.join("release").join("ATH-Bot").join("ath_bot.exe"));

        let core_exe = core_candidates.into_iter().find(|p| p.is_file());

        Self {
            root_dir,
            env_path,
            core_exe,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn explicit_env_file_override_wins_and_sets_root_dir() {
        let tmp = std::env::temp_dir().join(format!(
            "ath-launcher-paths-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let argx_env = tmp.join("argx-custom.env");
        let ath_env = tmp.join("ath-custom.env");
        fs::write(&argx_env, "MODE=PAPER\n").unwrap();
        fs::write(&ath_env, "MODE=PAPER\n").unwrap();

        let p = ProjectPaths::discover_with_env(|key| {
            if key == "ARGX_ENV_FILE" {
                Some(argx_env.display().to_string())
            } else {
                None
            }
        });
        assert_eq!(p.env_path, argx_env);
        assert_eq!(p.root_dir, tmp);

        let p_ath = ProjectPaths::discover_with_env(|key| {
            if key == "ATH_ENV_FILE" {
                Some(ath_env.display().to_string())
            } else {
                None
            }
        });
        assert_eq!(p_ath.env_path, ath_env);

        // ARGX_ENV_FILE phải thắng ATH_ENV_FILE (giống API pick_env_path).
        let p_both = ProjectPaths::discover_with_env(|key| match key {
            "ARGX_ENV_FILE" => Some(argx_env.display().to_string()),
            "ATH_ENV_FILE" => Some(ath_env.display().to_string()),
            _ => None,
        });
        assert_eq!(p_both.env_path, argx_env);

        let _ = fs::remove_dir_all(&tmp);
    }
}
