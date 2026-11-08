import os, hashlib, zipfile, sys

sys.stdout.reconfigure(encoding='utf-8')

zip_path = r"C:\Users\Admin\.gemini\antigravity\brain\4f24257c-f50e-4e3f-bfc3-1a1df5c0cf13\.user_uploaded\media_1794021040675_a0f15dcf.zip"
target_dir = r"c:\Users\Admin\Documents\local bot trade\bot_ban_moi"

with zipfile.ZipFile(zip_path, "r") as z:
    zip_files_set = set(z.namelist())
    zip_files_sha = {name: hashlib.sha256(z.read(name)).hexdigest() for name in z.namelist() if not name.endswith('/')}

extra_on_disk = []
for root, dirs, files in os.walk(target_dir):
    # prune large dirs for now, but record their presence
    rel_root = os.path.relpath(root, target_dir).replace('\\', '/')
    for f in files:
        full = os.path.join(root, f)
        rel = os.path.relpath(full, target_dir).replace('\\', '/')
        if rel.startswith('target/') or '/node_modules/' in rel or rel.startswith('argx/node_modules/'):
            continue
        if rel not in zip_files_set:
            extra_on_disk.append(rel)

print(f"Total extra files on disk (excluding target/ and node_modules/): {len(extra_on_disk)}")
print("\nTop 50 extra files:")
for f in extra_on_disk[:50]:
    print("  ", f)
if len(extra_on_disk) > 50:
    print(f"  ... and {len(extra_on_disk) - 50} more")
