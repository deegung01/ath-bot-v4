#!/usr/bin/env node
'use strict';

const http = require('node:http');
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const { URL } = require('node:url');

function parseArgs(argv) {
  const out = {};
  for (let i = 2; i < argv.length; i++) {
    const a = argv[i];
    if (!a.startsWith('--')) continue;
    const key = a.slice(2);
    const next = argv[i + 1];
    if (next !== undefined && !next.startsWith('--')) {
      out[key] = next;
      i++;
    } else {
      out[key] = true;
    }
  }
  return out;
}

const args = parseArgs(process.argv);
const REPO_ROOT = path.resolve(__dirname, '../..');
const DEFAULT_DIST = path.join(REPO_ROOT, 'bot_ban_moi', '07_dashboard', 'dist');
const DIST_DIR = args['dist-dir'] ? path.resolve(args['dist-dir']) : DEFAULT_DIST;
const FORCE_FALLBACK_HARNESS = Boolean(args['fallback-harness']);
const STATE_FILE = args['state-file'] ? path.resolve(args['state-file']) : null;
const AUTH_TOKEN = String(args.token || process.env.DASHBOARD_AUTH_TOKEN || 'v4-mock-bearer-token-32-chars-ok');
const UPSTREAMS_MODE = String(args.upstreams || 'all').toLowerCase();
const REQUESTED_API_PORT = args['api-port'] ? Number(args['api-port']) : 0;
const REQUESTED_CONTROL_PORT = args['control-port'] ? Number(args['control-port']) : 0;

const SUPPORTED_PAIRS = ['ETH-USDT', 'BTC-USDT', 'SOL-USDT'];
const FSM_STATUSES = [
  'CREATED', 'QUOTED', 'APPROVED', 'SIGNED',
  'BROADCAST', 'CONFIRMING', 'CONFIRMED', 'FAILED',
  'REVERTED', 'EXPIRED', 'CANCELLED', 'UNKNOWN'
];

let cachedBaseCandles = null;
function loadBaseCandles() {
  if (cachedBaseCandles) return cachedBaseCandles;
  const twoYearPath = path.join(REPO_ROOT, 'bot_ban_moi', '04_du_lieu', 'candles_2years_1h.json');
  if (fs.existsSync(twoYearPath)) {
    try {
      const raw = JSON.parse(fs.readFileSync(twoYearPath, 'utf8'));
      if (raw && Array.isArray(raw.candles) && raw.candles.length >= 17520) {
        cachedBaseCandles = raw.candles.map((c) => ({
          ts: Number(c.ts),
          open: Number(c.open),
          high: Number(c.high),
          low: Number(c.low),
          close: Number(c.close),
          volume: Number(c.volume !== undefined ? c.volume : 150)
        }));
        return cachedBaseCandles;
      }
    } catch {}
  }
  const nowHour = Math.floor(Date.now() / 3600000) * 3600000 - 3600000;
  const out = [];
  let px = 2200;
  for (let i = 0; i < 17520; i++) {
    const wave = Math.sin(i / 48) * 14 + Math.cos(i / 190) * 32;
    px = Math.max(800, px + 0.04 + wave * 0.03);
    out.push({
      ts: nowHour - (17519 - i) * 3600000,
      open: Number((px - 3).toFixed(2)),
      high: Number((px + 9).toFixed(2)),
      low: Number((px - 8).toFixed(2)),
      close: Number(px.toFixed(2)),
      volume: Number((120 + (i % 40) * 3.5).toFixed(2))
    });
  }
  cachedBaseCandles = out;
  return cachedBaseCandles;
}

function pairScale(pair) {
  if (pair === 'BTC-USDT') return 26.0;
  if (pair === 'SOL-USDT') return 0.065;
  return 1.0;
}

function pairReferencePrice(pair, cfg) {
  const v4 = cfg.v4Api;
  if (pair === 'BTC-USDT') return Number(v4.btcUsd || 66500.0);
  if (pair === 'SOL-USDT') return Number(v4.solUsd || 165.4);
  return Number(v4.ethUsd || 2550.0);
}

function defaultConfig() {
  return {
    rpcPrimary: { mode: 'ok', delayMs: 0, chainIdHex: '0xa4b1', failCountBeforeOk: 0, callResultHex: '0x' + '0'.repeat(63) + '1', codeMode: 'eoa' },
    rpcFallback1: { mode: 'ok', delayMs: 0, chainIdHex: '0xa4b1', failCountBeforeOk: 0, callResultHex: '0x' + '0'.repeat(63) + '1', codeMode: 'eoa' },
    rpcFallback2: { mode: 'ok', delayMs: 0, chainIdHex: '0xa4b1', failCountBeforeOk: 0, callResultHex: '0x' + '0'.repeat(63) + '1', codeMode: 'eoa' },
    solanaRpcPrimary: { mode: 'ok', delayMs: 0, solReserve: 0.25, blockHeight: 295000100, lastValidBlockHeight: 295000250 },
    solanaRpcFallback: { mode: 'ok', delayMs: 0, solReserve: 0.25, blockHeight: 295000100, lastValidBlockHeight: 295000250 },
    jupiter: { mode: 'ok', priceImpactPct: '0.08' },
    jito: { mode: 'ok' },
    telegram: { mode: 'ok', strictMarkdown: false, botUsername: 'ath_v4_mock_bot', allowedChatId: '777001' },
    supabase: { mode: 'ok', delayMs: 0 },
    okx: { mode: 'ok', tickerPrice: 2550.0, candles: [] },
    kraken: { mode: 'ok', tickerPrice: 2550.0, candles: [] },
    v4Api: {
      network: 'Arbitrum One',
      mode: 'PAPER',
      killSwitch: false,
      halted: false,
      wfoDurationMs: 500,
      wfoFail: false,
      ethUsd: 2550.0,
      btcUsd: 66500.0,
      solUsd: 165.4,
      solReserve: 0.25,
      rpcOffline: false,
      rpcConfigured: true,
      solanaConfigured: true,
      autoProcessTelegram: true,
      scenario: 'trend_up',
      candlesCount: 520,
      redactedRpcUrl: 'https://arb-mainnet.g.alchemy.com/v2/SUPER_SECRET_RPC_KEY_9988',
      privateKeyPresent: false,
      allowlistLoaded: true
    }
  };
}

function defaultLogs() {
  return {
    rpc: { primary: [], fallback1: [], fallback2: [] },
    solanaRpc: { primary: [], fallback: [] },
    jupiter: [],
    jito: [],
    telegram: { getMeCount: 0, getUpdatesCount: 0, sentMessages: [] },
    supabase: {
      v3State: [],
      pairStates: [],
      orders: [],
      wfoRuns: [],
      runtimeConfig: [],
      trades: [],
      botEvents: [],
      getStateCount: 0
    },
    feeds: { okxCalls: 0, krakenCalls: 0 },
    apiRequests: []
  };
}

function buildInitialOrders(nowMs) {
  return FSM_STATUSES.map((st, idx) => {
    const isSol = idx % 3 === 2 || st === 'EXPIRED';
    const pair = isSol ? 'SOL-USDT' : SUPPORTED_PAIRS[idx % 3];
    const net = isSol ? 'Solana' : 'Arbitrum One';
    const txHash = isSol
      ? `5J7xMockSolSig${String(idx + 1).padStart(2, '0')}11111111111111111111111111111111111111111111111111111111111111111111111`
      : `0x${String(idx + 1).padStart(2, '0')}${'a'.repeat(62)}`;
    return {
      id: `ord-v4-seed-${idx + 1}`,
      clientOrderId: `cli-v4-seed-${idx + 1}`,
      network: net,
      pair,
      side: idx % 2 === 0 ? 'BUY' : 'EXIT',
      status: st,
      amountIn: isSol ? '150000000' : '350000000',
      minAmountOut: isSol ? '901234567' : '136500000000000000',
      amountOut: st === 'CONFIRMED' ? (isSol ? '905000000' : '137100000000000000') : null,
      txHash: ['CREATED', 'QUOTED', 'APPROVED'].includes(st) ? null : txHash,
      explorerUrl: ['CREATED', 'QUOTED', 'APPROVED'].includes(st)
        ? null
        : (isSol ? `https://solscan.io/tx/${txHash}` : `https://arbiscan.io/tx/${txHash}`),
      feeTier: isSol ? null : 500,
      nonce: isSol ? null : 10 + idx,
      lastValidBlockHeight: isSol ? 295000250 : null,
      errorCode: st === 'FAILED' ? 'SWAP_FAILED' : (st === 'EXPIRED' ? 'BLOCKHASH_EXPIRED' : null),
      errorMessage: st === 'FAILED' ? 'simulated revert' : (st === 'EXPIRED' ? 'lastValidBlockHeight exceeded' : null),
      createdMs: nowMs - (12 - idx) * 60000,
      updatedMs: nowMs - (12 - idx) * 30000
    };
  });
}

function defaultState() {
  const nowMs = Date.now();
  return {
    runtimeConfig: {
      network: 'Arbitrum One',
      mode: 'PAPER',
      executionMode: 'PAPER',
      strategyVersion: 'V4',
      tradingPair: 'ETH-USDT',
      strategyProfile: 'HYBRID',
      capitalMode: 'AUTO',
      orderSizePct: 35.0,
      effectiveOrderSizePct: 35.0,
      hardSlBps: 310,
      trailActivateBps: 400,
      trailDistanceBps: 260,
      maxSlippageBps: 50,
      maxGasUsd: 0.025,
      circuitBreakerSlStreak: 2,
      circuitBreakerLockH: 72,
      targetVolPct: 18.0,
      kellyFraction: 0.35,
      solanaJitoEnabled: false,
      jitoEnabled: false,
      cloudMode: false,
      supabaseEnabled: true,
      telegramEnabled: true
    },
    halted: false,
    paperAccount: {
      initialEquityUsd: 1000.0,
      equityUsd: 1000.0,
      peakEquityUsd: 1000.0,
      cashUsd: 1000.0,
      deployedUsd: 0.0,
      totalPnlUsd: 0.0,
      tradesCount: 0,
      wins: 0,
      losses: 0,
      lastTickHour: 0,
      pairStates: {
        'Arbitrum One|ETH-USDT': { network: 'Arbitrum One', pair: 'ETH-USDT', active: false, regime: 'TREND_UP', entryPrice: null, peakPrice: null, sizeUsd: 0, hardSlPrice: null, chandelierStopPrice: null, unrealizedPnlUsd: 0, realizedPnlUsd: 0, tradesCount: 0, updatedMs: nowMs },
        'Arbitrum One|BTC-USDT': { network: 'Arbitrum One', pair: 'BTC-USDT', active: false, regime: 'TREND_UP', entryPrice: null, peakPrice: null, sizeUsd: 0, hardSlPrice: null, chandelierStopPrice: null, unrealizedPnlUsd: 0, realizedPnlUsd: 0, tradesCount: 0, updatedMs: nowMs },
        'Solana|SOL-USDT': { network: 'Solana', pair: 'SOL-USDT', active: false, regime: 'TREND_UP', entryPrice: null, peakPrice: null, sizeUsd: 0, hardSlPrice: null, chandelierStopPrice: null, unrealizedPnlUsd: 0, realizedPnlUsd: 0, tradesCount: 0, updatedMs: nowMs }
      }
    },
    orders: buildInitialOrders(nowMs),
    trades: [],
    paperSummary: {
      mode: 'PAPER',
      initialEquityUsd: 1000.0,
      finalEquityUsd: 1000.0,
      trades: 0,
      cycles: []
    },
    heartbeat: {
      tsMs: nowMs,
      strategyVersion: 'V4',
      status: 'OK'
    },
    wfoRuns: {},
    activeWfoJobId: null
  };
}

let config = defaultConfig();
let logs = defaultLogs();
let state = defaultState();
let telegramQueue = [];
let nextUpdateId = 1000;
let nextMsgId = 5000;
let storedSupabaseState = null;
const startedAt = Date.now();
const ports = {};

function persistState() {
  if (!STATE_FILE) return;
  const dir = path.dirname(STATE_FILE);
  if (!fs.existsSync(dir)) fs.mkdirSync(dir, { recursive: true });
  const tmp = STATE_FILE + '.tmp';
  fs.writeFileSync(tmp, JSON.stringify({ config_v4: config.v4Api, state }), 'utf8');
  fs.renameSync(tmp, STATE_FILE);
}

function loadPersistedState() {
  if (!STATE_FILE || !fs.existsSync(STATE_FILE)) return;
  try {
    const raw = JSON.parse(fs.readFileSync(STATE_FILE, 'utf8'));
    if (raw && raw.state) {
      state = Object.assign(defaultState(), raw.state);
    }
    if (raw && raw.config_v4) {
      config.v4Api = Object.assign(config.v4Api, raw.config_v4);
    }
  } catch {}
}

loadPersistedState();

function readJsonBody(req) {
  return new Promise((resolve) => {
    const chunks = [];
    req.on('data', (c) => chunks.push(c));
    req.on('end', () => {
      const raw = Buffer.concat(chunks).toString('utf8').trim();
      if (!raw) return resolve({ raw: '', json: null, parseError: false });
      try {
        resolve({ raw, json: JSON.parse(raw), parseError: false });
      } catch {
        resolve({ raw, json: null, parseError: true });
      }
    });
    req.on('error', () => resolve({ raw: '', json: null, parseError: false }));
  });
}

function sendJson(res, status, obj) {
  const body = JSON.stringify(obj);
  res.writeHead(status, {
    'Content-Type': 'application/json; charset=utf-8',
    'Content-Length': Buffer.byteLength(body),
    'Cache-Control': 'no-store'
  });
  res.end(body);
}

function sendText(res, status, contentType, text) {
  const buf = Buffer.isBuffer(text) ? text : Buffer.from(text, 'utf8');
  res.writeHead(status, {
    'Content-Type': contentType,
    'Content-Length': buf.length,
    'Cache-Control': 'no-store'
  });
  res.end(buf);
}

function sleep(ms) {
  return new Promise((r) => setTimeout(r, ms));
}

function checkBearer(req, url) {
  if (url.searchParams.has('token') || url.searchParams.has('auth')) {
    return false;
  }
  const auth = req.headers['authorization'];
  if (!auth || typeof auth !== 'string') return false;
  const prefix = 'Bearer ';
  if (!auth.startsWith(prefix)) return false;
  const given = Buffer.from(auth.slice(prefix.length), 'utf8');
  const expected = Buffer.from(AUTH_TOKEN, 'utf8');
  if (given.length !== expected.length) return false;
  return crypto.timingSafeEqual(given, expected);
}

function base58MockSig(prefix) {
  const alphabet = '123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz';
  let out = prefix;
  let h = crypto.createHash('sha256').update(prefix + Date.now()).digest();
  for (let i = 0; out.length < 88; i++) {
    out += alphabet[h[i % h.length] % alphabet.length];
  }
  return out.slice(0, 88);
}

