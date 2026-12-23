//! xtask — tự động hóa đóng gói release ATH Bot (Phase 3.3).
//!
//! Chạy: `cargo run -p xtask -- package`
//! Các bước:
//! 0. Từ chối chạy nếu git tree đang bẩn (bỏ qua khi đặt `ATH_ALLOW_DIRTY=1`).
//! 1. `npm --prefix web run build`
//! 2. `cargo build --release -p api -p launcher`
//! 3. Dọn sạch `release/ATH-Bot/` và copy đúng 1 nguồn: `ath_bot.exe`, `ATH-Bot.exe`,
//!    `dashboard/dist/`, `config/`, `.env.example`, `LICENSE` (KHÔNG copy `.env`).
//!    Bản binary ở workspace root được copy lại và **verify SHA-256 khớp** bản staging.
//! 4. Đóng gói `release/ATH-Bot-v5.1.1-windows-x64.zip` (ZIP hợp lệ, root `ATH-Bot/`,
//!    mọi entry nén **Deflated** — method 8, không dùng STORE).
//! 5. Ghi `release/SHA256SUMS.txt` (mọi file staging + zip) và `release/BUILD_INFO.txt`
//!    (version + `git rev-parse --short HEAD` + thời điểm UTC).
//!
//! Không tạo `.bat`/`.cmd`, không chạy tương tác, không in secret.

use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

const STAGING_DIR_NAME: &str = "ATH-Bot";
const RELEASE_API_BIN_NAME: &str = "ath_bot.exe";
const LAUNCHER_BIN_NAME: &str = "ATH-Bot.exe";
const PACKAGE_VERSION: &str = env!("CARGO_PKG_VERSION");
const BUILD_INFO_FILE: &str = "BUILD_INFO.txt";
const SHA256SUMS_FILE: &str = "SHA256SUMS.txt";
const ALLOW_DIRTY_ENV: &str = "ATH_ALLOW_DIRTY";

const ZIP_LOCAL_SIG: u32 = 0x0403_4b50;
const ZIP_CENTRAL_SIG: u32 = 0x0201_4b50;
const ZIP_EOCD_SIG: u32 = 0x0605_4b50;
const ZIP_FLAG_UTF8: u16 = 0x0800;
const ZIP_DOS_TIME: u16 = 0;
const ZIP_DOS_DATE: u16 = 0x0021; // 1980-01-01
const ZIP_METHOD_DEFLATE: u16 = 8;


fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(err) = run(&args) {
        eprintln!("xtask: LỖI — {err}");
        std::process::exit(1);
    }
}

fn usage() -> &'static str {
    "Dùng: cargo run -p xtask -- package\n\
     Lệnh:\n\
       package    kiểm tra git sạch, build web + cargo release, sync dist, staging release/ATH-Bot,\n\
                  zip Deflated, SHA256SUMS.txt, BUILD_INFO.txt\n\
                  (từ chối khi git tree bẩn; đặt ATH_ALLOW_DIRTY=1 để bỏ qua kiểm tra này)\n\
       sync-dist  đồng bộ web/dist -> dashboard/dist và crates/api/dashboard/dist, verify asset hash khớp"
}

fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("package") => package(),
        Some("sync-dist") => sync_dist_command(),
        Some("-h") | Some("--help") => {
            println!("{}", usage());
            Ok(())
        }
        Some(other) => Err(format!("lệnh '{}' không hợp lệ.\n{}", other, usage())),
        None => Err(format!("thiếu lệnh.\n{}", usage())),
    }
}

fn package() -> Result<(), String> {
    let root = workspace_root()?;
    let release_dir = root.join("release");
    fs::create_dir_all(&release_dir)
        .map_err(|e| format!("không tạo được {}: {e}", release_dir.display()))?;

    println!("[xtask] 1/7 kiểm tra git tree sạch (bỏ qua nếu {ALLOW_DIRTY_ENV}=1)");
    ensure_git_clean_for_package(&root)?;

    println!("[xtask] 2/7 npm --prefix web run build");
    run_npm_build(&root)?;

    println!("[xtask] 3/7 đồng bộ web/dist -> dashboard/dist + crates/api/dashboard/dist + verify hash");
    sync_dev_dashboard_dists(&root)?;

    println!("[xtask] 4/7 cargo build --release -p api -p launcher");
    run_cargo_release_build(&root)?;

    println!("[xtask] 5/7 dọn sạch và staging release/{STAGING_DIR_NAME}");
    let binaries = BuildBinaries::locate(&root)?;
    let staging = stage_release(&root, &release_dir, &binaries)?;

    println!("[xtask] 6/7 đóng gói zip (Deflated)");
    let zip_name = artifact_zip_name(PACKAGE_VERSION);
    let zip_path = release_dir.join(&zip_name);
    create_zip_from_dir(&staging, &zip_path, STAGING_DIR_NAME)?;

    println!("[xtask] 7/7 ghi BUILD_INFO.txt + SHA256SUMS.txt");
    let commit = git_short_commit(&root)?;
    let built_at = utc_now_iso8601();
    let build_info = format_build_info(PACKAGE_VERSION, &commit, &built_at, &zip_name);
    write_text_atomic(&release_dir.join(BUILD_INFO_FILE), &build_info)?;

    let sums_path = write_sha256sums(&release_dir, &staging, &zip_name)?;

    println!("[xtask] Hoàn tất:");
    println!("  staging : {}", staging.display());
    println!("  zip     : {}", zip_path.display());
    println!("  sums    : {}", sums_path.display());
    println!("  info    : {}", release_dir.join(BUILD_INFO_FILE).display());
    Ok(())
}

fn is_workspace_root(path: &Path) -> bool {
    path.join("Cargo.toml").is_file()
        && path.join("xtask").join("Cargo.toml").is_file()
        && path.join("crates").join("api").join("Cargo.toml").is_file()
}

fn workspace_root() -> Result<PathBuf, String> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Some(parent) = manifest_dir.parent() {
        if is_workspace_root(parent) {
            return Ok(parent.to_path_buf());
        }
    }
    // Fallback khi binary xtask được build từ cache/target dùng chung ở đường dẫn khác:
    // dò ngược từ cwd rồi từ vị trí executable để tìm workspace thật.
    for start in [std::env::current_dir().ok(), std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf))] {
        if let Some(mut cur) = start {
            loop {
                if is_workspace_root(&cur) {
                    return Ok(cur);
                }
                if !cur.pop() {
                    break;
                }
            }
        }
    }
    Err(format!(
        "không tìm thấy workspace root từ {} hoặc cwd hiện tại",
        manifest_dir.display()
    ))
}

