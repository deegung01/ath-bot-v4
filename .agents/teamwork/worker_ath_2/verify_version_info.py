import os
import ctypes
from ctypes import wintypes

exe = r"C:\Users\Admin\Documents\local bot trade\bot_ban_moi\06_ma_van_hanh\shell\bin\test_ath.exe"

size = ctypes.windll.version.GetFileVersionInfoSizeW(exe, None)
print("Version info size:", size)
assert size > 0, "No version info!"

data = ctypes.create_string_buffer(size)
assert ctypes.windll.version.GetFileVersionInfoW(exe, 0, size, data), "Failed GetFileVersionInfoW"

def query_value(sub_block):
    buf = ctypes.c_void_p()
    length = wintypes.UINT()
    r = ctypes.windll.version.VerQueryValueW(data, sub_block, ctypes.byref(buf), ctypes.byref(length))
    if r and length.value > 0:
        return ctypes.wstring_at(buf.value)
    return None

keys = [
    "CompanyName",
    "FileDescription",
    "FileVersion",
    "InternalName",
    "LegalCopyright",
    "OriginalFilename",
    "ProductName",
    "ProductVersion"
]

print("=== VERSION INFO DUMP ===")
for k in keys:
    val = query_value(f"\\StringFileInfo\\040904b0\\{k}")
    print(f"{k}: {val}")
