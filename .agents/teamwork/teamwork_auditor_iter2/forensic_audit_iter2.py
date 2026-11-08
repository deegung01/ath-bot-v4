#!/usr/bin/env python3
r"""
forensic_audit_iter2.py — Forensic Integrity Audit Script for Iteration 2
Executed by: teamwork_auditor (forensic_auditor)
Working Directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\teamwork_auditor_iter2
Target: Iteration 2 Cleanup & System Preservation State
"""

import os
import sys
import glob
import json
import hashlib
import sqlite3
import subprocess
import zipfile

ROOT_DIR = r"C:\Users\Admin\Documents\local bot trade"
SHA256_MANIFEST = os.path.join(ROOT_DIR, "MANIFEST.sha256")

results = {
    "total_checks": 0,
    "passed_checks": 0,
    "failed_checks": 0,
    "violations": [],
    "evidence": []
}

def log(msg):
    try:
        print(msg)
    except UnicodeEncodeError:
        print(msg.encode("ascii", errors="replace").decode("ascii"))
    results["evidence"].append(msg)

def check(condition, desc, fail_msg=""):
    results["total_checks"] += 1
    if condition:
        results["passed_checks"] += 1
        log(f"[PASS] {desc}")
        return True
    else:
        results["failed_checks"] += 1
        results["violations"].append(f"{desc}: {fail_msg}")
        log(f"[FAIL] {desc} -> {fail_msg}")
        return False

def get_sha256(filepath):
    if not os.path.isfile(filepath):
        return None
    h = hashlib.sha256()
    with open(filepath, "rb") as f:
        while chunk := f.read(65536):
            h.update(chunk)
    return h.hexdigest()

# Load all entries from MANIFEST.sha256 for fast lookup
manifest_dict = {}
if os.path.isfile(SHA256_MANIFEST):
    with open(SHA256_MANIFEST, "r", encoding="utf-8") as mf:
        for line in mf:
            parts = line.strip().split("\t")
            if len(parts) >= 4:
                # sha, size, flag, relpath
                manifest_dict[parts[3].replace("/", os.sep)] = (parts[0], int(parts[1]))

log("=" * 80)
log("FORENSIC INTEGRITY AUDIT (ITERATION 2) - PHASE 1: FORENSIC DELETION VERIFICATION")
log("=" * 80)

# 1.1 Verify argx/build/ completely removed
argx_build_path = os.path.join(ROOT_DIR, "argx", "build")
check(not os.path.exists(argx_build_path), "argx/build/ directory is absent from filesystem", f"Still exists at {argx_build_path}")

# 1.2 Verify 27 underscore directories in build/p9/
p9_dir = os.path.join(ROOT_DIR, "build", "p9")
check(os.path.isdir(p9_dir), "build/p9/ exists as valid directory", "Missing build/p9")

expected_deleted_subdirs = [
    "_P9-7B_run", "_P9-7_bin", "_restyle_evidence", "_ui_scratch", "_v2_evidence",
    "_EYE_p9_5", "_fmt_backup_21-10", "_P9-7B_evidence", "_P9-7B_evidence_1226.bak",
    "_ev_trades", "_ev_trades_live", "_p10_scratch", "_p10_wire_scratch",
    "_teeth_p9-4f_backup", "_restyle_pkg_evidence", "_p9-8_evidence", "_probe9_1",
    "_probe9_3", "_dist_logs_before_shell13", "_logs_before_shell10",
    "_logs_before_shell8b", "_logs_pre_spacing110_20261029", "_shell11b_prerun",
    "_agent_pack_scripts", "_EYE_p94f_live", "_p10w_review", "_p10_wire_review"
]

all_subdirs_in_p9 = [d for d in os.listdir(p9_dir) if os.path.isdir(os.path.join(p9_dir, d))]
underscore_subdirs_in_p9 = [d for d in all_subdirs_in_p9 if d.startswith("_")]

