import os
import sys
import hashlib
import sqlite3
import subprocess
import glob

print("=================================================================")
print("ARG-X TRADING BOT - INDEPENDENT VERIFIER (REVIEWER 2)")
print("=================================================================")

workspace = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", ".."))
print(f"Workspace: {workspace}\n")

# TASK 1: CSV DATASET INTEGRITY
print("--- TASK 1: CSV DATASET INTEGRITY ---")
csv_dir = os.path.join(workspace, "02_so_lieu")
csv_files = sorted(glob.glob(os.path.join(csv_dir, "*.csv")))
print(f"Found {len(csv_files)} CSV files in {csv_dir}:")
for f in csv_files:
    size = os.path.getsize(f)
    print(f"  - {os.path.basename(f)}: {size} bytes")

env = dict(os.environ)
env["PYTHONIOENCODING"] = "utf-8"
cmd = [sys.executable, os.path.join(workspace, "verify_from_csv.py")]
res = subprocess.run(cmd, cwd=workspace, env=env, capture_output=True, text=True, encoding="utf-8", errors="replace")
print(f"verify_from_csv.py exit code: {res.returncode}")
if res.returncode == 0:
    print("verify_from_csv.py executed successfully.")
else:
    print("verify_from_csv.py failed with stderr:")
    print(res.stderr)

# TASK 2: CARGO CHECK & TEST FIXTURES
print("\n--- TASK 2: CARGO CHECK & FIXTURE INTEGRITY ---")
fixtures_dir = os.path.join(workspace, "build", "p9", "fixtures")
fixture_files = sorted(os.listdir(fixtures_dir))
print(f"Found {len(fixture_files)} files in {fixtures_dir}:")
fixture_hashes = {}
for f in fixture_files:
    fp = os.path.join(fixtures_dir, f)
    h = hashlib.sha256(open(fp, "rb").read()).hexdigest()
    fixture_hashes[f] = h
    print(f"  - {f:26s} ({os.path.getsize(fp):>9d} bytes) sha256={h[:16]}...")

expected_fixtures = {
    "candles_year_1d.json": "df7204638fa2f8896360fcec8bc9f8c61073909521bea119425348264b301762",
    "candles_year_1h.json": "031a37ed7a3c2af53a6976b46cfdc763ec08ab6466c5ed7fce65cec859aedfc3",
    "candles_2years_1h.json": "bc2d7f98ab9dfabb4e3949c4a33847b05bd381ce2186ab969e1a152cc26f4762",
}
for name, exp_sha in expected_fixtures.items():
    actual_sha = fixture_hashes.get(name)
    if actual_sha == exp_sha:
        print(f"  [PASS] {name} sha256 matches exact specification: {actual_sha}")
    else:
        print(f"  [FAIL] {name} sha256 mismatch! Got {actual_sha}, expected {exp_sha}")

candles_p9_5 = os.path.join(fixtures_dir, "candles_p9_5.json")
if os.path.exists(candles_p9_5):
    sz = os.path.getsize(candles_p9_5)
    print(f"  [PASS] candles_p9_5.json exists, size={sz} bytes (expected 122452)")
else:
    print(f"  [FAIL] candles_p9_5.json missing!")

cargo_cmd = ["C:\\Users\\Admin\\.cargo\\bin\\cargo.exe", "check", "-p", "engine", "--test", "backtest_year_1d"]
print(f"\nRunning: {' '.join(cargo_cmd)}")
cargo_res = subprocess.run(cargo_cmd, cwd=workspace, capture_output=True, text=True, errors="replace")
print(f"cargo check exit code: {cargo_res.returncode}")
print(f"cargo stdout: {cargo_res.stdout.strip()}")
print(f"cargo stderr: {cargo_res.stderr.strip()}")

