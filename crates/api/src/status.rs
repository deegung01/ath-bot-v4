//! `/health` + `/api/status` — mọi chỉ báo §166 phải có mặt, kể cả khi giá trị là `null`.
//!
//! Mirror hàm thuần `buildStatus` của oracle (`argx/src/dashboard/status.ts`) và port phần đọc của
//! `sources.ts` (ví read-only + allowance + gas + feed 2 nguồn).
//!
//! Luật tự đặt (giữ nguyên từ P8): **nguồn không đọc được ⇒ `null` + một dòng `notes` giải thích**,
//! KHÔNG bịa `0`/`true` (bài học B10). Ba ngoại lệ có nhãn chữ thay vì `null` (đúng oracle):
//! `riskState`/`circuitBreaker`/`approvalState` = `UNKNOWN` khi chưa có nguồn, vì UI cần một chuỗi.

use std::path::PathBuf;
use std::str::FromStr;

use axum::{
    extract::{Query, State},
    http::HeaderMap,
    response::Response,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::app::{bad_gateway, ok_json, require_token, AppState};
use crate::feeds::normalize_trading_pair;
use crate::host::{self, HostInputs};
use crate::market::{self, u256_to_f64, u256_to_u128};
use crate::store;

/// Nhãn khi CHƯA có nguồn cho `RISK_STATE`/`CIRCUIT_BREAKER`/`APPROVAL_STATE` (§166).
pub const UNKNOWN_LABEL: &str = "UNKNOWN";
/// §166 (E1): tuyến local v3 = pool CLASSIC — giá trị HIỂN THỊ là `CLASSIC`.
pub const ROUTING_CLASSIC_LABEL: &str = "CLASSIC";
/// Nhãn `CIRCUIT_BREAKER` khi **đã có dữ liệu** và cổng phục hồi đang mở — ĐÚNG chữ của oracle
/// (`argx/src/cli/paper.ts:1053`: `recovery.breaker.active ? recovery.breaker.code : 'idle'`).
pub const BREAKER_IDLE_LABEL: &str = "idle";

/// Bốn trường CÔNG TẮC DỪNG của `/api/status` (§166 + §L12) — trạng thái TỨC THỜI, đo lại mỗi lượt đọc.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KillSwitchFields {
    /// `KILL_SWITCH` của `.env` (đã parse STRICT ở `engine::config`).
    pub kill_switch: bool,
    /// [`engine::kill_switch::KillSwitch::halted`] — DÒ LIVE (`env_on || file HALT hiện diện`).
    pub halted: bool,
    /// Đường dẫn file HALT đã giải theo thư mục `.env` (`HALT_FILE`).
    pub halt_file: String,
    /// File HALT có mặt NGAY LÚC ĐỌC không.
    pub halt_file_present: bool,
}

impl KillSwitchFields {
    /// Đọc công tắc của tiến trình này (cùng `AppState::kill_switch` mà `crate::halt` dùng khi ghi/xoá
    /// ⇒ đường ĐỌC và đường GHI không thể lệch nhau).
    pub fn read(state: &AppState) -> Self {
        let switch = state.kill_switch();
        KillSwitchFields {
            kill_switch: switch.env_on,
            halted: switch.halted(),
            halt_file: switch.halt_file.clone(),
            halt_file_present: std::path::Path::new(&switch.halt_file).exists(),
        }
    }

    /// Ghi bốn trường vào payload. **Ghi ĐÈ** (không chỉ thêm) — nhờ vậy cùng một hàm dùng được cho cả
    /// payload vừa dựng lẫn payload đã cache (xem `serve_cached_live`).
    pub fn apply(&self, payload: &mut Value) {
        if let Some(object) = payload.as_object_mut() {
            object.insert("killSwitch".to_string(), Value::Bool(self.kill_switch));
            object.insert("halted".to_string(), Value::Bool(self.halted));
            object.insert(
                "haltFile".to_string(),
                Value::String(self.halt_file.clone()),
            );
            object.insert(
                "haltFilePresent".to_string(),
                Value::Bool(self.halt_file_present),
            );
        }
    }
}

/// `CIRCUIT_BREAKER` (§166) suy từ **cổng phục hồi ĐÃ BỀN** trong SQLite (hàng `RECOVERY_GATE`).
///
/// Vì sao không phải `UNKNOWN` khi có dữ liệu: breaker lớp này trong oracle CHÍNH LÀ breaker do phục hồi
/// bật (`paper.ts:1053` đọc `recovery.breaker`) — trạng thái đó ĐÃ nằm trong cột `allowEntry`/
/// `allowExits`/`blockCode` của hàng `RECOVERY_GATE` mà runner ghi. Trả `UNKNOWN` khi hàng đó tồn tại là
/// bịa ra sự mù mờ không có thật.
///
/// `UNKNOWN` chỉ còn đúng một nghĩa: **chưa có nguồn** (chưa từng ghi hàng `RECOVERY_GATE`, hoặc không
/// đọc được SQLite) — kèm một dòng `notes` nói rõ lý do (không có nhánh im lặng).
///
/// Mã trả về khi cổng đóng là mã mà **chính cổng sẽ trả** khi từ chối intent (`block_code_for`, §108 —
/// `UNKNOWN_TX_STATE`) chứ không phải một chuỗi mới: log của dashboard và log từ chối của runner phải
/// tra được bằng CÙNG một mã. Điều này cũng đúng khi đối soát chưa sạch dù trạng thái tx đã rõ — lúc đó
/// vẫn KHÔNG được báo `idle`, vì `idle` là lời khẳng định "được phép mở rủi ro mới".
pub fn circuit_breaker_label(recovery: &store::RecoveryGateRead) -> String {
    let Some(gate) = recovery.gate.as_ref() else {
        return UNKNOWN_LABEL.to_string();
    };
    // `block_code_for`: `None` = loại intent đó được phép. Đóng ở ENTRY **hoặc** ở THOÁT ⇒ breaker đang
    // bật (đúng nghĩa "cổng chặn giao dịch"); mở cả hai ⇒ `idle` như oracle.
    let blocked = gate
        .block_code_for(engine::gates::IntentType::Entry)
        .or_else(|| gate.block_code_for(engine::gates::IntentType::ProtectiveExit));
    match blocked {
        Some(code) => code,
        None => BREAKER_IDLE_LABEL.to_string(),
    }
}

/// `/health` — **MIỄN token** (launcher/dashboard dò "API còn sống"); không chứa thông tin nhạy cảm.
pub async fn health_handler(State(state): State<AppState>) -> Response {
    let strategy_version = state
        .runtime_v3
        .read()
        .await
        .normalized_strategy_version();
    ok_json(json!({
        "ok": true,
        "local": true,
        "version": env!("CARGO_PKG_VERSION"),
        "strategyVersion": strategy_version,
        "uptimeMs": state.uptime_ms(),
    }))
}

#[derive(Debug, Default, Deserialize)]
pub struct StatusQuery {
    pub network: Option<String>,
    pub pair: Option<String>,
}

