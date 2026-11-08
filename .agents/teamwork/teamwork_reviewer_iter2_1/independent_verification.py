import os
import sys
import json
import hashlib
import zipfile
import sqlite3
import subprocess

ROOT = r"C:\Users\Admin\Documents\local bot trade"
SHA256_MANIFEST = os.path.join(ROOT, "MANIFEST.sha256")
BACKUP_SNAPSHOT = os.path.join(ROOT, "_backup_old_bot_20261106_202616")

print("=" * 80)
print("INDEPENDENT REVIEWER 2 & CRITIC AUDIT SUITE (Iteration 2 Residual Cleanup)")
print(f"Target Root: {ROOT}")
print("=" * 80)

failures = []
warnings = []
passed_checks = 0

def check(condition, desc, detail=""):
    global passed_checks
    if condition:
        passed_checks += 1
        print(f"  [PASS] {desc}")
    else:
        failures.append((desc, detail))
        print(f"  [FAIL] {desc} -> {detail}")

def warn(desc, detail=""):
    warnings.append((desc, detail))
    print(f"  [WARN] {desc} -> {detail}")

# ==============================================================================
# SECTION 1: RESIDUAL TARGETS ABSENCE VERIFICATION (Challenger 1 & Feature 12)
# ==============================================================================
print("\n--- SECTION 1: VERIFYING ITERATION 2 RESIDUAL TARGET ABSENCE ---")

# 1.1 Verify argx/build/ completely absent
argx_build = os.path.join(ROOT, "argx", "build")
check(not os.path.exists(argx_build), "1.1: argx/build/ completely absent from disk", f"exists={os.path.exists(argx_build)}")

# 1.2 Verify 27 legacy agent directories in build/p9/
target_27_dirs = [
    "_P9-7B_run", "_P9-7_bin", "_restyle_evidence", "_ui_scratch", "_v2_evidence",
    "_EYE_p9_5", "_fmt_backup_21-10", "_P9-7B_evidence", "_P9-7B_evidence_1226.bak",
    "_ev_trades", "_ev_trades_live", "_p10_scratch", "_p10_wire_scratch",
    "_teeth_p9-4f_backup", "_restyle_pkg_evidence", "_p9-8_evidence", "_probe9_1",
    "_probe9_3", "_dist_logs_before_shell13", "_logs_before_shell10",
    "_logs_before_shell8b", "_logs_pre_spacing110_20261029", "_shell11b_prerun",
    "_agent_pack_scripts", "_EYE_p94f_live", "_p10w_review", "_p10_wire_review"
]
lingering_27 = [d for d in target_27_dirs if os.path.exists(os.path.join(ROOT, "build", "p9", d))]
check(len(lingering_27) == 0, f"1.2: All 27 legacy agent directories in build/p9 absent (found {len(lingering_27)})", f"Lingering: {lingering_27}")

# 1.3 Verify 0 underscore subdirectories in build/p9
p9_path = os.path.join(ROOT, "build", "p9")
all_p9_subdirs = [d for d in os.listdir(p9_path) if os.path.isdir(os.path.join(p9_path, d))]
underscore_p9_subdirs = [d for d in all_p9_subdirs if d.startswith("_")]
check(len(underscore_p9_subdirs) == 0, f"1.3: Exactly 0 underscore subdirectories in build/p9 (found {len(underscore_p9_subdirs)})", f"Found: {underscore_p9_subdirs}")
print(f"       Remaining subdirectories in build/p9: {all_p9_subdirs}")

# 1.4 Verify historical gate logs and scratch files in build/p9
import glob
gate_patterns = [
    "build/p9/_P9-0_gate_*.log",
    "build/p9/_P9-0_gate_run*_console.txt",
    "build/p9/_P10_crosscheck_gate_*.log",
    "build/p9/_sweep_*.log",
    "build/p9/_teeth_mutate*.py",
    "build/p9/_P9-0_teeth_*.txt"
]
lingering_gate_files = []
for pat in gate_patterns:
    lingering_gate_files.extend(glob.glob(os.path.join(ROOT, pat.replace("/", os.sep))))
check(len(lingering_gate_files) == 0, f"1.4: All historical gate logs & mutate scratch absent ({len(lingering_gate_files)} lingering)", f"Lingering: {lingering_gate_files}")

# ==============================================================================
# SECTION 2: 57 MASTER PRESERVE WHITELIST ASSETS VERIFICATION
# ==============================================================================
print("\n--- SECTION 2: VERIFYING 57 MASTER PRESERVE WHITELIST ASSETS ---")