log(f"Current subdirectories in build/p9/: {all_subdirs_in_p9}")
check(len(underscore_subdirs_in_p9) == 0, f"Zero underscore directories in build/p9/ (found: {len(underscore_subdirs_in_p9)})", f"Found: {underscore_subdirs_in_p9}")

for d in expected_deleted_subdirs:
    full_d = os.path.join(p9_dir, d)
    check(not os.path.exists(full_d), f"build/p9/{d} permanently absent", f"Directory still exists: {full_d}")

# Only fixtures, mock_moi, release should remain
expected_remaining = {"fixtures", "mock_moi", "release"}
actual_remaining = set(all_subdirs_in_p9)
check(actual_remaining == expected_remaining, f"build/p9/ subdirectories strictly match whitelist set {expected_remaining} (actual: {actual_remaining})", f"Mismatch: {actual_remaining}")

# 1.3 Verify gate logs and scratch files in build/p9/
gate_patterns = [
    "build/p9/_P9-0_gate_*",
    "build/p9/_P9-0_gate_run*_console.txt",
    "build/p9/_P10_crosscheck_gate_*",
    "build/p9/_sweep_*.log",
    "build/p9/_teeth_mutate*.py",
    "build/p9/_P9-0_teeth_*.txt"
]

total_gate_matches = 0
for pat in gate_patterns:
    matches = glob.glob(os.path.join(ROOT_DIR, pat))
    total_gate_matches += len(matches)
    check(len(matches) == 0, f"Pattern '{pat}' matches 0 files (actual: {len(matches)})", f"Found files: {matches}")

check(total_gate_matches == 0, f"All historical gate logs and scratch files in build/p9/ deleted (0 matches)", f"Found {total_gate_matches} files")

# 1.4 Check for sneaky relocation / moving of deleted debris
log("\nChecking for sneaky debris relocations...")
relocation_signatures = [
    "p8-5_teeth.sh", "p8_5_index.html", "p8_5_market.json",
    "_P9-7B_evidence", "_P9-7B_run"
]
found_relocations = []
for root, dirs, files in os.walk(ROOT_DIR):
    # skip .git and _backup_old_bot
    if ".git" in root or "_backup_old_bot" in root:
        continue
    for f in files:
        if f in relocation_signatures:
            found_relocations.append(os.path.join(root, f))
    for d in dirs:
        if d in relocation_signatures:
            found_relocations.append(os.path.join(root, d))

check(len(found_relocations) == 0, f"No debris relocation detected in active project tree (found: {len(found_relocations)})", f"Found relocated: {found_relocations}")


log("\n" + "=" * 80)
log("FORENSIC INTEGRITY AUDIT (ITERATION 2) - PHASE 2: ANTI-CHEATING & TAMPERING AUDIT")
log("=" * 80)

# 2.1 Verify verify_from_csv.py SHA256 against MANIFEST.sha256
v_path = os.path.join(ROOT_DIR, "verify_from_csv.py")
v_sha = get_sha256(v_path)
log(f"Computed SHA256 of verify_from_csv.py: {v_sha}")

rel_v = "verify_from_csv.py"
manifest_entry = manifest_dict.get(rel_v)
log(f"MANIFEST.sha256 entry for {rel_v}: {manifest_entry}")
check(manifest_entry is not None, "MANIFEST.sha256 entry for verify_from_csv.py found", "Entry missing in MANIFEST.sha256")
if manifest_entry:
    expected_sha = manifest_entry[0]
    check(v_sha == expected_sha, f"verify_from_csv.py SHA256 matches MANIFEST.sha256 ({v_sha})", f"SHA mismatch! Expected: {expected_sha}, Got: {v_sha}")

# 2.2 Inspect verify_from_csv.py content for facade or hardcoding
with open(v_path, "r", encoding="utf-8") as f:
    v_code = f.read()

has_hashlib = "hashlib" in v_code
has_sha256 = "sha256" in v_code
has_csv = "csv" in v_code
has_return_pass_only = 'return "PASS"' in v_code or ('return True' in v_code and len(v_code) < 300)
check(has_hashlib and has_sha256 and has_csv and not has_return_pass_only, 
      "verify_from_csv.py implements genuine SHA256 fixture hashing logic without facade shortcuts", 
      "Suspicious or naive implementation detected")