// --- Upstream EVM RPC ---
function handleSingleRpc(item, slotCfg) {
  const id = item && item.id !== undefined ? item.id : 1;
  const method = item && item.method ? String(item.method) : '';
  const params = item && Array.isArray(item.params) ? item.params : [];

  if (slotCfg.mode === 'revert' && (method === 'eth_call' || method === 'eth_estimateGas')) {
    return { jsonrpc: '2.0', id, error: { code: -32000, message: 'execution reverted' } };
  }

  let result = '0x0';
  switch (method) {
    case 'eth_chainId':
      result = slotCfg.mode === 'wrong_chain' ? '0x1' : (slotCfg.chainIdHex || '0xa4b1');
      break;
    case 'eth_blockNumber':
      result = '0x1122334';
      break;
    case 'eth_gasPrice':
      result = '0x1312d00';
      break;
    case 'eth_getCode':
      if (slotCfg.codeMode === 'eip7702') {
        result = '0xef0100' + 'aa'.repeat(20);
      } else {
        result = '0x';
      }
      break;
    case 'eth_getBalance':
      result = '0xde0b6b3a7640000';
      break;
    case 'eth_getTransactionCount':
      result = '0x2';
      break;
    case 'eth_call': {
      const to = params[0] && params[0].to ? String(params[0].to).toLowerCase() : '';
      if (to === '0x000000000000000000000000000000000000006c') {
        // ArbGasInfo.getL1BaseFeeEstimate -> 0.015 gwei
        result = '0x' + (15000000).toString(16).padStart(64, '0');
      } else {
        result = slotCfg.callResultHex || ('0x' + '0'.repeat(63) + '1');
      }
      break;
    }
    case 'eth_estimateGas':
      result = '0x2dc6c';
      break;
    case 'eth_sendRawTransaction':
      result = '0x' + crypto.createHash('sha256').update(String(Date.now())).digest('hex');
      break;
    case 'eth_getTransactionReceipt':
      result = {
        transactionHash: params[0] || ('0x' + '1'.repeat(64)),
        status: slotCfg.mode === 'revert_receipt' ? '0x0' : '0x1',
        blockNumber: '0x1122334',
        gasUsed: '0x24000'
      };
      break;
    default:
      result = '0x0';
      break;
  }
  return { jsonrpc: '2.0', id, result };
}

function makeRpcHandler(slotKey, logKey) {
  return async (req, res) => {
    const slotCfg = config[slotKey];
    const { json } = await readJsonBody(req);
    const items = Array.isArray(json) ? json : [json];
    const methods = items.map((x) => (x && x.method ? String(x.method) : 'unknown'));

    if (slotCfg.delayMs > 0) await sleep(slotCfg.delayMs);

    const effectiveMode = slotCfg.mode;
    if (effectiveMode !== 'ok' && effectiveMode !== 'revert' && effectiveMode !== 'wrong_chain' && slotCfg.failCountBeforeOk > 0) {
      slotCfg.failCountBeforeOk -= 1;
      if (slotCfg.failCountBeforeOk === 0) slotCfg.mode = 'ok';
    }

    if (effectiveMode === 'http_429') {
      logs.rpc[logKey].push({ ts: Date.now(), methods, mode: effectiveMode, status: 429, path: req.url });
      return sendJson(res, 429, { error: 'rate limited' });
    }
    if (effectiveMode === 'http_503') {
      logs.rpc[logKey].push({ ts: Date.now(), methods, mode: effectiveMode, status: 503, path: req.url });
      return sendJson(res, 503, { error: 'service unavailable' });
    }
    if (effectiveMode === 'timeout') {
      logs.rpc[logKey].push({ ts: Date.now(), methods, mode: effectiveMode, status: 0, path: req.url });
      await sleep(slotCfg.timeoutHoldMs || 5000);
      if (!res.writableEnded) {
        try { req.socket.destroy(); } catch {}
      }
      return;
    }

    logs.rpc[logKey].push({ ts: Date.now(), methods, mode: effectiveMode, status: 200, path: req.url });
    if (Array.isArray(json)) return sendJson(res, 200, json.map((item) => handleSingleRpc(item, slotCfg)));
    return sendJson(res, 200, handleSingleRpc(json, slotCfg));
  };
}

// --- Upstream Solana RPC, Jupiter, Jito ---
function makeSolanaRpcHandler(slotKey, logKey) {
  return async (req, res) => {
    const slotCfg = config[slotKey];
    const { json } = await readJsonBody(req);
    const method = json && json.method ? String(json.method) : 'unknown';
    const id = json && json.id !== undefined ? json.id : 1;

    if (slotCfg.delayMs > 0) await sleep(slotCfg.delayMs);
    if (slotCfg.mode === 'http_429') {
      logs.solanaRpc[logKey].push({ ts: Date.now(), method, status: 429 });
      return sendJson(res, 429, { error: 'solana rate limited' });
    }
    if (slotCfg.mode === 'http_503') {
      logs.solanaRpc[logKey].push({ ts: Date.now(), method, status: 503 });
      return sendJson(res, 503, { error: 'solana unavailable' });
    }

    logs.solanaRpc[logKey].push({ ts: Date.now(), method, status: 200 });
    let result = null;
    switch (method) {
      case 'getHealth':
        result = 'ok';
        break;
      case 'getVersion':
        result = { 'solana-core': '2.0.18', 'feature-set': 123456 };
        break;
      case 'getLatestBlockhash':
        result = {
          context: { slot: Number(slotCfg.blockHeight || 295000100) },
          value: {
            blockhash: 'GH7ome3EiwEr7tu9JuTh2dpYWBJK3z69Xm1ZE3MEE6JC',
            lastValidBlockHeight: Number(slotCfg.lastValidBlockHeight || 295000250)
          }
        };
        break;
      case 'getBlockHeight':
        result = slotCfg.mode === 'expired_blockhash'
          ? Number(slotCfg.lastValidBlockHeight || 295000250) + 50
          : Number(slotCfg.blockHeight || 295000100);
        break;
      case 'getBalance':
        result = { context: { slot: 295000100 }, value: Math.round(Number(slotCfg.solReserve || 0.25) * 1e9) };
        break;
      case 'getRecentPrioritizationFees':
        result = [{ slot: 295000100, prioritizationFee: 15000 }];
        break;
      case 'simulateTransaction':
        result = { context: { slot: 295000100 }, value: { err: null, unitsConsumed: 185000 } };
        break;
      case 'sendTransaction':
        result = base58MockSig('5J7');
        break;
      case 'getSignatureStatuses':
        result = {
          context: { slot: 295000105 },
          value: slotCfg.mode === 'expired_blockhash'
            ? [null]
            : [{ slot: 295000102, confirmations: 3, err: null, confirmationStatus: 'confirmed' }]
        };
        break;
      default:
        result = {};
        break;
    }
    return sendJson(res, 200, { jsonrpc: '2.0', id, result });
  };
}

async function handleJupiter(req, res) {
  const url = new URL(req.url, 'http://127.0.0.1');
  const cfg = config.jupiter;
  if (cfg.mode === 'http_500') {
    logs.jupiter.push({ ts: Date.now(), path: url.pathname, status: 500 });
    return sendJson(res, 500, { error: 'jupiter mock error' });
  }
  if (url.pathname === '/v6/quote') {
    logs.jupiter.push({ ts: Date.now(), path: url.pathname, status: 200 });
    const inAmount = url.searchParams.get('amount') || '100000000';
    return sendJson(res, 200, {
      inputMint: url.searchParams.get('inputMint') || 'Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB',
      inAmount,
      outputMint: url.searchParams.get('outputMint') || 'So11111111111111111111111111111111111111112',
      outAmount: '604594921',
      otherAmountThreshold: '601571946',
      swapMode: 'ExactIn',
      slippageBps: Number(url.searchParams.get('slippageBps') || 50),
      priceImpactPct: cfg.mode === 'high_impact' ? '4.25' : String(cfg.priceImpactPct || '0.08'),
      routePlan: [{ swapInfo: { label: 'Orca Whirlpool', inAmount, outAmount: '604594921', feeAmount: '150000' }, percent: 100 }]
    });
  }
  if (url.pathname === '/v6/swap' && req.method === 'POST') {
    await readJsonBody(req);
    logs.jupiter.push({ ts: Date.now(), path: url.pathname, status: 200 });
    return sendJson(res, 200, {
      swapTransaction: Buffer.from('mock-solana-versioned-transaction-payload').toString('base64'),
      lastValidBlockHeight: Number(config.solanaRpcPrimary.lastValidBlockHeight || 295000250)
    });
  }
  return sendJson(res, 404, { error: 'unknown jupiter path' });
}

async function handleJito(req, res) {
  const { json } = await readJsonBody(req);
  const id = json && json.id !== undefined ? json.id : 1;
  logs.jito.push({ ts: Date.now(), method: json && json.method ? json.method : 'sendBundle', body: json });
  if (config.jito.mode === 'http_500') {
    return sendJson(res, 500, { jsonrpc: '2.0', id, error: { code: -32000, message: 'jito mock error' } });
  }
  return sendJson(res, 200, { jsonrpc: '2.0', id, result: 'jito-bundle-' + crypto.randomBytes(8).toString('hex') });
}

// --- Telegram ---
function hasUnbalancedMarkdown(text) {
  if (!text) return false;
  const noEscapes = String(text).replace(/\\[*_`\[\]\\]/g, '');
  const countIn = (str, ch) => (str.match(new RegExp('\\' + ch, 'g')) || []).length;
  if (countIn(noEscapes, '`') % 2 !== 0) return true;
  const outsideCode = noEscapes.replace(/```[\s\S]*?```/g, '').replace(/`[^`]*`/g, '');
  if (countIn(outsideCode, '*') % 2 !== 0) return true;
  if (countIn(outsideCode, '_') % 2 !== 0) return true;
  if (countIn(outsideCode, '[') !== countIn(outsideCode, ']')) return true;
  return false;
}

function escapeMarkdown(str) {
  return String(str).replace(/([_*`\[\]])/g, '\\$1');
}

function processTelegramCommand(chatId, text) {
  const allowed = String(config.telegram.allowedChatId || '777001');
  if (String(chatId) !== allowed) {
    return { ignored: true };
  }
  const cmd = String(text || '').trim().split(/\s+/)[0].toLowerCase();
  let reply = null;
  if (cmd === '/v4' || cmd === '/status') {
    const sig = computeSignal('ETH-USDT', config.v4Api.scenario);
    reply = `ATH V4 Status | Regime: ${escapeMarkdown(sig.regime)} | Equity: $${state.paperAccount.equityUsd.toFixed(2)} | Halted: ${state.halted}`;
  } else if (cmd === '/pnl') {
    reply = `ATH V4 PnL | Mode: ${state.runtimeConfig.mode} | Equity: $${state.paperAccount.equityUsd.toFixed(2)} | PnL: $${state.paperAccount.totalPnlUsd.toFixed(2)} | Trades: ${state.paperAccount.tradesCount}`;
  } else if (cmd === '/halt') {
    state.halted = true;
    persistState();
    reply = 'ATH V4 HALTED: Kill switch activated.';
  } else if (cmd === '/resume') {
    if (config.v4Api.killSwitch) {
      reply = 'RESUME BLOCKED: KILL_SWITCH=true in environment.';
    } else {
      state.halted = false;
      persistState();
      reply = 'ATH V4 RESUMED: Trading re-enabled.';
    }
  } else if (cmd.startsWith('/echo')) {
    reply = `Echo: ${escapeMarkdown(String(text || '').slice(5).trim())}`;
  }
  if (reply !== null) {
    logs.telegram.sentMessages.push({
      ts: Date.now(),
      chat_id: String(chatId),
      text: reply,
      parse_mode: 'Markdown'
    });
  }
  return { ignored: false, reply };
}

async function handleTelegram(req, res) {
  const url = new URL(req.url, 'http://127.0.0.1');
  const m = url.pathname.match(/^\/bot[^/]+\/(.+)$/);
  if (!m) return sendJson(res, 404, { ok: false, description: 'not found' });
  const method = m[1];
  if (config.telegram.mode === 'http_500') {
    return sendJson(res, 500, { ok: false, error_code: 500, description: 'mock telegram 500' });
  }
  if (method === 'getMe') {
    logs.telegram.getMeCount += 1;
    return sendJson(res, 200, { ok: true, result: { id: 999001, is_bot: true, first_name: 'ATH V4 Mock', username: config.telegram.botUsername } });
  }
  if (method === 'getUpdates') {
    const { json } = await readJsonBody(req);
    const offsetRaw = url.searchParams.get('offset') ?? (json && json.offset);
    const offset = offsetRaw !== null && offsetRaw !== undefined ? Number(offsetRaw) : 0;
    logs.telegram.getUpdatesCount += 1;
    const due = telegramQueue.filter((u) => u.update_id >= offset);
    if (due.length > 0) {
      const maxId = due[due.length - 1].update_id;
      telegramQueue = telegramQueue.filter((u) => u.update_id > maxId);
    }
    return sendJson(res, 200, { ok: true, result: due });
  }
  if (method === 'sendMessage') {
    const { json } = await readJsonBody(req);
    const body = json || {};
    const text = String(body.text || '');
    const parseMode = body.parse_mode || null;
    if (config.telegram.strictMarkdown && parseMode && parseMode.toLowerCase().includes('markdown') && hasUnbalancedMarkdown(text)) {
      return sendJson(res, 400, { ok: false, error_code: 400, description: "Bad Request: can't parse entities" });
    }
    logs.telegram.sentMessages.push({
      ts: Date.now(),
      chat_id: body.chat_id !== undefined ? String(body.chat_id) : '',
      text,
      parse_mode: parseMode
    });
    return sendJson(res, 200, { ok: true, result: { message_id: nextMsgId++, chat: { id: body.chat_id }, text } });
  }
  return sendJson(res, 404, { ok: false, description: `unknown method ${method}` });
}

// --- Supabase ---
async function handleSupabase(req, res) {
  if (config.supabase.delayMs > 0) await sleep(config.supabase.delayMs);
  if (config.supabase.mode === 'http_503') return sendJson(res, 503, { message: 'mock supabase unavailable' });
  if (config.supabase.mode === 'timeout') {
    await sleep(6000);
    if (!res.writableEnded) {
      try { req.socket.destroy(); } catch {}
    }
    return;
  }
  const apikey = req.headers['apikey'];
  const auth = req.headers['authorization'];
  if (!apikey || !auth || !String(auth).startsWith('Bearer ')) {
    return sendJson(res, 401, { message: 'missing apikey or bearer authorization' });
  }
  const url = new URL(req.url, 'http://127.0.0.1');
  const { json } = await readJsonBody(req);
  const ts = Date.now();

  if (url.pathname === '/rest/v1/v3_state') {
    if (req.method === 'GET') {
      logs.supabase.getStateCount += 1;
      return sendJson(res, 200, storedSupabaseState ? [storedSupabaseState] : []);
    }
    if (req.method === 'POST') {
      storedSupabaseState = json;
      logs.supabase.v3State.push({ ts, prefer: req.headers['prefer'] || '', body: json });
      return sendJson(res, 201, [json]);
    }
  }
  const tableMap = {
    '/rest/v1/pair_states': 'pairStates',
    '/rest/v1/orders': 'orders',
    '/rest/v1/wfo_runs': 'wfoRuns',
    '/rest/v1/runtime_config': 'runtimeConfig',
    '/rest/v1/trades': 'trades',
    '/rest/v1/bot_events': 'botEvents'
  };
  const bucket = tableMap[url.pathname];
  if (bucket) {
    if (req.method === 'GET') return sendJson(res, 200, logs.supabase[bucket].map((x) => x.body));
    if (req.method === 'POST') {
      logs.supabase[bucket].push({ ts, prefer: req.headers['prefer'] || '', body: json });
      return sendJson(res, 201, [json]);
    }
  }
  return sendJson(res, 404, { message: `unknown path ${url.pathname}` });
}