fn allow_dirty_from_env() -> bool {
    std::env::var(ALLOW_DIRTY_ENV)
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes"
            )
        })
        .unwrap_or(false)
}

/// Chặn đóng gói khi git tree còn thay đổi chưa commit (tránh release không truy vết được).
/// Bỏ qua kiểm tra khi đặt `ATH_ALLOW_DIRTY=1`.
fn ensure_git_clean_for_package(root: &Path) -> Result<(), String> {
    ensure_git_clean_for_package_with(root, allow_dirty_from_env())
}

fn ensure_git_clean_for_package_with(root: &Path, allow_dirty: bool) -> Result<(), String> {
    if allow_dirty {
        println!(
            "[xtask] CẢNH BÁO: {ALLOW_DIRTY_ENV}=1 — bỏ qua kiểm tra git tree sạch; release có thể không tái lập được."
        );
        return Ok(());
    }
    let output = Command::new("git")
        .current_dir(root)
        .args(["status", "--porcelain"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("không chạy được `git status --porcelain`: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "`git status --porcelain` thất bại (exit {:?}): {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let dirty = String::from_utf8_lossy(&output.stdout);
    if !dirty.trim().is_empty() {
        return Err(format!(
            "git tree đang bẩn — từ chối đóng gói release (dọn/commit thay đổi trước, hoặc đặt {ALLOW_DIRTY_ENV}=1 để bỏ qua):\n{}",
            dirty.trim_end()
        ));
    }
    Ok(())
}

fn run_npm_build(root: &Path) -> Result<(), String> {
    let candidates: &[&str] = if cfg!(windows) {
        &["npm.cmd", "npm"]
    } else {
        &["npm"]
    };
    let mut not_found = String::new();
    for program in candidates {
        let status = Command::new(program)
            .current_dir(root)
            .args(["--prefix", "web", "run", "build"])
            .stdin(Stdio::null())
            .status();
        match status {
            Ok(status) if status.success() => return Ok(()),
            Ok(status) => {
                return Err(format!(
                    "`npm --prefix web run build` thất bại (exit {:?})",
                    status.code()
                ))
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                not_found = format!("không tìm thấy `{program}` trong PATH");
            }
            Err(err) => {
                return Err(format!(
                    "không chạy được `{program} --prefix web run build`: {err}"
                ))
            }
        }
    }
    Err(format!(
        "không chạy được `npm --prefix web run build`: {not_found}"
    ))
}

fn cargo_program() -> String {
    if let Ok(cargo) = std::env::var("CARGO") {
        let trimmed = cargo.trim();
        if !trimmed.is_empty() && Path::new(trimmed).is_file() {
            return trimmed.to_string();
        }
    }
    if Command::new("cargo")
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
    {
        return "cargo".to_string();
    }
    if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        let name = if cfg!(windows) { "cargo.exe" } else { "cargo" };
        let candidate = Path::new(&home).join(".cargo").join("bin").join(name);
        if candidate.is_file() {
            return candidate.to_string_lossy().into_owned();
        }
    }
    "cargo".to_string()
}

fn run_cargo_release_build(root: &Path) -> Result<(), String> {
    let cargo = cargo_program();
    let status = Command::new(&cargo)
        .current_dir(root)
        .args(["build", "--release", "-p", "api", "-p", "launcher"])
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("không chạy được `{cargo} build --release -p api -p launcher`: {e}"))?;
    if !status.success() {
        return Err(format!(
            "`{cargo} build --release -p api -p launcher` thất bại (exit {:?})",
            status.code()
        ));
    }
    Ok(())
}

fn target_dir(root: &Path) -> PathBuf {
    match std::env::var_os("CARGO_TARGET_DIR") {
        Some(value) if !value.is_empty() => {
            let path = PathBuf::from(value);
            if path.is_absolute() {
                path
            } else {
                root.join(path)
            }
        }
        _ => root.join("target"),
    }
}

struct BuildBinaries {
    api_exe: PathBuf,
    launcher_exe: PathBuf,
}

impl BuildBinaries {
    fn locate(root: &Path) -> Result<Self, String> {
        let release = target_dir(root).join("release");
        let api_exe = ["api.exe", RELEASE_API_BIN_NAME]
            .iter()
            .map(|name| release.join(name))
            .find(|path| path.is_file())
            .ok_or_else(|| {
                format!(
                    "không tìm thấy binary api sau build trong {} (cần api.exe hoặc {})",
                    release.display(),
                    RELEASE_API_BIN_NAME
                )
            })?;
        let launcher_exe = release.join(LAUNCHER_BIN_NAME);
        if !launcher_exe.is_file() {
            return Err(format!(
                "không tìm thấy binary launcher sau build: {}",
                launcher_exe.display()
            ));
        }
        Ok(Self {
            api_exe,
            launcher_exe,
        })
    }
}

fn stage_release(
    root: &Path,
    release_dir: &Path,
    binaries: &BuildBinaries,
) -> Result<PathBuf, String> {
    let staging = release_dir.join(STAGING_DIR_NAME);
    if staging.exists() {
        fs::remove_dir_all(&staging)
            .map_err(|e| format!("không xóa sạch được {}: {e}", staging.display()))?;
    }
    fs::create_dir_all(&staging)
        .map_err(|e| format!("không tạo được {}: {e}", staging.display()))?;

    copy_file_checked(&binaries.api_exe, &staging.join(RELEASE_API_BIN_NAME))?;
    copy_file_checked(&binaries.launcher_exe, &staging.join(LAUNCHER_BIN_NAME))?;
    // Đồng bộ luôn bản root để người dùng chạy ATH-Bot.exe/ath_bot.exe ngay tại workspace root
    // không bị kẹt binary cũ (một nguồn staging duy nhất) — bắt buộc verify hash khớp staging.
    copy_file_verified(
        &staging.join(RELEASE_API_BIN_NAME),
        &root.join(RELEASE_API_BIN_NAME),
    )?;
    copy_file_verified(
        &staging.join(LAUNCHER_BIN_NAME),
        &root.join(LAUNCHER_BIN_NAME),
    )?;
    copy_dir_all(
        &root.join("web").join("dist"),
        &staging.join("dashboard").join("dist"),
    )?;
    copy_dir_all(&root.join("config"), &staging.join("config"))?;
    copy_file_checked(&root.join(".env.example"), &staging.join(".env.example"))?;
    copy_file_checked(&root.join("LICENSE"), &staging.join("LICENSE"))?;

    Ok(staging)
}

fn copy_file_checked(src: &Path, dst: &Path) -> Result<(), String> {
    if !src.is_file() {
        return Err(format!("thiếu tệp nguồn: {}", src.display()));
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("không tạo được {}: {e}", parent.display()))?;
    }
    fs::copy(src, dst)
        .map(|_| ())
        .map_err(|e| format!("không copy được {} -> {}: {e}", src.display(), dst.display()))
}

/// Copy file rồi verify SHA-256 đích khớp nguồn (dùng cho bản binary root).
fn copy_file_verified(src: &Path, dst: &Path) -> Result<(), String> {
    copy_file_checked(src, dst)?;
    verify_file_hashes_match(src, dst)
}

fn verify_file_hashes_match(src: &Path, dst: &Path) -> Result<(), String> {
    let src_hash = sha256_hex_file(src)?;
    let dst_hash = sha256_hex_file(dst)?;
    if src_hash != dst_hash {
        return Err(format!(
            "hash lệch sau copy: {} ({src_hash}) vs {} ({dst_hash})",
            src.display(),
            dst.display()
        ));
    }
    Ok(())
}

fn sync_dist_command() -> Result<(), String> {
    let root = workspace_root()?;
    let synced = sync_dev_dashboard_dists(&root)?;
    for path in synced {
        println!("[xtask] đã đồng bộ + verify hash: {}", path.display());
    }
    Ok(())
}

/// Đồng bộ `web/dist` → `dashboard/dist` và `crates/api/dashboard/dist` (bố cục dev), thay sạch bản
/// cũ và verify hash từng file khớp nguồn.
fn sync_dev_dashboard_dists(root: &Path) -> Result<Vec<PathBuf>, String> {
    let src = root.join("web").join("dist");
    if !src.is_dir() {
        return Err(format!("thiếu thư mục nguồn: {}", src.display()));
    }
    let targets = [
        root.join("dashboard").join("dist"),
        root.join("crates")
            .join("api")
            .join("dashboard")
            .join("dist"),
    ];
    for dst in &targets {
        replace_dir_all(&src, dst)?;
        verify_dir_hashes_match(&src, dst)?;
    }
    Ok(targets.to_vec())
}

fn replace_dir_all(src: &Path, dst: &Path) -> Result<(), String> {
    if dst.exists() {
        fs::remove_dir_all(dst)
            .map_err(|e| format!("không xóa sạch được {}: {e}", dst.display()))?;
    }
    copy_dir_all(src, dst)
}

fn verify_dir_hashes_match(src: &Path, dst: &Path) -> Result<(), String> {
    let src_files = sorted_staged_files(src)?;
    let dst_files = sorted_staged_files(dst)?;
    if src_files.len() != dst_files.len() {
        return Err(format!(
            "số tệp lệch giữa {} ({}) và {} ({})",
            src.display(),
            src_files.len(),
            dst.display(),
            dst_files.len()
        ));
    }
    for ((src_rel, src_path), (dst_rel, dst_path)) in src_files.iter().zip(dst_files.iter()) {
        if src_rel != dst_rel {
            return Err(format!(
                "cấu trúc tệp lệch: {} vs {}",
                src_path.display(),
                dst_path.display()
            ));
        }
        let src_hash = sha256_hex_file(src_path)?;
        let dst_hash = sha256_hex_file(dst_path)?;
        if src_hash != dst_hash {
            return Err(format!(
                "asset hash lệch tại {src_rel}: nguồn {src_hash}, đích {dst_hash}"
            ));
        }
    }
    Ok(())
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<(), String> {
    if !src.is_dir() {
        return Err(format!("thiếu thư mục nguồn: {}", src.display()));
    }
    fs::create_dir_all(dst).map_err(|e| format!("không tạo được {}: {e}", dst.display()))?;
    let entries = fs::read_dir(src).map_err(|e| format!("không đọc được {}: {e}", src.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("lỗi đọc mục trong {}: {e}", src.display()))?;
        let file_type = entry
            .file_type()
            .map_err(|e| format!("lỗi loại tệp {}: {e}", entry.path().display()))?;
        let dst_child = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_all(&entry.path(), &dst_child)?;
        } else {
            copy_file_checked(&entry.path(), &dst_child)?;
        }
    }
    Ok(())
}

fn artifact_zip_name(version: &str) -> String {
    format!("ATH-Bot-v{version}-windows-x64.zip")
}

fn collect_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("không đọc được {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("lỗi đọc mục trong {}: {e}", dir.display()))?;
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|e| format!("lỗi loại tệp {}: {e}", path.display()))?;
        if file_type.is_dir() {
            collect_files_recursive(&path, out)?;
        } else if file_type.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

fn relative_slash_path(base: &Path, path: &Path) -> Result<String, String> {
    let rel = path.strip_prefix(base).map_err(|e| {
        format!(
            "{} không nằm trong {}: {e}",
            path.display(),
            base.display()
        )
    })?;
    let mut parts = Vec::new();
    for component in rel.components() {
        parts.push(component.as_os_str().to_string_lossy().into_owned());
    }
    Ok(parts.join("/"))
}

fn sorted_staged_files(staging: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut files = Vec::new();
    collect_files_recursive(staging, &mut files)?;
    let mut entries = Vec::with_capacity(files.len());
    for path in files {
        let rel = relative_slash_path(staging, &path)?;
        entries.push((rel, path));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(entries)
}

struct ZipCentralEntry {
    name: String,
    crc32: u32,
    compressed_size: u32,
    uncompressed_size: u32,
    local_offset: u32,
}

fn create_zip_from_dir(source_dir: &Path, zip_path: &Path, root_name: &str) -> Result<(), String> {
    let entries = sorted_staged_files(source_dir)?;
    if entries.is_empty() {
        return Err(format!(
            "không có tệp nào để đóng gói trong {}",
            source_dir.display()
        ));
    }
    if entries.len() > u16::MAX as usize {
        return Err(format!("quá nhiều tệp cho ZIP32: {}", entries.len()));
    }
    if let Some(parent) = zip_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("không tạo được {}: {e}", parent.display()))?;
    }

    let temp_path = zip_path.with_file_name(format!(
        ".{}.tmp-{}",
        zip_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("release.zip"),
        std::process::id()
    ));

    let result = (|| -> Result<(), String> {
        let file = File::create(&temp_path)
            .map_err(|e| format!("không tạo được {}: {e}", temp_path.display()))?;
        let mut writer = BufWriter::new(file);
        let mut offset: u64 = 0;
        let mut central: Vec<ZipCentralEntry> = Vec::with_capacity(entries.len());
        let root_prefix = root_name.trim_matches('/');

        for (rel, path) in &entries {
            let name = format!("{}/{}", root_prefix, rel);
            let name_bytes = name.as_bytes();
            let name_len = u16::try_from(name_bytes.len())
                .map_err(|_| format!("tên tệp quá dài cho ZIP: {name}"))?;
            let raw = fs::read(path)
                .map_err(|e| format!("không đọc được {}: {e}", path.display()))?;
            let size = raw.len() as u64;
            let size_u32 = u32::try_from(size).map_err(|_| {
                format!(
                    "tệp quá lớn cho ZIP32 ({} bytes): {}",
                    size,
                    path.display()
                )
            })?;
            let crc = crc32(&raw);
            let compressed = deflate_fixed(&raw);
            let compressed_size = u32::try_from(compressed.len()).map_err(|_| {
                format!("tệp nén quá lớn cho ZIP32: {}", path.display())
            })?;
            let local_offset = u32::try_from(offset)
                .map_err(|_| format!("offset ZIP vượt 4GB tại {}", path.display()))?;

            let mut header = Vec::with_capacity(30 + name_bytes.len());
            push_u32(&mut header, ZIP_LOCAL_SIG);
            push_u16(&mut header, 20);
            push_u16(&mut header, ZIP_FLAG_UTF8);
            push_u16(&mut header, ZIP_METHOD_DEFLATE);
            push_u16(&mut header, ZIP_DOS_TIME);
            push_u16(&mut header, ZIP_DOS_DATE);
            push_u32(&mut header, crc);
            push_u32(&mut header, compressed_size);
            push_u32(&mut header, size_u32);
            push_u16(&mut header, name_len);
            push_u16(&mut header, 0);
            header.extend_from_slice(name_bytes);
            writer
                .write_all(&header)
                .map_err(|e| format!("không ghi được zip header {}: {e}", temp_path.display()))?;
            writer
                .write_all(&compressed)
                .map_err(|e| format!("không ghi được {} vào zip: {e}", path.display()))?;
            offset = offset
                .checked_add(header.len() as u64)
                .and_then(|v| v.checked_add(compressed.len() as u64))
                .ok_or_else(|| "offset ZIP tràn".to_string())?;

            central.push(ZipCentralEntry {
                name,
                crc32: crc,
                compressed_size,
                uncompressed_size: size_u32,
                local_offset,
            });
        }

        let central_offset = u32::try_from(offset)
            .map_err(|_| "central directory vượt 4GB (cần ZIP64)".to_string())?;
        let mut central_bytes = Vec::new();
        for entry in &central {
            let name_bytes = entry.name.as_bytes();
            let name_len = u16::try_from(name_bytes.len())
                .map_err(|_| format!("tên tệp quá dài cho ZIP: {}", entry.name))?;
            push_u32(&mut central_bytes, ZIP_CENTRAL_SIG);
            push_u16(&mut central_bytes, 20); // version made by
            push_u16(&mut central_bytes, 20); // version needed
            push_u16(&mut central_bytes, ZIP_FLAG_UTF8);
            push_u16(&mut central_bytes, ZIP_METHOD_DEFLATE);
            push_u16(&mut central_bytes, ZIP_DOS_TIME);
            push_u16(&mut central_bytes, ZIP_DOS_DATE);
            push_u32(&mut central_bytes, entry.crc32);
            push_u32(&mut central_bytes, entry.compressed_size);
            push_u32(&mut central_bytes, entry.uncompressed_size);
            push_u16(&mut central_bytes, name_len);
            push_u16(&mut central_bytes, 0); // extra length
            push_u16(&mut central_bytes, 0); // comment length
            push_u16(&mut central_bytes, 0); // disk number start
            push_u16(&mut central_bytes, 0); // internal attributes
            push_u32(&mut central_bytes, 0); // external attributes
            push_u32(&mut central_bytes, entry.local_offset);
            central_bytes.extend_from_slice(name_bytes);
        }
        let central_len = u32::try_from(central_bytes.len())
            .map_err(|_| "central directory vượt 4GB (cần ZIP64)".to_string())?;
        writer
            .write_all(&central_bytes)
            .map_err(|e| format!("không ghi được central directory: {e}"))?;

        let mut eocd = Vec::with_capacity(22);
        push_u32(&mut eocd, ZIP_EOCD_SIG);
        push_u16(&mut eocd, 0);
        push_u16(&mut eocd, 0);
        push_u16(&mut eocd, central.len() as u16);
        push_u16(&mut eocd, central.len() as u16);
        push_u32(&mut eocd, central_len);
        push_u32(&mut eocd, central_offset);
        push_u16(&mut eocd, 0);
        writer
            .write_all(&eocd)
            .map_err(|e| format!("không ghi được zip EOCD: {e}"))?;
        writer
            .flush()
            .map_err(|e| format!("không flush được {}: {e}", temp_path.display()))?;
        Ok(())
    })();

    if let Err(err) = result {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }
    if let Err(err) = fs::rename(&temp_path, zip_path) {
        let _ = fs::remove_file(&temp_path);
        return Err(format!(
            "không chuyển được {} -> {}: {err}",
            temp_path.display(),
            zip_path.display()
        ));
    }
    Ok(())
}

