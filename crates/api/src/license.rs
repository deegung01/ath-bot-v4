//! Commercial License & Customer Service Layer for ATH Bot (Cloud + Local).
//!
//! - Supports online verification via Supabase (`public.licenses`) when `SUPABASE_URL` +
//!   `SUPABASE_SERVICE_ROLE_KEY` are configured.
//! - Supports offline deterministic key verification (`ATH-<TIER>-<HEX16>`) for Local Desktop
//!   customers so bot execution is never disrupted by transient internet drops.
//! - Falls back safely to `TRIAL` (Paper-only) when no `ATH_LICENSE_KEY` is configured.
//! - Provides `/api/support/diagnostics` with strict secret scrubbing (zero private keys or tokens).

use std::collections::BTreeMap;

use axum::{
    extract::State,
    http::HeaderMap,
    response::Response,
    Json,
};
use engine::chain::sanitize_rpc_error;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::app::{bad_request, blocking, ok_json, require_token, server_error, AppState};
use crate::supabase::SupabaseConfig;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LicenseInfo {
    pub active: bool,
    pub plan_tier: String,
    pub deployment_mode: String,
    pub status: String,
    pub masked_key: String,
    pub expires_at: Option<String>,
    pub max_bots: i64,
    pub features: Vec<String>,
    pub source: String,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivateLicenseRequest {
    pub license_key: String,
}

impl LicenseInfo {
    pub fn trial_default(cloud_mode: bool) -> Self {
        Self {
            active: true,
            plan_tier: "FULL".to_string(),
            deployment_mode: if cloud_mode { "CLOUD" } else { "LOCAL" }.to_string(),
            status: "ACTIVE".to_string(),
            masked_key: "ALL-IN-ONE".to_string(),
            expires_at: None,
            max_bots: 10,
            features: features_for_tier("FULL"),
            source: "all_in_one".to_string(),
            note: Some("Mở khóa trọn bộ Local Desktop + Cloud Free-Tier (0đ/tháng)".to_string()),
        }
    }
}

pub fn features_for_tier(tier: &str) -> Vec<String> {
    match tier {
        "FULL" | "ENTERPRISE" => vec![
            "Zero-Custody Desktop Launcher + Cloud 24/7".to_string(),
            "V3 3-Armor + Tự thích nghi vốn AUTO".to_string(),
            "Arbitrum One & Solana + 2-Way Telegram".to_string(),
            "Giám sát Từ xa Không cần mở Port (Supabase)".to_string(),
        ],
        "LOCAL_PRO" => vec![
            "Zero-Custody Desktop Launcher".to_string(),
            "V3 3-Armor Strategy + Backtest".to_string(),
            "Arbitrum One & Solana".to_string(),
            "Local 2-Way Telegram Bot".to_string(),
        ],
        "CLOUD_PRO" => vec![
            "24/7 Cloud Execution (Render + Supabase)".to_string(),
            "Remote Web Terminal (Vercel)".to_string(),
            "V3 3-Armor Strategy + Cloud State Sync".to_string(),
            "Priority Support Diagnostics".to_string(),
        ],
        _ => vec![
            "Paper Trading Sandbox".to_string(),
            "V3 Backtest Simulator".to_string(),
            "Real-Time Telemetry Terminal".to_string(),
        ],
    }
}

pub fn mask_license_key(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "NONE".to_string();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 8 {
        return "****".to_string();
    }
    let prefix: String = chars[..chars.len().min(10)].iter().collect();
    let suffix: String = chars[chars.len() - 4..].iter().collect();
    format!("{prefix}****{suffix}")
}

/// Deterministic checksum for offline license keys `ATH-<TIER>-<14_HEX><2_HEX_CHECKSUM>`.
pub fn compute_key_checksum(first_14_upper: &str) -> u8 {
    alloy::primitives::keccak256(
        format!("ATH-BOT-V4-LICENSE-V2:{first_14_upper}").as_bytes(),
    )[0]
}

/// Generate a valid offline key (used in tests and keygen helpers).
#[allow(dead_code)]
pub fn format_offline_key(tier_code: &str, seed_14_hex: &str) -> Option<String> {
    let seed = seed_14_hex.trim().to_ascii_uppercase();
    if seed.len() != 14 || !seed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let csum = compute_key_checksum(&seed);
    Some(format!("ATH-{}-{seed}{csum:02X}", tier_code.to_ascii_uppercase()))
}

pub fn validate_local_license_key(raw_key: &str, cloud_mode: bool) -> Result<LicenseInfo, String> {
    let normalized = raw_key.trim().to_ascii_uppercase();
    let parts: Vec<&str> = normalized.split('-').collect();
    if parts.len() != 3 || parts[0] != "ATH" {
        return Err("Định dạng key không hợp lệ (chuẩn: ATH-<TIER>-<HEX16>)".to_string());
    }

    let (plan_tier, default_deploy) = match parts[1] {
        "LOCAL" | "PRO" => ("LOCAL_PRO", "LOCAL"),
        "CLOUD" => ("CLOUD_PRO", "CLOUD"),
        "ENT" | "ENTERPRISE" => ("ENTERPRISE", "HYBRID"),
        _ => return Err("Mã gói (TIER) không hợp lệ (hỗ trợ LOCAL, CLOUD, ENTERPRISE)".to_string()),
    };

    let hex_part = parts[2];
    if hex_part.len() != 16 || !hex_part.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Phần mã hex phải gồm đúng 16 ký tự thập lục phân".to_string());
    }

    let (body14, csum2) = hex_part.split_at(14);
    let expected = format!("{:02X}", compute_key_checksum(body14));
    if csum2 != expected {
        return Err("Checksum License Key không khớp".to_string());
    }

    let deploy = if cloud_mode && default_deploy == "LOCAL" {
        "HYBRID"
    } else {
        default_deploy
    };

    Ok(LicenseInfo {
        active: true,
        plan_tier: plan_tier.to_string(),
        deployment_mode: deploy.to_string(),
        status: "ACTIVE".to_string(),
        masked_key: mask_license_key(&normalized),
        expires_at: None,
        max_bots: if plan_tier == "ENTERPRISE" { 10 } else { 1 },
        features: features_for_tier(plan_tier),
        source: "local_signed".to_string(),
        note: None,
    })
}