// --- OKX & Kraken (Pair-Aware, up to 17520 bars) ---
function getPairSeries(pair, count) {
  const base = loadBaseCandles();
  const n = Math.min(base.length, Math.max(1, count));
  const slice = base.slice(base.length - n);
  const scale = pairScale(pair);
  if (scale === 1.0) return slice;
  return slice.map((c) => ({
    ts: c.ts,
    open: Number((c.open * scale).toFixed(4)),
    high: Number((c.high * scale).toFixed(4)),
    low: Number((c.low * scale).toFixed(4)),
    close: Number((c.close * scale).toFixed(4)),
    volume: c.volume
  }));
}

function handleOkx(req, res) {
  logs.feeds.okxCalls += 1;
  const cfg = config.okx;
  if (cfg.mode === 'http_500') return sendJson(res, 500, { code: '50000', msg: 'mock okx 500', data: [] });
  const url = new URL(req.url, 'http://127.0.0.1');
  const instId = url.searchParams.get('instId') || 'ETH-USDT';

  if (url.pathname === '/api/v5/market/ticker') {
    if (cfg.mode === 'empty') return sendJson(res, 200, { code: '0', msg: '', data: [] });
    const px = instId === 'ETH-USDT' && cfg.tickerPrice ? Number(cfg.tickerPrice) : pairReferencePrice(instId, config);
    return sendJson(res, 200, {
      code: '0',
      msg: '',
      data: [{ instId, bidPx: (px - px * 0.0002).toFixed(4), askPx: (px + px * 0.0002).toFixed(4), ts: String(Date.now()) }]
    });
  }
  if (url.pathname === '/api/v5/market/candles' || url.pathname === '/api/v5/market/history-candles') {
    if (cfg.mode === 'empty') return sendJson(res, 200, { code: '0', msg: '', data: [] });
    const limit = Math.min(300, Math.max(1, Number(url.searchParams.get('limit') || 300)));
    const afterParam = url.searchParams.get('after');
    let bars = Array.isArray(cfg.candles) && cfg.candles.length > 0 && instId === 'ETH-USDT'
      ? cfg.candles.map((c) => ({ ts: Number(c.ts_ms !== undefined ? c.ts_ms : c.ts), open: c.open, high: c.high, low: c.low, close: c.close, volume: c.volume }))
      : getPairSeries(instId, 17520);
    bars = bars.slice().sort((a, b) => a.ts - b.ts);
    if (afterParam !== null && afterParam !== '') {
      const afterTs = Number(afterParam);
      bars = bars.filter((c) => c.ts < afterTs);
    }
    const desc = bars.reverse().slice(0, limit).map((c) => [
      String(c.ts), String(c.open), String(c.high), String(c.low), String(c.close), String(c.volume !== undefined ? c.volume : 120.5), '0', '0', '1'
    ]);
    return sendJson(res, 200, { code: '0', msg: '', data: desc });
  }
  return sendJson(res, 404, { code: '404', msg: 'not found', data: [] });
}

function krakenPairToCanonical(kPair) {
  const up = String(kPair || '').toUpperCase();
  if (up.includes('XBT') || up.includes('BTC')) return 'BTC-USDT';
  if (up.includes('SOL')) return 'SOL-USDT';
  return 'ETH-USDT';
}

function handleKraken(req, res) {
  logs.feeds.krakenCalls += 1;
  const cfg = config.kraken;
  if (cfg.mode === 'http_500') return sendJson(res, 500, { error: ['mock kraken 500'] });
  const url = new URL(req.url, 'http://127.0.0.1');
  const kPair = url.searchParams.get('pair') || 'ETHUSDT';
  const canonical = krakenPairToCanonical(kPair);

  if (url.pathname === '/0/public/Ticker') {
    if (cfg.mode === 'empty') return sendJson(res, 200, { error: [], result: {} });
    const px = canonical === 'ETH-USDT' && cfg.tickerPrice ? Number(cfg.tickerPrice) : pairReferencePrice(canonical, config);
    return sendJson(res, 200, {
      error: [],
      result: { [kPair]: { b: [(px - px * 0.0002).toFixed(4), '1', '1.000'], a: [(px + px * 0.0002).toFixed(4), '1', '1.000'] } }
    });
  }
  if (url.pathname === '/0/public/OHLC') {
    if (cfg.mode === 'empty') return sendJson(res, 200, { error: [], result: { [kPair]: [] } });
    const rawBars = Array.isArray(cfg.candles) && cfg.candles.length > 0 && canonical === 'ETH-USDT'
      ? cfg.candles.map((c) => ({ ts: Number(c.ts_ms !== undefined ? c.ts_ms : c.ts), open: c.open, high: c.high, low: c.low, close: c.close, volume: c.volume }))
      : getPairSeries(canonical, 720);
    const sorted = rawBars.slice().sort((a, b) => a.ts - b.ts);
    const rows = sorted.map((c) => [
      Math.floor(c.ts / 1000), String(c.open), String(c.high), String(c.low), String(c.close), '0', String(c.volume !== undefined ? c.volume : 120.5), 1
    ]);
    const last = sorted[sorted.length - 1];
    rows.push([Math.floor(last.ts / 1000) + 3600, String(last.close), String(last.close), String(last.close), String(last.close), '0', '0', 0]);
    return sendJson(res, 200, { error: [], result: { [kPair]: rows, last: Math.floor(last.ts / 1000) } });
  }
  return sendJson(res, 404, { error: ['not found'] });
}

// --- V4 Quant & API Simulation ---
function computeSignal(pair, scenarioOverride) {
  const scen = String(scenarioOverride || config.v4Api.scenario || 'trend_up').toLowerCase();
  const net = config.v4Api.network || 'Arbitrum One';
  const key = `${net}|${pair}`;
  const ps = state.paperAccount.pairStates[key] || {
    network: net, pair, active: false, regime: 'TREND_UP', entryPrice: null, peakPrice: null, hardSlPrice: null, chandelierStopPrice: null, unrealizedPnlUsd: 0, realizedPnlUsd: 0, tradesCount: 0
  };
  const close = pairReferencePrice(pair, config);
  const candlesLoaded = scen === 'under_warmup' ? 120 : Number(config.v4Api.candlesCount || 520);
  const warmupReady = candlesLoaded >= 505;
  const rc = state.runtimeConfig;
  const targetVolPct = Number(rc.targetVolPct || 18.0);
  const kellyFraction = Number(rc.kellyFraction || 0.35);

  let regime = 'TREND_UP';
  let probs = { TREND_UP: 0.72, RANGE_MR: 0.16, VOL_EXPANSION: 0.07, BEAR_SHIELD: 0.05 };
  let dwellBars = 6;
  let action = 'BUY';
  let reason = 'TREND_PULLBACK_ENTRY';
  let chop24 = 41.2;
  let pVol505 = 0.44;
  let yzVol = 0.24;
  let ewmaVol = 0.22;
  let ema168 = Number((close * 0.992).toFixed(4));
  let ema480 = Number((close * 0.975).toFixed(4));
  let ema480Slope24h = 0.0042;
  let adx14 = 29.4;
  let plusDi14 = 28.5;
  let minusDi14 = 12.1;
  let vRatio = 1.24;
  let requiredTargetBps = 28.5;
  let expectedEdgeBps = 62.0;

  if (scen === 'under_warmup') {
    action = 'HOLD';
    reason = 'WARMUP_INSUFFICIENT';
    dwellBars = 1;
  } else if (scen === 'range_mr') {
    regime = 'RANGE_MR';
    probs = { TREND_UP: 0.18, RANGE_MR: 0.68, VOL_EXPANSION: 0.08, BEAR_SHIELD: 0.06 };
    chop24 = 58.4;
    pVol505 = 0.52;
    action = 'BUY';
    reason = 'RANGE_MR_ZPULLBACK';
  } else if (scen === 'range_blocked_chop') {
    regime = 'RANGE_MR';
    probs = { TREND_UP: 0.24, RANGE_MR: 0.56, VOL_EXPANSION: 0.12, BEAR_SHIELD: 0.08 };
    chop24 = 43.0;
    pVol505 = 0.84;
    action = 'HOLD';
    reason = 'RANGE_MR_GATED_CHOP_VOL';
  } else if (scen === 'vol_expansion') {
    regime = 'VOL_EXPANSION';
    probs = { TREND_UP: 0.06, RANGE_MR: 0.08, VOL_EXPANSION: 0.78, BEAR_SHIELD: 0.08 };
    dwellBars = 1;
    yzVol = 0.68;
    ewmaVol = 0.64;
    pVol505 = 0.95;
    action = 'HOLD';
    reason = 'CASH_SHIELD_VOL_EXPANSION';
  } else if (scen === 'bear_shield') {
    regime = 'BEAR_SHIELD';
    probs = { TREND_UP: 0.04, RANGE_MR: 0.06, VOL_EXPANSION: 0.14, BEAR_SHIELD: 0.76 };
    dwellBars = 1;
    ema168 = Number((close * 1.025).toFixed(4));
    ema480 = Number((close * 1.055).toFixed(4));
    ema480Slope24h = -0.0085;
    plusDi14 = 11.2;
    minusDi14 = 33.8;
    action = 'HOLD';
    reason = 'CASH_SHIELD_BEAR';
  } else if (scen === 'low_edge') {
    action = 'HOLD';
    reason = 'EDGE_BELOW_REQUIRED_TARGET';
    expectedEdgeBps = 14.0;
  } else if (scen === 'zero_volume') {
    vRatio = 0.0;
    yzVol = 0.18;
    action = 'HOLD';
    reason = 'ZERO_VOLUME_BAR';
  } else if (scen === 'dwell_resist') {
    regime = 'TREND_UP';
    dwellBars = 2;
    probs = { TREND_UP: 0.51, RANGE_MR: 0.34, VOL_EXPANSION: 0.08, BEAR_SHIELD: 0.07 };
    action = 'HOLD';
    reason = 'DWELL_HOLD_BELOW_4';
  }

  if (state.halted || config.v4Api.killSwitch) {
    action = 'HOLD';
    reason = 'KILL_SWITCH_HALTED';
  }

  const peakEq = Math.max(1000.0, Number(state.paperAccount.peakEquityUsd || 1000.0));
  const curEq = Number(state.paperAccount.equityUsd || 1000.0);
  const drawdownPct = peakEq > 0 ? Math.max(0, Number((((peakEq - curEq) / peakEq) * 100).toFixed(4))) : 0;
  const ddHeatMult = Number(Math.max(0.25, Math.min(1.0, 1.0 - (drawdownPct / 100.0) * 3.5)).toFixed(4));
  const volTargetMult = Number(Math.max(0.25, Math.min(1.5, (targetVolPct / 100.0) / Math.max(0.08, ewmaVol))).toFixed(4));
  const kellyMult = Number(Math.max(0.0, Math.min(1.0, kellyFraction)).toFixed(4));
  const finalSizePct = Number(Math.min(95.0, Math.max(0.0, volTargetMult * kellyMult * ddHeatMult * 100.0)).toFixed(2));

  const rawSlBps = Math.round(220 + ewmaVol * 380);
  const hardSlBps = Math.max(220, Math.min(480, rawSlBps));
  const entryPrice = ps.active && ps.entryPrice ? Number(ps.entryPrice) : close;
  const hardSlPrice = Number((entryPrice * (1 - hardSlBps / 10000)).toFixed(4));
  const chandelierStopPrice = ps.active && ps.chandelierStopPrice
    ? Number(ps.chandelierStopPrice)
    : Number((close * (1 - (hardSlBps * 0.85) / 10000)).toFixed(4));

  return {
    pair,
    network: net,
    timestampMs: Date.now(),
    strategyVersion: rc.strategyVersion || 'V4',
    warmupRequired: 505,
    warmupReady,
    candlesLoaded,
    regime,
    regimeProbs: probs,
    dwellBars,
    action,
    reason,
    expectedEdgeBps,
    indicators: {
      close,
      ema168,
      ema480,
      ema480Slope24h,
      er24: 0.42,
      er168: 0.36,
      chop24,
      adx14,
      plusDi14,
      minusDi14,
      yzVol,
      ewmaVol,
      pVol505,
      zTrend: Number(((close - ema480) / Math.max(1e-6, close * 0.02)).toFixed(4)),
      zPullback: -0.68,
      vRatio
    },
    sizing: {
      targetVolPct,
      kellyFraction,
      volTargetMult,
      kellyMult,
      ddHeatMult,
      peakEquityUsd: peakEq,
      drawdownPct,
      finalSizePct,
      requiredTargetBps
    },
    levels: {
      hardSlBps,
      hardSlPrice,
      chandelierStopPrice,
      entryPrice: ps.active ? entryPrice : null,
      active: Boolean(ps.active),
      pnlPct: ps.active && entryPrice > 0 ? Number((((close - entryPrice) / entryPrice) * 100).toFixed(3)) : 0.0
    }
  };
}

