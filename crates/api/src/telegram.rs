//! Telegram bot 2 chiều độc lập (R3).
//!
//! Từng người dùng có bot Telegram riêng (`TELEGRAM_BOT_TOKEN`, `TELEGRAM_CHAT_ID`).
//! Tuyệt đối KHÔNG dùng máy chủ trung gian — chạy trực tiếp local long-polling từ máy khách.
//!
//! Hỗ trợ các lệnh:
//! - `/status`: Trạng thái hoạt động, mạng (Arbitrum/Solana), lệnh gần nhất, uptime, kết nối.
//! - `/v3`: Trạng thái chiến lược V3, Armor 3 lớp, vị thế và equity.
//! - `/pnl`: Tổng hợp PnL đã thực hiện, win/loss và equity.
//! - `/halt`: Kích hoạt dừng khẩn cấp (tạo file HALT).
//! - `/resume`: Gỡ file HALT để bot chạy lại (cảnh báo nếu `KILL_SWITCH=true` trong `.env`).
//! - `/help`: Danh sách các lệnh được hỗ trợ.
//! - `/ping`: Kiểm tra kết nối và uptime.
//! - `/mode`: Chế độ giao dịch hiện tại (DRY_RUN / PAPER / LIVE).

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::{extract::State, http::HeaderMap, response::Response};
use engine::legacy_v3::{LegacyRuntimeConfig, V3State};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::RwLock;

use crate::app::{ok_json, require_token, AppState};
use crate::supabase::SupabaseConfig;

const DEFAULT_TELEGRAM_API_BASE: &str = "https://api.telegram.org";