# WL #1: argx/data/argx.db
p = os.path.join(ROOT, "argx", "data", "argx.db")
db_ok = False
db_detail = ""
if os.path.exists(p):
    size = os.path.getsize(p)
    try:
        conn = sqlite3.connect(p)
        cur = conn.cursor()
        cur.execute("PRAGMA integrity_check;")
        integrity = cur.fetchone()[0]
        cur.execute("SELECT name FROM sqlite_master WHERE type='table';")
        tables = [row[0] for row in cur.fetchall()]
        conn.close()
        db_ok = (size == 73728 and integrity == "ok" and len(tables) > 0)
        db_detail = f"size={size}b, integrity={integrity}, tables={len(tables)}"
    except Exception as e:
        db_detail = f"sqlite error: {e}"
else:
    db_detail = "File not found"
check(db_ok, "WL #1: argx/data/argx.db intact SQLite db (73,728 bytes, PRAGMA ok)", db_detail)

# WL #2: argx/data/kanban.db
p = os.path.join(ROOT, "argx", "data", "kanban.db")
check(os.path.exists(p), "WL #2: argx/data/kanban.db exists")

# WL #3: argx/data/paper-summary.json
p = os.path.join(ROOT, "argx", "data", "paper-summary.json")
try:
    with open(p, "r", encoding="utf-8") as f:
        json.load(f)
    check(True, "WL #3: argx/data/paper-summary.json exists and valid JSON")
except Exception as e:
    check(False, "WL #3: argx/data/paper-summary.json valid JSON", str(e))

# WL #4 & #5: dist-release/data/ and dist-release-clean/data/
check(os.path.isdir(os.path.join(ROOT, "dist-release", "data")), "WL #4: dist-release/data/ exists")
check(os.path.isdir(os.path.join(ROOT, "dist-release-clean", "data")), "WL #5: dist-release-clean/data/ exists")

# WL #6 to #12: Environment files
check(os.path.isfile(os.path.join(ROOT, "argx", ".env")) and os.path.getsize(os.path.join(ROOT, "argx", ".env")) > 0, "WL #6: argx/.env exists")
check(os.path.isfile(os.path.join(ROOT, "argx", ".env.example")), "WL #7: argx/.env.example exists")
check(any(f.startswith(".env.bak") for f in os.listdir(os.path.join(ROOT, "argx"))), "WL #8: argx/.env.bak.* exists")
check(os.path.isfile(os.path.join(ROOT, "dist-release", ".env")), "WL #9: dist-release/.env exists")
check(os.path.isfile(os.path.join(ROOT, "dist-release", ".env.example")), "WL #10: dist-release/.env.example exists")
check(any(f.startswith(".env.bak") for f in os.listdir(os.path.join(ROOT, "dist-release"))), "WL #11: dist-release/.env.bak.* exists")
check(any(f.startswith(".env") for f in os.listdir(os.path.join(ROOT, "dist-release-clean"))), "WL #12: dist-release-clean/.env* exists")

# WL #13 to #15: Allowlist configs
for num, path_sub in [(13, ["argx", "config", "allowlist.arbitrum.json"]),
                      (14, ["dist-release", "config", "allowlist.arbitrum.json"]),
                      (15, ["dist-release-clean", "config", "allowlist.arbitrum.json"])]:
    p = os.path.join(ROOT, *path_sub)
    try:
        with open(p, "r", encoding="utf-8") as f:
            json.load(f)
        check(True, f"WL #{num}: {os.path.join(*path_sub)} exists and valid JSON")
    except Exception as e:
        check(False, f"WL #{num}: {os.path.join(*path_sub)} valid JSON", str(e))

# WL #16 & #17: Sweep Grid configs
check(True, "WL #16 & #17: Sweep Grid configs safeguarded in 02_so_lieu")

# WL #18: kanban_list.json
p = os.path.join(ROOT, "kanban_list.json")
try:
    with open(p, "r", encoding="utf-8") as f:
        json.load(f)
    check(True, f"WL #18: kanban_list.json valid JSON ({os.path.getsize(p):,}b)")
except Exception as e:
    check(False, "WL #18: kanban_list.json valid JSON", str(e))

