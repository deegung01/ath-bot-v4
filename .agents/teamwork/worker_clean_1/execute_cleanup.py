import os
import shutil
import stat
import glob
import subprocess
import json
import time

ROOT = r"C:\Users\Admin\Documents\local bot trade"

PRESERVE_EXACT = {
    r"argx\data\argx.db",
    r"argx\data\kanban.db",
    r"argx\data\paper-summary.json",
    r"argx\.env",
    r"argx\.env.example",
    r"dist-release\.env",
    r"dist-release\.env.example",
    r"dist-release-clean\.env",
    r"dist-release-clean\.env.example",
    r"argx\config\allowlist.arbitrum.json",
    r"dist-release\config\allowlist.arbitrum.json",
    r"dist-release-clean\config\allowlist.arbitrum.json",
    r"SWEEP_GRID_1D.json",
    r"SWEEP_GRID_1H.json",
    r"kanban_list.json",
    r"Cargo.toml",
    r"Cargo.lock",
    r"engine\Cargo.toml",
    r"api\Cargo.toml",
    r"06_ma_van_hanh\workspace.Cargo.toml",
    r"06_ma_van_hanh\Cargo.lock",
    r"06_ma_van_hanh\engine\Cargo.toml",
    r"06_ma_van_hanh\api\Cargo.toml",
    r"argx\package.json",
    r"argx\package-lock.json",
    r"dashboard\package.json",
    r"dashboard\package-lock.json",
    r"dashboard\tsconfig.json",
    r"dashboard\vite.config.ts",
    r"dashboard\tailwind.config.js",
    r"shell\go.mod",
    r"06_ma_van_hanh\shell\go.mod",
    r"shell\bin\argx-shell.exe",
    r"shell\bin\argx-drive.exe",
    r"verify_from_csv.py",
    r"run_momentum_sweep.sh",
    r"ATH-Bot-Release.zip",
    r"ATH-Bot-Agent-Pack.zip",
    r"agent-pack-upgraded.zip",
    r"dist-release.zip",
    r"dist-release-clean.zip",
    r"ARG-X-v5.1-R3_Local-Design-Plan.pdf",
    r"ARG-X_v5_1-R3_Local-Edition.md",
    r"README_ARG-X_Local.md",
    r"RUNBOOK_CHAY_THAT.md",
    r"README_AGENT.md",
    r"R3_HUONG-DAN-REVIEW.md",
    r"MANIFEST.sha256",
    r"dist-release.manifest.txt",
    r"uniswap_swap_arbitrum.png",
    r"01_bao_cao\_bt_1d_run.log",
    r"01_bao_cao\_bt_1h_run.log",
    r"build\build_pdf.py",
    r"build\render_pdf.js",
    r"build\make_charts.py",
}

PRESERVE_PREFIXES = (
    r"engine\src",
    r"engine\tests",
    r"api\src",
    r"shell\cmd",
    r"shell\internal",
    r"shell\scripts",
    r"argx\src",
    r"argx\scripts",
    r"argx\tests",
    r"argx\dist",
    r"argx\node_modules",
    r"argx\vendor",
    r"argx\.git",
    r"dashboard\src",
    r"dashboard\public",
    r"dashboard\node_modules",
    r"dashboard\dist",
    r"06_ma_van_hanh",
    r"03_ma_de_soi",
    r"04_du_lieu",
    r"02_so_lieu",
    r"01_bao_cao",
    r"05_spec",
    r"07_dashboard",
    r"design-system",
    r"build\p9\fixtures",
    r"build\final",
    r"_backup_old_bot_20261106_202616",
    r".agents",
    r"target",
)

def is_whitelisted(rel_path):
    rel_norm = os.path.normpath(rel_path)
    if rel_norm in PRESERVE_EXACT:
        return True, f"Exact match in PRESERVE_EXACT: {rel_norm}"
    for prefix in PRESERVE_PREFIXES:
        if rel_norm == prefix or rel_norm.startswith(prefix + os.sep):
            return True, f"Prefix match in PRESERVE_PREFIXES: {prefix}"
    base = os.path.basename(rel_norm)
    if base.startswith(".env.bak."):
        return True, f"Env backup match: {base}"
    if base.startswith("PROMPT_") and base.endswith(".md"):
        return True, f"Prompt markdown match: {base}"
    return False, "Not whitelisted"