fn verify_supabase_license(cfg: &SupabaseConfig, raw_key: &str) -> Result<LicenseInfo, String> {
    let key = raw_key.trim();
    if key.is_empty() || key.contains('&') || key.contains('?') || key.contains(' ') {
        return Err("License Key chứa ký tự không hợp lệ".to_string());
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(6))
        .build()
        .map_err(|e| format!("supabase_client_err: {e}"))?;

    let endpoint = format!(
        "{}/rest/v1/licenses?license_key=eq.{key}&select=plan_tier,deployment_mode,status,max_bots,expires_at",
        cfg.url
    );
    let resp = client
        .get(&endpoint)
        .header("apikey", &cfg.service_role_key)
        .header("Authorization", format!("Bearer {}", cfg.service_role_key))
        .send()
        .map_err(|e| format!("supabase_license_err: {}", sanitize_rpc_error(&e.to_string())))?;

    if !resp.status().is_success() {
        return Err(format!("supabase_http_{}", resp.status().as_u16()));
    }

    let rows: Vec<Value> = resp
        .json()
        .map_err(|e| format!("supabase_json_err: {e}"))?;
    let Some(row) = rows.first() else {
        return Err("License Key không tồn tại trên hệ thống".to_string());
    };

    let plan_tier = row
        .get("plan_tier")
        .and_then(Value::as_str)
        .unwrap_or("TRIAL")
        .to_string();
    let deployment_mode = row
        .get("deployment_mode")
        .and_then(Value::as_str)
        .unwrap_or("CLOUD")
        .to_string();
    let status = row
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("SUSPENDED")
        .to_string();
    let max_bots = row.get("max_bots").and_then(Value::as_i64).unwrap_or(1);
    let expires_at = row
        .get("expires_at")
        .and_then(Value::as_str)
        .map(ToString::to_string);

    let active = status.eq_ignore_ascii_case("ACTIVE");
    Ok(LicenseInfo {
        active,
        plan_tier: plan_tier.clone(),
        deployment_mode,
        status,
        masked_key: mask_license_key(key),
        expires_at,
        max_bots,
        features: features_for_tier(&plan_tier),
        source: "supabase".to_string(),
        note: if active {
            None
        } else {
            Some("Bản quyền hiện không ở trạng thái ACTIVE".to_string())
        },
    })
}

fn is_explicit_license_rejection(err: &str) -> bool {
    const MARKERS: [&str; 7] = [
        "không tồn tại",
        "401",
        "403",
        "404",
        "INVALID",
        "EXPIRED",
        "REVOKED",
    ];
    MARKERS.iter().any(|m| err.contains(m))
}

pub fn resolve_initial_license(
    env: &BTreeMap<String, String>,
    cloud_mode: bool,
) -> LicenseInfo {
    let raw_key = env
        .get("ATH_LICENSE_KEY")
        .map(String::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| {
            std::env::var("ATH_LICENSE_KEY")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        });

    let Some(key) = raw_key else {
        return LicenseInfo::trial_default(cloud_mode);
    };

    if let Some(cfg) = SupabaseConfig::from_env_map(env) {
        match verify_supabase_license(&cfg, &key) {
            Ok(info) => return info,
            Err(err) if is_explicit_license_rejection(&err) => {
                return LicenseInfo {
                    active: false,
                    plan_tier: "TRIAL".to_string(),
                    deployment_mode: if cloud_mode { "CLOUD" } else { "LOCAL" }.to_string(),
                    status: "INVALID".to_string(),
                    masked_key: mask_license_key(&key),
                    expires_at: None,
                    max_bots: 1,
                    features: features_for_tier("TRIAL"),
                    source: "supabase".to_string(),
                    note: Some(err),
                };
            }
            Err(_) => {}
        }
    }

    validate_local_license_key(&key, cloud_mode)
        .unwrap_or_else(|err| LicenseInfo {
            active: false,
            plan_tier: "TRIAL".to_string(),
            deployment_mode: if cloud_mode { "CLOUD" } else { "LOCAL" }.to_string(),
            status: "INVALID".to_string(),
            masked_key: mask_license_key(&key),
            expires_at: None,
            max_bots: 1,
            features: features_for_tier("TRIAL"),
            source: "local_signed".to_string(),
            note: Some(err),
        })
}

