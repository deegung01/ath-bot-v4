#!/usr/bin/env node
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { pathToFileURL } from 'node:url';

const require = createRequire(import.meta.url);

function printHelp() {
  console.log(
    [
      'Usage:',
      '  node tests/e2e/v3_playwright_probe.mjs --mode dashboard --url http://127.0.0.1:8787 --token <tok> [--mock-backtest] [--expect-halted] [--secret-leak <str>]',
      '  node tests/e2e/v3_playwright_probe.mjs --mode launcher --file <path/to/ui.html>',
      '  node tests/e2e/v3_playwright_probe.mjs --help'
    ].join('\n')
  );
}

function parseArgs(argv) {
  const out = {};
  for (let i = 2; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--help' || a === '-h') {
      out.help = true;
    } else if (a.startsWith('--')) {
      const key = a.slice(2);
      const next = argv[i + 1];
      if (next !== undefined && !next.startsWith('--')) {
        out[key] = next;
        i++;
      } else {
        out[key] = true;
      }
    }
  }
  return out;
}

function resolvePlaywright() {
  const candidates = [];
  if (process.env.PLAYWRIGHT_MODULE) {
    candidates.push(process.env.PLAYWRIGHT_MODULE);
  }
  candidates.push('playwright');
  const localAppData = process.env.LOCALAPPDATA || '';
  if (localAppData) {
    const npxDir = path.join(localAppData, 'npm-cache', '_npx');
    if (fs.existsSync(npxDir)) {
      for (const entry of fs.readdirSync(npxDir)) {
        const modPath = path.join(npxDir, entry, 'node_modules', 'playwright');
        if (fs.existsSync(modPath)) {
          candidates.push(modPath);
        }
      }
    }
  }
  for (const cand of candidates) {
    try {
      return require(cand);
    } catch {}
  }
  throw new Error('Playwright module not found (checked PLAYWRIGHT_MODULE, require("playwright"), and %LOCALAPPDATA%\\npm-cache\\_npx)');
}

function resolveBrowserExecutable() {
  const candidates = [
    process.env.PLAYWRIGHT_EXECUTABLE_PATH,
    'C:/Program Files/Google/Chrome/Application/chrome.exe',
    'C:/Program Files (x86)/Google/Chrome/Application/chrome.exe',
    'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
    'C:/Program Files/Microsoft/Edge/Application/msedge.exe'
  ].filter(Boolean);
  for (const p of candidates) {
    if (fs.existsSync(p)) return p;
  }
  return undefined;
}

