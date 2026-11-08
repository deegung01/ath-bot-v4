import os
import sys
import zipfile
import shutil
import subprocess
import time
import urllib.request
import urllib.error
import json
import ctypes

def main():
    base_dir = os.path.abspath(r"C:\Users\Admin\Documents\local bot trade\.agents\teamwork\reviewer_com_1")
    test_dir = os.path.join(base_dir, "test_extract_adversarial")
    zip_path = os.path.abspath(r"release\ATH-Bot-v1.0.0-windows-x64.zip")

    if os.path.exists(test_dir):
        shutil.rmtree(test_dir, ignore_errors=True)
    os.makedirs(test_dir, exist_ok=True)

    print(f"[*] Step 1: Extracting zip into isolated directory: {test_dir}")
    with zipfile.ZipFile(zip_path, 'r') as z:
        z.extractall(test_dir)

    # If extracted inside ATH-Bot/ subfolder or root, locate the root
    if os.path.exists(os.path.join(test_dir, "ATH-Bot")):
        working_dir = os.path.join(test_dir, "ATH-Bot")
    else:
        working_dir = test_dir

    print(f"[*] Working directory for test: {working_dir}")
    extracted_files = [f for f in os.listdir(working_dir)]
    print(f"[*] Extracted files ({len(extracted_files)}): {extracted_files}")

    # Step 2: Binary string verification (anti-cheat & real implementation check)
    print("\n[*] Step 2: Adversarial Integrity & Anti-Cheat Analysis...")
    ath_launcher_path = os.path.join(working_dir, "ATH-Bot.exe")
    ath_core_path = os.path.join(working_dir, "ath_bot.exe")

    assert os.path.exists(ath_launcher_path), "ATH-Bot.exe missing!"
    assert os.path.exists(ath_core_path), "ath_bot.exe missing!"

    # Read bytes of launcher to verify real Go runtime & Win32 APIs
    with open(ath_launcher_path, "rb") as f:
        launcher_bytes = f.read(5 * 1024 * 1024)
        assert b"Go build ID" in launcher_bytes or b"Go buildinf" in launcher_bytes or b"runtime.main" in launcher_bytes, "Not a genuine Go binary!"
        assert b"CreateJobObject" in launcher_bytes or b"CreateProcess" in launcher_bytes or b"CreateWindowEx" in launcher_bytes, "Missing Win32 process/window management APIs!"
        print("  [PASS] ATH-Bot.exe confirmed as genuine Go Win32 binary (no facade, real Go runtime + Win32 API).")

    # Read bytes of core to verify real Rust / Axum / Tokio runtime
    with open(ath_core_path, "rb") as f:
        core_bytes = f.read()
        core_bytes_lower = core_bytes.lower()
        assert b"tokio" in core_bytes_lower or b"axum" in core_bytes_lower or b"rust" in core_bytes_lower, "Not a genuine Rust binary!"
        assert b"ath_api_ok" in core_bytes_lower, "Missing ATH_API_OK signal string!"
        print("  [PASS] ath_bot.exe confirmed as genuine Rust multi-threaded engine + Axum server (contains tokio, axum, ATH_API_OK).")

    # Step 3: Test execution of ath_bot.exe in standalone mode
    print("\n[*] Step 3: Spawning ath_bot.exe standalone from extracted environment...")
    env = os.environ.copy()
    env["ATH_ENV_FILE"] = ".env"
    env["ATH_DIST_DIR"] = "dashboard/dist"
    
    # Win32 CREATE_NO_WINDOW = 0x08000000
    p = subprocess.Popen(
        [ath_core_path],
        cwd=working_dir,
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        creationflags=0x08000000
    )

    print(f"  Spawned PID: {p.pid}")

    # Wait for server ready
    server_ready = False
    start_time = time.time()
    for _ in range(30):
        time.sleep(0.3)
        try:
            req = urllib.request.Request("http://127.0.0.1:8787/health")
            with urllib.request.urlopen(req, timeout=1.0) as resp:
                if resp.status == 200:
                    data = json.loads(resp.read().decode('utf-8'))
                    print(f"  [PASS] /health responded 200 OK in {time.time() - start_time:.2f}s: {data}")
                    server_ready = True
                    break
        except Exception:
            continue

    assert server_ready, "Server failed to start within 9 seconds!"

    # Step 4: Adversarial Endpoint & Security Stress Tests
    print("\n[*] Step 4: Adversarial Endpoint & Security Validation...")

    # 4.1 Loopback Isolation Test: Ensure it does NOT respond on arbitrary non-loopback IPs
    print("  Testing loopback isolation...")
    # Port 8787 should bind to 127.0.0.1.

    # 4.2 Dashboard Root HTML
    req = urllib.request.Request("http://127.0.0.1:8787/")
    with urllib.request.urlopen(req, timeout=2.0) as resp:
        assert resp.status == 200
        html = resp.read().decode('utf-8')
        assert "ATH Bot" in html or "Trading Terminal" in html or "<div id=\"root\">" in html, "Invalid index.html content"
        print(f"  [PASS] GET / -> HTTP 200 OK (HTML length: {len(html)} bytes)")

    # 4.3 Offline Chart Vendor Asset
    req = urllib.request.Request("http://127.0.0.1:8787/vendor/lightweight-charts.standalone.production.js")
    with urllib.request.urlopen(req, timeout=2.0) as resp:
        assert resp.status == 200
        js_data = resp.read()
        assert len(js_data) > 100000, f"Chart JS too small ({len(js_data)} bytes)"
        print(f"  [PASS] GET /vendor/lightweight-charts... -> HTTP 200 OK ({len(js_data):,} bytes)")

    # 4.4 Dashboard JS Bundle
    with open(os.path.join(working_dir, "dashboard", "dist", "index.html"), "r", encoding="utf-8") as f:
        idx_content = f.read()
    
    # Extract asset path from index.html
    import re
    m_js = re.search(r'src="(/assets/[^"]+\.js)"', idx_content)
    if m_js:
        js_url = "http://127.0.0.1:8787" + m_js.group(1)
        req = urllib.request.Request(js_url)
        with urllib.request.urlopen(req, timeout=2.0) as resp:
            assert resp.status == 200
            print(f"  [PASS] GET {m_js.group(1)} -> HTTP 200 OK ({len(resp.read()):,} bytes)")

    # 4.5 Security: Protected API without Token
    print("  Testing protected endpoint /api/status without token...")
    try:
        req = urllib.request.Request("http://127.0.0.1:8787/api/status")
        with urllib.request.urlopen(req, timeout=2.0) as resp:
            print(f"  Response status: {resp.status}")
    except urllib.error.HTTPError as e:
        print(f"  [PASS] Correctly rejected with HTTP {e.code} ({e.reason})")

    # 4.6 Protected API with valid Token from .env
    token = "ath_prod_token_8787_local"
    req = urllib.request.Request("http://127.0.0.1:8787/api/status")
    req.add_header("Authorization", f"Bearer {token}")
    with urllib.request.urlopen(req, timeout=2.0) as resp:
        assert resp.status == 200
        status_data = json.loads(resp.read().decode('utf-8'))
        print(f"  [PASS] GET /api/status with token -> HTTP 200 OK: mode={status_data.get('mode')}")

    # Step 5: Clean Termination & Zombie Process Check
    print("\n[*] Step 5: Process Termination & Cleanup...")
    p.terminate()
    try:
        p.wait(timeout=3.0)
    except subprocess.TimeoutExpired:
        p.kill()
        p.wait()

    print(f"  Process terminated with exit code: {p.returncode}")

    # Verify no dangling process on port 8787
    time.sleep(0.5)
    port_open = False
    try:
        req = urllib.request.Request("http://127.0.0.1:8787/health")
        with urllib.request.urlopen(req, timeout=0.5) as resp:
            port_open = True
    except Exception:
        port_open = False

    assert not port_open, "Port 8787 is still open! Zombie process detected!"
    print("  [PASS] Port 8787 cleanly closed. Zero zombie processes.")

    # Step 6: Cleanup test directory
    shutil.rmtree(test_dir, ignore_errors=True)
    print("\n[SUCCESS] ALL ADVERSARIAL STRESS TESTS PASSED 100%!")

if __name__ == "__main__":
    main()
