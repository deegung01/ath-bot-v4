//! `/api/ledger` · `/api/trades` · `/api/cycles` · `/api/decisions` · `/api/alerts` — §4 SPEC
//! (sổ lệnh kiểu MetaMask) + báo cáo lượt chạy, TẤT CẢ từ SQLite **CHỈ-ĐỌC** và `paper-summary.json`.
//!
//! Mirror của oracle (`argx/src/dashboard/ledger.ts`) — giữ nguyên các luật đã trả giá:
//!  - Dòng được dựng từ `cycles` (1 vị thế ⇒ 1 dòng BUY + 1 dòng EXIT) và `txs` (tx ĐÃ PHÁT ⇒ có hash);
//!  - **SÁU CỘT TIỀN** (`amountIn/amountOut/fillPrice/valueUsd/poolFeeBps/gasUsd`) KHÔNG có trong schema
//!    §119 ⇒ để `null` + `missing` + một dòng `note` nói rõ nguồn nào sẽ cấp chúng. KHÔNG suy bừa.
//!  - Trạng thái tx: nếu chain còn dùng được ⇒ hỏi `eth_getTransactionReceipt` (chain là **nguồn sự thật**
//!    §130); không đọc được ⇒ dùng trạng thái DB và ghi rõ `stateSource`.
//!  - Tổng PnL chỉ lấy từ báo cáo lượt chạy VÀ chỉ khi lượt đó nằm trong cửa sổ đang lọc.
//!  - Hash tx là dữ liệu CÔNG KHAI ⇒ đi ra explorer bằng LINK trong JSON (dashboard không tự gọi ra ngoài).

use std::str::FromStr;

use alloy::primitives::B256;
use axum::{
    extract::{Query, State},
    http::HeaderMap,
    response::Response,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::app::{bad_request, ok_json, require_token, AppState};
use crate::store::{self, CycleRow, Report, TradeRow, TxRow};

/// Ba bộ lọc của spec §4: hôm nay / 7 ngày / tất cả.
pub const RANGES: [&str; 3] = ["today", "7d", "all"];

/// Nhãn khi không suy được loại lệnh (nhãn, không phải mã lỗi).
const UNKNOWN_KIND: &str = "UNKNOWN";
/// Tx KHÔNG gắn ý định ⇒ đường duy nhất như vậy là approve (§59-§60).
const APPROVE_KIND: &str = "APPROVE";
/// Trạng thái hiển thị của chu kỳ ĐÃ ĐÓNG khi dòng "mở" đứng cạnh nó (DB để `state` = 'OPEN').
const CLOSED_LABEL: &str = "CLOSED";

/// Link explorer — CHỈ để người vận hành bấm (dashboard không bao giờ tự gọi ra ngoài).
pub const ARBISCAN_TX_BASE: &str = "https://arbiscan.io/tx/";
pub const SOLSCAN_TX_BASE: &str = "https://solscan.io/tx/";

fn is_solana_tx_sig(hash: &str) -> bool {
    let trimmed = hash.trim();
    !trimmed.starts_with("0x")
        && engine::chain::solana::decode_base58(trimmed).is_ok_and(|b| b.len() == 64)
}

fn explorer_tx_base_for_hash(hash: &str) -> &'static str {
    if is_solana_tx_sig(hash) {
        SOLSCAN_TX_BASE
    } else {
        ARBISCAN_TX_BASE
    }
}

/// Sáu cột TIỀN mà một hàng sổ lệnh có thể KHÔNG có nguồn — khai tường minh để UI in `—` thay vì số bịa.
pub const LEDGER_MISSING_MONEY_COLUMNS: [&str; 6] = [
    "amountIn",
    "amountOut",
    "fillPrice",
    "valueUsd",
    "poolFeeBps",
    "gasUsd",
];

/// Cột PnL TỪNG DÒNG (hợp đồng §4 mở rộng) — `None` khi vị thế còn mở (PnL chưa thực hiện).
pub const LEDGER_PNL_COLUMN: &str = "realizedPnlUsd";

/// Lý do 6 cột tiền để trống cho hàng KHÔNG có bản ghi trong `trades`: `cycles`/`txs` của §119 chỉ giữ
/// id/trạng thái/thời gian. Nguồn DUY NHẤT của số tiền là bảng `trades` (§4) — và bảng đó chỉ chứa VẾ
/// ĐÃ KHỚP, nên hàng không có bản ghi ở đó thì để trống, KHÔNG suy từ đâu khác (mirror oracle TS).
const MONEY_NOTE_NO_TRADE: &str = "hàng này KHÔNG có bản ghi trong bảng `trades` (§4 — bảng chỉ chứa VẾ ĐÃ KHỚP; `cycles`/`txs` của §119 không lưu lượng vào/ra, giá khớp, USD, phí pool, gas) ⇒ 6 cột tiền + PnL để trống (KHÔNG suy từ đâu khác).";

/// Nguồn của MỌI con số trên một hàng đọc từ bảng `trades`.
const TRADE_SOURCE_NOTE: &str = "bảng `trades` (§4 — VẾ ĐÃ KHỚP của sổ ảo §134): amountIn/amountOut là RAW (đơn vị nhỏ nhất) + nhãn token, fillPrice là USD cho 1 WETH, PnL ròng là của CẢ vòng lệnh (§61 netPnlUsd, ghi lên cả hai vế).";

/// Trạng thái của một vế KHÔNG có tx hash (PAPER §134: khớp trên sổ ảo, không ký/không phát).
const VIRTUAL_FILL_STATE: &str = "FILLED";
const VIRTUAL_FILL_SOURCE: &str = "bảng `trades` §4 (PAPER §134: khớp trên sổ ảo — không ký, không phát nên KHÔNG có xác nhận của chain)";

/// Giá khớp dạng chuỗi 6 chữ số thập phân — CÙNG luật với `formatFillPrice` của oracle TS
/// (`toFixed(6)`), vì hợp đồng Rust ↔ TS phải ra cùng một chuỗi.
pub fn format_fill_price(value: Option<f64>) -> Option<String> {
    value.filter(|v| v.is_finite()).map(|v| format!("{v:.6}"))
}

/// Lượng RAW + nhãn token (`<raw> <SYM>`) — RAW để đối chiếu được với DB, nhãn để biết token nào.
pub fn format_amount(raw: &Option<String>, symbol: &Option<String>) -> Option<String> {
    let raw = raw.as_ref().filter(|r| !r.is_empty())?;
    match symbol.as_ref().filter(|s| !s.is_empty()) {
        Some(symbol) => Some(format!("{raw} {symbol}")),
        None => Some(raw.clone()),
    }
}

/// Một giá trị TIỀN của hàng sổ lệnh: có số thì trả số, không có thì ghi tên cột vào `missing`.
fn push_missing(names: &mut Vec<&'static str>, column: &'static str, present: bool) {
    if !present {
        names.push(column);
    }
}

/// Các cột của một hàng còn THIẾU nguồn (UI đọc danh sách này để in `—` kèm lý do).
pub fn missing_columns(
    values: &TradeRow,
    amount_in: &Option<String>,
    amount_out: &Option<String>,
    fill_price: &Option<String>,
) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = Vec::new();
    push_missing(&mut names, "amountIn", amount_in.is_some());
    push_missing(&mut names, "amountOut", amount_out.is_some());
    push_missing(&mut names, "fillPrice", fill_price.is_some());
    push_missing(&mut names, "valueUsd", values.value_usd.is_some());
    push_missing(&mut names, "poolFeeBps", values.pool_fee_bps.is_some());
    push_missing(&mut names, "gasUsd", values.gas_usd.is_some());
    push_missing(
        &mut names,
        LEDGER_PNL_COLUMN,
        values.realized_pnl_usd.is_some(),
    );
    push_missing(&mut names, "txHash", values.tx_hash.is_some());
    names
}

