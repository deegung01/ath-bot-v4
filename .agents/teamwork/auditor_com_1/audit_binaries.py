import os
import struct
import hashlib
import ctypes

def inspect_pe(path):
    print(f"=== INSPECTING PE: {path} ===")
    if not os.path.exists(path):
        print("FILE NOT FOUND!")
        return None
    size = os.path.getsize(path)
    print(f"Size: {size:,} bytes ({size / (1024*1024):.2f} MB)")
    
    with open(path, "rb") as f:
        data = f.read()
    
    md5 = hashlib.md5(data).hexdigest()
    sha256 = hashlib.sha256(data).hexdigest()
    print(f"MD5: {md5}")
    print(f"SHA256: {sha256}")
    
    if data[:2] != b"MZ":
        print("FAIL: Missing MZ header")
        return None
    e_lfanew = struct.unpack("<I", data[0x3C:0x40])[0]
    
    if data[e_lfanew:e_lfanew+4] != b"PE\x00\x00":
        print("FAIL: Missing PE signature")
        return None
    
    machine, num_sections, timedate, symtab, num_syms, opt_hdr_size, characteristics = struct.unpack("<HHIIIHH", data[e_lfanew+4:e_lfanew+24])
    machine_name = "x64 (AMD64)" if machine == 0x8664 else ("x86" if machine == 0x14C else f"0x{machine:X}")
    print(f"Machine Architecture: {machine_name}")
    print(f"Section Count: {num_sections}")
    
    opt_offset = e_lfanew + 24
    opt_magic = struct.unpack("<H", data[opt_offset:opt_offset+2])[0]
    magic_name = "PE32+ (64-bit)" if opt_magic == 0x20B else ("PE32 (32-bit)" if opt_magic == 0x10B else f"0x{opt_magic:X}")
    print(f"Magic: {magic_name}")
    
    subsystem = struct.unpack("<H", data[opt_offset+68:opt_offset+70])[0]
    subsys_name = "IMAGE_SUBSYSTEM_WINDOWS_GUI (Native GUI)" if subsystem == 2 else ("IMAGE_SUBSYSTEM_WINDOWS_CUI (Console)" if subsystem == 3 else f"{subsystem}")
    print(f"Subsystem: {subsys_name}")
    
    sec_offset = opt_offset + opt_hdr_size
    sections = []
    print("Sections:")
    for i in range(num_sections):
        s_bytes = data[sec_offset + i*40 : sec_offset + (i+1)*40]
        s_name = s_bytes[:8].decode("latin-1").rstrip("\x00")
        v_size, v_addr, raw_size, raw_ptr = struct.unpack("<IIII", s_bytes[8:24])
        sections.append(s_name)
        print(f"  [{i}] {s_name:<8} VirtSize: 0x{v_size:X} RawSize: 0x{raw_size:X}")
    
    # Check for specific strings/runtime signatures
    has_go_runtime = b"runtime.main" in data or b"runtime.gopanic" in data or b"Go build ID" in data
    has_rust_runtime = b"rust_panic" in data or b"/rustc/" in data or b"core::panicking" in data
    
    print(f"Go runtime signatures detected: {has_go_runtime}")
    print(f"Rust runtime signatures detected: {has_rust_runtime}")
    
    return {
        "size": size,
        "md5": md5,
        "sha256": sha256,
        "machine": machine_name,
        "magic": magic_name,
        "subsystem": subsys_name,
        "sections": sections,
        "has_go": has_go_runtime,
        "has_rust": has_rust_runtime
    }

def inspect_version_info(path):
    print(f"\n=== INSPECTING VERSION INFO & ICONS: {path} ===")
    if not os.path.exists(path):
        print("File does not exist")
        return
    
    # Win32 GetFileVersionInfo
    size = ctypes.windll.version.GetFileVersionInfoSizeW(path, None)
    print(f"VersionInfo Resource Size: {size}")
    if size > 0:
        res = ctypes.create_string_buffer(size)
        ctypes.windll.version.GetFileVersionInfoW(path, 0, size, res)
        
        # Query translation
        for key in ["CompanyName", "FileDescription", "FileVersion", "InternalName", 
                    "LegalCopyright", "OriginalFilename", "ProductName", "ProductVersion"]:
            sub_block = f"\\StringFileInfo\\040904b0\\{key}"
            buf = ctypes.c_void_p()
            buf_len = ctypes.c_uint()
            ret = ctypes.windll.version.VerQueryValueW(res, sub_block, ctypes.byref(buf), ctypes.byref(buf_len))
            if ret and buf.value:
                val = ctypes.wstring_at(buf.value)
                print(f"  {key}: {val}")
            else:
                # Try 040904E4 (Unicode) or 000004b0
                sub_block2 = f"\\StringFileInfo\\000004b0\\{key}"
                ret2 = ctypes.windll.version.VerQueryValueW(res, sub_block2, ctypes.byref(buf), ctypes.byref(buf_len))
                if ret2 and buf.value:
                    val = ctypes.wstring_at(buf.value)
                    print(f"  {key}: {val}")
    
    # ExtractIconExW
    h_lg = ctypes.c_void_p()
    h_sm = ctypes.c_void_p()
    icon_count = ctypes.windll.shell32.ExtractIconExW(path, -1, None, None, 0)
    print(f"Total Icons in PE: {icon_count}")
    if icon_count > 0:
        ctypes.windll.shell32.ExtractIconExW(path, 0, ctypes.byref(h_lg), ctypes.byref(h_sm), 1)
        print(f"Extracted Icon handles -> Large: {h_lg.value}, Small: {h_sm.value}")
        if h_lg.value:
            ctypes.windll.user32.DestroyIcon(h_lg)
        if h_sm.value:
            ctypes.windll.user32.DestroyIcon(h_sm)

print("--------------------------------------------------")
res_go = inspect_pe(r"release\ATH-Bot\ATH-Bot.exe")
inspect_version_info(r"release\ATH-Bot\ATH-Bot.exe")

print("\n--------------------------------------------------")
res_rust = inspect_pe(r"release\ATH-Bot\ath_bot.exe")
res_rust_src = inspect_pe(r"bot_ban_moi\target\release\api.exe")

if res_rust and res_rust_src:
    print("\n=== COMPARING RELEASE ath_bot.exe with COMPILED api.exe ===")
    match_hash = res_rust["sha256"] == res_rust_src["sha256"]
    match_size = res_rust["size"] == res_rust_src["size"]
    print(f"Size match ({res_rust['size']} == {res_rust_src['size']}): {match_size}")
    print(f"SHA256 match ({res_rust['sha256']}): {match_hash}")
