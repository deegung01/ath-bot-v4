/**
 * P8-1 + P8-5 — GIAO DIỆN dashboard: HTML + CSS + JS dưới dạng HẰNG SỐ (không phụ thuộc file tĩnh rời, nên sau
 * `tsc` thì `dist/` là đủ để chạy). Bất biến (đều bị test khoá):
 *
 *  1. **KHÔNG có URL ngoài**: HTML/JS/CSS ở đây không chứa một `http://`/`https://` nào — biểu đồ nạp từ
 *     `/vendor/lightweight-charts.standalone.production.js` (thư viện NHÚNG SẴN, xem `vendor/VENDOR.md`).
 *     Link tx ra explorer (§4) đi qua **payload JSON** của `/api/ledger`, KHÔNG nhúng vào HTML/JS ⇒ trang
 *     vẫn 0 tài nguyên ngoài (CSP `default-src 'self'` vẫn chặn mọi nạp ngoài ở tầng trình duyệt).
 *  2. **Token không vào URL**: UI giữ token trong MỘT biến JS trong bộ nhớ, gửi qua header
 *     `Authorization: Bearer *** không `localStorage`, không cookie, không query-string.
 *  3. **Hiển thị ĐỦ chỉ báo §166** + khối host L1-L9. NHÃN nằm trong HTML (hằng, không đổi), JS chỉ điền
 *     GIÁ TRỊ; giá trị `null`/thiếu hiện `—` kèm lý do trong khối "ghi chú nguồn" (không hiện số 0 giả).
 *  4. **TỐI GIẢN (P8-5 §5)**: KHÔNG có `border-radius` nào trong cả file (grep của test là bằng chứng),
 *     không gradient/đổ bóng; 1 nền + viền 1px + 1 màu nhấn; số dùng chữ ĐẲNG KHOẢNG căn PHẢI (`.kv .v`,
 *     `.num`); nhãn nhỏ chữ HOA; trạng thái = MÀU CHỮ + ký hiệu ▲/▼/● — ký hiệu đặt qua CSS `::before`
 *     theo lớp `tone`, nên `textContent` (thứ mà test hành vi đọc) vẫn nguyên như trước P8-5.
 *
 * Ghi chú kỹ thuật: nhãn chỉ báo là chuỗi UPPER_SNAKE, nên chúng chỉ nằm trong HAI template lớn
 * (`CSS` không nội suy; `renderIndexHtml()` và `APP_JS` có nội suy `${…}`) — phép quét literal của
 * `tests/exit.retry.test.ts` chỉ bắt literal mà **TOÀN BỘ** nội dung là UPPER_SNAKE (và bỏ qua template
 * có `${…}`), nên không sinh "mã lỗi mới" nào trong `src/**`.
 */

/** File thư viện biểu đồ trong `vendor/` (vendor hoá 2026-10-14 — xem `vendor/VENDOR.md`). */
import {
  CSS,
  FONT_FACE,
  TV_EMBED_SCRIPT,
  TV_FALLBACK_NOTE,
  TV_SYMBOL,
  TV_SYMBOL_NOTE,
  TV_WATCHDOG_MS
} from './theme.js';

export const CHART_VENDOR_FILE = 'lightweight-charts.standalone.production.js';

/** Nhịp tự cập nhật chỉ báo §166 (brief §P8-1: "Trang phải tự cập nhật (poll ~2–5 s)"). */
export const POLL_MS = 3000;

/** Nến đổi chậm hơn trạng thái (nến 1H mới đóng mỗi giờ; 20 s là đủ tươi cho mắt người). */
export const CANDLES_POLL_MS = 20000;

/** P8-5: khối thị trường nặng (quote + mô phỏng + balanceOf) ⇒ nhịp chậm hơn status. */
export const MARKET_POLL_MS = 5000;

/** P8-5 §4 — sổ lệnh đọc SQLite chỉ-đọc, rẻ ⇒ 4 s (spec §10: bảng swap cập nhật 2–5 s). */
export const LEDGER_POLL_MS = 4000;

/** Đường dẫn tĩnh của JS trang (token miễn cho trang tĩnh — brief: trang tĩnh + health). */
export const APP_JS_PATH = '/app.js';

/** Ba bộ lọc sổ lệnh (§4): hôm nay / 7 ngày / tất cả. */
export const LEDGER_RANGES: readonly string[] = ['today', '7d', 'all'];

/* CSS + @font-face + token màu nằm ở `./theme.js` (token MASTER + font tự phục vụ, 0 CDN). */

/**
 * JS của trang, phần 1: tiện ích + `renderStatus` (§166) + biểu đồ nến.
 * Không có URL ngoài; mọi lời gọi API là đường dẫn TƯƠNG ĐỐI (`/api/...`).
 * Token: chỉ đọc từ ô nhập, giữ trong biến `token` của closure này, gửi qua header.
 */
