import subprocess
import time
import urllib.request
import urllib.error
import json
import os
import sys

def run_test():
    exe_dir = os.path.abspath('release/ATH-Bot')
    exe_path = os.path.join(exe_dir, 'ath_bot.exe')
    env_path = os.path.join(exe_dir, '.env')

    print(f'Starting binary: {exe_path}')
    print(f'Working dir: {exe_dir}')

    # Read token from .env
    token = ''
    if os.path.exists(env_path):
        with open(env_path, 'r', encoding='utf-8') as f:
            for line in f:
                if line.startswith('DASHBOARD_AUTH_TOKEN='):
                    token = line.split('=', 1)[1].strip().strip('"').strip("'")
    print(f'Extracted DASHBOARD_AUTH_TOKEN: {token[:8]}... (len={len(token)})')

    proc = subprocess.Popen(
        [exe_path],
        cwd=exe_dir,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True
    )

    results = {}
    try:
        # Wait up to 10 seconds for server to bind
        started = False
        t0 = time.time()
        while time.time() - t0 < 10:
            if proc.poll() is not None:
                out, err = proc.communicate()
                print(f'ERROR: Process exited prematurely with code {proc.returncode}')
                print('stdout:', out[:500])
                print('stderr:', err[:500])
                sys.exit(1)
            try:
                with urllib.request.urlopen('http://127.0.0.1:8787/health', timeout=1) as resp:
                    if resp.status == 200:
                        data = json.loads(resp.read().decode('utf-8'))
                        started = True
                        print(f'Health OK in {time.time() - t0:.2f}s: {data}')
                        results['health'] = (resp.status, data)
                        break
            except Exception:
                time.sleep(0.3)

        if not started:
            print('ERROR: Timed out waiting for http://127.0.0.1:8787/health')
            sys.exit(1)

        # 1. Test Root Index HTML
        with urllib.request.urlopen('http://127.0.0.1:8787/', timeout=3) as resp:
            content = resp.read().decode('utf-8')
            has_root = '<div id="root">' in content
            has_js = 'index-BP3ogxuL.js' in content
            has_css = 'index-B6L71c8u.css' in content
            print(f'GET / -> HTTP {resp.status}, length={len(content)}, has_root={has_root}, has_js={has_js}, has_css={has_css}')
            results['index'] = (resp.status, len(content), has_root and has_js and has_css)

        # 2. Test JS Asset
        with urllib.request.urlopen('http://127.0.0.1:8787/assets/index-BP3ogxuL.js', timeout=3) as resp:
            data = resp.read()
            print(f'GET /assets/index-BP3ogxuL.js -> HTTP {resp.status}, length={len(data)}')
            results['asset_js'] = (resp.status, len(data))

        # 3. Test CSS Asset
        with urllib.request.urlopen('http://127.0.0.1:8787/assets/index-B6L71c8u.css', timeout=3) as resp:
            data = resp.read()
            print(f'GET /assets/index-B6L71c8u.css -> HTTP {resp.status}, length={len(data)}')
            results['asset_css'] = (resp.status, len(data))

        # 4. Test Vendor Charts Asset
        with urllib.request.urlopen('http://127.0.0.1:8787/vendor/lightweight-charts.standalone.production.js', timeout=3) as resp:
            data = resp.read()
            print(f'GET /vendor/lightweight-charts.standalone.production.js -> HTTP {resp.status}, length={len(data)}')
            results['vendor_charts'] = (resp.status, len(data))

        # 5. Test Unauthorized API Call
        try:
            req = urllib.request.Request('http://127.0.0.1:8787/api/status')
            urllib.request.urlopen(req, timeout=3)
            print('ERROR: /api/status unexpectedly succeeded without token')
            results['unauth'] = 'FAIL'
        except urllib.error.HTTPError as e:
            print(f'GET /api/status without token -> HTTP {e.code} (Expected 401)')
            results['unauth'] = e.code

        # 6. Test Authorized API Status
        req = urllib.request.Request('http://127.0.0.1:8787/api/status', headers={'Authorization': f'Bearer {token}'})
        with urllib.request.urlopen(req, timeout=3) as resp:
            status_data = json.loads(resp.read().decode('utf-8'))
            mode_val = status_data.get('mode')
            local_val = status_data.get('local')
            print(f'GET /api/status with token -> HTTP {resp.status}, mode={mode_val}, local={local_val}')
            results['status'] = (resp.status, mode_val)

        # 7. Test Authorized API Market
        req = urllib.request.Request('http://127.0.0.1:8787/api/market', headers={'Authorization': f'Bearer {token}'})
        with urllib.request.urlopen(req, timeout=3) as resp:
            market_data = json.loads(resp.read().decode('utf-8'))
            swap_info = market_data.get('swap', {})
            prices_info = market_data.get('prices', {})
            swap_avail = swap_info.get('available')
            src_count = len(prices_info.get('perSource', []))
            print(f'GET /api/market with token -> HTTP {resp.status}, swap_avail={swap_avail}, sources={src_count}')
            results['market'] = (resp.status, swap_avail)

        print('\n=== ALL PROBES SUCCEEDED ===')
        return results

    finally:
        print('Terminating ath_bot.exe process...')
        proc.terminate()
        try:
            proc.wait(timeout=3)
            print('Process terminated cleanly.')
        except subprocess.TimeoutExpired:
            proc.kill()
            print('Process killed forcibly.')

if __name__ == '__main__':
    run_test()