// ─────────────────────────── DEFLATE (RFC 1951, fixed Huffman) ───────────────────────────
// xtask không kéo thêm crate ngoài (sha2) — tự viết bộ nén Deflate tối giản: 1 block
// BTYPE=01 (fixed Huffman) + LZ77 cửa sổ 32 KiB, để mọi entry ZIP dùng method 8 thay vì STORE.

const LZ_WINDOW: usize = 32_768;
const LZ_WINDOW_MASK: usize = LZ_WINDOW - 1;
const LZ_MIN_MATCH: usize = 3;
const LZ_MAX_MATCH: usize = 258;
const LZ_HASH_BITS: usize = 15;
const LZ_HASH_SIZE: usize = 1 << LZ_HASH_BITS;
const LZ_MAX_CHAIN: usize = 64;

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

struct BitWriter {
    out: Vec<u8>,
    bit_buf: u32,
    bit_len: u8,
}

impl BitWriter {
    fn new(capacity_hint: usize) -> Self {
        Self {
            out: Vec::with_capacity(capacity_hint),
            bit_buf: 0,
            bit_len: 0,
        }
    }

    /// Ghi `nbits` bit thấp của `value`, LSB-first (thứ tự bit của DEFLATE cho extra bits).
    fn write_bits(&mut self, value: u32, nbits: u8) {
        if nbits == 0 {
            return;
        }
        let mask = (1u32 << nbits) - 1;
        self.bit_buf |= (value & mask) << self.bit_len;
        self.bit_len += nbits;
        while self.bit_len >= 8 {
            self.out.push((self.bit_buf & 0xFF) as u8);
            self.bit_buf >>= 8;
            self.bit_len -= 8;
        }
    }

