import os
import subprocess
import sys

sys.stdout.reconfigure(encoding='utf-8')

go_exe = r"C:\Users\Admin\go-toolchain\go\bin\go.exe"
cargo_exe = r"C:\Users\Admin\.cargo\bin\cargo.exe"

env = os.environ.copy()
custom_paths = [
    r"C:\Users\Admin\go-toolchain\go\bin",
    r"C:\Users\Admin\.cargo\bin",
    r"C:\Users\Admin\mingw64\bin",
    r"C:\Program Files\nodejs",
    r"C:\Windows\system32",
    r"C:\Windows"
]
env["PATH"] = ";".join(custom_paths) + ";" + env.get("PATH", "")

print("=== 1. RUNNING GO UNIT TESTS ===")
shell_dir = r"C:\Users\Admin\Documents\local bot trade\bot_ban_moi\06_ma_van_hanh\shell"
cmd_go = [go_exe, "test", "./internal/botstate", "./internal/chaincheck", "./internal/dashurl", "./internal/envfile", "./internal/keys", "./internal/paths", "./internal/settings"]
proc_go = subprocess.run(cmd_go, cwd=shell_dir, env=env, capture_output=True, text=True)
print(f"Go test returncode: {proc_go.returncode}")
print(proc_go.stdout)
if proc_go.stderr:
    print("Stderr:\n", proc_go.stderr)

print("\n=== 2. RUNNING CARGO CHECK ON RUST CODEBASE ===")
rust_dir = r"C:\Users\Admin\Documents\local bot trade\bot_ban_moi"
cmd_cargo = [cargo_exe, "check", "--bin", "api"]
proc_c = subprocess.run(cmd_cargo, cwd=rust_dir, env=env, capture_output=True, text=True)
print(f"Cargo check returncode: {proc_c.returncode}")
print(proc_c.stdout)
if proc_c.stderr:
    print("Stderr:\n", proc_c.stderr)
