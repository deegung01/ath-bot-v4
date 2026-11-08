import os
import subprocess
import shutil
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

print("1. Compiling Windows resource syso...")
res = subprocess.run(
    "windres -i ath-bot.rc -O coff -F pe-x86-64 -o ath-bot_windows_amd64.syso",
    shell=True, env=env, cwd=cmd_dir, capture_output=True, text=True
)
print("windres returncode:", res.returncode)
assert res.returncode == 0, f"windres failed: {res.stderr}"

print("2. Compiling Go binary ATH-Bot.exe...")
if os.path.exists(bin_exe):
    os.remove(bin_exe)

res = subprocess.run(
    f'go build -ldflags "-H=windowsgui" -o "{bin_exe}" ./cmd/ath-shell',
    shell=True, env=env, cwd=shell_dir, capture_output=True, text=True
)
print("go build returncode:", res.returncode)
if res.returncode != 0:
    print("STDOUT:", res.stdout)
    print("STDERR:", res.stderr)
assert res.returncode == 0, f"go build failed: {res.stderr}"

print("3. Checking binary existence and size...")
assert os.path.exists(bin_exe), "bin/ATH-Bot.exe does not exist"
size = os.path.getsize(bin_exe)
print(f"bin/ATH-Bot.exe size: {size} bytes")

print("4. Testing clean read access (Defender check)...")
with open(bin_exe, "rb") as f:
    chunk = f.read(4096)
    assert len(chunk) == 4096, "Failed to read 4KB"
print("Clean read access: 100% OK")

print("5. Verifying embedded VersionInfo...")
vsize = ctypes.windll.version.GetFileVersionInfoSizeW(bin_exe, None)
print("Version info size:", vsize)
assert vsize > 0, "No version info!"

data = ctypes.create_string_buffer(vsize)
assert ctypes.windll.version.GetFileVersionInfoW(bin_exe, 0, vsize, data)

def query_val(key):
    buf = ctypes.c_void_p()
    l = wintypes.UINT()
    r = ctypes.windll.version.VerQueryValueW(data, f"\\StringFileInfo\\040904b0\\{key}", ctypes.byref(buf), ctypes.byref(l))
    return ctypes.wstring_at(buf.value) if r and l.value > 0 else None

for k in ["CompanyName", "FileDescription", "FileVersion", "InternalName", "ProductName"]:
    print(f"  {k}: {query_val(k)}")

print("6. Verifying embedded icon...")
h_lg = wintypes.HICON()
h_sm = wintypes.HICON()
icons = ctypes.windll.shell32.ExtractIconExW(bin_exe, 0, ctypes.byref(h_lg), ctypes.byref(h_sm), 1)
print(f"Extracted icons: {icons}, Large handle: {h_lg.value}, Small handle: {h_sm.value}")
assert h_lg.value != 0, "No valid icon handle!"

print("7. Copying ATH-Bot.exe to release directory...")
os.makedirs(release_dir, exist_ok=True)
if os.path.exists(release_exe):
    os.remove(release_exe)
shutil.copy2(bin_exe, release_exe)
assert os.path.exists(release_exe), "Failed to copy to release"
print(f"release/ATH-Bot/ATH-Bot.exe size: {os.path.getsize(release_exe)} bytes")

print("8. Testing clean read on release/ATH-Bot/ATH-Bot.exe...")
with open(release_exe, "rb") as f:
    chunk = f.read(4096)
    assert len(chunk) == 4096, "Failed to read release binary"
print("Release binary clean read: 100% OK!")
