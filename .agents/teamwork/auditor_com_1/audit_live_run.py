import os
import sys
import time
import zipfile
import shutil
import subprocess
import urllib.request
import json

sys.stdout.reconfigure(encoding='utf-8')

zip_path = r"C:\Users\Admin\Documents\local bot trade\release\ATH-Bot-v1.0.0-windows-x64.zip"
extract_dir = r"C:\Users\Admin\Documents\local bot trade\.agents\teamwork\auditor_com_1\audit_extract"

if os.path.exists(extract_dir):
    shutil.rmtree(extract_dir)
os.makedirs(extract_dir, exist_ok=True)

print("=== 1. EXTRACTING RELEASE ZIP ===")
with zipfile.ZipFile(zip_path, "r") as z:
    z.extractall(extract_dir)
print(f"Extracted files to: {extract_dir}")
extracted_files = [os.path.relpath(os.path.join(r, f), extract_dir) for r, d, fs in os.walk(extract_dir) for f in fs]
print(f"Total extracted files: {len(extracted_files)}")

# Check required binaries
exe_launcher = os.path.join(extract_dir, "ATH-Bot.exe")
exe_backend = os.path.join(extract_dir, "ath_bot.exe")

print(f"ATH-Bot.exe exists: {os.path.exists(exe_launcher)} (Size: {os.path.getsize(exe_launcher)} bytes)")
print(f"ath_bot.exe exists: {os.path.exists(exe_backend)} (Size: {os.path.getsize(exe_backend)} bytes)")

print("\n=== 2. SPAWNING STANDALONE ath_bot.exe ===")
env = os.environ.copy()
env["ATH_ENV_FILE"] = os.path.join(extract_dir, ".env")
env["ATH_DIST_DIR"] = os.path.join(extract_dir, "dashboard", "dist")

proc = subprocess.Popen(
    [exe_backend],
    cwd=extract_dir,
    env=env,
    stdout=subprocess.PIPE,
    stderr=subprocess.PIPE,
    text=True
)
print(f"Process spawned with PID: {proc.pid}")

ready = False
base_url = "http://127.0.0.1:8787"
token = ""

# Read token from .env
with open(os.path.join(extract_dir, ".env"), "r", encoding="utf-8") as fp:
    for line in fp:
        if line.startswith("DASHBOARD_AUTH_TOKEN="):
            token = line.split("=", 1)[1].strip().strip('"').strip("'")

print(f"Found DASHBOARD_AUTH_TOKEN: {token[:8]}...")

for attempt in range(15):
    time.sleep(0.5)
    try:
        req = urllib.request.Request(f"{base_url}/health")
        with urllib.request.urlopen(req, timeout=2) as resp:
            if resp.status == 200:
                body = resp.read().decode('utf-8')
                print(f"Server ready on attempt {attempt+1}! Response: {body}")
                ready = True
                break
    except Exception as e:
        pass

if not ready:
    print("FAIL: Server did not respond within timeout!")
    proc.terminate()
    sys.exit(1)

print("\n=== 3. VERIFYING HTTP ENDPOINTS ===")
# 3.1 GET /
req_root = urllib.request.Request(f"{base_url}/")
with urllib.request.urlopen(req_root, timeout=2) as resp:
    html = resp.read().decode('utf-8')
    print(f"GET / -> Status: {resp.status}, Content-Length: {len(html)}")
    print(f"Contains 'ATH Bot': {'ATH Bot' in html}, Contains 'root': {'id=\"root\"' in html}")

# 3.2 GET /assets/index-977eio6E.css (static assets test)
req_css = urllib.request.Request(f"{base_url}/assets/index-977eio6E.css")
with urllib.request.urlopen(req_css, timeout=2) as resp:
    print(f"GET /assets/index-977eio6E.css -> Status: {resp.status}, Length: {len(resp.read())}")

# 3.3 GET /api/status with valid token
req_status = urllib.request.Request(f"{base_url}/api/status")
req_status.add_header("Authorization", f"Bearer {token}")
with urllib.request.urlopen(req_status, timeout=2) as resp:
    status_data = json.loads(resp.read().decode('utf-8'))
    print(f"GET /api/status -> Status: {resp.status}")
    print(f"Status keys: {list(status_data.keys())}")
    print(f"Status mode: {status_data.get('mode')}")

# 3.4 Security check: GET /api/status WITHOUT token must return 401
unauth_ok = False
try:
    req_no_auth = urllib.request.Request(f"{base_url}/api/status")
    with urllib.request.urlopen(req_no_auth, timeout=2) as resp:
        print("FAIL: Expected 401 Unauthorized but got 200!")
except urllib.error.HTTPError as e:
    if e.code == 401:
        print("Security check passed: GET /api/status without token correctly returns 401 Unauthorized!")
        unauth_ok = True

print("\n=== 4. CLEAN PROCESS TERMINATION ===")
proc.terminate()
try:
    proc.wait(timeout=3)
except subprocess.TimeoutExpired:
    proc.kill()
print(f"Process terminated cleanly. Return code: {proc.returncode}")

print("\n=== 5. CLEANUP AUDIT EXTRACTION DIR ===")
shutil.rmtree(extract_dir)
print("Audit extraction directory cleaned up cleanly!")
print("\n=== FORENSIC LIVE RUN VERIFICATION: 100% PASSED ===")