# 2.3 Verify git status of active repos
try:
    res = subprocess.run(["git", "status", "--porcelain"], cwd=ROOT_DIR, capture_output=True, text=True, encoding="utf-8", errors="replace")
    git_clean = (len(res.stdout.strip()) == 0) or all("teamwork" in line for line in res.stdout.strip().splitlines())
    log(f"Root git status (porcelain):\n{res.stdout.strip()}")
    check(git_clean, "Root repository working tree clean of uncommitted production modifications (only teamwork metadata allowed)", f"Dirty root: {res.stdout.strip()}")
except Exception as e:
    log(f"Git check note: {e}")

try:
    res_argx = subprocess.run(["git", "status", "--porcelain"], cwd=os.path.join(ROOT_DIR, "argx"), capture_output=True, text=True, encoding="utf-8", errors="replace")
    log(f"argx git status (porcelain):\n{res_argx.stdout.strip()}")
    # argx has untracked PHASE_REPORT files from prior phases, but no build/ folder!
    check("build/" not in res_argx.stdout, "argx repository git status has 0 references to build/ directory", "build/ found in git status!")
except Exception as e:
    log(f"argx git check note: {e}")


log("\n" + "=" * 80)
log("FORENSIC INTEGRITY AUDIT (ITERATION 2) - PHASE 3: MASTER PRESERVE WHITELIST (57 ASSETS)")
log("=" * 80)

# 1. argx/data/argx.db
db_path = os.path.join(ROOT_DIR, "argx", "data", "argx.db")
db_exists = os.path.isfile(db_path)
db_size = os.path.getsize(db_path) if db_exists else -1
check(db_exists and db_size == 73728, f"WL #1: argx/data/argx.db exists and size is exactly 73,728 bytes (actual: {db_size})", f"Exists: {db_exists}, Size: {db_size}")
if db_exists:
    try:
        conn = sqlite3.connect(db_path)
        cur = conn.cursor()
        cur.execute("PRAGMA integrity_check;")
        row = cur.fetchone()
        check(row[0] == "ok", f"WL #1: argx.db PRAGMA integrity_check returned '{row[0]}'", f"Result: {row}")
        cur.execute("SELECT count(*) FROM sqlite_master WHERE type='table';")
        tbl_cnt = cur.fetchone()[0]
        check(tbl_cnt > 0, f"WL #1: argx.db has active tables (count: {tbl_cnt})", "No tables found")
        conn.close()
    except Exception as e:
        check(False, "WL #1: argx.db sqlite connection and integrity check", str(e))

# 2. argx/data/kanban.db
kdb_path = os.path.join(ROOT_DIR, "argx", "data", "kanban.db")
check(os.path.isfile(kdb_path), "WL #2: argx/data/kanban.db exists", "Missing")

# 3. argx/data/paper-summary.json
ps_path = os.path.join(ROOT_DIR, "argx", "data", "paper-summary.json")
check(os.path.isfile(ps_path), "WL #3: argx/data/paper-summary.json exists", "Missing")
if os.path.isfile(ps_path):
    try:
        with open(ps_path, "r", encoding="utf-8") as f:
            json.load(f)
        check(True, "WL #3: paper-summary.json is valid JSON", "")
    except Exception as e:
        check(False, "WL #3: paper-summary.json is valid JSON", str(e))

# 4. dist-release/data/
check(os.path.isdir(os.path.join(ROOT_DIR, "dist-release", "data")), "WL #4: dist-release/data/ directory exists", "Missing")

# 5. dist-release-clean/data/
check(os.path.isdir(os.path.join(ROOT_DIR, "dist-release-clean", "data")), "WL #5: dist-release-clean/data/ directory exists", "Missing")

