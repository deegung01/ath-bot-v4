import os
import sys
import hashlib
from pathlib import Path

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

ROOT = Path(r"c:\Users\Admin\Documents\local bot trade\bot_ban_moi")
MANIFEST_PATH = ROOT / "MANIFEST.sha256"

EXCLUDE_DIRS = {"target", "node_modules", "dist", ".git", ".gemini", ".agents"}
EXCLUDE_FILES = {"MANIFEST.sha256"}

def audit_manifest():
    print("=== VICTORY AUDITOR INDEPENDENT MANIFEST AUDIT ===")
    if not MANIFEST_PATH.is_file():
        print(f"FAIL: Manifest not found at {MANIFEST_PATH}")
        sys.exit(1)

    manifest_entries = {}
    with open(MANIFEST_PATH, "r", encoding="utf-8") as f:
        for line_num, line in enumerate(f, 1):
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            parts = line.split("\t")
            if len(parts) != 4:
                print(f"FAIL: Invalid manifest line format at line {line_num}: {line}")
                sys.exit(1)
            sha256_hash, byte_size, line_count, rel_path = parts
            manifest_entries[rel_path.replace("\\", "/")] = {
                "sha256": sha256_hash,
                "size": int(byte_size),
                "lines": int(line_count),
                "line_num": line_num,
            }

    print(f"Total entries loaded from MANIFEST.sha256: {len(manifest_entries)}")

    # Check each manifest entry against disk
    mismatches = []
    missing_files = []
    for rel_path, expected in manifest_entries.items():
        disk_path = ROOT / rel_path
        if not disk_path.is_file():
            missing_files.append(rel_path)
            continue

        data = disk_path.read_bytes()
        actual_size = len(data)
        actual_lines = data.count(b"\n")
        actual_sha256 = hashlib.sha256(data).hexdigest()

        if actual_size != expected["size"]:
            mismatches.append(f"Size mismatch in {rel_path}: expected {expected['size']}, got {actual_size}")
        elif actual_lines != expected["lines"]:
            mismatches.append(f"Line count mismatch in {rel_path}: expected {expected['lines']}, got {actual_lines}")
        elif actual_sha256 != expected["sha256"]:
            mismatches.append(f"SHA-256 mismatch in {rel_path}: expected {expected['sha256']}, got {actual_sha256}")

    # Check for untracked files on disk
    untracked_files = []
    for root, dirs, files in os.walk(ROOT):
        # prune excluded directories
        dirs[:] = [d for d in dirs if d not in EXCLUDE_DIRS]
        for file in files:
            if file in EXCLUDE_FILES:
                continue
            full_path = Path(root) / file
            rel_path = full_path.relative_to(ROOT).as_posix()
            if rel_path not in manifest_entries:
                untracked_files.append(rel_path)

    print(f"Verified files matching 100%: {len(manifest_entries) - len(mismatches) - len(missing_files)} / {len(manifest_entries)}")
    if missing_files:
        print(f"FAIL: {len(missing_files)} files in manifest missing on disk:")
        for mf in missing_files[:10]:
            print(f"  - {mf}")
    if mismatches:
        print(f"FAIL: {len(mismatches)} hash/size/line mismatches found:")
        for mm in mismatches[:10]:
            print(f"  - {mm}")
    if untracked_files:
        print(f"FAIL: {len(untracked_files)} untracked files found on disk:")
        for uf in untracked_files[:10]:
            print(f"  - {uf}")

    if not missing_files and not mismatches and not untracked_files:
        print("PASS: 100% cryptographic match! Zero mismatches, zero untracked, zero missing.")
        sys.exit(0)
    else:
        sys.exit(1)

if __name__ == "__main__":
    audit_manifest()
