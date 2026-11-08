import hashlib
import os
import sys

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
if hasattr(sys.stderr, "reconfigure"):
    sys.stderr.reconfigure(encoding="utf-8")

ROOT = "bot_ban_moi"
MANIFEST = os.path.join(ROOT, "MANIFEST.sha256")
EXCLUDED_DIRS = {".git", "target", "node_modules", "dist", ".gemini", ".agents"}
EXCLUDED_FILES = {"MANIFEST.sha256", "update_manifest.py"}

def verify_manifest():
    print("=== CHECK 4: MANIFEST.sha256 Forensic Integrity ===")
    if not os.path.exists(MANIFEST):
        print("FAIL: MANIFEST.sha256 does not exist!")
        return False

    manifest_entries = {}
    with open(MANIFEST, "r", encoding="utf-8") as f:
        for line_num, line in enumerate(f, 1):
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            parts = line.split("\t")
            if len(parts) != 4:
                print(f"FAIL: Malformed manifest line {line_num}: {line}")
                return False
            sha, sz_str, nl_str, rel_path = parts
            manifest_entries[rel_path] = (sha, int(sz_str), int(nl_str))

    print(f"Loaded {len(manifest_entries)} entries from MANIFEST.sha256.")

    # 1. Verify every manifest entry against actual disk file
    mismatches = []
    missing = []
    for rel_path, (exp_sha, exp_sz, exp_nl) in manifest_entries.items():
        full_path = os.path.join(ROOT, rel_path)
        if not os.path.exists(full_path):
            missing.append(rel_path)
            continue

        with open(full_path, "rb") as f:
            data = f.read()

        act_sha = hashlib.sha256(data).hexdigest()
        act_sz = len(data)
        act_nl = data.count(b"\n")

        if act_sha != exp_sha:
            mismatches.append((rel_path, "sha256", exp_sha, act_sha))
        if act_sz != exp_sz:
            mismatches.append((rel_path, "size", exp_sz, act_sz))
        if act_nl != exp_nl:
            mismatches.append((rel_path, "newlines", exp_nl, act_nl))

    if missing:
        print(f"FAIL: Missing files declared in manifest: {len(missing)}")
        for m in missing[:5]:
            print(f"  Missing: {m}")
        return False

    if mismatches:
        print(f"FAIL: Hash/size/line mismatches found: {len(mismatches)}")
        for m in mismatches[:5]:
            print(f"  Mismatch in {m[0]}: {m[1]} (exp={m[2]}, act={m[3]})")
        return False

    print("PASS: 100% of files in MANIFEST.sha256 match disk byte-for-byte!")

    # 2. Check for unexpected untracked files on disk (excluding ephemeral build dirs)
    disk_files = []
    for dirpath, dirnames, filenames in os.walk(ROOT):
        dirnames[:] = [d for d in dirnames if d not in EXCLUDED_DIRS and not d.startswith(".tmp")]
        for f in filenames:
            if f in EXCLUDED_FILES:
                continue
            fpath = os.path.join(dirpath, f)
            rel = os.path.relpath(fpath, ROOT).replace("\\", "/")
            disk_files.append(rel)

    disk_set = set(disk_files)
    manifest_set = set(manifest_entries.keys())

    untracked = disk_set - manifest_set
    phantom = manifest_set - disk_set

    if untracked:
        print(f"FAIL: Found {len(untracked)} untracked files on disk not declared in manifest:")
        for u in sorted(untracked)[:10]:
            print(f"  Untracked: {u}")
        return False

    if phantom:
        print(f"FAIL: Found {len(phantom)} manifest entries missing from disk:")
        for p in sorted(phantom)[:10]:
            print(f"  Phantom: {p}")
        return False

    print(f"PASS: Perfect 1:1 bi-directional bijection between disk ({len(disk_set)} files) and manifest ({len(manifest_set)} files)!")
    return True

if __name__ == "__main__":
    ok = verify_manifest()
    sys.exit(0 if ok else 1)