fn env_or_process(state: &AppState, key: &str) -> Option<String> {
    state
        .env_str(key)
        .map(str::to_string)
        .or_else(|| {
            std::env::var(key)
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
}

fn telegram_api_base(state: &AppState) -> String {
    env_or_process(state, "TELEGRAM_API_BASE")
        .map(|s| s.trim_end_matches('/').to_string())
        .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
        .unwrap_or_else(|| DEFAULT_TELEGRAM_API_BASE.to_string())
}

/// Escape Telegram Legacy Markdown special chars (`\`, `_`, `*`, `` ` ``, `[`, `]`) in dynamic values.
pub fn escape_markdown(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    for ch in raw.chars() {
        if matches!(ch, '\\' | '_' | '*' | '`' | '[' | ']') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// Trạng thái hoạt động của Telegram bot cục bộ.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelegramBotStatus {
    pub enabled: bool,
    pub active: bool,
    pub chat_id: Option<String>,
    pub bot_username: Option<String>,
    pub last_query: Option<String>,
    pub last_query_at_ms: Option<i64>,
    pub last_reply: Option<String>,
    pub poll_count: u64,
    pub error: Option<String>,
}

pub type SharedTelegramStatus = Arc<RwLock<TelegramBotStatus>>;

/// Cấu trúc tin nhắn Telegram Update nhận được từ `getUpdates`.
#[derive(Debug, Deserialize)]
struct TelegramUpdateResponse {
    ok: bool,
    result: Option<Vec<TelegramUpdate>>,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
struct TelegramUpdate {
    update_id: i64,
    message: Option<TelegramMessage>,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
struct TelegramMessage {
    message_id: i64,
    from: Option<TelegramUser>,
    chat: TelegramChat,
    text: Option<String>,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
struct TelegramUser {
    id: i64,
    username: Option<String>,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
struct TelegramChat {
    id: i64,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
struct TelegramMeResponse {
    ok: bool,
    result: Option<TelegramBotUser>,
}

#[allow(dead_code)]
#[derive(Debug, Deserialize)]
struct TelegramBotUser {
    id: i64,
    username: Option<String>,
    first_name: Option<String>,
}

/// Khởi tạo và chạy long-polling Telegram bot độc lập trên tokio runtime nếu có cấu hình.
pub fn init_telegram_bot(state: &AppState) -> SharedTelegramStatus {
    let token = env_or_process(state, "TELEGRAM_BOT_TOKEN");
    let chat_id = env_or_process(state, "TELEGRAM_CHAT_ID");

    let status = Arc::new(RwLock::new(TelegramBotStatus {
        enabled: token.is_some() && chat_id.is_some(),
        active: false,
        chat_id: chat_id.clone(),
        bot_username: None,
        last_query: None,
        last_query_at_ms: None,
        last_reply: None,
        poll_count: 0,
        error: None,
    }));

    if let (Some(token), Some(chat_id)) = (token, chat_id) {
        let status_clone = Arc::clone(&status);
        let app_state = state.clone();

        tokio::spawn(async move {
            run_telegram_poller(token, chat_id, app_state, status_clone).await;
        });
    }

    status
}

/// Vòng lặp long-polling `getUpdates` trực tiếp từ máy khách tới Telegram Bot API.
async fn run_telegram_poller(
    token: String,
    expected_chat_id: String,
    state: AppState,
    status: SharedTelegramStatus,
) {
    let api_base = telegram_api_base(&state);
    tracing::info!(
        chat_id = %expected_chat_id,
        "Khởi động Telegram bot long-polling cục bộ (R3: 100% độc lập, không server trung gian)"
    );

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(40))
        .build()
        .unwrap_or_default();

    // 1. Lấy thông tin username của Bot
    let me_url = format!("{api_base}/bot{token}/getMe");
    if let Ok(resp) = client.get(&me_url).send().await {
        if let Ok(me_data) = resp.json::<TelegramMeResponse>().await {
            if let Some(bot_user) = me_data.result {
                let mut guard = status.write().await;
                guard.bot_username = bot_user.username;
                guard.active = true;
                tracing::info!(bot = ?guard.bot_username, "Telegram bot kết nối thành công");
            }
        }
    }

    let mut offset: i64 = 0;

    loop {
        let poll_url = format!(
            "{api_base}/bot{token}/getUpdates?offset={offset}&timeout=30"
        );

        match client.get(&poll_url).send().await {
            Ok(resp) => {
                if let Ok(body) = resp.json::<TelegramUpdateResponse>().await {
                    if body.ok {
                        let mut guard = status.write().await;
                        guard.active = true;
                        guard.error = None;
                        guard.poll_count += 1;
                        drop(guard);

                        if let Some(updates) = body.result {
                            for update in updates {
                                offset = update.update_id + 1;

                                if let Some(msg) = update.message {
                                    let incoming_chat_id = msg.chat.id.to_string();

                                    // Xác thực nghiêm ngặt Chat ID: Chỉ phục vụ người dùng chính chủ
                                    if incoming_chat_id != expected_chat_id {
                                        tracing::warn!(
                                            unknown_chat = %incoming_chat_id,
                                            "Từ chối yêu cầu từ Chat ID không khớp TELEGRAM_CHAT_ID"
                                        );
                                        continue;
                                    }

                                    if let Some(text) = msg.text {
                                        let text_clean = text.trim();
                                        tracing::info!(cmd = %text_clean, "Telegram nhận lệnh từ người dùng");

                                        let reply = handle_command(text_clean, &state).await;

                                        // Cập nhật trạng thái
                                        let now_ms = SystemTime::now()
                                            .duration_since(UNIX_EPOCH)
                                            .unwrap_or_default()
                                            .as_millis()
                                            .min(i64::MAX as u128) as i64;

                                        let mut guard = status.write().await;
                                        guard.last_query = Some(text_clean.to_string());
                                        guard.last_query_at_ms = Some(now_ms);
                                        guard.last_reply = Some(reply.clone());
                                        drop(guard);

                                        // Gửi tin nhắn phản hồi
                                        send_telegram_message(
                                            &client,
                                            &api_base,
                                            &token,
                                            &expected_chat_id,
                                            &reply,
                                        )
                                        .await;
                                    }
                                }
                            }
                        }
                    } else {
                        let mut guard = status.write().await;
                        guard.error = Some("Telegram API trả về ok: false".to_string());
                    }
                }
            }
            Err(err) => {
                let sanitized = engine::chain::sanitize_rpc_error(&err.to_string());
                let mut guard = status.write().await;
                guard.error = Some(format!("Lỗi kết nối Telegram API: {sanitized}"));
                drop(guard);

                // Tạm nghỉ trước khi thử lại khi mất mạng
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        }

        // Tạm nghỉ 100ms giữa các vòng lặp long polling
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Xử lý các lệnh tin nhắn 2 chiều từ người dùng.
async fn handle_command(cmd: &str, state: &AppState) -> String {
    let lower = cmd.to_lowercase();
    let command_token = lower.split_whitespace().next().unwrap_or("");
    // Hỗ trợ lệnh có đuôi `@bot_username` (ví dụ `/status@my_bot`)
    let clean_cmd = command_token.split('@').next().unwrap_or(command_token);

    match clean_cmd {
        "/status" => build_status_reply(state).await,
        "/v3" => build_v3_reply(state).await,
        "/pnl" => build_pnl_reply(state).await,
        "/halt" => build_halt_reply(state).await,
        "/resume" => build_resume_reply(state).await,
        "/mode" => {
            let mode = escape_markdown(state.config.mode.as_str());
            let network = escape_markdown(&state.config.network.as_str().to_uppercase());
            format!(
                "⚙️ *CHẾ ĐỘ HOẠT ĐỘNG*\n• Mode: `{mode}`\n• Network: `{network}`\n• Local loopback: `127.0.0.1:{}`",
                state.config.dashboard.port()
            )
        }
        "/ping" => {
            let uptime_s = state.started.elapsed().as_secs();
            let hours = uptime_s / 3600;
            let mins = (uptime_s % 3600) / 60;
            let secs = uptime_s % 60;
            format!(
                "🏓 *PONG!*\n• Trạng thái: Trực tuyến (Online)\n• Thời gian chạy: `{hours}h {mins}m {secs}s`\n• Kết nối API: 100% Khả dụng"
            )
        }
        "/help" | "/start" => {
            "🤖 *ATH BOT — ĐIỀU KHIỂN & TRUY VẤN CỤC BỘ*\n\n\
             Danh sách lệnh hỗ trợ:\n\
             • `/status` — Xem trạng thái hoạt động, mạng, giá và lệnh gần nhất\n\
             • `/v3` — Xem trạng thái chiến lược V3, Armor 3 lớp và vị thế\n\
             • `/pnl` — Xem tổng hợp Equity, PnL đã thực hiện và Win Rate\n\
             • `/halt` — Bật dừng khẩn cấp (ghi file HALT)\n\
             • `/resume` — Gỡ dừng khẩn cấp qua file HALT\n\
             • `/mode` — Xem chế độ bot đang chạy (DRY RUN / PAPER / LIVE)\n\
             • `/ping` — Kiểm tra kết nối và thời gian hoạt động (uptime)\n\
             • `/help` — Hiển thị hướng dẫn này"
                .to_string()
        }
        _ => {
            let safe_cmd = escape_markdown(cmd);
            format!(
                "❓ Lệnh không xác định: `{safe_cmd}`\nGõ `/help` để xem danh sách các lệnh được hỗ trợ."
            )
        }
    }
}

async fn build_v3_reply(state: &AppState) -> String {
    let state_clone = state.clone();
    let (v3_state, source_label) = crate::app::blocking("tg-v3", move || {
        let db_path = state_clone.db_path();
        if db_path.exists() {
            if let Ok(conn) = crate::store::open_read_only(&db_path) {
                if let Ok(st) = engine::db::load_v3_state(&conn) {
                    return (st, "SQLite");
                }
            }
        }
        if let Some(sb) = SupabaseConfig::from_env_map(&state_clone.env) {
            if let Ok(Some(st)) = sb.fetch_v3_state() {
                return (st, "Supabase");
            }
        }
        (V3State::default(), "Default")
    })
    .await
    .unwrap_or_else(|_| (V3State::default(), "Default"));

    let cfg = LegacyRuntimeConfig::from_env(&state.env);
    let pos_label = if v3_state.active {
        format!(
            "OPEN @ `${:.2}` (Peak `${:.2}`, Hard SL `${:.2}`)",
            v3_state.entry_px, v3_state.peak_px, v3_state.hard_sl_px
        )
    } else {
        "CASH SHIELD (100% USDT0)".to_string()
    };
    let equity = v3_state.effective_equity_usd(1_000.0);
    let lock_status = if v3_state.locked_until_h > v3_state.last_bar_h {
        format!(
            "LOCKED ({}h remaining)",
            v3_state.locked_until_h - v3_state.last_bar_h
        )
    } else {
        "ARMED (OK)".to_string()
    };

    format!(
        "🛡 *ATH V3 STRATEGY & ARMOR*\n\n\
         • *Source:* `{}`\n\
         • *Position:* `{}`\n\
         • *Equity:* `${:.2}`\n\
         • *Armor Circuit Breaker:* `{}` (SL streak `{}/{}`)\n\
         • *Hard SL / Trail:* `-{:.1}% / +{:.1}% (-{:.1}%)`\n\
         • *Max Gas Guard:* `${:.3}`",
        escape_markdown(source_label),
        escape_markdown(&pos_label),
        equity,
        escape_markdown(&lock_status),
        v3_state.consec_sl,
        cfg.max_consec_sl,
        cfg.hard_sl_bps / 100.0,
        cfg.trail_activate_bps / 100.0,
        cfg.trail_distance_bps / 100.0,
        cfg.max_gas_usd_per_tx
    )
}

async fn build_pnl_reply(state: &AppState) -> String {
    let state_clone = state.clone();
    let (report_read, db_read) = crate::app::blocking("tg-pnl", move || {
        (
            crate::store::read_report(&state_clone.report_path()),
            crate::store::read_db_snapshot(&state_clone.db_path(), 200),
        )
    })
    .await
    .unwrap_or_default();

    let mode = escape_markdown(state.config.mode.as_str());
    let (init_eq, final_eq, trades_count, wins, losses) = if let Some(rep) = report_read.report {
        (
            rep.initial_equity_usd.unwrap_or(1_000.0),
            rep.final_equity_usd.unwrap_or(1_000.0),
            rep.trades.unwrap_or(0),
            rep.wins.unwrap_or(0),
            rep.losses.unwrap_or(0),
        )
    } else if let Some(snap) = db_read.snapshot {
        let exits: Vec<_> = snap.trades.iter().filter(|t| t.side == "EXIT").collect();
        let sum_pnl: f64 = exits.iter().filter_map(|t| t.realized_pnl_usd).sum();
        let w = exits
            .iter()
            .filter(|t| t.realized_pnl_usd.unwrap_or(0.0) > 0.0)
            .count() as i64;
        let l = exits.len() as i64 - w;
        (1_000.0, (1_000.0 + sum_pnl).max(0.0), exits.len() as i64, w, l)
    } else {
        (1_000.0, 1_000.0, 0, 0, 0)
    };

    let net_pnl = final_eq - init_eq;
    let win_rate = if trades_count > 0 {
        wins as f64 / trades_count as f64 * 100.0
    } else {
        0.0
    };

    format!(
        "💰 *ATH BOT — PnL & EQUITY*\n\n\
         • *Mode:* `{mode}`\n\
         • *Equity:* `${final_eq:.2}` (Initial `${init_eq:.2}`)\n\
         • *Realized PnL:* `${net_pnl:+.2}`\n\
         • *Trades:* `{trades_count}` (Win `{wins}` / Loss `{losses}`)\n\
         • *Win Rate:* `{win_rate:.1}%`"
    )
}

async fn build_halt_reply(state: &AppState) -> String {
    let switch = state.kill_switch();
    match crate::app::blocking("tg-halt", move || switch.engage_halt_file()).await {
        Ok(Ok(wrote)) => {
            if wrote {
                "🛑 *HALT ENGAGED*: Đã ghi file HALT. Bot dừng mở/đóng lệnh tự động ngay lập tức."
                    .to_string()
            } else {
                "🛑 *HALT ACTIVE*: File HALT đã tồn tại từ trước — bot vẫn đang dừng.".to_string()
            }
        }
        Ok(Err(err)) => format!(
            "⚠️ *HALT FAILED*: Không ghi được file HALT: `{}`",
            escape_markdown(&err.to_string())
        ),
        Err(err) => format!(
            "⚠️ *HALT FAILED*: `{}`",
            escape_markdown(&err)
        ),
    }
}

async fn build_resume_reply(state: &AppState) -> String {
    let switch = state.kill_switch();
    match crate::app::blocking("tg-resume", move || switch.release_halt_file()).await {
        Ok(Ok(removed)) => {
            let after = state.kill_switch();
            if after.env_on && after.halted() {
                "🛑 *VẪN ĐANG DỪNG (KILL\\_SWITCH=true)*: Đã kiểm tra file HALT nhưng `.env` đang bật `KILL_SWITCH=true`. Bot không tự gỡ cờ `.env` — hãy sửa `.env` rồi khởi động lại."
                    .to_string()
            } else if removed {
                "🟢 *RESUMED*: Đã xoá file HALT. Bot sẵn sàng hoạt động trở lại.".to_string()
            } else {
                "🟢 *RESUMED*: Không có file HALT — bot đang ở trạng thái hoạt động bình thường."
                    .to_string()
            }
        }
        Ok(Err(err)) => format!(
            "⚠️ *RESUME FAILED*: Không xoá được file HALT: `{}`",
            escape_markdown(&err.to_string())
        ),
        Err(err) => format!(
            "⚠️ *RESUME FAILED*: `{}`",
            escape_markdown(&err)
        ),
    }
}

/// Dựng nội dung phản hồi chi tiết cho lệnh `/status`.
async fn build_status_reply(state: &AppState) -> String {
    let mode = state.config.mode.as_str();
    let network = state.config.network;
    let net_name = match network {
        engine::config::Network::Arbitrum => "Arbitrum One (42161)",
        engine::config::Network::Solana => "Solana Mainnet (SOL)",
    };

    let kill_switch = state.kill_switch();
    let is_halted = kill_switch.halted();
    let operational_state = if is_halted {
        "🛑 ĐÃ DỪNG (HALTED)"
    } else {
        "🟢 ĐANG HOẠT ĐỘNG (RUNNING)"
    };

    let uptime_s = state.started.elapsed().as_secs();
    let hours = uptime_s / 3600;
    let mins = (uptime_s % 3600) / 60;
    let secs = uptime_s % 60;

    // Đọc feed giá hiện tại qua spawn_blocking (tránh block_on lồng trong async context)
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(i64::MAX as u128) as i64;
    let feeds = Arc::clone(&state.feeds);
    let consensus = tokio::task::spawn_blocking(move || feeds.consensus_mid(100.0, now_ms))
        .await
        .ok();
    let price_str = match consensus.as_ref().and_then(|c| c.price) {
        Some(p) => format!("${:.2} USD", p),
        None => "Đang cập nhật...".to_string(),
    };

    // Đọc số liệu gần nhất từ SQLite / disk qua spawn_blocking
    let db_path = state.db_path();
    let db_read = tokio::task::spawn_blocking(move || crate::store::read_db_snapshot(&db_path, 10))
        .await
        .unwrap_or_default();
    let trades_count = db_read.snapshot.as_ref().map(|s| s.trades.len() as i64).unwrap_or(0);
    let pending_tx = db_read.snapshot.as_ref().map(|s| s.pending_tx_count).unwrap_or(0);

    let native_sym = network.native_symbol();

    format!(
        "📊 *ATH BOT — BÁO CÁO TRẠNG THÁI*\n\n\
         • *Trạng thái:* {}\n\
         • *Chế độ:* `{}`\n\
         • *Mạng:* `{}`\n\
         • *Tài sản:* `{}`\n\
         • *Giá đồng thuận:* `{}`\n\
         • *Lệnh đang chờ (Tx):* `{}`\n\
         • *Tổng giao dịch:* `{}`\n\
         • *Uptime:* `{}h {}m {}s`\n\
         • *Kết nối:* `OK (127.0.0.1:{})`\n\n\
         _Cập nhật lúc: {}_",
        operational_state,
        escape_markdown(mode),
        escape_markdown(net_name),
        escape_markdown(native_sym),
        escape_markdown(&price_str),
        pending_tx,
        trades_count,
        hours,
        mins,
        secs,
        state.config.dashboard.port(),
        chrono_like_time(now_ms)
    )
}

fn chrono_like_time(ms: i64) -> String {
    let s = ms / 1000;
    let secs = s % 60;
    let mins = (s / 60) % 60;
    let hours = (s / 3600) % 24;
    format!("{:02}:{:02}:{:02} UTC", hours, mins, secs)
}

/// Gửi tin nhắn qua Telegram Bot API `sendMessage`.
async fn send_telegram_message(
    client: &reqwest::Client,
    api_base: &str,
    token: &str,
    chat_id: &str,
    text: &str,
) {
    let url = format!("{api_base}/bot{token}/sendMessage");
    let payload = json!({
        "chat_id": chat_id,
        "text": text,
        "parse_mode": "Markdown",
        "disable_web_page_preview": true,
    });

    match client.post(&url).json(&payload).send().await {
        Ok(resp) if !resp.status().is_success() => {
            tracing::warn!(status = resp.status().as_u16(), "Telegram sendMessage không thành công");
        }
        Err(err) => {
            tracing::error!(error = %engine::chain::sanitize_rpc_error(&err.to_string()), "Không gửi được tin nhắn Telegram");
        }
        Ok(_) => {}
    }
}

/// Proactive push alert helper for V3 worker events (`BUY`, `TRAILING_STOP`, `HARD_STOP_LOSS`, `MACRO_TREND_BREAK`, `Circuit Breaker`).
pub async fn send_push_alert(state: &AppState, text: &str) {
    let (Some(token), Some(chat_id)) = (
        env_or_process(state, "TELEGRAM_BOT_TOKEN"),
        env_or_process(state, "TELEGRAM_CHAT_ID"),
    ) else {
        return;
    };

    let api_base = telegram_api_base(state);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap_or_default();
    send_telegram_message(&client, &api_base, &token, &chat_id, text).await;
}

/// Handler endpoint `GET /api/telegram/status`: Trả về trạng thái hoạt động của Telegram bot.
pub async fn telegram_status_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if let Some(deny) = require_token(&state, &headers) {
        return deny;
    }

    let guard = state.telegram_status.read().await;
    ok_json(json!({
        "enabled": guard.enabled,
        "active": guard.active,
        "chatId": guard.chat_id,
        "botUsername": guard.bot_username,
        "lastQuery": guard.last_query,
        "lastQueryAtMs": guard.last_query_at_ms,
        "lastReply": guard.last_reply,
        "pollCount": guard.poll_count,
        "error": guard.error,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn test_telegram_status_default() {
        let status = TelegramBotStatus::default();
        assert!(!status.enabled);
        assert!(!status.active);
        assert_eq!(status.poll_count, 0);
    }

    #[tokio::test]
    async fn test_handle_command_help_and_ping() {
        // Mock state
        let dummy_env = [
            "MODE=PAPER",
            "DASHBOARD_HOST=127.0.0.1",
            "DASHBOARD_PORT=8787",
            "DASHBOARD_AUTH_TOKEN=test-token",
            "NETWORK=solana",
            "CHAIN_ID=solana-mainnet",
        ]
        .join("\n");
        let cfg = engine::config::load_from_env_text(&dummy_env).unwrap();
        let feeds = Arc::new(crate::feeds::Feeds::new().unwrap());
        let reader = Arc::new(crate::offline::OfflineChainReader::new("offline", "test"));
        let mut map = std::collections::BTreeMap::new();
        map.insert("MODE".to_string(), "PAPER".to_string());
        map.insert("NETWORK".to_string(), "solana".to_string());

        let state = AppState {
            token: "test-token".to_string(),
            config: cfg,
            env: Arc::new(map),
            reader,
            failover: None,
            feeds,
            base_dir: Arc::new(std::path::PathBuf::from(".")),
            dist_dir: Arc::new(std::path::PathBuf::from(".")),
            started: Instant::now(),
            started_ms: 1000,
            chain_note: None,
            cache: Arc::new(crate::app::ApiCache::new()),
            telegram_status: Arc::new(RwLock::new(TelegramBotStatus::default())),
            cloud_mode: false,
            license: Arc::new(RwLock::new(crate::license::LicenseInfo::trial_default(false))),
            runtime_v3: Arc::new(RwLock::new(crate::app::V3RuntimeOverrides::from_env_map(&std::collections::BTreeMap::new()))),
            arbitrum_allowlist: None,
            solana_allowlist: None,
            solana_client: None,
            solana_note: None,
            arbitrum_nonce_lane: Arc::new(std::sync::Mutex::new(None)),
            wfo_job: Arc::new(RwLock::new(None)),
            worker_wakeup: Arc::new(tokio::sync::Notify::new()),
            env_path: None,
            security: Arc::new(std::sync::RwLock::new(crate::security::SecurityStatus::default())),
            auth: Arc::new(std::sync::Mutex::new(crate::auth::AuthState::default())),
            mutation_rate: Arc::new(std::sync::Mutex::new(crate::app::MutationRateLimiter::default())),
            auth_exchange_rate: Arc::new(std::sync::Mutex::new(crate::app::MutationRateLimiter::default())),
        };

        let help = handle_command("/help", &state).await;
        assert!(help.contains("/status"));
        assert!(help.contains("/help"));

        let ping = handle_command("/ping", &state).await;
        assert!(ping.contains("PONG"));

        let mode = handle_command("/mode", &state).await;
        assert!(mode.contains("PAPER"));
        assert!(mode.contains("SOLANA"));

        let status = handle_command("/status", &state).await;
        assert!(status.contains("Solana"));
        assert!(status.contains("PAPER"));
    }

    #[tokio::test]
    async fn test_handle_command_v3_pnl_halt_resume_and_markdown_escape() {
        let dir = std::env::temp_dir().join(format!("ath-tg-cmd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let env_text = format!(
            "MODE=PAPER\r\nDASHBOARD_HOST=127.0.0.1\r\nDASHBOARD_PORT=8787\r\nDASHBOARD_AUTH_TOKEN=test-token\r\nDATA_DIR={}\r\nHALT_FILE={}\r\n",
            dir.join("data").display(),
            dir.join("data").join("HALT").display()
        );
        let cfg = engine::config::load_from_env_text(&env_text).unwrap();
        let env = Arc::new(engine::config::parse_env(&env_text));

        // Seed SQLite V3State + paper-summary.json
        let db_path = dir.join("data").join("argx.db");
        let conn = engine::db::open_file(&db_path).unwrap();
        engine::db::migrate(&conn).unwrap();
        let v3_st = V3State {
            active: true,
            entry_px: 2500.0,
            peak_px: 2620.0,
            hard_sl_px: 2412.5,
            equity_usd: 1125.5,
            ..Default::default()
        };
        engine::db::save_v3_state(&conn, &v3_st, 1_000).unwrap();
        drop(conn);
        std::fs::write(
            dir.join("data").join("paper-summary.json"),
            r#"{"mode":"PAPER","initialEquityUsd":1000.0,"finalEquityUsd":1125.5,"trades":2,"wins":2,"losses":0}"#,
        )
        .unwrap();

        let state = AppState {
            token: "test-token".to_string(),
            config: cfg,
            env,
            reader: Arc::new(crate::offline::OfflineChainReader::new("offline", "test")),
            failover: None,
            feeds: Arc::new(crate::feeds::Feeds::new().unwrap()),
            base_dir: Arc::new(dir.clone()),
            dist_dir: Arc::new(dir.clone()),
            started: Instant::now(),
            started_ms: 1000,
            chain_note: None,
            cache: Arc::new(crate::app::ApiCache::new()),
            telegram_status: Arc::new(RwLock::new(TelegramBotStatus::default())),
            cloud_mode: false,
            license: Arc::new(RwLock::new(crate::license::LicenseInfo::trial_default(false))),
            runtime_v3: Arc::new(RwLock::new(crate::app::V3RuntimeOverrides::from_env_map(&std::collections::BTreeMap::new()))),
            arbitrum_allowlist: None,
            solana_allowlist: None,
            solana_client: None,
            solana_note: None,
            arbitrum_nonce_lane: Arc::new(std::sync::Mutex::new(None)),
            wfo_job: Arc::new(RwLock::new(None)),
            worker_wakeup: Arc::new(tokio::sync::Notify::new()),
            env_path: None,
            security: Arc::new(std::sync::RwLock::new(crate::security::SecurityStatus::default())),
            auth: Arc::new(std::sync::Mutex::new(crate::auth::AuthState::default())),
            mutation_rate: Arc::new(std::sync::Mutex::new(crate::app::MutationRateLimiter::default())),
            auth_exchange_rate: Arc::new(std::sync::Mutex::new(crate::app::MutationRateLimiter::default())),
        };

        let v3 = handle_command("/v3", &state).await;
        assert!(v3.contains("ATH V3 STRATEGY"), "{v3}");
        assert!(v3.contains("2500.00"), "{v3}");
        assert!(v3.contains("1125.50"), "{v3}");

        let pnl = handle_command("/pnl", &state).await;
        assert!(pnl.contains("1125.50"), "{pnl}");
        assert!(pnl.contains("+125.50"), "{pnl}");
        assert!(pnl.contains("100.0%"), "{pnl}");

        let help = handle_command("/help", &state).await;
        for cmd in ["/v3", "/pnl", "/halt", "/resume"] {
            assert!(help.contains(cmd), "missing {cmd}");
        }

        let halt_reply = handle_command("/halt", &state).await;
        assert!(halt_reply.contains("HALT ENGAGED"), "{halt_reply}");
        assert!(state.kill_switch().halted());

        let resume_reply = handle_command("/resume", &state).await;
        assert!(resume_reply.contains("RESUMED"), "{resume_reply}");
        assert!(!state.kill_switch().halted());

        // With KILL_SWITCH=true in .env, /resume must warn and remain halted
        let ks_text = format!("{env_text}KILL_SWITCH=true\r\n");
        let mut ks_state = state.clone();
        ks_state.config = engine::config::load_from_env_text(&ks_text).unwrap();
        ks_state.env = Arc::new(engine::config::parse_env(&ks_text));
        let ks_resume = handle_command("/resume", &ks_state).await;
        assert!(ks_resume.contains("KILL\\_SWITCH=true"), "{ks_resume}");
        assert!(ks_state.kill_switch().halted());

        let unknown = handle_command("/bad_cmd*with[chars`", &state).await;
        assert!(unknown.contains(r"\_"), "{unknown}");
        assert!(unknown.contains(r"\*"), "{unknown}");
        assert!(unknown.contains(r"\["), "{unknown}");
        assert!(unknown.contains(r"\`"), "{unknown}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn test_telegram_chat_id_lock_and_push_alert_mock_http() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::sync::Mutex;

        let dir = std::env::temp_dir().join(format!("ath-tg-http-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let sent_msgs: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let sent_srv = Arc::clone(&sent_msgs);
        let poll_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let poll_srv = Arc::clone(&poll_count);

        let srv_handle = std::thread::spawn(move || {
            loop {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    continue;
                }
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let first_line = req.lines().next().unwrap_or("");
                let target = first_line.split_whitespace().nth(1).unwrap_or("/");
                if target == "/__stop" {
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                    break;
                }

                let body_str = req.split("\r\n\r\n").nth(1).unwrap_or("");
                let resp_body = if target.ends_with("/getMe") {
                    json!({"ok": true, "result": {"id": 1, "username": "mock_bot", "first_name": "Mock"}}).to_string()
                } else if target.contains("/getUpdates") {
                    let idx = poll_srv.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    if idx == 0 {
                        // One unauthorized chat_id + one authorized chat_id
                        json!({
                            "ok": true,
                            "result": [
                                {"update_id": 1, "message": {"message_id": 10, "chat": {"id": 999888}, "text": "/halt"}},
                                {"update_id": 2, "message": {"message_id": 11, "chat": {"id": 777001}, "text": "/v3"}}
                            ]
                        })
                        .to_string()
                    } else {
                        json!({"ok": true, "result": []}).to_string()
                    }
                } else if target.ends_with("/sendMessage") {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(body_str) {
                        let cid = v["chat_id"].as_str().unwrap_or("").to_string();
                        let txt = v["text"].as_str().unwrap_or("").to_string();
                        sent_srv.lock().unwrap().push((cid, txt));
                    }
                    json!({"ok": true, "result": {"message_id": 99}}).to_string()
                } else {
                    json!({"ok": false}).to_string()
                };

                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let env_text = format!(
            "MODE=PAPER\r\nDASHBOARD_HOST=127.0.0.1\r\nDASHBOARD_PORT=8787\r\nDASHBOARD_AUTH_TOKEN=test-token\r\nDATA_DIR={}\r\nHALT_FILE={}\r\nTELEGRAM_API_BASE=http://{addr}\r\nTELEGRAM_BOT_TOKEN=999:mock-secret\r\nTELEGRAM_CHAT_ID=777001\r\n",
            dir.join("data").display(),
            dir.join("data").join("HALT").display()
        );
        let cfg = engine::config::load_from_env_text(&env_text).unwrap();
        let env = Arc::new(engine::config::parse_env(&env_text));
        let mut state = AppState {
            token: "test-token".to_string(),
            config: cfg,
            env,
            reader: Arc::new(crate::offline::OfflineChainReader::new("offline", "test")),
            failover: None,
            feeds: Arc::new(crate::feeds::Feeds::new().unwrap()),
            base_dir: Arc::new(dir.clone()),
            dist_dir: Arc::new(dir.clone()),
            started: Instant::now(),
            started_ms: 1000,
            chain_note: None,
            cache: Arc::new(crate::app::ApiCache::new()),
            telegram_status: Arc::new(RwLock::new(TelegramBotStatus::default())),
            cloud_mode: false,
            license: Arc::new(RwLock::new(crate::license::LicenseInfo::trial_default(false))),
            runtime_v3: Arc::new(RwLock::new(crate::app::V3RuntimeOverrides::from_env_map(&std::collections::BTreeMap::new()))),
            arbitrum_allowlist: None,
            solana_allowlist: None,
            solana_client: None,
            solana_note: None,
            arbitrum_nonce_lane: Arc::new(std::sync::Mutex::new(None)),
            wfo_job: Arc::new(RwLock::new(None)),
            worker_wakeup: Arc::new(tokio::sync::Notify::new()),
            env_path: None,
            security: Arc::new(std::sync::RwLock::new(crate::security::SecurityStatus::default())),
            auth: Arc::new(std::sync::Mutex::new(crate::auth::AuthState::default())),
            mutation_rate: Arc::new(std::sync::Mutex::new(crate::app::MutationRateLimiter::default())),
            auth_exchange_rate: Arc::new(std::sync::Mutex::new(crate::app::MutationRateLimiter::default())),
        };
        let tg_status = init_telegram_bot(&state);
        state.telegram_status = tg_status;

        // Wait up to 3s for poller to process batch 0
        for _ in 0..30 {
            if !sent_msgs.lock().unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert!(!state.halt_file().exists(), "unauthorized chat_id /halt must be ignored");
        {
            let msgs = sent_msgs.lock().unwrap();
            assert_eq!(msgs.len(), 1);
            assert_eq!(msgs[0].0, "777001");
            assert!(msgs[0].1.contains("ATH V3 STRATEGY"));
        }

        send_push_alert(&state, "🟢 *ATH V3 BUY* (PAPER)").await;
        {
            let msgs = sent_msgs.lock().unwrap();
            assert_eq!(msgs.len(), 2);
            assert!(msgs[1].1.contains("ATH V3 BUY"));
        }

        // Missing token -> safe no-op
        let mut no_tok_env = (*state.env).clone();
        no_tok_env.remove("TELEGRAM_BOT_TOKEN");
        state.env = Arc::new(no_tok_env);
        send_push_alert(&state, "should_not_send").await;
        assert_eq!(sent_msgs.lock().unwrap().len(), 2);

        if let Ok(mut s) = std::net::TcpStream::connect(addr) {
            let _ = s.write_all(b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        }
        let _ = srv_handle.join();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