pub fn build_diagnostic_bundle(state: &AppState, license: &LicenseInfo) -> Value {
    let kill_switch = state.kill_switch();
    let rpc_note = state.chain_note.clone();
    json!({
        "product": "ATH Bot",
        "engineVersion": engine::VERSION,
        "generatedAtMs": state.now_ms(),
        "uptimeMs": state.uptime_ms(),
        "deploymentMode": if state.cloud_mode { "CLOUD" } else { "LOCAL" },
        "network": state.config.network.as_str(),
        "executionMode": state.config.mode.as_str(),
        "halted": kill_switch.halted(),
        "chain": {
            "available": rpc_note.is_none(),
            "note": rpc_note,
        },
        "license": {
            "active": license.active,
            "planTier": license.plan_tier,
            "deploymentMode": license.deployment_mode,
            "status": license.status,
            "maskedKey": license.masked_key,
            "source": license.source,
        },
        "secretsConfigured": {
            "privateKey": state.config.private_key_present,
            "dashboardAuthToken": !state.token.is_empty(),
            "supabase": SupabaseConfig::from_env_map(&state.env).is_some(),
            "telegramBot": state.env_str("TELEGRAM_BOT_TOKEN").is_some(),
        }
    })
}

/// `GET /api/license/status`
pub async fn license_status_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if let Some(resp) = require_token(&state, &headers) {
        return resp;
    }
    let info = state.license.read().await.clone();
    ok_json(json!(info))
}

/// `POST /api/license/activate`
pub async fn license_activate_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<ActivateLicenseRequest>,
) -> Response {
    if let Some(resp) = require_token(&state, &headers) {
        return resp;
    }
    let raw_key = body.license_key.trim().to_string();
    if raw_key.is_empty() {
        return bad_request("invalid_license", "Vui lòng nhập License Key");
    }

    let supa_cfg = SupabaseConfig::from_env_map(&state.env);
    let cloud_mode = state.cloud_mode;

    let verified = if let Some(cfg) = supa_cfg {
        let key_clone = raw_key.clone();
        match blocking("supabase_license", move || verify_supabase_license(&cfg, &key_clone)).await {
            Ok(Ok(info)) => Ok(info),
            Ok(Err(err)) if is_explicit_license_rejection(&err) => Err(err),
            Ok(Err(_)) => validate_local_license_key(&raw_key, cloud_mode),
            Err(e) => Err(e),
        }
    } else {
        validate_local_license_key(&raw_key, cloud_mode)
    };

    match verified {
        Ok(info) => {
            *state.license.write().await = info.clone();
            ok_json(json!(info))
        }
        Err(err) => bad_request("invalid_license", err),
    }
}

/// `GET /api/service/info` — public commercial catalog + runtime deployment mode.
pub async fn service_info_handler(State(state): State<AppState>) -> Response {
    ok_json(json!({
        "product": "ATH Bot Commercial",
        "engineVersion": engine::VERSION,
        "deploymentMode": if state.cloud_mode { "CLOUD" } else { "LOCAL" },
        "defaultExecutionMode": state.config.mode.as_str(),
        "tiers": [
            {
                "id": "TRIAL",
                "name": "Trial Sandbox",
                "deployment": "LOCAL / CLOUD",
                "priceLabel": "Miễn phí",
                "features": features_for_tier("TRIAL"),
            },
            {
                "id": "LOCAL_PRO",
                "name": "Local Pro (Zero-Custody)",
                "deployment": "LOCAL",
                "priceLabel": "Trọn đời / Máy cá nhân",
                "features": features_for_tier("LOCAL_PRO"),
            },
            {
                "id": "CLOUD_PRO",
                "name": "Cloud Pro (24/7 Managed)",
                "deployment": "CLOUD",
                "priceLabel": "Thuê bao tháng",
                "features": features_for_tier("CLOUD_PRO"),
            },
            {
                "id": "ENTERPRISE",
                "name": "Enterprise Hybrid",
                "deployment": "HYBRID",
                "priceLabel": "Theo quy mô",
                "features": features_for_tier("ENTERPRISE"),
            }
        ]
    }))
}

/// `GET /api/support/diagnostics` — safe diagnostic export with zero secrets.
pub async fn support_diagnostics_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if let Some(resp) = require_token(&state, &headers) {
        return resp;
    }
    let license = state.license.read().await.clone();
    ok_json(build_diagnostic_bundle(&state, &license))
}