    /// Mã Huffman ghi MSB-first ⇒ đảo bit rồi ghi LSB-first.
    fn write_code(&mut self, code: u16, nbits: u8) {
        self.write_bits(u32::from(reverse_bits(code, nbits)), nbits);
    }

    fn finish(mut self) -> Vec<u8> {
        if self.bit_len > 0 {
            self.out.push((self.bit_buf & 0xFF) as u8);
        }
        self.out
    }
}

fn reverse_bits(mut code: u16, nbits: u8) -> u16 {
    let mut rev = 0u16;
    for _ in 0..nbits {
        rev = (rev << 1) | (code & 1);
        code >>= 1;
    }
    rev
}

/// Mã fixed Huffman cho literal/length (RFC 1951 §3.2.6).
fn fixed_litlen_code(symbol: u16) -> (u16, u8) {
    match symbol {
        0..=143 => (0x30 + symbol, 8),
        144..=255 => (0x190 + (symbol - 144), 9),
        256..=279 => (symbol - 256, 7),
        280..=287 => (0xC0 + (symbol - 280), 8),
        _ => (0, 0),
    }
}

fn lz_hash(bytes: &[u8]) -> usize {
    (((bytes[0] as usize) << 10) ^ ((bytes[1] as usize) << 5) ^ (bytes[2] as usize))
        & (LZ_HASH_SIZE - 1)
}

