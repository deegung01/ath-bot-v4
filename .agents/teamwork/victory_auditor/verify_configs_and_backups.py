import os, glob, hashlib, datetime

print("=== CHECKING CONFIG AND ENVIRONMENT FILES ===")
env_files = [
    'argx/.env',
    'dist-release/.env',
    'dist-release-clean/.env',
    'argx/config/allowlist.arbitrum.json',
    'dist-release/config/allowlist.arbitrum.json',
    'dist-release-clean/config/allowlist.arbitrum.json',
    'Cargo.toml',
    'argx/package.json',
    'dashboard/package.json',
    'shell/go.mod'
]

for ef in env_files:
    exists = os.path.exists(ef)
    sz = os.path.getsize(ef) if exists else -1
    print(f"File {ef:30s} exists={str(exists):5s} size={sz} bytes")
    assert exists, f"Required config {ef} is missing!"
    assert sz > 0, f"Required config {ef} is empty!"

print("\n=== CHECKING FIXTURE ASSETS ===")
fixture_dir = 'build/p9/fixtures'
assert os.path.exists(fixture_dir), f"Fixture dir {fixture_dir} is missing!"
fixture_files = os.listdir(fixture_dir)
json_fixtures = [f for f in fixture_files if f.endswith('.json')]
print(f"Total fixture files in {fixture_dir}: {len(fixture_files)}")
print(f"JSON datasets in {fixture_dir}: {len(json_fixtures)}")
for jf in sorted(json_fixtures):
    p = os.path.join(fixture_dir, jf)
    print(f"  {jf:40s} size={os.path.getsize(p)} bytes")
assert len(json_fixtures) == 13, f"Expected 13 JSON fixtures, got {len(json_fixtures)}"
assert len(fixture_files) == 17, f"Expected 17 total files in fixtures, got {len(fixture_files)}"

# Check critical markdown and CSV files in build/p9
critical_p9 = [
    'build/p9/backtest_year_1d.md',
    'build/p9/backtest_report.md',
    'build/p9/sweep_1h.csv'
]
for cp in critical_p9:
    assert os.path.exists(cp), f"Critical file {cp} is missing!"
    print(f"File {cp:30s} exists=True, size={os.path.getsize(cp)} bytes")

print("\n=== CHECKING SYSTEM BACKUP ===")
backup_dir = '_backup_old_bot_20261106_202616'
assert os.path.exists(backup_dir), f"Backup dir {backup_dir} is missing!"

file_count = 0
dir_count = 0
total_size = 0
for root, dirs, files in os.walk(backup_dir):
    dir_count += len(dirs)
    file_count += len(files)
    for f in files:
        total_size += os.path.getsize(os.path.join(root, f))

mtime = datetime.datetime.fromtimestamp(os.path.getmtime(backup_dir), tz=datetime.timezone.utc)
print(f"Backup {backup_dir}:")
print(f"  Directories: {dir_count}")
print(f"  Files: {file_count}")
print(f"  Total Size: {total_size / (1024*1024):.2f} MB ({total_size} bytes)")
print(f"  Last Modified: {mtime.isoformat()}")

assert file_count == 23640, f"Expected 23,640 files in backup, got {file_count}"
assert dir_count == 2166, f"Expected 2,166 dirs in backup, got {dir_count}"

print("\n=== CHECKING STANDALONE RELEASE (dist-release) SHA256SUMS ===")
sum_file = 'dist-release/SHA256SUMS.txt'
assert os.path.exists(sum_file), "SHA256SUMS.txt missing!"
with open(sum_file, 'r', encoding='utf-8') as f:
    lines = [line.strip() for line in f if line.strip()]

mismatches = 0
checked = 0
for line in lines:
    parts = line.split(None, 1)
    if len(parts) == 2:
        expected_sha, fname = parts
        fname = fname.strip('*').strip()
        # Convert /c/Users/.../dist-release/... to relative path
        if 'dist-release/' in fname:
            rel_fname = fname.split('dist-release/', 1)[1]
        elif 'dist-release\\' in fname:
            rel_fname = fname.split('dist-release\\', 1)[1]
        else:
            rel_fname = os.path.basename(fname)
        fpath = os.path.join('dist-release', rel_fname)
        if not os.path.exists(fpath):
            print(f"  MISSING: {fpath}")
            mismatches += 1
            continue
        with open(fpath, 'rb') as bf:
            actual_sha = hashlib.sha256(bf.read()).hexdigest()
        if actual_sha.lower() != expected_sha.lower():
            print(f"  SHA MISMATCH: {fname} (expected {expected_sha}, got {actual_sha})")
            mismatches += 1
        else:
            checked += 1

print(f"SHA256 check on dist-release: {checked} matched, {mismatches} mismatches")
assert mismatches == 0, f"Found {mismatches} mismatches in dist-release!"

print("\n[CONFIGS, FIXTURES, BACKUP, AND RELEASE VERIFICATION: PASS]")
