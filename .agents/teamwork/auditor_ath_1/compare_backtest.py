import hashlib
import os
import sys
import difflib

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

def get_hash(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest(), os.path.getsize(path)

f_cu = "bot_ban_cu/engine/tests/backtest_year_1d.rs"
f_soi = "bot_ban_moi/03_ma_de_soi/engine_tests_backtest_year_1d.rs"
f_moi = "bot_ban_moi/06_ma_van_hanh/engine/tests/backtest_year_1d.rs"

for p in [f_cu, f_soi, f_moi]:
    if os.path.exists(p):
        h, sz = get_hash(p)
        print(f"{p}: {sz} bytes, sha256={h}")
    else:
        print(f"{p}: NOT FOUND")

# Let's compare f_soi and f_moi
with open(f_soi, "r", encoding="utf-8") as f:
    lines_soi = f.readlines()

with open(f_moi, "r", encoding="utf-8") as f:
    lines_moi = f.readlines()

diff = list(difflib.unified_diff(lines_soi, lines_moi, fromfile="03_ma_de_soi", tofile="06_ma_van_hanh", n=2))
print(f"\nDiff lines count between 03_ma_de_soi and 06_ma_van_hanh: {len(diff)}")

with open(".agents/teamwork/auditor_ath_1/backtest_diff.patch", "w", encoding="utf-8") as f:
    f.writelines(diff)

print("Saved patch to .agents/teamwork/auditor_ath_1/backtest_diff.patch")