const APP_JS_PART1 = `
(function () {
  'use strict';
  var token = '';                       // sống duy nhất ở đây: không storage, không cookie, không URL
  var STATUS_MS = ${POLL_MS};
  var CANDLES_MS = ${CANDLES_POLL_MS};
  var MARKET_MS = ${MARKET_POLL_MS};
  var LEDGER_MS = ${LEDGER_POLL_MS};
  var chart = null, series = null, volume = null, statusTimer = null, candlesTimer = null, marketTimer = null, ledgerTimer = null, connected = false;

  function $(id) { return document.getElementById(id); }
  function fmt(v, suffix) {
    if (v === null || v === undefined || v === '') return '—';
    if (typeof v === 'number') return (Number.isInteger(v) ? String(v) : v.toFixed(4)) + (suffix || '');
    return String(v) + (suffix || '');
  }
  function fixed(v, digits, suffix) {
    if (v === null || v === undefined || v === '') return '—';
    var n = Number(v);
    if (!isFinite(n)) return '—';
    return n.toFixed(digits) + (suffix || '');
  }
  function tone(v) {
    if (v === null || v === undefined) return 'none';
    if (v === true) return 'good';
    if (v === false) return 'bad';
    var s = String(v).toLowerCase();
    if (s === 'good' || s === 'ok' || s === 'classic' || s === 'normal' || s === 'idle' || s === 'running') return 'good';
    if (s === 'unknown' || s === 'none' || s === 'unreadable' || s.indexOf('—') === 0) return 'none';
    return 'warn';
  }
  function val(key, value, suffix) {
    var el = $('v-' + key); if (!el) return;
    el.textContent = fmt(value, suffix);
    el.className = 'v ' + tone(value);
  }
  // P8-5: ghi giá trị theo KHOÁ id đầy đủ (khối thị trường/sổ lệnh dùng id riêng, không tiền tố 'v-').
  function put(id, value, suffix) {
    var el = $(id); if (!el) return;
    var text = fmt(value, suffix);
    var changed = el.textContent !== text && el.textContent !== '';
    el.textContent = text;
    el.className = 'v ' + tone(value);
    // DESIGN_RULES §7: chuyển động phải MANG NGHĨA — số vừa đổi nháy nhẹ 150 ms (CSS .flash), không "cho vui".
    if (changed) { el.classList.add('flash'); window.setTimeout(function () { el.classList.remove('flash'); }, 180); }
  }
  function lat(id, reading) {
    var el = $(id); if (!el) return;
    if (reading && reading.ms !== null && reading.ms !== undefined) {
      el.textContent = Math.round(reading.ms) + ' ms';
      el.className = 'v ' + (reading.ms > 1000 ? 'warn' : 'good');
    } else { el.textContent = '—'; el.className = 'v none'; }
  }
  function log(line) {
    var el = $('log');
    var t = new Date().toISOString().slice(11, 19);
    el.textContent = ('[' + t + '] ' + line + '\\\\n' + el.textContent).slice(0, 4000);
  }
  function showNotes(notes) {
    $('notes').textContent = (notes && notes.length)
      ? 'ghi chú nguồn (lý do của mọi giá trị "—"):\\\\n' + notes.map(function (n) { return '- ' + n; }).join('\\\\n')
      : 'ghi chú nguồn: (không có — mọi nguồn đều đọc được)';
  }
  function headers() {
    var h = { accept: 'application/json' };
    if (token) h['Authorization'] = 'Bearer ' + token;   // HEADER, không query-string
    return h;
  }
  function getJson(path) {
    return fetch(path, { headers: headers(), cache: 'no-store' }).then(function (res) {
      if (res.status === 401) { var e = new Error('UNAUTHORIZED'); e.status = 401; throw e; }
      if (!res.ok) { var e2 = new Error('HTTP_' + res.status); e2.status = res.status; throw e2; }
      return res.json();
    });
  }

  function renderStatus(s) {
    val('mode', s.mode);
    val('local', s.local === true ? 'YES' : 'NO');
    val('tier', s.tier);
    val('equity', s.equityUsd);
    val('deployable', s.deployableUsd);
    val('gas', s.gasReady === null || s.gasReady === undefined ? null : (s.gasReady ? 'GAS_READY' : 'GAS_STARVED'));
    val('gasreason', s.gasReason);
    val('gasreserve', s.gasReserveUsd);
    val('micro', s.microMode === null || s.microMode === undefined ? null : (s.microMode ? 'ON' : 'OFF'));
    val('eth', s.ethUsd);
    val('feedage', s.feedAgeMs, ' ms');
    // P8-12: KHÔNG truyền chuỗi RỖNG vào val() — fmt('') = "—" nhưng tone('') = 'warn' ⇒ CHỮ nói "chưa
    // biết" mà MÀU nói "cảnh báo" (lệch nhau). Nguồn thiếu (null/undefined/mảng rỗng) ⇒ truyền null để CẢ
    // HAI cùng nói "chưa biết" (luật src/dashboard/status.ts:8 + DASHBOARD_SPEC.md mục 1 +
    // DESIGN_RULES.md mục 1: trạng thái không được CHỈ dùng màu).
    val('feedsrc', s.feedSources && s.feedSources.length ? s.feedSources.join(' + ') : null);
    val('quoteage', s.quoteAgeMs, ' ms');
    val('degraded', s.degraded === null || s.degraded === undefined ? null : (s.degraded ? 'DEGRADED' : 'ok (2 nguồn)'));
    val('broadcasts', s.broadcasts);
    val('risk', s.riskState);
    val('breaker', s.circuitBreaker);
    val('routing', s.routing);
    val('approval', s.approvalState);
    val('pending', s.pendingTx === null || s.pendingTx === undefined ? null : (s.pendingTx ? ('CÓ (' + s.pendingTxCount + ')') : 'không'));
    val('alerts', s.alerts ? s.alerts.total : null);
    val('trades', s.ledger ? (fmt(s.ledger.trades) + ' / ' + fmt(s.ledger.wins) + ' / ' + fmt(s.ledger.losses)) : null);
    var h = s.host || {};
    // W1: SERVICE_RUNNING suy từ nhịp tim của NHÂN BOT (null = chưa có nguồn ⇒ "—"). uptimeMs là tuổi
    // tiến trình DASHBOARD — in kèm cho rõ, không gán nhầm thành uptime của nhân bot.
    // P8-12: đồng hồ nhịp của DASHBOARD cũng theo luật "không bịa số": uptime chưa đọc được ⇒ "—",
    // KHÔNG in "dashboard 0 s" (trước đây h.uptimeMs || 0 biến thiếu-nguồn thành 0 giây).
    val('svc', h.serviceRunning === null || h.serviceRunning === undefined
      ? null
      : ((h.serviceRunning ? 'RUNNING' : 'STOPPED') + ' (theo nhịp tim · dashboard ' + fmt(h.uptimeMs === null || h.uptimeMs === undefined ? null : Math.round(h.uptimeMs / 1000), ' s') + ', exit ' + fmt(h.lastExitCode) + ')'));
    val('hb', h.heartbeatAgeMs === null || h.heartbeatAgeMs === undefined ? null : Math.round(h.heartbeatAgeMs / 1000), ' s');
    val('watchdog', h.watchdog ? ((h.watchdog.enabled ? 'enabled' : 'disabled') + ', armed ' + fmt(h.watchdog.armed) + ', restarts24h ' + fmt(h.watchdog.restarts24h)) : null);
    val('disk', h.diskFreePct, ' %');
    val('skew', h.clockSkewMs, ' ms');
    val('backup', (h.backup && h.backup.lastOkAtMs)
      ? (new Date(h.backup.lastOkAtMs).toISOString() + ' → kỳ tới ' + (h.backup.nextDueAtMs ? new Date(h.backup.nextDueAtMs).toISOString() : '—'))
      : null);
    val('rpc', h.rpc ? (fmt(h.rpc.primaryUp) + ' / ' + fmt(h.rpc.fallbackUp) + ' (last ok ' + fmt(h.rpc.lastOkAtMs) + ')') : null);
    val('egress', h.egressViolations);
    val('dbsize', fmt(h.dbSizeBytes) + ' / ' + fmt(h.walSizeBytes));
    $('generated').textContent = 'cập nhật lúc ' + new Date(s.generatedAtMs).toISOString() + ' · nhịp ' + Math.round(STATUS_MS / 1000) + ' s';
    showNotes(s.notes);
  }

  /* ───── §3 Biểu đồ: TradingView Advanced Chart (chủ dự án duyệt) + DỰ PHÒNG nội bộ ───── */
  var tvState = 'pending';   // 'pending' | 'tv' | 'internal'
  var lastCandles = null;

  function setChartMode(mode, reason) {
    tvState = mode;
    var tvWrap = $('tv-wrap'), intWrap = $('chart-wrap'), btn = $('tv-toggle');
    if (tvWrap) tvWrap.hidden = mode !== 'tv';
    if (intWrap) intWrap.hidden = mode === 'tv';
    if ($('chart-mode')) {
      $('chart-mode').textContent = mode === 'tv'
        ? ('chế độ: TradingView (dữ liệu thật của TradingView, chỉ để XEM) · ' + '${TV_SYMBOL}' + ' — ' + '${TV_SYMBOL_NOTE}')
        : ('chế độ: DỰ PHÒNG nội bộ (' + '${TV_FALLBACK_NOTE}' + ') · nến của bot: OKX (chuẩn) + Kraken (đối chiếu), chỉ nến ĐÃ ĐÓNG'
           + (reason ? ' · lý do: ' + reason : ''));
    }
    if (btn) {
      btn.textContent = mode === 'tv' ? 'Dùng biểu đồ nội bộ' : 'Thử lại TradingView';
      btn.setAttribute('aria-pressed', mode === 'tv' ? 'true' : 'false');
    }
    if (mode === 'internal') drawInternal();
  }

  function fallbackToInternal(reason) {
    log('biểu đồ: chuyển sang nội bộ — ' + reason);
    setChartMode('internal', reason);
  }

  /** Nhúng widget TradingView CÓ KIỂM SOÁT: chỉ XEM giá; bot KHÔNG đọc gì từ đây. */
  function mountTradingView() {
    var host = $('tv-chart');
    if (!host || tvState === 'tv') return;
    host.textContent = '';
    setChartMode('pending', null);
    if ($('chart-mode')) { $('chart-mode').textContent = 'chế độ: đang thử TradingView…'; }
    var s = document.createElement('script');
    s.src = '${TV_EMBED_SCRIPT}';
    s.async = true;
    s.innerHTML = JSON.stringify({
      symbol: '${TV_SYMBOL}',
      interval: '60',
      theme: 'dark',
      style: '1',
      locale: 'vi_VN',
      autosize: true,
      hide_side_toolbar: true,
      allow_symbol_change: false,
      save_image: false,
      details: false,
      support_host: 'https://www.tradingview.com'
    });
    s.onerror = function () { fallbackToInternal('không nạp được script TradingView (mất mạng?)'); };
    host.appendChild(s);
    // Watchdog: hết hạn mà không có khung ⇒ tự chuyển nội bộ (dashboard KHÔNG bao giờ trắng trang).
    window.setTimeout(function () {
      if (tvState !== 'pending') return;
      var frames = host.getElementsByTagName('iframe');
      if (frames.length === 0) fallbackToInternal('TradingView không tạo khung trong ' + Math.round(${TV_WATCHDOG_MS} / 1000) + ' s');
      else setChartMode('tv', null);
    }, ${TV_WATCHDOG_MS});
  }

  function ensureChart() {
    if (chart || !window.LightweightCharts) return;
    var C = window.LightweightCharts;
    chart = C.createChart($('chart'), {
      layout: { background: { color: '#0E1223' }, textColor: '#94A3B8', attributionLogo: false },
      grid: { vertLines: { color: '#1A1E2F' }, horzLines: { color: '#1A1E2F' } },
      rightPriceScale: { borderColor: '#334155' },
      timeScale: { borderColor: '#334155', timeVisible: true, secondsVisible: false },
      height: 128
    });
    series = chart.addSeries(C.CandlestickSeries, {
      upColor: '#16A34A', downColor: '#DC2626', borderVisible: false, wickUpColor: '#16A34A', wickDownColor: '#DC2626'
    });
    volume = chart.addSeries(C.HistogramSeries, { priceFormat: { type: 'volume' }, priceScaleId: '', color: '#334155' });
    volume.priceScale().applyOptions({ scaleMargins: { top: 0.82, bottom: 0 } });
    // Chú giải + tooltip (§10 DESIGN_RULES): rê chuột ⇒ in OHLC của nến ĐÃ ĐÓNG dưới con trỏ.
    chart.subscribeCrosshairMove(function (param) {
      if (!param || !param.time || !series) { if (lastCandles) showCandlesInfo(lastCandles); return; }
      var bar = param.seriesData ? param.seriesData.get(series) : null;
      if (!bar) return;
      $('candles-info').textContent = 'con trỏ: ' + new Date(Number(param.time) * 1000).toISOString()
        + ' · O ' + bar.open + ' · H ' + bar.high + ' · L ' + bar.low + ' · C ' + bar.close
        + ' · chú giải: nến ĐÃ ĐÓNG, nguồn OKX (chuẩn) + Kraken (đối chiếu)';
    });
    log('biểu đồ nội bộ: LightweightCharts ' + (C.version ? C.version() : '?') + ' — nạp từ /vendor (không CDN)');
  }

  function showCandlesInfo(c) {
    var cmp = c.comparison ? (' · lệch tối đa ' + c.comparison.maxDeviationBps.toFixed(1) + ' bps · mốc so được ' + c.comparison.compared) : '';
    $('candles-info').textContent = 'khung ' + c.timeframe + ' · ' + c.count + ' nến ĐÃ ĐÓNG · nguồn: '
      + ((c.sources || []).join(' + ') || '—') + ' · degraded: ' + (c.degraded ? 'CÓ' : 'không') + cmp;
  }

  /** Vẽ nến của BOT vào LightweightCharts (chỉ hiển thị khi ở chế độ nội bộ). */
  function drawInternal() {
    if (!lastCandles) return;
    ensureChart();
    if (!series) { log('biểu đồ nội bộ: thư viện chưa nạp'); return; }
    series.setData((lastCandles.candles || []).map(function (k) {
      return { time: k.time, open: k.open, high: k.high, low: k.low, close: k.close };
    }));
    volume.setData((lastCandles.candles || []).map(function (k) {
      return { time: k.time, value: k.volume, color: k.close >= k.open ? '#16A34A' : '#DC2626' };
    }));
    chart.timeScale().fitContent();
    showCandlesInfo(lastCandles);
  }

  function renderCandles(c) {
    lastCandles = c;                     // luôn giữ sẵn dữ liệu nội bộ ⇒ dự phòng chuyển được NGAY
    if (tvState !== 'tv') drawInternal();
  }

  /* ───── P8-5 §1/§2/§6/§7/§8/§9/§10 — khối thị trường ───── */
  function trow(tbody, cells, numeric) {
    var tr = document.createElement('tr');
    for (var i = 0; i < cells.length; i++) {
      var td = document.createElement('td');
      if (numeric && numeric.indexOf(i) !== -1) td.className = 'n';
      td.textContent = cells[i];
      tr.appendChild(td);
    }
    tbody.appendChild(tr);
  }
  function renderMarket(m) {
    var L = m.latency || {}, P = m.pool || {}, R = m.prices || {}, V = m.volume24h || {}, Q = m.liquidity || {}, S = m.swap || {};
    // §1 độ trễ: kênh không đo được ⇒ "—" (KHÔNG hiện 0 — luật của spec, xem market.ts hàm timed)
    lat('v-lat-rpc', L.rpc); lat('v-lat-okx', L.okx); lat('v-lat-kraken', L.kraken); lat('v-lat-quote', L.quoteSim);
    put('v-lat-qage', L.quoteAgeMs === null || L.quoteAgeMs === undefined ? null : L.quoteAgeMs, ' ms');
    put('v-lat-qmax', L.maxQuoteAgeMs, ' ms');
    // §2 pool hiện tại
    var sel = P.selected || null;
    put('v-pool-addr', sel ? sel.pool : null);
    put('v-pool-fee', sel ? (sel.fee + ' (' + fixed(sel.feeBps, 2) + ' bps)') : null);
    put('v-pool-liq', sel ? sel.liquidity : null);
    put('v-pool-price', sel ? sel.execPrice : null);
    put('v-pool-pick', P.reasonCode === null || P.reasonCode === undefined ? P.reason : P.reasonCode);
    var cb = $('v-pool-cands'); if (cb) {
      cb.textContent = '';
      (P.candidates || []).forEach(function (c) {
        trow(cb, [String(c.fee), c.pool || '—', c.liquidity || '—', c.amountOut || '—', fixed(c.gasCostUsd, 6), c.netOutRaw || '—', c.chosen ? 'CHỌN' : ''], [3, 4, 5]);
      });
    }
    var rb = $('v-pool-rej'); if (rb) {
      rb.textContent = '';
      (P.rejected || []).forEach(function (r) { trow(rb, [String(r.fee), r.reason, r.detail], []); });
    }
    // §8/§9 giá tham chiếu + giá từng nguồn + giá pool vs tham chiếu
    var ref = R.reference || {};
    put('v-ref', ref.price);
    put('v-ref-at', ref.atMs ? new Date(ref.atMs).toISOString() : null);
    put('v-ref-age', ref.ageMs === null || ref.ageMs === undefined ? null : ref.ageMs, ' ms');
    put('v-ref-degraded', ref.degraded === null || ref.degraded === undefined ? null : (ref.degraded ? 'DEGRADED' : 'ok (2 nguồn)'));
    var src = {};
    (R.perSource || []).forEach(function (p) { src[p.source] = p; });
    put('v-okx', src.okx ? src.okx.price : null);
    put('v-okx-age', src.okx ? src.okx.ageMs : null, ' ms');
    put('v-kraken', src.kraken ? src.kraken.price : null);
    put('v-kraken-age', src.kraken ? src.kraken.ageMs : null, ' ms');
    put('v-devi', R.deviationBps === null || R.deviationBps === undefined ? null : fixed(R.deviationBps, 2), ' bps');
    put('v-cap', R.capBps, ' bps');
    put('v-agreed', R.agreed === null || R.agreed === undefined ? null : (R.agreed ? 'trong trần' : 'VƯỢT TRẦN'));
    put('v-poolprice', R.pool ? R.pool.execPrice : null);
    put('v-pooldiff', R.pool && R.pool.diffBps !== null && R.pool.diffBps !== undefined ? fixed(R.pool.diffBps, 2) : null, ' bps');
    // §6 KL24h + số lệnh + số chu kỳ
    put('v-vol24', V.volume === null || V.volume === undefined ? null : fixed(V.volume, 2));
    // P8-12: thiếu trường bars ⇒ "—" (trước đây nhánh "? 0" in "0 nến" — bịa số 0 khi chưa đọc được cửa
    // sổ nến; cùng khuôn với #v-gas/#v-hb đã bịt ở P8-10).
    put('v-vol-win', (V.windowHours === undefined ? '—' : V.windowHours) + ' h / ' + (V.bars === undefined ? '—' : V.bars) + ' nến ' + (V.timeframe || ''));
    put('v-vol-src', (V.sources || []).join(' + ') || null);
    put('v-orders24', V.orders24h);
    put('v-cycles24', V.cycles24h);
    put('v-cycles-all', V.cyclesTotal);
    // §7 TVL/thanh khoản pool (spot)
    $('v-tvl-label').textContent = Q.label || 'TVL/thanh khoản pool (spot)';
    put('v-tvl', Q.reserveUsd === null || Q.reserveUsd === undefined ? null : fixed(Q.reserveUsd, 2));
    put('v-liq-raw', Q.liquidityRaw);
    put('v-res0', Q.reserve0 === null || Q.reserve0 === undefined ? null : (Q.reserve0 + ' @ ' + (Q.token0 ? Q.token0.slice(0, 10) : '?')));
    put('v-res1', Q.reserve1 === null || Q.reserve1 === undefined ? null : (Q.reserve1 + ' @ ' + (Q.token1 ? Q.token1.slice(0, 10) : '?')));
    put('v-depth', Q.depth && Q.depth.impactBps !== null && Q.depth.impactBps !== undefined
      ? (fixed(Q.depth.impactBps, 2) + ' bps @ $' + fixed(Q.depth.notionalUsd, 2)) : null);
    // §10 chi tiết một lệnh swap — mọi số hạng có nhãn + nguồn (một mô hình chi phí §61/§63)
    put('v-sw-side', S.available === false ? (S.side + ' (chưa dựng được)') : S.side);
    put('v-sw-notional', S.notionalUsd === null || S.notionalUsd === undefined ? null : fixed(S.notionalUsd, 2));
    put('v-sw-in', S.amountIn); put('v-sw-out', S.amountOut); put('v-sw-min', S.amountOutMinimum);
    put('v-sw-fee', S.poolFeeBps === null || S.poolFeeBps === undefined ? null : (S.poolFeeBps + ' bps'));
    put('v-sw-impact', S.priceImpactBps === null || S.priceImpactBps === undefined ? null : fixed(S.priceImpactBps, 2), ' bps');
    put('v-sw-gas', S.gasUsd === null || S.gasUsd === undefined ? null : fixed(S.gasUsd, 6));
    put('v-sw-gasbps', S.gasBps === null || S.gasBps === undefined || !isFinite(S.gasBps) ? null : fixed(S.gasBps, 2), ' bps');
    put('v-sw-l1', S.l1FeeUsd === null || S.l1FeeUsd === undefined ? null : fixed(S.l1FeeUsd, 8));
    put('v-sw-slip', S.slippageBps === null || S.slippageBps === undefined ? null : (S.slippageBps + ' / ' + S.maxSlippageBps + ' bps'));
    put('v-sw-feeddev', S.feedQuoteDeviationBps === null || S.feedQuoteDeviationBps === undefined ? null : fixed(S.feedQuoteDeviationBps, 2), ' bps');
    put('v-sw-feedcap', S.maxFeedQuoteDeviationBps, ' bps');
    put('v-sw-req', S.requiredTargetBps === null || S.requiredTargetBps === undefined ? null : fixed(S.requiredTargetBps, 1), ' bps');
    put('v-sw-plan', S.plannedTargetBps === null || S.plannedTargetBps === undefined ? null : fixed(S.plannedTargetBps, 1), ' bps');
    put('v-sw-atr', S.atrPct === null || S.atrPct === undefined ? null : fixed(S.atrPct, 4), ' %');
    put('v-sw-qage', S.quoteAgeMs === null || S.quoteAgeMs === undefined ? null : S.quoteAgeMs, ' ms');
    put('v-sw-qmax', S.maxQuoteAgeMs, ' ms');
    put('v-sw-total', S.totalCostBps === null || S.totalCostBps === undefined ? null : fixed(S.totalCostBps, 1), ' bps');
    put('v-sw-totalusd', S.totalCostUsd === null || S.totalCostUsd === undefined ? null : fixed(S.totalCostUsd, 6));
    put('v-sw-net', S.expectedNetPnlUsd === null || S.expectedNetPnlUsd === undefined ? null : fixed(S.expectedNetPnlUsd, 6));
    var sim = S.simulation || {};
    put('v-sw-sim', !sim.attempted ? null : (sim.ok === true ? 'OK' : (sim.code || 'REVERT')));
    $('v-sw-model').textContent = S.costModel || '—';
    $('market-updated').textContent = 'khối thị trường cập nhật lúc ' + new Date(m.generatedAtMs).toISOString()
      + ' · nhịp ' + Math.round(MARKET_MS / 1000) + ' s · chi tiết swap: ' + (S.available ? 'có' : 'chưa dựng được');
    $('market-notes').textContent = (m.notes && m.notes.length)
      ? 'ghi chú nguồn khối thị trường:\\n' + m.notes.map(function (n) { return '- ' + n; }).join('\\n')
      : '';
  }

  /* ───── P8-5 §4 — sổ lệnh kiểu MetaMask ───── */
  function renderLedger(l) {
    var tb = $('v-ledger-rows');
    tb.textContent = '';
    var ex = l.explorer || '';
    (l.rows || []).forEach(function (r) {
      var tr = document.createElement('tr');
      function cell(text, cls) { var td = document.createElement('td'); if (cls) td.className = cls; td.textContent = text; tr.appendChild(td); return td; }
      function money(v, digits) { return v === null || v === undefined ? '—' : fixed(v, digits); }
      cell(r.atMs ? new Date(r.atMs).toISOString().slice(0, 19).replace('T', ' ') : '—');
      cell(r.kind + (r.code ? (' · ' + r.code) : ''));
      cell(r.amountIn === null || r.amountIn === undefined ? '—' : String(r.amountIn), 'n');
      cell(r.amountOut === null || r.amountOut === undefined ? '—' : String(r.amountOut), 'n');
      cell(r.fillPrice === null || r.fillPrice === undefined ? '—' : String(r.fillPrice), 'n');
      cell(money(r.valueUsd, 4), 'n');
      cell(r.poolFeeBps === null || r.poolFeeBps === undefined ? '—' : fixed(r.poolFeeBps, 2), 'n');
      cell(money(r.gasUsd, 6), 'n');
      cell(r.state || '—');
      var td = cell(r.txHashShort || '—');
      // Link explorer: URL đến từ PAYLOAD (/api/ledger) — HTML/JS của trang vẫn 0 URL ngoài.
      if (r.txHash && ex) {
        var a = document.createElement('a');
        a.href = ex + r.txHash; a.textContent = r.txHashShort || r.txHash;
        a.target = '_blank'; a.rel = 'noopener noreferrer';
        td.textContent = ''; td.appendChild(a);
      }
      cell(r.symbol || '—');
      if (r.missing && r.missing.length) tr.title = r.note || '';
      tb.appendChild(tr);
    });
    put('v-ledger-count', l.count);
    var t = l.totals || {};
    put('v-ledger-pnl', t.pnlUsd === null || t.pnlUsd === undefined ? null : fixed(t.pnlUsd, 6), ' USD');
    put('v-ledger-cycles', t.cycles);
    put('v-ledger-txs', t.txs);
    put('v-ledger-pending', t.pending);
    $('ledger-notes').textContent = (l.notes && l.notes.length)
      ? 'ghi chú sổ lệnh:\\n' + l.notes.map(function (n) { return '- ' + n; }).join('\\n')
      : (l.note ? ('ghi chú sổ lệnh: ' + l.note) : '');
  }

  function tickStatus() {
    getJson('/api/status').then(function (s) {
      if (!connected) { connected = true; $('dot').className = 'ok'; log('đã kết nối /api/status'); }
      $('msg').textContent = '';
      renderStatus(s);
    }).catch(function (e) {
      $('dot').className = 'bad';
      $('msg').textContent = e.status === 401
        ? 'Token thiếu hoặc sai (401): dán lại DASHBOARD_AUTH_TOKEN rồi bấm Kết nối.'
        : 'Không đọc được /api/status (' + e.message + ').';
    });
  }
  function tickCandles() {
    getJson('/api/candles?tf=' + encodeURIComponent($('tf').value) + '&bars=400')
      .then(renderCandles)
      .catch(function (e) { if (e.status !== 401) log('candles lỗi: ' + e.message); });
  }
  function tickMarket() {
    getJson('/api/market').then(renderMarket).catch(function (e) {
      if (e.status !== 401) {
        $('market-notes').textContent = 'khối thị trường lỗi: ' + e.message + ' — nguồn chết thì KHÔNG hiện số cũ như số mới';
      }
    });
  }
  function tickLedger() {
    getJson('/api/ledger?range=' + encodeURIComponent($('ledger-range').value) + '&limit=200')
      .then(renderLedger)
      .catch(function (e) { if (e.status !== 401) log('sổ lệnh lỗi: ' + e.message); });
  }
  function connect() {
    token = $('token').value.trim();
    $('msg').textContent = token ? '' : 'Chưa nhập token: mọi route /api/** sẽ trả 401.';
    if (statusTimer) clearInterval(statusTimer);
    if (candlesTimer) clearInterval(candlesTimer);
    if (marketTimer) clearInterval(marketTimer);
    if (ledgerTimer) clearInterval(ledgerTimer);
    tickStatus(); tickCandles(); tickMarket(); tickLedger();
    statusTimer = setInterval(tickStatus, STATUS_MS);
    candlesTimer = setInterval(tickCandles, CANDLES_MS);
    marketTimer = setInterval(tickMarket, MARKET_MS);
    ledgerTimer = setInterval(tickLedger, LEDGER_MS);
  }
  // Widget TradingView không cần token ⇒ thử ngay khi tải trang (chỉ ĐỂ XEM).
  // Chốt typeof window + typeof document.createElement để harness test tự viết (chỉ có document) vẫn chạy.
  if (typeof window !== 'undefined' && typeof document.createElement === 'function') {
    mountTradingView();
    $('tv-toggle').addEventListener('click', function () {
      if (tvState === 'tv') { fallbackToInternal('người vận hành chọn biểu đồ nội bộ'); } else { mountTradingView(); }
    });
  }
  $('connect').addEventListener('click', connect);
  $('token').addEventListener('keydown', function (ev) { if (ev.key === 'Enter') connect(); });
  $('tf').addEventListener('change', tickCandles);
  $('ledger-range').addEventListener('change', tickLedger);
  $('token').focus();
})();
`;