function runSimulatedBacktest(reqBody) {
  const pair = reqBody.pair || state.runtimeConfig.tradingPair || 'ETH-USDT';
  if (!SUPPORTED_PAIRS.includes(pair)) {
    return { status: 400, body: { error: 'invalid_pair', detail: `unsupported pair ${pair}` } };
  }
  let bars = reqBody.bars !== undefined ? Number(reqBody.bars) : 1500;
  if (!Number.isInteger(bars) || bars < 100 || bars > 17520) {
    return { status: 422, body: { error: 'invalid_bars', detail: 'bars must be an integer in 100..=17520' } };
  }
  const initialUsd = Number(reqBody.initialCapitalUsd || 1000.0);
  const targetVolPct = Number(reqBody.targetVolPct || state.runtimeConfig.targetVolPct || 18.0);
  const kellyFraction = Number(reqBody.kellyFraction || state.runtimeConfig.kellyFraction || 0.35);

  const candles = getPairSeries(pair, bars);
  const equityCurve = [];
  const trades = [];
  let eq = initialUsd;
  let peakEq = initialUsd;
  let maxDd = 0;
  let feesPaidUsd = 0;
  const firstClose = candles[0].close;

  // Causal EMA168 / EMA480 simulation
  let ema168 = candles[0].close;
  let ema480 = candles[0].close;
  const k168 = 2 / 169;
  const k480 = 2 / 481;
  let inPos = false;
  let entryPx = 0;
  let entryTs = 0;
  let peakPx = 0;
  let posNotional = 0;
  const sizeScale = Math.min(0.95, Math.max(0.15, (targetVolPct / 18.0) * (kellyFraction / 0.35) * 0.55));
  let regimeIdx = 0;
  const regimes = ['TREND_UP', 'RANGE_MR'];

  for (let i = 0; i < candles.length; i++) {
    const c = candles[i];
    if (i > 0) {
      ema168 = c.close * k168 + ema168 * (1 - k168);
      ema480 = c.close * k480 + ema480 * (1 - k480);
    }

    if (i >= 505) {
      if (!inPos && c.close > ema480 && c.close <= ema168 * 1.015) {
        inPos = true;
        entryPx = c.close * 1.0005;
        entryTs = c.ts;
        peakPx = c.high;
        posNotional = eq * sizeScale;
        const fee = posNotional * 0.0006;
        eq -= fee;
        feesPaidUsd += fee;
      } else if (inPos) {
        if (c.high > peakPx) peakPx = c.high;
        const hardSl = entryPx * 0.968;
        const chandelier = peakPx * 0.965;
        const stopPx = Math.max(hardSl, peakPx >= entryPx * 1.02 ? chandelier : hardSl);
        if (c.low <= stopPx || i === candles.length - 1) {
          const exitPx = c.low <= stopPx ? stopPx * 0.9995 : c.close;
          const grossRet = (exitPx - entryPx) / entryPx;
          const grossPnl = posNotional * grossRet;
          const fee = posNotional * 0.0006;
          const netPnl = grossPnl - fee;
          eq += grossPnl - fee;
          feesPaidUsd += fee;
          trades.push({
            entryTime: Math.floor(entryTs / 1000),
            exitTime: Math.floor(c.ts / 1000),
            entryPx: Number(entryPx.toFixed(4)),
            exitPx: Number(exitPx.toFixed(4)),
            notionalUsd: Number(posNotional.toFixed(2)),
            feeUsd: Number((fee * 2).toFixed(4)),
            gasUsd: 0.016,
            netPnlUsd: Number(netPnl.toFixed(4)),
            pnlPct: Number(((netPnl / posNotional) * 100).toFixed(3)),
            regime: regimes[regimeIdx % 2],
            reason: c.low <= hardSl ? 'HARD_SL' : (i === candles.length - 1 ? 'END_OF_DATA' : 'CHANDELIER_EXIT')
          });
          regimeIdx++;
          inPos = false;
        }
      }
    }

    const markEq = inPos ? eq + posNotional * ((c.close - entryPx) / entryPx) : eq;
    if (markEq > peakEq) peakEq = markEq;
    const ddPct = peakEq > 0 ? ((peakEq - markEq) / peakEq) * 100 : 0;
    if (ddPct > maxDd) maxDd = ddPct;
    const bhEq = initialUsd * (c.close / firstClose);
    equityCurve.push({
      ts: c.ts,
      v4EquityUsd: Number(markEq.toFixed(2)),
      buyHoldEquityUsd: Number(bhEq.toFixed(2)),
      drawdownPct: Number(ddPct.toFixed(3))
    });
  }

  const finalUsd = equityCurve.length > 0 ? equityCurve[equityCurve.length - 1].v4EquityUsd : initialUsd;
  const totalReturnPct = ((finalUsd - initialUsd) / initialUsd) * 100;
  const years = Math.max(bars / 8760, 1 / 365);
  const aprPct = (Math.pow(Math.max(0.01, finalUsd / initialUsd), 1 / years) - 1) * 100;
  const wins = trades.filter((t) => t.netPnlUsd > 0);
  const losses = trades.filter((t) => t.netPnlUsd <= 0);
  const grossWin = wins.reduce((s, t) => s + t.netPnlUsd, 0);
  const grossLoss = Math.abs(losses.reduce((s, t) => s + t.netPnlUsd, 0));
  const pf = grossLoss > 0 ? grossWin / grossLoss : (grossWin > 0 ? 3.2 : 0.0);
  const calmar = maxDd > 0 ? aprPct / maxDd : (aprPct > 0 ? 5.5 : 0.0);
  const avgHoldHours = trades.length > 0
    ? trades.reduce((s, t) => s + Math.max(1, (t.exitTime - t.entryTime) / 3600), 0) / trades.length
    : 0;
  const bhReturnPct = ((candles[candles.length - 1].close - firstClose) / firstClose) * 100;

  const byRegime = {};
  for (const r of ['TREND_UP', 'RANGE_MR', 'VOL_EXPANSION', 'BEAR_SHIELD']) {
    byRegime[r] = { regime: r, trades: 0, wins: 0, netPnlUsd: 0, retSum: 0 };
  }
  for (const t of trades) {
    const b = byRegime[t.regime] || byRegime.TREND_UP;
    b.trades += 1;
    if (t.netPnlUsd > 0) b.wins += 1;
    b.netPnlUsd += t.netPnlUsd;
    b.retSum += t.pnlPct;
  }
  const regimeAttribution = Object.values(byRegime).map((b) => ({
    regime: b.regime,
    trades: b.trades,
    winRatePct: b.trades > 0 ? Number(((b.wins / b.trades) * 100).toFixed(2)) : 0,
    netPnlUsd: Number(b.netPnlUsd.toFixed(2)),
    avgReturnPct: b.trades > 0 ? Number((b.retSum / b.trades).toFixed(3)) : 0
  }));

  return {
    status: 200,
    body: {
      pair,
      bars,
      timeframe: '1H',
      candlesLoaded: bars,
      warmupRequired: 505,
      warmupReady: bars >= 505,
      degraded: false,
      sources: ['okx', 'kraken'],
      metrics: {
        initialUsd: Number(initialUsd.toFixed(2)),
        finalUsd: Number(finalUsd.toFixed(2)),
        totalReturnPct: Number(totalReturnPct.toFixed(2)),
        aprPct: Number(aprPct.toFixed(2)),
        maxDdPct: Number(maxDd.toFixed(2)),
        calmar: Number(calmar.toFixed(2)),
        sharpe: trades.length > 0 ? 1.85 : 0.0,
        profitFactor: Number(pf.toFixed(2)),
        winRatePct: trades.length > 0 ? Number(((wins.length / trades.length) * 100).toFixed(2)) : 0.0,
        tradesCount: trades.length,
        avgHoldHours: Number(avgHoldHours.toFixed(1)),
        feesPaidUsd: Number(feesPaidUsd.toFixed(4)),
        buyHoldReturnPct: Number(bhReturnPct.toFixed(2))
      },
      equityCurve,
      regimeAttribution,
      trades
    }
  };
}

function executeSimulatedWorkerStep(body) {
  const action = String((body && body.action) || 'auto').toLowerCase();
  const pair = (body && body.pair) || state.runtimeConfig.tradingPair || 'ETH-USDT';
  const net = config.v4Api.network || 'Arbitrum One';
  const key = `${net}|${pair}`;
  const nowMs = Date.now();
  const curHour = Math.floor(nowMs / 3600000);
  const px = Number((body && body.price) || pairReferencePrice(pair, config));

  if (state.halted || config.v4Api.killSwitch) {
    return { executed: false, blockedByHalt: true, reason: 'HALTED' };
  }
  if (!state.paperAccount.pairStates[key]) {
    state.paperAccount.pairStates[key] = { network: net, pair, active: false, regime: 'TREND_UP', entryPrice: null, peakPrice: null, sizeUsd: 0, hardSlPrice: null, chandelierStopPrice: null, unrealizedPnlUsd: 0, realizedPnlUsd: 0, tradesCount: 0, updatedMs: nowMs };
  }
  const ps = state.paperAccount.pairStates[key];

  if (action === 'failed_live_swap') {
    const ord = {
      id: `ord-fail-${nowMs}`,
      clientOrderId: `cli-fail-${nowMs}`,
      network: net,
      pair,
      side: 'BUY',
      status: 'FAILED',
      amountIn: '350000000',
      minAmountOut: '136500000000000000',
      amountOut: null,
      txHash: null,
      explorerUrl: null,
      feeTier: 500,
      nonce: 21,
      lastValidBlockHeight: null,
      errorCode: 'SIMULATE_TX_REVERT',
      errorMessage: 'execution reverted',
      createdMs: nowMs,
      updatedMs: nowMs
    };
    state.orders.unshift(ord);
    ps.active = false;
    ps.updatedMs = nowMs;
    persistState();
    return { executed: false, order: ord, active: ps.active };
  }

  if (action === 'recovery_reconcile') {
    const stale = state.orders.find((o) => ['BROADCAST', 'CONFIRMING', 'UNKNOWN'].includes(o.status));
    if (stale) {
      stale.status = 'CONFIRMED';
      stale.amountOut = stale.minAmountOut;
      stale.updatedMs = nowMs;
    }
    persistState();
    return { reconciled: Boolean(stale), orderId: stale ? stale.id : null };
  }

  if (action === 'same_hour_tick' && state.paperAccount.lastTickHour === curHour && ps.active) {
    return { executed: false, deduplicated: true, reason: 'SAME_HOUR_TICK' };
  }

  if (action === 'buy' || (!ps.active && action === 'auto')) {
    const sizeUsd = Number((state.paperAccount.cashUsd * 0.35).toFixed(2));
    ps.active = true;
    ps.regime = 'TREND_UP';
    ps.entryPrice = px;
    ps.peakPrice = px;
    ps.sizeUsd = sizeUsd;
    ps.hardSlPrice = Number((px * 0.968).toFixed(4));
    ps.chandelierStopPrice = Number((px * 0.972).toFixed(4));
    ps.updatedMs = nowMs;
    state.paperAccount.cashUsd = Number((state.paperAccount.cashUsd - sizeUsd).toFixed(2));
    state.paperAccount.deployedUsd = Number((state.paperAccount.deployedUsd + sizeUsd).toFixed(2));
    state.paperAccount.lastTickHour = curHour;

    const orderId = `ord-buy-${nowMs}`;
    const ord = {
      id: orderId,
      clientOrderId: `cli-buy-${nowMs}`,
      network: net,
      pair,
      side: 'BUY',
      status: 'CONFIRMED',
      amountIn: String(Math.round(sizeUsd * 1e6)),
      minAmountOut: '130000000000000000',
      amountOut: '132000000000000000',
      txHash: null,
      explorerUrl: null,
      feeTier: net === 'Solana' ? null : 500,
      nonce: null,
      lastValidBlockHeight: null,
      errorCode: null,
      errorMessage: null,
      createdMs: nowMs,
      updatedMs: nowMs
    };
    state.orders.unshift(ord);
    const trade = {
      tradeId: `tr-buy-${nowMs}`,
      cycleId: `cyc-${nowMs}`,
      pair,
      network: net,
      side: 'BUY',
      mode: state.runtimeConfig.mode || 'PAPER',
      atMs: nowMs,
      fillPriceUsd: px,
      valueUsd: sizeUsd,
      feeUsd: Number((sizeUsd * 0.0005).toFixed(4)),
      gasUsd: 0.008,
      realizedPnlUsd: null,
      txHash: null
    };
    state.trades.unshift(trade);
    state.heartbeat = { tsMs: nowMs, strategyVersion: 'V4', status: 'OK' };
    state.paperSummary.cycles.push({ tsMs: nowMs, pair, action: 'BUY', equityUsd: state.paperAccount.equityUsd });
    if (state.paperSummary.cycles.length > 100) {
      state.paperSummary.cycles = state.paperSummary.cycles.slice(state.paperSummary.cycles.length - 100);
    }
    logs.supabase.pairStates.push({ ts: nowMs, body: ps });
    logs.supabase.orders.push({ ts: nowMs, body: ord });
    logs.supabase.trades.push({ ts: nowMs, body: trade });
    logs.telegram.sentMessages.push({
      ts: nowMs,
      chat_id: String(config.telegram.allowedChatId || '777001'),
      text: `BUY ${pair} @ $${px.toFixed(2)} (${state.runtimeConfig.mode})`,
      parse_mode: 'Markdown'
    });
    persistState();
    return { executed: true, side: 'BUY', order: ord, pairState: ps };
  }

  if (action === 'rally' && ps.active) {
    ps.peakPrice = Math.max(Number(ps.peakPrice || px), px);
    ps.chandelierStopPrice = Number((ps.peakPrice * 0.972).toFixed(4));
    ps.unrealizedPnlUsd = Number((ps.sizeUsd * ((px - ps.entryPrice) / ps.entryPrice)).toFixed(2));
    ps.updatedMs = nowMs;
    persistState();
    return { executed: true, side: 'HOLD_RALLY', pairState: ps };
  }

  if (action === 'exit' || (ps.active && action === 'auto')) {
    const entry = Number(ps.entryPrice || px * 0.95);
    const sizeUsd = Number(ps.sizeUsd || 350);
    const pnl = Number((sizeUsd * ((px - entry) / entry) - 0.35).toFixed(2));
    ps.active = false;
    ps.realizedPnlUsd = Number(((ps.realizedPnlUsd || 0) + pnl).toFixed(2));
    ps.unrealizedPnlUsd = 0;
    ps.tradesCount = Number(ps.tradesCount || 0) + 1;
    ps.updatedMs = nowMs;

    state.paperAccount.deployedUsd = Math.max(0, Number((state.paperAccount.deployedUsd - sizeUsd).toFixed(2)));
    state.paperAccount.cashUsd = Number((state.paperAccount.cashUsd + sizeUsd + pnl).toFixed(2));
    state.paperAccount.equityUsd = Number((state.paperAccount.cashUsd + state.paperAccount.deployedUsd).toFixed(2));
    if (state.paperAccount.equityUsd > state.paperAccount.peakEquityUsd) {
      state.paperAccount.peakEquityUsd = state.paperAccount.equityUsd;
    }
    state.paperAccount.totalPnlUsd = Number((state.paperAccount.equityUsd - state.paperAccount.initialEquityUsd).toFixed(2));
    state.paperAccount.tradesCount += 1;
    if (pnl > 0) state.paperAccount.wins += 1; else state.paperAccount.losses += 1;

    const ord = {
      id: `ord-exit-${nowMs}`,
      clientOrderId: `cli-exit-${nowMs}`,
      network: net,
      pair,
      side: 'EXIT',
      status: 'CONFIRMED',
      amountIn: '132000000000000000',
      minAmountOut: String(Math.round((sizeUsd + pnl) * 0.99 * 1e6)),
      amountOut: String(Math.round((sizeUsd + pnl) * 1e6)),
      txHash: null,
      explorerUrl: null,
      feeTier: net === 'Solana' ? null : 500,
      nonce: null,
      lastValidBlockHeight: null,
      errorCode: null,
      errorMessage: null,
      createdMs: nowMs,
      updatedMs: nowMs
    };
    state.orders.unshift(ord);
    const trade = {
      tradeId: `tr-exit-${nowMs}`,
      cycleId: `cyc-${nowMs - 1000}`,
      pair,
      network: net,
      side: 'EXIT',
      mode: state.runtimeConfig.mode || 'PAPER',
      atMs: nowMs,
      fillPriceUsd: px,
      valueUsd: Number((sizeUsd + pnl).toFixed(2)),
      feeUsd: 0.35,
      gasUsd: 0.012,
      realizedPnlUsd: pnl,
      txHash: null
    };
    state.trades.unshift(trade);
    state.paperSummary.finalEquityUsd = state.paperAccount.equityUsd;
    state.paperSummary.trades = state.paperAccount.tradesCount;
    state.paperSummary.cycles.push({ tsMs: nowMs, pair, action: 'CHANDELIER_EXIT', equityUsd: state.paperAccount.equityUsd, pnlUsd: pnl });
    if (state.paperSummary.cycles.length > 100) {
      state.paperSummary.cycles = state.paperSummary.cycles.slice(state.paperSummary.cycles.length - 100);
    }
    state.heartbeat = { tsMs: nowMs, strategyVersion: 'V4', status: 'OK' };
    logs.supabase.pairStates.push({ ts: nowMs, body: ps });
    logs.supabase.orders.push({ ts: nowMs, body: ord });
    logs.supabase.trades.push({ ts: nowMs, body: trade });
    logs.telegram.sentMessages.push({
      ts: nowMs,
      chat_id: String(config.telegram.allowedChatId || '777001'),
      text: `CHANDELIER_EXIT ${pair} @ $${px.toFixed(2)} | PnL: $${pnl.toFixed(2)}`,
      parse_mode: 'Markdown'
    });
    persistState();
    return { executed: true, side: 'EXIT', pnlUsd: pnl, order: ord, pairState: ps };
  }

  return { executed: false, reason: 'NO_OP' };
}