/// `/api/status` — đòi token. Payload được CACHE (`DASHBOARD_CACHE_TTL_MS`, mặc định 2,5 s).
/// Hỗ trợ override `?network=&pair=` từ UI switcher mà không bắt đổi `.env`.
pub async fn status_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<StatusQuery>,
) -> Response {
    if let Some(deny) = require_token(&state, &headers) {
        return deny;
    }
    let rt = state.runtime_v3.read().await.clone();
    let net_override = q
        .network
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|raw| engine::config::Network::parse(Some(raw), None));
    let pair_override = q
        .pair
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|raw| normalize_trading_pair(raw).0.to_string());
    let eff_net = net_override.unwrap_or_else(|| rt.network_enum());
    let eff_pair = pair_override
        .clone()
        .unwrap_or_else(|| rt.trading_pair.clone());
    let cache_key = format!(
        "status:{}:{}:{}",
        eff_net.as_str(),
        eff_pair,
        rt.normalized_strategy_version()
    );

    let state_for_live = state.clone();
    crate::app::serve_cached_live(
        &state,
        &state.cache.status,
        cache_key,
        || {
            let state_for_probe = state.clone();
            async move {
                let (primary, fallback, fallback2) = tokio::join!(
                    crate::app::blocking("rpc-probe-primary", {
                        let state = state_for_probe.clone();
                        move || crate::host::probe_rpc(&state, crate::host::RpcEndpoint::Primary)
                    }),
                    crate::app::blocking("rpc-probe-fallback", {
                        let state = state_for_probe.clone();
                        move || crate::host::probe_rpc(&state, crate::host::RpcEndpoint::Fallback)
                    }),
                    crate::app::blocking("rpc-probe-fallback2", {
                        let state = state_for_probe.clone();
                        move || crate::host::probe_rpc(&state, crate::host::RpcEndpoint::Fallback2)
                    }),
                );
                let probe = crate::host::RpcProbe {
                    primary: primary.ok().flatten(),
                    fallback: fallback.ok().flatten(),
                    fallback2: fallback2.ok().flatten(),
                };
                let state_for_read = state_for_probe;
                crate::app::blocking("status", move || {
                    read_status_with_overrides(&state_for_read, probe, net_override, pair_override)
                })
                .await
                .map_err(|error| bad_gateway("status_failed", error))
            }
        },
        move |payload: &mut Value| KillSwitchFields::read(&state_for_live).apply(payload),
    )
    .await
}

#[allow(dead_code)]
pub fn read_status_with_rpc_probe(state: &AppState, rpc_probe: crate::host::RpcProbe) -> Value {
    read_status_with_overrides(state, rpc_probe, None, None)
}