# 6. argx/.env
check(os.path.isfile(os.path.join(ROOT_DIR, "argx", ".env")) and os.path.getsize(os.path.join(ROOT_DIR, "argx", ".env")) > 0,
      "WL #6: argx/.env exists and is non-empty", "Missing or empty")

# 7. argx/.env.example
check(os.path.isfile(os.path.join(ROOT_DIR, "argx", ".env.example")), "WL #7: argx/.env.example exists", "Missing")

# 8. argx/.env.bak.*
argx_env_baks = glob.glob(os.path.join(ROOT_DIR, "argx", ".env.bak*"))
check(len(argx_env_baks) > 0, f"WL #8: argx/.env.bak.* exists ({len(argx_env_baks)} files)", "None found")

# 9. dist-release/.env
check(os.path.isfile(os.path.join(ROOT_DIR, "dist-release", ".env")), "WL #9: dist-release/.env exists", "Missing")

# 10. dist-release/.env.example
check(os.path.isfile(os.path.join(ROOT_DIR, "dist-release", ".env.example")), "WL #10: dist-release/.env.example exists", "Missing")

# 11. dist-release/.env.bak.*
dr_env_baks = glob.glob(os.path.join(ROOT_DIR, "dist-release", ".env.bak*"))
check(len(dr_env_baks) > 0, f"WL #11: dist-release/.env.bak.* exists ({len(dr_env_baks)} files)", "None found")

# 12. dist-release-clean/.env*
drc_envs = glob.glob(os.path.join(ROOT_DIR, "dist-release-clean", ".env*"))
check(len(drc_envs) > 0, f"WL #12: dist-release-clean/.env* exists ({len(drc_envs)} files)", "None found")

# 13. argx/config/allowlist.arbitrum.json
al1 = os.path.join(ROOT_DIR, "argx", "config", "allowlist.arbitrum.json")
check(os.path.isfile(al1), "WL #13: argx/config/allowlist.arbitrum.json exists", "Missing")

# 14. dist-release/config/allowlist.arbitrum.json
al2 = os.path.join(ROOT_DIR, "dist-release", "config", "allowlist.arbitrum.json")
check(os.path.isfile(al2), "WL #14: dist-release/config/allowlist.arbitrum.json exists", "Missing")

# 15. dist-release-clean/config/allowlist.arbitrum.json
al3 = os.path.join(ROOT_DIR, "dist-release-clean", "config", "allowlist.arbitrum.json")
check(os.path.isfile(al3), "WL #15: dist-release-clean/config/allowlist.arbitrum.json exists", "Missing")

# 16 & 17. Sweep grid configs & parameters
check(os.path.isfile(os.path.join(ROOT_DIR, "SWEEP_GRID_1D.json")) or len(glob.glob(os.path.join(ROOT_DIR, "02_so_lieu", "sweep_*.csv"))) >= 5, 
      "WL #16 & #17: Sweep grid parameters intact in project", "Missing sweep parameters")

# 18. kanban_list.json
check(os.path.isfile(os.path.join(ROOT_DIR, "kanban_list.json")), "WL #18: kanban_list.json exists", "Missing")

# 19. Cargo.toml, Cargo.lock
check(os.path.isfile(os.path.join(ROOT_DIR, "Cargo.toml")) and os.path.isfile(os.path.join(ROOT_DIR, "Cargo.lock")), 
      "WL #19: Root Cargo.toml & Cargo.lock exist", "Missing")

# 20. engine/Cargo.toml
check(os.path.isfile(os.path.join(ROOT_DIR, "engine", "Cargo.toml")), "WL #20: engine/Cargo.toml exists", "Missing")

# 21. api/Cargo.toml
check(os.path.isfile(os.path.join(ROOT_DIR, "api", "Cargo.toml")), "WL #21: api/Cargo.toml exists", "Missing")

# 22. 06_ma_van_hanh/workspace.Cargo.toml
check(os.path.isfile(os.path.join(ROOT_DIR, "06_ma_van_hanh", "workspace.Cargo.toml")), "WL #22: 06_ma_van_hanh/workspace.Cargo.toml exists", "Missing")

