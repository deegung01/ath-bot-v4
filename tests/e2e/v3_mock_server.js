#!/usr/bin/env node
'use strict';

const http = require('node:http');
const { URL } = require('node:url');

function defaultConfig() {
  return {
    rpcPrimary: { mode: 'ok', delayMs: 0, chainIdHex: '0xa4b1', failCountBeforeOk: 0, callResultHex: '0x' + '0'.repeat(63) + '1' },
    rpcFallback1: { mode: 'ok', delayMs: 0, chainIdHex: '0xa4b1', failCountBeforeOk: 0, callResultHex: '0x' + '0'.repeat(63) + '1' },
    rpcFallback2: { mode: 'ok', delayMs: 0, chainIdHex: '0xa4b1', failCountBeforeOk: 0, callResultHex: '0x' + '0'.repeat(63) + '1' },
    telegram: { mode: 'ok', strictMarkdown: false, botUsername: 'ath_v3_mock_bot' },
    supabase: { mode: 'ok', delayMs: 0 },
    okx: { mode: 'ok', tickerPrice: 2550.0, candles: [] },
    kraken: { mode: 'ok', tickerPrice: 2550.0, candles: [] }
  };
}

function defaultLogs() {
  return {
    rpc: { primary: [], fallback1: [], fallback2: [] },
    telegram: { getMeCount: 0, getUpdatesCount: 0, sentMessages: [] },
    supabase: { v3State: [], trades: [], botEvents: [], getStateCount: 0 },
    feeds: { okxCalls: 0, krakenCalls: 0 }
  };
}

let config = defaultConfig();
let logs = defaultLogs();
let telegramQueue = [];
let nextUpdateId = 1000;
let nextMsgId = 5000;
let storedSupabaseState = null;

function readJsonBody(req) {
  return new Promise((resolve) => {
    const chunks = [];
    req.on('data', (c) => chunks.push(c));
    req.on('end', () => {
      const raw = Buffer.concat(chunks).toString('utf8').trim();
      if (!raw) return resolve({ raw: '', json: null });
      try {
        resolve({ raw, json: JSON.parse(raw) });
      } catch {
        resolve({ raw, json: null });
      }
    });
    req.on('error', () => resolve({ raw: '', json: null }));
  });
}

function sendJson(res, status, obj) {
  const body = JSON.stringify(obj);
  res.writeHead(status, {
    'Content-Type': 'application/json; charset=utf-8',
    'Content-Length': Buffer.byteLength(body)
  });
  res.end(body);
}

function sleep(ms) {
  return new Promise((r) => setTimeout(r, ms));
}

function handleSingleRpc(item, slotCfg) {
  const id = item && item.id !== undefined ? item.id : 1;
  const method = item && item.method ? String(item.method) : '';

  if (slotCfg.mode === 'revert' && (method === 'eth_call' || method === 'eth_estimateGas')) {
    return {
      jsonrpc: '2.0',
      id,
      error: { code: -32000, message: 'execution reverted' }
    };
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
      result = '0x1312d00'; // 0.02 gwei (Arbitrum One nominal)
      break;
    case 'eth_getCode':
      result = '0x60806040';
      break;
    case 'eth_getBalance':
      result = '0xde0b6b3a7640000'; // 1 ETH
      break;
    case 'eth_getTransactionCount':
      result = '0x1';
      break;
    case 'eth_call':
      result = slotCfg.callResultHex || ('0x' + '0'.repeat(63) + '1');
      break;
    case 'eth_estimateGas':
      result = '0x5208';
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

    if (slotCfg.delayMs > 0) {
      await sleep(slotCfg.delayMs);
    }

    let effectiveMode = slotCfg.mode;
    if (effectiveMode !== 'ok' && effectiveMode !== 'revert' && effectiveMode !== 'wrong_chain' && slotCfg.failCountBeforeOk > 0) {
      slotCfg.failCountBeforeOk -= 1;
      if (slotCfg.failCountBeforeOk === 0) {
        slotCfg.mode = 'ok';
      }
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
      await sleep(slotCfg.timeoutHoldMs || 6000);
      if (!res.writableEnded) {
        try { req.socket.destroy(); } catch {}
      }
      return;
    }

    logs.rpc[logKey].push({ ts: Date.now(), methods, mode: effectiveMode, status: 200, path: req.url });
    if (Array.isArray(json)) {
      return sendJson(res, 200, json.map((item) => handleSingleRpc(item, slotCfg)));
    }
    return sendJson(res, 200, handleSingleRpc(json, slotCfg));
  };
}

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
    return sendJson(res, 200, {
      ok: true,
      result: { id: 999001, is_bot: true, first_name: 'ATH Mock', username: config.telegram.botUsername }
    });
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
    const entry = {
      ts: Date.now(),
      chat_id: body.chat_id !== undefined ? String(body.chat_id) : '',
      text,
      parse_mode: parseMode
    };
    logs.telegram.sentMessages.push(entry);
    return sendJson(res, 200, {
      ok: true,
      result: { message_id: nextMsgId++, chat: { id: body.chat_id }, text }
    });
  }

  return sendJson(res, 404, { ok: false, description: `unknown method ${method}` });
}