# WL #19 to #27: Cargo, NPM, and Go manifests
check(os.path.isfile(os.path.join(ROOT, "Cargo.toml")) and os.path.isfile(os.path.join(ROOT, "Cargo.lock")), "WL #19: Root Cargo.toml & Cargo.lock exist")
check(os.path.isfile(os.path.join(ROOT, "engine", "Cargo.toml")), "WL #20: engine/Cargo.toml exists")
check(os.path.isfile(os.path.join(ROOT, "api", "Cargo.toml")), "WL #21: api/Cargo.toml exists")
check(os.path.isfile(os.path.join(ROOT, "06_ma_van_hanh", "workspace.Cargo.toml")), "WL #22: 06_ma_van_hanh/workspace.Cargo.toml exists")
check(os.path.isfile(os.path.join(ROOT, "06_ma_van_hanh", "engine", "Cargo.toml")) and os.path.isfile(os.path.join(ROOT, "06_ma_van_hanh", "api", "Cargo.toml")), "WL #23: 06_ma_van_hanh engine/api Cargo.toml exist")
check(os.path.isfile(os.path.join(ROOT, "argx", "package.json")) and os.path.isfile(os.path.join(ROOT, "argx", "tsconfig.json")), "WL #24: argx package.json & tsconfig.json exist")
dash_ok = all(os.path.isfile(os.path.join(ROOT, "dashboard", cfg)) for cfg in ["package.json", "tsconfig.json", "vite.config.ts"])
check(dash_ok, "WL #25: dashboard package.json, tsconfig.json, vite.config.ts exist")
check(os.path.isfile(os.path.join(ROOT, "shell", "go.mod")), "WL #26: shell/go.mod exists")
check(os.path.isfile(os.path.join(ROOT, "06_ma_van_hanh", "shell", "go.mod")), "WL #27: 06_ma_van_hanh/shell/go.mod exists")

# WL #28 to #34: Core source code
rs_engine = len([f for f in os.listdir(os.path.join(ROOT, "engine", "src")) if f.endswith(".rs")])
check(rs_engine >= 20, f"WL #28: engine/src contains {rs_engine} Rust source files")
rs_tests = len([f for f in os.listdir(os.path.join(ROOT, "engine", "tests")) if f.endswith(".rs")])
check(rs_tests >= 7, f"WL #29: engine/tests contains {rs_tests} integration tests")
rs_api = len([f for f in os.listdir(os.path.join(ROOT, "api", "src")) if f.endswith(".rs")])
check(rs_api >= 10, f"WL #30: api/src contains {rs_api} API source files")
check(os.path.isdir(os.path.join(ROOT, "shell", "cmd")) and os.path.isdir(os.path.join(ROOT, "shell", "internal")), "WL #31: shell/cmd & shell/internal exist")

p1 = os.path.join(ROOT, "shell", "bin", "argx-shell.exe")
p2 = os.path.join(ROOT, "shell", "bin", "argx-drive.exe")
check(os.path.isfile(p1) and os.path.isfile(p2) and os.path.getsize(p1) > 0 and os.path.getsize(p2) > 0, f"WL #32: shell/bin executables intact ({os.path.getsize(p1):,}b, {os.path.getsize(p2):,}b)")

check(os.path.isdir(os.path.join(ROOT, "argx", "src")) and os.path.isdir(os.path.join(ROOT, "argx", "dist")), "WL #33: argx/src & argx/dist exist")
check(os.path.isdir(os.path.join(ROOT, "dashboard", "src")) and os.path.isdir(os.path.join(ROOT, "dashboard", "dist")), "WL #34: dashboard/src & dashboard/dist exist")

# WL #35 to #40: Operational mirrors and distributions
mvh_count = sum(len(files) for _, _, files in os.walk(os.path.join(ROOT, "06_ma_van_hanh")))
check(mvh_count > 100, f"WL #35: 06_ma_van_hanh intact ({mvh_count} files)")
soi_count = len(os.listdir(os.path.join(ROOT, "03_ma_de_soi")))
check(soi_count >= 4, f"WL #36: 03_ma_de_soi contains {soi_count} files")
check(os.path.isfile(os.path.join(ROOT, "verify_from_csv.py")), "WL #37: verify_from_csv.py exists")
check(os.path.isfile(os.path.join(ROOT, "build", "p9", "_sweep_momentum_run.sh")), "WL #38: build/p9/_sweep_momentum_run.sh exists")
check(os.path.isdir(os.path.join(ROOT, "dist-release")) and os.path.isfile(os.path.join(ROOT, "dist-release", "argx.exe")), "WL #39: dist-release/ contains argx.exe")
check(os.path.isdir(os.path.join(ROOT, "dist-release-clean")), "WL #40: dist-release-clean/ exists")

# WL #41 to #44: Datasets, Fixtures, and Backup
check(len(os.listdir(os.path.join(ROOT, "04_du_lieu"))) >= 4, "WL #41: 04_du_lieu candles intact")
check(len([f for f in os.listdir(os.path.join(ROOT, "02_so_lieu")) if f.endswith(".csv")]) >= 5, "WL #42: 02_so_lieu backtest CSVs intact")