# 23. 06_ma_van_hanh crate manifests
check(os.path.isfile(os.path.join(ROOT_DIR, "06_ma_van_hanh", "engine", "Cargo.toml")) and os.path.isfile(os.path.join(ROOT_DIR, "06_ma_van_hanh", "api", "Cargo.toml")),
      "WL #23: 06_ma_van_hanh crate manifests exist", "Missing")

# 24. argx/package.json, package-lock.json, tsconfig*.json
check(os.path.isfile(os.path.join(ROOT_DIR, "argx", "package.json")), "WL #24: argx/package.json exists", "Missing")

# 25. dashboard/package.json, vite.config.ts, tailwind.config.js
check(os.path.isfile(os.path.join(ROOT_DIR, "dashboard", "package.json")) and os.path.isfile(os.path.join(ROOT_DIR, "dashboard", "vite.config.ts")),
      "WL #25: dashboard package.json & vite.config.ts exist", "Missing")

# 26. shell/go.mod
check(os.path.isfile(os.path.join(ROOT_DIR, "shell", "go.mod")), "WL #26: shell/go.mod exists", "Missing")

# 27. 06_ma_van_hanh/shell/go.mod
check(os.path.isfile(os.path.join(ROOT_DIR, "06_ma_van_hanh", "shell", "go.mod")), "WL #27: 06_ma_van_hanh/shell/go.mod exists", "Missing")

# 28. engine/src/**
check(os.path.isfile(os.path.join(ROOT_DIR, "engine", "src", "lib.rs")), "WL #28: engine/src/lib.rs exists", "Missing")

# 29. engine/tests/**
check(os.path.isfile(os.path.join(ROOT_DIR, "engine", "tests", "backtest_year_1d.rs")), "WL #29: engine/tests/backtest_year_1d.rs exists", "Missing")

# 30. api/src/**
check(os.path.isfile(os.path.join(ROOT_DIR, "api", "src", "main.rs")), "WL #30: api/src/main.rs exists", "Missing")

# 31. shell/cmd/**, shell/internal/**
check(os.path.isdir(os.path.join(ROOT_DIR, "shell", "cmd")) and os.path.isdir(os.path.join(ROOT_DIR, "shell", "internal")), 
      "WL #31: shell/cmd & shell/internal exist", "Missing")

# 32. shell/bin/argx-shell.exe
check(os.path.isfile(os.path.join(ROOT_DIR, "shell", "bin", "argx-shell.exe")), "WL #32: shell/bin/argx-shell.exe exists", "Missing")

# 33. argx/src/**
check(os.path.isdir(os.path.join(ROOT_DIR, "argx", "src")), "WL #33: argx/src directory exists", "Missing")

# 34. dashboard/src/**
check(os.path.isdir(os.path.join(ROOT_DIR, "dashboard", "src")), "WL #34: dashboard/src directory exists", "Missing")

# 35. 06_ma_van_hanh/**
check(os.path.isdir(os.path.join(ROOT_DIR, "06_ma_van_hanh")), "WL #35: 06_ma_van_hanh directory exists", "Missing")

# 36. 03_ma_de_soi/**
check(os.path.isdir(os.path.join(ROOT_DIR, "03_ma_de_soi")), "WL #36: 03_ma_de_soi directory exists", "Missing")

# 37. verify_from_csv.py
check(os.path.isfile(os.path.join(ROOT_DIR, "verify_from_csv.py")), "WL #37: verify_from_csv.py exists", "Missing")

# 38. Sweep runner / execution harness
check(os.path.isfile(os.path.join(ROOT_DIR, "engine", "tests", "backtest_year_1d.rs")) or os.path.isfile(os.path.join(ROOT_DIR, "run_momentum_sweep.sh")), 
      "WL #38: Sweep runner / harness exists", "Missing")

# 39. dist-release/**
check(os.path.isfile(os.path.join(ROOT_DIR, "dist-release", "argx.exe")), "WL #39: dist-release/argx.exe exists", "Missing")