function httpRpcCall(targetUrl, method) {
  return new Promise((resolve) => {
    const u = new URL(targetUrl);
    const req = http.request({
      hostname: u.hostname,
      port: u.port,
      path: u.pathname,
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      timeout: 1500
    }, (res) => {
      const chunks = [];
      res.on('data', (c) => chunks.push(c));
      res.on('end', () => {
        const body = Buffer.concat(chunks).toString('utf8');
        let parsed = null;
        try { parsed = JSON.parse(body); } catch {}
        resolve({ status: res.statusCode, body, json: parsed });
      });
    });
    req.on('error', () => resolve({ status: 0, body: '', json: null }));
    req.on('timeout', () => { req.destroy(); resolve({ status: 0, body: '', json: null }); });
    req.write(JSON.stringify({ jsonrpc: '2.0', id: 1, method: method || 'eth_blockNumber', params: [] }));
    req.end();
  });
}

async function probeArbitrumRpcEndpoints(method) {
  if (!config.v4Api.rpcConfigured || config.v4Api.rpcOffline || !ports.rpcPrimary) {
    return { activeEndpoint: 'offline', endpoints: [] };
  }
  const defs = [
    { key: 'primary', label: 'Primary', url: `http://127.0.0.1:${ports.rpcPrimary}` },
    { key: 'fallback_1', label: 'Fallback 1', url: `http://127.0.0.1:${ports.rpcFallback1}` },
    { key: 'fallback_2', label: 'Fallback 2', url: `http://127.0.0.1:${ports.rpcFallback2}` }
  ];
  let activeEndpoint = 'offline';
  const endpoints = [];
  let reverted = false;
  const effectiveMethod = method || (config.rpcPrimary.mode === 'revert' ? 'eth_call' : 'eth_blockNumber');
  for (const d of defs) {
    const t0 = Date.now();
    const resp = await httpRpcCall(d.url, effectiveMethod);
    const latencyMs = Math.max(0, Date.now() - t0);
    const isJsonRpcRevert = resp.status === 200 && resp.json && resp.json.error;
    const up = resp.status === 200 && !isJsonRpcRevert;
    if (isJsonRpcRevert) {
      reverted = true;
      activeEndpoint = d.key;
    } else if (up && activeEndpoint === 'offline') {
      activeEndpoint = d.key;
    }
    endpoints.push({
      label: d.label,
      host: '127.0.0.1',
      active: activeEndpoint === d.key,
      up: resp.status === 200,
      latencyMs: resp.status === 200 ? latencyMs : null,
      lastOkAtMs: resp.status === 200 ? Date.now() : null,
      consecutiveFailures: resp.status === 200 ? 0 : 1
    });
    if (reverted || (method && up)) break;
  }
  return { activeEndpoint, reverted, endpoints };
}

function buildFallbackHarnessHtml() {
  return `<!doctype html>
<html lang="vi">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>ATH Bot V4 Quantitative Terminal</title>
<style>
  * { box-sizing: border-box; }
  body { margin: 0; font-family: system-ui, -apple-system, sans-serif; background: #0f1115; color: #e6ebf2; overflow-x: hidden; }
  .wrap { max-width: 1240px; margin: 0 auto; padding: 12px; display: flex; flex-direction: column; gap: 12px; }
  .card { background: #161a22; border: 1px solid #262c38; border-radius: 10px; padding: 12px; }
  .row { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .between { justify-content: space-between; }
  .pill { font-size: 12px; padding: 4px 8px; border-radius: 999px; background: #1f2532; border: 1px solid #30394b; }
  .pill.bad { background: #3b171b; border-color: #7c2d36; color: #ffb4bc; }
  .btn { background: #232a38; color: #e6ebf2; border: 1px solid #364156; border-radius: 6px; padding: 6px 10px; cursor: pointer; font-size: 13px; }
  .btn.primary { background: #2d6cdf; border-color: #2d6cdf; }
  .tab-strip { display: flex; flex-wrap: wrap; gap: 6px; }
  .tab-item[aria-selected="true"] { background: #2d6cdf; border-color: #2d6cdf; }
  .grid2 { display: grid; grid-template-columns: 1fr 340px; gap: 12px; }
  .grid4 { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 8px; }
  @media (max-width: 720px) { .grid2, .grid4 { grid-template-columns: 1fr; } }
  canvas { display: block; width: 100%; height: 220px; background: #101319; border: 1px solid #222834; border-radius: 6px; }
  table { width: 100%; border-collapse: collapse; font-size: 12px; }
  th, td { text-align: left; padding: 6px; border-bottom: 1px solid #232a36; }
  .table-wrap { max-height: 240px; overflow-y: auto; }
  .hidden { display: none; }
</style>
</head>
<body>
<div class="wrap">
  <header class="card row between">
    <div class="row">
      <strong>ATH BOT V4</strong>
      <span id="hdr-net-pill" class="pill">Arbitrum One</span>
      <span id="hdr-halt-pill" class="pill bad hidden">HALTED · DỪNG KHẨN CẤP</span>
    </div>
    <div class="row">
      <span id="token-state" class="pill">Chưa kết nối</span>
      <input id="token" type="password" placeholder="API Token" />
      <button id="btn-apply-token" class="btn primary" type="button">Áp dụng</button>
    </div>
  </header>

  <nav class="tab-strip" role="tablist">
    <button type="button" role="tab" aria-selected="true" class="btn tab-item" data-tab="overview">Tổng quan</button>
    <button type="button" role="tab" aria-selected="false" class="btn tab-item" data-tab="swap">Chi tiết swap</button>
    <button type="button" role="tab" aria-selected="false" class="btn tab-item" data-tab="telemetry">Telemetry</button>
    <button type="button" role="tab" aria-selected="false" class="btn tab-item" data-tab="simulator">Mô phỏng V4</button>
    <button type="button" role="tab" aria-selected="false" class="btn tab-item" data-tab="service">Cài đặt &amp; Cloud</button>
  </nav>

  <section id="view-overview" class="col">
    <div class="card row between" aria-label="Bộ quét đa cặp trực tiếp">
      <div class="row" id="scanner-pairs">
        <button type="button" class="btn pair-btn" data-pair="ETH-USDT">ETH-USDT</button>
        <button type="button" class="btn pair-btn" data-pair="BTC-USDT">BTC-USDT</button>
        <button type="button" class="btn pair-btn" data-pair="SOL-USDT">SOL-USDT</button>
      </div>
      <div id="portfolio-hero" class="row" aria-label="Tổng quan tài sản và vị thế">
        <span class="pill" id="hero-eq">Equity: $1,000.00</span>
        <span class="pill" id="hero-dd">DD: 0.00%</span>
      </div>
    </div>

    <div class="grid2" style="margin-top:12px">
      <div style="display:flex;flex-direction:column;gap:12px;">
        <div class="card">
          <div class="row between" style="margin-bottom:8px;">
            <strong id="chart-title">BINANCE:ETHUSDT · ETH-USDT · 1H</strong>
            <span class="pill">EMA 168 / EMA 480 · V4 Overlays</span>
          </div>
          <div class="lwc"><canvas id="main-chart" width="680" height="220"></canvas></div>
        </div>

        <div class="card" id="decision-card">
          <h3 id="decision-heading" style="margin:0 0 6px 0;">Quyết định V4</h3>
          <div class="decision-intent" id="decision-intent">HOLD</div>
          <div id="decision-reason" style="font-size:12px;opacity:.8;"></div>
        </div>

        <div class="card" id="quant-regime-panel" data-testid="quant-regime-panel">
          <h3 style="margin:0 0 8px 0;">QuantRegimePanel · Online Bayesian Filter</h3>
          <div class="grid4" id="regime-probs-grid">
            <div class="pill">TREND_UP: <span id="p-trend">0.72</span></div>
            <div class="pill">RANGE_MR: <span id="p-range">0.16</span></div>
            <div class="pill">VOL_EXPANSION: <span id="p-vol">0.07</span></div>
            <div class="pill">BEAR_SHIELD: <span id="p-bear">0.05</span></div>
          </div>
          <div class="row" style="margin-top:8px;font-size:12px;">
            <span class="pill">Yang-Zhang / EWMA / P_vol505</span>
            <span class="pill">Kelly &amp; VolTarget · DD Heat-Decay</span>
          </div>
        </div>
      </div>

      <aside class="card" id="trades-panel">
        <div class="row between" style="margin-bottom:8px;">
          <h3 id="trades-heading" style="margin:0;">Sổ lệnh</h3>
          <div class="row">
            <button type="button" class="btn subtab-btn" data-subtab="trades">Giao dịch</button>
            <button type="button" class="btn subtab-btn" data-subtab="orders">Order FSM</button>
          </div>
        </div>
        <div id="pane-trades" class="table-wrap">
          <table><thead><tr><th>Pair</th><th>Side</th><th>Price</th></tr></thead><tbody id="trades-tbody"></tbody></table>
        </div>
        <div id="pane-orders" class="table-wrap hidden">
          <table><thead><tr><th>Pair</th><th>Side</th><th>Status</th></tr></thead><tbody id="orders-tbody"></tbody></table>
        </div>
      </aside>
    </div>
  </section>

  <section id="view-swap" class="card hidden">
    <h1>Chi tiết một lệnh swap</h1>
    <div id="swap-details-body" aria-label="Mô hình chi phí swap">Đang tải...</div>
  </section>

  <section id="view-telemetry" class="card hidden">
    <h2>Telemetry &amp; RPC Health</h2>
    <div id="telemetry-body">RPC primary: 127.0.0.1 · 1 ms</div>
  </section>

  <section id="view-simulator" class="card hidden">
    <h2>Mô phỏng V4 · Backtest &amp; Rolling Purged WFO</h2>
    <div class="row" style="margin-bottom:10px;">
      <button type="button" class="btn preset-btn" data-bars="505">505 bars</button>
      <button type="button" class="btn preset-btn" data-bars="1500">1500 bars</button>
      <button type="button" class="btn preset-btn" data-bars="8760">8760 bars</button>
      <button type="button" class="btn preset-btn" data-bars="17520">17520 bars</button>
      <button type="button" class="btn primary" id="btn-run-wfo">Chạy WFO (Purged)</button>
      <span id="wfo-status" class="pill">Sẵn sàng</span>
    </div>
    <div id="wfo-error-banner" class="pill bad hidden"></div>
    <div class="grid2">
      <div>
        <canvas id="bt-equity-canvas" width="600" height="180"></canvas>
        <div style="margin-top:8px;font-size:12px;">Underwater Drawdown</div>
        <canvas id="bt-dd-canvas" width="600" height="120"></canvas>
      </div>
      <div>
        <div id="sim-metrics" style="font-size:13px;margin-bottom:10px;">Win Rate · Max Drawdown · Profit Factor</div>
        <div id="dsr-scorecard" class="card" style="margin-bottom:10px;">DSR: — · OOS/IS Sharpe: —</div>
        <div class="table-wrap">
          <table><thead><tr><th>Regime</th><th>Trades</th><th>Net PnL</th></tr></thead><tbody id="regime-attr-tbody"></tbody></table>
        </div>
      </div>
    </div>
  </section>

  <section id="view-service" class="card hidden">
    <h2>Cài đặt &amp; Cloud</h2>
    <div class="row" style="margin-bottom:8px;">
      <label>Target Vol % <input id="cfg-target-vol" type="number" value="18" style="width:80px;" /></label>
      <label>Kelly Fraction <input id="cfg-kelly" type="number" step="0.05" value="0.35" style="width:80px;" /></label>
      <button type="button" class="btn primary" id="btn-save-runtime">Áp dụng ngay</button>
      <span id="cfg-save-status" class="pill"></span>
    </div>
    <div id="readiness-grid" style="font-size:12px;">RPC Online · Allowlist · Địa chỉ Ví · Private Key · LIVE_CONFIRM · Kill Switch mở</div>
  </section>
</div>
<script>
(function(){
  let token = '';
  let currentPair = 'ETH-USDT';
  const tvMap = { 'ETH-USDT': 'BINANCE:ETHUSDT', 'BTC-USDT': 'BINANCE:BTCUSDT', 'SOL-USDT': 'BINANCE:SOLUSDT' };
  function headers() { return token ? { 'Authorization': 'Bearer ' + token, 'Content-Type': 'application/json' } : { 'Content-Type': 'application/json' }; }
  function drawDemoCanvas(id, color) {
    const c = document.getElementById(id);
    if (!c) return;
    const ctx = c.getContext('2d');
    if (!ctx) return;
    ctx.clearRect(0, 0, c.width, c.height);
    ctx.strokeStyle = color;
    ctx.lineWidth = 2;
    ctx.beginPath();
    for (let i = 0; i < 40; i++) {
      const x = (i / 39) * c.width;
      const y = c.height * 0.7 - Math.sin(i * 0.25) * 25 - i * 1.4;
      if (i === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
    }
    ctx.stroke();
  }
  async function loadAll() {
    if (!token) return;
    const [st, sig, port, ord, mkt] = await Promise.all([
      fetch('/api/status', { headers: headers() }).then(r => r.json()),
      fetch('/api/v4/signal?pair=' + encodeURIComponent(currentPair), { headers: headers() }).then(r => r.json()),
      fetch('/api/v4/portfolio', { headers: headers() }).then(r => r.json()),
      fetch('/api/orders?limit=20', { headers: headers() }).then(r => r.json()),
      fetch('/api/market?pair=' + encodeURIComponent(currentPair), { headers: headers() }).then(r => r.json())
    ]);
    document.getElementById('token-state').textContent = 'Đã kết nối';
    document.getElementById('hdr-net-pill').textContent = st.network || 'Arbitrum One';
    document.getElementById('hdr-halt-pill').classList.toggle('hidden', !st.halted);
    document.getElementById('hero-eq').textContent = 'Equity: $' + Number(port.equityUsd || 1000).toFixed(2);
    document.getElementById('hero-dd').textContent = 'DD: ' + Number(port.drawdownPct || 0).toFixed(2) + '%';
    document.getElementById('chart-title').textContent = (tvMap[currentPair] || 'BINANCE:ETHUSDT') + ' · ' + currentPair + ' · 1H';
    document.getElementById('decision-intent').textContent = sig.action || 'HOLD';
    document.getElementById('decision-reason').textContent = (sig.regime || '') + ' · ' + (sig.reason || '');
    if (sig.regimeProbs) {
      document.getElementById('p-trend').textContent = sig.regimeProbs.TREND_UP;
      document.getElementById('p-range').textContent = sig.regimeProbs.RANGE_MR;
      document.getElementById('p-vol').textContent = sig.regimeProbs.VOL_EXPANSION;
      document.getElementById('p-bear').textContent = sig.regimeProbs.BEAR_SHIELD;
    }
    const ordersTb = document.getElementById('orders-tbody');
    ordersTb.innerHTML = (ord.orders || []).slice(0, 12).map(o => '<tr><td>' + o.pair + '</td><td>' + o.side + '</td><td>' + o.status + '</td></tr>').join('');
    const sw = mkt.swap || {};
    const netText = (st.network || '').toLowerCase().includes('solana')
      ? 'Solana Mainnet (ed25519) · Solscan · ' + (sw.baseFeeLamports || 5000) + ' lamports'
      : 'Arbitrum One L2 (EVM) · Arbiscan · L1+L2 Gas $' + Number(sw.gasUsd || 0.015).toFixed(4);
    document.getElementById('swap-details-body').textContent = netText + ' · Giá từng nguồn OKX/Kraken · Ứng viên theo fee tier';
    document.getElementById('telemetry-body').textContent = 'RPC activeEndpoint: ' + ((st.host && st.host.rpc && st.host.rpc.activeEndpoint) || 'primary') + ' · 1 ms';
    drawDemoCanvas('main-chart', '#4ea1ff');
  }
  async function runBacktest(bars) {
    if (!token) return;
    const res = await fetch('/api/v4/backtest', {
      method: 'POST', headers: headers(),
      body: JSON.stringify({ pair: currentPair, bars: Number(bars) })
    }).then(r => r.json());
    const m = res.metrics || {};
    document.getElementById('sim-metrics').textContent =
      'Win Rate: ' + m.winRatePct + '% · Max Drawdown: ' + m.maxDdPct + '% · Profit Factor: ' + m.profitFactor + ' · APR: ' + m.aprPct + '%';
    document.getElementById('regime-attr-tbody').innerHTML =
      (res.regimeAttribution || []).map(r => '<tr><td>' + r.regime + '</td><td>' + r.trades + '</td><td>$' + r.netPnlUsd + '</td></tr>').join('');
    drawDemoCanvas('bt-equity-canvas', '#38d399');
    drawDemoCanvas('bt-dd-canvas', '#f87171');
  }
  async function runWfo() {
    if (!token) return;
    const banner = document.getElementById('wfo-error-banner');
    banner.classList.add('hidden');
    const resp = await fetch('/api/v4/wfo', { method: 'POST', headers: headers(), body: JSON.stringify({ pair: currentPair, bars: 4320 }) });
    const data = await resp.json();
    if (resp.status === 409) {
      banner.textContent = 'WFO đang chạy (' + data.activeJobId + ')';
      banner.classList.remove('hidden');
      return;
    }
    document.getElementById('wfo-status').textContent = 'RUNNING';
    for (let i = 0; i < 20; i++) {
      await new Promise(r => setTimeout(r, 120));
      const job = await fetch('/api/v4/wfo/' + data.jobId, { headers: headers() }).then(r => r.json());
      if (job.status === 'COMPLETED' && job.result) {
        document.getElementById('wfo-status').textContent = 'COMPLETED';
        document.getElementById('dsr-scorecard').textContent = 'DSR: ' + job.result.dsr + ' · OOS/IS Sharpe: ' + job.result.oosIsSharpe + ' · Folds: ' + job.result.profitableFoldsPct + '%';
        break;
      }
    }
  }
  document.getElementById('btn-apply-token').addEventListener('click', () => {
    token = document.getElementById('token').value.trim();
    loadAll();
  });
  document.querySelectorAll('.tab-item').forEach(btn => {
    btn.addEventListener('click', () => {
      const target = btn.getAttribute('data-tab');
      document.querySelectorAll('.tab-item').forEach(b => b.setAttribute('aria-selected', String(b === btn)));
      ['overview', 'swap', 'telemetry', 'simulator', 'service'].forEach(v => {
        document.getElementById('view-' + v).classList.toggle('hidden', v !== target);
      });
      if (target === 'simulator') runBacktest(1500);
    });
  });
  document.querySelectorAll('.pair-btn').forEach(btn => {
    btn.addEventListener('click', () => {
      currentPair = btn.getAttribute('data-pair');
      loadAll();
    });
  });
  document.querySelectorAll('.subtab-btn').forEach(btn => {
    btn.addEventListener('click', () => {
      const st = btn.getAttribute('data-subtab');
      document.getElementById('pane-trades').classList.toggle('hidden', st !== 'trades');
      document.getElementById('pane-orders').classList.toggle('hidden', st !== 'orders');
    });
  });
  document.querySelectorAll('.preset-btn').forEach(btn => {
    btn.addEventListener('click', () => runBacktest(Number(btn.getAttribute('data-bars'))));
  });
  document.getElementById('btn-run-wfo').addEventListener('click', runWfo);
  document.getElementById('btn-save-runtime').addEventListener('click', async () => {
    if (!token) return;
    const tv = Number(document.getElementById('cfg-target-vol').value);
    const kf = Number(document.getElementById('cfg-kelly').value);
    const res = await fetch('/api/config/runtime', {
      method: 'POST', headers: headers(),
      body: JSON.stringify({ targetVolPct: tv, kellyFraction: kf })
    });
    document.getElementById('cfg-save-status').textContent = res.ok ? 'Đã lưu' : 'Lỗi';
  });
})();
</script>
</body>
</html>`;
}

