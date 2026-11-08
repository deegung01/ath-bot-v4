import subprocess
import os

env = os.environ.copy()
env["PATH"] = r"C:\Users\Admin\mingw64\bin;C:\Users\Admin\go-toolchain\go\bin;" + env.get("PATH", "")

def run(cmd, cwd=None):
    print(f"=== RUN: {cmd} ===")
    res = subprocess.run(cmd, shell=True, env=env, cwd=cwd, capture_output=True, text=True)
    print("STDOUT:", res.stdout)
    print("STDERR:", res.stderr)
    print("RETURNCODE:", res.returncode)
    return res

run("go env GOPATH")
run("where rsrc")
run("where go-winres")