/// Đọc + dựng `/api/status` với kết quả probe RPC và optional `(network, pair)` override.
pub fn read_status_with_overrides(
    state: &AppState,
    rpc_probe: crate::host::RpcProbe,
    network_override: Option<engine::config::Network>,
    pair_override: Option<String>,
) -> Value {
    let now_ms = state.now_ms();
    let mut notes: Vec<String> = Vec::new();
    let rt = state.runtime_v3.blocking_read().clone();
    let active_network = network_override.unwrap_or_else(|| rt.network_enum());
    let active_pair = pair_override
        .as_deref()
        .map(|p| normalize_trading_pair(p).0.to_string())
        .unwrap_or_else(|| rt.trading_pair.clone());
    let is_solana = active_network.is_solana();

    if !is_solana {
        if let Some(note) = &state.chain_note {
            notes.push(note.clone());
        }
    } else if let Some(note) = &state.solana_note {
        notes.push(note.clone());
    }

    // ── NGUỒN ĐĨA: báo cáo lượt chạy + SQLite chỉ-đọc ───────────────────────────────────────────
    let report_read = store::read_report(&state.report_path());
    let report = report_read.report.clone();
    if let Some(note) = &report_read.note {
        notes.push(format!("report: {note}"));
    }
    let db_read = store::read_db_snapshot(&state.db_path(), 200);
    let db = db_read.snapshot.clone();
    if let Some(note) = &db_read.note {
        notes.push(format!("db: {note}"));
    }
    drop(db_read);
    // Bốn trường đọc TRỰC TIẾP từ hai nguồn trên. Luật "nguồn không đọc được ⇒ `null` + note, KHÔNG bịa
    // `0`" nằm ở ĐÚNG MỘT chỗ ([`disk_sourced`]) — xem vì sao tách riêng ở doc của hàm đó.
    let disk = disk_sourced(report.as_ref(), db.as_ref());
    notes.extend(disk.notes.iter().cloned());

    // ── CỔNG PHỤC HỒI (§88): nguồn THẬT của `circuitBreaker` ────────────────────────────────────
    // Đọc bằng ĐÚNG hàm mà runner tiêu thụ (xem `store::read_recovery_gate`) ⇒ dashboard không thể nói
    // "cổng mở" trong khi runner vẫn chặn. Ba nhánh, không nhánh nào im lặng:
    //   · đọc được hàng  ⇒ nhãn suy từ `allowEntry`/`allowExits`/`blockCode` (`idle` hoặc mã §108);
    //   · chưa có hàng   ⇒ UNKNOWN + note (chưa từng phục hồi — KHÔNG đoán `idle`);
    //   · không đọc được ⇒ UNKNOWN + note mang lý do của SQLite.
    let recovery_read = store::read_recovery_gate(&state.db_path());
    if let Some(note) = &recovery_read.note {
        notes.push(format!("breaker: {note}"));
    }
    if recovery_read.gate.is_none() && recovery_read.note.is_none() {
        notes.push(
            "breaker: SQLite chưa có hàng `RECOVERY_GATE` (§88 — vòng chạy chưa phục hồi lần nào) \
             ⇒ `circuitBreaker` = UNKNOWN, KHÔNG đoán `idle`"
                .to_string(),
        );
    }
    let circuit_breaker = circuit_breaker_label(&recovery_read);
    let strategy_version = rt.normalized_strategy_version().to_string();
    let v3_state = {
        let p = state.db_path();
        if p.exists() {
            crate::store::open_read_only(&p)
                .ok()
                .and_then(|conn| engine::db::load_v3_state(&conn).ok())
        } else {
            None
        }
    };

    // ── FEED 2 NGUỒN: giá cặp hoạt động (ETH/BTC/SOL) + tuổi/suy giảm dữ liệu ───────────────────
    let cap_bps = state.max_feed_deviation_bps(100.0);
    let feed_pair = if is_solana { "SOL-USDT" } else { "ETH-USDT" };
    let consensus = state.feeds.pair_consensus_mid(feed_pair, cap_bps, now_ms);
    for note in &consensus.notes {
        notes.push(format!("feed: {note}"));
    }
    let eth_usd = if is_solana {
        None
    } else {
        consensus.price
    };
    let sol_usd = if is_solana {
        consensus.price
    } else {
        None
    };
    let active_mid_usd = if active_pair == feed_pair {
        consensus.price
    } else {
        state.feeds.pair_consensus_mid(&active_pair, cap_bps, now_ms).price
    };
    let feed_sources: Option<Vec<&'static str>> = if consensus.sources.is_empty() {
        None
    } else {
        Some(consensus.sources.clone())
    };
    let tick_ts: Vec<i64> = consensus.ticks.iter().map(|tick| tick.ts_ms).collect();
    let feed_age_ms = tick_ts.iter().min().map(|oldest| (now_ms - *oldest).max(0));
    notes.push(
        "feed_age: `feedAgeMs` = bây giờ − dấu thời gian CŨ NHẤT trong lần đọc (OKX trả `ts` của sàn ⇒ tuổi quote thật; Kraken không trả dấu thời gian ⇒ tuổi theo thời điểm đọc). Cả 2 nguồn chết ⇒ null"
            .to_string(),
    );
    if let Some(skew_ms) = tick_ts
        .iter()
        .max()
        .filter(|ts| **ts > now_ms)
        .map(|ts| *ts - now_ms)
    {
        notes.push(format!(
            "feed_age: dấu thời gian sàn MỚI HƠN đồng hồ máy ~{} giây (đồng hồ máy chậm so với sàn) ⇒ tuổi kẹp ở 0 — không thể âm",
            skew_ms / 1000
        ));
    }
    let degraded = Some(consensus.degraded);

    // ── CHAIN: ví read-only · allowance · gas · phí L1 ──────────────────────────────────────────
    let mut rpc_last_ok_at_ms: Option<i64> = None;
    let raw_wallet = state.env_str("WALLET_ADDRESS");
    let solana_wallet_valid = if is_solana {
        raw_wallet
            .map(str::trim)
            .map(|addr| engine::chain::solana::validate_solana_address(addr).is_ok())
            .unwrap_or(false)
    } else {
        false
    };
    let wallet_address = if !is_solana {
        raw_wallet
            .and_then(|raw| engine::Address::from_str(raw.trim()).ok())
    } else {
        None
    };
    if is_solana {
        if !solana_wallet_valid {
            notes.push("wallet: .env không khai hoặc địa chỉ Solana Base58 không hợp lệ ⇒ deployableUsd/tier/gas = null".to_string());
        }
    } else if wallet_address.is_none() {
        notes.push("wallet: .env không khai/không đọc được `WALLET_ADDRESS` ⇒ deployableUsd/tier/gas = null".to_string());
    }
    let wallet = wallet_address
        .and_then(|address| engine::chain::wallet::read_wallet_state(&*state.reader, address).ok());
    if wallet.is_some() {
        rpc_last_ok_at_ms = Some(now_ms);
    } else if wallet_address.is_some() {
        notes.push(
            "wallet: không đọc được trạng thái ví trên chain ⇒ deployableUsd/tier/gas = null"
                .to_string(),
        );
    }

    let specs = if is_solana {
        None
    } else {
        match market::token_specs_of(state) {
            Ok(specs) => Some(specs),
            Err(note) => {
                notes.push(note);
                None
            }
        }
    };

    // Vốn triển khai = tổng USD của tài sản `tradable` (KHÔNG tính native ETH/SOL dành cho gas).
    let mut deployable_usd: Option<f64> = None;
    let mut wallet_assets: Vec<Value> = Vec::new();
    let mut sol_balance_lamports: Option<u64> = None;

    if is_solana {
        if let (true, Some(owner), Some(sol_client), Some(sol_al)) = (
            solana_wallet_valid,
            raw_wallet.map(str::trim),
            state.solana_client.as_ref(),
            state.solana_allowlist.as_ref(),
        ) {
            match sol_client.get_balance_lamports(owner) {
                Ok(lamports) => {
                    rpc_last_ok_at_ms = Some(now_ms);
                    sol_balance_lamports = Some(lamports);
                    let sol_human = lamports as f64 / 1e9;
                    let sol_native_usd = sol_usd.map(|p| sol_human * p);
                    wallet_assets.push(json!({
                        "key": "NATIVE_SOL",
                        "raw": lamports.to_string(),
                        "decimals": 9,
                        "human": sol_human,
                        "usd": sol_native_usd,
                    }));
                }
                Err(err) => {
                    notes.push(format!("solana: không đọc được getBalance: {err}"));
                }
            }
            let mut total = 0.0_f64;
            let mut complete = true;
            for tok in sol_al.tokens.iter().filter(|t| t.tradable) {
                match sol_client.get_spl_token_balance(owner, &tok.mint) {
                    Ok(raw) => {
                        let human = raw as f64 / 10f64.powi(i32::from(tok.decimals));
                        let usd = match tok.pricing.as_str() {
                            "usd" => Some(human),
                            "sol" => sol_usd.map(|p| human * p),
                            _ => None,
                        };
                        if let Some(u) = usd {
                            total += u;
                        } else {
                            complete = false;
                        }
                        wallet_assets.push(json!({
                            "key": tok.key,
                            "raw": raw.to_string(),
                            "decimals": tok.decimals,
                            "human": human,
                            "usd": usd,
                        }));
                    }
                    Err(err) => {
                        complete = false;
                        notes.push(format!("solana: không đọc được SPL {}: {err}", tok.key));
                    }
                }
            }
            if complete {
                deployable_usd = Some(total);
            }
        } else if is_solana && solana_wallet_valid {
            notes.push("solana: thiếu Solana RPC client hoặc allowlist.solana.json ⇒ deployableUsd/gasReady = null".to_string());
        }
    } else if let (Some(wallet), Some(specs)) = (wallet.as_ref(), specs.as_ref()) {
        let mut total = 0.0_f64;
        let mut complete = true;
        let mut btc_usd_cache: Option<Option<f64>> = None;
        for spec in specs.iter().filter(|s| s.tradable) {
            match state.reader.get_token_balance(spec.address, wallet.address) {
                Ok(raw) => {
                    let human = u256_to_f64(raw) / 10f64.powi(i32::from(spec.decimals));
                    let usd = match spec.pricing {
                        engine::chain::types::Pricing::Usd => Some(human),
                        engine::chain::types::Pricing::Eth => eth_usd.map(|eth| human * eth),
                        engine::chain::types::Pricing::Other => {
                            if spec.key.eq_ignore_ascii_case("WBTC") {
                                let btc_px = *btc_usd_cache.get_or_insert_with(|| {
                                    state.feeds.pair_consensus_mid("BTC-USDT", cap_bps, now_ms).price
                                });
                                btc_px.map(|p| human * p)
                            } else {
                                None
                            }
                        }
                    };
                    if let Some(usd) = usd {
                        total += usd;
                    } else {
                        complete = false;
                    }
                    wallet_assets.push(json!({
                        "key": spec.key,
                        "raw": raw.to_string(),
                        "decimals": spec.decimals,
                        "human": human,
                        "usd": usd,
                    }));
                }
                Err(error) => {
                    complete = false;
                    notes.push(format!(
                        "wallet: không đọc được `balanceOf({})`: {error}",
                        spec.key
                    ));
                }
            }
        }
        let native = u256_to_f64(wallet.native_wei) / 1e18;
        let native_usd = eth_usd.map(|eth| native * eth);
        if !complete {
            notes.push(
                "deployableUsd: thiếu balance/giá của một tài sản tradable ⇒ để trống (không cộng một nửa)"
                    .to_string(),
            );
        } else {
            deployable_usd = Some(total);
        }
        wallet_assets.push(json!({
            "key": "NATIVE_ETH",
            "raw": wallet.native_wei.to_string(),
            "decimals": 18,
            "human": native,
            "usd": native_usd,
        }));
    }

    // Dự trữ gas (§22): thật theo chain (không bịa `Some(true)` hay dùng `eth_usd` cho Solana).
    let gas_price = if is_solana {
        None
    } else {
        state.reader.get_gas_price().ok()
    };
    if !is_solana && gas_price.is_some() {
        rpc_last_ok_at_ms = Some(now_ms);
    }
    let gas_gwei: Option<f64> = gas_price.map(|gp| u256_to_f64(gp) / 1e9);
    let l1_base_fee = if is_solana {
        None
    } else {
        engine::chain::gas_l1::read_l1_base_fee_wei(&*state.reader)
    };
    let mut gas_ready: Option<bool> = None;
    let mut gas_reason: Option<String> = None;
    let mut gas_reserve_usd: Option<f64> = None;
    let tx_count = state.env_f64("GAS_RESERVE_TX_COUNT");
    let multiplier = state.env_f64("GAS_RESERVE_MULTIPLIER");
    if is_solana {
        if solana_wallet_valid {
            let cu_price = state
                .env_f64("SOLANA_COMPUTE_UNIT_PRICE_MICRO_LAMPORTS")
                .map(|v| v as u64)
                .unwrap_or(50_000);
            let fee_lamports =
                engine::chain::solana::calculate_solana_fee_lamports(200_000, cu_price);
            if let Some(sol_px) = sol_usd {
                let per_swap = engine::chain::solana::solana_fee_usd(fee_lamports, sol_px);
                let count = tx_count.unwrap_or(6.0);
                let mult = multiplier.unwrap_or(1.5);
                gas_reserve_usd = Some(per_swap * count * mult);
            } else {
                notes.push("gas: không đọc được giá SOL-USDT ⇒ gasReserveUsd = null (không bịa giá)".to_string());
            }

            if let (Some(lamports), Some(sol_al)) = (sol_balance_lamports, state.solana_allowlist.as_ref()) {
                let required = sol_al
                    .rent_reserves
                    .min_sol_balance_lamports
                    .saturating_add(sol_al.rent_reserves.tx_base_fee_lamports)
                    .saturating_add(fee_lamports);
                let ready = lamports >= required;
                gas_ready = Some(ready);
                if !ready {
                    gas_reason = Some("GAS_STARVED".to_string());
                }
            } else {
                notes.push("gas: chưa đọc được số dư SOL hoặc allowlist.solana.json ⇒ gasReady = null".to_string());
            }
        } else {
            notes.push("gas: chưa có địa chỉ ví Solana hợp lệ ⇒ gasReady/gasReserveUsd = null".to_string());
        }
    } else {
        match (wallet.as_ref(), gas_price, eth_usd, tx_count, multiplier) {
            (Some(wallet), Some(gas_price), Some(eth), Some(count), Some(multiplier)) => {
                let per_swap = engine::gas::swap_cost_usd(
                    engine::gas::RESERVE_SWAP_GAS_UNITS,
                    u256_to_u128(gas_price),
                    eth,
                    None,
                    l1_base_fee.map(u256_to_u128),
                    None,
                );
                let reserve = per_swap * count * multiplier;
                gas_reserve_usd = Some(reserve);
                let have = u256_to_f64(wallet.native_wei) / 1e18 * eth;
                let ready = have >= reserve;
                gas_ready = Some(ready);
                if !ready {
                    gas_reason = Some("GAS_STARVED".to_string());
                }
                if l1_base_fee.is_none() {
                    notes.push(
                        "gas: `ArbGasInfo.getL1BaseFeeEstimate` không trả số ⇒ dự trữ gas là CẬN DƯỚI (chưa gồm phí L1)"
                            .to_string(),
                    );
                }
            }
            (None, Some(gas_price), Some(eth), ..) => {
                let per_swap = engine::gas::swap_cost_usd(
                    engine::gas::RESERVE_SWAP_GAS_UNITS,
                    u256_to_u128(gas_price),
                    eth,
                    None,
                    l1_base_fee.map(u256_to_u128),
                    None,
                );
                let count = tx_count.unwrap_or(6.0);
                let mult = multiplier.unwrap_or(1.5);
                gas_reserve_usd = Some(per_swap * count * mult);
                notes.push("gas: chưa đọc được ví read-only ⇒ gasReady = null (gasReserveUsd ước tính từ gas thật)".to_string());
            }
            (None, ..) => notes.push("gas: chưa đọc được ví read-only ⇒ gasReady/gasReserveUsd = null".to_string()),
            _ => {
                notes.push(
                    "gas: thiếu giá gas (chain) hoặc giá ETH (feed) hoặc GAS_RESERVE_TX_COUNT/MULTIPLIER (.env) ⇒ gasReady/gasReserveUsd = null"
                        .to_string(),
                )
            }
        }
    }

    // `APPROVAL_STATE`: allowance THẬT của tài sản tradable với router (Arbitrum) hoặc SPL (Solana).
    let mut approval_state: Option<String> = None;
    let mut approvals_pair: Vec<(String, bool)> = Vec::new();
    if is_solana {
        if state.solana_allowlist.is_some() {
            approval_state = Some("NOT_REQUIRED_SPL".to_string());
        } else {
            notes.push("approval: thiếu allowlist.solana.json ⇒ approvalState = UNKNOWN".to_string());
        }
    } else {
        match (wallet.as_ref(), specs.as_ref(), market::allowlist_of(state)) {
            (Some(wallet), Some(specs), Ok(allowlist)) => match allowlist.single_target() {
                Ok(router) => {
                    let mut complete = true;
                    for spec in specs.iter().filter(|s| s.tradable) {
                        match state
                            .reader
                            .get_allowance(spec.address, wallet.address, router)
                        {
                            Ok(allowance) => approvals_pair
                                .push((spec.key.clone(), allowance > alloy::primitives::U256::ZERO)),
                            Err(error) => {
                                complete = false;
                                notes.push(format!(
                                    "approval: không đọc được allowance của {}: {error}",
                                    spec.key
                                ));
                            }
                        }
                    }
                    if complete {
                        approval_state = Some(approval_label(&approvals_pair));
                    }
                }
                Err(error) => notes.push(format!(
                    "approval: allowlist không có đích phát hợp lệ: {error}"
                )),
            },
            (_, _, Err(error)) => notes.push(format!("approval: {error}")),
            _ => notes.push("approval: thiếu ví hoặc allowlist ⇒ approvalState = UNKNOWN".to_string()),
        }
    }

    // Tier: `engine::tier::resolve_tier` (cùng hàm của lõi) — cần ĐỦ ngưỡng trong `.env`.
    let tier = match (
        deployable_usd,
        state.env_f64("MIN_ORDER_USD"),
        state.env_f64("TIER_T1_MAX_USD"),
        state.env_f64("TIER_T2_MAX_USD"),
        state.env_f64("TIER_T3_MAX_USD"),
    ) {
        (Some(deployable), Some(min_order), Some(t1), Some(t2), Some(t3)) => Some(
            engine::tier::resolve_tier(
                deployable,
                engine::tier::TierThresholds {
                    min_order_usd: min_order,
                    t1_max_usd: t1,
                    t2_max_usd: t2,
                    t3_max_usd: t3,
                },
            )
            .as_str()
            .to_string(),
        ),
        _ => {
            if deployable_usd.is_some() {
                notes.push(
                    "tier: `.env` không khai đủ `TIER_T1_MAX_USD`/`TIER_T2_MAX_USD`/`TIER_T3_MAX_USD` ⇒ tier = null (không bịa ngưỡng)"
                        .to_string(),
                );
            }
            None
        }
    };

    let micro_mode = match (deployable_usd, state.env_f64("MICRO_MODE_THRESHOLD_USD")) {
        (Some(deployable), Some(threshold)) => Some(deployable < threshold),
        _ => None,
    };
    if micro_mode.is_none() && deployable_usd.is_some() {
        notes.push("microMode: `.env` không khai `MICRO_MODE_THRESHOLD_USD` ⇒ null".to_string());
    }

    // ── CHỈ BÁO HOST (§107/§166) ────────────────────────────────────────────────────────────────
    let heartbeat_file = state.heartbeat_file();
    let backup_dir = resolve_path(state.env_str("BACKUP_DIR"), &state.base_dir, "backups");
    let host_inputs = HostInputs {
        data_dir: state.data_dir(),
        db_path: state.db_path(),
        heartbeat_file,
        heartbeat_max_age_ms: state.env_i64("HEARTBEAT_MAX_AGE_MS").unwrap_or(90_000),
        backup_dir,
        backup_interval_hours: state.env_f64("BACKUP_INTERVAL_HOURS"),
        watchdog_enabled: state
            .env_str("WATCHDOG_ENABLED")
            .map(|v| v.eq_ignore_ascii_case("true"))
            .unwrap_or(false),
        now_ms,
        started_at_ms: state.started_ms,
        rpc_last_ok_at_ms,
        rpc_probe,
        failover_telemetry: state.failover.as_ref().map(|f| f.telemetry()),
    };
    let (host_indicators, host_notes) = host::read_host_indicators(&host_inputs);
    notes.extend(host_notes);

    // ── NGUỒN KHÔNG CÓ TRONG TIẾN TRÌNH DASHBOARD (nói RÕ thay vì bịa) ───────────────────────────
    notes.push(
        "quote_age: `/api/status` không tự quote ⇒ `quoteAgeMs` = null; tuổi quote THẬT nằm ở `/api/market` (khối latency)"
            .to_string(),
    );
    notes.push(format!(
        "risk: chưa có nguồn cho RISK_STATE trong tiến trình dashboard ⇒ {UNKNOWN_LABEL} (nguồn thật là vòng chạy bot)"
    ));

    // ── THÂN `/api/status` (đúng danh sách §166) ────────────────────────────────────────────────
    // `pendingTx`/`pendingTxCount`/`alerts.total`/`alerts.codes`: `Option` đi THẲNG vào payload ⇒ thiếu
    // nguồn là `null` (kèm note ở `disk.notes`), KHÔNG có nhánh nào biến "chưa đọc được" thành `0`/`{}`.
    let security = state.security_json();
    let mut payload = json!({
        "generatedAtMs": now_ms,
        "security": security,
        "plaintextSecretsDetected": security["plaintextSecretsDetected"],
        "serviceRoleInDesktop": security["serviceRoleInDesktop"],
        "supabaseAnonKeyConfigured": security["supabaseAnonKeyConfigured"],
        "uptimeMs": state.uptime_ms(),
        "mode": state.config.mode.as_str(),
        "strategyVersion": strategy_version,
        "pair": active_pair,
        "v3State": v3_state,
        "network": active_network.as_str(),
        "chainId": active_network.chain_id(),
        "gasModel": if is_solana { "SOLANA_CU_PRIORITY" } else { "ARBITRUM_L2_L1" },
        "local": true,
        "tier": tier,
        "equityUsd": report.as_ref().and_then(|r| r.final_equity_usd),
        "deployableUsd": deployable_usd,
        "gasReady": gas_ready,
        "gasReason": gas_reason,
        "gasGwei": gas_gwei,
        "gasReserveUsd": gas_reserve_usd,
        "microMode": micro_mode,
        "ethUsd": eth_usd,
        "solUsd": sol_usd,
        "midUsd": active_mid_usd,
        "solana": {
            "note": state.solana_note,
            "jitoEnabled": rt.solana_jito_enabled,
            "telemetry": state.solana_client.as_ref().map(|c| c.telemetry()),
        },
        "feedAgeMs": feed_age_ms,
        "feedSources": feed_sources,
        "quoteAgeMs": Value::Null,
        "degraded": degraded,
        "broadcasts": report.as_ref().and_then(|r| r.wrote_cycles),
        "riskState": UNKNOWN_LABEL,
        // §166: đọc từ cổng phục hồi ĐÃ BỀN (§88) — `idle`/mã §108 khi có dữ liệu, UNKNOWN chỉ khi
        // CHƯA có nguồn (kèm note lý do).
        "circuitBreaker": circuit_breaker,
        "routing": if is_solana { "JUPITER_V6" } else { ROUTING_CLASSIC_LABEL },
        "approvalState": approval_state.unwrap_or_else(|| UNKNOWN_LABEL.to_string()),
        "pendingTx": disk.pending_tx,
        "pendingTxCount": disk.pending_tx_count,
        "alerts": {
            "total": disk.alerts_total,
            "codes": disk.alert_codes,
            "atMs": report.as_ref().and_then(|r| r.finished_at_ms),
        },
        "ledger": report.as_ref().map(|r| json!({
            "initialEquityUsd": r.initial_equity_usd,
            "finalEquityUsd": r.final_equity_usd,
            "trades": r.trades,
            "wins": r.wins,
            "losses": r.losses,
        })),
        "host": host_indicators,
        "wallet": {
            "address": if is_solana {
                raw_wallet.filter(|_| solana_wallet_valid).map(str::to_string)
            } else {
                wallet.as_ref().map(|w| w.address.to_string())
            },
            "network": active_network.as_str(),
            "isEoa": if is_solana { solana_wallet_valid.then_some(true) } else { wallet.as_ref().map(|w| w.kind.is_eoa()) },
            "noncePending": wallet.as_ref().map(|w| w.nonce_pending),
            "nonceLatest": wallet.as_ref().map(|w| w.nonce_latest),
            "assets": wallet_assets,
            "approvals": approvals_pair.iter().map(|(key, ok)| json!({ "key": key, "ok": ok })).collect::<Vec<_>>(),
        },
        "sources": {
            "mode": "config (§169) — MODE đọc từ .env, không suy từ log",
            "decisions": "DATA_DIR/paper-summary.json (lượt chạy gần nhất)",
            "alerts": "DATA_DIR/paper-summary.json",
            "cycles": "SQLite chỉ-đọc: bảng cycles",
            "trades": "SQLite chỉ-đọc: bảng cycles (closed_ms IS NOT NULL)",
            "pendingTx": "SQLite chỉ-đọc: bảng txs (PENDING/BROADCAST/UNKNOWN)",
            "equity": "DATA_DIR/paper-summary.json (sổ ảo của lượt chạy)",
            "deployable": "ví read-only trên chain (ERC20.balanceOf) + bảng giá theo `pricing` của allowlist",
            "eth": "feed 2 nguồn OKX + Kraken (mid bid/ask)",
            "host": "filesystem (HEARTBEAT_FILE / dung lượng trống DATA_DIR / BACKUP_DIR)",
            "gas": "chain (eth_gasPrice + ArbGasInfo) + .env (GAS_RESERVE_TX_COUNT/MULTIPLIER)",
            "approval": "chain chỉ-đọc: ERC20.allowance(owner, router allowlist)",
            "breaker": "SQLite chỉ-đọc: bảng events, hàng RECOVERY_GATE MỚI NHẤT (cùng hàm runner dùng: engine::recovery::load_recovery_gate)",
            "killSwitch": ".env (KILL_SWITCH/HALT_FILE) + dò LIVE sự hiện diện của file HALT — xem POST/DELETE /api/halt",
        },
        "notes": notes,
    });
    // Bốn trường công tắc dừng (§166/L12) — đo TẠI ĐÂY khi dựng payload, và `status_handler` ĐO LẠI
    // trên MỌI lượt trả (kể cả cache HIT) ⇒ `halted` không bao giờ cũ theo TTL cache.
    KillSwitchFields::read(state).apply(&mut payload);
    payload
}

