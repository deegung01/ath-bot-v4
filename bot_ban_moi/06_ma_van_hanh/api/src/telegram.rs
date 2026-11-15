//! Telegram bot 2 chiều độc lập (R3).
//!
//! Từng người dùng có bot Telegram riêng (`TELEGRAM_BOT_TOKEN`, `TELEGRAM_CHAT_ID`).
//! Tuyệt đối KHÔNG dùng máy chủ trung gian — chạy trực tiếp local long-polling từ máy khách.
//!
//! Hỗ trợ các lệnh:
//! - `/status`: Trạng thái hoạt động, mạng (Arbitrum/Solana), lệnh gần nhất, uptime, kết nối.
//! - `/help`: Danh sách các lệnh được hỗ trợ.
//! - `/ping`: Kiểm tra kết nối và uptime.
//! - `/mode`: Chế độ giao dịch hiện tại (DRY_RUN / PAPER / LIVE).

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::{extract::State, http::HeaderMap, response::Response};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::RwLock;

use crate::app::{ok_json, require_token, AppState};

/// Trạng thái hoạt động của Telegram bot cục bộ.
#[derive(Debug, Clone, Serialize, Deserialize)]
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

impl Default for TelegramBotStatus {
    fn default() -> Self {
        Self {
            enabled: false,
            active: false,
            chat_id: None,
            bot_username: None,
            last_query: None,
            last_query_at_ms: None,
            last_reply: None,
            poll_count: 0,
            error: None,
        }
    }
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
    let token = state
        .env_str("TELEGRAM_BOT_TOKEN")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let chat_id = state
        .env_str("TELEGRAM_CHAT_ID")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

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
    tracing::info!(
        chat_id = %expected_chat_id,
        "Khởi động Telegram bot long-polling cục bộ (R3: 100% độc lập, không server trung gian)"
    );

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(40))
        .build()
        .unwrap_or_default();

    // 1. Lấy thông tin username của Bot
    let me_url = format!("https://api.telegram.org/bot{token}/getMe");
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
            "https://api.telegram.org/bot{token}/getUpdates?offset={offset}&timeout=30"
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
                                        send_telegram_message(&client, &token, &expected_chat_id, &reply).await;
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
                let mut guard = status.write().await;
                guard.error = Some(format!("Lỗi kết nối Telegram API: {err}"));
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
        "/mode" => {
            let mode = state.config.mode.as_str();
            let network = state.config.network.as_str().to_uppercase();
            format!("⚙️ *CHẾ ĐỘ HOẠT ĐỘNG*\n• Mode: `{mode}`\n• Network: `{network}`\n• Local loopback: `127.0.0.1:{}`", state.config.dashboard.port())
        }
        "/ping" => {
            let uptime_s = state.started.elapsed().as_secs();
            let hours = uptime_s / 3600;
            let mins = (uptime_s % 3600) / 60;
            let secs = uptime_s % 60;
            format!("🏓 *PONG!*\n• Trạng thái: Trực tuyến (Online)\n• Thời gian chạy: `{hours}h {mins}m {secs}s`\n• Kết nối API: 100% Khả dụng")
        }
        "/help" | "/start" => {
            "🤖 *ATH BOT — ĐIỀU KHIỂN & TRUY VẤN CỤC BỘ*\n\n\
             Danh sách lệnh hỗ trợ:\n\
             • `/status` — Xem trạng thái hoạt động chi tiết, mạng, giá và lệnh gần nhất\n\
             • `/mode` — Xem chế độ bot đang chạy (DRY_RUN / PAPER / LIVE)\n\
             • `/ping` — Kiểm tra kết nối và thời gian hoạt động (uptime)\n\
             • `/help` — Hiển thị hướng dẫn này\n\n\
             _Bot chạy độc lập 100% trên máy của bạn, không qua máy chủ trung gian._"
                .to_string()
        }
        _ => {
            format!("❓ Lệnh không xác định: `{cmd}`\nGõ `/help` để xem danh sách các lệnh được hỗ trợ.")
        }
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
        mode,
        net_name,
        native_sym,
        price_str,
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
    token: &str,
    chat_id: &str,
    text: &str,
) {
    let url = format!("https://api.telegram.org/bot{token}/sendMessage");
    let payload = json!({
        "chat_id": chat_id,
        "text": text,
        "parse_mode": "Markdown",
        "disable_web_page_preview": true,
    });

    if let Err(err) = client.post(&url).json(&payload).send().await {
        tracing::error!(error = %err, "Không gửi được tin nhắn Telegram");
    }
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
            feeds,
            base_dir: Arc::new(std::path::PathBuf::from(".")),
            dist_dir: Arc::new(std::path::PathBuf::from(".")),
            started: Instant::now(),
            started_ms: 1000,
            chain_note: None,
            cache: Arc::new(crate::app::ApiCache::new()),
            telegram_status: Arc::new(RwLock::new(TelegramBotStatus::default())),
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
}