function serveStaticOrHarness(res, pathname) {
  if (!FORCE_FALLBACK_HARNESS && fs.existsSync(path.join(DIST_DIR, 'index.html'))) {
    const rel = pathname === '/' ? 'index.html' : pathname.replace(/^\/+/, '');
    const full = path.resolve(DIST_DIR, rel);
    if (full.startsWith(DIST_DIR) && fs.existsSync(full) && fs.statSync(full).isFile()) {
      const ext = path.extname(full).toLowerCase();
      const mime = ext === '.html' ? 'text/html; charset=utf-8'
        : ext === '.js' ? 'application/javascript; charset=utf-8'
        : ext === '.css' ? 'text/css; charset=utf-8'
        : ext === '.svg' ? 'image/svg+xml'
        : ext === '.json' ? 'application/json; charset=utf-8'
        : 'application/octet-stream';
      return sendText(res, 200, mime, fs.readFileSync(full));
    }
    if (pathname === '/' || !pathname.startsWith('/api/')) {
      return sendText(res, 200, 'text/html; charset=utf-8', fs.readFileSync(path.join(DIST_DIR, 'index.html')));
    }
  }
  return sendText(res, 200, 'text/html; charset=utf-8', buildFallbackHarnessHtml());
}

async function handleApi(req, res) {
  const url = new URL(req.url, 'http://127.0.0.1');
  const p = url.pathname;
  logs.apiRequests.push({ ts: Date.now(), method: req.method, path: p });

  if (req.method === 'GET' && p === '/health') {
    return sendJson(res, 200, {
      ok: true,
      local: true,
      uptimeMs: Date.now() - startedAt,
      strategyVersion: state.runtimeConfig.strategyVersion || 'V4'
    });
  }

  if (req.method === 'GET' && p === '/api/service/info') {
    return sendJson(res, 200, { product: 'ATH Bot V4', engineVersion: '4.0.0', deploymentMode: 'LOCAL', defaultExecutionMode: 'PAPER', tiers: [] });
  }

  if (p.startsWith('/api/') || p === '/halt' || p === '/resume') {
    if (!checkBearer(req, url)) {
      return sendJson(res, 401, {
        error: 'unauthorized',
        detail: 'Authorization: Bearer <token> required (query ?token= forbidden)'
      });
    }
  } else {
    return serveStaticOrHarness(res, p);
  }

  const net = config.v4Api.network || 'Arbitrum One';
  const isSolana = net.toLowerCase().includes('solana') || String(url.searchParams.get('network') || '').toLowerCase() === 'solana';
  const effectiveNet = isSolana ? 'Solana' : 'Arbitrum One';

  if (req.method === 'GET' && p === '/api/v4/signal') {
    const pair = url.searchParams.get('pair') || state.runtimeConfig.tradingPair || 'ETH-USDT';
    if (!SUPPORTED_PAIRS.includes(pair)) {
      return sendJson(res, 400, { error: 'invalid_pair', detail: `unsupported pair ${pair}` });
    }
    const scen = url.searchParams.get('scenario');
    return sendJson(res, 200, computeSignal(pair, scen));
  }

  if (req.method === 'GET' && p === '/api/v4/portfolio') {
    const pa = state.paperAccount;
    const peak = Math.max(1000.0, Number(pa.peakEquityUsd || 1000.0));
    const ddPct = peak > 0 ? Math.max(0, Number((((peak - pa.equityUsd) / peak) * 100).toFixed(3))) : 0;
    return sendJson(res, 200, {
      network: effectiveNet,
      mode: state.runtimeConfig.mode || 'PAPER',
      equityUsd: pa.equityUsd,
      peakEquityUsd: peak,
      drawdownPct: ddPct,
      cashUsd: pa.cashUsd,
      deployedUsd: pa.deployedUsd,
      totalPnlUsd: pa.totalPnlUsd,
      totalPnlPct: Number(((pa.totalPnlUsd / pa.initialEquityUsd) * 100).toFixed(2)),
      pairs: Object.values(pa.pairStates)
    });
  }

  if (req.method === 'POST' && p === '/api/v4/backtest') {
    const { json, parseError } = await readJsonBody(req);
    if (parseError || (json !== null && typeof json !== 'object')) {
      return sendJson(res, 400, { error: 'invalid_json', detail: 'malformed JSON body' });
    }
    const out = runSimulatedBacktest(json || {});
    return sendJson(res, out.status, out.body);
  }

  if (req.method === 'POST' && p === '/api/v4/wfo') {
    const { json, parseError } = await readJsonBody(req);
    if (parseError) return sendJson(res, 400, { error: 'invalid_json' });
    const reqBody = json || {};
    const bars = reqBody.bars !== undefined ? Number(reqBody.bars) : 4320;
    if (!Number.isFinite(bars) || bars < 2928) {
      return sendJson(res, 422, { error: 'insufficient_bars', detail: 'WFO requires >= 2928 bars (IS=2160 + Purge=48 + OOS=720)' });
    }
    if (state.activeWfoJobId && state.wfoRuns[state.activeWfoJobId] && state.wfoRuns[state.activeWfoJobId].status === 'RUNNING') {
      return sendJson(res, 409, { error: 'wfo_already_running', activeJobId: state.activeWfoJobId });
    }
    const jobId = 'wfo-' + crypto.randomBytes(4).toString('hex');
    const createdAt = Date.now();
    const job = {
      jobId,
      pair: reqBody.pair || state.runtimeConfig.tradingPair || 'ETH-USDT',
      status: 'RUNNING',
      progressPct: 10,
      elapsedMs: 0,
      createdAt,
      result: null,
      error: null
    };
    state.wfoRuns[jobId] = job;
    state.activeWfoJobId = jobId;
    const dur = Math.max(50, Number(config.v4Api.wfoDurationMs || 350));
    setTimeout(() => {
      const target = state.wfoRuns[jobId];
      if (!target) return;
      target.elapsedMs = Date.now() - createdAt;
      if (config.v4Api.wfoFail) {
        target.status = 'FAILED';
        target.error = 'simulated_wfo_failure';
      } else {
        target.status = 'COMPLETED';
        target.progressPct = 100;
        const folds = [1, 2, 3, 4, 5].map((i) => ({
          foldIndex: i,
          isSharpe: 1.92,
          oosSharpe: 1.38 + (i % 2) * 0.14,
          oosReturnPct: i === 4 ? -0.4 : 3.2 + i * 0.4,
          oosMaxDdPct: 2.1 + i * 0.4,
          tradesCount: 6 + i
        }));
        target.result = {
          dsr: 0.97,
          oosIsSharpe: 0.74,
          profitableFoldsPct: 80.0,
          maxFoldDdPct: 4.5,
          totalFolds: 5,
          folds,
          oosEquityCurve: [
            { ts: createdAt - 3600000 * 4, equityUsd: 1000.0, drawdownPct: 0.0 },
            { ts: createdAt - 3600000 * 3, equityUsd: 1042.5, drawdownPct: 0.0 },
            { ts: createdAt - 3600000 * 2, equityUsd: 1078.0, drawdownPct: 1.1 },
            { ts: createdAt - 3600000, equityUsd: 1124.8, drawdownPct: 0.0 },
            { ts: createdAt, equityUsd: 1168.4, drawdownPct: 0.0 }
          ]
        };
      }
      if (state.activeWfoJobId === jobId) state.activeWfoJobId = null;
      logs.supabase.wfoRuns.push({ ts: Date.now(), body: target });
      persistState();
    }, dur);
    return sendJson(res, 202, { jobId, status: 'RUNNING' });
  }

  if (req.method === 'GET' && p.startsWith('/api/v4/wfo/')) {
    const jobId = decodeURIComponent(p.slice('/api/v4/wfo/'.length));
    const job = state.wfoRuns[jobId];
    if (!job) return sendJson(res, 404, { error: 'not_found', detail: `unknown wfo job ${jobId}` });
    return sendJson(res, 200, {
      jobId: job.jobId,
      status: job.status,
      progressPct: job.progressPct,
      elapsedMs: job.status === 'RUNNING' ? (Date.now() - job.createdAt) : job.elapsedMs,
      result: job.result,
      error: job.error
    });
  }

  if (req.method === 'GET' && p === '/api/orders') {
    const pairFilter = url.searchParams.get('pair');
    const limit = Number(url.searchParams.get('limit') || 50);
    let rows = state.orders.slice();
    if (pairFilter) rows = rows.filter((o) => o.pair === pairFilter);
    return sendJson(res, 200, {
      orders: rows.slice(0, Math.max(1, limit)),
      explorer: isSolana ? 'https://solscan.io' : 'https://arbiscan.io'
    });
  }

  if (req.method === 'GET' && (p === '/api/config/runtime' || p === '/api/config/summary')) {
    return sendJson(res, 200, Object.assign({ ok: true }, state.runtimeConfig));
  }

  if (req.method === 'POST' && p === '/api/config/runtime') {
    const { json, parseError } = await readJsonBody(req);
    if (parseError || !json || typeof json !== 'object' || Array.isArray(json)) {
      return sendJson(res, 400, { error: 'invalid_runtime_config', detail: 'JSON object required' });
    }
    const next = Object.assign({}, state.runtimeConfig);
    if (json.tradingPair !== undefined) {
      if (!SUPPORTED_PAIRS.includes(json.tradingPair)) {
        return sendJson(res, 422, { error: 'invalid_runtime_config', detail: 'tradingPair invalid' });
      }
      next.tradingPair = json.tradingPair;
    }
    if (json.strategyVersion !== undefined) {
      if (!['V2', 'V3', 'V4'].includes(json.strategyVersion)) {
        return sendJson(res, 422, { error: 'invalid_runtime_config', detail: 'strategyVersion must be V2|V3|V4' });
      }
      next.strategyVersion = json.strategyVersion;
    }
    if (json.orderSizePct !== undefined) {
      const pct = Number(json.orderSizePct);
      if (!Number.isFinite(pct) || pct < 5 || pct > 95) {
        return sendJson(res, 422, { error: 'invalid_runtime_config', detail: 'orderSizePct must be 5..=95' });
      }
      next.orderSizePct = pct;
    }
    if (json.targetVolPct !== undefined) {
      const tv = Number(json.targetVolPct);
      if (!Number.isFinite(tv) || tv < 5 || tv > 50) {
        return sendJson(res, 422, { error: 'invalid_runtime_config', detail: 'targetVolPct must be 5..=50' });
      }
      next.targetVolPct = tv;
    }
    if (json.kellyFraction !== undefined) {
      const kf = Number(json.kellyFraction);
      if (!Number.isFinite(kf) || kf < 0.0 || kf > 1.0) {
        return sendJson(res, 422, { error: 'invalid_runtime_config', detail: 'kellyFraction must be 0.0..=1.0' });
      }
      next.kellyFraction = kf;
    }
    if (json.solanaJitoEnabled !== undefined) {
      next.solanaJitoEnabled = Boolean(json.solanaJitoEnabled);
      next.jitoEnabled = Boolean(json.solanaJitoEnabled);
    }
    if (json.hardSlBps !== undefined) {
      const sl = Number(json.hardSlBps);
      if (!Number.isFinite(sl) || sl < 100 || sl > 1500) {
        return sendJson(res, 422, { error: 'invalid_runtime_config', detail: 'hardSlBps must be 100..=1500' });
      }
      next.hardSlBps = sl;
    }
    state.runtimeConfig = next;
    logs.supabase.runtimeConfig.push({ ts: Date.now(), body: next });
    persistState();
    return sendJson(res, 200, Object.assign({ ok: true }, next));
  }

  if (req.method === 'POST' && p === '/api/paper/reset') {
    const { json } = await readJsonBody(req);
    const initEq = Number((json && json.initialEquityUsd) || 1000.0);
    const nowMs = Date.now();
    state.paperAccount.initialEquityUsd = initEq;
    state.paperAccount.equityUsd = initEq;
    state.paperAccount.peakEquityUsd = initEq;
    state.paperAccount.cashUsd = initEq;
    state.paperAccount.deployedUsd = 0.0;
    state.paperAccount.totalPnlUsd = 0.0;
    state.paperAccount.tradesCount = 0;
    state.paperAccount.wins = 0;
    state.paperAccount.losses = 0;
    for (const k of Object.keys(state.paperAccount.pairStates)) {
      const ps = state.paperAccount.pairStates[k];
      ps.active = false;
      ps.entryPrice = null;
      ps.peakPrice = null;
      ps.sizeUsd = 0;
      ps.hardSlPrice = null;
      ps.chandelierStopPrice = null;
      ps.unrealizedPnlUsd = 0;
      ps.realizedPnlUsd = 0;
      ps.tradesCount = 0;
      ps.updatedMs = nowMs;
    }
    state.trades = [];
    state.paperSummary = { mode: 'PAPER', initialEquityUsd: initEq, finalEquityUsd: initEq, trades: 0, cycles: [] };
    persistState();
    return sendJson(res, 200, { ok: true, initialEquityUsd: initEq, equityUsd: initEq });
  }

  if ((req.method === 'POST' && (p === '/api/halt' || p === '/halt'))) {
    state.halted = true;
    persistState();
    return sendJson(res, 200, { ok: true, action: 'HALT', halted: true });
  }

  if ((req.method === 'DELETE' && p === '/api/halt') || (req.method === 'POST' && (p === '/api/resume' || p === '/resume'))) {
    if (config.v4Api.killSwitch) {
      return sendJson(res, 409, { error: 'kill_switch_locked', detail: 'KILL_SWITCH=true in .env blocks resume' });
    }
    state.halted = false;
    persistState();
    return sendJson(res, 200, { ok: true, action: 'RESUME', halted: false });
  }

  if (req.method === 'GET' && p === '/api/status') {
    const rpcProbe = isSolana
      ? {
          activeEndpoint: config.v4Api.solanaConfigured ? (config.solanaRpcPrimary.mode === 'ok' ? 'primary' : 'fallback_1') : 'offline',
          endpoints: config.v4Api.solanaConfigured
            ? [{ label: 'Solana Primary', host: '127.0.0.1', active: true, up: config.solanaRpcPrimary.mode === 'ok', latencyMs: 2, lastOkAtMs: Date.now(), consecutiveFailures: 0 }]
            : []
        }
      : await probeArbitrumRpcEndpoints();
    const solReserve = Number(config.v4Api.solReserve !== undefined ? config.v4Api.solReserve : 0.25);
    const solGasReady = config.v4Api.solanaConfigured ? (solReserve >= 0.05) : false;
    const evmGasReady = rpcProbe.activeEndpoint !== 'offline';
    const sig = computeSignal(state.runtimeConfig.tradingPair || 'ETH-USDT');
    return sendJson(res, 200, {
      generatedAtMs: Date.now(),
      mode: state.runtimeConfig.mode || 'PAPER',
      strategyVersion: state.runtimeConfig.strategyVersion || 'V4',
      halted: Boolean(state.halted || config.v4Api.killSwitch),
      killSwitch: Boolean(config.v4Api.killSwitch),
      haltFilePresent: Boolean(state.halted),
      local: true,
      network: effectiveNet,
      chainId: isSolana ? 'mainnet-beta' : 42161,
      gasGwei: isSolana ? null : 0.02,
      priorityFeeMicroLamports: isSolana ? 15000 : null,
      computeUnits: isSolana ? 200000 : null,
      solReserve: isSolana ? solReserve : null,
      tier: 'V4-QUANT',
      equityUsd: state.paperAccount.equityUsd,
      deployableUsd: state.paperAccount.cashUsd,
      gasReady: isSolana ? solGasReady : evmGasReady,
      gasReason: isSolana ? (solGasReady ? 'SOL reserve OK' : 'Insufficient SOL reserve') : (evmGasReady ? 'ETH gas OK' : 'RPC offline'),
      gasReserveUsd: isSolana ? Number((solReserve * config.v4Api.solUsd).toFixed(2)) : 45.0,
      microMode: false,
      ethUsd: config.v4Api.ethUsd,
      solUsd: config.v4Api.solUsd,
      feedAgeMs: 420,
      feedSources: ['okx', 'kraken'],
      quoteAgeMs: 310,
      degraded: rpcProbe.activeEndpoint === 'offline',
      broadcasts: 0,
      riskState: sig.regime,
      circuitBreaker: 'idle',
      routing: isSolana ? 'JUPITER_V6' : 'CLASSIC',
      approvalState: 'APPROVED',
      pendingTx: false,
      pendingTxCount: 0,
      alerts: { total: 0, codes: {}, atMs: Date.now() },
      ledger: {
        initialEquityUsd: state.paperAccount.initialEquityUsd,
        finalEquityUsd: state.paperAccount.equityUsd,
        trades: state.paperAccount.tradesCount,
        wins: state.paperAccount.wins,
        losses: state.paperAccount.losses
      },
      host: {
        serviceRunning: true,
        uptimeMs: Date.now() - startedAt,
        lastExitCode: null,
        heartbeatAgeMs: Date.now() - state.heartbeat.tsMs,
        heartbeatFile: './data/heartbeat.json',
        diskFreePct: 68.5,
        dbSizeBytes: 131072,
        walSizeBytes: 4096,
        clockSkewMs: 2,
        watchdog: { enabled: true, armed: true, restarts24h: 0, note: null },
        backup: { lastOkAtMs: Date.now(), lastSizeBytes: 131072, nextDueAtMs: Date.now() + 3600000 },
        rpc: {
          primaryUp: rpcProbe.endpoints[0] ? rpcProbe.endpoints[0].up : false,
          primaryLatencyMs: rpcProbe.endpoints[0] ? rpcProbe.endpoints[0].latencyMs : null,
          fallbackUp: rpcProbe.endpoints[1] ? rpcProbe.endpoints[1].up : false,
          fallbackLatencyMs: rpcProbe.endpoints[1] ? rpcProbe.endpoints[1].latencyMs : null,
          lastOkAtMs: Date.now(),
          activeEndpoint: rpcProbe.activeEndpoint,
          endpoints: rpcProbe.endpoints,
          note: rpcProbe.activeEndpoint === 'offline' ? 'No RPC configured' : null
        },
        egressViolations: 0
      },
      wallet: {
        address: isSolana ? '7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU' : '0x95222290DD7278Aa3Ddd389Cc1E1d165CC4BAfe5',
        network: effectiveNet,
        isEoa: isSolana ? null : true,
        noncePending: isSolana ? null : 2,
        nonceLatest: isSolana ? null : 2
      },
      sources: { status: 'mock-v4-api' },
      notes: []
    });
  }

  if (req.method === 'GET' && p === '/api/market') {
    const pair = url.searchParams.get('pair') || state.runtimeConfig.tradingPair || 'ETH-USDT';
    const px = pairReferencePrice(pair, config);
    const nowMs = Date.now();
    return sendJson(res, 200, {
      generatedAtMs: nowMs,
      latency: {
        measuredAtMs: nowMs,
        rpc: { ms: 2, reason: null },
        okx: { ms: 8, reason: null },
        kraken: { ms: 11, reason: null },
        quoteSim: { ms: 3, reason: null },
        quoteAgeMs: 220,
        maxQuoteAgeMs: 5000,
        source: 'mock-v4',
        notes: []
      },
      pool: {
        pair: { side: 'BUY', symbolIn: 'USDT0', symbolOut: isSolana ? 'WSOL' : 'WETH', tokenIn: 'USDT0', tokenOut: isSolana ? 'WSOL' : 'WETH' },
        selected: {
          pool: isSolana ? 'HJPjoWUrhoZzkNfRpHuieeFk9WcZWjwy6PBjZ81ngndJ' : '0xC6962004f452bE9203591991D15f6b388e09E8D0',
          fee: 500,
          feeBps: 5,
          liquidity: '9854321000000',
          execPrice: px.toFixed(4),
          amountOut: '136500000000000000',
          gasEstimate: isSolana ? '200000' : '185000',
          ticksCrossed: 1,
          decisionBps: 4.5
        },
        reasonCode: null,
        reason: null,
        candidates: [
          { fee: 100, feeBps: 1, pool: '0x1111111111111111111111111111111111111111', liquidity: '100000', amountOut: '135900000000000000', gasEstimate: '185000', ticksCrossed: 1, execPrice: px.toFixed(4), netOutRaw: '135800000000000000', gasCostUsd: 0.015, chosen: false },
          { fee: 500, feeBps: 5, pool: '0xC6962004f452bE9203591991D15f6b388e09E8D0', liquidity: '9854321000000', amountOut: '136500000000000000', gasEstimate: '185000', ticksCrossed: 1, execPrice: px.toFixed(4), netOutRaw: '136400000000000000', gasCostUsd: 0.015, chosen: true },
          { fee: 3000, feeBps: 30, pool: '0x3333333333333333333333333333333333333333', liquidity: '5000000', amountOut: '135500000000000000', gasEstimate: '185000', ticksCrossed: 1, execPrice: px.toFixed(4), netOutRaw: '135400000000000000', gasCostUsd: 0.015, chosen: false }
        ],
        rejected: [],
        source: 'mock-v4',
        notes: []
      },
      prices: {
        reference: { price: px, atMs: nowMs, ageMs: 250, degraded: false, sources: ['okx', 'kraken'], missing: [] },
        capBps: 150,
        deviationBps: 2.1,
        agreed: true,
        perSource: [
          { source: 'okx', price: px, tsMs: nowMs, ageMs: 220 },
          { source: 'kraken', price: Number((px * 1.0002).toFixed(4)), tsMs: nowMs, ageMs: 240 }
        ],
        pool: { execPrice: px.toFixed(4), price: px, diffBps: 1.8, fee: 500, pool: isSolana ? 'JupiterV6' : '0xC6962004f452bE9203591991D15f6b388e09E8D0' },
        source: 'mock-v4',
        notes: []
      },
      volume24h: { timeframe: '1H', windowHours: 24, bars: 24, fromMs: nowMs - 86400000, toMs: nowMs, volume: 4250.5, sources: ['okx'], degraded: false, orders24h: 2, cycles24h: 1, cyclesTotal: 1, source: 'mock-v4', notes: [] },
      liquidity: { label: pair, pool: '0xC696', fee: 500, liquidityRaw: '9854321000000', token0: 'WETH', token1: 'USDT0', reserve0: '100', reserve1: '255000', reserve0Units: 100, reserve1Units: 255000, reserveUsd: 510000, depth: { notionalUsd: 50000, impactBps: 4.0, definition: 'mock' }, perpNote: 'spot', source: 'mock-v4', notes: [] },
      swap: {
        available: true,
        reason: null,
        side: 'BUY',
        notionalUsd: 350.0,
        notionalSource: 'v4_sizing',
        amountIn: '350000000',
        amountOut: '136500000000000000',
        amountOutMinimum: '135817500000000000',
        decimalsIn: 6,
        decimalsOut: isSolana ? 9 : 18,
        poolFeeBps: 5,
        priceImpactBps: 4.0,
        gasUsd: isSolana ? 0.0008 : 0.015,
        gasBps: 0.4,
        gasUnits: isSolana ? '200000' : '185000',
        l1FeeUsd: isSolana ? null : 0.004,
        l1BaseFeeWei: isSolana ? null : '15000000',
        network: effectiveNet,
        baseFeeLamports: isSolana ? 5000 : null,
        priorityFeeMicroLamports: isSolana ? 15000 : null,
        computeUnits: isSolana ? 200000 : null,
        slippageBps: 35,
        maxSlippageBps: 50,
        feedQuoteDeviationBps: 2.1,
        maxFeedQuoteDeviationBps: 150,
        requiredTargetBps: 28.5,
        plannedTargetBps: 62.0,
        plannedTargetSource: 'v4_strategy',
        atrPct: 1.8,
        quoteAgeMs: 220,
        maxQuoteAgeMs: 5000,
        totalCostBps: 14.4,
        totalCostUsd: 0.504,
        expectedNetPnlUsd: 1.66,
        simulation: { attempted: true, ok: true, code: 'OK' },
        costModel: 'V4_UNIFIED_COST_MODEL',
        source: 'mock-v4',
        notes: [],
        jitoEnabled: Boolean(state.runtimeConfig.solanaJitoEnabled),
        jitoTipLamports: state.runtimeConfig.solanaJitoEnabled ? 10000 : 0,
        lastValidBlockHeight: isSolana ? 295000250 : null,
        kellySizePct: 35.0,
        volTargetMult: 0.88
      },
      sources: { market: 'mock-v4' },
      notes: []
    });
  }

  if (req.method === 'GET' && p === '/api/ledger') {
    const explorerBase = isSolana ? 'https://solscan.io' : 'https://arbiscan.io';
    const rows = state.trades.map((t) => {
      const hash = t.txHash || (isSolana ? base58MockSig('5J7') : ('0x' + 'b'.repeat(64)));
      return {
        atMs: t.atMs,
        kind: t.side,
        intentType: t.side,
        code: 'FILLED',
        cycleId: t.cycleId,
        symbol: t.pair,
        state: 'CONFIRMED',
        stateSource: 'mock-v4',
        txHash: hash,
        txHashShort: hash.slice(0, 10) + '...',
        explorerUrl: `${explorerBase}/tx/${hash}`,
        amountIn: String(t.valueUsd),
        amountOut: String(t.valueUsd),
        fillPrice: Number(t.fillPriceUsd).toFixed(6),
        valueUsd: t.valueUsd,
        poolFeeBps: 5,
        gasUsd: t.gasUsd,
        realizedPnlUsd: t.realizedPnlUsd,
        missing: [],
        note: 'V4 paper trade'
      };
    });
    return sendJson(res, 200, {
      generatedAtMs: Date.now(),
      range: url.searchParams.get('range') || 'today',
      rangeFromMs: null,
      rangeToMs: null,
      source: 'mock-v4',
      note: null,
      explorer: explorerBase,
      count: rows.length,
      rows,
      totals: { pnlUsd: state.paperAccount.totalPnlUsd, pnlSource: 'paperAccount', cycles: rows.length, txs: rows.length, pending: 0 },
      notes: []
    });
  }

  if (req.method === 'GET' && p === '/api/candles') {
    const pair = url.searchParams.get('pair') || 'ETH-USDT';
    const bars = Math.min(17520, Math.max(50, Number(url.searchParams.get('bars') || 520)));
    const candles = getPairSeries(pair, bars).map((c) => ({
      time: Math.floor(c.ts / 1000),
      open: c.open,
      high: c.high,
      low: c.low,
      close: c.close,
      volume: c.volume
    }));
    return sendJson(res, 200, {
      timeframe: url.searchParams.get('tf') || '1H',
      requestedBars: bars,
      sources: ['okx', 'kraken'],
      degraded: false,
      comparison: { compared: candles.length, unmatched: 0, maxDeviationBps: 2.1 },
      count: candles.length,
      candles
    });
  }

  if (req.method === 'GET' && p === '/api/market/scanner') {
    return sendJson(res, 200, {
      generatedAtMs: Date.now(),
      activePair: state.runtimeConfig.tradingPair || 'ETH-USDT',
      pairs: SUPPORTED_PAIRS.map((pair) => ({
        pair,
        priceUsd: pairReferencePrice(pair, config),
        change24hPct: 2.15,
        high24h: pairReferencePrice(pair, config) * 1.02,
        low24h: pairReferencePrice(pair, config) * 0.98,
        regime: 'TREND_UP',
        active: pair === (state.runtimeConfig.tradingPair || 'ETH-USDT')
      }))
    });
  }

  if (req.method === 'GET' && p === '/api/v3/signal') {
    const sig = computeSignal(state.runtimeConfig.tradingPair || 'ETH-USDT');
    return sendJson(res, 200, {
      strategyVersion: 'V4',
      capitalMode: 'AUTO',
      capitalTier: 'V4-QUANT',
      effectiveOrderSizePct: sig.sizing.finalSizePct,
      storage: 'sqlite',
      cloudMode: false,
      candlesLoaded: sig.candlesLoaded,
      warmupRequired: 505,
      warmupReady: sig.warmupReady,
      signal: { action: sig.action, reason: sig.reason, notionalUsd: 350.0, hardSlPx: sig.levels.hardSlPrice, maxSlippageBps: 50, remainingLockHours: 0 },
      indicators: {
        ema7d: sig.indicators.ema168, ema20d: sig.indicators.ema480, ema20dPrev24: sig.indicators.ema480 * 0.996,
        ema20dSlopeBps: 42.0, plusDi14: sig.indicators.plusDi14, minusDi14: sig.indicators.minusDi14,
        closePx: sig.indicators.close, distEma7Bps: 40.0, distEma20Bps: 180.0
      },
      armor: { circuitBreakerOk: true, consecSl: 0, maxConsecSl: 2, lockedRemainingH: 0, gasGuardOk: true, estGasUsd: 0.015, maxGasUsd: 0.025, macroCashShieldUp: true, bearImpulseBlocked: false, pullbackReady: true },
      state: { active: sig.levels.active, entry_px: sig.levels.entryPrice || 0, peak_px: sig.levels.entryPrice || 0, hard_sl_px: sig.levels.hardSlPrice || 0, consec_sl: 0, locked_until_h: 0, cooldown_until_h: 0 },
      rpcEndpoints: ['127.0.0.1'],
      notes: []
    });
  }

  if (req.method === 'GET' && p === '/api/v3/backtest') {
    const bars = Math.min(1500, Math.max(100, Number(url.searchParams.get('bars') || 1000)));
    const bt = runSimulatedBacktest({ pair: url.searchParams.get('pair') || 'ETH-USDT', bars }).body;
    return sendJson(res, 200, {
      strategyVersion: 'V4',
      timeframe: '1H',
      candlesLoaded: bt.bars,
      warmupRequired: 505,
      warmupReady: bt.bars >= 505,
      sources: ['okx'],
      degraded: false,
      summary: {
        initialEquityUsd: bt.metrics.initialUsd,
        finalEquityUsd: bt.metrics.finalUsd,
        buyHoldFinalUsd: bt.metrics.initialUsd * (1 + bt.metrics.buyHoldReturnPct / 100),
        returnPct: bt.metrics.totalReturnPct,
        buyHoldReturnPct: bt.metrics.buyHoldReturnPct,
        winRatePct: bt.metrics.winRatePct,
        maxDrawdownPct: bt.metrics.maxDdPct,
        profitFactor: bt.metrics.profitFactor,
        totalTrades: bt.metrics.tradesCount,
        wins: bt.trades.filter((t) => t.netPnlUsd > 0).length,
        losses: bt.trades.filter((t) => t.netPnlUsd <= 0).length
      },
      equityCurve: bt.equityCurve.map((pt) => ({
        time: Math.floor(pt.ts / 1000), close: 2550, ema168: 2530, ema480: 2490,
        hardSlPx: null, trailStopPx: null, v3EquityUsd: pt.v4EquityUsd, buyHoldEquityUsd: pt.buyHoldEquityUsd
      })),
      trades: bt.trades,
      notes: []
    });
  }

  if (req.method === 'GET' && p === '/api/trades') return sendJson(res, 200, { source: 'mock-v4', note: null, count: state.trades.length, rows: [] });
  if (req.method === 'GET' && p === '/api/cycles') return sendJson(res, 200, { source: 'mock-v4', note: null, count: 0, rows: [] });
  if (req.method === 'GET' && p === '/api/decisions') return sendJson(res, 200, { source: 'mock-v4', note: null, counts: {}, latest: [], cyclesRun: 0, stoppedBy: null, runId: null });
  if (req.method === 'GET' && p === '/api/alerts') return sendJson(res, 200, { source: 'mock-v4', note: null, total: 0, codes: {}, atMs: Date.now(), runId: 'v4-mock' });
  if (req.method === 'GET' && p === '/api/telegram/status') return sendJson(res, 200, { enabled: true, active: true, chatId: config.telegram.allowedChatId, botUsername: config.telegram.botUsername, lastQuery: null, lastQueryAtMs: null, lastReply: null, pollCount: logs.telegram.getUpdatesCount, error: null });
  if (req.method === 'GET' && p === '/api/license/status') return sendJson(res, 200, { active: true, planTier: 'LOCAL_PRO', deploymentMode: 'LOCAL', status: 'ACTIVE', maskedKey: 'ATH-LOCAL-****', expiresAt: null, maxBots: 1, features: ['V4'], source: 'mock-v4', note: null });
  if (req.method === 'POST' && p === '/api/license/activate') return sendJson(res, 200, { ok: true, active: true });
  if (req.method === 'GET' && p === '/api/service/info') return sendJson(res, 200, { product: 'ATH Bot V4', engineVersion: '4.0.0', deploymentMode: 'LOCAL', defaultExecutionMode: 'PAPER', tiers: [] });
  if (req.method === 'GET' && p === '/api/support/diagnostics') return sendJson(res, 200, { product: 'ATH Bot V4', engineVersion: '4.0.0', generatedAtMs: Date.now(), uptimeMs: Date.now() - startedAt, deploymentMode: 'LOCAL', network: effectiveNet, executionMode: 'PAPER', halted: state.halted, chain: { available: true, note: null }, license: { active: true, planTier: 'LOCAL_PRO', deploymentMode: 'LOCAL', status: 'ACTIVE', maskedKey: 'ATH-LOCAL-****', source: 'mock-v4' }, secretsConfigured: { privateKey: false, dashboardAuthToken: true, supabase: true, telegramBot: true } });
  if (req.method === 'GET' && p === '/api/fleet/instances') return sendJson(res, 200, { source: 'local_self', generatedAtMs: Date.now(), instances: [{ instanceId: 'local-1', name: 'Local ATH V4', deploymentMode: 'LOCAL', network: effectiveNet, executionMode: 'PAPER', lastHeartbeatMs: state.heartbeat.tsMs, status: 'RUNNING', online: true }] });
  if (req.method === 'GET' && p === '/api/execution/readiness') {
    return sendJson(res, 200, {
      mode: state.runtimeConfig.mode || 'PAPER',
      executionMode: state.runtimeConfig.executionMode || 'PAPER',
      network: effectiveNet,
      rpcOnline: true,
      allowlistLoaded: Boolean(config.v4Api.allowlistLoaded),
      walletConfigured: true,
      privateKeyPresent: Boolean(config.v4Api.privateKeyPresent),
      liveConfirmOk: false,
      killSwitchHalted: Boolean(state.halted || config.v4Api.killSwitch),
      liveReady: false,
      blockers: ['PAPER_MODE']
    });
  }

  return sendJson(res, 404, { error: 'not_found', detail: `unknown route ${req.method} ${p}` });
}

