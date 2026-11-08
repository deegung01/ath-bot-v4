#!/usr/bin/env python3
"""update_manifest.py — Tự động cập nhật MANIFEST.sha256 cho ATH Bot."""

import datetime
import hashlib
import os
import sys

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
if hasattr(sys.stderr, "reconfigure"):
    sys.stderr.reconfigure(encoding="utf-8")

EXCLUDED_DIRS = {".git", "target", "node_modules", "dist", ".gemini", ".agents"}
EXCLUDED_FILES = {"MANIFEST.sha256", "update_manifest.py"}


def count_newlines(file_path):
    try:
        with open(file_path, "rb") as f:
            return f.read().count(b"\n")
    except Exception:
        return 0


def get_sha256_and_size(file_path):
    h = hashlib.sha256()
    size = 0
    with open(file_path, "rb") as f:
        while chunk := f.read(65536):
            h.update(chunk)
            size += len(chunk)
    return h.hexdigest(), size


def generate_manifest(root_dir):
    entries = []
    total_bytes = 0

    for dirpath, dirnames, filenames in os.walk(root_dir):
        # Loại bỏ thư mục loại trừ
        dirnames[:] = [
            d for d in dirnames
            if d not in EXCLUDED_DIRS and not d.startswith(".tmp")
        ]

        for fname in filenames:
            if fname in EXCLUDED_FILES:
                continue
            full_path = os.path.join(dirpath, fname)
            rel_path = os.path.relpath(full_path, root_dir).replace("\\", "/")

            sha256_hex, size = get_sha256_and_size(full_path)
            newlines = count_newlines(full_path)
            total_bytes += size
            entries.append((rel_path, sha256_hex, size, newlines))

    # Sắp xếp danh sách tệp theo thứ tự từ điển
    entries.sort(key=lambda x: x[0])

    now_str = datetime.datetime.now(datetime.timezone.utc).strftime(
        "%Y-%m-%d %H:%M:%S"
    )
    mib = total_bytes / (1024 * 1024)

    manifest_lines = [
        f"# MANIFEST.sha256 — ATH Bot agent-pack; tao {now_str}; {len(entries)} tep; {total_bytes} bytes ({mib:.2f} MiB)",
        "# dinh dang cac dong du lieu: sha256\tkich_thuoc_byte\tso_dong_n\tduong_dan_tuong_doi",
        "# 'so_dong' = so byte '\\n' (tuong duong `wc -l`); voi tep NHI PHAN (.png) con so nay vo nghia.",
    ]

    for rel_path, sha, size, nl in entries:
        manifest_lines.append(f"{sha}\t{size}\t{nl}\t{rel_path}")

    manifest_path = os.path.join(root_dir, "MANIFEST.sha256")
    with open(manifest_path, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(manifest_lines) + "\n")

    print(
        f"✅ Đã tạo lại MANIFEST.sha256 thành công: {len(entries)} tệp, {total_bytes} bytes"
    )


if __name__ == "__main__":
    root = sys.argv[1] if len(sys.argv) > 1 else "."
    generate_manifest(root)