def handle_remove_readonly(func, path, exc):
    excvalue = exc[1]
    if func in (os.rmdir, os.remove, os.unlink) and excvalue.errno == 13: # EACCES
        os.chmod(path, stat.S_IRWXU | stat.S_IRWXG | stat.S_IRWXO)
        func(path)
    else:
        raise

def measure_item(target_path, is_dir):
    if not os.path.exists(target_path):
        return 0, 0
    if not is_dir:
        return 1, os.path.getsize(target_path)
    fc = 0
    tb = 0
    for r, _, files in os.walk(target_path):
        for f in files:
            fp = os.path.join(r, f)
            fc += 1
            try:
                tb += os.path.getsize(fp)
            except OSError:
                pass
    return fc, tb

def scan_candidate_targets():
    candidates = {}
    build_dir = os.path.join(ROOT, "build")
    p9_dir = os.path.join(build_dir, "p9")

    # 1. Python bytecode caches (__pycache__ dirs under build/)
    cat1_dirs = []
    for r, dirs, files in os.walk(build_dir):
        if os.path.basename(r) == "__pycache__":
            cat1_dirs.append(r)
    candidates["cat1_python_cache"] = {
        "title": "Python Bytecode Caches (12 __pycache__ dirs under build/)",
        "dirs": sorted(list(set(cat1_dirs))),
        "files": [],
        "action": "delete"
    }

    # 2. Abandoned dependencies: build/probe/node_modules/
    probe_nm = os.path.join(build_dir, "probe", "node_modules")
    candidates["cat2_probe_node_modules"] = {
        "title": "build/probe/node_modules/ (abandoned probe dependencies)",
        "dirs": [probe_nm] if os.path.exists(probe_nm) else [],
        "files": [],
        "action": "delete"
    }

    # 3. All 27 build/p9/_backup_* directories
    p9_backups = []
    if os.path.exists(p9_dir):
        for d in os.listdir(p9_dir):
            if d.startswith("_backup_") and os.path.isdir(os.path.join(p9_dir, d)):
                p9_backups.append(os.path.join(p9_dir, d))
    candidates["cat3_p9_backups"] = {
        "title": "build/p9/_backup_* (all 27 legacy agent backup directories)",
        "dirs": sorted(p9_backups),
        "files": [],
        "action": "delete"
    }

    # 4. Duplicate unzipped packs in build/p9/
    cat4_dirs = []
    cat4_files = []
    for item in ["agent-pack", "argon_pack_v2", "argon_round2"]:
        p = os.path.join(p9_dir, item)
        if os.path.exists(p) and os.path.isdir(p):
            cat4_dirs.append(p)
    p_zip = os.path.join(p9_dir, "agent-pack.zip")
    if os.path.exists(p_zip):
        cat4_files.append(p_zip)
    candidates["cat4_duplicate_packs"] = {
        "title": "build/p9 duplicate unzipped agent packs & zip",
        "dirs": sorted(cat4_dirs),
        "files": sorted(cat4_files),
        "action": "delete"
    }

    # 5. Dead phase folders: build/p4/..p8/, build/p6_temp/
    cat5_dirs = []
    for item in ["p4", "p5", "p6", "p6_temp", "p7", "p8"]:
        p = os.path.join(build_dir, item)
        if os.path.exists(p) and os.path.isdir(p):
            cat5_dirs.append(p)
    candidates["cat5_dead_phases"] = {
        "title": "Dead phase folders (build/p4..p8, p6_temp)",
        "dirs": sorted(cat5_dirs),
        "files": [],
        "action": "delete"
    }

    # 6. Dead review folders: build/review_p4/..review_p9/
    cat6_dirs = []
    for d in os.listdir(build_dir):
        if d.startswith("review_p") and os.path.isdir(os.path.join(build_dir, d)):
            cat6_dirs.append(os.path.join(build_dir, d))
    candidates["cat6_dead_reviews"] = {
        "title": "Dead review folders (build/review_p4..review_p9)",
        "dirs": sorted(cat6_dirs),
        "files": [],
        "action": "delete"
    }

    # 7. Temporary local python libraries: build/pylibs/
    pylibs = os.path.join(build_dir, "pylibs")
    candidates["cat7_pylibs"] = {
        "title": "Temporary local python libraries (build/pylibs/)",
        "dirs": [pylibs] if os.path.exists(pylibs) else [],
        "files": [],
        "action": "delete"
    }

    # 8. Legacy agent notes & logs in build/p9/
    cat8_files = []
    if os.path.exists(p9_dir):
        for f in os.listdir(p9_dir):
            fp = os.path.join(p9_dir, f)
            if os.path.isfile(fp):
                if (f.startswith("EYE_") and f.endswith(".md")) or \
                   (f.startswith("_EYE_") and f.endswith(".log")) or \
                   (f.startswith("notes_") and f.endswith(".md")) or \
                   (f.startswith("BRIEF_") and f.endswith(".md")) or \
                   f in ("rust.txt", "ts.txt", "diff.txt"):
                    cat8_files.append(fp)
    candidates["cat8_legacy_notes"] = {
        "title": "Legacy agent notes/logs/briefs in build/p9 (EYE_*.md, _EYE_*.log, notes_*.md, BRIEF_*.md, rust.txt, ts.txt, diff.txt)",
        "dirs": [],
        "files": sorted(cat8_files),
        "action": "delete"
    }

    # 9. Root scratch output: off
    off_p = os.path.join(ROOT, "off")
    candidates["cat9_root_off"] = {
        "title": "Root scratch output dump (off)",
        "dirs": [],
        "files": [off_p] if os.path.exists(off_p) else [],
        "action": "delete"
    }

    # 10. Stale root backup zips: dist-release*.zip.bak.20261101_165422
    cat10_files = []
    for f in os.listdir(ROOT):
        if f.startswith("dist-release") and ".bak.20261101_165422" in f:
            cat10_files.append(os.path.join(ROOT, f))
    candidates["cat10_stale_zips"] = {
        "title": "Stale root backup zips (dist-release*.zip.bak.20261101_165422)",
        "dirs": [],
        "files": sorted(cat10_files),
        "action": "delete"
    }

    # 11. Obsolete shell clutter & bin logs
    shell_dir = os.path.join(ROOT, "shell")
    cat11_files = []
    if os.path.exists(shell_dir):
        for f in os.listdir(shell_dir):
            if f.startswith("g8b."):
                cat11_files.append(os.path.join(shell_dir, f))
    shell_bin = os.path.join(shell_dir, "bin")
    if os.path.exists(shell_bin):
        for f in os.listdir(shell_bin):
            fp = os.path.join(shell_bin, f)
            if os.path.isfile(fp):
                if f.startswith("run2.") or f in ("shell.err", "shell.out", "argx-shell8b.exe"):
                    cat11_files.append(fp)
    shell_logs = os.path.join(shell_bin, "logs")
    if os.path.exists(shell_logs):
        for f in os.listdir(shell_logs):
            cat11_files.append(os.path.join(shell_logs, f))
    candidates["cat11_shell_clutter"] = {
        "title": "Obsolete shell clutter (shell/g8b.*, shell/bin/run2.*, shell/bin/shell.*, argx-shell8b.exe, shell/bin/logs/*)",
        "dirs": [],
        "files": sorted(cat11_files),
        "action": "delete"
    }

    # 12. Stale build logs & release logs
    cat12_files = []
    for f in [os.path.join(ROOT, "argx", "build_gate.log"), os.path.join(ROOT, "argx", "build_tsc.log")]:
        if os.path.exists(f):
            cat12_files.append(f)
    dr_logs = os.path.join(ROOT, "dist-release", "logs")
    if os.path.exists(dr_logs):
        for f in os.listdir(dr_logs):
            if f.endswith(".log"):
                cat12_files.append(os.path.join(dr_logs, f))
    candidates["cat12_build_logs"] = {
        "title": "Stale build logs (argx/build_gate.log, argx/build_tsc.log, dist-release/logs/*.log)",
        "dirs": [],
        "files": sorted(cat12_files),
        "action": "delete"
    }

    # 13. Operational runtime logs to truncate
    cat13_files = []
    for f in ["dashboard.log", "paper.log"]:
        fp = os.path.join(ROOT, "argx", "data", "logs", f)
        if os.path.exists(fp):
            cat13_files.append(fp)
    candidates["cat13_runtime_logs"] = {
        "title": "Operational runtime logs to truncate (argx/data/logs/dashboard.log, paper.log)",
        "dirs": [],
        "files": sorted(cat13_files),
        "action": "truncate"
    }

    return candidates

