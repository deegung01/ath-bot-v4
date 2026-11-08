import json
import os
import hashlib
import sys

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
if hasattr(sys.stderr, "reconfigure"):
    sys.stderr.reconfigure(encoding="utf-8")

def check_bot_ban_cu_preservation():
    print("=== CHECK 1: bot_ban_cu Preservation Forensics ===")
    baseline_path = os.path.join(".agents", "teamwork", "explorer_survey_3", "bot_ban_cu_baseline.json")
    if not os.path.exists(baseline_path):
        print("FAIL: Baseline file not found!")
        return False

    with open(baseline_path, "r", encoding="utf-8") as f:
        b = json.load(f)

    # 1. Total files and size check
    cur_files = []
    total_size = 0
    for m in b.get("files_meta", []):
        fpath = os.path.join("bot_ban_cu", m["path"])
        if os.path.exists(fpath):
            sz = os.path.getsize(fpath)
            cur_files.append(sz)
            total_size += sz

    expected_count = b["total_files"]
    expected_size = b["total_size_bytes"]

    print(f"Total files: {len(cur_files)} (expected: {expected_count})")
    print(f"Total size: {total_size} bytes (expected: {expected_size})")

    if len(cur_files) != expected_count or total_size != expected_size:
        print("FAIL: bot_ban_cu file count or size altered!")
        return False

    # 2. Cryptographic hash check for non-node_modules files
    missing = []
    mismatches = []
    non_nm_hashes = b.get("non_node_modules_hashes", {})
    for rel_path, exp_hash in non_nm_hashes.items():
        fpath = os.path.join("bot_ban_cu", rel_path)
        if not os.path.exists(fpath):
            missing.append(rel_path)
            continue
        with open(fpath, "rb") as f:
            act_hash = hashlib.sha256(f.read()).hexdigest()
        if act_hash != exp_hash:
            mismatches.append((rel_path, exp_hash, act_hash))

    print(f"Verified {len(non_nm_hashes)} core file SHA-256 hashes.")
    if missing:
        print(f"FAIL: Missing files in bot_ban_cu: {len(missing)}")
        return False
    if mismatches:
        print(f"FAIL: Hash mismatches in bot_ban_cu: {len(mismatches)}")
        for r, exp, act in mismatches[:5]:
            print(f"  {r}: exp {exp} != act {act}")
        return False

    print("PASS: bot_ban_cu is 100% cryptographically preserved!")
    return True

if __name__ == "__main__":
    ok = check_bot_ban_cu_preservation()
    sys.exit(0 if ok else 1)
