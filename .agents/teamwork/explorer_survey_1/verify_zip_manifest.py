import zipfile, hashlib

zip_path = r"C:\Users\Admin\.gemini\antigravity\brain\4f24257c-f50e-4e3f-bfc3-1a1df5c0cf13\.user_uploaded\media_1794021040675_a0f15dcf.zip"

with zipfile.ZipFile(zip_path, "r") as z:
    infolist = z.infolist()
    print(f"Total entries in zip: {len(infolist)}")
    
    # Read manifest
    manifest_bytes = z.read("MANIFEST.sha256")
    manifest_text = manifest_bytes.decode("utf-8", errors="replace")
    
    manifest_entries = {}
    for line in manifest_text.splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split("\t")
        sha = parts[0]
        size = int(parts[1])
        wc_l = parts[2]
        rel_path = parts[3]
        manifest_entries[rel_path] = (sha, size, wc_l)
        
    print(f"Manifest total entries: {len(manifest_entries)}")
    
    # Verify all zip entries against manifest
    mismatched = []
    verified_count = 0
    for name, (expected_sha, expected_size, wc_l) in manifest_entries.items():
        if name not in z.namelist():
            mismatched.append((name, "NOT_IN_ZIP"))
            continue
        data = z.read(name)
        if len(data) != expected_size:
            mismatched.append((name, f"SIZE_MISMATCH: zip={len(data)} manifest={expected_size}"))
            continue
        actual_sha = hashlib.sha256(data).hexdigest()
        if actual_sha != expected_sha:
            mismatched.append((name, f"SHA_MISMATCH: zip={actual_sha} manifest={expected_sha}"))
            continue
        verified_count += 1
        
    print(f"Verified files matching MANIFEST.sha256: {verified_count} / {len(manifest_entries)}")
    print(f"Mismatches: {mismatched}")
