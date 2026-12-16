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
      '  node tests/e2e/v4_playwright_probe.mjs --mode launcher --file <ui.html> [--expect-v4] [--out-dir <dir>]',
      '  node tests/e2e/v4_playwright_probe.mjs --mode dashboard --url <baseUrl> --token <tok> [--scope auto|v3-compat|full] [--expect-halted] [--expect-network arbitrum|solana] [--secret-leak <str>] [--pair <pair>] [--out-dir <dir>]'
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
  if (process.env.PLAYWRIGHT_MODULE) candidates.push(process.env.PLAYWRIGHT_MODULE);
  candidates.push('playwright');
  const localAppData = process.env.LOCALAPPDATA || '';
  if (localAppData) {
    const npxDir = path.join(localAppData, 'npm-cache', '_npx');
    if (fs.existsSync(npxDir)) {
      for (const entry of fs.readdirSync(npxDir)) {
        const modPath = path.join(npxDir, entry, 'node_modules', 'playwright');
        if (fs.existsSync(modPath)) candidates.push(modPath);
      }
    }
  }
  for (const cand of candidates) {
    try {
      return require(cand);
    } catch {}
  }
  throw new Error('Playwright module not found');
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

async function maybeShot(page, outDir, name) {
  if (!outDir) return;
  if (!fs.existsSync(outDir)) fs.mkdirSync(outDir, { recursive: true });
  await page.screenshot({ path: path.join(outDir, `${name}.png`), fullPage: false }).catch(() => {});
}

const LAUNCHER_47_IDS = [
  'tab-control', 'tab-settings', 'hdr-status', 'hdr-mode', 'hdr-status-text',
  'panel-control', 'btn-start', 'btn-stop', 'btn-restart', 'btn-dashboard',
  'kpi-status', 'kpi-network', 'kpi-mode', 'kpi-port', 'kpi-wallet',
  'log-count', 'btn-autoscroll', 'btn-clear-logs', 'log-container',
  'panel-settings', 'settings-banner', 'settings-banner-text',
  'in-network', 'in-mode', 'in-confirm', 'in-wallet', 'btn-toggle-wallet',
  'btn-copy-wallet', 'in-privkey', 'btn-derive', 'in-rpc-primary',
  'in-rpc-fallback', 'in-host', 'in-port', 'in-token', 'btn-gen-token',
  'btn-toggle-token', 'btn-copy-token', 'in-tg-token', 'in-tg-chat',
  'in-slippage', 'in-quote-age', 'in-dev-bps', 'readiness-list',
  'btn-clear-key', 'btn-reload-env', 'btn-save-env'
];

const LAUNCHER_10_CMDS = [
  'init', 'start_bot', 'stop_bot', 'restart_bot', 'open_dashboard',
  'load_settings', 'gen_token', 'derive_address', 'save_settings', 'clear_private_key'
];

const LAUNCHER_5_CBS = [
  '__ATH_ON_STATE__', '__ATH_ON_SETTINGS__', '__ATH_ON_TOKEN__',
  '__ATH_ON_DERIVE__', '__ATH_ON_SAVE_RESULT__'
];