// --- Control Port ---
async function handleControl(req, res) {
  const url = new URL(req.url, 'http://127.0.0.1');
  if (req.method === 'GET' && url.pathname === '/health') {
    return sendJson(res, 200, { ok: true, ports, stateFile: STATE_FILE, authToken: AUTH_TOKEN });
  }
  if (req.method === 'GET' && url.pathname === '/logs') {
    return sendJson(res, 200, Object.assign({}, logs, {
      paperSummary: state.paperSummary,
      heartbeat: state.heartbeat,
      halted: state.halted,
      ordersCount: state.orders.length
    }));
  }
  if (req.method === 'POST' && url.pathname === '/reset') {
    const { json } = await readJsonBody(req);
    config = defaultConfig();
    logs = defaultLogs();
    telegramQueue = [];
    storedSupabaseState = null;
    if (json && json.clearState) {
      state = defaultState();
      if (STATE_FILE && fs.existsSync(STATE_FILE)) fs.unlinkSync(STATE_FILE);
    }
    return sendJson(res, 200, { ok: true });
  }
  if (req.method === 'POST' && url.pathname === '/config') {
    const { json } = await readJsonBody(req);
    if (!json || typeof json !== 'object') return sendJson(res, 400, { ok: false, error: 'invalid json' });
    for (const key of Object.keys(json)) {
      if (config[key] && typeof json[key] === 'object' && !Array.isArray(json[key])) {
        config[key] = Object.assign({}, config[key], json[key]);
      }
    }
    if (json.v4Api && json.v4Api.halted !== undefined) state.halted = Boolean(json.v4Api.halted);
    if (json.v4Api && json.v4Api.network !== undefined) state.runtimeConfig.network = json.v4Api.network;
    if (json.v4Api && json.v4Api.mode !== undefined) {
      state.runtimeConfig.mode = json.v4Api.mode;
      state.runtimeConfig.executionMode = json.v4Api.mode;
    }
    return sendJson(res, 200, { ok: true });
  }
  if (req.method === 'POST' && url.pathname === '/telegram/enqueue') {
    const { json } = await readJsonBody(req);
    if (!json || json.chatId === undefined || json.text === undefined) {
      return sendJson(res, 400, { ok: false, error: 'chatId and text required' });
    }
    const chatNum = Number(json.chatId);
    const update = {
      update_id: nextUpdateId++,
      message: {
        message_id: nextMsgId++,
        from: { id: Number.isFinite(chatNum) ? chatNum : 0, username: json.username || 'operator' },
        chat: { id: Number.isFinite(chatNum) ? chatNum : json.chatId },
        text: String(json.text)
      }
    };
    telegramQueue.push(update);
    let processed = null;
    if (config.v4Api.autoProcessTelegram) {
      processed = processTelegramCommand(json.chatId, json.text);
    }
    return sendJson(res, 200, { ok: true, update_id: update.update_id, processed });
  }
  if (req.method === 'POST' && url.pathname === '/worker/step') {
    const { json } = await readJsonBody(req);
    return sendJson(res, 200, executeSimulatedWorkerStep(json || {}));
  }
  if (req.method === 'POST' && url.pathname === '/rpc/probe') {
    const { json } = await readJsonBody(req);
    if (json && json.kind === 'solana') {
      const pUrl = `http://127.0.0.1:${ports.solanaRpcPrimary}`;
      const fUrl = `http://127.0.0.1:${ports.solanaRpcFallback}`;
      const r1 = await httpRpcCall(pUrl, json.method || 'getBlockHeight');
      if (r1.status === 200) return sendJson(res, 200, { activeEndpoint: 'primary', status: 200, json: r1.json });
      const r2 = await httpRpcCall(fUrl, json.method || 'getBlockHeight');
      return sendJson(res, 200, { activeEndpoint: r2.status === 200 ? 'fallback_1' : 'offline', status: r2.status, json: r2.json });
    }
    return sendJson(res, 200, await probeArbitrumRpcEndpoints(json && json.method ? json.method : null));
  }
  return sendJson(res, 404, { ok: false, error: 'unknown control route' });
}