fn encode_length(writer: &mut BitWriter, len: usize) {
    let len_u16 = len as u16;
    let mut idx = 0usize;
    while idx + 1 < LEN_BASE.len() && len_u16 >= LEN_BASE[idx + 1] {
        idx += 1;
    }
    let (code, bits) = fixed_litlen_code(257 + idx as u16);
    writer.write_code(code, bits);
    let extra = LEN_EXTRA[idx];
    if extra > 0 {
        writer.write_bits(u32::from(len_u16 - LEN_BASE[idx]), extra);
    }
}

fn encode_distance(writer: &mut BitWriter, dist: usize) {
    let dist_u16 = dist as u16;
    let mut idx = 0usize;
    while idx + 1 < DIST_BASE.len() && dist_u16 >= DIST_BASE[idx + 1] {
        idx += 1;
    }
    writer.write_code(idx as u16, 5);
    let extra = DIST_EXTRA[idx];
    if extra > 0 {
        writer.write_bits(u32::from(dist_u16 - DIST_BASE[idx]), extra);
    }
}

/// Nén `data` thành một DEFLATE block fixed-Huffman (BFINAL=1, BTYPE=01).
fn deflate_fixed(data: &[u8]) -> Vec<u8> {
    let mut writer = BitWriter::new(data.len() / 2 + 16);
    writer.write_bits(1, 1); // BFINAL = 1
    writer.write_bits(1, 2); // BTYPE = 01 (fixed Huffman)

    let mut head = vec![-1i32; LZ_HASH_SIZE];
    let mut prev = vec![-1i32; LZ_WINDOW];
    let len = data.len();
    let mut pos = 0usize;

    while pos < len {
        let mut best_len = 0usize;
        let mut best_dist = 0usize;
        if pos + LZ_MIN_MATCH <= len {
            let h = lz_hash(&data[pos..pos + 3]);
            let candidate_head = head[h];
            prev[pos & LZ_WINDOW_MASK] = candidate_head;
            head[h] = pos as i32;

            let max_compare = (len - pos).min(LZ_MAX_MATCH);
            let min_pos = pos.saturating_sub(LZ_WINDOW);
            let mut candidate = candidate_head;
            let mut steps = 0usize;
            while candidate >= 0 && steps < LZ_MAX_CHAIN {
                let cand = candidate as usize;
                if cand < min_pos || cand >= pos {
                    break;
                }
                // Lọc nhanh: byte cuối của match hiện tại phải khớp trước khi so toàn bộ.
                if best_len < max_compare
                    && data[cand + best_len] == data[pos + best_len]
                {
                    let mut match_len = 0usize;
                    while match_len < max_compare
                        && data[cand + match_len] == data[pos + match_len]
                    {
                        match_len += 1;
                    }
                    if match_len >= LZ_MIN_MATCH && match_len > best_len {
                        best_len = match_len;
                        best_dist = pos - cand;
                        if best_len == max_compare {
                            break;
                        }
                    }
                }
                let next = prev[cand & LZ_WINDOW_MASK];
                if next >= cand as i32 {
                    break;
                }
                candidate = next;
                steps += 1;
            }
        }

        if best_len >= LZ_MIN_MATCH {
            encode_length(&mut writer, best_len);
            encode_distance(&mut writer, best_dist);
            let end = pos + best_len;
            let mut insert = pos + 1;
            while insert < end && insert + LZ_MIN_MATCH <= len {
                let h = lz_hash(&data[insert..insert + 3]);
                prev[insert & LZ_WINDOW_MASK] = head[h];
                head[h] = insert as i32;
                insert += 1;
            }
            pos = end;
        } else {
            let (code, bits) = fixed_litlen_code(u16::from(data[pos]));
            writer.write_code(code, bits);
            pos += 1;
        }
    }

    let (code, bits) = fixed_litlen_code(256); // end-of-block
    writer.write_code(code, bits);
    writer.finish()
}

fn crc32(data: &[u8]) -> u32 {
    !crc32_update(0xFFFF_FFFF, data)
}

fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    let table = crc32_table();
    for &byte in data {
        let index = ((crc ^ byte as u32) & 0xFF) as usize;
        crc = (crc >> 8) ^ table[index];
    }
    crc
}

fn crc32_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u32;
        let mut j = 0;
        while j < 8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
            j += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn sha256_hex_file(path: &Path) -> Result<String, String> {
    let mut file =
        File::open(path).map_err(|e| format!("không mở được {} để băm: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("không đọc được {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{:02x}", byte));
    }
    Ok(out)
}

fn write_sha256sums(
    release_dir: &Path,
    staging: &Path,
    zip_name: &str,
) -> Result<PathBuf, String> {
    let files = sorted_staged_files(staging)?;
    let staging_name = staging
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("staging không có tên hợp lệ: {}", staging.display()))?;
    let mut lines = String::new();
    for (rel, path) in &files {
        let digest = sha256_hex_file(path)?;
        lines.push_str(&format!("{}  {}/{}\n", digest, staging_name, rel));
    }
    let zip_path = release_dir.join(zip_name);
    if !zip_path.is_file() {
        return Err(format!(
            "thiếu file zip để checksum: {}",
            zip_path.display()
        ));
    }
    lines.push_str(&format!("{}  {}\n", sha256_hex_file(&zip_path)?, zip_name));

    let sums_path = release_dir.join(SHA256SUMS_FILE);
    write_text_atomic(&sums_path, &lines)?;
    Ok(sums_path)
}

fn write_text_atomic(path: &Path, content: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("đường dẫn không có thư mục cha: {}", path.display()))?;
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("tên tệp không hợp lệ: {}", path.display()))?;
    let temp = parent.join(format!(".{}.tmp-{}", file_name, std::process::id()));
    fs::write(&temp, content.as_bytes()).map_err(|e| {
        let _ = fs::remove_file(&temp);
        format!("không ghi được {}: {e}", temp.display())
    })?;
    if let Err(err) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format!("không cập nhật được {}: {err}", path.display()));
    }
    Ok(())
}

