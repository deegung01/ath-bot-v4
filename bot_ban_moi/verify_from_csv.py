#!/usr/bin/env python3
"""verify_from_csv.py — KIỂM CHỨNG ĐỘC LẬP số liệu backtest ATH BOT **chỉ từ CSV** (stdlib, không cần mạng).

Chạy:  python verify_from_csv.py            (đọc ./02_so_lieu/*.csv)
       python verify_from_csv.py <thư_mục_csv>
In ra: (a) kiểm kê CSV · (b) các PHÉP KIỂM kèm PASS/FAIL · (c) bảng xếp hạng tự tính · (d) danh sách NGHI VẤN.

Đây là "phép kiểm thứ hai" cho người ngoài: nếu CSV nói A mà báo cáo nói B ⇒ có vấn đề. KHÔNG tin cột nào của
báo cáo; mọi số ở đây tính lại từ CSV.
"""
import csv, glob, hashlib, os, sys
from collections import defaultdict

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
if hasattr(sys.stderr, "reconfigure"):
    sys.stderr.reconfigure(encoding="utf-8")

DIR = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), "02_so_lieu")
FILES = sorted(glob.glob(os.path.join(DIR, "*.csv")))
print(f"### 1. KIỂM KÊ — {len(FILES)} tệp CSV trong {DIR}\n")
data = {}
for f in FILES:
    rows = list(csv.DictReader(open(f, encoding="utf-8")))
    data[os.path.basename(f)] = rows
    labels = sorted({r.get("label", "?") for r in rows})
    splits = sorted({r.get("split", "?") for r in rows})
    profs = sorted({r.get("cost_profile", "-") for r in rows})
    print(f"· {os.path.basename(f):26s} {len(rows):3d} dòng · {len(labels):2d} bộ · split={splits} · hồ sơ phí={profs}")
    print(f"    cột ({len(rows[0]) if rows else 0}): {', '.join(list(rows[0].keys())[:12])}{' …' if rows and len(rows[0])>12 else ''}")

def num(r, k):
    try: return float(r.get(k, ""))
    except Exception: return None

print("\n### 2. CÁC PHÉP KIỂM\n")
fails, warns = [], []
for name, rows in data.items():
    if not rows: continue
    # (a) sha fixture phải ĐỒNG NHẤT trong 1 tệp
    shas = {r.get("fixture_sha256", "")[:16] for r in rows if r.get("fixture_sha256")}
    if len(shas) > 1:
        fails.append(f"{name}: fixture_sha256 KHÁC NHAU trong cùng tệp ({sorted(shas)}) ⇒ trộn dữ liệu")
    else:
        print(f"PASS  {name}: mọi dòng cùng fixture sha {list(shas)[0] if shas else '(không có cột)'}")
    # (b) vốn cuối NET ≈ vốn + tổng net (sai số cho phép: vị thế còn mở)
    bad = 0; worst = 0.0
    for r in rows:
        eq, tot, cap = num(r, "final_equity_net_usd"), num(r, "pnl_net_usd_total"), num(r, "capital_usd")
        if None in (eq, tot, cap) or cap == 0: continue
        delta = abs((cap + tot) - eq) / cap
        worst = max(worst, delta)
        if delta > 0.02: bad += 1
    if bad:
        warns.append(f"{name}: {bad} dòng lệch >2% giữa 'vốn cuối NET' và 'vốn + tổng net' (có thể do vị thế mở cuối kỳ — kiểm tay)")
        print(f"WARN  {name}: {bad} dòng lệch >2% (lệch lớn nhất {worst*100:.2f}% vốn)")
    else:
        print(f"PASS  {name}: vốn cuối NET ≈ vốn + tổng net (lệch lớn nhất {worst*100:.3f}% vốn)")
    # (c) cùng bộ × hồ sơ phí: số ENTRY phải BẰNG nhau (chi phí không đổi số lệnh, trừ khi cổng ràng buộc)
    grp = defaultdict(set)
    for r in rows:
        if r.get("cost_profile"):
            grp[(r.get("label"), r.get("split"))].add((r["cost_profile"], r.get("entries")))
    for k, v in grp.items():
        if len(v) > 1:
            warns.append(f"{name}: {k[0]}/{k[1]} có số ENTRY khác nhau giữa các hồ sơ phí: {sorted(v)} (cổng kinh tế bị ràng buộc ⇒ nên giải thích)")
    # (d) net = gross − phí vòng (nếu có cột)
    chk = [r for r in rows if num(r, "pnl_gross_bps_per_trade") is not None and num(r, "round_trip_bps") is not None and num(r, "pnl_net_bps_per_trade") is not None]
    if chk:
        off = [abs(num(r, "pnl_gross_bps_per_trade") - num(r, "round_trip_bps") - num(r, "pnl_net_bps_per_trade")) for r in chk]
        print(f"PASS  {name}: net = gross − phí vòng (lệch lớn nhất {max(off):.2f} bps trên {len(chk)} dòng)" if max(off) < 1.0
              else f"WARN  {name}: net ≠ gross − phí vòng (lệch tới {max(off):.2f} bps)")
        if max(off) >= 1.0: warns.append(f"{name}: đẳng thức net=gross−phí vòng lệch tới {max(off):.2f} bps")

print("\n### 3. BẢNG XẾP HẠNG TỰ TÍNH (theo net bps/lệnh ở split=test, chỉ bộ có cost_profile rỗng/REAL)")
best = []
for name, rows in data.items():
    seen = {}
    for r in rows:
        if r.get("split") != "test": continue
        prof = r.get("cost_profile", "")
        if prof not in ("", "REAL"): continue
        n = num(r, "pnl_net_bps_per_trade")
        if n is None: continue
        key = (r.get("label"), prof)
        seen[key] = (n, num(r, "final_equity_net_usd"), r.get("entries"))
    for (lab, prof), (n, eq, ent) in sorted(seen.items(), key=lambda kv: -kv[1][0])[:5]:
        best.append((n, name, lab, prof or "(không có cột phí)", eq, ent))
for n, name, lab, prof, eq, ent in sorted(best, reverse=True)[:12]:
    print(f"  {n:8.2f} bps/lệnh · vốn cuối {str(eq):>9s} · {int(float(ent)) if ent else '?':>4} lệnh · {lab[:26]:26s} · phí={prof:12s} · {name}")

print("\n### 4. NGHI VẤN (đọc kỹ trước khi tin bất cứ kết luận nào)")
if fails or warns:
    for x in fails: print("  ❌", x)
    for x in warns: print("  ⚠️ ", x)
else:
    print("  (không phát hiện bất thường ở 4 phép kiểm trên — KHÔNG có nghĩa số liệu đúng: vẫn phải đọc mã harness)")
print("""
### 5. Việc bạn PHẢI làm tiếp (script này không thay được)
1. Đọc `03_ma_de_soi/engine_tests_backtest_year_1d.rs`: khớp lệnh ở giá nào? phí trừ ở đâu? chia train/test ra sao?
   (script chỉ kiểm được NỘI TẠI của CSV, không kiểm được cách CSV được sinh ra.)
2. So `01_bao_cao/*.md` với CSV: có dòng nào báo cáo nói khác CSV không? (nếu có ⇒ ghi vào phát hiện, kèm số dòng)
3. Kiểm `EXIT_COST_MARGIN_BPS=10` có nằm trong hàm chi phí (`economics.rs`) và điều đó đúng/sai theo spec §61/§65 (grep -n).
""")