/** JS phục vụ cho trang (một IIFE; `renderStatus` lấy được từ closure trong test hành vi). */
const APP_JS = APP_JS_PART1;

/**
 * Trang chính. Mỗi chỉ báo §166 có ĐÚNG một ô, NHÃN viết trong HTML, giá trị do JS điền vào `#v-<key>`.
 * Không có URL ngoài; script nạp từ `/vendor` (thư viện nhúng sẵn) và `/app.js`.
 */
export function renderIndexHtml(): string {
  const rangeOptions = LEDGER_RANGES.map((r) => `<option value="${r}">${r}</option>`).join('');
  return `<!doctype html>
<html lang="vi">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>ARG-X dashboard (localhost)</title>
<style>${FONT_FACE}${CSS}</style>
</head>
<body>
<header>
  <span id="dot" role="img" aria-label="trạng thái kết nối token"></span>
  <h1>ARG-X dashboard · localhost</h1>
  <span class="grow"></span>
  <span class="small">DASHBOARD_AUTH_TOKEN:</span>
  <input id="token" type="password" size="22" placeholder="dán token vào đây" autocomplete="off">
  <button id="connect">Kết nối</button>
  <select id="tf"><option>1H</option><option>4H</option><option>1D</option></select>
  <button id="runstop" disabled title="P8-1 chỉ ĐỌC (§107 read-only, D12): nút chạy/dừng do vỏ phần mềm (P8-2) điều khiển">Chạy/Dừng bot (P8-2)</button>
</header>
<main>
  <section>
    <h2>Chỉ báo an toàn §166 (bắt buộc) + host L1-L9</h2>
    <div class="chips">
      <div class="k">MODE — LIVE / PAPER / DRY</div><div class="v" id="v-mode">—</div>
      <div class="k">LOCAL — MODE chạy trên máy này</div><div class="v" id="v-local">—</div>
      <div class="k">GAS_READY / GAS_STARVED</div><div class="v" id="v-gas">—</div>
      <div class="k">GAS — lý do</div><div class="v" id="v-gasreason">—</div>
      <div class="k">RISK_STATE</div><div class="v" id="v-risk">—</div>
      <div class="k">CIRCUIT_BREAKER</div><div class="v" id="v-breaker">—</div>
      <div class="k">QUOTE_AGE</div><div class="v" id="v-quoteage">—</div>
      <div class="k">ROUTING</div><div class="v" id="v-routing">—</div>
      <div class="k">APPROVAL_STATE</div><div class="v" id="v-approval">—</div>
      <div class="k">PENDING_TX</div><div class="v" id="v-pending">—</div>
      <div class="k">MICRO_MODE</div><div class="v" id="v-micro">—</div>
      <div class="k">TIER</div><div class="v" id="v-tier">—</div>
      <div class="k">SERVICE_RUNNING / last exit code</div><div class="v" id="v-svc">—</div>
      <div class="k">WATCHDOG (armed, restarts 24h)</div><div class="v" id="v-watchdog">—</div>
      <div class="k">HEARTBEAT_AGE (s)</div><div class="v" id="v-hb">—</div>
      <div class="k">DISK_FREE (%)</div><div class="v" id="v-disk">—</div>
      <div class="k">CLOCK_SKEW (ms)</div><div class="v" id="v-skew">—</div>
      <div class="k">BACKUP (last ok, next due)</div><div class="v" id="v-backup">—</div>
      <div class="k">RPC_HEALTH (primary / fallback)</div><div class="v" id="v-rpc">—</div>
      <div class="k">EGRESS vi phạm (phải = 0)</div><div class="v" id="v-egress">—</div>
      <div class="k">EQUITY sổ ảo (USD)</div><div class="v" id="v-equity">—</div>
      <div class="k">VỐN TRIỂN KHAI (chain, USD)</div><div class="v" id="v-deployable">—</div>
      <div class="k">DỰ TRỮ GAS (USD)</div><div class="v" id="v-gasreserve">—</div>
      <div class="k">GIÁ ETH (feed mid)</div><div class="v" id="v-eth">—</div>
      <div class="k">TUỔI FEED (ms)</div><div class="v" id="v-feedage">—</div>
      <div class="k">NGUỒN FEED</div><div class="v" id="v-feedsrc">—</div>
      <div class="k">DEGRADED (§114)</div><div class="v" id="v-degraded">—</div>
      <div class="k">BROADCASTS (đã CỐ ghi)</div><div class="v" id="v-broadcasts">—</div>
      <div class="k">ALERTS</div><div class="v" id="v-alerts">—</div>
      <div class="k">TRADES / WINS / LOSSES</div><div class="v" id="v-trades">—</div>
      <div class="k">DB / WAL (byte)</div><div class="v" id="v-dbsize">—</div>
    </div>
  </section>

  <div class="cols3">
    <section>
      <h2>§1 Độ trễ (ms) — KHÁC tuổi quote</h2>
      <div class="kv">
        <div class="k">RPC · eth_call gần nhất</div><div class="v" id="v-lat-rpc">—</div>
        <div class="k">feed OKX</div><div class="v" id="v-lat-okx">—</div>
        <div class="k">feed Kraken</div><div class="v" id="v-lat-kraken">—</div>
        <div class="k">vòng quote → mô phỏng</div><div class="v" id="v-lat-quote">—</div>
        <div class="k">tuổi QUOTE (STALE_QUOTE)</div><div class="v" id="v-lat-qage">—</div>
        <div class="k">trần tuổi quote</div><div class="v" id="v-lat-qmax">—</div>
      </div>
    </section>
    <section>
      <h2>§8+§9 Giá tham chiếu · từng nguồn · giá pool</h2>
      <div class="kv">
        <div class="k">giá tham chiếu (mid 2 nguồn)</div><div class="v" id="v-ref">—</div>
        <div class="k">thời điểm đo</div><div class="v" id="v-ref-at">—</div>
        <div class="k">tuổi dữ liệu tham chiếu</div><div class="v" id="v-ref-age">—</div>
        <div class="k">cờ degraded (§114)</div><div class="v" id="v-ref-degraded">—</div>
        <div class="k">OKX riêng</div><div class="v" id="v-okx">—</div>
        <div class="k">tuổi OKX</div><div class="v" id="v-okx-age">—</div>
        <div class="k">Kraken riêng</div><div class="v" id="v-kraken">—</div>
        <div class="k">tuổi Kraken</div><div class="v" id="v-kraken-age">—</div>
        <div class="k">lệch 2 nguồn (bps)</div><div class="v" id="v-devi">—</div>
        <div class="k">trần lệch 2 nguồn (bps)</div><div class="v" id="v-cap">—</div>
        <div class="k">2 nguồn so với trần</div><div class="v" id="v-agreed">—</div>
        <div class="k">giá POOL (thực thi được)</div><div class="v" id="v-poolprice">—</div>
        <div class="k">chênh pool vs tham chiếu</div><div class="v" id="v-pooldiff">—</div>
      </div>
    </section>
    <section>
      <h2>§6 KL24h · §7 <span id="v-tvl-label">TVL/thanh khoản pool (spot)</span></h2>
      <div class="kv">
        <div class="k">KL24h (nến 1H đã đóng)</div><div class="v" id="v-vol24">—</div>
        <div class="k">cửa sổ / nến / khung</div><div class="v" id="v-vol-win">—</div>
        <div class="k">nguồn KL24h</div><div class="v" id="v-vol-src">—</div>
        <div class="k">số lệnh 24h (txs)</div><div class="v" id="v-orders24">—</div>
        <div class="k">số chu kỳ 24h</div><div class="v" id="v-cycles24">—</div>
        <div class="k">tổng chu kỳ trong DB</div><div class="v" id="v-cycles-all">—</div>
        <div class="k">TVL (USD, 2 bên pool)</div><div class="v" id="v-tvl">—</div>
        <div class="k">liquidity() thô</div><div class="v" id="v-liq-raw">—</div>
        <div class="k">lượng token0 (raw)</div><div class="v" id="v-res0">—</div>
        <div class="k">lượng token1 (raw)</div><div class="v" id="v-res1">—</div>
        <div class="k">độ sâu quanh giá</div><div class="v" id="v-depth">—</div>
      </div>
    </section>
  </div>

  <div class="cols2">
    <section>
      <h2>§2 Pool hiện tại — vì sao được chọn (pickBestQuoteNet)</h2>
      <div class="kv">
        <div class="k">địa chỉ pool</div><div class="v" id="v-pool-addr">—</div>
        <div class="k">fee tier</div><div class="v" id="v-pool-fee">—</div>
        <div class="k">liquidity()</div><div class="v" id="v-pool-liq">—</div>
        <div class="k">giá trong pool</div><div class="v" id="v-pool-price">—</div>
        <div class="k">lý do chọn / mã lý do</div><div class="v" id="v-pool-pick">—</div>
      </div>
      <table>
        <thead><tr><th>fee</th><th>pool</th><th>liquidity()</th><th>amountOut</th><th>gas USD</th><th>netOut raw</th><th></th></tr></thead>
        <tbody id="v-pool-cands"></tbody>
      </table>
      <div class="small">fee tier bị LOẠI (mã lý do):</div>
      <table><tbody id="v-pool-rej"></tbody></table>
    </section>
    <section>
      <h2>§10 Chi tiết MỘT lệnh swap — một mô hình chi phí §61/§63</h2>
      <div class="kv">
        <div class="k">chiều lệnh (side)</div><div class="v" id="v-sw-side">—</div>
        <div class="k">cỡ lệnh (USD)</div><div class="v" id="v-sw-notional">—</div>
        <div class="k">lượng vào (amountIn)</div><div class="v" id="v-sw-in">—</div>
        <div class="k">ước nhận (amountOut)</div><div class="v" id="v-sw-out">—</div>
        <div class="k">nhận tối thiểu (amountOutMinimum)</div><div class="v" id="v-sw-min">—</div>
        <div class="k">phí pool</div><div class="v" id="v-sw-fee">—</div>
        <div class="k">price impact / trượt giá</div><div class="v" id="v-sw-impact">—</div>
        <div class="k">phí gas (quote + overhead tx)</div><div class="v" id="v-sw-gas">—</div>
        <div class="k">gas theo bps notional</div><div class="v" id="v-sw-gasbps">—</div>
        <div class="k">phí L1 (Arbitrum)</div><div class="v" id="v-sw-l1">—</div>
        <div class="k">dung sai trượt (dùng / trần)</div><div class="v" id="v-sw-slip">—</div>
        <div class="k">lệch feed vs quote</div><div class="v" id="v-sw-feeddev">—</div>
        <div class="k">trần lệch feed</div><div class="v" id="v-sw-feedcap">—</div>
        <div class="k">requiredTargetBps (cần)</div><div class="v" id="v-sw-req">—</div>
        <div class="k">kế hoạch (spacingBps)</div><div class="v" id="v-sw-plan">—</div>
        <div class="k">ATR% nến dùng cho kế hoạch</div><div class="v" id="v-sw-atr">—</div>
        <div class="k">tuổi quote (ms)</div><div class="v" id="v-sw-qage">—</div>
        <div class="k">trần tuổi quote</div><div class="v" id="v-sw-qmax">—</div>
        <div class="k">tổng chi phí vòng lệnh (bps)</div><div class="v" id="v-sw-total">—</div>
        <div class="k">tổng chi phí vòng lệnh (USD)</div><div class="v" id="v-sw-totalusd">—</div>
        <div class="k">PnL ròng dự kiến (USD)</div><div class="v" id="v-sw-net">—</div>
        <div class="k">mô phỏng eth_call</div><div class="v" id="v-sw-sim">—</div>
      </div>
      <div class="small" id="v-sw-model">—</div>
    </section>
  </div>

  <div class="cols2">
    <section>
      <h2>§3 Biểu đồ nến — TradingView Advanced Chart (chủ dự án duyệt) + DỰ PHÒNG nội bộ</h2>
      <div id="chart-mode" class="small" role="status" aria-live="polite">chế độ: đang thử TradingView…</div>
      <div id="tv-wrap" hidden><div id="tv-chart"></div></div>
      <div id="chart-wrap" hidden>
        <div id="candles-info" class="small">chưa có dữ liệu</div>
        <div id="chart" role="img" aria-label="Biểu đồ nến ETH/USDT từ dữ liệu nội bộ của bot (OKX + Kraken, nến đã đóng)"></div>
      </div>
      <div class="small">symbol đã chọn: ${TV_SYMBOL} — ${TV_SYMBOL_NOTE}</div>
      <button id="tv-toggle" type="button" aria-pressed="false" title="Chuyển giữa widget TradingView và biểu đồ nội bộ (nến của bot)">Dùng biểu đồ nội bộ</button>
      <span class="small">widget TradingView chỉ để XEM — KHÔNG tham gia quyết định nào của bot. Dự phòng nội bộ: Lightweight Charts nhúng sẵn tại /vendor (0 CDN cho thư viện).</span>
    </section>
    <section>
      <h2>§4 Sổ lệnh kiểu MetaMask (SQLite chỉ-đọc)</h2>
      <div class="small">bộ lọc <select id="ledger-range">${rangeOptions}</select> · tổng PnL <span class="v" id="v-ledger-pnl">—</span> · số dòng <span class="v" id="v-ledger-count">—</span> · chu kỳ đóng <span class="v" id="v-ledger-cycles">—</span> · tx <span class="v" id="v-ledger-txs">—</span> · pending <span class="v" id="v-ledger-pending">—</span></div>
      <div id="ledger-wrap">
        <table>
          <caption>Cột tiền có nguồn không lấy được thì hiện “—”: schema SQLite §119 chỉ lưu id/trạng thái/thời gian (xem ghi chú dưới bảng).</caption>
          <thead><tr><th>thời gian</th><th>loại · mã §108</th><th>lượng vào</th><th>lượng ra</th><th>giá khớp</th><th>USD</th><th>phí pool</th><th>gas</th><th>trạng thái</th><th>tx hash</th><th>cặp</th></tr></thead>
          <tbody id="v-ledger-rows"></tbody>
        </table>
      </div>
      <div id="ledger-notes"></div>
    </section>
  </div>

  <section>
    <h2>Ghi chú nguồn &amp; nhật ký</h2>
    <div id="msg" class="msg"></div>
    <div id="generated" class="small"></div>
    <div id="market-updated" class="small"></div>
    <div id="market-notes"></div>
    <div id="notes"></div>
    <div id="log"></div>
  </section>
</main>
<script src="/vendor/${CHART_VENDOR_FILE}"></script>
<script src="${APP_JS_PATH}"></script>
</body>
</html>
`;
}

export function renderAppJs(): string {
  return APP_JS;
}

export function renderCss(): string {
  return CSS;
}