/// Bốn trường của `/api/status` đọc TRỰC TIẾP từ hai nguồn đĩa (báo cáo lượt chạy + ảnh chụp SQLite).
///
/// Vì sao tách riêng khỏi [`read_status`]:
///  1. Luật của crate — "nguồn KHÔNG đọc được ⇒ `null` + một dòng `notes` nói rõ, KHÔNG bịa `0`/`{}`"
///     (đúng khuôn `host.rs` / `ledger.rs::totals`) — nằm ở ĐÚNG MỘT chỗ ⇒ test khoá được nó mà KHÔNG
///     phải gọi feed qua mạng (test phải tất định). Nhịp MẮT 21/10 đo được 3 chỗ trong crate trả `0`
///     trong khi cùng tình huống ở chỗ khác trả `null`: hai câu trả lời cho cùng một khái niệm.
///  2. Kiểu `Option` đi THẲNG vào payload ⇒ không còn đường nào `.unwrap_or(0)` lọt qua.
#[derive(Debug, Clone, PartialEq)]
pub struct DiskSourced {
    pub pending_tx: Option<bool>,
    pub pending_tx_count: Option<i64>,
    pub alerts_total: Option<i64>,
    /// `Some` = ĐỌC ĐƯỢC báo cáo (bảng mã rỗng nghĩa là báo cáo nói "không có mã nào" — số thật);
    /// `None` = chưa có báo cáo (KHÔNG được thay bằng `{}`, vì `{}` là một khẳng định).
    pub alert_codes: Option<std::collections::BTreeMap<String, i64>>,
    /// Mỗi trường `None` ở trên PHẢI có đúng một dòng lý do ở đây (không có nhánh im lặng).
    pub notes: Vec<String>,
}