def execute_cleanup():
    print("=" * 80)
    print("EXECUTING TARGETED DEBRIS CLEANUP")
    print(f"Timestamp: {time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())}")
    print("=" * 80)

    candidates = scan_candidate_targets()

    # Pre-execution safety check: verify ZERO whitelist conflicts
    print("STEP 1: Performing Pre-Execution Whitelist Guard Verification...")
    for cat_key, cat_data in candidates.items():
        for d in cat_data["dirs"]:
            rel = os.path.relpath(d, ROOT)
            is_wl, reason = is_whitelisted(rel)
            if is_wl:
                raise RuntimeError(f"FATAL: Attempted deletion of whitelisted directory: {rel} ({reason})")
        for f in cat_data["files"]:
            rel = os.path.relpath(f, ROOT)
            is_wl, reason = is_whitelisted(rel)
            if is_wl:
                raise RuntimeError(f"FATAL: Attempted deletion of whitelisted file: {rel} ({reason})")
    print("  -> Pre-execution whitelist guard PASSED. 0 violations. Safe to execute.\n")

    # Execution phase
    print("STEP 2: Executing Safe Deletions & Truncations...")
    results = {}
    total_files_removed = 0
    total_bytes_reclaimed = 0

    for cat_key, cat_data in candidates.items():
        title = cat_data["title"]
        action = cat_data["action"]
        dirs = cat_data["dirs"]
        files = cat_data["files"]

        print(f"[*] Processing: {title} (Action: {action})")
        cat_file_count = 0
        cat_byte_count = 0
        deleted_items = []

        if action == "delete":
            # First delete explicit files
            for f in files:
                if os.path.exists(f):
                    rel = os.path.relpath(f, ROOT)
                    sz = os.path.getsize(f)
                    try:
                        os.chmod(f, stat.S_IWRITE)
                        os.remove(f)
                        cat_file_count += 1
                        cat_byte_count += sz
                        deleted_items.append(rel)
                    except Exception as e:
                        print(f"    ERROR deleting file {rel}: {e}")

            # Then delete directories
            for d in dirs:
                if os.path.exists(d):
                    rel = os.path.relpath(d, ROOT)
                    fc, sz = measure_item(d, is_dir=True)
                    try:
                        shutil.rmtree(d, onerror=handle_remove_readonly)
                        cat_file_count += fc
                        cat_byte_count += sz
                        deleted_items.append(rel)
                    except Exception as e:
                        print(f"    ERROR deleting directory {rel}: {e}")

        elif action == "truncate":
            for f in files:
                if os.path.exists(f):
                    rel = os.path.relpath(f, ROOT)
                    sz = os.path.getsize(f)
                    try:
                        # Truncate file to 0 bytes
                        with open(f, "w", encoding="utf-8") as tf:
                            tf.truncate(0)
                        new_sz = os.path.getsize(f)
                        cat_byte_count += (sz - new_sz)
                        deleted_items.append(f"{rel} (truncated from {sz:,} bytes to {new_sz} bytes)")
                    except Exception as e:
                        print(f"    ERROR truncating file {rel}: {e}")

        print(f"    -> Done: {cat_file_count:,} files removed/truncated, {cat_byte_count:,} bytes ({cat_byte_count / (1024*1024):.2f} MB) reclaimed.")
        total_files_removed += cat_file_count
        total_bytes_reclaimed += cat_byte_count
        results[cat_key] = {
            "title": title,
            "action": action,
            "files_removed": cat_file_count,
            "bytes_reclaimed": cat_byte_count,
            "items": deleted_items
        }

    print("\n" + "=" * 80)
    print("CLEANUP SUMMARY:")
    print(f"Total Files Removed: {total_files_removed:,}")
    print(f"Total Bytes Reclaimed: {total_bytes_reclaimed:,} bytes ({total_bytes_reclaimed / (1024*1024):.2f} MB)")
    print("=" * 80)

    # Save detailed deletion log
    log_path = os.path.join(ROOT, ".agents", "teamwork", "worker_clean_1", "cleanup_manifest.json")
    with open(log_path, "w", encoding="utf-8") as jf:
        json.dump({
            "timestamp": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "total_files_removed": total_files_removed,
            "total_bytes_reclaimed": total_bytes_reclaimed,
            "categories": results
        }, jf, indent=2)
    print(f"Cleanup manifest written to: {log_path}")

    return total_files_removed, total_bytes_reclaimed

if __name__ == "__main__":
    execute_cleanup()