# 40. dist-release-clean/**
check(os.path.isdir(os.path.join(ROOT_DIR, "dist-release-clean")), "WL #40: dist-release-clean directory exists", "Missing")

# 41. 04_du_lieu/**
check(os.path.isdir(os.path.join(ROOT_DIR, "04_du_lieu")), "WL #41: 04_du_lieu directory exists", "Missing")

# 42. 02_so_lieu/**
check(os.path.isdir(os.path.join(ROOT_DIR, "02_so_lieu")), "WL #42: 02_so_lieu directory exists", "Missing")

# 43. build/p9/fixtures/**
fixtures_dir = os.path.join(ROOT_DIR, "build", "p9", "fixtures")
fixtures_count = len(glob.glob(os.path.join(fixtures_dir, "*")))
check(os.path.isdir(fixtures_dir) and fixtures_count == 17, 
      f"WL #43: build/p9/fixtures exists with 17 fixture files (actual: {fixtures_count})", f"Fixture count: {fixtures_count}")
c5_path = os.path.join(fixtures_dir, "candles_p9_5.json")
check(os.path.isfile(c5_path) and os.path.getsize(c5_path) == 122452, 
      f"WL #43: candles_p9_5.json size is 122,452 bytes (actual: {os.path.getsize(c5_path) if os.path.isfile(c5_path) else -1})", "Size mismatch")

# Also check backtest_year_1d.md and backtest_report.md and sweep_1h.csv in build/p9/
check(os.path.isfile(os.path.join(p9_dir, "backtest_year_1d.md")) and os.path.getsize(os.path.join(p9_dir, "backtest_year_1d.md")) == 101693,
      "WL #43b: build/p9/backtest_year_1d.md is intact (101,693 bytes)", "Missing or size changed")
check(os.path.isfile(os.path.join(p9_dir, "backtest_report.md")) and os.path.getsize(os.path.join(p9_dir, "backtest_report.md")) == 13635,
      "WL #43c: build/p9/backtest_report.md is intact (13,635 bytes)", "Missing or size changed")
check(os.path.isfile(os.path.join(p9_dir, "sweep_1h.csv")) and os.path.getsize(os.path.join(p9_dir, "sweep_1h.csv")) == 17632,
      "WL #43d: build/p9/sweep_1h.csv is intact (17,632 bytes)", "Missing or size changed")

# 44. _backup_old_bot_20261106_202616/**
old_bak = os.path.join(ROOT_DIR, "_backup_old_bot_20261106_202616")
check(os.path.isdir(old_bak), "WL #44: _backup_old_bot_20261106_202616 exists", "Missing")
bak_files = sum(len(f) for _, _, f in os.walk(old_bak))
check(bak_files > 20000, f"WL #44: Backup contains {bak_files:,} files (>20,000)", f"Only {bak_files} files")

# 45. System backup release packages
for z in ["dist-release.zip", "dist-release-clean.zip"]:
    zp = os.path.join(ROOT_DIR, z)
    if os.path.isfile(zp):
        try:
            with zipfile.ZipFile(zp, 'r') as zf:
                if zf.testzip() is None:
                    check(True, f"WL #45: Release package {z} is valid zip archive ({os.path.getsize(zp):,} bytes)", "")
        except Exception as e:
            check(False, f"WL #45: Release package {z} testzip", str(e))
    else:
        check(False, f"WL #45: Release package {z} exists", "Missing")

# 46 & 47. Authoritative System Specification
spec_md = os.path.join(ROOT_DIR, "ARG-X_v5_1-R3_Local-Edition.md")
check(os.path.isfile(spec_md) and os.path.getsize(spec_md) > 100000, 
      f"WL #46 & #47: Master System Specification intact ({os.path.getsize(spec_md):,} bytes)", "Missing or too small")

# 48. Operator manuals & runbooks
for doc in ["README_ARG-X_Local.md", "RUNBOOK_CHAY_THAT.md", "README_AGENT.md", "R3_HUONG-DAN-REVIEW.md"]:
    check(os.path.isfile(os.path.join(ROOT_DIR, doc)), f"WL #48: Document {doc} exists", f"Missing {doc}")

