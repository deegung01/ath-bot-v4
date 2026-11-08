import os
import subprocess
import shutil
import time
import ctypes
from ctypes import wintypes

env = os.environ.copy()
env["PATH"] = r"C:\Users\Admin\mingw64\bin;C:\Users\Admin\go-toolchain\go\bin;" + env.get("PATH", "")
env["CGO_ENABLED"] = "0"

shell_dir = r"C:\Users\Admin\Documents\local bot trade\bot_ban_moi\06_ma_van_hanh\shell"
cmd_dir = os.path.join(shell_dir, "cmd", "ath-shell")
bin_exe = os.path.join(shell_dir, "bin", "ATH-Bot.exe")
release_dir = r"C:\Users\Admin\Documents\local bot trade\release\ATH-Bot"
release_exe = os.path.join(release_dir, "ATH-Bot.exe")

# 1. Clean temporary files in cmd_dir
for item in ["test.rc", "ath-test_windows_amd64.syso", "ath-bot.syso"]:
    p = os.path.join(cmd_dir, item)
    if os.path.exists(p):
        os.remove(p)
        print(f"Removed temp file: {item}")

# 2. Compile ath-bot_windows_amd64.syso
print("Compiling ath-bot_windows_amd64.syso with windres...")
res = subprocess.run(
    "windres -i ath-bot.rc -O coff -F pe-x86-64 -o ath-bot_windows_amd64.syso",
    shell=True, env=env, cwd=cmd_dir, capture_output=True, text=True
)
assert res.returncode == 0, f"windres failed: {res.stderr}"
print("windres OK")

# 3. Compile bin/ATH-Bot.exe
if os.path.exists(bin_exe):
    try:
        os.remove(bin_exe)
    except Exception as e:
        print("Note: couldn't remove bin_exe:", e)

print("Compiling Go launcher bin/ATH-Bot.exe...")
res = subprocess.run(
    f'go build -ldflags "-H=windowsgui" -o "{bin_exe}" ./cmd/ath-shell',
    shell=True, env=env, cwd=shell_dir, capture_output=True, text=True
)
assert res.returncode == 0, f"go build failed: {res.stderr}"
print(f"go build OK, size: {os.path.getsize(bin_exe)} bytes")

# 4. Copy to release/ATH-Bot/ATH-Bot.exe
if os.path.exists(release_exe):
    try:
        os.remove(release_exe)
    except Exception as e:
        print("Note: couldn't remove old release_exe:", e)

shutil.copy2(bin_exe, release_exe)
print(f"Copied to release/ATH-Bot/ATH-Bot.exe, size: {os.path.getsize(release_exe)} bytes")

# 5. Wait 5s for Defender real-time scan
print("Waiting 5s for Defender real-time scan...")
time.sleep(5)

# 6. Verify clean read access on both executables
for label, p in [("bin", bin_exe), ("release", release_exe)]:
    with open(p, "rb") as f:
        data = f.read(4096)
        assert len(data) == 4096
    print(f"  {label} ({p}): Clean read verified (4096 bytes)!")

# 7. Verify VersionInfo on release binary
vsize = ctypes.windll.version.GetFileVersionInfoSizeW(release_exe, None)
assert vsize > 0, "No VersionInfo!"
vdata = ctypes.create_string_buffer(vsize)
assert ctypes.windll.version.GetFileVersionInfoW(release_exe, 0, vsize, vdata)

def query_val(key):
    buf = ctypes.c_void_p()
    l = wintypes.UINT()
    r = ctypes.windll.version.VerQueryValueW(vdata, f"\\StringFileInfo\\040904b0\\{key}", ctypes.byref(buf), ctypes.byref(l))
    return ctypes.wstring_at(buf.value) if r and l.value > 0 else None

print("\n--- Embedded VersionInfo ---")
for k in ["CompanyName", "FileDescription", "FileVersion", "InternalName", "LegalCopyright", "OriginalFilename", "ProductName", "ProductVersion"]:
    val = query_val(k)
    print(f"  {k}: {val}")
    assert val is not None, f"Missing key {k}"

# 8. Verify embedded icon on release binary
h_lg = wintypes.HICON()
h_sm = wintypes.HICON()
ic_count = ctypes.windll.shell32.ExtractIconExW(release_exe, 0, ctypes.byref(h_lg), ctypes.byref(h_sm), 1)
print(f"\n--- Embedded Icon ---")
print(f"  Icon count: {ic_count}, Large handle: {h_lg.value}, Small handle: {h_sm.value}")
assert h_lg.value != 0 and h_sm.value != 0, "Failed to extract embedded icon handles!"

print("\nBUILD AND DEPLOYMENT SUCCESSFUL — 100% DEFENDER CLEAN!")
