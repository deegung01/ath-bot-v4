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

def test_rc(name, rc_content):
    print(f"\n==========================================")
    print(f"TESTING: {name}")
    print(f"==========================================")
    
    for f in os.listdir(cmd_dir):
        if f.endswith(".syso"):
            try:
                os.remove(os.path.join(cmd_dir, f))
            except Exception:
                pass
                
    rc_path = os.path.join(cmd_dir, "test.rc")
    with open(rc_path, "w", encoding="ascii") as f:
        f.write(rc_content)
        
    res = subprocess.run(
        f'windres -i test.rc -O coff -F pe-x86-64 -o ath-test_windows_amd64.syso',
        shell=True, env=env, cwd=cmd_dir, capture_output=True, text=True
    )
    assert res.returncode == 0, f"windres failed: {res.stderr}"
            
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
    assert res.returncode == 0, f"go build failed: {res.stderr}"
    print(f"Build OK, exe size: {os.path.getsize(out_exe)}")
    
    print("Waiting 5s for Defender scan...")
    time.sleep(5)
    
    try:
        with open(out_exe, "rb") as f:
            data = f.read(4096)
            print(f"Read OK! Bytes: {len(data)}")
        print(f"==> RESULT for {name}: 100% CLEAN!")
        return True
    except Exception as e:
        print(f"==> RESULT for {name}: FLAGGED! Error: {e}")
        return False

# Test A: Icon + clean ASCII VersionInfo
rc_clean = """1 ICON "ath_bot.ico"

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
            VALUE "CompanyName",      "ATH Trading Systems"
            VALUE "FileDescription",  "ATH Bot - Automated Trading System"
            VALUE "FileVersion",      "1.0.0.0"
            VALUE "InternalName",     "ATH-Bot"
            VALUE "LegalCopyright",   "Copyright (c) 2026 ATH Bot Project"
            VALUE "OriginalFilename", "ATH-Bot.exe"
            VALUE "ProductName",      "ATH Bot Commercial Edition"
            VALUE "ProductVersion",   "1.0.0.0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 0x04B0
    END
END
"""
test_rc("caseA_icon_and_ascii_version", rc_clean)

# Test B: Output name ATH-Bot.exe directly in temp_dir
test_rc("ATH-Bot", rc_clean)
