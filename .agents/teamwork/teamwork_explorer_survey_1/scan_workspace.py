import os
import sys
import json
import pathlib

root = pathlib.Path(r"C:\Users\Admin\Documents\local bot trade")

def scan():
    top_level_items = []
    for item in sorted(root.iterdir()):
        if item.name.startswith(".agents"):
            continue
        is_dir = item.is_dir()
        size = 0
        file_count = 0
        if is_dir:
            try:
                for p in item.rglob('*'):
                    if p.is_file():
                        file_count += 1
                        try:
                            size += p.stat().st_size
                        except Exception:
                            pass
            except Exception as e:
                pass
        else:
            try:
                size = item.stat().st_size
            except Exception:
                pass
            file_count = 1
        top_level_items.append({
            "name": item.name,
            "is_dir": is_dir,
            "size_mb": round(size / (1024 * 1024), 2),
            "file_count": file_count
        })

    print(json.dumps(top_level_items, indent=2))

if __name__ == "__main__":
    scan()