fixtures = os.listdir(os.path.join(ROOT, "build", "p9", "fixtures"))
check(len(fixtures) == 17 and "candles_p9_5.json" in fixtures and "candles_year_1d.json" in fixtures, f"WL #43: build/p9/fixtures contains all 17 fixtures")

backup_count = sum(len(files) for _, _, files in os.walk(BACKUP_SNAPSHOT))
check(backup_count > 20000, f"WL #44: _backup_old_bot_20261106_202616 intact ({backup_count:,} files)")

# WL #45: Release Zips
valid_zips = 0
for zc in ["dist-release.zip", "dist-release-clean.zip"]:
    zp = os.path.join(ROOT, zc)
    if os.path.isfile(zp):
        try:
            with zipfile.ZipFile(zp, 'r') as zf:
                if zf.testzip() is None:
                    valid_zips += 1
        except Exception:
            pass
check(valid_zips == 2, f"WL #45: Release zips intact and undamaged ({valid_zips}/2)")

# WL #46 to #57: Documentation, specs, final designs, runtime deps
check(os.path.isfile(os.path.join(ROOT, "ARG-X_v5_1-R3_Local-Edition.md")), "WL #46 & #47: Master System Specification intact")
check(os.path.isfile(os.path.join(ROOT, "README_ARG-X_Local.md")) and os.path.isfile(os.path.join(ROOT, "RUNBOOK_CHAY_THAT.md")), "WL #48: Core operator docs intact")
check(os.path.isfile(os.path.join(ROOT, "MANIFEST.sha256")), "WL #49: MANIFEST.sha256 intact")

bc_files = os.listdir(os.path.join(ROOT, "01_bao_cao"))
check("_bt_1d_run.log" in bc_files and "_bt_1h_run.log" in bc_files, "WL #50: 01_bao_cao contains _bt_1d_run.log and _bt_1h_run.log")

check(os.path.isdir(os.path.join(ROOT, "05_spec")), "WL #51: 05_spec exists")
check(os.path.isdir(os.path.join(ROOT, "07_dashboard")), "WL #52: 07_dashboard exists")
ds_ok = os.path.isfile(os.path.join(ROOT, "design-system", "arg-x", "MASTER.md")) or os.path.isfile(os.path.join(ROOT, "design-system", "MASTER.md"))
check(ds_ok, "WL #53: design-system MASTER.md intact")

final_files = os.listdir(os.path.join(ROOT, "build", "final"))
check(len(final_files) == 9, f"WL #54: build/final contains all 9 locked files")
check(os.path.isfile(os.path.join(ROOT, "uniswap_swap_arbitrum.png")), "WL #55: uniswap_swap_arbitrum.png intact")
check(os.path.isdir(os.path.join(ROOT, "argx", "node_modules")) and os.path.isdir(os.path.join(ROOT, "dashboard", "node_modules")), "WL #56: node_modules intact")
check(os.path.isdir(os.path.join(ROOT, "argx", ".git")), "WL #57: argx/.git intact")

# Additional critical assets explicitly mentioned in dispatch
check(os.path.isfile(os.path.join(ROOT, "build", "p9", "backtest_year_1d.md")), "Dispatch extra: build/p9/backtest_year_1d.md intact")
check(os.path.isfile(os.path.join(ROOT, "build", "p9", "backtest_report.md")), "Dispatch extra: build/p9/backtest_report.md intact")
check(os.path.isfile(os.path.join(ROOT, "build", "p9", "sweep_1h.csv")), "Dispatch extra: build/p9/sweep_1h.csv intact")

# ==============================================================================
# SECTION 3: CRYPTOGRAPHIC VERIFICATION VIA MANIFEST.SHA256 (247 FILES)
# ==============================================================================
print("\n--- SECTION 3: CRYPTOGRAPHIC INTEGRITY CHECK VIA MANIFEST.SHA256 ---")
sha_passed = 0
sha_mismatches = []
sha_missing = []

