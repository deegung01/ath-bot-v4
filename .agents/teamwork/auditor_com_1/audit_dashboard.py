import os
import hashlib
import json

def inspect_dashboard(dist_dir):
    print(f"=== INSPECTING DASHBOARD: {dist_dir} ===")
    if not os.path.exists(dist_dir):
        print("DIST DIR DOES NOT EXIST!")
        return None
    
    files = []
    total_size = 0
    for root, dirs, fnames in os.walk(dist_dir):
        for f in fnames:
            p = os.path.join(root, f)
            rel = os.path.relpath(p, dist_dir)
            sz = os.path.getsize(p)
            total_size += sz
            with open(p, "rb") as fp:
                data = fp.read()
            h = hashlib.sha256(data).hexdigest()
            files.append((rel, sz, h))
            print(f"  {rel:<35} Size: {sz:>8,} bytes  SHA256: {h[:16]}...")
    
    print(f"Total files: {len(files)}, Total size: {total_size:,} bytes")
    
    # Inspect index.html
    html_path = os.path.join(dist_dir, "index.html")
    if os.path.exists(html_path):
        with open(html_path, "r", encoding="utf-8", errors="ignore") as fp:
            html = fp.read()
        print(f"index.html length: {len(html)} chars")
        print(f"Title in index.html: {'ATH Bot' in html or '<title>' in html}")
        has_root = 'id="root"' in html
        print(f"React root element present: {has_root}")
    
    # Inspect JS bundles
    js_files = [f for f in files if f[0].endswith(".js")]
    print(f"JS bundles found: {len(js_files)}")
    has_react = False
    has_lightweight_charts = False
    for rel, sz, _ in js_files:
        p = os.path.join(dist_dir, rel)
        with open(p, "r", encoding="utf-8", errors="ignore") as fp:
            content = fp.read()
        if "react" in content.lower() or "useeffect" in content.lower() or "usestate" in content.lower():
            has_react = True
        if "lightweight-charts" in content.lower() or "createseries" in content.lower() or "createchart" in content.lower():
            has_lightweight_charts = True
            print(f"  Found Lightweight Charts symbols in {rel}!")
    
    print(f"React bundle detected: {has_react}")
    print(f"Lightweight Charts bundle detected: {has_lightweight_charts}")
    
    return {
        "files": files,
        "total_size": total_size,
        "has_react": has_react,
        "has_lightweight_charts": has_lightweight_charts
    }

print("--- RELEASE DASHBOARD ---")
rel_dash = inspect_dashboard(r"release\ATH-Bot\dashboard\dist")

print("\n--- SOURCE BUILD DASHBOARD ---")
src_dash = inspect_dashboard(r"bot_ban_moi\07_dashboard\dist")

if rel_dash and src_dash:
    print("\n=== COMPARING RELEASE DASHBOARD WITH SOURCE DASHBOARD ===")
    rel_files = {f[0]: f[2] for f in rel_dash["files"]}
    src_files = {f[0]: f[2] for f in src_dash["files"]}
    all_match = rel_files == src_files
    print(f"Files match 100%: {all_match}")