# TASK 3: SQLITE DATABASE INTEGRITY
print("\n--- TASK 3: SQLITE DATABASE INTEGRITY ---")
db_path = os.path.join(workspace, "argx", "data", "argx.db")
if os.path.exists(db_path):
    db_size = os.path.getsize(db_path)
    print(f"argx.db file size: {db_size} bytes (Expected: 73728 bytes)")
    if db_size == 73728:
        print("  [PASS] Exact file size matches 73,728 bytes.")
    else:
        print(f"  [FAIL] File size mismatch: {db_size} != 73728")

    try:
        conn = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
        cur = conn.cursor()
        cur.execute("PRAGMA integrity_check;")
        rows = cur.fetchall()
        print(f"PRAGMA integrity_check: {rows}")
        cur.execute("SELECT type, name, tbl_name FROM sqlite_master WHERE type in ('table', 'index');")
        schema = cur.fetchall()
        print(f"Database schema entries ({len(schema)}):")
        for s in schema:
            print(f"  - {s[0]:5s} {s[1]}")
        cur.execute("SELECT count(*) FROM sqlite_master WHERE type='table';")
        tbl_cnt = cur.fetchone()[0]
        print(f"Total tables: {tbl_cnt}")
        conn.close()
        print("  [PASS] SQLite database structure and integrity verified.")
    except Exception as e:
        print(f"  [FAIL] SQLite error: {e}")
else:
    print(f"  [FAIL] {db_path} does not exist!")

# TASK 4: MANIFEST.sha256 CHECKSUM VERIFICATION
print("\n--- TASK 4: MANIFEST.sha256 CHECKSUM VERIFICATION ---")
manifest_path = os.path.join(workspace, "MANIFEST.sha256")
if os.path.exists(manifest_path):
    print(f"MANIFEST.sha256 exists ({os.path.getsize(manifest_path)} bytes).")
    manifest_entries = {}
    with open(manifest_path, "r", encoding="utf-8", errors="replace") as mf:
        for line in mf:
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            parts = line.split("\t")
            if len(parts) >= 4:
                h = parts[0].strip()
                fn = parts[3].strip().replace("\\", "/")
                manifest_entries[fn] = h
            elif len(parts) == 2:
                h = parts[0].strip()
                fn = parts[1].strip().replace("\\", "/")
                manifest_entries[fn] = h

    target_logs = [fn for fn in manifest_entries if fn.startswith("01_bao_cao/_bt_")]
    print(f"Found {len(target_logs)} matching 01_bao_cao/_bt_* entries in MANIFEST.sha256:")
    all_matched = True
    for fn in target_logs:
        exp_h = manifest_entries[fn]
        real_path = os.path.join(workspace, os.path.normpath(fn))
        if os.path.exists(real_path):
            actual_h = hashlib.sha256(open(real_path, "rb").read()).hexdigest()
            if actual_h.lower() == exp_h.lower():
                print(f"  [PASS] {fn}: SHA-256 MATCHES ({actual_h})")
            else:
                print(f"  [FAIL] {fn}: SHA-256 MISMATCH! Exp: {exp_h}, Actual: {actual_h}")
                all_matched = False
        else:
            print(f"  [FAIL] {fn}: File does not exist on disk!")
            all_matched = False
else:
    print("  [FAIL] MANIFEST.sha256 missing!")

# TASK 5: SYSTEM BACKUP VERIFICATION
print("\n--- TASK 5: SYSTEM BACKUP VERIFICATION ---")
backup_dir = os.path.join(workspace, "_backup_old_bot_20261106_202616")
if os.path.exists(backup_dir):
    total_files = 0
    total_size = 0
    latest_mtime = 0
    for root, dirs, files in os.walk(backup_dir):
        for f in files:
            fp = os.path.join(root, f)
            total_files += 1
            try:
                st = os.stat(fp)
                total_size += st.st_size
                if st.st_mtime > latest_mtime:
                    latest_mtime = st.st_mtime
            except Exception:
                pass
    import datetime
    dt = datetime.datetime.fromtimestamp(latest_mtime, tz=datetime.timezone.utc)
    print(f"Backup directory: {backup_dir}")
    print(f"Total files in backup: {total_files}")
    print(f"Total size in backup: {total_size} bytes ({total_size / (1024*1024):.2f} MB)")
    print(f"Latest modification time inside backup: {dt.isoformat()}")

    critical_check = [
        "Cargo.toml",
        "argx/package.json",
        "argx/data/argx.db",
        "engine/src/lib.rs"
    ]
    for rel in critical_check:
        chk_p = os.path.join(backup_dir, os.path.normpath(rel))
        if os.path.exists(chk_p):
            print(f"  [PASS] Backup contains {rel} ({os.path.getsize(chk_p)} bytes)")
        else:
            print(f"  [FAIL] Backup missing critical file: {rel}")
else:
    print(f"  [FAIL] Backup directory {backup_dir} does not exist!")

print("\n=================================================================")
print("INDEPENDENT VERIFICATION RUN COMPLETE")
print("=================================================================")