/// Các cột THIẾU của một hàng KHÔNG có bản ghi `trades` (tx đã phát / chu kỳ): đủ 6 cột tiền + PnL,
/// và `txHash` chỉ thiếu khi hàng cũng không có hash.
fn missing_all_no_trade(has_tx_hash: bool) -> Vec<&'static str> {
    let mut names: Vec<&'static str> = LEDGER_MISSING_MONEY_COLUMNS.to_vec();
    names.push(LEDGER_PNL_COLUMN);
    push_missing(&mut names, "txHash", has_tx_hash);
    names
}

/// Query của `/api/ledger`.
#[derive(Debug, Deserialize)]
pub struct LedgerQuery {
    pub range: Option<String>,
    pub limit: Option<usize>,
}

/// Query của `/api/trades`, `/api/cycles`, `/api/decisions`.
#[derive(Debug, Deserialize)]
pub struct LimitQuery {
    pub limit: Option<usize>,
}

/// Cửa sổ thời gian của bộ lọc. `today` = từ 00:00 GIỜ ĐỊA PHƯƠNG của máy đang chạy dashboard.
pub fn range_window(range: &str, now_ms: i64) -> (Option<i64>, Option<i64>) {
    match range {
        "all" => (None, None),
        "7d" => (Some(now_ms - 7 * 24 * 3_600_000), Some(now_ms)),
        _ => {
            let day_ms = 24 * 3_600_000;
            (Some(now_ms - now_ms.rem_euclid(day_ms)), Some(now_ms))
        }
    }
}

/// Loại lệnh hiển thị từ `intents.intent_type` (§108): ENTRY ⇒ BUY, mọi loại thoát ⇒ EXIT.
pub fn kind_of_intent_type(intent_type: &str) -> String {
    match intent_type {
        "ENTRY" => "BUY".to_string(),
        "TARGET_EXIT" | "TRAIL_EXIT" | "PROTECTIVE_EXIT" => "EXIT".to_string(),
        "" => UNKNOWN_KIND.to_string(),
        other => other.to_string(),
    }
}

/// Hash rút gọn để hiện trong bảng (vẫn kèm link explorer đầy đủ).
pub fn short_hash(hash: &str) -> String {
    if hash.chars().count() <= 14 {
        hash.to_string()
    } else {
        let chars: Vec<char> = hash.chars().collect();
        let head: String = chars[..8].iter().collect();
        let tail: String = chars[chars.len() - 6..].iter().collect();
        format!("{head}…{tail}")
    }
}

/// `/api/ledger?range=today|7d|all&limit=50`
pub async fn ledger_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<LedgerQuery>,
) -> Response {
    if let Some(deny) = require_token(&state, &headers) {
        return deny;
    }
    let range = query.range.unwrap_or_else(|| "today".to_string());
    if !RANGES.contains(&range.as_str()) {
        return bad_request(
            "bad_range",
            format!("`range={range}` không hợp lệ — dùng today|7d|all"),
        );
    }
    let limit = query.limit.unwrap_or(50).clamp(1, 500);
    let state_for_read = state.clone();
    match crate::app::blocking("ledger", move || {
        build_ledger(&state_for_read, &range, limit)
    })
    .await
    {
        Ok(value) => ok_json(value),
        Err(error) => crate::app::bad_gateway("ledger_failed", error),
    }
}

/// `/api/cycles?limit=50`
pub async fn cycles_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<LimitQuery>,
) -> Response {
    if let Some(deny) = require_token(&state, &headers) {
        return deny;
    }
    let limit = query.limit.unwrap_or(50).clamp(1, 500);
    let state_for_read = state.clone();
    match crate::app::blocking("cycles", move || {
        let db = store::read_db_snapshot(&state_for_read.db_path(), limit as i64);
        let count = db.snapshot.as_ref().map(|s| s.cycles.len()).unwrap_or(0);
        json!({
            "source": "SQLite chỉ-đọc: bảng cycles",
            "note": db.note,
            "count": count,
            "rows": db.snapshot.as_ref().map(|s| s.cycles.iter().map(cycle_json).collect::<Vec<_>>()).unwrap_or_default(),
        })
    })
    .await
    {
        Ok(value) => ok_json(value),
        Err(error) => crate::app::bad_gateway("cycles_failed", error),
    }
}