fn git_short_commit(root: &Path) -> Result<String, String> {
    let output = Command::new("git")
        .current_dir(root)
        .args(["rev-parse", "--short", "HEAD"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("không chạy được `git rev-parse --short HEAD`: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "`git rev-parse --short HEAD` thất bại (exit {:?}): {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let commit = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if commit.is_empty() {
        return Err("`git rev-parse --short HEAD` trả về rỗng".to_string());
    }
    Ok(commit)
}

fn format_build_info(version: &str, commit: &str, built_at: &str, zip_name: &str) -> String {
    format!(
        "version={version}\ncommit={commit}\nbuilt_at={built_at}\ntarget=windows-x64\nzip={zip_name}\nstaging={STAGING_DIR_NAME}\n"
    )
}

fn utc_now_iso8601() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    format_utc_timestamp(secs)
}

fn format_utc_timestamp(secs: u64) -> String {
    let sec = (secs % 60) as u32;
    let min = ((secs / 60) % 60) as u32;
    let hour = ((secs / 3600) % 24) as u32;
    let days = (secs / 86400) as i64;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64 + era * 400) as u32;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        y, m, d, hour, min, sec
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "ath_xtask_test_{}_{}_{}",
                std::process::id(),
                tag,
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn write_test_file(path: &Path, content: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, content).unwrap();
    }

    fn sha256_hex_bytes(data: &[u8]) -> String {
        let digest = Sha256::digest(data);
        let mut out = String::new();
        for byte in digest {
            out.push_str(&format!("{:02x}", byte));
        }
        out
    }

    #[test]
    fn artifact_zip_name_matches_spec() {
        assert_eq!(
            artifact_zip_name("5.0.0"),
            "ATH-Bot-v5.0.0-windows-x64.zip"
        );
    }

    #[test]
    fn crc32_matches_standard_vector() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"hello"), 0x3610_A686);
    }

    #[test]
    fn stage_release_cleans_stale_staging_and_copies_exact_layout() {
        let tmp = TempDir::new("stage");
        let root = tmp.path.join("workspace");
        let release = root.join("release");

        write_test_file(&root.join("web/dist/index.html"), b"<html>v5</html>");
        write_test_file(&root.join("web/dist/assets/app.js"), b"console.log(1)");
        write_test_file(&root.join("config/allowlist.solana.json"), b"{}");
        write_test_file(&root.join(".env.example"), b"MODE=PAPER\n");
        write_test_file(&root.join("LICENSE"), b"MIT");
        let api = tmp.path.join("build/api.exe");
        let launcher = tmp.path.join("build/ATH-Bot.exe");
        write_test_file(&api, b"api-binary");
        write_test_file(&launcher, b"launcher-binary");

        // Staging cũ có file rác + .env (có thể chứa secret) phải bị xóa sạch.
        write_test_file(&release.join("ATH-Bot/.env"), b"SECRET=old");
        write_test_file(&release.join("ATH-Bot/old.txt"), b"old");

        let staging = stage_release(
            &root,
            &release,
            &BuildBinaries {
                api_exe: api,
                launcher_exe: launcher,
            },
        )
        .unwrap();
        assert_eq!(staging, release.join("ATH-Bot"));
        assert!(!staging.join(".env").exists(), "staging must not keep stale .env");
        assert!(!staging.join("old.txt").exists(), "staging must be cleaned");
        assert_eq!(fs::read(staging.join("ath_bot.exe")).unwrap(), b"api-binary");
        assert_eq!(
            fs::read(staging.join("ATH-Bot.exe")).unwrap(),
            b"launcher-binary"
        );
        assert_eq!(
            fs::read(staging.join("dashboard/dist/index.html")).unwrap(),
            b"<html>v5</html>"
        );
        assert_eq!(
            fs::read(staging.join("dashboard/dist/assets/app.js")).unwrap(),
            b"console.log(1)"
        );
        assert_eq!(
            fs::read(staging.join("config/allowlist.solana.json")).unwrap(),
            b"{}"
        );
        assert_eq!(
            fs::read(staging.join(".env.example")).unwrap(),
            b"MODE=PAPER\n"
        );
        assert_eq!(fs::read(staging.join("LICENSE")).unwrap(), b"MIT");
        // Bản root phải được copy lại và hash khớp bản staging (một nguồn binary duy nhất).
        assert_eq!(fs::read(root.join("ath_bot.exe")).unwrap(), b"api-binary");
        assert_eq!(fs::read(root.join("ATH-Bot.exe")).unwrap(), b"launcher-binary");
        verify_file_hashes_match(&staging.join("ath_bot.exe"), &root.join("ath_bot.exe"))
            .unwrap();
        verify_file_hashes_match(&staging.join("ATH-Bot.exe"), &root.join("ATH-Bot.exe"))
            .unwrap();
    }

    #[test]
    fn verify_file_hashes_match_detects_root_copy_mismatch() {
        let tmp = TempDir::new("verify_file_hash");
        let src = tmp.path.join("src.exe");
        let dst = tmp.path.join("dst.exe");
        write_test_file(&src, b"same-bytes");
        write_test_file(&dst, b"same-bytes");
        verify_file_hashes_match(&src, &dst).unwrap();
        write_test_file(&dst, b"tampered");
        let err = verify_file_hashes_match(&src, &dst).unwrap_err();
        assert!(err.contains("hash lệch"), "{err}");
    }

    #[test]
    fn git_dirty_guard_blocks_dirty_tree_unless_explicitly_allowed() {
        let tmp = TempDir::new("git_dirty");
        let repo = tmp.path.join("repo");
        fs::create_dir_all(&repo).unwrap();
        let init = Command::new("git")
            .current_dir(&repo)
            .args(["init", "-q"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let Ok(status) = init else {
            return; // máy không có git ⇒ bỏ qua test môi trường
        };
        if !status.success() {
            return;
        }
        ensure_git_clean_for_package_with(&repo, false).unwrap();
        write_test_file(&repo.join("dirty.txt"), b"uncommitted");
        let err = ensure_git_clean_for_package_with(&repo, false).unwrap_err();
        assert!(err.contains("git tree"), "{err}");
        assert!(err.contains(ALLOW_DIRTY_ENV), "{err}");
        ensure_git_clean_for_package_with(&repo, true).unwrap();
    }

    #[test]
    fn sync_dev_dashboard_dists_replaces_stale_targets_and_verifies_hashes() {
        let tmp = TempDir::new("sync_dist");
        let root = tmp.path.join("workspace");
        write_test_file(&root.join("web/dist/index.html"), b"<html>v5-new</html>");
        write_test_file(&root.join("web/dist/assets/app-new.js"), b"console.log('new')");
        // Bản dev cũ có asset lạc hậu phải bị xóa sạch.
        write_test_file(&root.join("dashboard/dist/index.html"), b"<html>old</html>");
        write_test_file(&root.join("dashboard/dist/assets/app-old.js"), b"old");
        write_test_file(&root.join("crates/api/dashboard/dist/index.html"), b"<html>old</html>");
        write_test_file(&root.join("crates/api/dashboard/dist/assets/app-old.js"), b"old");

        let synced = sync_dev_dashboard_dists(&root).unwrap();
        assert_eq!(synced.len(), 2);
        for dst in [
            root.join("dashboard/dist"),
            root.join("crates/api/dashboard/dist"),
        ] {
            assert_eq!(
                fs::read(dst.join("index.html")).unwrap(),
                b"<html>v5-new</html>"
            );
            assert_eq!(
                fs::read(dst.join("assets/app-new.js")).unwrap(),
                b"console.log('new')"
            );
            assert!(!dst.join("assets/app-old.js").exists(), "asset cũ phải bị xóa");
            verify_dir_hashes_match(&root.join("web/dist"), &dst).unwrap();
        }
    }

    #[test]
    fn verify_dir_hashes_match_detects_content_mismatch() {
        let tmp = TempDir::new("verify_hash");
        let src = tmp.path.join("src");
        let dst = tmp.path.join("dst");
        write_test_file(&src.join("assets/app.js"), b"abc");
        write_test_file(&dst.join("assets/app.js"), b"xyz");
        let err = verify_dir_hashes_match(&src, &dst).unwrap_err();
        assert!(err.contains("asset hash lệch"), "{err}");
    }

    #[test]
    fn stage_release_reports_missing_sources() {
        let tmp = TempDir::new("stage_missing");
        let root = tmp.path.join("ws");
        fs::create_dir_all(&root).unwrap();
        let api = tmp.path.join("api.exe");
        let launcher = tmp.path.join("ATH-Bot.exe");
        write_test_file(&api, b"a");
        write_test_file(&launcher, b"l");
        let err = stage_release(
            &root,
            &root.join("release"),
            &BuildBinaries {
                api_exe: api,
                launcher_exe: launcher,
            },
        )
        .unwrap_err();
        assert!(err.contains("thiếu thư mục nguồn"), "{err}");
    }

    struct TestBitReader<'a> {
        data: &'a [u8],
        byte_pos: usize,
        bit_pos: u8,
    }

    impl<'a> TestBitReader<'a> {
        fn new(data: &'a [u8]) -> Self {
            Self {
                data,
                byte_pos: 0,
                bit_pos: 0,
            }
        }

        fn read_bit(&mut self) -> Option<u8> {
            let byte = *self.data.get(self.byte_pos)?;
            let bit = (byte >> self.bit_pos) & 1;
            self.bit_pos += 1;
            if self.bit_pos == 8 {
                self.bit_pos = 0;
                self.byte_pos += 1;
            }
            Some(bit)
        }

        /// Extra bits của DEFLATE ghi LSB-first.
        fn read_bits(&mut self, n: u8) -> Option<u32> {
            let mut value = 0u32;
            for i in 0..n {
                value |= u32::from(self.read_bit()?) << i;
            }
            Some(value)
        }

        /// Mã Huffman fixed ghi MSB-first.
        fn read_code_bits(&mut self, n: u8) -> Option<u16> {
            let mut value = 0u16;
            for _ in 0..n {
                value = (value << 1) | u16::from(self.read_bit()?);
            }
            Some(value)
        }
    }

    fn decode_litlen_fixed(reader: &mut TestBitReader<'_>) -> Result<u16, String> {
        let v7 = reader.read_code_bits(7).ok_or("hết bit khi đọc litlen 7")?;
        if v7 <= 0x17 {
            return Ok(256 + v7);
        }
        let v8 = (v7 << 1) | u16::from(reader.read_bit().ok_or("hết bit khi đọc litlen 8")?);
        if (0x30..=0xBF).contains(&v8) {
            return Ok(v8 - 0x30);
        }
        if (0xC0..=0xC7).contains(&v8) {
            return Ok(280 + (v8 - 0xC0));
        }
        let v9 = (v8 << 1) | u16::from(reader.read_bit().ok_or("hết bit khi đọc litlen 9")?);
        if (0x190..=0x1FF).contains(&v9) {
            return Ok(144 + (v9 - 0x190));
        }
        Err(format!("mã litlen không hợp lệ: {v9:#x}"))
    }

    /// Inflater tối giản cho fixed Huffman (chỉ dùng trong test để verify output của `deflate_fixed`).
    fn inflate_fixed(data: &[u8]) -> Result<Vec<u8>, String> {
        let mut reader = TestBitReader::new(data);
        let mut out = Vec::new();
        loop {
            let bfinal = reader.read_bit().ok_or("hết bit ở BFINAL")?;
            let btype = reader.read_bits(2).ok_or("hết bit ở BTYPE")?;
            if btype != 1 {
                return Err(format!("chỉ hỗ trợ fixed Huffman, gặp BTYPE={btype}"));
            }
            loop {
                let symbol = decode_litlen_fixed(&mut reader)?;
                match symbol {
                    0..=255 => out.push(symbol as u8),
                    256 => break,
                    257..=285 => {
                        let len_idx = (symbol - 257) as usize;
                        let len_extra = reader
                            .read_bits(LEN_EXTRA[len_idx])
                            .ok_or("hết bit ở length extra")?;
                        let len = usize::from(LEN_BASE[len_idx]) + len_extra as usize;
                        let dist_code = reader
                            .read_code_bits(5)
                            .ok_or("hết bit ở distance code")?;
                        let dist_idx = dist_code as usize;
                        if dist_idx >= DIST_BASE.len() {
                            return Err(format!("distance code lạ: {dist_code}"));
                        }
                        let dist_extra = reader
                            .read_bits(DIST_EXTRA[dist_idx])
                            .ok_or("hết bit ở distance extra")?;
                        let dist = usize::from(DIST_BASE[dist_idx]) + dist_extra as usize;
                        if dist == 0 || dist > out.len() {
                            return Err(format!("distance vượt bộ đệm: {dist}"));
                        }
                        for _ in 0..len {
                            let byte = out[out.len() - dist];
                            out.push(byte);
                        }
                    }
                    other => return Err(format!("symbol lạ: {other}")),
                }
            }
            if bfinal == 1 {
                break;
            }
        }
        Ok(out)
    }

    #[test]
    fn deflate_fixed_roundtrips_literals_and_matches() {
        let mut pseudo_random = Vec::with_capacity(4_096);
        let mut x: u32 = 0x1234_5678;
        for _ in 0..4_096 {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            pseudo_random.push((x >> 24) as u8);
        }
        let cases: Vec<Vec<u8>> = vec![
            Vec::new(),
            b"hello".to_vec(),
            b"hello hello hello hello hello hello".to_vec(),
            vec![b'A'; 70_000], // match dài vượt cửa sổ 32 KiB + giới hạn length 258
            (0..20_000u32).map(|i| (i % 251) as u8).collect(),
            pseudo_random,
        ];
        for data in cases {
            let compressed = deflate_fixed(&data);
            let decoded = inflate_fixed(&compressed).unwrap();
            assert_eq!(decoded, data, "roundtrip {} bytes", data.len());
        }
        // Dữ liệu lặp phải nén nhỏ hơn rõ rệt so với STORE.
        let repeated = vec![b'Z'; 10_000];
        assert!(deflate_fixed(&repeated).len() < 200);
    }

    #[test]
    fn create_zip_writes_valid_deflated_archive_with_root_folder() {
        let tmp = TempDir::new("zip");
        let src = tmp.path.join("ATH-Bot");
        write_test_file(&src.join("ath_bot.exe"), b"hello hello hello hello");
        write_test_file(&src.join("dashboard/dist/index.html"), b"<html></html>");
        let zip_path = tmp.path.join("out.zip");
        create_zip_from_dir(&src, &zip_path, "ATH-Bot").unwrap();

        let bytes = fs::read(&zip_path).unwrap();
        assert!(bytes.starts_with(&[0x50, 0x4b, 0x03, 0x04]));
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("ATH-Bot/ath_bot.exe"));
        assert!(text.contains("ATH-Bot/dashboard/dist/index.html"));

        let eocd = &bytes[bytes.len() - 22..];
        assert_eq!(&eocd[..4], &[0x50, 0x4b, 0x05, 0x06]);
        assert_eq!(u16::from_le_bytes([eocd[8], eocd[9]]), 2);
        assert_eq!(u16::from_le_bytes([eocd[10], eocd[11]]), 2);
        let central_offset =
            u32::from_le_bytes([eocd[16], eocd[17], eocd[18], eocd[19]]) as usize;
        assert_eq!(&bytes[central_offset..central_offset + 4], &[0x50, 0x4b, 0x01, 0x02]);
        // Cả local header lẫn central directory đều dùng method 8 (Deflated), không phải STORE.
        assert_eq!(u16::from_le_bytes([bytes[8], bytes[9]]), ZIP_METHOD_DEFLATE);
        assert_eq!(
            u16::from_le_bytes([bytes[central_offset + 10], bytes[central_offset + 11]]),
            ZIP_METHOD_DEFLATE
        );

        // Entry đầu tiên (ath_bot.exe): giải nén fixed-Huffman phải khớp nội dung gốc + CRC/size.
        let crc_stored = u32::from_le_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]);
        let comp_size =
            u32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]) as usize;
        let uncomp_size =
            u32::from_le_bytes([bytes[22], bytes[23], bytes[24], bytes[25]]) as usize;
        let name_len = u16::from_le_bytes([bytes[26], bytes[27]]) as usize;
        let extra_len = u16::from_le_bytes([bytes[28], bytes[29]]) as usize;
        let data_start = 30 + name_len + extra_len;
        let compressed = &bytes[data_start..data_start + comp_size];
        assert!(comp_size < uncomp_size, "dữ liệu lặp phải được nén nhỏ hơn");
        let decoded = inflate_fixed(compressed).unwrap();
        assert_eq!(decoded, b"hello hello hello hello");
        assert_eq!(uncomp_size, decoded.len());
        assert_eq!(crc_stored, crc32(&decoded));
    }

    #[test]
    fn write_sha256sums_hashes_all_staged_files_and_zip() {
        let tmp = TempDir::new("sums");
        let release = tmp.path.join("release");
        let staging = release.join("ATH-Bot");
        write_test_file(&staging.join("ath_bot.exe"), b"hello");
        write_test_file(&staging.join("dashboard/dist/index.html"), b"<html></html>");
        let zip_name = artifact_zip_name("5.0.0");
        write_test_file(&release.join(&zip_name), b"zipbytes");

        let sums_path = write_sha256sums(&release, &staging, &zip_name).unwrap();
        let text = fs::read_to_string(sums_path).unwrap();
        assert!(text.contains(
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824  ATH-Bot/ath_bot.exe\n"
        ));
        assert!(text.contains(&format!(
            "{}  {}\n",
            sha256_hex_bytes(b"zipbytes"),
            zip_name
        )));
        assert!(text.contains("ATH-Bot/dashboard/dist/index.html"));
        for line in text.lines() {
            let (hash, path) = line.split_once("  ").unwrap();
            assert_eq!(hash.len(), 64);
            assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
            assert!(!path.is_empty());
        }
    }

    #[test]
    fn build_info_contains_version_commit_timestamp_and_zip() {
        let info = format_build_info(
            "5.0.0",
            "5558b13",
            "2026-12-20T00:00:00Z",
            "ATH-Bot-v5.0.0-windows-x64.zip",
        );
        assert!(info.contains("version=5.0.0"));
        assert!(info.contains("commit=5558b13"));
        assert!(info.contains("built_at=2026-12-20T00:00:00Z"));
        assert!(info.contains("zip=ATH-Bot-v5.0.0-windows-x64.zip"));
    }

    #[test]
    fn utc_timestamp_formatting_is_correct() {
        assert_eq!(format_utc_timestamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc_timestamp(1_700_000_000), "2023-11-14T22:13:20Z");
    }
}
