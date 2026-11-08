import os
import zipfile
import tempfile
import shutil
import hashlib

zip_path = r"release\ATH-Bot-v1.0.0-windows-x64.zip"

assert os.path.exists(zip_path), f"Distribution archive not found at {zip_path}"
file_size = os.path.getsize(zip_path)
print(f"Archive path: {zip_path}")
print(f"Archive file size: {file_size:,} bytes ({file_size / (1024*1024):.2f} MB)")
assert file_size > 10 * 1024 * 1024, f"File size too small: {file_size}"

with zipfile.ZipFile(zip_path, 'r') as z:
    # Test zip CRC integrity
    bad_file = z.testzip()
    assert bad_file is None, f"Corrupted file in zip: {bad_file}"
    print("Zip CRC32 integrity check: PASSED (zero corruptions)")

    infolist = z.infolist()
    print(f"Total entries in archive: {len(infolist)}")
    total_uncompressed = sum(info.file_size for info in infolist)
    print(f"Total uncompressed payload size: {total_uncompressed:,} bytes ({total_uncompressed / (1024*1024):.2f} MB)")

    print("\n--- Archive Manifest ---")
    names = []
    for info in infolist:
        ratio = (1.0 - info.compress_size / info.file_size) * 100 if info.file_size > 0 else 0
        print(f"  {info.filename:40} Size: {info.file_size:10,d} bytes | Comp: {info.compress_size:10,d} ({ratio:4.1f}%)")
        names.append(info.filename.replace("\\", "/"))

    # Required files check inside the archive
    expected_files = [
        "ATH-Bot.exe",
        "ath_bot.exe",
        "dashboard/dist/index.html",
        ".env",
        "ath_bot.ico",
        "Tao_Shortcut_Desktop.vbs",
        "Tao_Shortcut_Desktop.ps1",
        "allowlist.arbitrum.json",
        "HUONG_DAN_SU_DUNG.txt"
    ]

    for req in expected_files:
        # Check either directly or with ATH-Bot/ prefix
        found = any(req in n for n in names)
        assert found, f"Required file '{req}' missing from archive!"
        print(f"  [OK] Verified present in zip: {req}")

print("\nArchive verification: 100% SUCCESS!")
