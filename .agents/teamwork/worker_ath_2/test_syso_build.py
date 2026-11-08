import os
import subprocess
import ctypes

env = os.environ.copy()
env["PATH"] = r"C:\Users\Admin\mingw64\bin;C:\Users\Admin\go-toolchain\go\bin;" + env.get("PATH", "")

def run(cmd, cwd=None):
    print(f"=== RUN: {cmd} ===")
    res = subprocess.run(cmd, shell=True, env=env, cwd=cwd, capture_output=True, text=True)
    print("STDOUT:", res.stdout.strip())
    print("STDERR:", res.stderr.strip())
    print("RETURNCODE:", res.returncode)
    return res

shell_dir = r"C:\Users\Admin\Documents\local bot trade\bot_ban_moi\06_ma_van_hanh\shell"
cmd_dir = os.path.join(shell_dir, "cmd", "ath-shell")

# Clean existing syso
for f in ["ath-bot.syso", "ath-bot_windows_amd64.syso"]:
    p = os.path.join(cmd_dir, f)
    if os.path.exists(p):
        os.remove(p)

# Generate single syso with windres
run("windres -i ath-bot.rc -O coff -F pe-x86-64 -o ath-bot_windows_amd64.syso", cwd=cmd_dir)

env["CGO_ENABLED"] = "0"
out_exe = os.path.join(shell_dir, "bin", "test_ath.exe")
if os.path.exists(out_exe):
    os.remove(out_exe)

run(f'go build -ldflags "-H=windowsgui" -o "{out_exe}" ./cmd/ath-shell', cwd=shell_dir)

if os.path.exists(out_exe):
    size = os.path.getsize(out_exe)
    print("EXE size:", size)
    ver_size = ctypes.windll.version.GetFileVersionInfoSizeW(out_exe, None)
    print("GetFileVersionInfoSizeW:", ver_size)
    try:
        with open(out_exe, "rb") as f:
            data = f.read(1024)
            print("Successfully read bytes:", len(data))
    except Exception as e:
        print("Read error:", e)
else:
    print("EXE NOT CREATED")
