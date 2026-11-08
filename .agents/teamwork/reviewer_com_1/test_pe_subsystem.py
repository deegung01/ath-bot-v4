import struct
import sys
import ctypes
from ctypes import wintypes

exe_path = r"release\ATH-Bot\ATH-Bot.exe"

with open(exe_path, "rb") as f:
    dos = f.read(64)
    if dos[:2] != b"MZ":
        print("Not an MZ executable")
        sys.exit(1)
    e_lfanew = struct.unpack("<I", dos[0x3C:0x40])[0]
    f.seek(e_lfanew)
    pe_sig = f.read(4)
    if pe_sig != b"PE\x00\x00":
        print("Invalid PE signature")
        sys.exit(1)
    file_header = f.read(20)
    machine, num_sections, timedate, symtab, num_sym, opt_hdr_size, characteristics = struct.unpack("<HHIIIHH", file_header)
    opt_header = f.read(opt_hdr_size)
    opt_magic = struct.unpack("<H", opt_header[:2])[0]
    is_64 = (opt_magic == 0x20b)
    # For PE32+ (64-bit), Subsystem is at offset 68 (0x44)
    subsystem = struct.unpack("<H", opt_header[68:70])[0]
    subsystem_str = {1: "NATIVE", 2: "WINDOWS_GUI (No Console)", 3: "WINDOWS_CUI (Console)"}.get(subsystem, f"UNKNOWN ({subsystem})")
    
    print(f"PE Architecture: {'PE32+ (x64)' if is_64 else 'PE32 (x86)'}")
    print(f"Subsystem: {subsystem} -> {subsystem_str}")
    assert subsystem == 2, f"Expected subsystem 2 (WINDOWS_GUI), got {subsystem}"

# Win32 VersionInfo verification via ctypes
kernel32 = ctypes.windll.kernel32
version = ctypes.windll.version

size = version.GetFileVersionInfoSizeW(exe_path, None)
print(f"GetFileVersionInfoSizeW: {size} bytes")
assert size > 0, "No VersionInfo resource found!"

res_buf = ctypes.create_string_buffer(size)
ok = version.GetFileVersionInfoW(exe_path, 0, size, res_buf)
assert ok, "GetFileVersionInfoW failed"

ver_strings = [
    "CompanyName", "FileDescription", "FileVersion", "InternalName",
    "LegalCopyright", "OriginalFilename", "ProductName", "ProductVersion"
]

print("--- Embedded VersionInfo ---")
for key in ver_strings:
    sub_block = f"\\StringFileInfo\\040904b0\\{key}"
    ptr = ctypes.c_void_p()
    len_val = wintypes.UINT()
    ret = version.VerQueryValueW(res_buf, sub_block, ctypes.byref(ptr), ctypes.byref(len_val))
    if ret and ptr.value:
        val = ctypes.wstring_at(ptr.value, len_val.value - 1)
        print(f"  {key}: {val}")
    else:
        print(f"  {key}: <MISSING>")

# Win32 Icon verification via ExtractIconExW
shell32 = ctypes.windll.shell32
h_lg = wintypes.HICON()
h_sm = wintypes.HICON()
icon_count = shell32.ExtractIconExW(exe_path, -1, None, None, 0)
print(f"Total icons embedded in PE: {icon_count}")
assert icon_count > 0, "No embedded icons found in PE!"

shell32.ExtractIconExW(exe_path, 0, ctypes.byref(h_lg), ctypes.byref(h_sm), 1)
print(f"First icon handle (large: {h_lg.value}, small: {h_sm.value})")
assert h_lg.value is not None and h_lg.value != 0, "Failed to extract large icon"
assert h_sm.value is not None and h_sm.value != 0, "Failed to extract small icon"

print("PE Verification: 100% SUCCESS!")
