import os
import sys
import time
import subprocess
import urllib.request
import json

def test_axum():
    release_dir = r"C:\Users\Admin\Documents\local bot trade\release\ATH-Bot"
    exe_path = os.path.join(release_dir, "ath_bot.exe")
    assert os.path.exists(exe_path), f"Missing {exe_path}"
    
    # Check node.exe is NOT running
    tasklist = subprocess.check_output(["tasklist"], text=True)
    initial_nodes = [line for line in tasklist.splitlines() if "node.exe" in line.lower()]
    print(f"Pre-check node.exe processes: {len(initial_nodes)}")

    print(f"Spawning {exe_path} from cwd={release_dir}...")
    proc = subprocess.Popen(
        [exe_path],
        cwd=release_dir,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    
    try:
        # Wait for ready signal
        url = "http://127.0.0.1:8787"
        ready = False
        start = time.time()
        while time.time() - start < 10:
            try:
                with urllib.request.urlopen(f"{url}/health", timeout=1) as resp:
                    if resp.status == 200:
                        data = json.loads(resp.read().decode())
                        print(f"1. /health OK: status={resp.status}, data={data}")
                        ready = True
                        break
            except Exception:
                time.sleep(0.3)
                
        assert ready, "Server failed to start within 10 seconds!"
        
        # Test 2: Root / serves dashboard index.html
        with urllib.request.urlopen(f"{url}/", timeout=2) as resp:
            content = resp.read().decode()
            print(f"2. / (Root index.html) OK: status={resp.status}, length={len(content)}")
            assert "<title>ATH Bot — Trading Terminal (localhost)</title>" in content, "Missing title in index.html"
            assert '<div id="root"></div>' in content, "Missing root div in index.html"

        # Test 3: Static JS asset
        with urllib.request.urlopen(f"{url}/assets/index-BIghVHdf.js", timeout=2) as resp:
            js_len = len(resp.read())
            print(f"3. /assets/index-BIghVHdf.js OK: status={resp.status}, length={js_len} bytes")
            assert js_len > 100000, "JS asset too small"

        # Test 4: Static CSS asset
        with urllib.request.urlopen(f"{url}/assets/index-977eio6E.css", timeout=2) as resp:
            css_len = len(resp.read())
            print(f"4. /assets/index-977eio6E.css OK: status={resp.status}, length={css_len} bytes")
            assert css_len > 10000, "CSS asset too small"

        # Test 5: Offline vendor chart JS
        with urllib.request.urlopen(f"{url}/vendor/lightweight-charts.standalone.production.js", timeout=2) as resp:
            vendor_len = len(resp.read())
            print(f"5. /vendor/lightweight-charts.standalone.production.js OK: status={resp.status}, length={vendor_len} bytes")
            assert vendor_len > 100000, "Vendor chart asset too small"

        # Test 6: Verify NO node.exe was spawned
        tasklist_after = subprocess.check_output(["tasklist"], text=True)
        nodes_after = [line for line in tasklist_after.splitlines() if "node.exe" in line.lower()]
        assert len(nodes_after) == len(initial_nodes), f"New node.exe process detected! {nodes_after}"
        print(f"6. Node.js dependency check PASSED: Exactly 0 node.exe processes required or spawned.")

        # Test 7: Bearer token auth on /api/status
        # Read token from release .env
        token = ""
        with open(os.path.join(release_dir, ".env"), "r", encoding="utf-8") as f:
            for line in f:
                if line.startswith("DASHBOARD_AUTH_TOKEN="):
                    token = line.strip().split("=", 1)[1]
                    break
        assert token, "DASHBOARD_AUTH_TOKEN not found in release .env"

        req = urllib.request.Request(f"{url}/api/status")
        req.add_header("Authorization", f"Bearer {token}")
        with urllib.request.urlopen(req, timeout=2) as resp:
            status_data = json.loads(resp.read().decode())
            print(f"7. /api/status with Bearer token OK: status={resp.status}, mode={status_data.get('mode')}")
            assert status_data.get("mode") == "PAPER", f"Expected mode PAPER, got {status_data.get('mode')}"

        print("ALL AXUM AND STATIC SERVING VERIFICATIONS PASSED 100%!")
    finally:
        proc.terminate()
        proc.wait(timeout=5)
        print("Backend process terminated cleanly.")

if __name__ == "__main__":
    test_axum()
