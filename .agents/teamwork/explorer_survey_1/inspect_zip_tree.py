import zipfile
from collections import defaultdict

zip_path = r"C:\Users\Admin\.gemini\antigravity\brain\4f24257c-f50e-4e3f-bfc3-1a1df5c0cf13\.user_uploaded\media_1794021040675_a0f15dcf.zip"

with zipfile.ZipFile(zip_path, "r") as z:
    infolist = z.infolist()
    
    tree = defaultdict(list)
    root_files = []
    
    for info in infolist:
        parts = info.filename.split('/')
        if len(parts) == 1:
            root_files.append((parts[0], info.file_size))
        else:
            top = parts[0]
            rel = '/'.join(parts[1:])
            tree[top].append((rel, info.file_size))

    print("=== ROOT FILES IN ZIP ===")
    for f, sz in sorted(root_files):
        print(f"  {f:35s} ({sz:>10,} bytes)")
        
    print("\n=== TOP LEVEL FOLDERS IN ZIP ===")
    for top, items in sorted(tree.items()):
        total_sz = sum(sz for _, sz in items)
        print(f"\n[{top}] - {len(items)} files, {total_sz:,} bytes total:")
        for rel, sz in sorted(items)[:10]:
            print(f"    {rel:50s} ({sz:>10,} bytes)")
        if len(items) > 10:
            print(f"    ... and {len(items) - 10} more files")