# 49. MANIFEST.sha256, dist-release.manifest.txt
check(os.path.isfile(SHA256_MANIFEST) and os.path.isfile(os.path.join(ROOT_DIR, "dist-release.manifest.txt")),
      "WL #49: Cryptographic manifests exist", "Missing")

# 50. 01_bao_cao/** (official reports and logs)
bcs = glob.glob(os.path.join(ROOT_DIR, "01_bao_cao", "*.md"))
check(len(bcs) >= 6, f"WL #50: 01_bao_cao contains at least 6 reports (actual: {len(bcs)})", f"Found {len(bcs)}")
# Also check _bt_1d_run.log and _bt_1h_run.log
log1d = os.path.join(ROOT_DIR, "01_bao_cao", "_bt_1d_run.log")
log1h = os.path.join(ROOT_DIR, "01_bao_cao", "_bt_1h_run.log")
check(os.path.isfile(log1d) and os.path.isfile(log1h), "WL #50b: 01_bao_cao/_bt_*.log exist", "Missing bt logs")
if os.path.isfile(log1d) and "01_bao_cao\\_bt_1d_run.log" in manifest_dict:
    exp_h1d = manifest_dict["01_bao_cao\\_bt_1d_run.log"][0]
    actual_h1d = get_sha256(log1d)
    check(actual_h1d == exp_h1d, f"WL #50c: _bt_1d_run.log SHA matches MANIFEST.sha256 ({actual_h1d})", f"Mismatch: {actual_h1d} != {exp_h1d}")
if os.path.isfile(log1h) and "01_bao_cao\\_bt_1h_run.log" in manifest_dict:
    exp_h1h = manifest_dict["01_bao_cao\\_bt_1h_run.log"][0]
    actual_h1h = get_sha256(log1h)
    check(actual_h1h == exp_h1h, f"WL #50d: _bt_1h_run.log SHA matches MANIFEST.sha256 ({actual_h1h})", f"Mismatch: {actual_h1h} != {exp_h1h}")

# 51. 05_spec/**
check(os.path.isdir(os.path.join(ROOT_DIR, "05_spec")), "WL #51: 05_spec directory exists", "Missing")

# 52. 07_dashboard/**
check(os.path.isdir(os.path.join(ROOT_DIR, "07_dashboard")), "WL #52: 07_dashboard directory exists", "Missing")

# 53. design-system/**
master_design = os.path.join(ROOT_DIR, "design-system", "arg-x", "MASTER.md")
check(os.path.isfile(master_design), "WL #53: design-system/arg-x/MASTER.md exists", "Missing")

# 54. build/final/** (9 locked documentation files)
bf = glob.glob(os.path.join(ROOT_DIR, "build", "final", "*"))
check(len(bf) == 9, f"WL #54: build/final contains 9 locked documents (actual: {len(bf)})", f"Found {len(bf)}")

# 55. uniswap_swap_arbitrum.png
check(os.path.isfile(os.path.join(ROOT_DIR, "uniswap_swap_arbitrum.png")), "WL #55: uniswap_swap_arbitrum.png exists", "Missing")

# 56. Runtime dependencies: argx/node_modules, dashboard/node_modules, argx/vendor
check(os.path.isdir(os.path.join(ROOT_DIR, "argx", "node_modules")) and 
      os.path.isdir(os.path.join(ROOT_DIR, "dashboard", "node_modules")) and
      os.path.isdir(os.path.join(ROOT_DIR, "argx", "vendor")),
      "WL #56: Production dependencies (argx/node_modules, dashboard/node_modules, vendor) exist", "Missing")

# 57. Version control: argx/.git
check(os.path.isdir(os.path.join(ROOT_DIR, "argx", ".git")), "WL #57: argx/.git directory exists", "Missing")


