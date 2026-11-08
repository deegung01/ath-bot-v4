import os
import subprocess
import time
import ctypes

env = os.environ.copy()
env["PATH"] = r"C:\Users\Admin\mingw64\bin;C:\Users\Admin\go-toolchain\go\bin;" + env.get("PATH", "")
env["CGO_ENABLED"] = "0"

shell_dir = r"C:\Users\Admin\Documents\local bot trade\bot_ban_moi\06_ma_van_hanh\shell"
cmd_dir = os.path.join(shell_dir, "cmd", "ath-shell")
temp_dir = r"C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_ath_2\test_bins"
os.makedirs(temp_dir, exist_ok=True)

def test_combination(name, rc_content):
    print(f"\n==========================================")
    print(f"TESTING: {name}")
    print(f"==========================================")
    
    # 1. Clean syso in cmd_dir
    for f in os.listdir(cmd_dir):
        if f.endswith(".syso"):
            try:
                os.remove(os.path.join(cmd_dir, f))
            except Exception:
                pass
                
    # 2. If rc_content provided, compile syso
    if rc_content:
        rc_path = os.path.join(cmd_dir, "test.rc")
        with open(rc_path, "w", encoding="ascii") as f:
            f.write(rc_content)
        res = subprocess.run(
            f'windres -i test.rc -O coff -F pe-x86-64 -o ath-test_windows_amd64.syso',
            shell=True, env=env, cwd=cmd_dir, capture_output=True, text=True
        )
        if res.returncode != 0:
            print(f"windres failed: {res.stderr}")
            return
            
    out_exe = os.path.join(temp_dir, f"{name}.exe")
    if os.path.exists(out_exe):
        try:
            os.remove(out_exe)
        except Exception:
            pass
            
    res = subprocess.run(
        f'go build -ldflags "-H=windowsgui" -o "{out_exe}" ./cmd/ath-shell',
        shell=True, env=env, cwd=shell_dir, capture_output=True, text=True
    )
    if res.returncode != 0:
        print(f"go build failed: {res.stderr}")
        return
        
    print(f"Build OK, exe size: {os.path.getsize(out_exe)}")
    
    # Wait 3 seconds for Defender real-time scan
    print("Waiting 3s for Defender scan...")
    time.sleep(3)
    
    # Test read access
    try:
        with open(out_exe, "rb") as f:
            data = f.read(4096)
            print(f"Read OK! Bytes: {len(data)}")
        print(f"==> RESULT for {name}: 100% CLEAN!")
    except Exception as e:
        print(f"==> RESULT for {name}: FLAGGED! Error: {e}")

# Case 1: Pure Go (no syso)
test_combination("case1_no_syso", None)

# Case 2: Only Icon
test_combination("case2_only_icon", '1 ICON "ath_bot.ico"\n')

# Case 3: Only minimal VersionInfo
rc_ver = """
1 VERSIONINFO
FILEVERSION 1,0,0,0
PRODUCTVERSION 1,0,0,0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "FileDescription", "ATH Bot"
            VALUE "FileVersion", "1.0.0.0"
            VALUE "ProductName", "ATH Bot"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 0x04B0
    END
END
"""
test_combination("case3_only_version", rc_ver)