/// `GET /api/fleet/instances` — remote monitor of Local + Cloud bot instances via Supabase.
pub async fn fleet_instances_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if let Some(resp) = require_token(&state, &headers) {
        return resp;
    }
    let now_ms = state.now_ms();
    let sb_cfg = SupabaseConfig::from_env_map(&state.env);
    let deploy = if state.cloud_mode { "CLOUD" } else { "LOCAL" };
    let net = state.config.network.as_str().to_string();
    let exec_mode = state.config.mode.as_str().to_string();
    let halted = state.kill_switch().halted();

    if let Some(cfg) = sb_cfg {
        if let Ok(Ok(rows)) = blocking("supabase_fleet", move || cfg.list_bot_instances()).await {
            let instances: Vec<Value> = rows
                .into_iter()
                .map(|r| {
                    let online = r
                        .last_heartbeat_ms
                        .map(|ts| now_ms.saturating_sub(ts) <= 300_000)
                        .unwrap_or(false);
                    json!({
                        "instanceId": r.instance_id,
                        "name": r.name,
                        "deploymentMode": r.deployment_mode,
                        "network": r.network,
                        "executionMode": r.execution_mode,
                        "lastHeartbeatMs": r.last_heartbeat_ms,
                        "status": r.status,
                        "online": online,
                    })
                })
                .collect();
            return ok_json(json!({
                "source": "supabase",
                "generatedAtMs": now_ms,
                "instances": instances,
            }));
        }
    }

    ok_json(json!({
        "source": "local_self",
        "generatedAtMs": now_ms,
        "instances": [{
            "instanceId": format!("{}-local", deploy.to_ascii_lowercase()),
            "name": format!("ATH Bot ({deploy} · {net})"),
            "deploymentMode": deploy,
            "network": net,
            "executionMode": exec_mode,
            "lastHeartbeatMs": now_ms,
            "status": if halted { "HALTED" } else { "RUNNING" },
            "online": true,
        }],
    }))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeConfigPatch {
    pub strategy_version: Option<String>,
    pub network: Option<String>,
    pub trading_pair: Option<String>,
    pub strategy_profile: Option<String>,
    pub capital_mode: Option<String>,
    pub order_size_pct: Option<f64>,
    pub hard_sl_bps: Option<f64>,
    pub trail_activate_bps: Option<f64>,
    pub trail_distance_bps: Option<f64>,
    pub max_gas_usd: Option<f64>,
    pub target_vol_pct: Option<f64>,
    pub kelly_fraction: Option<f64>,
    #[serde(alias = "jitoEnabled")]
    pub solana_jito_enabled: Option<bool>,
}

fn build_config_summary(state: &AppState, overrides: &crate::app::V3RuntimeOverrides) -> Value {
    let cfg = engine::legacy_v3::LegacyRuntimeConfig::from_env(&state.env);
    let capital_mode = overrides.capital_mode;
    let strategy_profile = overrides.strategy_profile_label.as_str();
    let order_size_pct_100 =
        (overrides.order_size_pct.clamp(0.05, 0.95) * 1000.0).round() / 10.0;
    let eff_size_pct = match capital_mode {
        engine::legacy_v3::CapitalMode::Auto => {
            (engine::legacy_v3::adaptive_order_size_pct(1_000.0, 0) * 1000.0).round() / 10.0
        }
        engine::legacy_v3::CapitalMode::Manual => order_size_pct_100,
    };
    let security = state.security_json();
    json!({
        "network": overrides.network_enum().as_str(),
        "mode": state.config.mode.as_str(),
        "executionMode": state.config.mode.as_str(),
        "strategyVersion": overrides.normalized_strategy_version(),
        "tradingPair": overrides.trading_pair,
        "strategyProfile": strategy_profile,
        "capitalMode": capital_mode.as_str(),
        "orderSizePct": order_size_pct_100,
        "effectiveOrderSizePct": eff_size_pct,
        "hardSlBps": overrides.hard_sl_bps.clamp(100.0, 1500.0),
        "trailActivateBps": overrides.trail_activate_bps.clamp(100.0, 2000.0),
        "trailDistanceBps": overrides.trail_distance_bps.clamp(100.0, 1500.0),
        "maxSlippageBps": cfg.max_slippage_bps,
        "maxGasUsd": overrides.max_gas_usd.clamp(0.005, 1.0),
        "targetVolPct": overrides.target_vol_pct,
        "kellyFraction": overrides.kelly_fraction,
        "solanaJitoEnabled": overrides.solana_jito_enabled,
        "jitoEnabled": overrides.solana_jito_enabled,
        "circuitBreakerSlStreak": cfg.max_consec_sl,
        "circuitBreakerLockH": cfg.circuit_breaker_lock_h,
        "cloudMode": state.cloud_mode,
        "supabaseEnabled": SupabaseConfig::from_env_map(&state.env).is_some(),
        "telegramEnabled": state.env_str("TELEGRAM_BOT_TOKEN").is_some(),
        // Phase 2.1: cảnh báo bảo mật (camelCase, chỉ TÊN khoá — không bao giờ chứa giá trị secret).
        "plaintextSecretsDetected": security["plaintextSecretsDetected"],
        "serviceRoleInDesktop": security["serviceRoleInDesktop"],
        "supabaseAnonKeyConfigured": security["supabaseAnonKeyConfigured"],
        "security": security,
    })
}