function buildSyntheticBacktestData() {
  const nowSec = Math.floor(Date.now() / 3600000) * 3600 - 3600;
  const count = 520;
  const startSec = nowSec - (count - 1) * 3600;
  const candles = [];
  const equityCurve = [];
  let ema168 = 2000.0;
  let ema480 = 2000.0;
  const k168 = 2 / 169;
  const k480 = 2 / 481;

  for (let i = 0; i < count; i++) {
    const t = startSec + i * 3600;
    const close = Number((2000 + i * 0.85).toFixed(2));
    if (i === 0) {
      ema168 = close;
      ema480 = close;
    } else {
      ema168 = close * k168 + ema168 * (1 - k168);
      ema480 = close * k480 + ema480 * (1 - k480);
    }
    candles.push({
      time: t,
      open: Number((close - 1.5).toFixed(2)),
      high: Number((close + 4.0).toFixed(2)),
      low: Number((close - 3.0).toFixed(2)),
      close,
      volume: 140.0
    });
    const eqV3 = i < 510 ? 1000.0 : Number((1000 + (i - 510) * 8.5).toFixed(2));
    const bhEq = Number((1000 * (close / 2000.0)).toFixed(2));
    equityCurve.push({
      time: t,
      close,
      ema168: Number(ema168.toFixed(2)),
      ema480: Number(ema480.toFixed(2)),
      hardSlPx: i >= 510 ? 2350.0 : null,
      trailStopPx: i >= 515 ? 2420.0 : null,
      v3EquityUsd: eqV3,
      buyHoldEquityUsd: bhEq
    });
  }

  return {
    candlesPayload: {
      timeframe: '1H',
      count,
      sources: ['okx', 'kraken'],
      degraded: false,
      comparison: { compared: count, unmatched: 0, maxDeviationBps: 4 },
      candles,
      notes: []
    },
    signalPayload: {
      strategyVersion: 'V3',
      storage: 'sqlite',
      cloudMode: false,
      candlesLoaded: count,
      warmupRequired: 505,
      warmupReady: true,
      signal: {
        action: 'HOLD',
        reason: 'HOLDING_POSITION',
        notionalUsd: 950.0,
        hardSlPx: 2350.0,
        maxSlippageBps: 50,
        remainingLockHours: 0
      },
      indicators: {
        ema7d: Number(ema168.toFixed(2)),
        ema20d: Number(ema480.toFixed(2)),
        ema20dPrev24: Number((ema480 - 6.5).toFixed(2)),
        ema20dSlopeBps: 28.4,
        plusDi14: 26.5,
        minusDi14: 14.2,
        closePx: candles[candles.length - 1].close,
        distEma7Bps: 42.0,
        distEma20Bps: 185.0
      },
      armor: {
        circuitBreakerOk: true,
        consecSl: 0,
        maxConsecSl: 2,
        lockedRemainingH: 0,
        gasGuardOk: true,
        estGasUsd: 0.008,
        maxGasUsd: 0.025,
        macroCashShieldUp: true,
        bearImpulseBlocked: false,
        pullbackReady: true
      },
      state: {
        active: true,
        entry_px: 2435.0,
        peak_px: 2560.0,
        hard_sl_px: 2350.0,
        consec_sl: 0,
        locked_until_h: 0,
        cooldown_until_h: 0,
        last_bar_h: Math.floor(nowSec / 3600),
        equity_usd: 1085.0,
        entry_notional_usd: 950.0,
        open_cycle_id: 'cyc-v3-probe'
      },
      rpcEndpoints: ['127.0.0.1'],
      notes: []
    },
    backtestPayload: {
      strategyVersion: 'V3',
      timeframe: '1H',
      candlesLoaded: count,
      warmupRequired: 505,
      warmupReady: true,
      sources: ['okx'],
      degraded: false,
      summary: {
        initialEquityUsd: 1000.0,
        finalEquityUsd: 1085.0,
        buyHoldFinalUsd: 1220.5,
        returnPct: 8.5,
        buyHoldReturnPct: 22.05,
        winRatePct: 100.0,
        maxDrawdownPct: 1.2,
        profitFactor: 999.99,
        totalTrades: 1,
        wins: 1,
        losses: 0
      },
      equityCurve,
      trades: [
        {
          entryTime: startSec + 510 * 3600,
          exitTime: startSec + 518 * 3600,
          entryPx: 2435.0,
          exitPx: 2525.0,
          notionalUsd: 950.0,
          feeUsd: 0.95,
          gasUsd: 0.016,
          netPnlUsd: 34.15,
          pnlPct: 3.59,
          reason: 'TRAILING_STOP'
        }
      ],
      notes: []
    }
  };
}

function isLocalUrl(url) {
  return /^(http:\/\/(127\.0\.0\.1|localhost)(:\d+)?\/|file:\/\/|data:|blob:)/i.test(url);
}

async function launchHeadlessBrowser(pw, executablePath) {
  return pw.chromium.launch({
    headless: true,
    executablePath,
    timeout: 30000,
    args: ['--disable-gpu', '--no-sandbox']
  });
}

async function closeBrowserSafe(browser) {
  await Promise.race([
    browser.close().catch(() => {}),
    new Promise((resolve) => setTimeout(resolve, 5000))
  ]);
}

