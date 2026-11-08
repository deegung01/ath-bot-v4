import os, hashlib, zipfile, sys

sys.stdout.reconfigure(encoding='utf-8')

zip_path = r"C:\Users\Admin\.gemini\antigravity\brain\4f24257c-f50e-4e3f-bfc3-1a1df5c0cf13\.user_uploaded\media_1794021040675_a0f15dcf.zip"
target_dir = r"c:\Users\Admin\Documents\local bot trade\bot_ban_moi"

with zipfile.ZipFile(zip_path, "r") as z:
    zip_files = {name: hashlib.sha256(z.read(name)).hexdigest() for name in z.namelist() if not name.endswith('/')}

# Scan bot_ban_moi excluding target and argx/node_modules
disk_files = {}
for root, dirs, files in os.walk(target_dir):
    # prune target and node_modules
    if 'target' in dirs:
        dirs.remove('target')
    if 'node_modules' in dirs:
        dirs.remove('node_modules')
    if '.git' in dirs:
        dirs.remove('.git')
    for f in files:
        full = os.path.join(root, f)
        rel = os.path.relpath(full, target_dir).replace('\\', '/')
        try:
            with open(full, 'rb') as fp:
                data = fp.read()
                disk_files[rel] = hashlib.sha256(data).hexdigest()
        except Exception as e:
            print(f"Error {rel}: {e}")

print(f"Total non-target/node_modules files on disk: {len(disk_files)}")

# Check where zip files went
# Group zip files by original top level
zip_by_top = {}
for zpath, zsha in zip_files.items():
    top = zpath.split('/')[0]
    zip_by_top.setdefault(top, {})[zpath] = zsha

for top, files in sorted(zip_by_top.items()):
    exact_match = 0
    relocated_match = 0
    modified = 0
    missing = 0
    examples = []
    
    for zpath, zsha in files.items():
        if zpath in disk_files and disk_files[zpath] == zsha:
            exact_match += 1
        elif zsha in disk_files.values():
            relocated_match += 1
            # find where it went
            locs = [k for k, v in disk_files.items() if v == zsha]
            examples.append(f"{zpath} -> {locs}")
        elif zpath in disk_files:
            modified += 1
            examples.append(f"{zpath} -> MODIFIED CONTENT at same path")
        else:
            # check by filename
            fname = os.path.basename(zpath)
            same_name_locs = [k for k in disk_files if os.path.basename(k) == fname]
            if same_name_locs:
                modified += 1
                examples.append(f"{zpath} -> MODIFIED at {same_name_locs}")
            else:
                missing += 1
                examples.append(f"{zpath} -> NOT ON DISK")
                
    print(f"\n--- [{top}] ({len(files)} files) ---")
    print(f"  Exact path & sha match: {exact_match}")
    print(f"  Relocated (sha match): {relocated_match}")
    print(f"  Modified: {modified}")
    print(f"  Missing: {missing}")
    if examples:
        print("  Sample status:")
        for ex in examples[:5]:
            print(f"    {ex}")
