//! xtask — tự động hóa đóng gói release ATH Bot (Phase 3.3).
//!
//! Chạy: `cargo run -p xtask -- package`
//! Các bước:
//! 1. `npm --prefix web run build`
//! 2. `cargo build --release -p api -p launcher`
//! 3. Dọn sạch `release/ATH-Bot/` và copy đúng 1 nguồn: `ath_bot.exe`, `ATH-Bot.exe`,
//!    `dashboard/dist/`, `config/`, `.env.example`, `LICENSE` (KHÔNG copy `.env`).
//! 4. Đóng gói `release/ATH-Bot-v5.0.0-windows-x64.zip` (ZIP hợp lệ, root `ATH-Bot/`).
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

const ZIP_LOCAL_SIG: u32 = 0x0403_4b50;
const ZIP_CENTRAL_SIG: u32 = 0x0201_4b50;
const ZIP_EOCD_SIG: u32 = 0x0605_4b50;
const ZIP_FLAG_UTF8: u16 = 0x0800;
const ZIP_DOS_TIME: u16 = 0;
const ZIP_DOS_DATE: u16 = 0x0021; // 1980-01-01
const ZIP_METHOD_STORE: u16 = 0;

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
       package    build web + cargo release, sync dist, staging release/ATH-Bot, zip, SHA256SUMS.txt, BUILD_INFO.txt\n\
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

    println!("[xtask] 1/6 npm --prefix web run build");
    run_npm_build(&root)?;

    println!("[xtask] 2/6 đồng bộ web/dist -> dashboard/dist + crates/api/dashboard/dist + verify hash");
    sync_dev_dashboard_dists(&root)?;

    println!("[xtask] 3/6 cargo build --release -p api -p launcher");
    run_cargo_release_build(&root)?;

    println!("[xtask] 4/6 dọn sạch và staging release/{STAGING_DIR_NAME}");
    let binaries = BuildBinaries::locate(&root)?;
    let staging = stage_release(&root, &release_dir, &binaries)?;

    println!("[xtask] 5/6 đóng gói zip");
    let zip_name = artifact_zip_name(PACKAGE_VERSION);
    let zip_path = release_dir.join(&zip_name);
    create_zip_from_dir(&staging, &zip_path, STAGING_DIR_NAME)?;

    println!("[xtask] 6/6 ghi BUILD_INFO.txt + SHA256SUMS.txt");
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

fn workspace_root() -> Result<PathBuf, String> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| format!("không suy ra workspace root từ {}", manifest_dir.display()))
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
    // không bị kẹt binary cũ (một nguồn staging duy nhất).
    copy_file_checked(&staging.join(RELEASE_API_BIN_NAME), &root.join(RELEASE_API_BIN_NAME))?;
    copy_file_checked(&staging.join(LAUNCHER_BIN_NAME), &root.join(LAUNCHER_BIN_NAME))?;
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
    size: u32,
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
            let (crc, size) = crc32_and_size_of_file(path)?;
            let size_u32 = u32::try_from(size).map_err(|_| {
                format!(
                    "tệp quá lớn cho ZIP32 ({} bytes): {}",
                    size,
                    path.display()
                )
            })?;
            let local_offset = u32::try_from(offset)
                .map_err(|_| format!("offset ZIP vượt 4GB tại {}", path.display()))?;

            let mut header = Vec::with_capacity(30 + name_bytes.len());
            push_u32(&mut header, ZIP_LOCAL_SIG);
            push_u16(&mut header, 20);
            push_u16(&mut header, ZIP_FLAG_UTF8);
            push_u16(&mut header, ZIP_METHOD_STORE);
            push_u16(&mut header, ZIP_DOS_TIME);
            push_u16(&mut header, ZIP_DOS_DATE);
            push_u32(&mut header, crc);
            push_u32(&mut header, size_u32);
            push_u32(&mut header, size_u32);
            push_u16(&mut header, name_len);
            push_u16(&mut header, 0);
            header.extend_from_slice(name_bytes);
            writer
                .write_all(&header)
                .map_err(|e| format!("không ghi được zip header {}: {e}", temp_path.display()))?;
            offset = offset
                .checked_add(header.len() as u64)
                .ok_or_else(|| "offset ZIP tràn".to_string())?;

            let mut input =
                File::open(path).map_err(|e| format!("không mở được {}: {e}", path.display()))?;
            let copied = io::copy(&mut input, &mut writer)
                .map_err(|e| format!("không ghi được {} vào zip: {e}", path.display()))?;
            if copied != size {
                return Err(format!(
                    "kích thước tệp thay đổi trong lúc đóng gói: {}",
                    path.display()
                ));
            }
            offset = offset
                .checked_add(copied)
                .ok_or_else(|| "offset ZIP tràn".to_string())?;

            central.push(ZipCentralEntry {
                name,
                crc32: crc,
                size: size_u32,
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
            push_u16(&mut central_bytes, ZIP_METHOD_STORE);
            push_u16(&mut central_bytes, ZIP_DOS_TIME);
            push_u16(&mut central_bytes, ZIP_DOS_DATE);
            push_u32(&mut central_bytes, entry.crc32);
            push_u32(&mut central_bytes, entry.size);
            push_u32(&mut central_bytes, entry.size);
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

fn crc32_and_size_of_file(path: &Path) -> Result<(u32, u64), String> {
    let mut file =
        File::open(path).map_err(|e| format!("không mở được {}: {e}", path.display()))?;
    let mut crc = 0xFFFF_FFFFu32;
    let mut total: u64 = 0;
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("không đọc được {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        crc = crc32_update(crc, &buf[..n]);
        total += n as u64;
    }
    Ok((!crc, total))
}

#[cfg(test)]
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

    #[test]
    fn create_zip_writes_valid_stored_archive_with_root_folder() {
        let tmp = TempDir::new("zip");
        let src = tmp.path.join("ATH-Bot");
        write_test_file(&src.join("ath_bot.exe"), b"hello");
        write_test_file(&src.join("dashboard/dist/index.html"), b"<html></html>");
        let zip_path = tmp.path.join("out.zip");
        create_zip_from_dir(&src, &zip_path, "ATH-Bot").unwrap();

        let bytes = fs::read(&zip_path).unwrap();
        assert!(bytes.starts_with(&[0x50, 0x4b, 0x03, 0x04]));
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("ATH-Bot/ath_bot.exe"));
        assert!(text.contains("ATH-Bot/dashboard/dist/index.html"));
        assert!(text.contains("hello"));

        let eocd = &bytes[bytes.len() - 22..];
        assert_eq!(&eocd[..4], &[0x50, 0x4b, 0x05, 0x06]);
        assert_eq!(u16::from_le_bytes([eocd[8], eocd[9]]), 2);
        assert_eq!(u16::from_le_bytes([eocd[10], eocd[11]]), 2);

        // Entry đầu tiên (ath_bot.exe): method = store, CRC/size đúng, data ngay sau header.
        assert_eq!(u16::from_le_bytes([bytes[8], bytes[9]]), ZIP_METHOD_STORE);
        assert_eq!(
            u32::from_le_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]),
            crc32(b"hello")
        );
        let name_len = u16::from_le_bytes([bytes[26], bytes[27]]) as usize;
        assert_eq!(&bytes[30 + name_len..30 + name_len + 5], b"hello");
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