async function runDashboardMode(pw, executablePath, args) {
  const url = args.url;
  const token = args.token || '';
  if (!url) throw new Error('--url is required for --mode dashboard');

  const browser = await launchHeadlessBrowser(pw, executablePath);

  const consoleErrors = [];
  const pageErrors = [];
  const externalRequests = [];

  try {
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
    const page = await context.newPage();

    page.on('console', (msg) => {
      if (msg.type() === 'error') consoleErrors.push(msg.text());
    });
    page.on('pageerror', (err) => {
      pageErrors.push(err.message || String(err));
    });
    page.on('request', (req) => {
      const u = req.url();
      if (!isLocalUrl(u)) externalRequests.push(u);
    });

    if (args['mock-backtest']) {
      const synth = buildSyntheticBacktestData();
      await page.route('**/api/candles*', (route) =>
        route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(synth.candlesPayload) })
      );
      await page.route('**/api/v3/signal*', (route) =>
        route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(synth.signalPayload) })
      );
      await page.route('**/api/v3/backtest*', (route) =>
        route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(synth.backtestPayload) })
      );
    }

    await page.goto(url, { waitUntil: 'networkidle', timeout: 15000 });

    if (token) {
      await page.fill('#token', token);
      await page.click('button:has-text("Áp dụng")');
      await page.waitForFunction(
        () => {
          const el = document.querySelector('#token-state');
          return el && el.textContent && (el.textContent.includes('Đã kết nối') || el.textContent.includes('OK'));
        },
        null,
        { timeout: 10000 }
      );
      await page.waitForSelector('.lwc canvas', { timeout: 5000 }).catch(() => {});
      await page.waitForTimeout(400);
    }

    const overviewCheck = await page.evaluate(() => {
      const text = document.body.innerText || '';
      const lwcCanvas = document.querySelector('.lwc canvas');
      const box = lwcCanvas ? lwcCanvas.getBoundingClientRect() : null;
      return {
        desktopOverflow: document.documentElement.scrollWidth > window.innerWidth,
        scrollWidth: document.documentElement.scrollWidth,
        innerWidth: window.innerWidth,
        hasV3Armor: text.includes('ATH BOT V3') && text.includes('EMA 7d'),
        hasEmaLegend: text.includes('EMA 168') && text.includes('EMA 480'),
        overviewCanvasOk: Boolean(box && box.width > 0 && box.height > 0),
        haltedTextVisible: /\bHALTED\b|DỪNG KHẨN CẤP/i.test(text)
      };
    });

    // Telemetry tab check
    let rpcStatusVisible = false;
    let secretLeaked = false;
    const telTab = page.locator('[role="tab"]', { hasText: 'Telemetry' });
    if ((await telTab.count()) > 0) {
      await telTab.first().click();
      await page.waitForTimeout(400);
      const telInfo = await page.evaluate((secretStr) => {
        const text = document.body.innerText || '';
        return {
          rpcStatusVisible: /RPC|primary|fallback|offline/i.test(text) && /ms|endpoint/i.test(text),
          secretLeaked: Boolean(secretStr && text.includes(secretStr))
        };
      }, args['secret-leak'] || '');
      rpcStatusVisible = telInfo.rpcStatusVisible;
      secretLeaked = telInfo.secretLeaked;
    }

    // Backtest / Simulator tab check
    let backtestInfo = {
      backtestCanvasOk: false,
      backtestMetricsVisible: false,
      backtestNoteVisible: false,
      tradeRows: 0,
      whatIfVisible: false
    };
    const simTab = page.locator('[role="tab"]', { hasText: 'Mô phỏng V3' });
    if ((await simTab.count()) > 0) {
      await simTab.first().click();
      await page.waitForSelector('table tbody tr', { timeout: 5000 }).catch(() => {});
      await page.waitForTimeout(400);
      backtestInfo = await page.evaluate(() => {
        const text = document.body.innerText || '';
        const canvases = Array.from(document.querySelectorAll('canvas'));
        const anyCanvasOk = canvases.some((c) => {
          const r = c.getBoundingClientRect();
          return r.width > 0 && r.height > 0;
        });
        const rows = document.querySelectorAll('table tbody tr').length;
        return {
          backtestCanvasOk: anyCanvasOk,
          backtestMetricsVisible: /(Win Rate|Tỷ lệ thắng)/i.test(text) && /(Max Drawdown|Sụt giảm)/i.test(text) && /(Profit Factor|Hệ số lợi nhuận)/i.test(text),
          backtestNoteVisible: /505|warmup|Buy\s*&\s*Hold/i.test(text),
          tradeRows: rows,
          whatIfVisible: text.includes('THAM SỐ MÔ PHỎNG NẾN 1H')
        };
      });
    }

    // Mobile viewport check
    await page.setViewportSize({ width: 390, height: 844 });
    await page.waitForTimeout(300);
    const mobileSimOverflow = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
    const ovTab = page.locator('[role="tab"]', { hasText: 'Tổng quan' });
    if ((await ovTab.count()) > 0) {
      await ovTab.first().click();
      await page.waitForTimeout(300);
    }
    const mobileOvOverflow = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
    const mobileOverflow = mobileSimOverflow || mobileOvOverflow;

    const ok =
      consoleErrors.length === 0 &&
      pageErrors.length === 0 &&
      externalRequests.length === 0 &&
      !overviewCheck.desktopOverflow &&
      !mobileOverflow &&
      !secretLeaked &&
      (!args['expect-halted'] || overviewCheck.haltedTextVisible);

    return {
      ok,
      mode: 'dashboard',
      consoleErrors,
      pageErrors,
      externalRequests,
      desktopOverflow: overviewCheck.desktopOverflow,
      mobileOverflow,
      hasV3Armor: overviewCheck.hasV3Armor,
      hasEmaLegend: overviewCheck.hasEmaLegend,
      overviewCanvasOk: overviewCheck.overviewCanvasOk,
      haltedTextVisible: overviewCheck.haltedTextVisible,
      rpcStatusVisible,
      secretLeaked,
      ...backtestInfo
    };
  } finally {
    await closeBrowserSafe(browser);
  }
}

