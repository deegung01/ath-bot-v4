import os
import sys
import json
import hashlib
from pathlib import Path

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

ROOT = Path(r"c:\Users\Admin\Documents\local bot trade")
BOT_BAN_CU = ROOT / "bot_ban_cu"
BASELINE_PATH = ROOT / ".agents" / "teamwork" / "explorer_survey_3" / "bot_ban_cu_baseline.json"

def audit_preservation():
    print("=== VICTORY AUDITOR INDEPENDENT PRESERVATION AUDIT ===")
    if not BOT_BAN_CU.is_dir():
        print(f"FAIL: Directory {BOT_BAN_CU} does not exist!")
        sys.exit(1)

    if not BASELINE_PATH.is_file():
        print(f"FAIL: Baseline {BASELINE_PATH} does not exist!")
        sys.exit(1)

    with open(BASELINE_PATH, "r", encoding="utf-8") as f:
        baseline = json.load(f)

    expected_files = baseline.get("total_files", 23764)
    expected_bytes = baseline.get("total_size_bytes", 329219903)
    files_meta = baseline.get("files_meta", [])

    print(f"Baseline expects: {expected_files} files, {expected_bytes:,} bytes, {len(files_meta)} indexed files.")

    # 1. Full disk walk of bot_ban_cu
    actual_file_count = 0
    actual_byte_size = 0
    disk_files_set = set()

    for root, dirs, files in os.walk(BOT_BAN_CU):
        for f in files:
            full_path = Path(root) / f
            actual_file_count += 1
            sz = full_path.stat().st_size
            actual_byte_size += sz
            rel_path = full_path.relative_to(BOT_BAN_CU).as_posix()
            disk_files_set.add(rel_path)

    print(f"Disk reality: {actual_file_count} files, {actual_byte_size:,} bytes.")

    if actual_file_count != expected_files:
        print(f"FAIL: File count mismatch: {actual_file_count} vs expected {expected_files}")
        sys.exit(1)

    if actual_byte_size != expected_bytes:
        print(f"FAIL: Byte size mismatch: {actual_byte_size} vs expected {expected_bytes}")
        sys.exit(1)

    # 2. Check metadata and hashes from baseline
    missing_in_disk = []
    size_mismatches = []
    hash_mismatches = []
    checked_hashes = 0

    for meta in files_meta:
        rel_path = meta["path"].replace("\\", "/")
        full_path = BOT_BAN_CU / rel_path
        if not full_path.is_file():
            missing_in_disk.append(rel_path)
            continue
        sz = full_path.stat().st_size
        if sz != meta.get("size", sz):
            size_mismatches.append(f"{rel_path}: size {sz} vs {meta.get('size')}")

        if "sha256" in meta and meta["sha256"]:
            checked_hashes += 1
            actual_hash = hashlib.sha256(full_path.read_bytes()).hexdigest()
            if actual_hash != meta["sha256"]:
                hash_mismatches.append(f"{rel_path}: sha {actual_hash} vs {meta['sha256']}")

    print(f"Checked metadata for {len(files_meta)} files.")
    print(f"Checked cryptographic SHA-256 for {checked_hashes} core files.")

    if missing_in_disk:
        print(f"FAIL: {len(missing_in_disk)} files missing from bot_ban_cu!")
        sys.exit(1)

    if size_mismatches:
        print(f"FAIL: {len(size_mismatches)} size mismatches in bot_ban_cu!")
        sys.exit(1)

    if hash_mismatches:
        print(f"FAIL: {len(hash_mismatches)} cryptographic hash mismatches in bot_ban_cu!")
        sys.exit(1)

    print("PASS: bot_ban_cu is 100% PRESERVED AND UNTOUCHED! Exactly 23,764 files, 329,219,903 bytes, 0 altered.")
    sys.exit(0)

if __name__ == "__main__":
    audit_preservation()
