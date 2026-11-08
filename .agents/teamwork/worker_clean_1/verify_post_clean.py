import os
import subprocess
import json
import time

ROOT = r"C:\Users\Admin\Documents\local bot trade"

def run_cmd(cmd):
    p = subprocess.run(cmd, shell=True, capture_output=True, encoding="utf-8", errors="replace", cwd=ROOT)
    return p.returncode, p.stdout, p.stderr

def verify_all():
    print("=" * 80)
    print("POST-CLEANUP COMPREHENSIVE VERIFICATION SUITE")
    print(f"Timestamp: {time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())}")
    print("=" * 80)

    checks = []

    # Check 1: verify_from_csv.py
    print("\n--- [CHECK 1] Running python verify_from_csv.py ---")
    rc, out, err = run_cmd('cmd /c "set PYTHONIOENCODING=utf-8 && python verify_from_csv.py"')
    has_pass = "PASS" in out
    has_kiểm_kê = "KIỂM KÊ" in out
    passed_csv = (rc == 0 and has_pass and has_kiểm_kê)
    checks.append(("verify_from_csv.py execution", passed_csv, f"rc={rc}, PASS found={has_pass}"))
    print(f"Result: {'PASS' if passed_csv else 'FAIL'} (rc={rc})")
    # print first few lines of output
    for line in out.splitlines()[:15]:
        print(f"  | {line}")

    # Check 2: cargo check -p engine --test backtest_year_1d
    print("\n--- [CHECK 2] Running cargo check -p engine --test backtest_year_1d ---")
    rc_cargo, out_cargo, err_cargo = run_cmd('cmd /c "C:\\Users\\Admin\\.cargo\\bin\\cargo.exe check -p engine --test backtest_year_1d"')
    cargo_ok = (rc_cargo == 0 and "Finished" in err_cargo)
    checks.append(("cargo check backtest_year_1d", cargo_ok, f"rc={rc_cargo}"))
    print(f"Result: {'PASS' if cargo_ok else 'FAIL'} (rc={rc_cargo})")
    for line in err_cargo.splitlines():
        if "Checking" in line or "Finished" in line:
            print(f"  | {line}")

    # Check 3: Preserved Whitelist Assets
    print("\n--- [CHECK 3] Whitelist Assets Integrity ---")
    argx_db = os.path.join(ROOT, "argx", "data", "argx.db")
    db_ok = os.path.exists(argx_db) and os.path.getsize(argx_db) == 73728
    checks.append(("argx/data/argx.db exists and size==73728", db_ok, f"size={os.path.getsize(argx_db) if os.path.exists(argx_db) else 'missing'}"))
    print(f"  argx.db: {'PASS' if db_ok else 'FAIL'} ({os.path.getsize(argx_db) if os.path.exists(argx_db) else 'missing'} bytes)")

    kanban_db = os.path.join(ROOT, "argx", "data", "kanban.db")
    kanban_ok = os.path.exists(kanban_db)
    checks.append(("argx/data/kanban.db exists", kanban_ok, "exists"))
    print(f"  kanban.db: {'PASS' if kanban_ok else 'FAIL'}")

    fixtures_dir = os.path.join(ROOT, "build", "p9", "fixtures")
    candles_p9_5 = os.path.join(fixtures_dir, "candles_p9_5.json")
    p9_5_ok = os.path.exists(candles_p9_5) and os.path.getsize(candles_p9_5) == 122452
    checks.append(("build/p9/fixtures/candles_p9_5.json exists and size==122452", p9_5_ok, "intact"))
    print(f"  candles_p9_5.json: {'PASS' if p9_5_ok else 'FAIL'} ({os.path.getsize(candles_p9_5) if os.path.exists(candles_p9_5) else 'missing'} bytes)")

    fixture_count = len(os.listdir(fixtures_dir)) if os.path.exists(fixtures_dir) else 0
    fixtures_ok = (fixture_count == 17)
    checks.append(("build/p9/fixtures contains all 17 fixture files", fixtures_ok, f"count={fixture_count}"))
    print(f"  All fixtures in build/p9/fixtures: {'PASS' if fixtures_ok else 'FAIL'} (count={fixture_count})")

    bt_1d_log = os.path.join(ROOT, "01_bao_cao", "_bt_1d_run.log")
    bt_1h_log = os.path.join(ROOT, "01_bao_cao", "_bt_1h_run.log")
    logs_ok = os.path.exists(bt_1d_log) and os.path.exists(bt_1h_log)
    checks.append(("01_bao_cao/_bt_1d_run.log and _bt_1h_run.log exist", logs_ok, "intact"))
    print(f"  01_bao_cao bt logs: {'PASS' if logs_ok else 'FAIL'}")

    backup_old = os.path.join(ROOT, "_backup_old_bot_20261106_202616")
    backup_ok = os.path.exists(backup_old) and os.path.isdir(backup_old)
    checks.append(("_backup_old_bot_20261106_202616 exists", backup_ok, "intact"))
    print(f"  _backup_old_bot_20261106_202616: {'PASS' if backup_ok else 'FAIL'}")

    final_dir = os.path.join(ROOT, "build", "final")
    final_ok = os.path.exists(final_dir) and len(os.listdir(final_dir)) == 9
    checks.append(("build/final/ intact (9 files)", final_ok, "intact"))
    print(f"  build/final: {'PASS' if final_ok else 'FAIL'} (count={len(os.listdir(final_dir)) if os.path.exists(final_dir) else 0})")

    # Check 4: Verify Candidate Junk Paths are Permanently Deleted
    print("\n--- [CHECK 4] Deletion Verification on Candidate Targets ---")
    deleted_targets_to_test = [
        ("build/__pycache__", os.path.join(ROOT, "build", "__pycache__")),
        ("build/p9/__pycache__", os.path.join(ROOT, "build", "p9", "__pycache__")),
        ("build/probe/node_modules", os.path.join(ROOT, "build", "probe", "node_modules")),
        ("build/p9/_backup_shell9_preedit_20261026", os.path.join(ROOT, "build", "p9", "_backup_shell9_preedit_20261026")),
        ("build/p9/agent-pack", os.path.join(ROOT, "build", "p9", "agent-pack")),
        ("build/p9/argon_pack_v2", os.path.join(ROOT, "build", "p9", "argon_pack_v2")),
        ("build/p9/argon_round2", os.path.join(ROOT, "build", "p9", "argon_round2")),
        ("build/p9/agent-pack.zip", os.path.join(ROOT, "build", "p9", "agent-pack.zip")),
        ("build/p4", os.path.join(ROOT, "build", "p4")),
        ("build/p5", os.path.join(ROOT, "build", "p5")),
        ("build/p6", os.path.join(ROOT, "build", "p6")),
        ("build/p6_temp", os.path.join(ROOT, "build", "p6_temp")),
        ("build/p7", os.path.join(ROOT, "build", "p7")),
        ("build/p8", os.path.join(ROOT, "build", "p8")),
        ("build/review_p4", os.path.join(ROOT, "build", "review_p4")),
        ("build/review_p9", os.path.join(ROOT, "build", "review_p9")),
        ("build/pylibs", os.path.join(ROOT, "build", "pylibs")),
        ("off", os.path.join(ROOT, "off")),
        ("dist-release.zip.bak.20261101_165422", os.path.join(ROOT, "dist-release.zip.bak.20261101_165422")),
        ("dist-release-clean.zip.bak.20261101_165422", os.path.join(ROOT, "dist-release-clean.zip.bak.20261101_165422")),
        ("dist-release-final.zip.bak.20261101_165422", os.path.join(ROOT, "dist-release-final.zip.bak.20261101_165422")),
        ("shell/bin/argx-shell8b.exe", os.path.join(ROOT, "shell", "bin", "argx-shell8b.exe")),
        ("shell/bin/run2.err", os.path.join(ROOT, "shell", "bin", "run2.err")),
        ("shell/bin/shell.err", os.path.join(ROOT, "shell", "bin", "shell.err")),
        ("shell/g8b.out", os.path.join(ROOT, "shell", "g8b.out")),
        ("argx/build_gate.log", os.path.join(ROOT, "argx", "build_gate.log")),
        ("argx/build_tsc.log", os.path.join(ROOT, "argx", "build_tsc.log")),
        ("dist-release/logs/shell.log", os.path.join(ROOT, "dist-release", "logs", "shell.log")),
        ("build/p9/rust.txt", os.path.join(ROOT, "build", "p9", "rust.txt")),
        ("build/p9/ts.txt", os.path.join(ROOT, "build", "p9", "ts.txt")),
        ("build/p9/diff.txt", os.path.join(ROOT, "build", "p9", "diff.txt")),
    ]

    all_deleted = True
    for label, path in deleted_targets_to_test:
        ex = os.path.exists(path)
        if ex:
            all_deleted = False
            print(f"  [ERROR: STILL EXISTS] {label}")
        else:
            print(f"  [CONFIRMED DELETED] {label}")
    checks.append(("All sample junk candidate targets confirmed deleted", all_deleted, "all gone"))

    # Check 5: Truncated Runtime Logs
    dash_log = os.path.join(ROOT, "argx", "data", "logs", "dashboard.log")
    paper_log = os.path.join(ROOT, "argx", "data", "logs", "paper.log")
    trunc_ok = (os.path.exists(dash_log) and os.path.getsize(dash_log) == 0 and
                os.path.exists(paper_log) and os.path.getsize(paper_log) == 0)
    checks.append(("Runtime logs safely truncated to 0 bytes", trunc_ok, "truncated"))
    print(f"\n  Truncated runtime logs: {'PASS' if trunc_ok else 'FAIL'} (dashboard.log: {os.path.getsize(dash_log)}b, paper.log: {os.path.getsize(paper_log)}b)")

    # Check 6: Measure final workspace size
    print("\n--- [CHECK 6] Measuring New Workspace Totals ---")
    total_files = 0
    total_size = 0
    for r, dirs, files in os.walk(ROOT):
        total_files += len(files)
        for f in files:
            try:
                total_size += os.path.getsize(os.path.join(r, f))
            except OSError:
                pass
    print(f"  Final Total Files: {total_files:,} (Baseline was 86,244 -> Delta: -{86244 - total_files:,} files)")
    print(f"  Final Total Size:  {total_size:,} bytes ({total_size / (1024*1024):.2f} MB, {total_size / (1024*1024*1024):.2f} GB)")

    print("\n" + "=" * 80)
    print("ALL VERIFICATION CHECKS RESULT:")
    all_passed = all(c[1] for c in checks)
    for name, status, detail in checks:
        print(f"  [{'PASS' if status else 'FAIL'}] {name:60} ({detail})")
    print(f"\nOVERALL RESULT: {'PASS - ALL SYSTEMS VERIFIED' if all_passed else 'FAIL'}")
    print("=" * 80)

if __name__ == "__main__":
    verify_all()