function listenOn(handler, requestedPort) {
  return new Promise((resolve, reject) => {
    const srv = http.createServer(handler);
    srv.on('error', reject);
    srv.listen(requestedPort || 0, '127.0.0.1', () => {
      resolve({ server: srv, port: srv.address().port });
    });
  });
}

(async () => {
  const specs = [
    ['control', handleControl, REQUESTED_CONTROL_PORT],
    ['api', handleApi, REQUESTED_API_PORT]
  ];
  if (UPSTREAMS_MODE !== 'none') {
    specs.push(
      ['rpcPrimary', makeRpcHandler('rpcPrimary', 'primary'), 0],
      ['rpcFallback1', makeRpcHandler('rpcFallback1', 'fallback1'), 0],
      ['rpcFallback2', makeRpcHandler('rpcFallback2', 'fallback2'), 0],
      ['solanaRpcPrimary', makeSolanaRpcHandler('solanaRpcPrimary', 'primary'), 0],
      ['solanaRpcFallback', makeSolanaRpcHandler('solanaRpcFallback', 'fallback'), 0],
      ['jupiter', handleJupiter, 0],
      ['jito', handleJito, 0],
      ['telegram', handleTelegram, 0],
      ['supabase', handleSupabase, 0],
      ['okx', handleOkx, 0],
      ['kraken', handleKraken, 0]
    );
  }

  const servers = [];
  for (const [name, fn, port] of specs) {
    const started = await listenOn(fn, port);
    ports[name] = started.port;
    servers.push(started.server);
  }

  process.stdout.write(JSON.stringify({ ok: true, authToken: AUTH_TOKEN, ports }) + '\n');

  const shutdown = () => {
    for (const s of servers) {
      try { s.close(); } catch {}
    }
    process.exit(0);
  };
  process.on('SIGINT', shutdown);
  process.on('SIGTERM', shutdown);
})();