/// Suy bốn trường trên từ hai nguồn đã đọc (hàm THUẦN — test không cần đĩa, không cần mạng).
pub fn disk_sourced(report: Option<&store::Report>, db: Option<&store::DbSnapshot>) -> DiskSourced {
    let mut notes: Vec<String> = Vec::new();

    let (pending_tx, pending_tx_count) = match db {
        Some(snapshot) => (
            Some(snapshot.pending_tx_count > 0),
            Some(snapshot.pending_tx_count),
        ),
        None => {
            notes.push(
                "db: chưa đọc được SQLite chỉ-đọc ⇒ `pendingTx`/`pendingTxCount` = null (không xác minh được, KHÔNG báo 0)"
                    .to_string(),
            );
            (None, None)
        }
    };

    let (alerts_total, alert_codes) = match report {
        Some(report) => (report.alerts, Some(report.alert_codes.clone())),
        None => {
            notes.push(
                "report: chưa có báo cáo lượt chạy (DATA_DIR/paper-summary.json) ⇒ `alerts.total`/`alerts.codes` = null (KHÔNG bịa 0 và KHÔNG bịa bảng mã rỗng)"
                    .to_string(),
            );
            (None, None)
        }
    };
    if report.is_some() && alerts_total.is_none() {
        notes.push(
            "report: báo cáo lượt chạy KHÔNG có trường `alerts` ⇒ `alerts.total` = null (KHÔNG bịa 0)"
                .to_string(),
        );
    }

    DiskSourced {
        pending_tx,
        pending_tx_count,
        alerts_total,
        alert_codes,
        notes,
    }
}