/// `/api/trades?limit=50` — một vòng lệnh ĐÃ ĐÓNG = hàng `cycles` có `closed_ms`.
pub async fn trades_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<LimitQuery>,
) -> Response {
    if let Some(deny) = require_token(&state, &headers) {
        return deny;
    }
    let limit = query.limit.unwrap_or(50).clamp(1, 500);
    let state_for_read = state.clone();
    match crate::app::blocking("trades", move || {
        let db = store::read_db_snapshot(&state_for_read.db_path(), limit as i64);
        let rows = db
            .snapshot
            .as_ref()
            .map(|s| {
                s.cycles
                    .iter()
                    .filter(|c| c.closed_ms.is_some())
                    .map(|c| trade_json(c, s))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        json!({
            "source": "SQLite chỉ-đọc: cycles (closed_ms IS NOT NULL) + `trades` (§4 — VẾ đã khớp của từng chu kỳ)",
            "note": db.note,
            "count": rows.len(),
            "rows": &rows,
            "trades": &rows,
        })
    })
    .await
    {
        Ok(value) => ok_json(value),
        Err(error) => crate::app::bad_gateway("trades_failed", error),
    }
}

/// `/api/decisions?limit=20` — mã §108 của lượt chạy gần nhất (từ báo cáo).
pub async fn decisions_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<LimitQuery>,
) -> Response {
    if let Some(deny) = require_token(&state, &headers) {
        return deny;
    }
    let limit = query.limit.unwrap_or(20).clamp(1, 200);
    let state_for_read = state.clone();
    match crate::app::blocking("decisions", move || build_decisions(&state_for_read, limit)).await {
        Ok(value) => ok_json(value),
        Err(error) => crate::app::bad_gateway("decisions_failed", error),
    }
}

/// `/api/alerts` — tổng số alert + mã (từ báo cáo lượt chạy gần nhất).
pub async fn alerts_handler(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(deny) = require_token(&state, &headers) {
        return deny;
    }
    let state_for_read = state.clone();
    match crate::app::blocking("alerts", move || build_alerts(&state_for_read)).await {
        Ok(value) => ok_json(value),
        Err(error) => crate::app::bad_gateway("alerts_failed", error),
    }
}

/// Dựng `/api/alerts`. Luật của crate (đúng khuôn `host.rs` + `ledger.rs::totals`): **thiếu nguồn ⇒
/// `null` + `note` nói rõ, KHÔNG bịa `0`/`{}`** — trước P9-4F chỗ này trả `total = 0` và `codes = {}`,
/// nên phép đối chiếu chéo với `/api/status` (cùng trả `0`) bị MÙ đúng lúc phải nói "chưa đọc được".
/// `codes = {}` chỉ được phép khi báo cáo ĐỌC ĐƯỢC và nói "không có mã alert nào" (đó là sự thật).
pub fn build_alerts(state: &AppState) -> Value {
    let read = store::read_report(&state.report_path());
    let report = read.report;
    let total = report.as_ref().and_then(|r| r.alerts);
    let codes = report.as_ref().map(|r| r.alert_codes.clone());
    let note = match read.note {
        Some(reason) => Some(format!(
            "{reason} ⇒ `total`/`codes` = null (không bịa 0 và không bịa bảng mã rỗng)"
        )),
        None if total.is_none() => Some(
            "report: báo cáo lượt chạy KHÔNG có trường `alerts` ⇒ `total` = null (KHÔNG bịa 0)"
                .to_string(),
        ),
        None => None,
    };
    json!({
        "source": "DATA_DIR/paper-summary.json (lượt chạy gần nhất)",
        "note": note,
        "total": total,
        "codes": codes,
        "atMs": report.as_ref().and_then(|r| r.finished_at_ms),
        "runId": report.as_ref().and_then(|r| r.run_id.clone()),
    })
}

fn cycle_json(row: &CycleRow) -> Value {
    json!({
        "cycleId": row.cycle_id,
        "symbol": row.symbol,
        "openedMs": row.opened_ms,
        "closedMs": row.closed_ms,
        "state": row.state,
    })
}

/// Một VẾ đã khớp của một chu kỳ, dạng hiển thị (§4) — dùng chung cho `/api/trades`.
fn fill_json(t: &TradeRow) -> Value {
    json!({
        "tradeId": t.trade_id,
        "side": t.side,
        "atMs": t.at_ms,
        "amountIn": format_amount(&t.amount_in, &t.amount_in_symbol),
        "amountOut": format_amount(&t.amount_out, &t.amount_out_symbol),
        "fillPrice": format_fill_price(t.fill_price_usd),
        "valueUsd": t.value_usd,
        "poolFeeBps": t.pool_fee_bps,
        "gasUsd": t.gas_usd,
        "realizedPnlUsd": t.realized_pnl_usd,
        "mode": t.mode,
        "txHash": t.tx_hash,
    })
}

/// Một vòng lệnh ĐÃ ĐÓNG = hàng `cycles` có `closed_ms`, KÈM các VẾ đã khớp của nó trong `trades` (§4).
///
/// Vì sao lồng `fills` vào thay vì đổi hình dạng hàng: hợp đồng `TradeRow` (`extends CycleRow`) của
/// `/api/trades` đang được dùng nguyên trạng; thêm trường là THÊM dữ liệu, không phá ai đang đọc.
fn trade_json(row: &CycleRow, snapshot: &store::DbSnapshot) -> Value {
    let held_ms = match (row.opened_ms, row.closed_ms) {
        (Some(opened), Some(closed)) => Some((closed - opened).max(0)),
        _ => None,
    };
    let mut fills: Vec<&TradeRow> = snapshot
        .trades
        .iter()
        .filter(|t| t.cycle_id.as_deref() == Some(row.cycle_id.as_str()))
        .collect();
    // Sắp xếp theo thời gian TĂNG DẦN (BUY trước, EXIT sau) — tự nhiên của một chu kỳ.
    fills.sort_by_key(|t| t.at_ms);
    // PnL ròng của vòng lệnh (mọi vế mang cùng số; `None` khi chưa đo được).
    let realized = fills.iter().find_map(|t| t.realized_pnl_usd);
    json!({
        "cycleId": row.cycle_id,
        "symbol": row.symbol,
        "openedMs": row.opened_ms,
        "closedMs": row.closed_ms,
        "state": row.state,
        "heldMs": held_ms,
        "realizedPnlUsd": realized,
        "fillsSource": if fills.is_empty() {
            None
        } else {
            Some("SQLite `trades` (§4) lọc theo cycle_id")
        },
        "fills": fills.iter().map(|t| fill_json(t)).collect::<Vec<_>>(),
        "note": if fills.is_empty() {
            "chu kỳ này KHÔNG có vế nào trong bảng `trades` (§4 — bảng chỉ chứa VẾ ĐÃ KHỚP) ⇒ chưa có nguồn cho 6 cột tiền/PnL (KHÔNG bịa)"
        } else {
            "số tiền của chu kỳ nằm ở `fills` (bảng `trades` §4 — sổ ảo §134 ghi từng vế đã khớp)"
        },
    })
}

/// Trạng thái một tx theo **CHAIN là nguồn sự thật** (§130) khi đọc được receipt/signature; không thì dùng DB.
fn tx_state_with_source(state: &AppState, tx: &TxRow) -> (String, String, Option<String>) {
    let raw_hash = tx.tx_hash.trim();
    if is_solana_tx_sig(raw_hash) {
        let Some(client) = state.solana_client.as_ref() else {
            return (
                tx.state.clone(),
                "SQLite txs.state (Solana RPC chưa sẵn sàng ⇒ CHƯA xác minh)".to_string(),
                Some("trạng thái lấy từ DB vì Solana RPC client chưa khởi tạo".to_string()),
            );
        };
        return match client.get_signature_status(raw_hash) {
            Ok(Some(st)) => {
                if let Some(err) = st.err {
                    (
                        "REVERTED".to_string(),
                        format!("solana: getSignatureStatuses (err={err})"),
                        None,
                    )
                } else if st.is_confirmed() {
                    (
                        "CONFIRMED".to_string(),
                        "solana: getSignatureStatuses (Confirmed)".to_string(),
                        None,
                    )
                } else {
                    (
                        tx.state.clone(),
                        "solana: getSignatureStatuses (chưa finalized/confirmed)".to_string(),
                        Some("signature chưa đạt mức confirmed ⇒ giữ trạng thái DB".to_string()),
                    )
                }
            }
            Ok(None) => (
                tx.state.clone(),
                "SQLite txs.state (Solana chưa thấy signature)".to_string(),
                Some("Solana RPC chưa thấy signature này ⇒ giữ trạng thái DB".to_string()),
            ),
            Err(error) => (
                tx.state.clone(),
                "SQLite txs.state (đọc signature Solana lỗi)".to_string(),
                Some(format!("không đọc được signature Solana: {error}")),
            ),
        };
    }

    if state.chain_note.is_some() {
        return (
            tx.state.clone(),
            "SQLite txs.state (chain không dùng được ⇒ CHƯA xác minh §130)".to_string(),
            Some("trạng thái lấy từ DB vì cổng chain không dùng được (xem `notes`)".to_string()),
        );
    }
    let Ok(hash) = B256::from_str(raw_hash) else {
        return (
            tx.state.clone(),
            "SQLite txs.state (hash không phân tích được ⇒ không hỏi được chain)".to_string(),
            Some(format!(
                "hash `{}` không phải 32 byte hex hay chữ ký Solana — không xác minh được trên chain",
                tx.tx_hash
            )),
        );
    };
    match state.reader.get_tx_receipt(hash) {
        Ok(receipt) if receipt.found => match receipt.status {
            Some(engine::chain::types::TxStatus::Success) => (
                "CONFIRMED".to_string(),
                "chain: eth_getTransactionReceipt (Success)".to_string(),
                None,
            ),
            Some(engine::chain::types::TxStatus::Reverted) => (
                "REVERTED".to_string(),
                "chain: eth_getTransactionReceipt (Reverted)".to_string(),
                None,
            ),
            None => (
                tx.state.clone(),
                "chain: receipt có nhưng thiếu status ⇒ vẫn dùng state của DB".to_string(),
                Some("receipt không có `status` ⇒ không kết luận".to_string()),
            ),
        },
        Ok(_) => (
            tx.state.clone(),
            "SQLite txs.state (chain CHƯA thấy receipt — tx đang bay KHÔNG phải tx hỏng §88)"
                .to_string(),
            Some("chain chưa biết tx này ⇒ giữ trạng thái DB, không kết luận".to_string()),
        ),
        Err(error) => (
            tx.state.clone(),
            "SQLite txs.state (đọc receipt lỗi)".to_string(),
            Some(format!("không đọc được receipt: {error}")),
        ),
    }
}

/// Một dòng sổ lệnh cho MỘT BẢN GHI `trades` (§4) — hàng DUY NHẤT có số tiền thật.
fn trade_row_json(
    trade: &TradeRow,
    intent: Option<&store::IntentRow>,
    cycle: Option<&CycleRow>,
    tx: Option<&TxRow>,
) -> Value {
    let amount_in = format_amount(&trade.amount_in, &trade.amount_in_symbol);
    let amount_out = format_amount(&trade.amount_out, &trade.amount_out_symbol);
    let fill_price = format_fill_price(trade.fill_price_usd);
    let missing = missing_columns(trade, &amount_in, &amount_out, &fill_price);
    let mut reasons: Vec<String> = vec![TRADE_SOURCE_NOTE.to_string()];
    if trade.tx_hash.is_none() {
        reasons.push(format!(
            "{VIRTUAL_FILL_SOURCE}; cột tx hash để trống vì PAPER không phát giao dịch."
        ));
    }
    if trade.realized_pnl_usd.is_none() {
        reasons.push(
            "PnL ròng: vị thế còn MỞ ⇒ chưa thực hiện (được ghi lên CẢ HAI vế khi vòng lệnh đóng)."
                .to_string(),
        );
    }
    if let Some(note) = trade.note.as_ref().filter(|n| !n.is_empty()) {
        reasons.push(note.clone());
    }
    // Trạng thái: PAPER (không tx) ⇒ nhãn khớp của sổ ảo. Có tx ⇒ đọc hàng `txs` nếu DB có
    // (hàng `trades` KHÔNG tự hỏi chain — cùng luật với oracle TS; hàng `txs` riêng vẫn đối chiếu chain).
    let (state, state_source): (String, &str) = match &trade.tx_hash {
        None => (VIRTUAL_FILL_STATE.to_string(), VIRTUAL_FILL_SOURCE),
        Some(_) => match tx {
            Some(tx) => (
                tx.state.clone(),
                "SQLite txs.state đối chiếu theo tx_hash của hàng `trades`",
            ),
            None => (
                "UNKNOWN".to_string(),
                "không có hàng `txs` cho tx_hash này ⇒ CHƯA đối chiếu được trạng thái (§130)",
            ),
        },
    };
    json!({
        "atMs": trade.at_ms,
        "kind": if trade.side.is_empty() { UNKNOWN_KIND.to_string() } else { trade.side.clone() },
        "intentType": intent.map(|i| i.intent_type.clone()),
        "code": intent.map(|i| i.state.clone()),
        "cycleId": trade.cycle_id,
        "symbol": cycle.map(|c| c.symbol.clone()),
        "state": state,
        "stateSource": state_source,
        "txHash": trade.tx_hash,
        "txHashShort": trade.tx_hash.as_ref().map(|hash| short_hash(hash)),
        "explorerUrl": trade
            .tx_hash
            .as_ref()
            .map(|hash| format!("{}{hash}", explorer_tx_base_for_hash(hash))),
        "amountIn": amount_in,
        "amountOut": amount_out,
        "fillPrice": fill_price,
        "valueUsd": trade.value_usd,
        "poolFeeBps": trade.pool_fee_bps,
        "gasUsd": trade.gas_usd,
        "realizedPnlUsd": trade.realized_pnl_usd,
        "missing": missing,
        "note": reasons.join(" "),
    })
}

/// Một dòng sổ lệnh cho tx ĐÃ PHÁT (có hash ⇒ bấm ra explorer). Tiền để trống + nói rõ vì sao.
fn tx_row_json(state: &AppState, tx: &TxRow, intent: Option<&store::IntentRow>) -> Value {
    let (tx_state, state_source, state_note) = tx_state_with_source(state, tx);
    let kind = match intent {
        Some(intent) => kind_of_intent_type(&intent.intent_type),
        None => APPROVE_KIND.to_string(),
    };
    let mut note =
        format!("{MONEY_NOTE_NO_TRADE} Tx này không có vế tương ứng trong bảng `trades`.");
    if let Some(state_note) = state_note {
        note.push(' ');
        note.push_str(&state_note);
    }
    json!({
        "atMs": tx.created_ms,
        "kind": kind,
        "intentType": intent.map(|i| i.intent_type.clone()),
        "code": intent.map(|i| i.state.clone()),
        "cycleId": null,
        "symbol": null,
        "state": tx_state,
        "stateSource": state_source,
        "txHash": tx.tx_hash,
        "txHashShort": short_hash(&tx.tx_hash),
        "explorerUrl": format!("{}{}", explorer_tx_base_for_hash(&tx.tx_hash), tx.tx_hash),
        "amountIn": null,
        "amountOut": null,
        "fillPrice": null,
        "valueUsd": null,
        "poolFeeBps": null,
        "gasUsd": null,
        "realizedPnlUsd": null,
        "missing": missing_all_no_trade(true),
        "note": note,
    })
}

/// Một dòng sổ lệnh cho một vế của chu kỳ (`kind` = "BUY" khi mở, "EXIT" khi đóng).
fn cycle_row_json(
    cycle: &CycleRow,
    at_ms: i64,
    kind: &str,
    state_label: &str,
    state_source: &str,
) -> Value {
    json!({
        "atMs": at_ms,
        "kind": kind,
        "intentType": null,
        "code": null,
        "cycleId": cycle.cycle_id,
        "symbol": cycle.symbol,
        "state": state_label,
        "stateSource": state_source,
        "txHash": null,
        "txHashShort": null,
        "explorerUrl": null,
        "amountIn": null,
        "amountOut": null,
        "fillPrice": null,
        "valueUsd": null,
        "poolFeeBps": null,
        "gasUsd": null,
        "realizedPnlUsd": null,
        "missing": missing_all_no_trade(false),
        "note": format!("{MONEY_NOTE_NO_TRADE} Chu kỳ không gắn mã §108 trong bảng `cycles` ⇒ cột mã để trống."),
    })
}

/// Dựng `/api/ledger` (mới nhất trên cùng; lọc theo `range`; tổng PnL từ báo cáo lượt chạy trong cửa sổ).
pub fn build_ledger(state: &AppState, range: &str, limit: usize) -> Value {
    let now_ms = state.now_ms();
    let (from_ms, to_ms) = range_window(range, now_ms);
    let in_range = |at_ms: i64| -> bool {
        from_ms.is_none_or(|from| at_ms >= from) && to_ms.is_none_or(|to| at_ms <= to)
    };

    let report_read = store::read_report(&state.report_path());
    let report = report_read.report.clone();
    let db_read = store::read_db_snapshot(&state.db_path(), 500);
    let snapshot = db_read.snapshot.as_ref();
    let mut notes: Vec<String> = Vec::new();
    let mut rows: Vec<(i64, Value)> = Vec::new();

    match snapshot {
        None => notes.push(db_read.note.clone().unwrap_or_else(|| {
            "db: không đọc được SQLite chỉ-đọc ⇒ sổ lệnh trống (KHÔNG bịa dòng nào)".to_string()
        })),
        Some(snapshot) => {
            // Cùng luật khử trùng với oracle TS: số của một chu kỳ đã có trong `trades` thì KHÔNG dựng
            // thêm hàng từ `cycles`/`txs` (sổ lệnh không được hiện hai lần cùng một lệnh).
            let cycles_with_trades: Vec<&str> = snapshot
                .trades
                .iter()
                .filter_map(|t| t.cycle_id.as_deref())
                .collect();
            let hashes_with_trades: Vec<&str> = snapshot
                .trades
                .iter()
                .filter_map(|t| t.tx_hash.as_deref())
                .collect();

            // (1) VẾ ĐÃ KHỚP — nguồn duy nhất có số tiền.
            for trade in &snapshot.trades {
                if !in_range(trade.at_ms) {
                    continue;
                }
                let intent = trade
                    .intent_id
                    .as_ref()
                    .and_then(|id| snapshot.intents.iter().find(|i| &i.intent_id == id));
                let cycle = trade
                    .cycle_id
                    .as_ref()
                    .and_then(|id| snapshot.cycles.iter().find(|c| &c.cycle_id == id));
                let tx = trade
                    .tx_hash
                    .as_ref()
                    .and_then(|hash| snapshot.txs.iter().find(|t| &t.tx_hash == hash));
                rows.push((trade.at_ms, trade_row_json(trade, intent, cycle, tx)));
            }

            // (2) Tx ĐÃ PHÁT chưa có vế nào trong `trades` (approve §59-§60, hoặc DB chưa ghi trades).
            for tx in &snapshot.txs {
                if !in_range(tx.created_ms) {
                    continue;
                }
                if hashes_with_trades.iter().any(|hash| *hash == tx.tx_hash) {
                    continue;
                }
                let intent = tx
                    .intent_id
                    .as_ref()
                    .and_then(|id| snapshot.intents.iter().find(|i| &i.intent_id == id));
                rows.push((tx.created_ms, tx_row_json(state, tx, intent)));
            }

            // (3) Chu kỳ CHƯA có vế nào trong `trades` — giữ nguyên hành vi cũ (6 cột tiền để trống).
            for cycle in &snapshot.cycles {
                if cycles_with_trades.iter().any(|id| *id == cycle.cycle_id) {
                    continue;
                }
                if let Some(opened) = cycle.opened_ms {
                    if in_range(opened) {
                        // Vế MỞ: nếu chu kỳ đã đóng thì DB vẫn để state = 'OPEN' ⇒ hiện nhãn CLOSED.
                        let label = if cycle.closed_ms.is_none() {
                            cycle.state.clone()
                        } else {
                            CLOSED_LABEL.to_string()
                        };
                        rows.push((
                            opened,
                            cycle_row_json(
                                cycle,
                                opened,
                                "BUY",
                                &label,
                                "SQLite cycles (opened_ms + state)",
                            ),
                        ));
                    }
                }
                if let Some(closed) = cycle.closed_ms {
                    if in_range(closed) {
                        rows.push((
                            closed,
                            cycle_row_json(
                                cycle,
                                closed,
                                "EXIT",
                                &cycle.state,
                                "SQLite cycles (closed_ms + state)",
                            ),
                        ));
                    }
                }
            }
            if let Some(trades_note) = snapshot.trades_note.clone() {
                notes.push(trades_note);
            }
            if snapshot.cycles.is_empty() && snapshot.txs.is_empty() && snapshot.trades.is_empty() {
                notes.push("sổ lệnh: DB đọc được nhưng CHƯA có chu kỳ/tx/vế khớp nào trong DB ⇒ bảng trống (không phải lỗi)".to_string());
            }
            if snapshot.trades.is_empty() && snapshot.trades_note.is_none() {
                notes.push(
                    "bảng `trades` (§4) đọc được nhưng TRỐNG ⇒ chưa có vế nào khớp (bot chưa vào/không thoát lệnh nào) ⇒ 6 cột tiền để trống, KHÔNG bịa".to_string(),
                );
            }
        }
    }

    rows.sort_by_key(|row| std::cmp::Reverse(row.0));
    let rows: Vec<Value> = rows.into_iter().map(|(_, row)| row).collect();
    let exits = rows
        .iter()
        .filter(|r| r["kind"].as_str() == Some("EXIT"))
        .count();
    let txs = rows.iter().filter(|r| !r["txHash"].is_null()).count();
    let limited: Vec<Value> = rows.into_iter().take(limit).collect();

    // Tổng PnL: CHỈ từ báo cáo lượt chạy gần nhất, và chỉ khi lượt đó nằm TRONG cửa sổ đang lọc.
    let finished_at = report
        .as_ref()
        .and_then(|r| r.finished_at_ms.or(r.started_at_ms));
    let in_window = finished_at.is_some_and(in_range);
    let pnl_usd = match (in_window, report.as_ref()) {
        (true, Some(report)) => match (report.initial_equity_usd, report.final_equity_usd) {
            (Some(initial), Some(final_equity)) => Some(final_equity - initial),
            _ => None,
        },
        _ => None,
    };
    if pnl_usd.is_none() {
        notes.push(
            match report {
                None => "PnL: chưa có báo cáo lượt chạy (paper-summary.json) ⇒ để trống, không hiện 0",
                Some(_) => "PnL: báo cáo gần nhất nằm NGOÀI cửa sổ đang lọc ⇒ để trống (không gán PnL của lượt cũ cho khoảng này)",
            }
            .to_string(),
        );
    }

    let default_explorer = if state.runtime_v3.blocking_read().network_enum().is_solana() {
        SOLSCAN_TX_BASE
    } else {
        ARBISCAN_TX_BASE
    };

    json!({
        "generatedAtMs": now_ms,
        "range": range,
        "rangeFromMs": from_ms,
        "rangeToMs": to_ms,
        "source": "SQLite chỉ-đọc: `trades` (§4 — 6 cột tiền + PnL từng dòng) + txs + cycles + intents; PnL tổng từ DATA_DIR/paper-summary.json",
        "note": db_read.note,
        "explorer": default_explorer,
        "count": limited.len(),
        "rows": limited,
        "totals": {
            "pnlUsd": pnl_usd,
            "pnlSource": "paper-summary.json (finalEquityUsd − initialEquityUsd của lượt chạy gần nhất TRONG cửa sổ)",
            "cycles": snapshot.map(|_| exits),
            "txs": snapshot.map(|_| txs),
            "pending": snapshot.map(|s| s.pending_tx_count),
        },
        "notes": notes,
    })
}

/// Dựng `/api/decisions` — mã §108 gần nhất của lượt chạy trong báo cáo (cũ ⇒ mới).
pub fn build_decisions(state: &AppState, limit: usize) -> Value {
    let read = store::read_report(&state.report_path());
    let latest = latest_decisions(read.report.as_ref(), limit);
    json!({
        "source": "DATA_DIR/paper-summary.json (lượt chạy gần nhất)",
        "note": read.note,
        "counts": read.report.as_ref().map(|r| r.decisions.clone()).unwrap_or_default(),
        "latest": latest,
        "cyclesRun": read.report.as_ref().and_then(|r| r.cycles_run),
        "stoppedBy": read.report.as_ref().and_then(|r| r.stopped_by.clone()),
        "runId": read.report.as_ref().and_then(|r| r.run_id.clone()),
    })
}

/// `limit` quyết định §108 gần nhất (báo cáo đã theo thứ tự chu kỳ ⇒ lấy phần ĐUÔI).
fn latest_decisions(report: Option<&Report>, limit: usize) -> Vec<Value> {
    let Some(report) = report else {
        return Vec::new();
    };
    if report.cycles.is_empty() {
        return Vec::new();
    }
    let start = report.cycles.len().saturating_sub(limit.max(1));
    report.cycles[start..]
        .iter()
        .map(|cycle| {
            json!({
                "atMs": cycle.at_ms.or(report.finished_at_ms).unwrap_or(0),
                "cycleId": cycle.cycle_id.clone().unwrap_or_default(),
                "reason": cycle.reason,
                "intentType": cycle.intent_type,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::test_state;

    #[test]
    fn cua_so_loc_today_7d_all() {
        let now = 1_700_000_000_000_i64;
        assert_eq!(range_window("all", now), (None, None));
        let (from_7d, to_7d) = range_window("7d", now);
        assert_eq!(to_7d, Some(now));
        assert_eq!(from_7d, Some(now - 7 * 24 * 3_600_000));
        let (from_today, _) = range_window("today", now);
        let start = from_today.unwrap();
        assert!(
            start <= now && now - start < 24 * 3_600_000,
            "today phải là 00:00 giờ địa phương"
        );
        assert_eq!(start % 3_600_000, 0, "mốc today phải tròn giờ");
    }

    #[test]
    fn loai_lenh_theo_ma_108() {
        assert_eq!(kind_of_intent_type("ENTRY"), "BUY");
        assert_eq!(kind_of_intent_type("TARGET_EXIT"), "EXIT");
        assert_eq!(kind_of_intent_type("TRAIL_EXIT"), "EXIT");
        assert_eq!(kind_of_intent_type("PROTECTIVE_EXIT"), "EXIT");
        assert_eq!(kind_of_intent_type(""), "UNKNOWN");
        // Loại lạ ⇒ hiện ĐÚNG mã, không nuốt thành "UNKNOWN" (mã lạ là thông tin).
        assert_eq!(kind_of_intent_type("RECOVERY"), "RECOVERY");
    }

    #[test]
    fn hash_rut_gon_giu_hai_dau() {
        let hash = "0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef";
        let short = short_hash(hash);
        assert!(short.starts_with("0x123456"), "{short}");
        assert!(short.ends_with("abcdef"), "{short}");
        assert!(short.contains('…'));
        assert_eq!(short_hash("0xabc"), "0xabc", "hash ngắn thì giữ nguyên");
    }

    #[test]
    fn quyet_dinh_lay_phan_duoi_cua_bao_cao() {
        let mut report = Report {
            mode: "PAPER".to_string(),
            finished_at_ms: Some(999),
            ..Default::default()
        };
        for index in 0..5 {
            report.cycles.push(crate::store::ReportCycle {
                at_ms: Some(index as i64),
                cycle_id: Some(format!("c{index}")),
                reason: format!("R{index}"),
                intent_type: None,
            });
        }
        let latest = latest_decisions(Some(&report), 2);
        assert_eq!(latest.len(), 2);
        assert_eq!(latest[0]["cycleId"].as_str(), Some("c3"));
        assert_eq!(latest[1]["reason"].as_str(), Some("R4"));
        // Thiếu `atMs` ⇒ dùng mốc kết thúc của lượt chạy (đúng oracle).
        let mut no_at = report.clone();
        no_at.cycles[4].at_ms = None;
        assert_eq!(
            latest_decisions(Some(&no_at), 1)[0]["atMs"].as_i64(),
            Some(999)
        );
        assert!(latest_decisions(None, 5).is_empty());
    }

    /// Đọc DB + báo cáo THẬT của dự án (chỉ đọc) — sổ lệnh phải dựng được và KHÔNG bịa cột tiền.
    #[test]
    fn so_lenh_doc_that_tu_db_cua_du_an() {
        let mut state = test_state();
        state.base_dir = std::sync::Arc::new(std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../argx"
        )));
        let payload = build_ledger(&state, "all", 50);
        assert_eq!(payload["range"].as_str(), Some("all"));
        assert!(payload["generatedAtMs"].as_i64().is_some());
        assert_eq!(payload["explorer"].as_str(), Some(ARBISCAN_TX_BASE));
        let rows = payload["rows"].as_array().expect("rows phải là mảng");
        assert!(
            payload["count"].as_u64().unwrap() as usize <= 50,
            "count không được vượt limit"
        );
        for row in rows {
            // Không có cột tiền nào được bịa: mọi cột tiền phải null + nằm trong `missing`.
            for column in LEDGER_MISSING_MONEY_COLUMNS {
                if !row[column].is_null() {
                    panic!(
                        "cột tiền `{column}` phải null khi hàng không có bản ghi `trades`: {row}"
                    );
                }
                assert!(
                    row["missing"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|m| m.as_str() == Some(column)),
                    "cột trống phải được khai trong `missing`: {row}"
                );
            }
            assert!(
                row[LEDGER_PNL_COLUMN].is_null(),
                "PnL từng dòng phải null khi không có bản ghi `trades`: {row}"
            );
            assert!(row["stateSource"].as_str().unwrap().len() > 5);
        }
        // Thứ tự: mới nhất trên cùng.
        let times: Vec<i64> = rows.iter().filter_map(|r| r["atMs"].as_i64()).collect();
        let mut sorted = times.clone();
        sorted.sort_by(|a, b| b.cmp(a));
        assert_eq!(times, sorted, "rows phải xếp mới-nhất-trên-cùng");
    }

    /// Báo cáo thật nằm ngoài cửa sổ `today` ⇒ PnL phải để TRỐNG (không gán PnL lượt cũ cho hôm nay).
    #[test]
    fn pnl_ngoai_cua_so_thi_de_trong() {
        let mut state = test_state();
        state.base_dir = std::sync::Arc::new(std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../argx"
        )));
        let payload = build_ledger(&state, "today", 10);
        if state.env_str("DATA_DIR").is_some() {
            // Báo cáo thật có `finishedAtMs` của lượt chạy cũ ⇒ ngoài cửa sổ hôm nay.
            assert!(
                payload["totals"]["pnlUsd"].is_null(),
                "PnL ngoài cửa sổ phải null: {}",
                payload["totals"]
            );
            assert!(payload["notes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|n| n.as_str().unwrap_or_default().contains("PnL")));
        }
    }

    #[test]
    fn db_khong_ton_tai_thi_so_lenh_trong_kem_ly_do() {
        let mut state = test_state();
        state.base_dir = std::sync::Arc::new(std::path::PathBuf::from("khong-co-thu-muc-nay"));
        let payload = build_ledger(&state, "all", 10);
        assert_eq!(payload["count"].as_u64(), Some(0));
        assert!(
            payload["totals"]["cycles"].is_null(),
            "không đọc được DB ⇒ totals = null, KHÔNG 0"
        );
        assert!(payload["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n.as_str().unwrap_or_default().contains("db")));
    }

    /// Thư mục tạm có `<dir>/data/argx.db` dựng bằng SQL THẬT (đúng schema dashboard đọc) — `trades_sql`
    /// rỗng nghĩa là DB **schema cũ** (chưa có bảng `trades`).
    fn thu_muc_db(tag: &str, trades_sql: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("argx-p9-4t-trades-{tag}-{}", std::process::id()));
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let path = data.join("argx.db");
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(&format!(
            "CREATE TABLE intents (intent_id TEXT PRIMARY KEY, created_ms INTEGER NOT NULL, \
             intent_type TEXT NOT NULL, state TEXT NOT NULL);
             CREATE TABLE cycles (cycle_id TEXT PRIMARY KEY, symbol TEXT NOT NULL, \
             opened_ms INTEGER, closed_ms INTEGER, state TEXT NOT NULL);
             CREATE TABLE txs (tx_hash TEXT PRIMARY KEY, intent_id TEXT, nonce INTEGER, \
             state TEXT NOT NULL, created_ms INTEGER NOT NULL);
             INSERT INTO intents VALUES ('int1', 1000, 'TARGET_EXIT', 'TARGET_HIT');
             INSERT INTO cycles VALUES ('cyc1','WETH/USDT0', 1000, 2000, 'CLOSED');\
             {trades_sql}"
        ))
        .unwrap();
        drop(conn);
        dir
    }

    fn xoa_thu_muc_db(dir: &std::path::Path) {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(dir.join(format!("data/argx.db{suffix}")));
        }
        let _ = std::fs::remove_dir(dir.join("data"));
        let _ = std::fs::remove_dir(dir);
    }

    /// SQL của bảng `trades` THẬT với một vòng lệnh đã đóng (BUY + EXIT) — dùng chung cho nhiều test.
    const TRADES_DAY_DU: &str = "\
         CREATE TABLE trades (trade_id TEXT PRIMARY KEY, cycle_id TEXT, intent_id TEXT, \
         tx_hash TEXT, side TEXT NOT NULL, at_ms INTEGER NOT NULL, amount_in TEXT, amount_out TEXT, \
         amount_in_symbol TEXT, amount_out_symbol TEXT, fill_price_usd REAL, value_usd REAL, \
         pool_fee_bps REAL, gas_usd REAL, realized_pnl_usd REAL, mode TEXT NOT NULL, note TEXT);
         INSERT INTO trades VALUES ('cyc1-BUY','cyc1','int1',NULL,'BUY',1001,'3000000',\
         '1204000000000000','USDT0','WETH',2489.53125,3.0,7.5,0.0021,-0.0125,'PAPER',\
         'PAPER §134: khớp trên SỔ ẢO.');
         INSERT INTO trades VALUES ('cyc1-EXIT','cyc1','int1',NULL,'EXIT',2001,'1204000000000000',\
         '2986000','WETH','USDT0',2482.5,2.985,9.0,0.0018,-0.0125,'PAPER',\
         'PAPER §134: khớp trên SỔ ẢO.');";

    /// RĂNG (§4): có bản ghi `trades` ⇒ 6 cột tiền + PnL từng dòng là SỐ THẬT khớp DB, `missing`
    /// KHÔNG còn tên các trường đó, và chu kỳ KHÔNG bị dựng thêm hàng trùng từ `cycles`.
    #[test]
    fn hang_trades_do_so_that_vao_6_cot_tien_va_pnl_tung_dong() {
        let dir = thu_muc_db("day-du", TRADES_DAY_DU);
        let mut state = test_state();
        state.base_dir = std::sync::Arc::new(dir.clone());
        let payload = build_ledger(&state, "all", 50);
        let rows = payload["rows"].as_array().unwrap();

        assert_eq!(
            rows.len(),
            2,
            "chỉ 2 VẾ của chu kỳ, KHÔNG dựng thêm hàng từ cycles: {payload}"
        );
        // Mới nhất trên cùng ⇒ EXIT (2001) trước BUY (1001).
        let exit = &rows[0];
        assert_eq!(exit["kind"].as_str(), Some("EXIT"));
        assert_eq!(exit["cycleId"].as_str(), Some("cyc1"));
        assert_eq!(exit["symbol"].as_str(), Some("WETH/USDT0"));
        assert_eq!(exit["intentType"].as_str(), Some("TARGET_EXIT"));
        assert_eq!(exit["code"].as_str(), Some("TARGET_HIT"));
        assert_eq!(exit["amountIn"].as_str(), Some("1204000000000000 WETH"));
        assert_eq!(exit["amountOut"].as_str(), Some("2986000 USDT0"));
        assert_eq!(exit["fillPrice"].as_str(), Some("2482.500000"));
        assert_eq!(exit["valueUsd"].as_f64(), Some(2.985));
        assert_eq!(exit["poolFeeBps"].as_f64(), Some(9.0));
        assert_eq!(exit["gasUsd"].as_f64(), Some(0.0018));
        assert_eq!(exit["realizedPnlUsd"].as_f64(), Some(-0.0125));
        assert_eq!(
            exit["missing"].as_array().unwrap(),
            &vec![json!("txHash")],
            "PAPER không phát tx ⇒ CHỈ txHash thiếu: {exit}"
        );

        let buy = &rows[1];
        assert_eq!(buy["kind"].as_str(), Some("BUY"));
        assert_eq!(buy["amountIn"].as_str(), Some("3000000 USDT0"));
        assert_eq!(buy["amountOut"].as_str(), Some("1204000000000000 WETH"));
        assert_eq!(buy["fillPrice"].as_str(), Some("2489.531250"));
        assert_eq!(buy["valueUsd"].as_f64(), Some(3.0));
        assert_eq!(buy["poolFeeBps"].as_f64(), Some(7.5));
        assert_eq!(buy["gasUsd"].as_f64(), Some(0.0021));
        assert_eq!(buy["realizedPnlUsd"].as_f64(), Some(-0.0125));
        // PAPER: không có tx hash ⇒ trạng thái là nhãn KHỚP CỦA SỔ ẢO, nguồn nói rõ không phải chain.
        assert_eq!(buy["state"].as_str(), Some("FILLED"));
        assert_eq!(exit["state"].as_str(), Some("FILLED"));
        assert!(buy["stateSource"].as_str().unwrap().contains("sổ ảo"));
        assert!(buy["note"].as_str().unwrap().contains("trades"));
        // Không có note nào nói DB thiếu bảng.
        assert!(!payload["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n.as_str().unwrap_or_default().contains("trades_unreadable")));

        xoa_thu_muc_db(&dir);
    }

    /// Mặt TRÁI của cùng luật: bảng có mà TRỐNG (bot chưa khớp vế nào) ⇒ vẫn `null` + `missing`,
    /// và `notes` nói rõ "TRỐNG" chứ không im lặng hay hiện `0`.
    #[test]
    fn bang_trades_rong_thi_van_null_kem_missing() {
        // Bảng `trades` ĐÚNG schema §4 nhưng KHÔNG có hàng nào (bot chưa khớp vế nào).
        let dir = thu_muc_db(
            "rong",
            "CREATE TABLE trades (trade_id TEXT PRIMARY KEY, cycle_id TEXT, intent_id TEXT, \
             tx_hash TEXT, side TEXT NOT NULL, at_ms INTEGER NOT NULL, amount_in TEXT, amount_out TEXT, \
             amount_in_symbol TEXT, amount_out_symbol TEXT, fill_price_usd REAL, value_usd REAL, \
             pool_fee_bps REAL, gas_usd REAL, realized_pnl_usd REAL, mode TEXT NOT NULL, note TEXT);",
        );
        let mut state = test_state();
        state.base_dir = std::sync::Arc::new(dir.clone());
        let payload = build_ledger(&state, "all", 50);
        assert_eq!(
            payload["count"].as_u64(),
            Some(2),
            "vẫn thấy 2 vế của chu kỳ từ cycles"
        );
        for row in payload["rows"].as_array().unwrap() {
            for column in LEDGER_MISSING_MONEY_COLUMNS {
                assert!(row[column].is_null(), "{column} phải null: {row}");
                assert!(row["missing"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|m| m.as_str() == Some(column)));
            }
            assert!(row[LEDGER_PNL_COLUMN].is_null());
        }
        assert!(payload["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n.as_str().unwrap_or_default().contains("TRỐNG")));

        xoa_thu_muc_db(&dir);
    }

    /// DB **schema cũ** (chưa có bảng `trades`): sổ lệnh VẪN dựng được từ `cycles`/`txs` và `notes`
    /// nói rõ vì sao vắng số tiền (KHÔNG 500, KHÔNG im lặng).
    #[test]
    fn db_cu_chua_co_bang_trades_thi_van_dung_so_lenh_kem_ly_do() {
        let dir = thu_muc_db("schema-cu", "");
        let mut state = test_state();
        state.base_dir = std::sync::Arc::new(dir.clone());
        let payload = build_ledger(&state, "all", 50);
        assert_eq!(payload["count"].as_u64(), Some(2));
        assert!(payload["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n.as_str().unwrap_or_default().contains("trades_unreadable")));
        for row in payload["rows"].as_array().unwrap() {
            assert!(row["valueUsd"].is_null());
            assert!(row["missing"]
                .as_array()
                .unwrap()
                .iter()
                .any(|m| m.as_str() == Some("valueUsd")));
        }

        xoa_thu_muc_db(&dir);
    }

    /// `/api/trades` phải KÈM số tiền của từng chu kỳ (lồng `fills`) — và nói RÕ khi chu kỳ chưa có vế nào
    /// trong bảng `trades` (§4) thay vì hiện `0`/bịa số.
    #[test]
    fn api_trades_kem_so_tien_tung_ve_va_noi_ro_khi_chua_co() {
        let dir = thu_muc_db("api-trades", TRADES_DAY_DU);
        let mut state = test_state();
        state.base_dir = std::sync::Arc::new(dir.clone());
        let snapshot = store::read_db_snapshot(&state.db_path(), 50)
            .snapshot
            .expect("DB hợp lệ");
        // Chu kỳ cyc1 CÓ vế trong trades; cyc2 KHÔNG có (để kiểm cả hai mặt của cùng luật).
        let mut with_second = snapshot.clone();
        with_second.cycles.push(store::CycleRow {
            cycle_id: "cyc2".to_string(),
            symbol: "WETH/USDT0".to_string(),
            opened_ms: Some(3_000),
            closed_ms: Some(4_000),
            state: "CLOSED".to_string(),
        });

        let co = trade_json(&with_second.cycles[0], &with_second);
        assert_eq!(co["cycleId"].as_str(), Some("cyc1"));
        assert_eq!(co["heldMs"].as_i64(), Some(1_000));
        assert_eq!(co["realizedPnlUsd"].as_f64(), Some(-0.0125));
        assert_eq!(
            co["fillsSource"].as_str(),
            Some("SQLite `trades` (§4) lọc theo cycle_id")
        );
        let fills = co["fills"].as_array().expect("fills phải là mảng");
        assert_eq!(fills.len(), 2);
        assert_eq!(fills[0]["side"].as_str(), Some("BUY"));
        assert_eq!(fills[0]["amountIn"].as_str(), Some("3000000 USDT0"));
        assert_eq!(fills[0]["fillPrice"].as_str(), Some("2489.531250"));
        assert_eq!(fills[0]["valueUsd"].as_f64(), Some(3.0));
        assert_eq!(
            fills[0]["realizedPnlUsd"].as_f64(),
            Some(-0.0125),
            "PnL ròng ghi trên CẢ HAI vế"
        );
        assert_eq!(fills[1]["side"].as_str(), Some("EXIT"));

        let khong = trade_json(&with_second.cycles[1], &with_second);
        assert_eq!(khong["cycleId"].as_str(), Some("cyc2"));
        assert!(
            khong["realizedPnlUsd"].is_null(),
            "chu kỳ chưa khớp ⇒ null, KHÔNG 0"
        );
        assert!(khong["fillsSource"].is_null());
        assert_eq!(khong["fills"].as_array().map(|f| f.len()), Some(0));
        assert!(khong["note"].as_str().unwrap().contains("KHÔNG"));

        xoa_thu_muc_db(&dir);
    }

    /// Thư mục tạm có `<dir>/data/paper-summary.json` (đúng `DATA_DIR=./data` của `.env` test).
    fn thu_muc_bao_cao(tag: &str, body: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("argx-p9-4f-alerts-{tag}-{}", std::process::id()));
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("paper-summary.json"), body).unwrap();
        dir
    }

    fn xoa_thu_muc_tam(dir: &std::path::Path) {
        let _ = std::fs::remove_file(dir.join("data/paper-summary.json"));
        let _ = std::fs::remove_dir(dir.join("data"));
        let _ = std::fs::remove_dir(dir);
    }

    /// RĂNG (P9-4F): `/api/alerts` khi KHÔNG có báo cáo ⇒ `total`/`codes` = **`null`** + `note` nói rõ.
    /// Trước bản vá chỗ này trả `0` và `{}` ⇒ đối chiếu chéo với `/api/status` (cũng `0`) "khớp" vô nghĩa
    /// đúng lúc phải nói "chưa đọc được". Sửa ngược về `.unwrap_or(0)`/`.unwrap_or_default()` ⇒ test ĐỎ.
    #[test]
    fn alerts_thieu_bao_cao_thi_total_va_codes_null_kem_note() {
        let mut state = test_state();
        state.base_dir = std::sync::Arc::new(std::path::PathBuf::from("khong-co-thu-muc-nay"));
        let payload = build_alerts(&state);
        assert!(
            payload["total"].is_null(),
            "total phải null (KHÔNG 0), được {}",
            payload["total"]
        );
        assert!(
            payload["codes"].is_null(),
            "codes phải null (KHÔNG {{}}), được {}",
            payload["codes"]
        );
        let note = payload["note"].as_str().unwrap_or_default();
        assert!(
            note.contains("report_unreadable"),
            "note phải nêu lý do đọc hỏng: {note}"
        );
        assert!(
            note.contains("null"),
            "note phải nói rõ hai trường để trống: {note}"
        );
        assert!(payload["atMs"].is_null() && payload["runId"].is_null());
    }

    /// Mặt kia của cùng luật: báo cáo ĐỌC ĐƯỢC ⇒ trả SỐ THẬT — `0` + bảng mã rỗng khi báo cáo NÓI 0
    /// (sự thật) và vẫn là `null` khi báo cáo thiếu hẳn trường `alerts` (chưa có nguồn cho con số đó).
    #[test]
    fn alerts_co_bao_cao_thi_tra_so_that_va_null_khi_thieu_truong() {
        let co = thu_muc_bao_cao(
            "co",
            r#"{ "mode": "PAPER", "runId": "r9", "finishedAtMs": 111, "alerts": 3, "alertCodes": { "ALERT_X": 2 } }"#,
        );
        let mut state = test_state();
        state.base_dir = std::sync::Arc::new(co.clone());
        let payload = build_alerts(&state);
        assert_eq!(payload["total"].as_i64(), Some(3));
        assert_eq!(payload["codes"]["ALERT_X"].as_i64(), Some(2));
        assert_eq!(payload["runId"].as_str(), Some("r9"));
        assert_eq!(payload["atMs"].as_i64(), Some(111));
        assert!(
            payload["note"].is_null(),
            "đọc được báo cáo ⇒ không có note lý do, được {}",
            payload["note"]
        );

        // `0` là SỐ THẬT khi báo cáo nói 0 — khác hẳn "chưa đọc được".
        let zero = thu_muc_bao_cao("zero", r#"{ "mode": "PAPER", "alerts": 0 }"#);
        state.base_dir = std::sync::Arc::new(zero.clone());
        let payload = build_alerts(&state);
        assert_eq!(payload["total"].as_i64(), Some(0));
        assert_eq!(payload["codes"].as_object().map(|m| m.len()), Some(0));
        assert!(payload["note"].is_null());

        // Báo cáo CÓ nhưng thiếu trường `alerts` ⇒ `total` = null + note (không bịa 0).
        let thieu = thu_muc_bao_cao("thieu-truong", r#"{ "mode": "PAPER", "runId": "r10" }"#);
        state.base_dir = std::sync::Arc::new(thieu.clone());
        let payload = build_alerts(&state);
        assert!(payload["total"].is_null(), "{}", payload["total"]);
        assert!(payload["note"]
            .as_str()
            .unwrap_or_default()
            .contains("alerts"));

        for dir in [&co, &zero, &thieu] {
            xoa_thu_muc_tam(dir);
        }
    }

    #[test]
    fn solana_signature_generates_solscan_explorer_url() {
        let sol_sig = engine::chain::solana::encode_base58(&[11u8; 64]);
        let arb_hash = format!("0x{}", "ab".repeat(32));
        assert_eq!(explorer_tx_base_for_hash(&sol_sig), SOLSCAN_TX_BASE);
        assert_eq!(explorer_tx_base_for_hash(&arb_hash), ARBISCAN_TX_BASE);
    }
}