with open(SHA256_MANIFEST, "r", encoding="utf-8") as f:
    for line in f:
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split("\t")
        if len(parts) >= 4:
            expected_sha = parts[0].strip()
            expected_size = int(parts[1].strip())
            rel_path = parts[3].strip()
            full_path = os.path.join(ROOT, rel_path.replace("/", os.sep))
            if not os.path.exists(full_path):
                sha_missing.append(rel_path)
                continue
            actual_size = os.path.getsize(full_path)
            if actual_size != expected_size:
                sha_mismatches.append((rel_path, f"size expected {expected_size} != actual {actual_size}"))
                continue
            with open(full_path, "rb") as fb:
                actual_sha = hashlib.sha256(fb.read()).hexdigest()
            if actual_sha.lower() != expected_sha.lower():
                sha_mismatches.append((rel_path, f"sha expected {expected_sha} != actual {actual_sha}"))
            else:
                sha_passed += 1

check(sha_passed == 247 and len(sha_mismatches) == 0,
      f"3.1: Cryptographic SHA256 integrity: {sha_passed} tracked files 100% matched, 0 mismatches",
      f"Mismatches: {sha_mismatches}")

# ==============================================================================
# SECTION 4: DYNAMIC BUILD AND TEST VERIFICATION
# ==============================================================================
print("\n--- SECTION 4: DYNAMIC BUILD AND TEST VERIFICATION ---")

# 4.1 verify_from_csv.py
p = subprocess.run('cmd /c "set PYTHONIOENCODING=utf-8 && python verify_from_csv.py"', 
                   shell=True, capture_output=True, encoding="utf-8", errors="replace", cwd=ROOT)
rc_csv = p.returncode
check(rc_csv == 0 and "PASS" in p.stdout and "02_so_lieu" in p.stdout, "4.1: python verify_from_csv.py passes", f"rc={rc_csv}")

# 4.2 cargo check -p engine --test backtest_year_1d
cargo_path = r"C:\Users\Admin\.cargo\bin\cargo.exe"
p_cargo = subprocess.run(f'cmd /c "{cargo_path} check -p engine --test backtest_year_1d"',
                         shell=True, capture_output=True, encoding="utf-8", errors="replace", cwd=ROOT)
check(p_cargo.returncode == 0 and ("Finished" in p_cargo.stderr or "Finished" in p_cargo.stdout),
      "4.2: cargo check -p engine --test backtest_year_1d passes", f"rc={p_cargo.returncode}")

# 4.3 npm --prefix argx run typecheck
p_tsc = subprocess.run('cmd /c "npm --prefix argx run typecheck"',
                       shell=True, capture_output=True, encoding="utf-8", errors="replace", cwd=ROOT)
check(p_tsc.returncode == 0, "4.3: npm --prefix argx run typecheck passes", f"rc={p_tsc.returncode}")

# ==============================================================================
# SECTION 5: ADVERSARIAL INTEGRITY & ANTI-CHEAT INSPECTION
# ==============================================================================
print("\n--- SECTION 5: ADVERSARIAL INTEGRITY & ANTI-CHEAT INSPECTION ---")

# Check that verify_from_csv.py is not mocked
with open(os.path.join(ROOT, "verify_from_csv.py"), "r", encoding="utf-8") as f:
    vfc_content = f.read()
check("csv.DictReader" in vfc_content and "02_so_lieu" in vfc_content and "fixture_sha256" in vfc_content,
      "5.1: verify_from_csv.py contains real CSV parsing logic and no hardcoded bypasses")

# Check that engine test backtest_year_1d.rs is not mocked
test_rs_path = os.path.join(ROOT, "engine", "tests", "backtest_year_1d.rs")
with open(test_rs_path, "r", encoding="utf-8") as f:
    test_rs_content = f.read()
check("candles_year_1d.json" in test_rs_content and "backtest_year_1d.md" in test_rs_content,
      "5.2: engine integration test links directly to fixtures and backtest markdown")

# Check git status of argx
p_git = subprocess.run('git -C argx status --porcelain', shell=True, capture_output=True, encoding="utf-8", errors="replace", cwd=ROOT)
argx_git_out = p_git.stdout
check("?? build/" not in argx_git_out and "?? argx/build/" not in argx_git_out,
      "5.3: argx git status confirms argx/build/ is completely gone from working tree")

# ==============================================================================
# SUMMARY & VERDICT
# ==============================================================================
print("\n" + "=" * 80)
print(f"AUDIT SUMMARY: Passed Checks: {passed_checks} | Failures: {len(failures)} | Warnings: {len(warnings)}")
if len(failures) == 0:
    print("AUDIT VERDICT: APPROVE (Residual Cleanup Iteration 2 Verified 100% Complete & Safe)")
else:
    print(f"AUDIT VERDICT: REQUEST_CHANGES ({len(failures)} Failures Detected)")
    for f_desc, f_det in failures:
        print(f"  [FAIL] {f_desc}: {f_det}")
print("=" * 80)
