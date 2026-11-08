import os
import zipfile
import zlib

zip_path = r"release\ATH-Bot-v1.0.0-windows-x64.zip"
rel_dir = r"release\ATH-Bot"

print(f"=== AUDITING STANDALONE ZIP PACKAGE: {zip_path} ===")
if not os.path.exists(zip_path):
    print("ZIP FILE DOES NOT EXIST!")
    exit(1)

zip_size = os.path.getsize(zip_path)
print(f"ZIP File Size: {zip_size:,} bytes ({zip_size / (1024*1024):.2f} MB)")

with zipfile.ZipFile(zip_path, "r") as z:
    # Test zip integrity (checks CRC32 of all files)
    bad_file = z.testzip()
    if bad_file:
        print(f"INTEGRITY ERROR: Corrupted file detected in ZIP: {bad_file}")
    else:
        print("CRC32 Verification testzip(): 100% PASSED (No corruption detected)")
    
    infolist = z.infolist()
    print(f"Total entries in ZIP: {len(infolist)}")
    
    total_uncompressed = 0
    total_compressed = 0
    
    print("\nEntries in Archive:")
    print(f"{'Filename':<50} {'CompressSize':>12} {'UncompressSize':>14} {'CRC32':>10}")
    print("-" * 90)
    for info in infolist:
        total_compressed += info.compress_size
        total_uncompressed += info.file_size
        print(f"{info.filename:<50} {info.compress_size:>12,} {info.file_size:>14,} {info.CRC:>10X}")
    
    print("-" * 90)
    print(f"Total Compressed: {total_compressed:,} bytes ({total_compressed / (1024*1024):.2f} MB)")
    print(f"Total Uncompressed: {total_uncompressed:,} bytes ({total_uncompressed / (1024*1024):.2f} MB)")

    # Compare with files in release/ATH-Bot
    print("\n=== VERIFYING ZIP ENTRIES AGAINST release/ATH-Bot FILES ===")
    mismatch = False
    for info in infolist:
        if info.filename.endswith("/"):
            continue
        local_path = os.path.join(rel_dir, info.filename)
        if not os.path.exists(local_path):
            print(f"FAIL: File {info.filename} in ZIP is missing from {rel_dir}")
            mismatch = True
            continue
        
        # Calculate local CRC32
        with open(local_path, "rb") as f:
            local_data = f.read()
        local_crc = zlib.crc32(local_data) & 0xFFFFFFFF
        
        # Read zip data
        with z.open(info.filename) as zf:
            zip_data = zf.read()
        zip_read_crc = zlib.crc32(zip_data) & 0xFFFFFFFF
        
        if local_crc != info.CRC:
            print(f"FAIL CRC MISMATCH for {info.filename}: local=0x{local_crc:X}, zip_hdr=0x{info.CRC:X}")
            mismatch = True
        elif zip_read_crc != info.CRC:
            print(f"FAIL ZIP READ MISMATCH for {info.filename}")
            mismatch = True
        else:
            print(f"OK: {info.filename} matches byte-for-byte (CRC32: 0x{local_crc:X})")

    if not mismatch:
        print("\nALL ZIP ENTRIES 100% IDENTICAL TO release/ATH-Bot DIRECTORY!")