async function runLauncherMode(pw, executablePath, args) {
  const filePath = args.file;
  if (!filePath || !fs.existsSync(filePath)) {
    throw new Error(`Launcher ui.html not found: ${filePath}`);
  }
  const expectV4 = Boolean(args['expect-v4']);
  const outDir = args['out-dir'] || null;
  const browser = await launchHeadlessBrowser(pw, executablePath);
  const consoleErrors = [];
  const pageErrors = [];
  const externalRequests = [];

  try {
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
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
    page.on('pageerror', (err) => pageErrors.push(err.message || String(err)));
    page.on('request', (req) => {
      if (!isLocalUrl(req.url())) externalRequests.push(req.url());
    });
    page.on('dialog', (d) => d.accept().catch(() => {}));

    await page.goto(pathToFileURL(path.resolve(filePath)).href, { waitUntil: 'domcontentloaded', timeout: 30000 });
    await page.waitForTimeout(200);

    const overflow1280Control = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
    await maybeShot(page, outDir, 'launcher-control-1280');

    // Trigger control tab IPC buttons (start when stopped, then switch to running for stop/restart/dashboard)
    await page.click('#btn-start');
    await page.evaluate(() => {
      if (typeof window.__ATH_ON_STATE__ === 'function') {
        window.__ATH_ON_STATE__({
          status: 'running', statusText: 'Đang chạy', network: 'Arbitrum One', mode: 'PAPER',
          port: '8787', host: '127.0.0.1', wallet: '0x95222290DD7278Aa3Ddd389Cc1E1d165CC4BAfe5',
          hasPrivateKey: true, logs: [], logSeq: 0
        });
      }
    });
    for (const btnId of ['#btn-stop', '#btn-restart', '#btn-dashboard']) {
      await page.click(btnId);
    }

    // Switch to settings tab & trigger settings IPC buttons
    await page.click('#tab-settings');
    await page.waitForTimeout(150);

    await page.evaluate(() => {
      if (typeof window.__ATH_ON_STATE__ === 'function') {
        window.__ATH_ON_STATE__({
          status: 'stopped', statusText: 'Đã dừng', network: 'Arbitrum One', mode: 'PAPER',
          port: '8787', host: '127.0.0.1', wallet: '0x95222290DD7278Aa3Ddd389Cc1E1d165CC4BAfe5',
          hasPrivateKey: true, logs: [], logSeq: 0
        });
      }
      if (typeof window.__ATH_ON_SETTINGS__ === 'function') {
        window.__ATH_ON_SETTINGS__({
          network: 'Arbitrum One', mode: 'PAPER', liveConfirm: '',
          wallet: '0x95222290DD7278Aa3Ddd389Cc1E1d165CC4BAfe5', hasPrivateKey: true,
          rpcPrimary: 'https://arb1.arbitrum.io/rpc', rpcFallback: '',
          host: '127.0.0.1', port: '8787', token: '0123456789abcdef0123456789abcdef',
          tgToken: '••••••••', hasTgToken: true, tgChat: '-100123',
          maxSlippageBps: '50', maxQuoteAgeMs: '5000', maxFeedDevBps: '150',
          executionMode: 'PAPER', strategyVersion: 'V4',
          v4TargetVolPct: '18', v4KellyFraction: '0.35', solanaJitoEnabled: false,
          v3HardSlBps: '350', v3TrailActivateBps: '400', v3TrailDistanceBps: '300',
          circuitBreakerSlStreak: '2', circuitBreakerLockH: '72', maxGasUsdPerTx: '0.025',
          arbRpcPrimary: 'https://arb1.arbitrum.io/rpc',
          arbRpcFallback1: 'https://arbitrum-one-rpc.publicnode.com',
          arbRpcFallback2: 'https://1rpc.io/arb',
          supabaseUrl: 'https://demo.supabase.co', supabaseServiceRoleKey: '••••••••', hasSupabaseKey: true
        });
      }
    });

    for (const btnId of ['#btn-gen-token', '#btn-derive', '#btn-clear-key', '#btn-save-env']) {
      await page.click(btnId);
    }

    const overflow1280Settings = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
    await maybeShot(page, outDir, 'launcher-settings-1280');

    const domCheck = await page.evaluate(({ ids47, cbs5 }) => {
      const missingIds = ids47.filter((id) => document.getElementById(id) === null);
      const missingCbs = cbs5.filter((cb) => typeof window[cb] !== 'function');
      const priv = document.getElementById('in-privkey');
      const tg = document.getElementById('in-tg-token');
      const sbKey = document.getElementById('in-supabase-key') || document.querySelector('input[data-env="SUPABASE_SERVICE_ROLE_KEY"]');
      const privToggle = document.getElementById('btn-toggle-privkey');
      const captured = window.__CAPTURED_IPC__ || [];
      const cmds = captured.map((x) => x.cmd).filter(Boolean);
      const savePayload = captured.filter((x) => x.cmd === 'save_settings').pop() || {};
      const htmlText = document.documentElement.innerHTML;
      const v4FieldsDetected = /STRATEGY_VERSION|strategyVersion|V4_TARGET_VOL_PCT|v4TargetVolPct/i.test(htmlText) &&
        /V4_KELLY_FRACTION|v4KellyFraction/i.test(htmlText) &&
        /SOLANA_JITO_ENABLED|solanaJitoEnabled/i.test(htmlText);
      const saveHasV4 = savePayload.strategyVersion === 'V4' &&
        (savePayload.v4TargetVolPct !== undefined || savePayload.targetVolPct !== undefined) &&
        (savePayload.v4KellyFraction !== undefined || savePayload.kellyFraction !== undefined) &&
        (savePayload.solanaJitoEnabled !== undefined || savePayload.jitoEnabled !== undefined);
      return {
        missingIds,
        missingCbs,
        privkeyType: priv ? priv.type : null,
        privkeyMasked: priv ? priv.value === '••••••••' : false,
        privkeyHasToggle: Boolean(privToggle),
        tgTokenType: tg ? tg.type : null,
        supabaseKeyType: sbKey ? sbKey.type : null,
        capturedCmds: Array.from(new Set(cmds)),
        v4FieldsDetected,
        saveHasV4
      };
    }, { ids47: LAUNCHER_47_IDS, cbs5: LAUNCHER_5_CBS });

    const missingCmds = LAUNCHER_10_CMDS.filter((c) => !domCheck.capturedCmds.includes(c));

    await page.setViewportSize({ width: 390, height: 844 });
    await page.waitForTimeout(150);
    const overflow390Settings = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
    await page.click('#tab-control');
    await page.waitForTimeout(150);
    const overflow390Control = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
    await maybeShot(page, outDir, 'launcher-control-390');

    const desktopOverflow = overflow1280Control || overflow1280Settings;
    const mobileOverflow = overflow390Settings || overflow390Control;
    const launcher47IdsOk = domCheck.missingIds.length === 0;
    const launcher10CmdsOk = missingCmds.length === 0;
    const launcher5CbsOk = domCheck.missingCbs.length === 0;
    const launcherV4FieldsOk = domCheck.v4FieldsDetected && domCheck.saveHasV4;

    const ok =
      consoleErrors.length === 0 &&
      pageErrors.length === 0 &&
      externalRequests.length === 0 &&
      !desktopOverflow &&
      !mobileOverflow &&
      launcher47IdsOk &&
      launcher10CmdsOk &&
      launcher5CbsOk &&
      domCheck.privkeyType === 'password' &&
      !domCheck.privkeyHasToggle &&
      domCheck.tgTokenType === 'password' &&
      (!expectV4 || launcherV4FieldsOk);

    return {
      ok,
      mode: 'launcher',
      expectV4,
      consoleErrors,
      pageErrors,
      externalRequests,
      desktopOverflow,
      mobileOverflow,
      launcher47IdsOk,
      launcher10CmdsOk,
      launcher5CbsOk,
      launcherV4FieldsOk,
      ...domCheck,
      missingCmds
    };
  } finally {
    await closeBrowserSafe(browser);
  }
}

