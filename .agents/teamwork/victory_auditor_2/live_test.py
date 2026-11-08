import subprocess
import time
import urllib.request
import urllib.error
import json
import os
import signal

release_dir = r'C:\Users\Admin\Documents\local bot trade\release\ATH-Bot'
exe_path = os.path.join(release_dir, 'ath_bot.exe')

print(f"Testing release binary: {exe_path}")
assert os.path.exists(exe_path), "ath_bot.exe does not exist"

# Spawn process with working dir = release_dir
proc = subprocess.Popen(
    [exe_path],
    cwd=release_dir,
    stdout=subprocess.PIPE,
    stderr=subprocess.PIPE,
    text=True
)

print(f"Spawned ath_bot.exe (PID: {proc.pid})")

try:
    # Wait for readiness signal or port 8787
    ready = False
    for attempt in range(15):
        time.sleep(1)
        try:
            req = urllib.request.Request("http://127.0.0.1:8787/health")
            with urllib.request.urlopen(req, timeout=2) as resp:
                status_code = resp.getcode()
                body = resp.read().decode('utf-8')
                print(f"Attempt {attempt+1}: /health responded HTTP {status_code}: {body}")
                if status_code == 200:
                    ready = True
                    break
        except Exception as e:
            print(f"Attempt {attempt+1}: waiting for server ({e})")
            if proc.poll() is not None:
                out, err = proc.communicate()
                print(f"Process terminated early with code {proc.returncode}!")
                print(f"STDOUT:\n{out}")
                print(f"STDERR:\n{err}")
                break

    assert ready, "ath_bot.exe did not become ready within 15 seconds"

    # Test 1: GET / (Dashboard HTML)
    req_dash = urllib.request.Request("http://127.0.0.1:8787/")
    with urllib.request.urlopen(req_dash, timeout=3) as resp:
        html = resp.read().decode('utf-8')
        assert resp.getcode() == 200, f"Expected 200 on /, got {resp.getcode()}"
        assert "<title>" in html or "ATH Bot" in html or "id=\"root\"" in html, f"Index HTML unexpected: {html[:200]}"
        print(f"TEST PASS: GET / -> HTTP 200 (HTML length {len(html)} bytes, contains root element)")

    # Test 2: GET static assets
    req_asset = urllib.request.Request("http://127.0.0.1:8787/assets/index-977eio6E.css")
    with urllib.request.urlopen(req_asset, timeout=3) as resp:
        css = resp.read().decode('utf-8')
        assert resp.getcode() == 200, f"Expected 200 on css asset, got {resp.getcode()}"
        print(f"TEST PASS: GET /assets/...css -> HTTP 200 ({len(css)} bytes)")

    # Test 3: GET /api/status without token (should be 401 Unauthorized per security rule)
    try:
        req_unauth = urllib.request.Request("http://127.0.0.1:8787/api/status")
        urllib.request.urlopen(req_unauth, timeout=3)
        print("FAIL: /api/status without token returned 200!")
    except urllib.error.HTTPError as e:
        print(f"TEST PASS: /api/status without token returned expected HTTP {e.code} ({e.reason})")

    # Test 4: GET /api/status with token
    token = "ath_prod_token_8787_local"
    req_auth = urllib.request.Request("http://127.0.0.1:8787/api/status", headers={"Authorization": f"Bearer {token}"})
    with urllib.request.urlopen(req_auth, timeout=5) as resp:
        assert resp.getcode() == 200
        status_json = json.loads(resp.read().decode('utf-8'))
        print(f"TEST PASS: /api/status with token returned HTTP 200: mode={status_json.get('mode')}")

finally:
    print("Terminating ath_bot.exe...")
    proc.terminate()
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()
    print("ath_bot.exe cleanly terminated.")
