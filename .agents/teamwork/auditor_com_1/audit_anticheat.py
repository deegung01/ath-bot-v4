import os
import re
import sys

sys.stdout.reconfigure(encoding='utf-8')

def scan_codebase_for_cheating(paths):
    suspicious_patterns = [
        (r"mock_server", "Mock server keyword"),
        (r"dummy_response", "Dummy response keyword"),
        (r"return\s+['\"]PASS['\"]", "Hardcoded PASS return"),
        (r"return\s+true\s*;\s*//\s*bypass", "Bypass comment"),
        (r"TODO:\s*fake", "Fake implementation TODO"),
        (r"fake_data", "Fake data keyword"),
        (r"placeholder_only", "Placeholder only keyword"),
        (r"bypass_auth", "Bypass auth keyword"),
        (r"hardcoded", "Hardcoded keyword")
    ]
    
    findings = []
    for base in paths:
        if not os.path.exists(base):
            continue
        for root, dirs, files in os.walk(base):
            if "node_modules" in root or "target" in root or ".git" in root or ".agents" in root:
                continue
            for f in files:
                if not f.endswith((".go", ".rs", ".ts", ".tsx", ".js", ".py")):
                    continue
                fpath = os.path.join(root, f)
                try:
                    with open(fpath, "r", encoding="utf-8", errors="ignore") as fp:
                        lines = fp.readlines()
                    for idx, line in enumerate(lines, 1):
                        for pat, desc in suspicious_patterns:
                            if re.search(pat, line, re.IGNORECASE):
                                findings.append((fpath, idx, desc, line.strip()))
                except Exception as e:
                    pass
    return findings

paths = [
    r"bot_ban_moi\06_ma_van_hanh",
    r"bot_ban_moi\07_dashboard\src",
    r"release\ATH-Bot"
]

findings = scan_codebase_for_cheating(paths)
print(f"Total suspicious patterns found: {len(findings)}")
for f in findings:
    print(f"  {f[0]}:{f[1]} [{f[2]}] -> {f[3]}")