async function handleSupabase(req, res) {
  if (config.supabase.delayMs > 0) {
    await sleep(config.supabase.delayMs);
  }
  if (config.supabase.mode === 'http_503') {
    return sendJson(res, 503, { message: 'mock supabase unavailable' });
  }
  if (config.supabase.mode === 'timeout') {
    await sleep(7500);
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

  if (url.pathname === '/rest/v1/v3_state') {
    if (req.method === 'GET') {
      logs.supabase.getStateCount += 1;
      return sendJson(res, 200, storedSupabaseState ? [storedSupabaseState] : []);
    }
    if (req.method === 'POST') {
      storedSupabaseState = json;
      logs.supabase.v3State.push({ ts: Date.now(), prefer: req.headers['prefer'] || '', body: json });
      return sendJson(res, 201, [json]);
    }
  }

  if (url.pathname === '/rest/v1/trades' && req.method === 'POST') {
    logs.supabase.trades.push({ ts: Date.now(), prefer: req.headers['prefer'] || '', body: json });
    return sendJson(res, 201, [json]);
  }

  if (url.pathname === '/rest/v1/bot_events' && req.method === 'POST') {
    logs.supabase.botEvents.push({ ts: Date.now(), body: json });
    return sendJson(res, 201, [json]);
  }

  return sendJson(res, 404, { message: `unknown path ${url.pathname}` });
}

function handleOkx(req, res) {
  logs.feeds.okxCalls += 1;
  const cfg = config.okx;
  if (cfg.mode === 'http_500') {
    return sendJson(res, 500, { code: '50000', msg: 'mock okx 500', data: [] });
  }
  const url = new URL(req.url, 'http://127.0.0.1');
  if (url.pathname === '/api/v5/market/ticker') {
    if (cfg.mode === 'empty') {
      return sendJson(res, 200, { code: '0', msg: '', data: [] });
    }
    const px = Number(cfg.tickerPrice || 2550.0);
    return sendJson(res, 200, {
      code: '0',
      msg: '',
      data: [{
        instId: 'ETH-USDT',
        bidPx: (px - 0.5).toFixed(2),
        askPx: (px + 0.5).toFixed(2),
        ts: String(Date.now())
      }]
    });
  }

  if (url.pathname === '/api/v5/market/candles' || url.pathname === '/api/v5/market/history-candles') {
    if (cfg.mode === 'empty' || !Array.isArray(cfg.candles) || cfg.candles.length === 0) {
      return sendJson(res, 200, { code: '0', msg: '', data: [] });
    }
    const limit = Math.min(300, Math.max(1, Number(url.searchParams.get('limit') || 300)));
    const afterParam = url.searchParams.get('after');
    let bars = cfg.candles.slice().sort((a, b) => Number(a.ts_ms) - Number(b.ts_ms));
    if (afterParam !== null && afterParam !== '') {
      const afterTs = Number(afterParam);
      bars = bars.filter((c) => Number(c.ts_ms) < afterTs);
    }
    // OKX returns newest -> oldest
    const desc = bars.reverse().slice(0, limit).map((c) => [
      String(c.ts_ms),
      String(c.open),
      String(c.high),
      String(c.low),
      String(c.close),
      String(c.volume !== undefined ? c.volume : 120.5),
      '0',
      '0',
      '1'
    ]);
    return sendJson(res, 200, { code: '0', msg: '', data: desc });
  }

  return sendJson(res, 404, { code: '404', msg: 'not found', data: [] });
}

function handleKraken(req, res) {
  logs.feeds.krakenCalls += 1;
  const cfg = config.kraken;
  if (cfg.mode === 'http_500') {
    return sendJson(res, 500, { error: ['mock kraken 500'] });
  }
  const url = new URL(req.url, 'http://127.0.0.1');
  if (url.pathname === '/0/public/Ticker') {
    if (cfg.mode === 'empty') {
      return sendJson(res, 200, { error: [], result: {} });
    }
    const px = Number(cfg.tickerPrice || 2550.0);
    return sendJson(res, 200, {
      error: [],
      result: {
        ETHUSDT: {
          b: [(px - 0.5).toFixed(2), '1', '1.000'],
          a: [(px + 0.5).toFixed(2), '1', '1.000']
        }
      }
    });
  }

  if (url.pathname === '/0/public/OHLC') {
    if (cfg.mode === 'empty' || !Array.isArray(cfg.candles) || cfg.candles.length === 0) {
      return sendJson(res, 200, { error: [], result: { ETHUSDT: [] } });
    }
    const sorted = cfg.candles.slice().sort((a, b) => Number(a.ts_ms) - Number(b.ts_ms));
    const rows = sorted.map((c) => [
      Math.floor(Number(c.ts_ms) / 1000),
      String(c.open),
      String(c.high),
      String(c.low),
      String(c.close),
      '0',
      String(c.volume !== undefined ? c.volume : 120.5),
      1
    ]);
    // parse_kraken_rows drops the trailing open bar, so append 1 synthetic open candle
    const last = sorted[sorted.length - 1];
    rows.push([
      Math.floor(Number(last.ts_ms) / 1000) + 3600,
      String(last.close),
      String(last.close),
      String(last.close),
      String(last.close),
      '0',
      '0',
      0
    ]);
    return sendJson(res, 200, {
      error: [],
      result: {
        ETHUSDT: rows,
        last: Math.floor(Number(last.ts_ms) / 1000)
      }
    });
  }

  return sendJson(res, 404, { error: ['not found'] });
}

const ports = {};

async function handleControl(req, res) {
  const url = new URL(req.url, 'http://127.0.0.1');
  if (req.method === 'GET' && url.pathname === '/health') {
    return sendJson(res, 200, { ok: true, ports });
  }
  if (req.method === 'GET' && url.pathname === '/logs') {
    return sendJson(res, 200, logs);
  }
  if (req.method === 'POST' && url.pathname === '/reset') {
    config = defaultConfig();
    logs = defaultLogs();
    telegramQueue = [];
    storedSupabaseState = null;
    return sendJson(res, 200, { ok: true });
  }
  if (req.method === 'POST' && url.pathname === '/config') {
    const { json } = await readJsonBody(req);
    if (!json || typeof json !== 'object') {
      return sendJson(res, 400, { ok: false, error: 'invalid json' });
    }
    for (const key of Object.keys(json)) {
      if (config[key] && typeof json[key] === 'object' && !Array.isArray(json[key])) {
        config[key] = Object.assign({}, config[key], json[key]);
      }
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
    return sendJson(res, 200, { ok: true, update_id: update.update_id });
  }
  return sendJson(res, 404, { ok: false, error: 'unknown control route' });
}

function listenEphemeral(handler) {
  return new Promise((resolve, reject) => {
    const srv = http.createServer(handler);
    srv.on('error', reject);
    srv.listen(0, '127.0.0.1', () => {
      const addr = srv.address();
      resolve({ server: srv, port: addr.port });
    });
  });
}

(async () => {
  const specs = [
    ['control', handleControl],
    ['rpcPrimary', makeRpcHandler('rpcPrimary', 'primary')],
    ['rpcFallback1', makeRpcHandler('rpcFallback1', 'fallback1')],
    ['rpcFallback2', makeRpcHandler('rpcFallback2', 'fallback2')],
    ['telegram', handleTelegram],
    ['supabase', handleSupabase],
    ['okx', handleOkx],
    ['kraken', handleKraken]
  ];

  const servers = [];
  for (const [name, fn] of specs) {
    const started = await listenEphemeral(fn);
    ports[name] = started.port;
    servers.push(started.server);
  }

  process.stdout.write(JSON.stringify({ ok: true, ports }) + '\n');

  const shutdown = () => {
    for (const s of servers) {
      try { s.close(); } catch {}
    }
    process.exit(0);
  };
  process.on('SIGINT', shutdown);
  process.on('SIGTERM', shutdown);
})();
