import os
import re
import sys

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
if hasattr(sys.stderr, "reconfigure"):
    sys.stderr.reconfigure(encoding="utf-8")

ROOT = "bot_ban_moi"
EXCLUDED_DIRS = {".git", "target", "node_modules", "dist", ".gemini", ".agents"}

def scan_for_cheating():
    print("=== CHECK 5: Static Analysis for Anti-Cheating & Prohibited Patterns ===")
    suspicious_findings = []

    # Regex patterns for facades and mocks
    patterns = [
        (r"^\s*return\s+(true|false|0|1|None|nil);\s*//\s*(fake|mock|cheat|bypass)", "Mock return with comment"),
        (r"panic!\(\"TODO\"\)", "Unimplemented panic"),
        (r"unimplemented!\(\)", "Unimplemented macro"),
        (r"#\s*TODO:\s*fake", "TODO fake comment"),
        (r"assert!\(true\)", "Tautological assertion"),
        (r"assert_eq!\(1,\s*1\)", "Tautological assertion"),
        (r"if\s+true\s*\{\s*return\b", "Hardcoded branch skip"),
    ]

    scanned_count = 0
    for dirpath, dirnames, filenames in os.walk(ROOT):
        dirnames[:] = [d for d in dirnames if d not in EXCLUDED_DIRS and not d.startswith(".tmp")]
        for f in filenames:
            ext = os.path.splitext(f)[1].lower()
            if ext not in [".rs", ".go", ".ts", ".tsx", ".py", ".json", ".toml", ".html"]:
                continue
            fpath = os.path.join(dirpath, f)
            rel = os.path.relpath(fpath, ROOT).replace("\\", "/")
            scanned_count += 1
            try:
                with open(fpath, "r", encoding="utf-8", errors="ignore") as file:
                    for line_idx, line in enumerate(file, 1):
                        for pat, desc in patterns:
                            if re.search(pat, line, re.IGNORECASE):
                                suspicious_findings.append((rel, line_idx, desc, line.strip()))
            except Exception as e:
                print(f"Error reading {rel}: {e}")

    print(f"Scanned {scanned_count} source files across {ROOT}.")
    if suspicious_findings:
        print(f"Flagged {len(suspicious_findings)} suspicious patterns:")
        for rel, lno, desc, code in suspicious_findings:
            print(f"  {rel}:{lno} [{desc}] -> {code}")
        return False
    else:
        print("PASS: Zero facades, dummy stubs, or hardcoded cheating patterns found.")
        return True

if __name__ == "__main__":
    ok = scan_for_cheating()
    sys.exit(0 if ok else 1)