async function runLauncherMode(pw, executablePath, args) {
  const filePath = args.file;
  if (!filePath || !fs.existsSync(filePath)) {
    throw new Error(`Launcher ui.html not found: ${filePath}`);
  }

  const browser = await launchHeadlessBrowser(pw, executablePath);

  const consoleErrors = [];
  const pageErrors = [];
  const externalRequests = [];

  try {
    const context = await browser.newContext({ viewport: { width: 980, height: 740 } });
    const page = await context.newPage();

    await page.addInitScript(() => {
      window.__CAPTURED_IPC__ = [];
      window.ipc = {
        postMessage: (raw) => {
          try {
            window.__CAPTURED_IPC__.push(JSON.parse(raw));
          } catch {
            window.__CAPTURED_IPC__.push({ raw: String(raw) });
          }
        }
      };
    });

    page.on('console', (msg) => {
      if (msg.type() === 'error') consoleErrors.push(msg.text());
    });
    page.on('pageerror', (err) => {
      pageErrors.push(err.message || String(err));
    });
    page.on('request', (req) => {
      const u = req.url();
      if (!isLocalUrl(u)) externalRequests.push(u);
    });

    await page.goto(pathToFileURL(path.resolve(filePath)).href, { waitUntil: 'domcontentloaded', timeout: 30000 });
    await page.waitForTimeout(250);

    const overflow980 = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);

    // Trigger settings tab and mock Rust callbacks
    await page.click('#tab-settings');
    await page.evaluate(() => {
      if (typeof window.__ATH_ON_STATE__ === 'function') {
        window.__ATH_ON_STATE__({
          status: 'stopped',
          statusText: 'Đã dừng',
          network: 'Arbitrum One',
          mode: 'PAPER',
          port: '8787',
          host: '127.0.0.1',
          wallet: '0x95222290DD7278Aa3Ddd389Cc1E1d165CC4BAfe5',
          hasPrivateKey: true,
          logs: [],
          logSeq: 0
        });
      }
      if (typeof window.__ATH_ON_SETTINGS__ === 'function') {
        window.__ATH_ON_SETTINGS__({
          network: 'Arbitrum One',
          mode: 'PAPER',
          liveConfirm: '',
          wallet: '0x95222290DD7278Aa3Ddd389Cc1E1d165CC4BAfe5',
          hasPrivateKey: true,
          rpcPrimary: 'https://arb1.arbitrum.io/rpc',
          rpcFallback: '',
          host: '127.0.0.1',
          port: '8787',
          token: '0123456789abcdef0123456789abcdef',
          tgToken: '••••••••',
          hasTgToken: true,
          tgChat: '-100123',
          maxSlippageBps: '50',
          maxQuoteAgeMs: '5000',
          maxFeedDevBps: '150',
          executionMode: 'PAPER',
          strategyVersion: 'V3',
          v3HardSlBps: '350',
          v3TrailActivateBps: '400',
          v3TrailDistanceBps: '300',
          circuitBreakerSlStreak: '2',
          circuitBreakerLockH: '72',
          maxGasUsdPerTx: '0.025',
          arbRpcPrimary: 'https://arb1.arbitrum.io/rpc',
          arbRpcFallback1: 'https://arbitrum-one-rpc.publicnode.com',
          arbRpcFallback2: 'https://1rpc.io/arb',
          supabaseUrl: 'https://demo.supabase.co',
          supabaseServiceRoleKey: '••••••••',
          hasSupabaseKey: true
        });
      }
    });

    // Click test connectivity button if present
    const testConnBtn = page.locator('button', { hasText: 'Kiểm tra RPC' });
    const hasTestConnBtn = (await testConnBtn.count()) > 0;
    if (hasTestConnBtn) {
      await testConnBtn.first().click();
      await page.evaluate(() => {
        if (typeof window.__ATH_ON_CONNECTIVITY_TEST__ === 'function') {
          window.__ATH_ON_CONNECTIVITY_TEST__({
            ok: true,
            allOk: true,
            summary: 'RPC OK (12ms) · Telegram OK',
            items: [{ label: 'RPC', status: 'ok', detail: 'OK', target: '127.0.0.1', latencyMs: 12 }]
          });
        }
      });
    }

    const domInspect = await page.evaluate(() => {
      const priv = document.getElementById('in-privkey');
      const tg = document.getElementById('in-tg-token');
      const sbKey = document.getElementById('in-supabase-key') || document.querySelector('input[data-env="SUPABASE_SERVICE_ROLE_KEY"]');
      const privToggle = document.getElementById('btn-toggle-privkey');
      const cmds = (window.__CAPTURED_IPC__ || []).map((x) => x.cmd);
      const connBannerOk = Boolean(document.querySelector('#settings-banner.banner.show.ok'));
      const connResultsHasOk = Boolean(document.querySelector('#conn-test-results .conn-item.ok'));
      return {
        privkeyType: priv ? priv.type : null,
        privkeyMasked: priv ? (priv.value === '••••••••' || priv.placeholder.length > 0) : false,
        privkeyHasToggle: Boolean(privToggle),
        tgTokenType: tg ? tg.type : null,
        supabaseKeyType: sbKey ? sbKey.type : null,
        connBannerOk,
        connResultsHasOk,
        capturedCmds: cmds
      };
    });

    await page.setViewportSize({ width: 780, height: 600 });
    await page.waitForTimeout(200);
    const overflow780 = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);

    const ok =
      consoleErrors.length === 0 &&
      pageErrors.length === 0 &&
      externalRequests.length === 0 &&
      !overflow980 &&
      !overflow780 &&
      domInspect.privkeyType === 'password' &&
      !domInspect.privkeyHasToggle &&
      domInspect.tgTokenType === 'password' &&
      (!hasTestConnBtn || (domInspect.connBannerOk && domInspect.connResultsHasOk)) &&
      domInspect.capturedCmds.includes('init') &&
      domInspect.capturedCmds.includes('load_settings');

    return {
      ok,
      mode: 'launcher',
      consoleErrors,
      pageErrors,
      externalRequests,
      overflow980,
      overflow780,
      hasTestConnBtn,
      ...domInspect
    };
  } finally {
    await closeBrowserSafe(browser);
  }
}

(async () => {
  const args = parseArgs(process.argv);
  if (args.help || !args.mode) {
    printHelp();
    process.exit(args.help ? 0 : 1);
  }

  const pw = resolvePlaywright();
  const executablePath = resolveBrowserExecutable();

  let result;
  if (args.mode === 'dashboard') {
    result = await runDashboardMode(pw, executablePath, args);
  } else if (args.mode === 'launcher') {
    result = await runLauncherMode(pw, executablePath, args);
  } else {
    throw new Error(`Unknown --mode ${args.mode}`);
  }

  console.log(JSON.stringify(result));
  process.exit(result.ok ? 0 : 1);
})().catch((err) => {
  console.error(JSON.stringify({ ok: false, error: err && err.message ? err.message : String(err) }));
  process.exit(1);
});