/// Nhãn `APPROVAL_STATE` (§166): tên token lấy TỪ ALLOWLIST (không hardcode symbol), dạng `KEY=OK|NONE`.
fn approval_label(pairs: &[(String, bool)]) -> String {
    pairs
        .iter()
        .map(|(key, ok)| format!("{key}={}", if *ok { "OK" } else { "NONE" }))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Giải đường dẫn tương đối trong `.env` theo thư mục chứa `.env` (KHÔNG theo cwd của tiến trình).
fn resolve_path(raw: Option<&str>, base: &std::path::Path, fallback: &str) -> PathBuf {
    let raw = raw.unwrap_or(fallback).trim();
    let path = std::path::Path::new(raw);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nhan_approval_theo_key_cua_allowlist() {
        let pairs = vec![("USDT0".to_string(), true), ("WETH".to_string(), false)];
        assert_eq!(approval_label(&pairs), "USDT0=OK WETH=NONE");
        assert_eq!(approval_label(&[]), "");
    }

    #[test]
    fn nhan_166_khong_doi_im_lang() {
        assert_eq!(UNKNOWN_LABEL, "UNKNOWN");
        assert_eq!(ROUTING_CLASSIC_LABEL, "CLASSIC");
    }

    #[test]
    fn duong_dan_tuong_doi_tinh_theo_thu_muc_env() {
        assert_eq!(
            resolve_path(None, std::path::Path::new("argx"), "data/heartbeat.json"),
            PathBuf::from("argx/data/heartbeat.json")
        );
        assert_eq!(
            resolve_path(Some("./backups"), std::path::Path::new("argx"), "backups"),
            PathBuf::from("argx/./backups")
        );
        assert_eq!(
            resolve_path(
                Some("C:/tuyet-doi/hb.json"),
                std::path::Path::new("argx"),
                "x"
            ),
            PathBuf::from("C:/tuyet-doi/hb.json")
        );
    }

    /// RĂNG: `/health` phải dựng được mà KHÔNG cần token và KHÔNG gọi mạng.
    #[tokio::test]
    async fn health_tra_ok_va_khong_doi_token() {
        let response = health_handler(State(crate::app::test_support::test_state())).await;
        assert_eq!(response.status(), axum::http::StatusCode::OK);
    }

    /// RĂNG (P9-4F): thiếu nguồn ⇒ `pendingTxCount`/`alerts.total` là **`null`** kèm dòng `notes` nói rõ,
    /// KHÔNG được là `0`, và `alerts.codes` KHÔNG được là `{}` (bảng rỗng là một KHẲNG ĐỊNH, không phải
    /// "chưa đọc được"). Đảo `disk_sourced` về `.unwrap_or(0)`/`unwrap_or_default()` ⇒ test này ĐỎ.
    #[test]
    fn thieu_nguon_thi_pending_va_alerts_null_kem_note_chu_khong_bia_0() {
        let derived = disk_sourced(None, None);
        assert_eq!(derived.pending_tx, None, "thiếu SQLite ⇒ pendingTx = null");
        assert_eq!(
            derived.pending_tx_count, None,
            "thiếu SQLite ⇒ pendingTxCount = null, KHÔNG 0"
        );
        assert_eq!(
            derived.alerts_total, None,
            "thiếu báo cáo ⇒ alerts.total = null, KHÔNG 0"
        );
        assert_eq!(
            derived.alert_codes, None,
            "thiếu báo cáo ⇒ alerts.codes = null, KHÔNG {{}}"
        );
        assert!(
            derived.notes.iter().any(|n| n.contains("pendingTxCount")),
            "phải có dòng note cho pendingTxCount: {:?}",
            derived.notes
        );
        assert!(
            derived.notes.iter().any(|n| n.contains("alerts.total")),
            "phải có dòng note cho alerts.total: {:?}",
            derived.notes
        );
    }

    /// Mặt kia của CÙNG một luật: đọc được nguồn ⇒ trả SỐ THẬT — `0` khi sổ THẬT SỰ trống vẫn là số
    /// (khác hẳn `None` = "chưa đọc được"). Ghim QUAN HỆ (None ⇔ thiếu nguồn), không ghim literal của UI.
    #[test]
    fn co_nguon_thi_tra_so_that_ke_ca_0() {
        let mut report = store::Report {
            mode: "PAPER".to_string(),
            alerts: Some(3),
            ..Default::default()
        };
        report.alert_codes.insert("ALERT_X".to_string(), 2);
        let snapshot = store::DbSnapshot {
            pending_tx_count: 2,
            ..Default::default()
        };

        let with_source = disk_sourced(Some(&report), Some(&snapshot));
        assert_eq!(with_source.pending_tx, Some(true));
        assert_eq!(with_source.pending_tx_count, Some(2));
        assert_eq!(with_source.alerts_total, Some(3));
        assert_eq!(
            with_source
                .alert_codes
                .as_ref()
                .and_then(|codes| codes.get("ALERT_X")),
            Some(&2)
        );
        assert!(
            with_source.notes.is_empty(),
            "đọc được cả hai nguồn ⇒ không được có note lý do: {:?}",
            with_source.notes
        );

        // Sổ THẬT SỰ trống (0 tx chờ, báo cáo nói 0 alert) ⇒ `0`/`{}` là SỐ THẬT, không phải "bịa".
        let empty_db = store::DbSnapshot {
            pending_tx_count: 0,
            ..Default::default()
        };
        let zero_report = store::Report {
            mode: "PAPER".to_string(),
            alerts: Some(0),
            ..Default::default()
        };
        let zeros = disk_sourced(Some(&zero_report), Some(&empty_db));
        assert_eq!(zeros.pending_tx, Some(false));
        assert_eq!(zeros.pending_tx_count, Some(0));
        assert_eq!(zeros.alerts_total, Some(0));
        assert_eq!(
            zeros.alert_codes,
            Some(std::collections::BTreeMap::new()),
            "báo cáo NÓI 0 alert ⇒ bảng mã rỗng là sự thật"
        );
        assert!(zeros.notes.is_empty());
    }

    /// RĂNG ở TẦNG PAYLOAD (đúng cái `StatusSection.tsx:82-83` đọc): `/api/status` khi KHÔNG có nguồn đĩa
    /// phải in `null` cho `pendingTxCount`/`alerts.total`/`alerts.codes` **và** có note tương ứng — nhịp
    /// 21/10 API trả `0` nên nhánh `—`/`chưa có báo cáo lượt chạy` của UI là NHÁNH CHẾT.
    ///
    /// `base_dir` trỏ vào thư mục KHÔNG tồn tại. Lưu ý: `read_status` còn đọc feed OKX/Kraken để lấy
    /// `ethUsd` (2 lời gọi mạng, timeout 6 s của client feed) — mọi khẳng định ở đây KHÔNG phụ thuộc
    /// kết quả của hai lời gọi đó.
    #[test]
    fn payload_khi_thieu_nguon_thi_pending_va_alerts_null_chu_khong_0() {
        let mut state = crate::app::test_support::test_state();
        state.base_dir = std::sync::Arc::new(PathBuf::from("khong-co-thu-muc-nay-xyz"));
        let payload = read_status_with_rpc_probe(&state, crate::host::RpcProbe::default());

        assert!(
            payload["pendingTx"].is_null(),
            "pendingTx: {}",
            payload["pendingTx"]
        );
        assert!(
            payload["pendingTxCount"].is_null(),
            "pendingTxCount phải null, được {}",
            payload["pendingTxCount"]
        );
        assert!(
            payload["alerts"]["total"].is_null(),
            "alerts.total phải null, được {}",
            payload["alerts"]["total"]
        );
        assert!(
            payload["alerts"]["codes"].is_null(),
            "alerts.codes phải null, được {}",
            payload["alerts"]["codes"]
        );

        let notes: Vec<&str> = payload["notes"]
            .as_array()
            .expect("notes phải là mảng")
            .iter()
            .filter_map(serde_json::Value::as_str)
            .collect();
        assert!(
            notes.iter().any(|note| note.contains("pendingTxCount")),
            "notes thiếu dòng cho pendingTxCount: {notes:?}"
        );
        assert!(
            notes.iter().any(|note| note.contains("alerts.total")),
            "notes thiếu dòng cho alerts.total: {notes:?}"
        );
    }

    /// RĂNG: `CIRCUIT_BREAKER` phải suy từ cổng phục hồi ĐÃ BỀN — `idle` khi cổng mở, mã §108 khi cổng
    /// đóng, và `UNKNOWN` **chỉ** khi chưa có nguồn. Đảo về hằng `UNKNOWN_LABEL` cho mọi nhánh ⇒ ĐỎ.
    #[test]
    fn breaker_doc_tu_cong_phuc_hoi_va_chi_unknown_khi_chua_co_nguon() {
        use engine::recovery::{RecoveryGate, RecoveryKind};
        let gate =
            |kind: RecoveryKind, allow_entry: bool, allow_exits: bool, code: Option<&str>| {
                store::RecoveryGateRead {
                    gate: Some(RecoveryGate {
                        kind,
                        allow_entry,
                        allow_exits,
                        block_code: code.map(str::to_string),
                        reconcile_clean: true,
                        unknown: Vec::new(),
                        at_ms: 1,
                    }),
                    note: None,
                }
            };

        // (a) Chưa có nguồn (chưa từng ghi hàng RECOVERY_GATE) ⇒ UNKNOWN — có lý do, không im lặng.
        assert_eq!(
            circuit_breaker_label(&store::RecoveryGateRead {
                gate: None,
                note: None
            }),
            UNKNOWN_LABEL
        );

        // (b) Cổng ĐÓNG (tx chưa rõ kết quả) ⇒ mã §108 thật, KHÔNG phải UNKNOWN.
        assert_eq!(
            circuit_breaker_label(&gate(
                RecoveryKind::UnknownTxState,
                false,
                false,
                Some("UNKNOWN_TX_STATE")
            )),
            "UNKNOWN_TX_STATE"
        );

        // (c) Cổng MỞ (phục hồi xác định xong) ⇒ `idle` đúng chữ của oracle `paper.ts:1053`.
        assert_eq!(
            circuit_breaker_label(&gate(RecoveryKind::Nothing, true, true, None)),
            BREAKER_IDLE_LABEL
        );
    }

    /// RĂNG (tầng PAYLOAD, dùng SQLite THẬT do chính hàm của runner ghi): có hàng `RECOVERY_GATE` ⇒
    /// `circuitBreaker` mang mã §108; đọc lại sau khi ghi hàng "sạch" ⇒ `idle`; DB chưa có hàng ⇒
    /// UNKNOWN + note nói rõ. Đây là mặt `/api/status` mà nhịp 21/10 luôn trả `UNKNOWN`.
    #[test]
    fn payload_breaker_doc_tu_sqlite_chu_khong_unknown_khi_co_du_lieu() {
        use engine::recovery::{
            persist_recovery_gate, recovery_compliance, recovery_plan, RecoveryKind, RecoveryResult,
        };

        let dir = std::env::temp_dir().join(format!("argx-api4-breaker-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("argx.db");
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE events (id INTEGER PRIMARY KEY AUTOINCREMENT, at_ms INTEGER NOT NULL, \
             event TEXT NOT NULL, payload TEXT NOT NULL);",
        )
        .unwrap();
        conn.execute_batch("CREATE TABLE cycles (cycle_id TEXT PRIMARY KEY);")
            .unwrap();

        let mut state = crate::app::test_support::test_state();
        let mut env = (*state.env).clone();
        env.insert("DATA_DIR".to_string(), dir.display().to_string());
        state.env = std::sync::Arc::new(env);

        // (a) DB có bảng `events` nhưng CHƯA có hàng RECOVERY_GATE ⇒ UNKNOWN + note.
        let payload = read_status_with_rpc_probe(&state, crate::host::RpcProbe::default());
        assert_eq!(payload["circuitBreaker"], json!(UNKNOWN_LABEL));
        let notes = |payload: &Value| -> Vec<String> {
            payload["notes"]
                .as_array()
                .expect("notes là mảng")
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        };
        assert!(
            notes(&payload)
                .iter()
                .any(|note| note.contains("RECOVERY_GATE")),
            "phải có note nói vì sao UNKNOWN: {:?}",
            notes(&payload)
        );

        // (b) Ghi hàng RECOVERY_GATE bằng ĐÚNG hàm của runner (`persist_recovery_gate`).
        let write = |state_of_kind: RecoveryKind, reconcile_clean: bool| {
            let compliance = recovery_compliance(&RecoveryResult {
                kind: state_of_kind,
                resolved: 0,
                unknown: vec!["0xabc".to_string()],
                actions: Vec::new(),
                plan: recovery_plan(state_of_kind),
                breaker: engine::breaker::BREAKER_IDLE,
            });
            persist_recovery_gate(
                &conn,
                1_000,
                &compliance,
                reconcile_clean,
                &["0xabc".to_string()],
            )
            .unwrap();
        };
        write(RecoveryKind::UnknownTxState, false);
        let payload = read_status_with_rpc_probe(&state, crate::host::RpcProbe::default());
        assert_eq!(
            payload["circuitBreaker"],
            json!("UNKNOWN_TX_STATE"),
            "có dữ liệu phục hồi ⇒ phải trả mã §108 thật, KHÔNG UNKNOWN"
        );

        // (c) Trạng thái phục hồi đã rõ nhưng đối soát CHƯA sạch (một tx xuất hiện SAU phục hồi) ⇒ cổng
        // vẫn ĐÓNG cho ENTRY ⇒ KHÔNG được báo `idle` (báo `idle` ở đây là nói dối về việc được phép mở
        // rủi ro mới).
        write(RecoveryKind::Nothing, false);
        let payload = read_status_with_rpc_probe(&state, crate::host::RpcProbe::default());
        assert_eq!(
            payload["circuitBreaker"],
            json!("UNKNOWN_TX_STATE"),
            "đối soát chưa sạch ⇒ cổng vẫn đóng ⇒ KHÔNG được báo `idle`"
        );

        // (d) Hàng MỚI NHẤT vừa rõ trạng thái vừa đối soát sạch ⇒ cổng MỞ ⇒ `idle`.
        write(RecoveryKind::Nothing, true);
        let payload = read_status_with_rpc_probe(&state, crate::host::RpcProbe::default());
        assert_eq!(payload["circuitBreaker"], json!(BREAKER_IDLE_LABEL));

        // Bốn trường công tắc dừng cũng phải có mặt (đủ §166) ngay ở tầng dựng payload.
        for field in ["killSwitch", "halted", "haltFile", "haltFilePresent"] {
            assert!(
                payload.get(field).is_some(),
                "thiếu trường `{field}` trong /api/status"
            );
        }
        assert_eq!(payload["killSwitch"], json!(false));

        drop(conn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn status_exposes_failover_telemetry_redacts_secrets_and_reads_unmigrated_db_safely() {
        use axum::body::{to_bytes, Body};
        use axum::http::{header, Request as HttpRequest, StatusCode};
        use engine::chain::{FailoverChainReader, FailoverSlot};
        use std::sync::Arc;
        use tower::ServiceExt;

        let dir = std::env::temp_dir().join(format!("ath-status-fo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        // Create an unmigrated (empty) SQLite DB to verify open_read_only never crashes or creates -wal
        let db_path = dir.join("data").join("argx.db");
        {
            let c = rusqlite::Connection::open(&db_path).unwrap();
            c.execute_batch("CREATE TABLE dummy (id INTEGER PRIMARY KEY);").unwrap();
        }

        struct SyncOkChainReader;
        impl engine::chain::ChainReader for SyncOkChainReader {
            fn label(&self) -> &str { "fallback_1" }
            fn expected_chain_id(&self) -> u64 { 42161 }
            fn get_chain_id(&self) -> Result<u64, String> { Ok(42161) }
            fn get_code(&self, _: engine::Address) -> Result<Option<Vec<u8>>, String> { Ok(None) }
            fn get_balance(&self, _: engine::Address) -> Result<engine::chain::U256, String> { Ok(engine::chain::U256::ZERO) }
            fn get_transaction_count(&self, _: engine::Address, _: engine::chain::BlockTag) -> Result<u64, String> { Ok(0) }
            fn get_gas_price(&self) -> Result<engine::chain::U256, String> { Ok(engine::chain::U256::from(20_000_000u64)) }
            fn get_token_metadata(&self, _: engine::Address) -> Result<engine::chain::types::TokenMetadata, String> { Err("unused".into()) }
            fn get_token_balance(&self, _: engine::Address, _: engine::Address) -> Result<engine::chain::U256, String> { Ok(engine::chain::U256::ZERO) }
            fn get_allowance(&self, _: engine::Address, _: engine::Address, _: engine::Address) -> Result<engine::chain::U256, String> { Ok(engine::chain::U256::ZERO) }
            fn call(&self, _: engine::Address, _: &[u8]) -> Result<Vec<u8>, String> { Ok(vec![0u8; 32]) }
            fn simulate(&self, _: engine::Address, _: engine::Address, _: &[u8], _: &[engine::chain::types::StateOverride]) -> Result<engine::chain::types::SimResult, String> { Ok(engine::chain::types::SimResult::success(vec![])) }
            fn get_tx_receipt(&self, _: alloy::primitives::B256) -> Result<engine::chain::TxReceipt, String> { Ok(engine::chain::TxReceipt::default()) }
            fn estimate_gas(&self, _: Option<engine::Address>, _: engine::Address, _: &[u8], _: engine::chain::U256) -> Result<u64, String> { Ok(21_000) }
        }

        let fo = Arc::new(
            FailoverChainReader::from_readers(
                vec![
                    FailoverSlot {
                        label: "primary".to_string(),
                        host: "arb1.example.invalid".to_string(),
                        reader: Arc::new(crate::offline::OfflineChainReader::new(
                            "primary",
                            "429 rate limited",
                        )),
                    },
                    FailoverSlot {
                        label: "fallback_1".to_string(),
                        host: "arb2.example.invalid".to_string(),
                        reader: Arc::new(SyncOkChainReader),
                    },
                ],
                42161,
                std::time::Duration::from_millis(100),
            )
            .unwrap(),
        );

        let mut state = crate::app::test_support::test_state();
        let mut env = (*state.env).clone();
        env.insert("DATA_DIR".to_string(), dir.join("data").display().to_string());
        env.insert("STRATEGY_VERSION".to_string(), "V3".to_string());
        env.insert("OKX_API_BASE".to_string(), "http://127.0.0.1:9".to_string());
        env.insert("KRAKEN_API_BASE".to_string(), "http://127.0.0.1:9".to_string());
        env.insert(
            "ARB_RPC_PRIMARY".to_string(),
            "http://127.0.0.1:9/v2/SUPER_SECRET_KEY?apiKey=HIDDEN".to_string(),
        );
        env.insert("RPC_URL_PRIMARY".to_string(), "".to_string());
        state.env = Arc::new(env);
        state.feeds = Arc::new(crate::feeds::Feeds::from_env_map(&state.env).unwrap());
        state.reader = fo.clone();
        state.failover = Some(fo);
        state.runtime_v3.write().await.strategy_version = "V3".to_string();

        let app = crate::app::router(state.clone());
        let resp = app
            .oneshot(
                HttpRequest::builder()
                    .uri("/api/status")
                    .header(header::AUTHORIZATION, format!("Bearer {}", state.token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        let raw_text = body.to_string();

        // Chiến lược V3 cũ đã bị xóa: runtime luôn migrate/hiển thị canonical V4.
        assert_eq!(body["strategyVersion"], "V4");
        assert_eq!(body["host"]["rpc"]["activeEndpoint"], "fallback_1");
        assert_eq!(body["host"]["rpc"]["endpoints"].as_array().unwrap().len(), 2);
        assert_eq!(body["host"]["rpc"]["primaryUp"], false);
        assert_eq!(body["host"]["rpc"]["fallbackUp"], true);
        assert!(!raw_text.contains("SUPER_SECRET_KEY"));
        assert!(!raw_text.contains("HIDDEN"));
        assert!(!dir.join("data").join("argx.db-wal").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn solana_status_honesty_null_when_rpc_missing_and_real_sol_price() {
        use axum::body::{to_bytes, Body};
        use axum::http::{header, Request as HttpRequest, StatusCode};
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use tower::ServiceExt;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = std::thread::spawn(move || {
            loop {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    continue;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                if req.contains("/__stop") {
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                    break;
                }
                let body = if req.contains("/api/v5/market/ticker") {
                    if req.contains("SOL-USDT") {
                        json!({"code":"0","msg":"","data":[{"bidPx":"219.5","askPx":"220.5","ts":"1700000000000"}]}).to_string()
                    } else {
                        json!({"code":"0","msg":"","data":[{"bidPx":"2500.0","askPx":"2500.0","ts":"1700000000000"}]}).to_string()
                    }
                } else {
                    json!({"error":["down"]}).to_string()
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let dir = std::env::temp_dir().join(format!("ath-status-sol-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let mut state = crate::app::test_support::test_state();
        let mut env = (*state.env).clone();
        env.insert("DATA_DIR".to_string(), dir.join("data").display().to_string());
        env.insert(
            "WALLET_ADDRESS".to_string(),
            "96gYZGLnJYVFmbjzopPSU6QiEV5fGqZNyN9nmNhvrZU5".to_string(),
        );
        env.insert("OKX_API_BASE".to_string(), format!("http://{addr}"));
        env.insert("KRAKEN_API_BASE".to_string(), format!("http://{addr}"));
        state.env = std::sync::Arc::new(env);
        state.feeds = std::sync::Arc::new(crate::feeds::Feeds::from_env_map(&state.env).unwrap());
        state.solana_client = None; // missing Solana RPC

        let app = crate::app::router(state.clone());

        // /health exposes default strategyVersion = V4
        let h_resp = app
            .clone()
            .oneshot(HttpRequest::builder().uri("/health").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let h_body: Value = serde_json::from_slice(&to_bytes(h_resp.into_body(), 64 * 1024).await.unwrap()).unwrap();
        assert_eq!(h_body["strategyVersion"], "V4");

        // /api/status?network=solana with missing Solana RPC -> gasReady MUST be null (never fake true), solUsd MUST be 220.0 (not ethUsd)
        let s_resp = app
            .oneshot(
                HttpRequest::builder()
                    .uri("/api/status?network=solana&pair=SOL-USDT")
                    .header(header::AUTHORIZATION, format!("Bearer {}", state.token))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(s_resp.status(), StatusCode::OK);
        let s_body: Value = serde_json::from_slice(&to_bytes(s_resp.into_body(), 512 * 1024).await.unwrap()).unwrap();
        assert_eq!(s_body["network"], "solana");
        assert_eq!(s_body["solUsd"], json!(220.0));
        assert!(s_body["ethUsd"].is_null());
        assert!(s_body["gasReady"].is_null(), "missing Solana RPC must yield gasReady=null");
        assert!(s_body["deployableUsd"].is_null());

        if let Ok(mut s) = std::net::TcpStream::connect(addr) {
            let _ = s.write_all(b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        }
        let _ = srv.join();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