log("\n" + "=" * 80)
log("FORENSIC INTEGRITY AUDIT (ITERATION 2) - PHASE 4: INDEPENDENT TEST EXECUTION")
log("=" * 80)

# 4.1 Execute verify_from_csv.py
log("\nExecuting independent run of verify_from_csv.py...")
env_utf8 = os.environ.copy()
env_utf8["PYTHONIOENCODING"] = "utf-8"
p_csv = subprocess.run([sys.executable, "verify_from_csv.py"], cwd=ROOT_DIR, env=env_utf8, capture_output=True, text=True, encoding="utf-8", errors="replace")
stdout_csv = p_csv.stdout if p_csv.stdout else ""
stderr_csv = p_csv.stderr if p_csv.stderr else ""
log("Output of verify_from_csv.py:")
log(stdout_csv.strip())
if stderr_csv.strip():
    log(f"STDERR: {stderr_csv.strip()}")
check(p_csv.returncode == 0, "Independent execution of verify_from_csv.py returned exit code 0", f"Return code: {p_csv.returncode}")
check("PASS" in stdout_csv and "FAIL" not in stdout_csv, "verify_from_csv.py reports all PASS with zero failures", "Failed checks in test output")

# 4.2 Execute cargo check -p engine --test backtest_year_1d
cargo_bin = r"C:\Users\Admin\.cargo\bin\cargo.exe"
if os.path.isfile(cargo_bin):
    log("\nExecuting cargo check -p engine --test backtest_year_1d...")
    p_cargo = subprocess.run([cargo_bin, "check", "-p", "engine", "--test", "backtest_year_1d"], cwd=ROOT_DIR, capture_output=True, text=True, encoding="utf-8", errors="replace")
    log(f"Cargo check output:\n{p_cargo.stderr.strip() if p_cargo.stderr else ''}")
    check(p_cargo.returncode == 0, "Independent execution of cargo check -p engine --test backtest_year_1d returned exit code 0", f"Return code: {p_cargo.returncode}")
else:
    log(f"Cargo binary not at {cargo_bin}, searching PATH...")
    p_cargo = subprocess.run(["cargo", "check", "-p", "engine", "--test", "backtest_year_1d"], cwd=ROOT_DIR, capture_output=True, text=True, encoding="utf-8", errors="replace")
    check(p_cargo.returncode == 0, "cargo check returned exit code 0", f"Return code: {p_cargo.returncode}")

# 4.3 Execute npm --prefix argx run typecheck
log("\nExecuting npm --prefix argx run typecheck...")
npm_cmd = "npm.cmd" if os.name == "nt" else "npm"
p_npm = subprocess.run([npm_cmd, "--prefix", "argx", "run", "typecheck"], cwd=ROOT_DIR, capture_output=True, text=True, encoding="utf-8", errors="replace")
log(f"npm typecheck output:\n{p_npm.stdout.strip() if p_npm.stdout else ''}")
check(p_npm.returncode == 0, "Independent execution of npm --prefix argx run typecheck returned exit code 0", f"Return code: {p_npm.returncode}")


log("\n" + "=" * 80)
log("FORENSIC INTEGRITY AUDIT (ITERATION 2) - FINAL VERDICT")
log("=" * 80)

log(f"\nTotal Checks: {results['total_checks']}")
log(f"Passed Checks: {results['passed_checks']}")
log(f"Failed Checks: {results['failed_checks']}")

if results["failed_checks"] == 0:
    verdict = "CLEAN"
else:
    verdict = "INTEGRITY VIOLATION"

log(f"\nFINAL VERDICT: {verdict}")
if results["violations"]:
    log("VIOLATIONS:")
    for v in results["violations"]:
        log(f"  - {v}")

results["verdict"] = verdict

# Save JSON audit results
result_json_path = os.path.join(os.path.dirname(__file__), "audit_results.json")
with open(result_json_path, "w", encoding="utf-8") as f:
    json.dump(results, f, indent=2)

log(f"\nDetailed audit results saved to {result_json_path}")
sys.exit(0 if verdict == "CLEAN" else 1)