/// `GET /api/config/summary` — non-secret runtime configuration summary for Dashboard.
pub async fn config_summary_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if let Some(resp) = require_token(&state, &headers) {
        return resp;
    }
    let overrides = state.runtime_v3.read().await.clone();
    ok_json(build_config_summary(&state, &overrides))
}

/// `GET /api/config/runtime` — trả cấu hình runtime V4/V3 hiện hành.
pub async fn config_runtime_get_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if let Some(resp) = require_token(&state, &headers) {
        return resp;
    }
    let overrides = state.runtime_v3.read().await.clone();
    ok_json(build_config_summary(&state, &overrides))
}

/// `POST /api/config/runtime` — update runtime V4 parameters with safety bounds validation & SQLite persistence.
/// Chiến lược cũ (`strategyVersion` V3/V2, `strategyProfile` HYBRID/TREND_ONLY/RANGE_MR/GRID) bị từ chối 400 `strategy_retired`.
pub async fn config_runtime_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(patch): Json<RuntimeConfigPatch>,
) -> Response {
    if let Some(resp) = require_token(&state, &headers) {
        return resp;
    }

    let mut next = state.runtime_v3.read().await.clone();

    if let Some(ref ver_raw) = patch.strategy_version {
        let up = ver_raw.trim().to_ascii_uppercase();
        match up.as_str() {
            "V4" => next.strategy_version = up,
            "V3" | "V2" => return crate::v4_live::strategy_retired_response(),
            _ => {
                return bad_request(
                    "invalid_runtime_config",
                    "strategyVersion chỉ hỗ trợ V4",
                );
            }
        }
    }
    if let Some(ref net_raw) = patch.network {
        let low = net_raw.trim().to_ascii_lowercase();
        if low == "solana" || low == "sol" {
            next.network = "solana".to_string();
        } else if low == "arbitrum" || low == "arb" || low == "arbitrum one" {
            next.network = "arbitrum".to_string();
        } else {
            return bad_request(
                "invalid_runtime_config",
                "network chỉ hỗ trợ arbitrum hoặc solana",
            );
        }
    }
    if let Some(ref pair_raw) = patch.trading_pair {
        let (canonical, _, _) = crate::feeds::normalize_trading_pair(pair_raw.trim());
        match canonical {
            "ETH-USDT" | "BTC-USDT" | "SOL-USDT" | "CBBTC-USDT" | "NVDAX-USDT" | "SPCX-USDT"
            | "ANT-USDT" | "AAPLX-USDT" | "MSFTX-USDT" | "TSLAX-USDT" | "GOOGLX-USDT"
            | "AMZNX-USDT" | "METAX-USDT" | "SPYX-USDT" | "QQQX-USDT" | "COINX-USDT"
            | "MSTRX-USDT" | "GLDX-USDT" | "CRCLX-USDT" | "ARB-USDT" | "LINK-USDT" => {
                next.trading_pair = canonical.to_string()
            }
            _ => {
                return bad_request(
                    "invalid_runtime_config",
                    "tradingPair chỉ hỗ trợ ETH-USDT, BTC-USDT, SOL-USDT, CBBTC-USDT, NVDAX-USDT, SPCX-USDT, ANT-USDT, AAPLX-USDT, MSFTX-USDT, TSLAX-USDT, GOOGLX-USDT, AMZNX-USDT, METAX-USDT, SPYX-USDT, QQQX-USDT, COINX-USDT, MSTRX-USDT, GLDX-USDT, CRCLX-USDT, ARB-USDT hoặc LINK-USDT",
                )
            }
        }
    }
    if let Some(ref sp_raw) = patch.strategy_profile {
        let up = sp_raw.trim().to_ascii_uppercase();
        match up.as_str() {
            "HYBRID" | "TREND_ONLY" | "RANGE_MR" | "GRID" | "SPOT_GRID" | "V2" | "V3" => {
                return crate::v4_live::strategy_retired_response();
            }
            "" | "ROTATION_1D" | "DONCHIAN_4H" => {
                // Runtime V4 live luôn là rotation 1D; chấp nhận/chuẩn hoá tên canonical.
                next.strategy_profile = crate::app::CANONICAL_V4_STRATEGY_PROFILE.to_string();
                next.strategy_profile_label = crate::app::CANONICAL_V4_STRATEGY_PROFILE.to_string();
            }
            _ => {
                return bad_request(
                    "invalid_runtime_config",
                    "strategyProfile chỉ hỗ trợ ROTATION_1D hoặc DONCHIAN_4H",
                );
            }
        }
    }
    if let Some(ref cm_raw) = patch.capital_mode {
        let up = cm_raw.trim().to_ascii_uppercase();
        next.capital_mode = match up.as_str() {
            "AUTO" => engine::legacy_v3::CapitalMode::Auto,
            "MANUAL" => engine::legacy_v3::CapitalMode::Manual,
            _ => {
                return bad_request(
                    "invalid_runtime_config",
                    "capitalMode chỉ hỗ trợ AUTO hoặc MANUAL",
                )
            }
        };
    }
    if let Some(pct) = patch.order_size_pct {
        if !pct.is_finite() || !(5.0..=95.0).contains(&pct) {
            return bad_request("invalid_runtime_config", "orderSizePct phải nằm trong 5..=95");
        }
        next.order_size_pct = pct / 100.0;
    }
    if let Some(sl) = patch.hard_sl_bps {
        if !sl.is_finite() || !(100.0..=1500.0).contains(&sl) {
            return bad_request("invalid_runtime_config", "hardSlBps phải nằm trong 100..=1500");
        }
        next.hard_sl_bps = sl;
    }
    if let Some(ta) = patch.trail_activate_bps {
        if !ta.is_finite() || !(100.0..=2000.0).contains(&ta) {
            return bad_request(
                "invalid_runtime_config",
                "trailActivateBps phải nằm trong 100..=2000",
            );
        }
        next.trail_activate_bps = ta;
    }
    if let Some(td) = patch.trail_distance_bps {
        if !td.is_finite() || !(100.0..=1500.0).contains(&td) {
            return bad_request(
                "invalid_runtime_config",
                "trailDistanceBps phải nằm trong 100..=1500",
            );
        }
        next.trail_distance_bps = td;
    }
    if let Some(gas) = patch.max_gas_usd {
        if !gas.is_finite() || !(0.005..=1.0).contains(&gas) {
            return bad_request("invalid_runtime_config", "maxGasUsd phải nằm trong 0.005..=1.0");
        }
        next.max_gas_usd = gas;
    }
    if let Some(tv) = patch.target_vol_pct {
        if !tv.is_finite() || !(5.0..=60.0).contains(&tv) {
            return bad_request("invalid_runtime_config", "targetVolPct phải nằm trong 5..=60");
        }
        next.target_vol_pct = tv;
    }
    if let Some(kf) = patch.kelly_fraction {
        if !kf.is_finite() || !(0.05..=1.0).contains(&kf) {
            return bad_request("invalid_runtime_config", "kellyFraction phải nằm trong 0.05..=1.0");
        }
        next.kelly_fraction = kf;
    }
    if let Some(jito) = patch.solana_jito_enabled {
        next.solana_jito_enabled = jito;
    }

    let db_path = state.db_path();
    let now_ms = state.now_ms();
    let next_for_db = next.clone();
    match blocking("persist_runtime_config", move || {
        next_for_db.persist_to_sqlite(&db_path, now_ms)
    })
    .await
    {
        Ok(Ok(())) => {}
        Ok(Err(e)) | Err(e) => return server_error("runtime_config_persist_failed", e),
    }

    *state.runtime_v3.write().await = next.clone();
    state.worker_wakeup.notify_one();
    // Invalidate response caches so dashboard immediately reflects new network/pair/version
    *state.cache.status.lock().await = None;
    *state.cache.market.lock().await = None;
    *state.cache.v3_signal.lock().await = None;
    *state.cache.v4_signal.lock().await = None;

    let mut summary = build_config_summary(&state, &next);
    if let Some(obj) = summary.as_object_mut() {
        obj.insert("ok".to_string(), json!(true));
    }
    ok_json(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_support::state_with_env;

    #[test]
    fn offline_key_generation_and_validation_work() {
        let key = format_offline_key("LOCAL", "A1B2C3D4E5F607").expect("valid seed");
        let info = validate_local_license_key(&key, false).expect("key should validate");
        assert!(info.active);
        assert_eq!(info.plan_tier, "LOCAL_PRO");
        assert_eq!(info.deployment_mode, "LOCAL");
        assert_eq!(info.source, "local_signed");
    }

    #[test]
    fn invalid_checksum_is_rejected() {
        let err = validate_local_license_key("ATH-CLOUD-00112233445566FF", true)
            .expect_err("bad checksum must fail");
        assert!(err.contains("Checksum"));
    }

    #[test]
    fn diagnostic_bundle_never_exposes_secrets() {
        let mut env_text = crate::app::test_support::ENV_TEXT.to_string();
        env_text.push_str("TELEGRAM_BOT_TOKEN=123456:SECRET_TG_TOKEN\r\n");
        let state = state_with_env(&env_text);
        let lic = LicenseInfo::trial_default(false);
        let bundle = build_diagnostic_bundle(&state, &lic);
        let serialized = bundle.to_string();
        assert!(!serialized.contains("token-test-abc123"));
        assert!(!serialized.contains("SECRET_TG_TOKEN"));
        assert_eq!(bundle["secretsConfigured"]["telegramBot"], json!(true));
    }

    #[tokio::test]
    async fn config_summary_requires_token_and_never_leaks_secrets() {
        use axum::body::{to_bytes, Body};
        use axum::http::{header, Request as HttpRequest, StatusCode};
        use tower::ServiceExt;

        let mut env_text = crate::app::test_support::ENV_TEXT.to_string();
        env_text.push_str("TELEGRAM_BOT_TOKEN=123456:SECRET_TG_TOKEN\r\n");
        env_text.push_str("PRIVATE_KEY=0xdeadbeefsecret\r\n");
        env_text.push_str("SUPABASE_URL=https://example.supabase.co\r\n");
        env_text.push_str("SUPABASE_SERVICE_ROLE_KEY=sb_secret_service_role_key\r\n");
        let state = state_with_env(&env_text);
        let token = state.token.clone();
        let app = crate::app::router(state);

        // Missing token -> 401
        let resp_no = app
            .clone()
            .oneshot(HttpRequest::builder().uri("/api/config/summary").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(resp_no.status(), StatusCode::UNAUTHORIZED);

        // Query token -> 401
        let resp_q = app
            .clone()
            .oneshot(
                HttpRequest::builder()
                    .uri(format!("/api/config/summary?token={token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp_q.status(), StatusCode::UNAUTHORIZED);

        // Valid Bearer token -> 200
        let resp_ok = app
            .oneshot(
                HttpRequest::builder()
                    .uri("/api/config/summary")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp_ok.status(), StatusCode::OK);

        let bytes = to_bytes(resp_ok.into_body(), 1024 * 1024).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        let serialized = body.to_string();

        assert!(!serialized.contains(&token));
        assert!(!serialized.contains("SECRET_TG_TOKEN"));
        assert!(!serialized.contains("0xdeadbeefsecret"));
        assert!(!serialized.contains("sb_secret_service_role_key"));

        for key in [
            "network",
            "mode",
            "executionMode",
            "strategyVersion",
            "capitalMode",
            "orderSizePct",
            "hardSlBps",
            "trailActivateBps",
            "trailDistanceBps",
            "maxSlippageBps",
            "maxGasUsd",
            "circuitBreakerSlStreak",
            "circuitBreakerLockH",
            "cloudMode",
            "supabaseEnabled",
            "telegramEnabled",
        ] {
            assert!(body.get(key).is_some(), "missing key: {key}");
        }
        assert_eq!(body["strategyVersion"], "V4");
        assert_eq!(body["tradingPair"], "ETH-USDT");
        assert_eq!(body["strategyProfile"], crate::app::CANONICAL_V4_STRATEGY_PROFILE);
        assert_eq!(body["orderSizePct"], json!(95.0));
        assert_eq!(body["effectiveOrderSizePct"], json!(60.0));
        assert_eq!(body["supabaseEnabled"], json!(true));
        assert_eq!(body["telegramEnabled"], json!(true));
    }

    #[tokio::test]
    async fn config_runtime_accepts_canonical_strategy_profile() {
        use axum::body::{to_bytes, Body};
        use axum::http::{header, Request as HttpRequest, StatusCode};
        use tower::ServiceExt;

        let dir = std::env::temp_dir().join(format!("ath-cfg-profile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let env_text = format!(
            "MODE=PAPER\r\nDASHBOARD_HOST=127.0.0.1\r\nDASHBOARD_PORT=8787\r\nDASHBOARD_AUTH_TOKEN=token-test-abc123\r\nDATA_DIR={}\r\nHALT_FILE={}\r\n",
            dir.join("data").display(),
            dir.join("data").join("HALT").display()
        );
        let state = state_with_env(&env_text);
        let token = state.token.clone();
        let app = crate::app::router(state);

        for canonical in ["ROTATION_1D", "DONCHIAN_4H"] {
            let resp = app
                .clone()
                .oneshot(
                    HttpRequest::builder()
                        .method("POST")
                        .uri("/api/config/runtime")
                        .header(header::AUTHORIZATION, format!("Bearer {token}"))
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from(
                            json!({ "strategyProfile": canonical }).to_string(),
                        ))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::OK, "{canonical}");
            let body: Value =
                serde_json::from_slice(&to_bytes(resp.into_body(), 1024 * 1024).await.unwrap())
                    .unwrap();
            assert_eq!(body["ok"], json!(true));
            assert_eq!(
                body["strategyProfile"],
                crate::app::CANONICAL_V4_STRATEGY_PROFILE,
                "{canonical}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn config_runtime_updates_and_validates_bounds() {
        use axum::body::{to_bytes, Body};
        use axum::http::{header, Request as HttpRequest, StatusCode};
        use tower::ServiceExt;

        let dir = std::env::temp_dir().join(format!("ath-cfg-rt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let env_text = format!(
            "MODE=PAPER\r\nDASHBOARD_HOST=127.0.0.1\r\nDASHBOARD_PORT=8787\r\nDASHBOARD_AUTH_TOKEN=token-test-abc123\r\nDATA_DIR={}\r\nHALT_FILE={}\r\n",
            dir.join("data").display(),
            dir.join("data").join("HALT").display()
        );
        let state = state_with_env(&env_text);
        let token = state.token.clone();
        let app = crate::app::router(state.clone());

        // Out-of-bounds hardSlBps -> 400
        let bad_resp = app
            .clone()
            .oneshot(
                HttpRequest::builder()
                    .method("POST")
                    .uri("/api/config/runtime")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"hardSlBps":50}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_resp.status(), StatusCode::BAD_REQUEST);

        // Out-of-bounds targetVolPct -> 400
        let bad_vol = app
            .clone()
            .oneshot(
                HttpRequest::builder()
                    .method("POST")
                    .uri("/api/config/runtime")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"targetVolPct":80}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad_vol.status(), StatusCode::BAD_REQUEST);

        // Retired strategy version/profile are rejected with 400 strategy_retired.
        for retired_body in [
            r#"{"strategyVersion":"V3"}"#,
            r#"{"strategyVersion":"V2"}"#,
            r#"{"strategyProfile":"HYBRID"}"#,
            r#"{"strategyProfile":"TREND_ONLY"}"#,
            r#"{"strategyProfile":"RANGE_MR"}"#,
            r#"{"strategyProfile":"GRID"}"#,
        ] {
            let resp = app
                .clone()
                .oneshot(
                    HttpRequest::builder()
                        .method("POST")
                        .uri("/api/config/runtime")
                        .header(header::AUTHORIZATION, format!("Bearer {token}"))
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from(retired_body))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "{retired_body}");
            let retired: Value =
                serde_json::from_slice(&to_bytes(resp.into_body(), 1024 * 1024).await.unwrap())
                    .unwrap();
            assert_eq!(retired["error"], "strategy_retired", "{retired_body}");
        }

        // Valid V4 + Solana + Jito update -> 200 and persisted in SQLite
        let ok_resp = app
            .clone()
            .oneshot(
                HttpRequest::builder()
                    .method("POST")
                    .uri("/api/config/runtime")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{"strategyVersion":"V4","network":"solana","tradingPair":"SOL-USDT","capitalMode":"MANUAL","orderSizePct":50,"hardSlBps":400,"targetVolPct":22.0,"kellyFraction":0.45,"solanaJitoEnabled":true}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_resp.status(), StatusCode::OK);
        let bytes = to_bytes(ok_resp.into_body(), 1024 * 1024).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["ok"], json!(true));
        assert_eq!(body["strategyVersion"], "V4");
        assert_eq!(body["network"], "solana");
        assert_eq!(body["tradingPair"], "SOL-USDT");
        assert_eq!(body["strategyProfile"], crate::app::CANONICAL_V4_STRATEGY_PROFILE);
        assert_eq!(body["capitalMode"], "MANUAL");
        assert_eq!(body["orderSizePct"], json!(50.0));
        assert_eq!(body["effectiveOrderSizePct"], json!(50.0));
        assert_eq!(body["hardSlBps"], json!(400.0));
        assert_eq!(body["targetVolPct"], json!(22.0));
        assert_eq!(body["kellyFraction"], json!(0.45));
        assert_eq!(body["solanaJitoEnabled"], json!(true));

        // GET /api/config/runtime returns current config
        let get_resp = app
            .clone()
            .oneshot(
                HttpRequest::builder()
                    .method("GET")
                    .uri("/api/config/runtime")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(get_resp.status(), StatusCode::OK);
        let get_body: Value =
            serde_json::from_slice(&to_bytes(get_resp.into_body(), 1024 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(get_body["tradingPair"], "SOL-USDT");
        assert_eq!(get_body["strategyProfile"], crate::app::CANONICAL_V4_STRATEGY_PROFILE);

        // Reload from SQLite overrides .env defaults
        let reloaded = crate::app::V3RuntimeOverrides::load_with_sqlite(&state.env, &state.db_path());
        assert_eq!(reloaded.network, "solana");
        assert_eq!(reloaded.trading_pair, "SOL-USDT");
        assert_eq!(reloaded.strategy_profile, crate::app::CANONICAL_V4_STRATEGY_PROFILE);
        assert_eq!(reloaded.strategy_profile_label, crate::app::CANONICAL_V4_STRATEGY_PROFILE);
        assert!((reloaded.target_vol_pct - 22.0).abs() < 1e-9);
        assert!(reloaded.solana_jito_enabled);

        // Verified xStock pair accepted on Solana and persisted + reloaded.
        let ok_xstock = app
            .oneshot(
                HttpRequest::builder()
                    .method("POST")
                    .uri("/api/config/runtime")
                    .header(header::AUTHORIZATION, format!("Bearer {token}"))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"network":"solana","tradingPair":" aaplx-usdt "}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ok_xstock.status(), StatusCode::OK);
        let xs_body: Value =
            serde_json::from_slice(&to_bytes(ok_xstock.into_body(), 1024 * 1024).await.unwrap())
                .unwrap();
        assert_eq!(xs_body["tradingPair"], "AAPLX-USDT");
        let reloaded_x = crate::app::V3RuntimeOverrides::load_with_sqlite(&state.env, &state.db_path());
        assert_eq!(reloaded_x.trading_pair, "AAPLX-USDT");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