async function runDashboardMode(pw, executablePath, args) {
  const url = args.url;
  const token = args.token || '';
  const scope = String(args.scope || 'auto').toLowerCase();
  if (!url) throw new Error('--url is required for --mode dashboard');

  const expectHalted = Boolean(args['expect-halted']);
  const expectNetwork = args['expect-network'] ? String(args['expect-network']).toLowerCase() : null;
  const secretLeak = args['secret-leak'] || '';
  const requestedPair = args.pair || null;
  const outDir = args['out-dir'] || null;

  const browser = await launchHeadlessBrowser(pw, executablePath);
  const consoleErrors = [];
  const pageErrors = [];
  const serverErrors = [];
  const externalRequests = [];

  try {
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
    const page = await context.newPage();

    page.on('console', (msg) => {
      if (msg.type() === 'error') consoleErrors.push(msg.text());
    });
    page.on('pageerror', (err) => pageErrors.push(err.message || String(err)));
    page.on('response', (res) => {
      if (res.status() >= 500) serverErrors.push({ url: res.url(), status: res.status() });
    });
    page.on('request', (req) => {
      if (!isLocalUrl(req.url())) externalRequests.push(req.url());
    });

    await page.goto(url, { waitUntil: 'networkidle', timeout: 20000 });
    await page.waitForTimeout(200);

    const tokenPromptVisible = await page.locator('#token').count() > 0;
    let authenticated = false;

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
      authenticated = true;
      await page.waitForTimeout(350);
    }

    // Optional pair switch on MarketScannerBar
    if (authenticated && requestedPair) {
      const baseAsset = requestedPair.split('-')[0];
      const pairBtn = page.locator(`[data-pair="${requestedPair}"], button:has-text("${requestedPair}"), [aria-label*="quét đa cặp"] [role="button"]:has-text("${baseAsset}")`);
      if (await pairBtn.count() > 0) {
        await pairBtn.first().click();
        await page.waitForTimeout(250);
      }
    }

    const overviewData = await page.evaluate(() => {
      const text = document.body.innerText || '';
      const canvases = Array.from(document.querySelectorAll('canvas'));
      const anyCanvasOk = canvases.some((c) => {
        const r = c.getBoundingClientRect();
        return r.width > 0 && r.height > 0;
      });
      return {
        overflow: document.documentElement.scrollWidth > window.innerWidth,
        anyCanvasOk,
        haltedTextVisible: /\bHALTED\b|DỪNG KHẨN CẤP/i.test(text),
        hasQuantRegimePanel: /QuantRegimePanel|TREND_UP|RANGE_MR|VOL_EXPANSION|BEAR_SHIELD/i.test(text) && /Yang-Zhang|EWMA|Kelly/i.test(text),
        hasDecisionCard: Boolean(document.querySelector('#decision-heading') || /Quyết định/i.test(text)),
        hasOrderFsmTab: /(?:Order FSM|Sổ lệnh FSM)/i.test(text),
        hasSimV4Tab: /Mô phỏng V4/i.test(text),
        tvSymbolResolved: requestedPairCheck(text),
        bodyText: text
      };
      function requestedPairCheck(t) {
        return /ETH|BTC|SOL/i.test(t);
      }
    });

    await maybeShot(page, outDir, 'dashboard-overview-1280');

    // Dual-tab TradesTable check
    let orderFsmTabClicked = false;
    const fsmTabBtn = page.locator('button:has-text("Order FSM"), button:has-text("Sổ lệnh FSM")');
    if (await fsmTabBtn.count() > 0) {
      await fsmTabBtn.first().click();
      await page.waitForTimeout(200);
      const fsmText = await page.evaluate(() => document.body.innerText || '');
      orderFsmTabClicked = /CONFIRMED|BROADCAST|CREATED|QUOTED/i.test(fsmText);
    }

    // Swap Detail Tab
    let swapInfo = { loaded: false, networkMatched: true, overflow: false };
    const swapTab = page.locator('[role="tab"]', { hasText: 'Chi tiết swap' });
    if (await swapTab.count() > 0) {
      await swapTab.first().click();
      await page.waitForTimeout(250);
      swapInfo = await page.evaluate((net) => {
        const t = document.body.innerText || '';
        const loaded = /Chi tiết một lệnh swap|Mô hình chi phí|swap/i.test(t);
        const networkMatched = !net || (net === 'solana' ? /Solana|Solscan|lamports/i.test(t) : /Arbitrum|Arbiscan/i.test(t));
        return { loaded, networkMatched, overflow: document.documentElement.scrollWidth > window.innerWidth };
      }, expectNetwork);
    }

    // Telemetry Tab
    let telInfo = { loaded: false, secretLeaked: false, overflow: false };
    const telTab = page.locator('[role="tab"]', { hasText: 'Telemetry' });
    if (await telTab.count() > 0) {
      await telTab.first().click();
      await page.waitForTimeout(250);
      telInfo = await page.evaluate((sec) => {
        const t = document.body.innerText || '';
        return {
          loaded: /RPC|primary|fallback|offline/i.test(t),
          secretLeaked: Boolean(sec && t.includes(sec)),
          overflow: document.documentElement.scrollWidth > window.innerWidth
        };
      }, secretLeak);
    }

    // Simulator Tab
    let simInfo = { loaded: false, canvasOk: false, hasPresetsV4: false, hasDsrScorecard: false, hasRegimeAttr: false, overflow: false };
    const simTab = page.locator('[role="tab"]', { hasText: /Mô phỏng V[34]/ });
    if (await simTab.count() > 0) {
      await simTab.first().click();
      await page.waitForTimeout(350);

      const preset8760 = page.locator('button:has-text("8760")');
      if (await preset8760.count() > 0) {
        await preset8760.first().click();
        await page.waitForTimeout(350);
      }
      const wfoBtn = page.locator('button:has-text("WFO")');
      if (await wfoBtn.count() > 0) {
        await wfoBtn.first().click();
        await page.waitForFunction(
          () => /COMPLETED|PASS ≥0\.95|OOS \/ IS Sharpe/i.test(document.body.innerText || ''),
          null,
          { timeout: 4000 }
        ).catch(() => {});
      }

      simInfo = await page.evaluate(() => {
        const t = document.body.innerText || '';
        const canvases = Array.from(document.querySelectorAll('canvas'));
        const canvasOk = canvases.some((c) => {
          const r = c.getBoundingClientRect();
          return r.width > 0 && r.height > 0;
        });
        return {
          loaded: /(Win Rate|Tỷ lệ thắng|Max Drawdown|Profit Factor)/i.test(t),
          canvasOk,
          hasPresetsV4: /505/.test(t) && /1500/.test(t) && /8760/.test(t) && /17520/.test(t),
          hasDsrScorecard: /DSR/i.test(t),
          hasRegimeAttr: /TREND_UP|Regime/i.test(t),
          overflow: document.documentElement.scrollWidth > window.innerWidth
        };
      });
      await maybeShot(page, outDir, 'dashboard-simulator-1280');
    }

    // Service Center Tab
    let serviceInfo = { loaded: false, overflow: false };
    const svcTab = page.locator('[role="tab"]', { hasText: /Cài đặt/ });
    if (await svcTab.count() > 0) {
      await svcTab.first().click();
      await page.waitForTimeout(250);
      serviceInfo = await page.evaluate(() => {
        const t = document.body.innerText || '';
        return {
          loaded: /Cài đặt|Cloud|Execution|Readiness|Target Vol/i.test(t),
          overflow: document.documentElement.scrollWidth > window.innerWidth
        };
      });
    }

    // Mobile 390x844 sweep across all tabs
    await page.setViewportSize({ width: 390, height: 844 });
    let anyMobileOverflow = false;
    const mobileTabOverflows = {};
    const tabLocators = [
      ['overview', page.locator('[role="tab"]', { hasText: 'Tổng quan' })],
      ['swap', page.locator('[role="tab"]', { hasText: 'Chi tiết swap' })],
      ['telemetry', page.locator('[role="tab"]', { hasText: 'Telemetry' })],
      ['simulator', page.locator('[role="tab"]', { hasText: /Mô phỏng V[34]/ })],
      ['service', page.locator('[role="tab"]', { hasText: /Cài đặt/ })]
    ];
    for (const [name, loc] of tabLocators) {
      if (await loc.count() > 0) {
        await loc.first().click();
        await page.waitForTimeout(200);
        const ov = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
        mobileTabOverflows[name] = ov;
        if (ov) anyMobileOverflow = true;
      }
    }
    await maybeShot(page, outDir, 'dashboard-mobile-390');

    const v4FeaturesDetected = Boolean(
      overviewData.hasQuantRegimePanel &&
      overviewData.hasOrderFsmTab &&
      overviewData.hasSimV4Tab
    );
    const detectedVersion = v4FeaturesDetected ? 'V4' : 'V3';
    const anyDesktopOverflow = Boolean(
      overviewData.overflow || swapInfo.overflow || telInfo.overflow || simInfo.overflow || serviceInfo.overflow
    );
    const allV4ViewChecksPassed = Boolean(
      v4FeaturesDetected &&
      overviewData.anyCanvasOk &&
      overviewData.hasDecisionCard &&
      orderFsmTabClicked &&
      swapInfo.loaded &&
      swapInfo.networkMatched &&
      telInfo.loaded &&
      simInfo.loaded &&
      simInfo.canvasOk &&
      simInfo.hasPresetsV4 &&
      simInfo.hasDsrScorecard &&
      simInfo.hasRegimeAttr &&
      serviceInfo.loaded
    );

    const v4ChecksSkipped = (scope === 'v3-compat' || (scope === 'auto' && !v4FeaturesDetected))
      ? ['QuantRegimePanel', 'OrderFsmTab', 'SimulatorV4Presets', 'WfoDsrScorecard']
      : [];

    const pairText = overviewData.bodyText || '';
    const pairOk = !requestedPair ||
      pairText.includes(requestedPair) ||
      pairText.includes(requestedPair.replace('-', ' / ')) ||
      pairText.includes(requestedPair.replace('-', '/'));
    const ok =
      consoleErrors.length === 0 &&
      pageErrors.length === 0 &&
      serverErrors.length === 0 &&
      externalRequests.length === 0 &&
      !anyDesktopOverflow &&
      !anyMobileOverflow &&
      !telInfo.secretLeaked &&
      tokenPromptVisible &&
      pairOk &&
      (!expectHalted || overviewData.haltedTextVisible) &&
      (scope !== 'full' || allV4ViewChecksPassed);

    return {
      ok,
      mode: 'dashboard',
      scope,
      detectedVersion,
      v4FeaturesDetected,
      allV4ViewChecksPassed,
      v4ChecksSkipped,
      authenticated,
      tokenPromptVisible,
      consoleErrors,
      pageErrors,
      serverErrors,
      externalRequests,
      desktopOverflow: anyDesktopOverflow,
      mobileOverflow: anyMobileOverflow,
      mobileTabOverflows,
      overviewCanvasOk: overviewData.anyCanvasOk,
      hasQuantRegimePanel: overviewData.hasQuantRegimePanel,
      hasDecisionCard: overviewData.hasDecisionCard,
      hasOrderFsmTab: overviewData.hasOrderFsmTab,
      orderFsmTabClicked,
      hasSimulatorV4: overviewData.hasSimV4Tab,
      haltedTextVisible: overviewData.haltedTextVisible,
      swapLoaded: swapInfo.loaded,
      swapNetworkMatched: swapInfo.networkMatched,
      rpcStatusVisible: telInfo.loaded,
      secretLeaked: telInfo.secretLeaked,
      simulatorLoaded: simInfo.loaded,
      simulatorCanvasOk: simInfo.canvasOk,
      hasPresetsV4: simInfo.hasPresetsV4,
      hasDsrScorecard: simInfo.hasDsrScorecard,
      hasRegimeAttr: simInfo.hasRegimeAttr,
      serviceLoaded: serviceInfo.loaded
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
  if (args.mode === 'launcher') {
    result = await runLauncherMode(pw, executablePath, args);
  } else if (args.mode === 'dashboard') {
    result = await runDashboardMode(pw, executablePath, args);
  } else {
    throw new Error(`Unknown --mode ${args.mode}`);
  }
  console.log(JSON.stringify(result));
  process.exit(result.ok ? 0 : 1);
})().catch((err) => {
  console.error(JSON.stringify({ ok: false, error: err && err.message ? err.message : String(err) }));
  process.exit(1);
});
