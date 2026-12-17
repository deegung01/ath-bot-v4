//! Minimalist Supabase PostgREST client for Cloud Edition (`v3_state`, `bot_events`).
//!
//! Zero new dependencies: reuses `reqwest::blocking::Client` (called only inside `spawn_blocking`).

use std::collections::BTreeMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use engine::chain::sanitize_rpc_error;
use engine::db::TradeRecord;
use engine::v3_engine::V3State;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotInstanceRow {
    pub instance_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license_key: Option<String>,
    pub name: String,
    pub deployment_mode: String,
    pub network: String,
    pub execution_mode: String,
    pub last_heartbeat_ms: Option<i64>,
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct SupabaseConfig {
    pub url: String,
    pub service_role_key: String,
}

fn pick_env(env: &BTreeMap<String, String>, key: &str) -> Option<String> {
    env.get(key)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::env::var(key)
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
}

pub(crate) fn format_utc_rfc3339(now_ms: i64) -> String {
    let secs = now_ms.max(0) / 1000;
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let hour = sod / 3600;
    let min = (sod % 3600) / 60;
    let sec = sod % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}Z")
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(i64::MAX as u128) as i64
}

impl SupabaseConfig {
    /// Load Supabase config from `AppState.env` first, falling back to process environment variables.
    pub fn from_env_map(env: &BTreeMap<String, String>) -> Option<Self> {
        let url = pick_env(env, "SUPABASE_URL")?
            .trim_end_matches('/')
            .to_string();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return None;
        }
        let key = pick_env(env, "SUPABASE_SERVICE_ROLE_KEY")?;
        Some(Self {
            url,
            service_role_key: key,
        })
    }

    /// Load Supabase config from process environment variables (`SUPABASE_URL`, `SUPABASE_SERVICE_ROLE_KEY`).
    #[allow(dead_code)]
    pub fn from_env() -> Option<Self> {
        Self::from_env_map(&BTreeMap::new())
    }

    fn client() -> Result<reqwest::blocking::Client, String> {
        reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(6))
            .build()
            .map_err(|e| format!("supabase_client_err: {e}"))
    }

    /// Fetch `V3State` from `public.v3_state` (`id = 1`).
    pub fn fetch_v3_state(&self) -> Result<Option<V3State>, String> {
        let client = Self::client()?;
        let endpoint = format!("{}/rest/v1/v3_state?id=eq.1&select=state_json", self.url);
        let resp = client
            .get(&endpoint)
            .header("apikey", &self.service_role_key)
            .header("Authorization", format!("Bearer {}", self.service_role_key))
            .send()
            .map_err(|e| format!("supabase_get_err: {}", sanitize_rpc_error(&e.to_string())))?;

        if !resp.status().is_success() {
            return Err(format!("supabase_http_{}", resp.status().as_u16()));
        }

        let rows: Vec<Value> = resp
            .json()
            .map_err(|e| format!("supabase_json_err: {e}"))?;
        let Some(first) = rows.first() else {
            return Ok(None);
        };
        let state_val = first
            .get("state_json")
            .ok_or_else(|| "supabase_missing_state_json".to_string())?;
        let parsed: V3State = serde_json::from_value(state_val.clone())
            .map_err(|e| format!("supabase_state_parse: {e}"))?;
        Ok(Some(parsed))
    }

    /// Upsert `V3State` into `public.v3_state` (`id = 1`).
    pub fn upsert_v3_state(&self, state: &V3State) -> Result<(), String> {
        let client = Self::client()?;
        let endpoint = format!("{}/rest/v1/v3_state", self.url);
        let body = json!({
            "id": 1,
            "state_json": state,
            "updated_at": format_utc_rfc3339(now_ms()),
        });
        let resp = client
            .post(&endpoint)
            .header("apikey", &self.service_role_key)
            .header("Authorization", format!("Bearer {}", self.service_role_key))
            .header("Prefer", "resolution=merge-duplicates")
            .json(&body)
            .send()
            .map_err(|e| format!("supabase_post_err: {}", sanitize_rpc_error(&e.to_string())))?;

        if !resp.status().is_success() {
            return Err(format!("supabase_http_{}", resp.status().as_u16()));
        }
        Ok(())
    }

    /// Upsert a filled trade leg into `public.trades` matching `cloud/supabase/schema.sql`.
    pub fn upsert_trade(&self, t: &TradeRecord) -> Result<(), String> {
        let client = Self::client()?;
        let endpoint = format!("{}/rest/v1/trades", self.url);
        let body = json!({
            "trade_id": t.trade_id,
            "cycle_id": t.cycle_id,
            "intent_id": t.intent_id,
            "tx_hash": t.tx_hash,
            "side": t.side,
            "at_ms": t.at_ms,
            "amount_in": t.amount_in,
            "amount_out": t.amount_out,
            "amount_in_symbol": t.amount_in_symbol,
            "amount_out_symbol": t.amount_out_symbol,
            "fill_price_usd": t.fill_price_usd,
            "value_usd": t.value_usd,
            "pool_fee_bps": t.pool_fee_bps,
            "gas_usd": t.gas_usd,
            "realized_pnl_usd": t.realized_pnl_usd,
            "mode": t.mode,
            "note": t.note,
        });
        let resp = client
            .post(&endpoint)
            .header("apikey", &self.service_role_key)
            .header("Authorization", format!("Bearer {}", self.service_role_key))
            .header("Prefer", "resolution=merge-duplicates")
            .json(&body)
            .send()
            .map_err(|e| format!("supabase_trade_err: {}", sanitize_rpc_error(&e.to_string())))?;

        if !resp.status().is_success() {
            return Err(format!("supabase_http_{}", resp.status().as_u16()));
        }
        Ok(())
    }

    /// Append a structured event to `public.bot_events`.
    pub fn log_event(&self, at_ms: i64, event: &str, payload: Value) -> Result<(), String> {
        let client = Self::client()?;
        let endpoint = format!("{}/rest/v1/bot_events", self.url);
        let body = json!({
            "at_ms": at_ms,
            "event": event,
            "payload": payload,
        });
        let resp = client
            .post(&endpoint)
            .header("apikey", &self.service_role_key)
            .header("Authorization", format!("Bearer {}", self.service_role_key))
            .json(&body)
            .send()
            .map_err(|e| format!("supabase_event_err: {}", sanitize_rpc_error(&e.to_string())))?;

        if !resp.status().is_success() {
            return Err(format!("supabase_http_{}", resp.status().as_u16()));
        }
        Ok(())
    }

    /// Best-effort upsert V4 `pair_states` row (`public.pair_states`, conflict on `network,pair`).
    pub fn upsert_pair_state(
        &self,
        network: &str,
        pair: &str,
        state_json: &Value,
        updated_ms: i64,
    ) -> Result<(), String> {
        let client = Self::client()?;
        let endpoint = format!("{}/rest/v1/pair_states?on_conflict=network,pair", self.url);
        let body = json!({
            "network": network.trim().to_ascii_lowercase(),
            "pair": pair.trim().to_ascii_uppercase(),
            "state_json": state_json,
            "updated_ms": updated_ms,
        });
        let resp = client
            .post(&endpoint)
            .header("apikey", &self.service_role_key)
            .header("Authorization", format!("Bearer {}", self.service_role_key))
            .header("Prefer", "resolution=merge-duplicates")
            .json(&body)
            .send()
            .map_err(|e| format!("supabase_pair_state_err: {}", sanitize_rpc_error(&e.to_string())))?;

        if !resp.status().is_success() {
            return Err(format!("supabase_http_{}", resp.status().as_u16()));
        }
        Ok(())
    }

    /// Best-effort upsert V4 order FSM row into `public.orders`.
    pub fn upsert_order(&self, o: &engine::db::OrderRow) -> Result<(), String> {
        let client = Self::client()?;
        let endpoint = format!("{}/rest/v1/orders?on_conflict=id", self.url);
        let body = json!({
            "id": o.id,
            "client_order_id": o.client_order_id,
            "network": o.network,
            "pair": o.pair,
            "side": o.side,
            "status": o.status,
            "amount_in": o.amount_in,
            "min_amount_out": o.min_amount_out,
            "amount_out": o.amount_out,
            "tx_hash": o.tx_hash,
            "fee_tier": o.fee_tier,
            "nonce": o.nonce,
            "last_valid_block_height": o.last_valid_block_height,
            "error_code": o.error_code,
            "error_message": o.error_message,
            "created_ms": o.created_ms,
            "updated_ms": o.updated_ms,
        });
        let resp = client
            .post(&endpoint)
            .header("apikey", &self.service_role_key)
            .header("Authorization", format!("Bearer {}", self.service_role_key))
            .header("Prefer", "resolution=merge-duplicates")
            .json(&body)
            .send()
            .map_err(|e| format!("supabase_order_err: {}", sanitize_rpc_error(&e.to_string())))?;

        if !resp.status().is_success() {
            return Err(format!("supabase_http_{}", resp.status().as_u16()));
        }
        Ok(())
    }

    /// Upsert a bot instance heartbeat into `public.bot_instances` (Zero-Port Remote Monitor).
    pub fn upsert_bot_instance(&self, row: &BotInstanceRow) -> Result<(), String> {
        let client = Self::client()?;
        let endpoint = format!("{}/rest/v1/bot_instances", self.url);
        let resp = client
            .post(&endpoint)
            .header("apikey", &self.service_role_key)
            .header("Authorization", format!("Bearer {}", self.service_role_key))
            .header("Prefer", "resolution=merge-duplicates")
            .json(row)
            .send()
            .map_err(|e| format!("supabase_instance_err: {}", sanitize_rpc_error(&e.to_string())))?;

        if !resp.status().is_success() {
            return Err(format!("supabase_http_{}", resp.status().as_u16()));
        }
        Ok(())
    }

    /// Fetch recent bot instances from `public.bot_instances` for remote monitoring.
    pub fn list_bot_instances(&self) -> Result<Vec<BotInstanceRow>, String> {
        let client = Self::client()?;
        let endpoint = format!(
            "{}/rest/v1/bot_instances?select=instance_id,license_key,name,deployment_mode,network,execution_mode,last_heartbeat_ms,status&order=last_heartbeat_ms.desc&limit=20",
            self.url
        );
        let resp = client
            .get(&endpoint)
            .header("apikey", &self.service_role_key)
            .header("Authorization", format!("Bearer {}", self.service_role_key))
            .send()
            .map_err(|e| format!("supabase_list_instances_err: {}", sanitize_rpc_error(&e.to_string())))?;

        if !resp.status().is_success() {
            return Err(format!("supabase_http_{}", resp.status().as_u16()));
        }
        resp.json::<Vec<BotInstanceRow>>()
            .map_err(|e| format!("supabase_instances_json_err: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    #[test]
    fn from_env_map_precedence_and_url_validation() {
        let mut map = BTreeMap::new();
        assert!(SupabaseConfig::from_env_map(&map).is_none());

        map.insert(
            "SUPABASE_URL".to_string(),
            "https://demo.supabase.co/".to_string(),
        );
        assert!(SupabaseConfig::from_env_map(&map).is_none());

        map.insert(
            "SUPABASE_SERVICE_ROLE_KEY".to_string(),
            "sb_secret_123".to_string(),
        );
        let cfg = SupabaseConfig::from_env_map(&map).expect("valid config");
        assert_eq!(cfg.url, "https://demo.supabase.co");
        assert_eq!(cfg.service_role_key, "sb_secret_123");

        map.insert("SUPABASE_URL".to_string(), "ftp://bad.example".to_string());
        assert!(SupabaseConfig::from_env_map(&map).is_none());
    }

    #[test]
    fn utc_rfc3339_formatting_is_exact() {
        assert_eq!(format_utc_rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc_rfc3339(1_762_012_800_000), "2025-11-01T16:00:00Z");
    }

    #[test]
    fn mock_supabase_upsert_state_trade_event_and_fetch() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let captured: Arc<Mutex<Vec<(String, String, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let captured_srv = Arc::clone(&captured);

        let handle = std::thread::spawn(move || {
            for idx in 0..5 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap();
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let first_line = req.lines().next().unwrap_or("").to_string();
                let body = req.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
                captured_srv
                    .lock()
                    .unwrap()
                    .push((first_line.clone(), req.clone(), body));

                let (status, resp_body) = if idx == 4 {
                    ("503 Service Unavailable", r#"{"message":"down"}"#)
                } else if first_line.starts_with("GET /rest/v1/v3_state") {
                    (
                        "200 OK",
                        r#"[{"state_json":{"active":true,"entry_px":2500.0,"peak_px":2600.0,"hard_sl_px":2412.5,"consec_sl":0,"locked_until_h":0,"cooldown_until_h":0,"last_bar_h":500,"equity_usd":1020.0,"entry_notional_usd":950.0,"open_cycle_id":"v3-500"}}]"#,
                    )
                } else {
                    ("201 Created", "[]")
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                stream.write_all(resp.as_bytes()).unwrap();
            }
        });

        let sb = SupabaseConfig {
            url: format!("http://{addr}"),
            service_role_key: "sb_test_key_do_not_leak".to_string(),
        };
        let st = V3State {
            active: true,
            entry_px: 2500.0,
            peak_px: 2600.0,
            hard_sl_px: 2412.5,
            last_bar_h: 500,
            equity_usd: 1020.0,
            entry_notional_usd: 950.0,
            open_cycle_id: Some("v3-500".to_string()),
            ..Default::default()
        };
        sb.upsert_v3_state(&st).unwrap();
        let fetched = sb.fetch_v3_state().unwrap().unwrap();
        assert_eq!(fetched.entry_px, 2500.0);
        assert_eq!(fetched.last_bar_h, 500);

        let tr = TradeRecord {
            trade_id: "v3-500-BUY".to_string(),
            cycle_id: Some("v3-500".to_string()),
            intent_id: None,
            tx_hash: None,
            side: "BUY".to_string(),
            at_ms: 1_762_012_800_000,
            amount_in: Some("950000000".to_string()),
            amount_out: Some("380000000000000000".to_string()),
            amount_in_symbol: Some("USDT0".to_string()),
            amount_out_symbol: Some("WETH".to_string()),
            fill_price_usd: Some(2500.0),
            value_usd: Some(950.0),
            pool_fee_bps: Some(5.0),
            gas_usd: Some(0.008),
            realized_pnl_usd: None,
            mode: "PAPER".to_string(),
            note: Some("V3 PAPER BUY".to_string()),
        };
        sb.upsert_trade(&tr).unwrap();
        sb.log_event(1_762_012_800_000, "V3_BUY", json!({"px": 2500.0}))
            .unwrap();

        let err = sb.upsert_v3_state(&st).unwrap_err();
        assert_eq!(err, "supabase_http_503");
        assert!(!err.contains("sb_test_key_do_not_leak"));

        handle.join().unwrap();
        let logs = captured.lock().unwrap();
        assert!(logs[0].0.starts_with("POST /rest/v1/v3_state"));
        assert!(logs[0].1.to_ascii_lowercase().contains("prefer: resolution=merge-duplicates"));
        assert!(logs[0].2.contains("\"updated_at\""));
        assert!(logs[2].0.starts_with("POST /rest/v1/trades"));
        assert!(logs[2].2.contains("\"trade_id\":\"v3-500-BUY\""));
        assert!(logs[3].0.starts_with("POST /rest/v1/bot_events"));
    }

    #[test]
    fn mock_supabase_upsert_pair_state_and_order() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let captured: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let captured_srv = Arc::clone(&captured);

        let handle = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap();
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let first_line = req.lines().next().unwrap_or("").to_string();
                let body = req.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
                captured_srv.lock().unwrap().push((first_line, body));
                let resp = "HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]";
                stream.write_all(resp.as_bytes()).unwrap();
            }
        });

        let sb = SupabaseConfig {
            url: format!("http://{addr}"),
            service_role_key: "sb_test_key".to_string(),
        };
        sb.upsert_pair_state(
            "solana",
            "SOL-USDT",
            &json!({"equityUsd": 1050.0}),
            1_762_012_800_000,
        )
        .unwrap();
        let order = engine::db::OrderRow {
            id: "ord-1".to_string(),
            client_order_id: "cid-1".to_string(),
            network: "solana".to_string(),
            pair: "SOL-USDT".to_string(),
            side: "BUY".to_string(),
            status: "RECONCILED".to_string(),
            amount_in: "100".to_string(),
            min_amount_out: "0.5".to_string(),
            amount_out: Some("0.5".to_string()),
            tx_hash: None,
            fee_tier: None,
            nonce: None,
            last_valid_block_height: None,
            error_code: None,
            error_message: None,
            created_ms: 1_762_012_800_000,
            updated_ms: 1_762_012_800_000,
        };
        sb.upsert_order(&order).unwrap();
        handle.join().unwrap();

        let logs = captured.lock().unwrap();
        assert!(logs[0].0.starts_with("POST /rest/v1/pair_states"));
        assert!(logs[0].1.contains("\"pair\":\"SOL-USDT\""));
        assert!(logs[1].0.starts_with("POST /rest/v1/orders"));
        assert!(logs[1].1.contains("\"client_order_id\":\"cid-1\""));
    }
}
