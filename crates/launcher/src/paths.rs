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
        let mut starts = Vec::new();
        if let Ok(exe) = env::current_exe() {
            if let Some(parent) = exe.parent() {
                starts.push(parent.to_path_buf());
            }
        }
        if let Ok(cwd) = env::current_dir() {
            starts.push(cwd);
        }

        // 1. Try to find .env (or .env.example on clean 1-click first run)
        let mut root_dir = starts
            .first()
            .cloned()
            .or_else(|| env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let mut env_path = root_dir.join(".env");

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
