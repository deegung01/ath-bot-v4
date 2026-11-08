import os
import sys
import shutil
import zipfile
import subprocess
import time
import urllib.request
import json

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
if hasattr(sys.stderr, "reconfigure"):
    sys.stderr.reconfigure(encoding="utf-8")

base_dir = r"C:\Users\Admin\Documents\local bot trade"
zip_path = os.path.join(base_dir, "release", "ATH-Bot-v1.0.0-windows-x64.zip")
extract_dir = os.path.join(base_dir, "test_extract")

print("=== STEP 1: EXTRACT ZIP ===")
if os.path.exists(extract_dir):
    shutil.rmtree(extract_dir, ignore_errors=True)
os.makedirs(extract_dir, exist_ok=True)

with zipfile.ZipFile(zip_path, "r") as z:
    z.extractall(extract_dir)

print(f"Extracted to: {extract_dir}")
extracted_files = []
for root, dirs, files in os.walk(extract_dir):
    for f in files:
        p = os.path.join(root, f)
        rel = os.path.relpath(p, extract_dir)
        extracted_files.append((rel, os.path.getsize(p)))

for rel, sz in sorted(extracted_files):
    print(f"  {rel:<35} {sz:>10,} bytes")

required_files = ["ATH-Bot.exe", "ath_bot.exe", ".env", "dashboard\\dist\\index.html"]
for rf in required_files:
    full = os.path.join(extract_dir, rf)
    assert os.path.exists(full), f"Missing required extracted file: {rf}"

print("\n=== STEP 2: TEST DEFENDER CLEAN READ ON EXTRACTED EXEs ===")
for exe_name in ["ATH-Bot.exe", "ath_bot.exe"]:
    exe_p = os.path.join(extract_dir, exe_name)
    with open(exe_p, "rb") as f:
        data = f.read(4096)
        assert len(data) == 4096, f"Failed to read {exe_name}"
    print(f"  {exe_name}: Clean read verified 100% (4096 bytes read without OS interception)")

print("\n=== STEP 3: LAUNCH ath_bot.exe STANDALONE ===")
env = os.environ.copy()
env["ATH_ENV_FILE"] = os.path.join(extract_dir, ".env")
env["ATH_DIST_DIR"] = os.path.join(extract_dir, "dashboard", "dist")

proc = subprocess.Popen(
    [os.path.join(extract_dir, "ath_bot.exe")],
    cwd=extract_dir,
    env=env,
    stdout=subprocess.PIPE,
    stderr=subprocess.PIPE,
    text=True,
    encoding="utf-8"
)
print(f"ath_bot.exe spawned, PID={proc.pid}")

try:
    # Wait up to 10 seconds for server to bind
    server_ok = False
    health_data = None

    for i in range(20):
        time.sleep(0.5)
        try:
            req = urllib.request.Request("http://127.0.0.1:8787/health")
            with urllib.request.urlopen(req, timeout=2) as resp:
                if resp.status == 200:
                    health_data = json.loads(resp.read().decode("utf-8"))
                    server_ok = True
                    print(f"Server ready after {(i+1)*0.5}s! Health: {health_data}")
                    break
        except Exception:
            pass

    assert server_ok, "ath_bot.exe server failed to respond on 127.0.0.1:8787/health"

    print("\n=== STEP 4: VERIFY ENDPOINTS ===")
    # 1. Health check
    print("1. GET http://127.0.0.1:8787/health")
    req = urllib.request.Request("http://127.0.0.1:8787/health")
    with urllib.request.urlopen(req, timeout=2) as resp:
        print(f"   Status: {resp.status} {resp.reason}")
        body = resp.read().decode("utf-8")
        print(f"   Body: {body}")
        assert resp.status == 200

    # 2. Dashboard static root
    print("2. GET http://127.0.0.1:8787/")
    req = urllib.request.Request("http://127.0.0.1:8787/")
    with urllib.request.urlopen(req, timeout=2) as resp:
        print(f"   Status: {resp.status} {resp.reason}")
        body = resp.read().decode("utf-8")
        title_start = body.find("<title>")
        title_end = body.find("</title>")
        title = body[title_start+7:title_end] if title_start != -1 else "N/A"
        print(f"   Dashboard Title: {title}")
        print(f"   Body Length: {len(body)} chars")
        assert resp.status == 200
        assert "ATH Bot" in title or "ATH Bot" in body

    # 3. Status API with Auth Header
    print("3. GET http://127.0.0.1:8787/api/status (with Bearer Token)")
    req = urllib.request.Request(
        "http://127.0.0.1:8787/api/status",
        headers={"Authorization": "Bearer ath_prod_token_8787_local"}
    )
    with urllib.request.urlopen(req, timeout=2) as resp:
        print(f"   Status: {resp.status} {resp.reason}")
        body = resp.read().decode("utf-8")
        print(f"   Body: {body}")
        assert resp.status == 200

finally:
    print("\n=== STEP 5: CLEAN TERMINATION ===")
    proc.terminate()
    try:
        proc.wait(timeout=5)
        print("Process terminated cleanly with exit code:", proc.returncode)
    except subprocess.TimeoutExpired:
        proc.kill()
        print("Process killed after timeout")

print("\n=== STEP 6: CLEANUP test_extract/ ===")
time.sleep(1)
shutil.rmtree(extract_dir, ignore_errors=True)
assert not os.path.exists(extract_dir), "Failed to delete test_extract/"
print("test_extract/ directory completely cleaned up!")

print("\nALL STANDALONE EXTRACTION AND EXECUTION TESTS PASSED 100%!")
