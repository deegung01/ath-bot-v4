//! Solana (SVM) multi-chain module (R4).
//!
//! Provides:
//! - Base58 encoding, decoding, and address validation (32 bytes pubkey).
//! - Private key validation (Base58 keypair 64 bytes / 32 bytes seed, or hex).
//! - Network fee estimation: 5,000 lamports base fee + Priority Fee Compute Units (MicroLamports).
//! - Jupiter v6 Quote & Swap simulation.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use ed25519_dalek::{Signature, Signer as _, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};
use thiserror::Error;
use zeroize::Zeroize;

use crate::chain::allowlist::SolanaAllowlist;
use crate::chain::failover::{
    rpc_host_only, sanitize_rpc_error, FailoverTelemetry, RpcEndpointTelemetry,
};
use crate::chain::types::StartupError;

/// Wrapped SOL mint address on Solana mainnet.
pub const SOL_MINT: &str = "So11111111111111111111111111111111111111112";

/// USDT SPL token mint address on Solana mainnet.
pub const USDT_MINT: &str = "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB";

/// USDC SPL token mint address on Solana mainnet.
pub const USDC_MINT: &str = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v";

/// Phí mạng cơ sở Solana: 5,000 lamports (0.000005 SOL) cho mỗi chữ ký giao dịch.
pub const SOLANA_BASE_FEE_LAMPORTS: u64 = 5_000;

/// Số Compute Units (CU) tiêu chuẩn ước tính cho một giao dịch swap trên Solana (Jupiter/Raydium).
pub const SOLANA_DEFAULT_SWAP_COMPUTE_UNITS: u64 = 200_000;

/// Mức Priority Fee mặc định theo MicroLamports cho mỗi Compute Unit (50,000 micro-lamports / CU).
pub const SOLANA_DEFAULT_PRIORITY_FEE_MICRO_LAMPORTS: u64 = 50_000;

/// Bảng ký tự Base58 chuẩn Bitcoin/Solana.
const BASE58_ALPHABET: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SolanaAddressError {
    #[error("địa chỉ Solana rỗng")]
    Empty,
    #[error("độ dài địa chỉ Solana không hợp lệ ({0} ký tự, yêu cầu 32..=44)")]
    InvalidLength(usize),
    #[error("ký tự Base58 không hợp lệ: '{0}'")]
    InvalidCharacter(char),
    #[error("giải mã Base58 ra {0} bytes (yêu cầu đúng 32 bytes public key)")]
    InvalidByteLength(usize),
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SolanaKeyError {
    #[error("khoá riêng Solana rỗng")]
    Empty,
    #[error("định dạng khoá không hợp lệ: {0}")]
    InvalidFormat(String),
}

/// Mã hoá mảng bytes thành chuỗi Base58 (thuần túy, không phụ thuộc crate ngoài).
pub fn encode_base58(data: &[u8]) -> String {
    if data.is_empty() {
        return String::new();
    }

    // Đếm số byte 0 ở đầu (được map thành '1')
    let mut leading_zeros = 0;
    while leading_zeros < data.len() && data[leading_zeros] == 0 {
        leading_zeros += 1;
    }

    // Chuyển đổi cơ số từ 256 sang 58
    let mut digits: Vec<u8> = Vec::with_capacity(data.len() * 138 / 100 + 1);
    for &byte in &data[leading_zeros..] {
        let mut carry = byte as u32;
        for digit in &mut digits {
            let acc = (*digit as u32) * 256 + carry;
            *digit = (acc % 58) as u8;
            carry = acc / 58;
        }
        while carry > 0 {
            digits.push((carry % 58) as u8);
            carry /= 58;
        }
    }

    let mut result = String::with_capacity(leading_zeros + digits.len());
    for _ in 0..leading_zeros {
        result.push('1');
    }
    for &digit in digits.iter().rev() {
        result.push(BASE58_ALPHABET[digit as usize] as char);
    }
    result
}

/// Giải mã chuỗi Base58 thành vector bytes.
pub fn decode_base58(s: &str) -> Result<Vec<u8>, SolanaAddressError> {
    let s = s.trim();
    if s.is_empty() {
        return Err(SolanaAddressError::Empty);
    }

    let mut leading_ones = 0;
    while leading_ones < s.len() && s.as_bytes()[leading_ones] == b'1' {
        leading_ones += 1;
    }

    let mut bytes: Vec<u8> = Vec::with_capacity(s.len());
    for ch in s[leading_ones..].chars() {
        let val = match BASE58_ALPHABET.iter().position(|&b| b == ch as u8) {
            Some(idx) => idx as u32,
            None => return Err(SolanaAddressError::InvalidCharacter(ch)),
        };

        let mut carry = val;
        for byte in &mut bytes {
            let acc = (*byte as u32) * 58 + carry;
            *byte = (acc & 0xFF) as u8;
            carry = acc >> 8;
        }
        while carry > 0 {
            bytes.push((carry & 0xFF) as u8);
            carry >>= 8;
        }
    }

    let mut result = vec![0u8; leading_ones];
    result.reserve(bytes.len());
    for &b in bytes.iter().rev() {
        result.push(b);
    }
    Ok(result)
}

/// Xác thực định dạng địa chỉ ví Solana (Base58, 32..=44 ký tự, giải mã ra đúng 32 bytes pubkey).
pub fn validate_solana_address(raw: &str) -> Result<[u8; 32], SolanaAddressError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(SolanaAddressError::Empty);
    }
    if raw.len() < 32 || raw.len() > 44 {
        return Err(SolanaAddressError::InvalidLength(raw.len()));
    }

    let decoded = decode_base58(raw)?;
    if decoded.len() != 32 {
        return Err(SolanaAddressError::InvalidByteLength(decoded.len()));
    }

    let mut key = [0u8; 32];
    key.copy_from_slice(&decoded);
    Ok(key)
}

/// Xác thực định dạng khoá riêng Solana:
/// Hỗ trợ Base58 keypair (64 bytes), Base58 seed (32 bytes), hoặc Hex (64 hex / 128 hex ký tự).
pub fn validate_solana_key(raw: &str) -> Result<Vec<u8>, SolanaKeyError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(SolanaKeyError::Empty);
    }

    // Kiểm tra định dạng hex
    if raw.starts_with("0x") || (raw.len() == 64 || raw.len() == 128) && raw.chars().all(|c| c.is_ascii_hexdigit()) {
        let hex_str = raw.trim_start_matches("0x");
        if hex_str.len().is_multiple_of(2) {
            let bytes: Result<Vec<u8>, _> = (0..hex_str.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex_str[i..i + 2], 16))
                .collect();
            if let Ok(b) = bytes {
                if b.len() == 32 || b.len() == 64 {
                    return Ok(b);
                }
            }
        }
    }

    // Kiểm tra Base58
    match decode_base58(raw) {
        Ok(bytes) => {
            if bytes.len() == 64 || bytes.len() == 32 {
                Ok(bytes)
            } else {
                Err(SolanaKeyError::InvalidFormat(format!(
                    "độ dài khoá giải mã Base58 là {} bytes (cần 32 bytes seed hoặc 64 bytes keypair)",
                    bytes.len()
                )))
            }
        }
        Err(err) => Err(SolanaKeyError::InvalidFormat(err.to_string())),
    }
}

/// Tính toán phí mạng Solana (Lamports):
/// `fee_lamports = 5,000 + (compute_units * micro_lamports / 1,000,000)`
pub fn calculate_solana_fee_lamports(
    compute_units: u64,
    micro_lamports_per_cu: u64,
) -> u64 {
    let priority_lamports = (compute_units as u128 * micro_lamports_per_cu as u128) / 1_000_000;
    SOLANA_BASE_FEE_LAMPORTS.saturating_add(priority_lamports as u64)
}

/// Quy đổi phí Solana sang USD.
pub fn solana_fee_usd(fee_lamports: u64, sol_usd: f64) -> f64 {
    (fee_lamports as f64 / 1_000_000_000.0) * sol_usd
}

/// Bước định tuyến swap của Jupiter v6.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct JupiterRouteStep {
    pub dex: String,
    pub input_mint: String,
    pub output_mint: String,
    pub percent: u8,
}

/// Báo giá / mô phỏng kết quả swap qua Jupiter v6 API (R4).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct JupiterQuote {
    pub input_mint: String,
    pub in_amount: u64,
    pub output_mint: String,
    pub out_amount: u64,
    pub other_amount_threshold: u64,
    pub swap_mode: String,
    pub slippage_bps: u32,
    pub price_impact_pct: f64,
    pub route_plan: Vec<JupiterRouteStep>,
    pub fee_lamports: u64,
    pub fee_usd: f64,
}

/// Xây dựng URL truy vấn báo giá Jupiter v6 chuẩn.
pub fn build_jupiter_quote_url(
    input_mint: &str,
    output_mint: &str,
    in_amount: u64,
    slippage_bps: u32,
) -> String {
    format!(
        "https://quote-api.jup.ag/v6/quote?inputMint={}&outputMint={}&amount={}&slippageBps={}",
        input_mint, output_mint, in_amount, slippage_bps
    )
}

/// Ép float -> u64 an toàn cho mô phỏng quote: NaN/∞/vượt MAX ⇒ 0 (không bão hoà thành u64::MAX).
fn safe_floor_u64(value: f64) -> u64 {
    if !value.is_finite() || value <= 0.0 || value >= u64::MAX as f64 {
        0
    } else {
        value.floor() as u64
    }
}

/// Mô phỏng tính toán hoán đổi (swap quote) Solana phù hợp đặc thù Jupiter v6:
/// Tính toán đầu ra thực tế dựa trên giá thị trường `sol_usd`, khấu trừ trượt giá và tính phí mạng.
pub fn simulate_jupiter_quote(
    input_mint: &str,
    output_mint: &str,
    in_amount: u64,
    sol_usd: f64,
    slippage_bps: u32,
    micro_lamports: u64,
) -> JupiterQuote {
    let fee_lamports = calculate_solana_fee_lamports(
        SOLANA_DEFAULT_SWAP_COMPUTE_UNITS,
        if micro_lamports == 0 {
            SOLANA_DEFAULT_PRIORITY_FEE_MICRO_LAMPORTS
        } else {
            micro_lamports
        },
    );
    let fee_usd = solana_fee_usd(fee_lamports, sol_usd);

    let is_buying_sol = input_mint == USDT_MINT || input_mint == USDC_MINT;
    let pool_fee_bps = 25u32; // Phí AMM thanh khoản chuẩn 0.25% (Raydium / Whirlpool)

    let out_amount = if is_buying_sol {
        // Input: USDT (6 decimals) -> Output: SOL (9 decimals)
        let in_usd = in_amount as f64 / 1_000_000.0;
        let effective_usd = in_usd * (1.0 - (pool_fee_bps as f64 / 10_000.0));
        let sol_amount = if sol_usd.is_finite() && sol_usd > 0.0 {
            (effective_usd / sol_usd).max(0.0)
        } else {
            0.0
        };
        safe_floor_u64(sol_amount * 1_000_000_000.0)
    } else {
        // Input: SOL (9 decimals) -> Output: USDT (6 decimals)
        let in_sol = in_amount as f64 / 1_000_000_000.0;
        let effective_sol = in_sol * (1.0 - (pool_fee_bps as f64 / 10_000.0));
        let usd_amount = if sol_usd.is_finite() {
            (effective_sol * sol_usd).max(0.0)
        } else {
            0.0
        };
        safe_floor_u64(usd_amount * 1_000_000.0)
    };

    let slip_factor = (10_000u64.saturating_sub(slippage_bps as u64)) as f64 / 10_000.0;
    let other_amount_threshold = safe_floor_u64(out_amount as f64 * slip_factor);

    JupiterQuote {
        input_mint: input_mint.to_string(),
        in_amount,
        output_mint: output_mint.to_string(),
        out_amount,
        other_amount_threshold,
        swap_mode: "ExactIn".to_string(),
        slippage_bps,
        price_impact_pct: 0.04,
        route_plan: vec![JupiterRouteStep {
            dex: "Raydium CLMM".to_string(),
            input_mint: input_mint.to_string(),
            output_mint: output_mint.to_string(),
            percent: 100,
        }],
        fee_lamports,
        fee_usd,
    }
}

// ───────────────────────── PRODUCTION SOLANA HARDENING (M2 / R4) ─────────────────────────

/// Ed25519 Solana keypair with automatic zeroization on drop and secret-redacted `Debug`.
pub struct SolanaKeypair {
    seed: [u8; 32],
    pubkey: [u8; 32],
}

impl Drop for SolanaKeypair {
    fn drop(&mut self) {
        self.seed.zeroize();
    }
}

impl fmt::Debug for SolanaKeypair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SolanaKeypair")
            .field("pubkey", &self.pubkey_base58())
            .finish()
    }
}

impl SolanaKeypair {
    pub fn from_str_secret(raw: &str) -> Result<Self, StartupError> {
        let mut bytes = validate_solana_key(raw)
            .map_err(|e| StartupError::new("BAD_PRIVATE_KEY", e.to_string()))?;
        let res = (|| -> Result<Self, StartupError> {
            let mut seed = [0u8; 32];
            seed.copy_from_slice(&bytes[..32]);
            let signing = SigningKey::from_bytes(&seed);
            let pubkey = signing.verifying_key().to_bytes();
            if bytes.len() == 64 && bytes[32..64] != pubkey {
                seed.zeroize();
                return Err(StartupError::new(
                    "BAD_PRIVATE_KEY",
                    "64-byte Solana keypair public key suffix does not match derived ed25519 pubkey",
                ));
            }
            Ok(Self { seed, pubkey })
        })();
        bytes.zeroize();
        res
    }

    pub fn pubkey_bytes(&self) -> [u8; 32] {
        self.pubkey
    }

    pub fn pubkey_base58(&self) -> String {
        bs58::encode(&self.pubkey).into_string()
    }

    pub fn sign_message(&self, message: &[u8]) -> [u8; 64] {
        let signing = SigningKey::from_bytes(&self.seed);
        signing.sign(message).to_bytes()
    }

    pub fn verify_strict(&self, message: &[u8], sig: &[u8; 64]) -> Result<(), String> {
        let vk = VerifyingKey::from_bytes(&self.pubkey)
            .map_err(|e| format!("SIGN_ERROR: invalid ed25519 verifying key ({e})"))?;
        let signature = Signature::from_bytes(sig);
        vk.verify_strict(message, &signature)
            .map_err(|e| format!("SIGN_ERROR: ed25519 strict verification failed ({e})"))
    }

    pub fn assert_matches_wallet(&self, expected_wallet: &str) -> Result<[u8; 32], StartupError> {
        let expected = validate_solana_address(expected_wallet)
            .map_err(|e| StartupError::new("BAD_WALLET_ADDRESS", e.to_string()))?;
        if expected != self.pubkey {
            return Err(StartupError::new(
                "SIGNER_MISMATCH",
                format!(
                    "Solana keypair pubkey {} does not match WALLET_ADDRESS {}",
                    self.pubkey_base58(),
                    expected_wallet.trim()
                ),
            ));
        }
        Ok(self.pubkey)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolanaHttpResponse {
    pub status: u16,
    pub body: String,
}

/// Synchronous HTTP transport trait allowing deterministic offline tests via mocks or local `TcpListener`.
pub trait SolanaTransport: Send + Sync {
    fn post_json(&self, url: &str, body: &serde_json::Value) -> Result<SolanaHttpResponse, String>;
    fn get_json(&self, url: &str) -> Result<SolanaHttpResponse, String>;
}

/// Production `reqwest::blocking` transport with explicit timeouts and URL redaction on errors.
pub struct HttpSolanaTransport {
    client: reqwest::blocking::Client,
}

impl HttpSolanaTransport {
    pub fn new() -> Result<Self, StartupError> {
        let client = reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| StartupError::new("RUNTIME_ERROR", format!("reqwest client build failed: {e}")))?;
        Ok(Self { client })
    }
}

impl SolanaTransport for HttpSolanaTransport {
    fn post_json(&self, url: &str, body: &serde_json::Value) -> Result<SolanaHttpResponse, String> {
        let resp = self
            .client
            .post(url)
            .json(body)
            .send()
            .map_err(|e| sanitize_rpc_error(&e.to_string()))?;
        let status = resp.status().as_u16();
        let text = resp
            .text()
            .map_err(|e| sanitize_rpc_error(&e.to_string()))?;
        Ok(SolanaHttpResponse { status, body: text })
    }

    fn get_json(&self, url: &str) -> Result<SolanaHttpResponse, String> {
        let resp = self
            .client
            .get(url)
            .send()
            .map_err(|e| sanitize_rpc_error(&e.to_string()))?;
        let status = resp.status().as_u16();
        let text = resp
            .text()
            .map_err(|e| sanitize_rpc_error(&e.to_string()))?;
        Ok(SolanaHttpResponse { status, body: text })
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct SolanaRpcEndpoint {
    pub label: String,
    pub url: String,
}

impl fmt::Debug for SolanaRpcEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SolanaRpcEndpoint")
            .field("label", &self.label)
            .field("host", &rpc_host_only(&self.url))
            .finish()
    }
}

fn env_declares_solana_network(env: &BTreeMap<String, String>) -> bool {
    let is_solana = |raw: Option<&String>| {
        raw.map(|v| v.trim().to_ascii_lowercase())
            .is_some_and(|v| matches!(v.as_str(), "solana" | "sol" | "solana-mainnet" | "101"))
    };
    is_solana(env.get("NETWORK")) || is_solana(env.get("CHAIN_ID"))
}

fn push_solana_rpc_endpoint(
    out: &mut Vec<SolanaRpcEndpoint>,
    seen: &mut std::collections::HashSet<String>,
    env: &BTreeMap<String, String>,
    label: &str,
    key: &str,
) {
    if let Some(raw) = env.get(key).map(|v| v.trim()).filter(|v| !v.is_empty()) {
        if seen.insert(raw.to_string()) {
            out.push(SolanaRpcEndpoint {
                label: label.to_string(),
                url: raw.to_string(),
            });
        }
    }
}

pub fn resolve_solana_rpc_endpoints(env: &BTreeMap<String, String>) -> Vec<SolanaRpcEndpoint> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (label, key) in [
        ("primary", "SOLANA_RPC_PRIMARY"),
        ("fallback1", "SOLANA_RPC_FALLBACK_1"),
        ("fallback2", "SOLANA_RPC_FALLBACK_2"),
    ] {
        push_solana_rpc_endpoint(&mut out, &mut seen, env, label, key);
    }
    if out.is_empty() {
        push_solana_rpc_endpoint(&mut out, &mut seen, env, "primary", "SOLANA_RPC_URL");
    }
    // Launcher/legacy cấu hình dùng chung RPC_URL_PRIMARY/RPC_URL_FALLBACK cho mạng Solana.
    if out.is_empty() && env_declares_solana_network(env) {
        push_solana_rpc_endpoint(&mut out, &mut seen, env, "primary", "RPC_URL_PRIMARY");
        push_solana_rpc_endpoint(&mut out, &mut seen, env, "fallback1", "RPC_URL_FALLBACK");
    }
    out
}

#[derive(Debug, Default)]
struct SolanaEndpointHealth {
    up: Option<bool>,
    latency_ms: Option<i64>,
    last_ok_at_ms: Option<i64>,
    last_err_at: Option<Instant>,
    consecutive_failures: u32,
}

struct SolanaInternalSlot {
    label: String,
    host: String,
    url: String,
    health: Mutex<SolanaEndpointHealth>,
}

/// Single-attempt broadcast guard for Solana transactions (prevents blind duplicate sends).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SolanaBroadcastAttempt {
    attempted: bool,
    signature: Option<String>,
    error: Option<String>,
    tx_sha256: Option<String>,
}

impl SolanaBroadcastAttempt {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn attempted(&self) -> bool {
        self.attempted
    }
    pub fn signature(&self) -> Option<&str> {
        self.signature.as_deref()
    }
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub fn tx_sha256(&self) -> Option<&str> {
        self.tx_sha256.as_deref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolanaBlockhash {
    pub blockhash: String,
    pub last_valid_block_height: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolanaSimResult {
    pub ok: bool,
    pub err: Option<String>,
    pub units_consumed: Option<u64>,
    pub logs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolanaSignatureStatus {
    pub slot: u64,
    pub confirmations: Option<u64>,
    pub confirmation_status: Option<String>,
    pub err: Option<String>,
}

impl SolanaSignatureStatus {
    pub fn is_confirmed(&self) -> bool {
        if self.err.is_some() {
            return false;
        }
        matches!(
            self.confirmation_status.as_deref(),
            Some("confirmed") | Some("finalized")
        ) || (self.confirmation_status.is_none() && self.confirmations.is_some_and(|c| c > 0))
    }
}

/// Multi-endpoint Solana JSON-RPC client with mid-flight failover and URL redaction.
pub struct SolanaChainClient<T: SolanaTransport> {
    slots: Vec<SolanaInternalSlot>,
    active_idx: AtomicUsize,
    recovery_cooldown: Duration,
    transport: T,
}

impl<T: SolanaTransport> fmt::Debug for SolanaChainClient<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hosts: Vec<(&str, &str)> = self
            .slots
            .iter()
            .map(|s| (s.label.as_str(), s.host.as_str()))
            .collect();
        f.debug_struct("SolanaChainClient")
            .field("active_idx", &self.active_idx.load(Ordering::Acquire))
            .field("endpoints", &hosts)
            .finish()
    }
}

impl SolanaChainClient<HttpSolanaTransport> {
    pub fn new_http(endpoints: Vec<SolanaRpcEndpoint>) -> Result<Self, StartupError> {
        let transport = HttpSolanaTransport::new()?;
        Self::new(endpoints, transport)
    }
}

impl<T: SolanaTransport> SolanaChainClient<T> {
    pub fn new(endpoints: Vec<SolanaRpcEndpoint>, transport: T) -> Result<Self, StartupError> {
        if endpoints.is_empty() {
            return Err(StartupError::new(
                "NO_RPC_ENDPOINTS",
                "Solana RPC endpoints list is empty",
            ));
        }
        let mut slots = Vec::with_capacity(endpoints.len());
        for ep in endpoints {
            let parsed = reqwest::Url::parse(ep.url.trim())
                .map_err(|e| StartupError::new("BAD_RPC_URL", format!("invalid Solana RPC URL: {e}")))?;
            if parsed.scheme() != "http" && parsed.scheme() != "https" {
                return Err(StartupError::new(
                    "BAD_RPC_URL",
                    "Solana RPC URL must use http or https",
                ));
            }
            slots.push(SolanaInternalSlot {
                label: ep.label,
                host: rpc_host_only(ep.url.trim()),
                url: ep.url.trim().to_string(),
                health: Mutex::new(SolanaEndpointHealth::default()),
            });
        }
        Ok(Self {
            slots,
            active_idx: AtomicUsize::new(0),
            recovery_cooldown: Duration::from_secs(30),
            transport,
        })
    }

    pub fn with_recovery_cooldown(mut self, cooldown: Duration) -> Self {
        self.recovery_cooldown = cooldown;
        self
    }

    fn now_ms() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
            .unwrap_or(0)
    }

    fn is_retryable_http_or_rpc(status: u16, msg: &str) -> bool {
        if status == 429 || status >= 500 || status == 408 {
            return true;
        }
        let low = msg.to_ascii_lowercase();
        low.contains("timeout")
            || low.contains("timed out")
            || low.contains("connection")
            || low.contains("too many requests")
            || low.contains("rate limit")
            || low.contains("service unavailable")
            || low.contains("node is behind")
    }

    fn rpc_call_read(
        &self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let len = self.slots.len();
        let mut start = self.active_idx.load(Ordering::Acquire) % len;
        if start != 0 {
            if let Ok(h) = self.slots[0].health.lock() {
                if h.last_err_at
                    .map(|t| t.elapsed() >= self.recovery_cooldown)
                    .unwrap_or(true)
                {
                    start = 0;
                }
            }
        }

        let req_body = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": params,
        });

        let mut last_err = String::from("SOLANA_RPC_ERROR: no endpoint attempted");
        for offset in 0..len {
            let idx = (start + offset) % len;
            let slot = &self.slots[idx];
            let started = Instant::now();
            match self.transport.post_json(&slot.url, &req_body) {
                Ok(resp) => {
                    let elapsed = i64::try_from(started.elapsed().as_millis()).unwrap_or(0).max(1);
                    if resp.status >= 400 {
                        let msg = format!(
                            "SOLANA_RPC_ERROR ({}): HTTP {}",
                            slot.host, resp.status
                        );
                        if let Ok(mut h) = slot.health.lock() {
                            h.up = Some(false);
                            h.last_err_at = Some(Instant::now());
                            h.consecutive_failures = h.consecutive_failures.saturating_add(1);
                        }
                        last_err = msg.clone();
                        if Self::is_retryable_http_or_rpc(resp.status, &resp.body) {
                            continue;
                        }
                        return Err(msg);
                    }
                    let parsed: serde_json::Value = match serde_json::from_str(&resp.body) {
                        Ok(v) => v,
                        Err(e) => {
                            let msg = format!("SOLANA_RPC_ERROR ({}): invalid JSON ({e})", slot.host);
                            last_err = msg;
                            continue;
                        }
                    };
                    if let Some(err_obj) = parsed.get("error") {
                        let err_str = err_obj.to_string();
                        let msg = format!("SOLANA_RPC_ERROR ({}): {err_str}", slot.host);
                        if Self::is_retryable_http_or_rpc(200, &err_str) {
                            if let Ok(mut h) = slot.health.lock() {
                                h.up = Some(false);
                                h.last_err_at = Some(Instant::now());
                                h.consecutive_failures = h.consecutive_failures.saturating_add(1);
                            }
                            last_err = msg;
                            continue;
                        }
                        return Err(msg);
                    }
                    let result = parsed.get("result").cloned().ok_or_else(|| {
                        format!("SOLANA_RPC_ERROR ({}): missing result field", slot.host)
                    })?;
                    if let Ok(mut h) = slot.health.lock() {
                        h.up = Some(true);
                        h.latency_ms = Some(elapsed);
                        h.last_ok_at_ms = Some(Self::now_ms());
                        h.consecutive_failures = 0;
                    }
                    self.active_idx.store(idx, Ordering::Release);
                    return Ok(result);
                }
                Err(e) => {
                    let clean = sanitize_rpc_error(&e);
                    if let Ok(mut h) = slot.health.lock() {
                        h.up = Some(false);
                        h.last_err_at = Some(Instant::now());
                        h.consecutive_failures = h.consecutive_failures.saturating_add(1);
                    }
                    last_err = format!("SOLANA_RPC_ERROR ({}): {clean}", slot.host);
                    continue;
                }
            }
        }
        Err(last_err)
    }

    pub fn telemetry(&self) -> FailoverTelemetry {
        let active_idx = self.active_idx.load(Ordering::Acquire) % self.slots.len();
        let mut endpoints = Vec::with_capacity(self.slots.len());
        let mut latest_ok: Option<i64> = None;
        for (idx, slot) in self.slots.iter().enumerate() {
            let h = slot.health.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(ok_ms) = h.last_ok_at_ms {
                latest_ok = Some(latest_ok.map(|m| m.max(ok_ms)).unwrap_or(ok_ms));
            }
            endpoints.push(RpcEndpointTelemetry {
                label: slot.label.clone(),
                host: slot.host.clone(),
                active: idx == active_idx,
                up: h.up,
                latency_ms: h.latency_ms,
                last_ok_at_ms: h.last_ok_at_ms,
                consecutive_failures: h.consecutive_failures,
            });
        }
        FailoverTelemetry {
            active_endpoint: self.slots[active_idx].label.clone(),
            active_host: self.slots[active_idx].host.clone(),
            last_ok_at_ms: latest_ok,
            endpoints,
        }
    }

    pub fn get_slot(&self) -> Result<u64, String> {
        let res = self.rpc_call_read("getSlot", serde_json::json!([]))?;
        res.as_u64()
            .ok_or_else(|| "SOLANA_RPC_ERROR: getSlot non-u64 result".to_string())
    }

    pub fn get_block_height(&self) -> Result<u64, String> {
        let res = self.rpc_call_read("getBlockHeight", serde_json::json!([]))?;
        res.as_u64()
            .ok_or_else(|| "SOLANA_RPC_ERROR: getBlockHeight non-u64 result".to_string())
    }

    pub fn get_latest_blockhash(&self) -> Result<SolanaBlockhash, String> {
        let res = self.rpc_call_read(
            "getLatestBlockhash",
            serde_json::json!([{ "commitment": "confirmed" }]),
        )?;
        let val = res.get("value").unwrap_or(&res);
        let blockhash = val
            .get("blockhash")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| "SOLANA_RPC_ERROR: missing blockhash".to_string())?
            .to_string();
        let last_valid_block_height = val
            .get("lastValidBlockHeight")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| "SOLANA_RPC_ERROR: missing lastValidBlockHeight".to_string())?;
        Ok(SolanaBlockhash {
            blockhash,
            last_valid_block_height,
        })
    }

    pub fn get_balance_lamports(&self, pubkey: &str) -> Result<u64, String> {
        validate_solana_address(pubkey)
            .map_err(|e| format!("BAD_WALLET_ADDRESS: {e}"))?;
        let res = self.rpc_call_read(
            "getBalance",
            serde_json::json!([pubkey.trim(), { "commitment": "confirmed" }]),
        )?;
        res.get("value")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| "SOLANA_RPC_ERROR: missing getBalance value".to_string())
    }

    pub fn get_spl_token_balance(&self, owner: &str, mint: &str) -> Result<u64, String> {
        validate_solana_address(owner).map_err(|e| format!("BAD_WALLET_ADDRESS: {e}"))?;
        validate_solana_address(mint).map_err(|e| format!("TOKEN_NOT_ALLOWED: {e}"))?;
        let res = self.rpc_call_read(
            "getTokenAccountsByOwner",
            serde_json::json!([
                owner.trim(),
                { "mint": mint.trim() },
                { "encoding": "jsonParsed", "commitment": "confirmed" }
            ]),
        )?;
        let accounts = res
            .get("value")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| "SOLANA_RPC_ERROR: getTokenAccountsByOwner missing value array".to_string())?;
        let mut total = 0u64;
        for acc in accounts {
            if let Some(amt_str) = acc
                .pointer("/account/data/parsed/info/tokenAmount/amount")
                .and_then(serde_json::Value::as_str)
            {
                let amt = amt_str.parse::<u64>().map_err(|e| {
                    format!("SOLANA_RPC_ERROR: invalid SPL tokenAmount '{amt_str}': {e}")
                })?;
                total = total.saturating_add(amt);
            }
        }
        Ok(total)
    }

    pub fn has_sufficient_sol_reserve(
        &self,
        owner: &str,
        allowlist: &SolanaAllowlist,
        priority_lamports: u64,
        needs_ata_rent: bool,
    ) -> Result<bool, String> {
        let balance = self.get_balance_lamports(owner)?;
        let mut required = allowlist
            .rent_reserves
            .min_sol_balance_lamports
            .saturating_add(allowlist.rent_reserves.tx_base_fee_lamports)
            .saturating_add(priority_lamports);
        if needs_ata_rent {
            required = required.saturating_add(allowlist.rent_reserves.spl_token_account_rent_lamports);
        }
        Ok(balance >= required)
    }

    pub fn simulate_transaction(&self, tx_base64: &str) -> Result<SolanaSimResult, String> {
        let res = self.rpc_call_read(
            "simulateTransaction",
            serde_json::json!([
                tx_base64.trim(),
                { "encoding": "base64", "sigVerify": false, "commitment": "confirmed" }
            ]),
        )?;
        let val = res.get("value").unwrap_or(&res);
        let err = val.get("err").and_then(|e| {
            if e.is_null() {
                None
            } else {
                Some(e.to_string())
            }
        });
        let units_consumed = val
            .get("unitsConsumed")
            .and_then(serde_json::Value::as_u64);
        let logs = val
            .get("logs")
            .and_then(serde_json::Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        Ok(SolanaSimResult {
            ok: err.is_none(),
            err,
            units_consumed,
            logs,
        })
    }

    /// Single-attempt broadcast on active endpoint only (NO blind retry/failover after broadcast start).
    pub fn send_transaction(
        &self,
        attempt: &mut SolanaBroadcastAttempt,
        signed_tx_base64: &str,
    ) -> Result<String, String> {
        if attempt.attempted {
            return Err(format!(
                "BROADCAST_ALREADY_ATTEMPTED: Solana tx already attempted (sig={:?}, err={:?})",
                attempt.signature, attempt.error
            ));
        }
        attempt.attempted = true;
        let mut hasher = Sha256::new();
        hasher.update(signed_tx_base64.trim().as_bytes());
        attempt.tx_sha256 = Some(
            hasher
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
        );

        let idx = self.active_idx.load(Ordering::Acquire) % self.slots.len();
        let slot = &self.slots[idx];
        let body = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "sendTransaction",
            "params": [
                signed_tx_base64.trim(),
                { "encoding": "base64", "skipPreflight": false, "maxRetries": 0 }
            ]
        });

        let resp = match self.transport.post_json(&slot.url, &body) {
            Ok(r) => r,
            Err(e) => {
                let msg = sanitize_rpc_error(&e);
                attempt.error = Some(msg.clone());
                return Err(format!("BROADCAST_UNCERTAIN: {msg}"));
            }
        };
        if resp.status >= 400 {
            let msg = format!("SOLANA_RPC_ERROR ({}): HTTP {}", slot.host, resp.status);
            attempt.error = Some(msg.clone());
            return Err(format!("BROADCAST_UNCERTAIN: {msg}"));
        }
        let parsed: serde_json::Value = match serde_json::from_str(&resp.body) {
            Ok(v) => v,
            Err(e) => {
                let msg = format!("SOLANA_RPC_ERROR ({}): invalid JSON ({e})", slot.host);
                attempt.error = Some(msg.clone());
                return Err(format!("BROADCAST_UNCERTAIN: {msg}"));
            }
        };
        if let Some(err_obj) = parsed.get("error") {
            let msg = format!("SOLANA_RPC_ERROR ({}): {err_obj}", slot.host);
            attempt.error = Some(msg.clone());
            return Err(msg);
        }
        let sig = parsed
            .get("result")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| "BROADCAST_UNCERTAIN: missing signature result".to_string())?
            .to_string();
        attempt.signature = Some(sig.clone());
        Ok(sig)
    }

    pub fn get_signature_status(
        &self,
        signature: &str,
    ) -> Result<Option<SolanaSignatureStatus>, String> {
        let res = self.rpc_call_read(
            "getSignatureStatuses",
            serde_json::json!([[signature.trim()], { "searchTransactionHistory": true }]),
        )?;
        let arr = res
            .get("value")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| "SOLANA_RPC_ERROR: missing getSignatureStatuses value".to_string())?;
        let Some(first) = arr.first() else {
            return Ok(None);
        };
        if first.is_null() {
            return Ok(None);
        }
        let slot = first
            .get("slot")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let confirmations = first.get("confirmations").and_then(serde_json::Value::as_u64);
        let confirmation_status = first
            .get("confirmationStatus")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string);
        let err = first.get("err").and_then(|e| {
            if e.is_null() {
                None
            } else {
                Some(e.to_string())
            }
        });
        Ok(Some(SolanaSignatureStatus {
            slot,
            confirmations,
            confirmation_status,
            err,
        }))
    }
}

// ───────────────────────── JUPITER V6 HTTP CLIENT ─────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct JupiterQuoteResponse {
    pub input_mint: String,
    pub output_mint: String,
    pub in_amount: u64,
    pub out_amount: u64,
    pub other_amount_threshold: u64,
    pub slippage_bps: u32,
    pub price_impact_pct: f64,
    pub raw: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JupiterSwapResponse {
    pub swap_transaction: String,
    pub last_valid_block_height: u64,
}

fn parse_u64_json_field(val: &serde_json::Value, field: &str) -> Result<u64, String> {
    let v = val
        .get(field)
        .ok_or_else(|| format!("JUPITER_QUOTE_ERROR: missing field {field}"))?;
    if let Some(n) = v.as_u64() {
        return Ok(n);
    }
    if let Some(s) = v.as_str() {
        return s
            .trim()
            .parse::<u64>()
            .map_err(|e| format!("JUPITER_QUOTE_ERROR: invalid u64 {field}='{s}': {e}"));
    }
    Err(format!("JUPITER_QUOTE_ERROR: invalid type for {field}"))
}

#[allow(clippy::too_many_arguments)]
pub fn fetch_jupiter_quote(
    transport: &dyn SolanaTransport,
    base_url: &str,
    allowlist: &SolanaAllowlist,
    input_mint: &str,
    output_mint: &str,
    amount: u64,
    slippage_bps: u32,
    max_slippage_bps: u32,
) -> Result<JupiterQuoteResponse, String> {
    allowlist
        .assert_tradable_mint(input_mint)
        .map_err(|e| e.to_string())?;
    allowlist
        .assert_tradable_mint(output_mint)
        .map_err(|e| e.to_string())?;
    if amount == 0 {
        return Err("BAD_AMOUNT: Jupiter quote amount must be > 0".to_string());
    }
    if slippage_bps > max_slippage_bps || slippage_bps >= 10_000 {
        return Err(format!(
            "SLIPPAGE_TOO_HIGH: slippage_bps {slippage_bps} exceeds max {max_slippage_bps}"
        ));
    }

    let base = base_url.trim().trim_end_matches('/');
    let url = format!(
        "{base}/v6/quote?inputMint={}&outputMint={}&amount={}&slippageBps={}",
        input_mint.trim(),
        output_mint.trim(),
        amount,
        slippage_bps
    );
    let resp = transport.get_json(&url)?;
    if resp.status >= 400 {
        return Err(format!(
            "JUPITER_QUOTE_ERROR: HTTP {} ({})",
            resp.status,
            rpc_host_only(&url)
        ));
    }
    let raw: serde_json::Value = serde_json::from_str(&resp.body)
        .map_err(|e| format!("JUPITER_QUOTE_ERROR: invalid JSON ({e})"))?;

    let resp_input_mint = raw
        .get("inputMint")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "JUPITER_QUOTE_ERROR: missing inputMint in response".to_string())?;
    if resp_input_mint != input_mint.trim() {
        return Err(format!(
            "JUPITER_QUOTE_ERROR: response inputMint '{}' != requested '{}'",
            resp_input_mint,
            input_mint.trim()
        ));
    }
    let resp_output_mint = raw
        .get("outputMint")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "JUPITER_QUOTE_ERROR: missing outputMint in response".to_string())?;
    if resp_output_mint != output_mint.trim() {
        return Err(format!(
            "JUPITER_QUOTE_ERROR: response outputMint '{}' != requested '{}'",
            resp_output_mint,
            output_mint.trim()
        ));
    }
    let in_amount = parse_u64_json_field(&raw, "inAmount")?;
    if in_amount != amount {
        return Err(format!(
            "JUPITER_QUOTE_ERROR: response inAmount {in_amount} != requested {amount}"
        ));
    }
    let out_amount = parse_u64_json_field(&raw, "outAmount")?;
    let other_amount_threshold = parse_u64_json_field(&raw, "otherAmountThreshold")?;
    if out_amount == 0 || other_amount_threshold == 0 {
        return Err("ZERO_AMOUNT_OUT_MIN: Jupiter quote returned zero outAmount or otherAmountThreshold".to_string());
    }
    let price_impact_pct = raw
        .get("priceImpactPct")
        .and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok()))
        })
        .unwrap_or(0.0);

    Ok(JupiterQuoteResponse {
        input_mint: input_mint.trim().to_string(),
        output_mint: output_mint.trim().to_string(),
        in_amount,
        out_amount,
        other_amount_threshold,
        slippage_bps,
        price_impact_pct,
        raw,
    })
}

pub fn fetch_jupiter_swap_tx(
    transport: &dyn SolanaTransport,
    base_url: &str,
    quote: &JupiterQuoteResponse,
    user_pubkey: &str,
    cu_price_micro_lamports: Option<u64>,
    jito_tip_lamports: Option<u64>,
    wrap_and_unwrap_sol: bool,
) -> Result<JupiterSwapResponse, String> {
    validate_solana_address(user_pubkey).map_err(|e| format!("BAD_WALLET_ADDRESS: {e}"))?;
    let base = base_url.trim().trim_end_matches('/');
    let url = format!("{base}/v6/swap");

    let mut body = serde_json::json!({
        "quoteResponse": quote.raw,
        "userPublicKey": user_pubkey.trim(),
        // BUY và SELL từ WSOL ATA giữ `wrapAndUnwrapSol:false` để WSOL nằm trong SPL ATA, reconciliation
        // đọc nhất quán; SELL vị thế legacy đang giữ native SOL sẽ bật `true` để Jupiter wrap khi bán.
        "wrapAndUnwrapSol": wrap_and_unwrap_sol,
        "dynamicComputeUnitLimit": true
    });
    if let Some(cu_price) = cu_price_micro_lamports {
        body["computeUnitPriceMicroLamports"] = serde_json::json!(cu_price);
    }
    if let Some(tip) = jito_tip_lamports {
        body["prioritizationFeeLamports"] = serde_json::json!({ "jitoTipLamports": tip });
    }

    let resp = transport.post_json(&url, &body)?;
    if resp.status >= 400 {
        return Err(format!(
            "JUPITER_QUOTE_ERROR: /v6/swap HTTP {} ({})",
            resp.status,
            rpc_host_only(&url)
        ));
    }
    let parsed: serde_json::Value = serde_json::from_str(&resp.body)
        .map_err(|e| format!("JUPITER_QUOTE_ERROR: invalid /v6/swap JSON ({e})"))?;

    let swap_transaction = parsed
        .get("swapTransaction")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "JUPITER_QUOTE_ERROR: missing swapTransaction".to_string())?
        .to_string();
    let last_valid_block_height = parsed
        .get("lastValidBlockHeight")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| "JUPITER_QUOTE_ERROR: missing lastValidBlockHeight".to_string())?;

    Ok(JupiterSwapResponse {
        swap_transaction,
        last_valid_block_height,
    })
}

// ───────────────────────── VERSIONED TRANSACTION SIGNER ─────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedSolanaTx {
    pub signature_base58: String,
    pub pubkey_base58: String,
    pub signed_tx_base64: String,
    pub raw_tx: Vec<u8>,
    pub message_bytes: Vec<u8>,
}

/// Decodes Solana compact-u16 (shortvec) returning `(value, bytes_consumed)`.
pub fn decode_compact_u16(data: &[u8]) -> Result<(usize, usize), String> {
    let mut val = 0usize;
    let mut shift = 0usize;
    for (idx, &b) in data.iter().take(3).enumerate() {
        val |= usize::from(b & 0x7f) << shift;
        if (b & 0x80) == 0 {
            if idx > 0 && b == 0 {
                return Err("INVALID_TX: non-canonical overlong compact-u16".to_string());
            }
            if idx == 2 && b > 0x03 {
                return Err("INVALID_TX: compact-u16 overflow".to_string());
            }
            return Ok((val, idx + 1));
        }
        shift += 7;
    }
    Err("INVALID_TX: truncated compact-u16".to_string())
}

/// Encodes compact-u16 (for tests and wire construction).
pub fn encode_compact_u16(mut value: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(3);
    loop {
        let mut elem = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(elem);
            break;
        }
        elem |= 0x80;
        out.push(elem);
    }
    out
}

/// Parses a base64-encoded Solana Legacy or v0 `VersionedTransaction`, verifies fee payer key #0
/// matches `keypair`, signs `message_bytes` with ed25519, writes slot-0 signature, and verifies strictly.
pub fn sign_solana_versioned_transaction(
    tx_base64: &str,
    keypair: &SolanaKeypair,
) -> Result<SignedSolanaTx, String> {
    let mut raw = base64::engine::general_purpose::STANDARD
        .decode(tx_base64.trim())
        .map_err(|e| format!("INVALID_TX: invalid base64 swapTransaction ({e})"))?;

    let (num_sigs, sig_len_bytes) = decode_compact_u16(&raw)?;
    if num_sigs == 0 {
        return Err("INVALID_TX: Solana transaction has 0 signature slots".to_string());
    }
    let sigs_end = sig_len_bytes
        .checked_add(num_sigs.saturating_mul(64))
        .ok_or_else(|| "INVALID_TX: signature section overflow".to_string())?;
    if raw.len() <= sigs_end {
        return Err("INVALID_TX: truncated Solana transaction message".to_string());
    }

    let message_bytes = raw[sigs_end..].to_vec();
    let msg_prefix = message_bytes[0];
    let header_offset = if (msg_prefix & 0x80) != 0 {
        let version = msg_prefix & 0x7f;
        if version != 0 {
            return Err(format!("INVALID_TX: unsupported Solana message version v{version}"));
        }
        1usize
    } else {
        0usize
    };

    if message_bytes.len() < header_offset + 4 {
        return Err("INVALID_TX: truncated Solana message header".to_string());
    }
    let num_required_sigs = usize::from(message_bytes[header_offset]);
    let num_ro_signed = usize::from(message_bytes[header_offset + 1]);
    let num_ro_unsigned = usize::from(message_bytes[header_offset + 2]);
    if num_required_sigs == 0 || num_required_sigs != num_sigs {
        return Err(format!(
            "INVALID_TX: signature slots ({num_sigs}) != header numRequiredSignatures ({num_required_sigs})"
        ));
    }
    if num_ro_signed >= num_required_sigs {
        return Err(format!(
            "INVALID_TX: numReadonlySignedAccounts ({num_ro_signed}) >= numRequiredSignatures ({num_required_sigs})"
        ));
    }

    let (num_static_keys, keys_len_bytes) = decode_compact_u16(&message_bytes[header_offset + 3..])?;
    let first_key_offset = header_offset + 3 + keys_len_bytes;
    let unsigned_end = num_required_sigs
        .checked_add(num_ro_unsigned)
        .ok_or_else(|| "INVALID_TX: Solana message header account count overflow".to_string())?;
    if num_static_keys < num_required_sigs || unsigned_end > num_static_keys {
        return Err(format!(
            "INVALID_TX: invalid Solana message static key count ({num_static_keys}) for header ({num_required_sigs}, {num_ro_signed}, {num_ro_unsigned})"
        ));
    }
    let keys_byte_len = num_static_keys
        .checked_mul(32)
        .ok_or_else(|| "INVALID_TX: Solana static account key count overflow".to_string())?;
    let keys_end = first_key_offset
        .checked_add(keys_byte_len)
        .ok_or_else(|| "INVALID_TX: Solana static account key offset overflow".to_string())?;
    let blockhash_end = keys_end
        .checked_add(32)
        .ok_or_else(|| "INVALID_TX: Solana message length overflow".to_string())?;
    if message_bytes.len() <= blockhash_end {
        return Err(format!(
            "INVALID_TX: truncated Solana message ({} bytes <= {} bytes for {} static keys + blockhash)",
            message_bytes.len(),
            blockhash_end,
            num_static_keys
        ));
    }

    let mut cursor = blockhash_end;
    let (num_instructions, ix_count_bytes) = decode_compact_u16(&message_bytes[cursor..])?;
    cursor = cursor
        .checked_add(ix_count_bytes)
        .ok_or_else(|| "INVALID_TX: instruction count offset overflow".to_string())?;
    let mut max_v0_acc_idx: Option<u8> = None;

    for _ in 0..num_instructions {
        if cursor >= message_bytes.len() {
            return Err("INVALID_TX: truncated Solana instruction program_id_index".to_string());
        }
        let program_id_index = usize::from(message_bytes[cursor]);
        cursor += 1;
        if program_id_index >= num_static_keys {
            return Err(format!(
                "INVALID_TX: instruction program_id_index ({program_id_index}) >= static keys ({num_static_keys})"
            ));
        }

        let (num_accounts, acc_len_bytes) = decode_compact_u16(&message_bytes[cursor..])?;
        cursor = cursor
            .checked_add(acc_len_bytes)
            .ok_or_else(|| "INVALID_TX: instruction accounts offset overflow".to_string())?;
        let accounts_end = cursor
            .checked_add(num_accounts)
            .ok_or_else(|| "INVALID_TX: instruction accounts length overflow".to_string())?;
        if accounts_end > message_bytes.len() {
            return Err("INVALID_TX: truncated Solana instruction accounts".to_string());
        }
        if header_offset == 0 {
            for &acc_idx in &message_bytes[cursor..accounts_end] {
                if usize::from(acc_idx) >= num_static_keys {
                    return Err(format!(
                        "INVALID_TX: legacy instruction account index ({acc_idx}) >= static keys ({num_static_keys})"
                    ));
                }
            }
        } else {
            for &acc_idx in &message_bytes[cursor..accounts_end] {
                max_v0_acc_idx = Some(max_v0_acc_idx.map_or(acc_idx, |m| m.max(acc_idx)));
            }
        }
        cursor = accounts_end;

        let (data_len, data_len_bytes) = decode_compact_u16(&message_bytes[cursor..])?;
        cursor = cursor
            .checked_add(data_len_bytes)
            .ok_or_else(|| "INVALID_TX: instruction data offset overflow".to_string())?;
        let data_end = cursor
            .checked_add(data_len)
            .ok_or_else(|| "INVALID_TX: instruction data length overflow".to_string())?;
        if data_end > message_bytes.len() {
            return Err("INVALID_TX: truncated Solana instruction data".to_string());
        }
        cursor = data_end;
    }

    if header_offset == 1 {
        let (num_lookups, lookup_len_bytes) = decode_compact_u16(&message_bytes[cursor..])?;
        cursor = cursor
            .checked_add(lookup_len_bytes)
            .ok_or_else(|| "INVALID_TX: lookup count offset overflow".to_string())?;
        let mut total_alt_accounts = 0usize;

        for _ in 0..num_lookups {
            let key_end = cursor
                .checked_add(32)
                .ok_or_else(|| "INVALID_TX: lookup table key offset overflow".to_string())?;
            if key_end > message_bytes.len() {
                return Err(
                    "INVALID_TX: truncated Solana address table lookup key".to_string(),
                );
            }
            cursor = key_end;

            let (writable_len, w_len_bytes) = decode_compact_u16(&message_bytes[cursor..])?;
            cursor = cursor
                .checked_add(w_len_bytes)
                .ok_or_else(|| "INVALID_TX: lookup writable offset overflow".to_string())?;
            let writable_end = cursor
                .checked_add(writable_len)
                .ok_or_else(|| "INVALID_TX: lookup writable length overflow".to_string())?;
            if writable_end > message_bytes.len() {
                return Err(
                    "INVALID_TX: truncated Solana address table lookup writable indexes".to_string(),
                );
            }
            cursor = writable_end;

            let (readonly_len, r_len_bytes) = decode_compact_u16(&message_bytes[cursor..])?;
            cursor = cursor
                .checked_add(r_len_bytes)
                .ok_or_else(|| "INVALID_TX: lookup readonly offset overflow".to_string())?;
            let readonly_end = cursor
                .checked_add(readonly_len)
                .ok_or_else(|| "INVALID_TX: lookup readonly length overflow".to_string())?;
            if readonly_end > message_bytes.len() {
                return Err(
                    "INVALID_TX: truncated Solana address table lookup readonly indexes".to_string(),
                );
            }
            cursor = readonly_end;
            total_alt_accounts = total_alt_accounts
                .checked_add(writable_len)
                .and_then(|n| n.checked_add(readonly_len))
                .ok_or_else(|| "INVALID_TX: lookup account count overflow".to_string())?;
        }

        if let Some(max_idx) = max_v0_acc_idx {
            let total_loaded_accounts = num_static_keys
                .checked_add(total_alt_accounts)
                .ok_or_else(|| "INVALID_TX: total loaded accounts overflow".to_string())?;
            if usize::from(max_idx) >= total_loaded_accounts {
                return Err(format!(
                    "INVALID_TX: v0 instruction account index ({max_idx}) >= loaded accounts ({total_loaded_accounts})"
                ));
            }
        }
    }

    if cursor != message_bytes.len() {
        return Err(format!(
            "INVALID_TX: trailing unparsed message bytes (parsed {cursor} != total {})",
            message_bytes.len()
        ));
    }

    let fee_payer = &message_bytes[first_key_offset..first_key_offset + 32];
    if fee_payer != keypair.pubkey_bytes() {
        return Err(format!(
            "SIGNER_MISMATCH: transaction fee payer {} != keypair {}",
            bs58::encode(fee_payer).into_string(),
            keypair.pubkey_base58()
        ));
    }

    let sig = keypair.sign_message(&message_bytes);
    keypair.verify_strict(&message_bytes, &sig)?;

    raw[sig_len_bytes..sig_len_bytes + 64].copy_from_slice(&sig);
    let signed_tx_base64 = base64::engine::general_purpose::STANDARD.encode(&raw);
    let signature_base58 = bs58::encode(&sig).into_string();

    Ok(SignedSolanaTx {
        signature_base58,
        pubkey_base58: keypair.pubkey_base58(),
        signed_tx_base64,
        raw_tx: raw,
        message_bytes,
    })
}

/// Verifies that a parsed Solana Legacy or v0 message invokes `expected_program_b58`
/// in at least one top-level instruction BEFORE or AFTER signing (anti-blind-signing guard).
pub fn verify_solana_message_invokes_program(
    message_bytes: &[u8],
    expected_program_b58: &str,
) -> Result<(), String> {
    let mut expected_bytes = [0u8; 32];
    let decoded = bs58::decode(expected_program_b58.trim())
        .into_vec()
        .map_err(|e| format!("INVALID_TX: invalid expected Solana program id ({e})"))?;
    if decoded.len() != 32 {
        return Err("INVALID_TX: expected Solana program id must decode to 32 bytes".to_string());
    }
    expected_bytes.copy_from_slice(&decoded);

    if message_bytes.is_empty() {
        return Err("INVALID_TX: empty Solana message".to_string());
    }
    let header_offset = if (message_bytes[0] & 0x80) != 0 {
        if (message_bytes[0] & 0x7f) != 0 {
            return Err("INVALID_TX: unsupported Solana message version".to_string());
        }
        1usize
    } else {
        0usize
    };
    if message_bytes.len() < header_offset + 4 {
        return Err("INVALID_TX: Solana message header too short".to_string());
    }
    let (num_static_keys, keys_len_bytes) = decode_compact_u16(&message_bytes[header_offset + 3..])?;
    let first_key_offset = header_offset + 3 + keys_len_bytes;
    let keys_end = first_key_offset
        .checked_add(num_static_keys.saturating_mul(32))
        .ok_or_else(|| "INVALID_TX: key offset overflow".to_string())?;
    let blockhash_end = keys_end
        .checked_add(32)
        .ok_or_else(|| "INVALID_TX: blockhash offset overflow".to_string())?;
    if message_bytes.len() <= blockhash_end {
        return Err("INVALID_TX: truncated Solana message".to_string());
    }

    let mut cursor = blockhash_end;
    let (num_instructions, ix_count_bytes) = decode_compact_u16(&message_bytes[cursor..])?;
    cursor += ix_count_bytes;
    let mut found_expected = false;

    for _ in 0..num_instructions {
        if cursor >= message_bytes.len() {
            return Err("INVALID_TX: truncated Solana instruction".to_string());
        }
        let program_id_index = usize::from(message_bytes[cursor]);
        cursor += 1;
        if program_id_index >= num_static_keys {
            return Err("INVALID_TX: program_id_index out of bounds".to_string());
        }
        let key_start = first_key_offset + program_id_index * 32;
        let prog_slice = &message_bytes[key_start..key_start + 32];
        if prog_slice == expected_bytes {
            found_expected = true;
        }
        let (num_accounts, acc_len_bytes) = decode_compact_u16(&message_bytes[cursor..])?;
        cursor = cursor
            .checked_add(acc_len_bytes)
            .and_then(|c| c.checked_add(num_accounts))
            .ok_or_else(|| "INVALID_TX: accounts overflow".to_string())?;
        if cursor > message_bytes.len() {
            return Err("INVALID_TX: truncated instruction accounts".to_string());
        }
        let (data_len, data_len_bytes) = decode_compact_u16(&message_bytes[cursor..])?;
        cursor = cursor
            .checked_add(data_len_bytes)
            .and_then(|c| c.checked_add(data_len))
            .ok_or_else(|| "INVALID_TX: data overflow".to_string())?;
        if cursor > message_bytes.len() {
            return Err("INVALID_TX: truncated instruction data".to_string());
        }
    }

    if !found_expected {
        return Err(format!(
            "TARGET_NOT_ALLOWED: Solana transaction does not invoke required program {}",
            expected_program_b58.trim()
        ));
    }
    Ok(())
}

/// Verifies a base64-encoded unsigned/signed Solana transaction invokes `expected_program_b58`
/// BEFORE touching any private key.
pub fn verify_solana_b64_tx_invokes_program(
    tx_b64: &str,
    expected_program_b58: &str,
) -> Result<(), String> {
    let raw = base64::engine::general_purpose::STANDARD
        .decode(tx_b64.trim())
        .map_err(|e| format!("INVALID_TX: invalid base64 swapTransaction ({e})"))?;
    let (sig_count, sig_len_bytes) = decode_compact_u16(&raw)?;
    let sigs_end = sig_len_bytes
        .checked_add(sig_count.saturating_mul(64))
        .ok_or_else(|| "INVALID_TX: signature section overflow".to_string())?;
    if sigs_end >= raw.len() {
        return Err("INVALID_TX: truncated Solana transaction signatures".to_string());
    }
    verify_solana_message_invokes_program(&raw[sigs_end..], expected_program_b58)
}

// ───────────────────────── OPTIONAL JITO BUNDLE CLIENT ─────────────────────────

pub fn submit_jito_bundle(
    transport: &dyn SolanaTransport,
    jito_url: &str,
    allowlist: &SolanaAllowlist,
    signed_txs_base64: &[String],
    tip_account: &str,
) -> Result<String, String> {
    allowlist
        .check_jito_tip(tip_account)
        .map_err(|e| e.to_string())?;
    if signed_txs_base64.is_empty() || signed_txs_base64.len() > 5 {
        return Err("JITO_BUNDLE_ERROR: bundle must contain 1..=5 signed transactions".to_string());
    }
    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "sendBundle",
        "params": [signed_txs_base64, { "encoding": "base64" }]
    });
    let resp = transport.post_json(jito_url.trim(), &body)?;
    if resp.status >= 400 {
        return Err(format!(
            "JITO_BUNDLE_ERROR: HTTP {} ({})",
            resp.status,
            rpc_host_only(jito_url)
        ));
    }
    let parsed: serde_json::Value = serde_json::from_str(&resp.body)
        .map_err(|e| format!("JITO_BUNDLE_ERROR: invalid JSON ({e})"))?;
    if let Some(err_obj) = parsed.get("error") {
        return Err(format!("JITO_BUNDLE_ERROR: {err_obj}"));
    }
    parsed
        .get("result")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "JITO_BUNDLE_ERROR: missing bundle id result".to_string())
}

// ───────────────────────── BLOCKHASH EXPIRY & RECOVERY ─────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SolanaTxOutcome {
    Confirmed {
        slot: u64,
    },
    FailedOnChain {
        err: String,
    },
    Expired {
        last_valid_block_height: u64,
        current_block_height: u64,
    },
    Unknown {
        reason: String,
    },
}

/// Distinguishes `Confirmed`, `FailedOnChain`, `Expired` (`current > lastValidBlockHeight`), and `Unknown`.
pub fn check_solana_tx_outcome<T: SolanaTransport>(
    client: &SolanaChainClient<T>,
    signature: &str,
    last_valid_block_height: u64,
) -> SolanaTxOutcome {
    match client.get_signature_status(signature) {
        Ok(Some(st)) => {
            if let Some(err) = st.err {
                return SolanaTxOutcome::FailedOnChain { err };
            }
            if st.is_confirmed() {
                return SolanaTxOutcome::Confirmed { slot: st.slot };
            }
            SolanaTxOutcome::Unknown {
                reason: format!(
                    "signature {} status {:?} not yet confirmed",
                    signature, st.confirmation_status
                ),
            }
        }
        Ok(None) => match client.get_block_height() {
            Ok(current_height) if current_height > last_valid_block_height => {
                SolanaTxOutcome::Expired {
                    last_valid_block_height,
                    current_block_height: current_height,
                }
            }
            Ok(current_height) => SolanaTxOutcome::Unknown {
                reason: format!(
                    "signature not found at blockHeight {current_height} <= lastValidBlockHeight {last_valid_block_height}"
                ),
            },
            Err(e) => SolanaTxOutcome::Unknown {
                reason: format!("signature not found and getBlockHeight failed: {e}"),
            },
        },
        Err(e) => SolanaTxOutcome::Unknown { reason: e },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_base58_encode_decode_roundtrip() {
        let sample = b"hello solana multi-chain engine";
        let encoded = encode_base58(sample);
        let decoded = decode_base58(&encoded).unwrap();
        assert_eq!(decoded, sample);
    }

    #[test]
    fn test_validate_solana_address() {
        // SOL mint chuẩn 44 ký tự Base58
        let sol_addr = SOL_MINT;
        let res = validate_solana_address(sol_addr);
        assert!(res.is_ok(), "SOL mint phải hợp lệ: {:?}", res);
        let bytes = res.unwrap();
        assert_eq!(bytes.len(), 32);

        // USDT mint chuẩn
        let usdt_addr = USDT_MINT;
        assert!(validate_solana_address(usdt_addr).is_ok());

        // Sai ký tự Base58 (chứa '0', 'O', 'I', 'l')
        assert!(validate_solana_address("00000000000000000000000000000000").is_err());
        // Sai độ dài
        assert!(validate_solana_address("too_short").is_err());
        assert!(validate_solana_address("").is_err());
    }

    #[test]
    fn test_validate_solana_key() {
        // 32-byte keypair seed Base58
        let seed = [42u8; 32];
        let encoded_seed = encode_base58(&seed);
        assert!(validate_solana_key(&encoded_seed).is_ok());

        // 64-byte full keypair Base58
        let keypair = [7u8; 64];
        let encoded_kp = encode_base58(&keypair);
        assert!(validate_solana_key(&encoded_kp).is_ok());

        // Sai định dạng
        assert!(validate_solana_key("").is_err());
        assert!(validate_solana_key("not_a_valid_key").is_err());
    }

    #[test]
    fn test_solana_fee_calculation() {
        // 200,000 CU × 50,000 micro-lamports = 10,000,000,000 / 1,000,000 = 10,000 lamports priority
        // Total = 5,000 base + 10,000 priority = 15,000 lamports
        let fee = calculate_solana_fee_lamports(200_000, 50_000);
        assert_eq!(fee, 15_000);

        // Quy ra USD ở giá SOL = $180.0
        // 15,000 lamports = 0.000015 SOL × $180 = $0.0027
        let usd = solana_fee_usd(fee, 180.0);
        assert!((usd - 0.0027).abs() < 1e-6);
    }

    #[test]
    fn test_simulate_jupiter_quote() {
        let sol_price = 200.0;
        // Bán 1 SOL (1e9 lamports) -> USDT (6 decimals)
        let quote = simulate_jupiter_quote(SOL_MINT, USDT_MINT, 1_000_000_000, sol_price, 50, 50_000);
        assert_eq!(quote.input_mint, SOL_MINT);
        assert_eq!(quote.output_mint, USDT_MINT);
        assert_eq!(quote.in_amount, 1_000_000_000);
        // 1 SOL = $200 trừ 0.25% fee = $199.5 = 199,500,000 micro-USDT
        assert_eq!(quote.out_amount, 199_500_000);
        // Min out với slippage 50 bps (0.5%): 199,500,000 × 0.995 = 198,502,500
        assert_eq!(quote.other_amount_threshold, 198_502_500);
        assert_eq!(quote.fee_lamports, 15_000);
        assert!((quote.fee_usd - (15_000.0 / 1e9 * 200.0)).abs() < 1e-6);
        // NaN/∞/vượt MAX không được bão hoà thành u64::MAX.
        for bad in [f64::NAN, f64::INFINITY, -1.0, 1e300] {
            assert_eq!(safe_floor_u64(bad), 0);
        }
        let bad_quote = simulate_jupiter_quote(SOL_MINT, USDT_MINT, 1_000_000_000, f64::NAN, 50, 50_000);
        assert_eq!(bad_quote.out_amount, 0);
    }

    fn test_solana_allowlist() -> SolanaAllowlist {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../config/allowlist.solana.json");
        crate::chain::allowlist::load_solana_allowlist_file(&path).unwrap()
    }

    fn spawn_mock_http_server(
        responses: Vec<(&'static str, String)>,
    ) -> (String, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            for (status_line, body) in responses {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0u8; 4096];
                    let _ = stream.read(&mut buf);
                    let reply = format!(
                        "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(reply.as_bytes());
                    let _ = stream.flush();
                }
            }
        });
        (format!("http://{addr}"), handle)
    }

    fn build_unsigned_tx_b64(versioned_v0: bool, fee_payer: [u8; 32]) -> String {
        let mut msg = Vec::new();
        if versioned_v0 {
            msg.push(0x80);
        }
        msg.extend_from_slice(&[1, 0, 1]); // header: 1 req sig, 0 ro signed, 1 ro unsigned
        msg.extend_from_slice(&encode_compact_u16(2)); // 2 static keys
        msg.extend_from_slice(&fee_payer);
        msg.extend_from_slice(&[9u8; 32]); // program id
        msg.extend_from_slice(&[7u8; 32]); // recent blockhash
        msg.extend_from_slice(&encode_compact_u16(1)); // 1 instruction
        msg.push(1); // program_id_index = 1
        msg.extend_from_slice(&encode_compact_u16(1)); // 1 account
        msg.push(0); // fee_payer account index
        msg.extend_from_slice(&encode_compact_u16(4)); // 4-byte instruction data
        msg.extend_from_slice(&[1, 2, 3, 4]);
        if versioned_v0 {
            msg.extend_from_slice(&encode_compact_u16(0)); // 0 address table lookups
        }
        let mut wire = Vec::new();
        wire.extend_from_slice(&encode_compact_u16(1));
        wire.extend_from_slice(&[0u8; 64]);
        wire.extend_from_slice(&msg);
        base64::engine::general_purpose::STANDARD.encode(wire)
    }

    #[test]
    fn solana_keypair_derivation_debug_redaction_and_wallet_match() {
        let seed = [42u8; 32];
        let b58_seed = bs58::encode(&seed).into_string();
        let kp = SolanaKeypair::from_str_secret(&b58_seed).unwrap();
        let expected_pub = kp.pubkey_base58();
        assert!(kp.assert_matches_wallet(&expected_pub).is_ok());
        assert_eq!(
            kp.assert_matches_wallet(SOL_MINT).unwrap_err().code,
            "SIGNER_MISMATCH"
        );
        let dbg = format!("{kp:?}");
        assert!(dbg.contains(&expected_pub));
        assert!(!dbg.contains(&b58_seed));

        // 64-byte keypair verification (valid suffix vs corrupted suffix)
        let mut kp64 = Vec::with_capacity(64);
        kp64.extend_from_slice(&seed);
        kp64.extend_from_slice(&kp.pubkey_bytes());
        assert!(SolanaKeypair::from_str_secret(&bs58::encode(&kp64).into_string()).is_ok());
        kp64[63] ^= 0xff;
        assert_eq!(
            SolanaKeypair::from_str_secret(&bs58::encode(&kp64).into_string())
                .unwrap_err()
                .code,
            "BAD_PRIVATE_KEY"
        );
    }

    #[test]
    fn versioned_transaction_legacy_and_v0_ed25519_signing() {
        let kp = SolanaKeypair::from_str_secret(&bs58::encode([17u8; 32]).into_string()).unwrap();

        for is_v0 in [false, true] {
            let unsigned = build_unsigned_tx_b64(is_v0, kp.pubkey_bytes());
            let signed = sign_solana_versioned_transaction(&unsigned, &kp).unwrap();
            let sig_bytes: [u8; 64] = bs58::decode(&signed.signature_base58)
                .into_vec()
                .unwrap()
                .try_into()
                .unwrap();
            assert!(kp.verify_strict(&signed.message_bytes, &sig_bytes).is_ok());
            assert_eq!(&signed.raw_tx[1..65], &sig_bytes);
        }

        // Mismatched fee payer -> SIGNER_MISMATCH
        let wrong = build_unsigned_tx_b64(true, [0x99u8; 32]);
        let err = sign_solana_versioned_transaction(&wrong, &kp).unwrap_err();
        assert!(err.contains("SIGNER_MISMATCH"), "{err}");
    }

    #[test]
    fn solana_chain_client_failover_redacts_secret_urls() {
        let (bad_url, h1) = spawn_mock_http_server(vec![(
            "429 Too Many Requests",
            r#"{"error":"rate limit"}"#.to_string(),
        )]);
        let (good_url, h2) = spawn_mock_http_server(vec![
            (
                "200 OK",
                r#"{"jsonrpc":"2.0","id":1,"result":{"value":{"blockhash":"11111111111111111111111111111111","lastValidBlockHeight":500}}}"#.to_string(),
            ),
            (
                "200 OK",
                r#"{"jsonrpc":"2.0","id":1,"result":520}"#.to_string(),
            ),
        ]);

        let endpoints = vec![
            SolanaRpcEndpoint {
                label: "primary".to_string(),
                url: format!("{bad_url}/?api-key=SUPERSECRET"),
            },
            SolanaRpcEndpoint {
                label: "fallback1".to_string(),
                url: format!("{good_url}/?api-key=OTHERSECRET"),
            },
        ];
        let client = SolanaChainClient::new_http(endpoints).unwrap();
        let bh = client.get_latest_blockhash().unwrap();
        assert_eq!(bh.last_valid_block_height, 500);
        assert_eq!(client.get_block_height().unwrap(), 520);

        let tel = client.telemetry();
        assert_eq!(tel.active_endpoint, "fallback1");
        let tel_json = serde_json::to_string(&tel).unwrap();
        assert!(!tel_json.contains("SUPERSECRET"));
        assert!(!tel_json.contains("OTHERSECRET"));

        h1.join().unwrap();
        h2.join().unwrap();
    }

    #[test]
    fn jupiter_v6_and_jito_bundle_and_expiry_outcomes() {
        let allowlist = test_solana_allowlist();
        let kp = SolanaKeypair::from_str_secret(&bs58::encode([21u8; 32]).into_string()).unwrap();
        let unsigned = build_unsigned_tx_b64(true, kp.pubkey_bytes());

        let quote_body = serde_json::json!({
            "inputMint": SOL_MINT,
            "inAmount": "1000000000",
            "outputMint": USDT_MINT,
            "outAmount": "180000000",
            "otherAmountThreshold": "179100000",
            "swapMode": "ExactIn",
            "slippageBps": 50,
            "priceImpactPct": "0.02"
        })
        .to_string();
        let swap_body = serde_json::json!({
            "swapTransaction": unsigned,
            "lastValidBlockHeight": 1000
        })
        .to_string();
        let jito_body = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": "bundle-id-abc"
        })
        .to_string();

        let (jup_url, hj) = spawn_mock_http_server(vec![
            ("200 OK", quote_body),
            ("200 OK", swap_body),
            ("200 OK", jito_body),
        ]);
        let transport = HttpSolanaTransport::new().unwrap();

        // Non-tradable USDC must be rejected before HTTP.
        let non_tradable = fetch_jupiter_quote(
            &transport,
            &jup_url,
            &allowlist,
            USDC_MINT,
            USDT_MINT,
            1_000_000,
            50,
            100,
        )
        .unwrap_err();
        assert!(non_tradable.contains("ASSET_NOT_TRADABLE"), "{non_tradable}");

        let quote = fetch_jupiter_quote(
            &transport,
            &jup_url,
            &allowlist,
            SOL_MINT,
            USDT_MINT,
            1_000_000_000,
            50,
            100,
        )
        .unwrap();
        assert_eq!(quote.other_amount_threshold, 179_100_000);

        let swap = fetch_jupiter_swap_tx(
            &transport,
            &jup_url,
            &quote,
            &kp.pubkey_base58(),
            Some(50_000),
            None,
            false,
        )
        .unwrap();
        assert_eq!(swap.last_valid_block_height, 1000);

        let signed = sign_solana_versioned_transaction(&swap.swap_transaction, &kp).unwrap();

        // Jito tip not in allowlist -> TARGET_NOT_ALLOWED
        let bad_tip = submit_jito_bundle(
            &transport,
            &jup_url,
            &allowlist,
            std::slice::from_ref(&signed.signed_tx_base64),
            "11111111111111111111111111111111",
        )
        .unwrap_err();
        assert!(bad_tip.contains("TARGET_NOT_ALLOWED"), "{bad_tip}");

        let bundle_id = submit_jito_bundle(
            &transport,
            &jup_url,
            &allowlist,
            std::slice::from_ref(&signed.signed_tx_base64),
            &allowlist.jito_tips[0],
        )
        .unwrap();
        assert_eq!(bundle_id, "bundle-id-abc");
        hj.join().unwrap();

        // Check blockhash expiry outcomes: Expired (> lastValid) vs Unknown (<= lastValid) vs Confirmed
        let (rpc_url, hr) = spawn_mock_http_server(vec![
            ("200 OK", r#"{"jsonrpc":"2.0","id":1,"result":{"value":[null]}}"#.to_string()),
            ("200 OK", r#"{"jsonrpc":"2.0","id":1,"result":1001}"#.to_string()),
            ("200 OK", r#"{"jsonrpc":"2.0","id":1,"result":{"value":[null]}}"#.to_string()),
            ("200 OK", r#"{"jsonrpc":"2.0","id":1,"result":1000}"#.to_string()),
            ("200 OK", r#"{"jsonrpc":"2.0","id":1,"result":{"value":[{"slot":777,"confirmations":null,"confirmationStatus":"confirmed","err":null}]}}"#.to_string()),
            ("200 OK", r#"{"jsonrpc":"2.0","id":1,"result":"sig-once"}"#.to_string()),
        ]);
        let client = SolanaChainClient::new_http(vec![SolanaRpcEndpoint {
            label: "mock".to_string(),
            url: rpc_url,
        }])
        .unwrap();

        assert_eq!(
            check_solana_tx_outcome(&client, &signed.signature_base58, 1000),
            SolanaTxOutcome::Expired {
                last_valid_block_height: 1000,
                current_block_height: 1001,
            }
        );
        assert!(matches!(
            check_solana_tx_outcome(&client, &signed.signature_base58, 1000),
            SolanaTxOutcome::Unknown { .. }
        ));
        assert_eq!(
            check_solana_tx_outcome(&client, &signed.signature_base58, 1000),
            SolanaTxOutcome::Confirmed { slot: 777 }
        );

        let mut attempt = SolanaBroadcastAttempt::new();
        assert_eq!(
            client
                .send_transaction(&mut attempt, &signed.signed_tx_base64)
                .unwrap(),
            "sig-once"
        );
        assert!(client
            .send_transaction(&mut attempt, &signed.signed_tx_base64)
            .unwrap_err()
            .contains("BROADCAST_ALREADY_ATTEMPTED"));
        hr.join().unwrap();
    }

    #[test]
    fn versioned_transaction_rejects_truncated_static_keys_and_invalid_headers() {
        let kp = SolanaKeypair::from_str_secret(&bs58::encode([33u8; 32]).into_string()).unwrap();

        // Claims num_static_keys = 5, but provides only 1 key (32 bytes) and no blockhash/instructions.
        let mut msg_trunc = vec![0x80, 1, 0, 1];
        msg_trunc.extend_from_slice(&encode_compact_u16(5));
        msg_trunc.extend_from_slice(&kp.pubkey_bytes());
        let mut wire_trunc = vec![1];
        wire_trunc.extend_from_slice(&[0u8; 64]);
        wire_trunc.extend_from_slice(&msg_trunc);
        let b64_trunc = base64::engine::general_purpose::STANDARD.encode(wire_trunc);
        let err = sign_solana_versioned_transaction(&b64_trunc, &kp).unwrap_err();
        assert!(err.starts_with("INVALID_TX:"), "{err}");

        // Valid 5-key message missing only the final instruction-count byte (1 byte short of min_msg_len).
        let mut msg_no_ix = vec![0x80, 1, 0, 1];
        msg_no_ix.extend_from_slice(&encode_compact_u16(5));
        msg_no_ix.extend_from_slice(&kp.pubkey_bytes());
        msg_no_ix.extend_from_slice(&[2u8; 4 * 32]);
        msg_no_ix.extend_from_slice(&[7u8; 32]); // recent blockhash, but missing instruction count byte
        let mut wire_no_ix = vec![1];
        wire_no_ix.extend_from_slice(&[0u8; 64]);
        wire_no_ix.extend_from_slice(&msg_no_ix);
        let b64_no_ix = base64::engine::general_purpose::STANDARD.encode(wire_no_ix);
        let err_no_ix = sign_solana_versioned_transaction(&b64_no_ix, &kp).unwrap_err();
        assert!(err_no_ix.starts_with("INVALID_TX:"), "{err_no_ix}");

        // Invalid header: num_ro_signed (2) > num_required_sigs (1).
        let mut msg_bad_ro = vec![0x80, 1, 2, 0];
        msg_bad_ro.extend_from_slice(&encode_compact_u16(2));
        msg_bad_ro.extend_from_slice(&kp.pubkey_bytes());
        msg_bad_ro.extend_from_slice(&[9u8; 32]);
        msg_bad_ro.extend_from_slice(&[7u8; 32]);
        msg_bad_ro.push(0);
        let mut wire_bad_ro = vec![1];
        wire_bad_ro.extend_from_slice(&[0u8; 64]);
        wire_bad_ro.extend_from_slice(&msg_bad_ro);
        let b64_bad_ro = base64::engine::general_purpose::STANDARD.encode(wire_bad_ro);
        let err_bad_ro = sign_solana_versioned_transaction(&b64_bad_ro, &kp).unwrap_err();
        assert!(err_bad_ro.starts_with("INVALID_TX:"), "{err_bad_ro}");

        // Invalid header: num_ro_signed (1) == num_required_sigs (1) (fee payer cannot be readonly).
        let mut msg_ro_fp = vec![0x80, 1, 1, 0];
        msg_ro_fp.extend_from_slice(&encode_compact_u16(2));
        msg_ro_fp.extend_from_slice(&kp.pubkey_bytes());
        msg_ro_fp.extend_from_slice(&[9u8; 32]);
        msg_ro_fp.extend_from_slice(&[7u8; 32]);
        msg_ro_fp.push(0);
        msg_ro_fp.push(0);
        let mut wire_ro_fp = vec![1];
        wire_ro_fp.extend_from_slice(&[0u8; 64]);
        wire_ro_fp.extend_from_slice(&msg_ro_fp);
        let b64_ro_fp = base64::engine::general_purpose::STANDARD.encode(wire_ro_fp);
        let err_ro_fp = sign_solana_versioned_transaction(&b64_ro_fp, &kp).unwrap_err();
        assert!(err_ro_fp.starts_with("INVALID_TX:"), "{err_ro_fp}");

        // Invalid header: num_required_sigs (1) + num_ro_unsigned (2) > num_static_keys (2).
        let mut msg_bad_un = vec![0x80, 1, 0, 2];
        msg_bad_un.extend_from_slice(&encode_compact_u16(2));
        msg_bad_un.extend_from_slice(&kp.pubkey_bytes());
        msg_bad_un.extend_from_slice(&[9u8; 32]);
        msg_bad_un.extend_from_slice(&[7u8; 32]);
        msg_bad_un.push(0);
        msg_bad_un.push(0);
        let mut wire_bad_un = vec![1];
        wire_bad_un.extend_from_slice(&[0u8; 64]);
        wire_bad_un.extend_from_slice(&msg_bad_un);
        let b64_bad_un = base64::engine::general_purpose::STANDARD.encode(wire_bad_un);
        let err_bad_un = sign_solana_versioned_transaction(&b64_bad_un, &kp).unwrap_err();
        assert!(err_bad_un.starts_with("INVALID_TX:"), "{err_bad_un}");
    }

    fn encode_unsigned_wire(msg: &[u8]) -> String {
        let mut wire = Vec::with_capacity(1 + 64 + msg.len());
        wire.push(1);
        wire.extend_from_slice(&[0u8; 64]);
        wire.extend_from_slice(msg);
        base64::engine::general_purpose::STANDARD.encode(wire)
    }

    #[test]
    fn versioned_transaction_validates_wire_tail_instructions_and_v0_lookups() {
        let kp = SolanaKeypair::from_str_secret(&bs58::encode([37u8; 32]).into_string()).unwrap();

        let mut base_v0 = vec![0x80, 1, 0, 1];
        base_v0.extend_from_slice(&encode_compact_u16(2));
        base_v0.extend_from_slice(&kp.pubkey_bytes());
        base_v0.extend_from_slice(&[9u8; 32]); // static program key
        base_v0.extend_from_slice(&[7u8; 32]); // recent blockhash

        let mut base_legacy = vec![1, 0, 1];
        base_legacy.extend_from_slice(&encode_compact_u16(2));
        base_legacy.extend_from_slice(&kp.pubkey_bytes());
        base_legacy.extend_from_slice(&[9u8; 32]);
        base_legacy.extend_from_slice(&[7u8; 32]);

        // 1. v0 (0x80) with num_instructions = 0 and missing address_table_lookups byte -> INVALID_TX
        let mut v0_no_alt = base_v0.clone();
        v0_no_alt.push(0);
        let err = sign_solana_versioned_transaction(&encode_unsigned_wire(&v0_no_alt), &kp).unwrap_err();
        assert!(err.starts_with("INVALID_TX:"), "v0_no_alt: {err}");

        // 2. Legacy and v0 with num_instructions = 5 and truncated instruction bytes -> INVALID_TX
        for (label, mut msg) in [("legacy_trunc_ix", base_legacy.clone()), ("v0_trunc_ix", base_v0.clone())] {
            msg.push(5);
            let err = sign_solana_versioned_transaction(&encode_unsigned_wire(&msg), &kp).unwrap_err();
            assert!(err.starts_with("INVALID_TX:"), "{label}: {err}");
        }

        // 3. v0 with num_lookups = 1 and truncated 5-byte lookup table pubkey / writable / readonly vectors -> INVALID_TX
        let mut v0_trunc_alt_key = base_v0.clone();
        v0_trunc_alt_key.push(0); // 0 instructions
        v0_trunc_alt_key.push(1); // 1 lookup
        v0_trunc_alt_key.extend_from_slice(&[0xaa; 5]); // truncated 5-byte pubkey
        let err = sign_solana_versioned_transaction(&encode_unsigned_wire(&v0_trunc_alt_key), &kp).unwrap_err();
        assert!(err.starts_with("INVALID_TX:"), "v0_trunc_alt_key: {err}");

        let mut v0_trunc_alt_w = base_v0.clone();
        v0_trunc_alt_w.push(0);
        v0_trunc_alt_w.push(1);
        v0_trunc_alt_w.extend_from_slice(&[0xaa; 32]); // full key
        v0_trunc_alt_w.push(3); // claims 3 writable indexes, provides 1
        v0_trunc_alt_w.push(0);
        let err = sign_solana_versioned_transaction(&encode_unsigned_wire(&v0_trunc_alt_w), &kp).unwrap_err();
        assert!(err.starts_with("INVALID_TX:"), "v0_trunc_alt_w: {err}");

        let mut v0_trunc_alt_r = base_v0.clone();
        v0_trunc_alt_r.push(0);
        v0_trunc_alt_r.push(1);
        v0_trunc_alt_r.extend_from_slice(&[0xaa; 32]);
        v0_trunc_alt_r.push(1);
        v0_trunc_alt_r.push(0); // writable ok
        v0_trunc_alt_r.push(2); // claims 2 readonly indexes, provides 0
        let err = sign_solana_versioned_transaction(&encode_unsigned_wire(&v0_trunc_alt_r), &kp).unwrap_err();
        assert!(err.starts_with("INVALID_TX:"), "v0_trunc_alt_r: {err}");

        // 4. Truncated compact_u16 (0x80) at instruction count offset -> INVALID_TX
        let mut v0_bad_ix_cu16 = base_v0.clone();
        v0_bad_ix_cu16.push(0x80);
        let err = sign_solana_versioned_transaction(&encode_unsigned_wire(&v0_bad_ix_cu16), &kp).unwrap_err();
        assert!(err.starts_with("INVALID_TX:"), "v0_bad_ix_cu16: {err}");

        // 5. Out-of-bounds program_id_index (both) & legacy out-of-bounds account index -> INVALID_TX
        let mut v0_bad_prog = base_v0.clone();
        v0_bad_prog.extend_from_slice(&[1, 2, 0, 0, 0]); // program_id_index = 2 >= 2 static keys
        let err = sign_solana_versioned_transaction(&encode_unsigned_wire(&v0_bad_prog), &kp).unwrap_err();
        assert!(err.starts_with("INVALID_TX:"), "v0_bad_prog: {err}");

        let mut legacy_bad_acc = base_legacy.clone();
        legacy_bad_acc.extend_from_slice(&[1, 1, 1, 2, 0]); // account index 2 >= 2 static keys
        let err = sign_solana_versioned_transaction(&encode_unsigned_wire(&legacy_bad_acc), &kp).unwrap_err();
        assert!(err.starts_with("INVALID_TX:"), "legacy_bad_acc: {err}");

        // 6. Unparsed trailing garbage bytes after instructions (legacy) or lookup tables (v0) -> INVALID_TX
        let mut legacy_trailing = base_legacy;
        legacy_trailing.extend_from_slice(&[1, 1, 1, 0, 2, 0xca, 0xfe]);
        legacy_trailing.push(0xde); // trailing byte
        let err = sign_solana_versioned_transaction(&encode_unsigned_wire(&legacy_trailing), &kp).unwrap_err();
        assert!(err.starts_with("INVALID_TX:"), "legacy_trailing: {err}");

        let mut v0_trailing = base_v0.clone();
        v0_trailing.extend_from_slice(&[1, 1, 1, 0, 2, 0xca, 0xfe, 0]);
        v0_trailing.extend_from_slice(&[0xde, 0xad]); // trailing bytes after 0 lookups
        let err = sign_solana_versioned_transaction(&encode_unsigned_wire(&v0_trailing), &kp).unwrap_err();
        assert!(err.starts_with("INVALID_TX:"), "v0_trailing: {err}");

        // 7. Valid v0 message WITH real instruction (referencing ALT account index 2 & 3) + real ALT -> signs & verifies
        let mut v0_valid_alt = base_v0;
        v0_valid_alt.push(1); // 1 instruction
        v0_valid_alt.push(1); // program_id_index = 1 (static)
        v0_valid_alt.extend_from_slice(&encode_compact_u16(3)); // 3 account indexes
        v0_valid_alt.extend_from_slice(&[0, 2, 3]); // fee_payer (0) + writable ALT (2) + readonly ALT (3)
        v0_valid_alt.extend_from_slice(&encode_compact_u16(3)); // 3-byte instruction data
        v0_valid_alt.extend_from_slice(&[0xaa, 0xbb, 0xcc]);
        v0_valid_alt.push(1); // 1 address table lookup
        v0_valid_alt.extend_from_slice(&[0x55u8; 32]); // ALT table account key
        v0_valid_alt.extend_from_slice(&encode_compact_u16(1)); // 1 writable index
        v0_valid_alt.push(7);
        v0_valid_alt.extend_from_slice(&encode_compact_u16(1)); // 1 readonly index
        v0_valid_alt.push(12);

        let signed = sign_solana_versioned_transaction(&encode_unsigned_wire(&v0_valid_alt), &kp).unwrap();
        let sig_bytes: [u8; 64] = bs58::decode(&signed.signature_base58)
            .into_vec()
            .unwrap()
            .try_into()
            .unwrap();
        assert!(kp.verify_strict(&signed.message_bytes, &sig_bytes).is_ok());
    }

    #[test]
    fn decode_compact_u16_and_signer_reject_overlong_and_v0_oob_accounts() {
        // All 5 non-canonical overlong compact-u16 encodings MUST fail with INVALID_TX:
        for (label, bytes) in [
            ("cu16_2byte_0", &[0x80u8, 0x00][..]),
            ("cu16_2byte_1", &[0x81u8, 0x00][..]),
            ("cu16_3byte_0", &[0x80u8, 0x80, 0x00][..]),
            ("cu16_3byte_127", &[0xffu8, 0x80, 0x00][..]),
            ("cu16_3byte_128", &[0x80u8, 0x81, 0x00][..]),
        ] {
            let err = decode_compact_u16(bytes).unwrap_err();
            assert!(err.starts_with("INVALID_TX:"), "{label}: {err}");
        }

        // Canonical boundary values remain accepted.
        assert_eq!(decode_compact_u16(&[0x00]).unwrap(), (0, 1));
        assert_eq!(decode_compact_u16(&[0x7f]).unwrap(), (127, 1));
        assert_eq!(decode_compact_u16(&[0x80, 0x01]).unwrap(), (128, 2));
        assert_eq!(decode_compact_u16(&[0xff, 0x7f]).unwrap(), (16383, 2));
        assert_eq!(decode_compact_u16(&[0x80, 0x80, 0x01]).unwrap(), (16384, 3));
        assert_eq!(decode_compact_u16(&[0xff, 0xff, 0x03]).unwrap(), (65535, 3));
        assert!(decode_compact_u16(&[0x80, 0x80, 0x04])
            .unwrap_err()
            .starts_with("INVALID_TX:"));

        let kp = SolanaKeypair::from_str_secret(&bs58::encode([41u8; 32]).into_string()).unwrap();

        let mut valid_v0_msg = vec![0x80, 1, 0, 1];
        valid_v0_msg.extend_from_slice(&encode_compact_u16(2));
        valid_v0_msg.extend_from_slice(&kp.pubkey_bytes());
        valid_v0_msg.extend_from_slice(&[9u8; 32]);
        valid_v0_msg.extend_from_slice(&[7u8; 32]);
        valid_v0_msg.extend_from_slice(&[1, 1, 1, 0, 0]); // 1 ix using account 0

        // Overlong num_sigs ([0x81, 0x00]) -> INVALID_TX:
        let mut wire_overlong_sigs = vec![0x81, 0x00];
        wire_overlong_sigs.extend_from_slice(&[0u8; 64]);
        wire_overlong_sigs.extend_from_slice(&valid_v0_msg);
        wire_overlong_sigs.push(0); // 0 lookups
        let b64_overlong_sigs = base64::engine::general_purpose::STANDARD.encode(wire_overlong_sigs);
        let err_sigs = sign_solana_versioned_transaction(&b64_overlong_sigs, &kp).unwrap_err();
        assert!(err_sigs.starts_with("INVALID_TX:"), "overlong num_sigs: {err_sigs}");

        // Overlong num_lookups ([0x80, 0x00]) -> INVALID_TX:
        let mut msg_overlong_lookups = valid_v0_msg.clone();
        msg_overlong_lookups.extend_from_slice(&[0x80, 0x00]);
        let err_lookups =
            sign_solana_versioned_transaction(&encode_unsigned_wire(&msg_overlong_lookups), &kp)
                .unwrap_err();
        assert!(
            err_lookups.starts_with("INVALID_TX:"),
            "overlong num_lookups: {err_lookups}"
        );

        // v0 instruction account index 255 with 0 ALTs (2 static keys total) -> INVALID_TX:
        let mut msg_v0_oob = vec![0x80, 1, 0, 1];
        msg_v0_oob.extend_from_slice(&encode_compact_u16(2));
        msg_v0_oob.extend_from_slice(&kp.pubkey_bytes());
        msg_v0_oob.extend_from_slice(&[9u8; 32]);
        msg_v0_oob.extend_from_slice(&[7u8; 32]);
        msg_v0_oob.extend_from_slice(&[1, 1, 1, 255, 0, 0]); // 1 ix with account index 255, 0 lookups
        let err_oob =
            sign_solana_versioned_transaction(&encode_unsigned_wire(&msg_v0_oob), &kp).unwrap_err();
        assert!(err_oob.starts_with("INVALID_TX:"), "v0_oob_account_index: {err_oob}");
    }

    #[test]
    fn fetch_jupiter_quote_rejects_mismatched_mints_or_in_amount() {
        let allowlist = test_solana_allowlist();
        let bad_input_mint = serde_json::json!({
            "inputMint": USDC_MINT,
            "inAmount": "1000000000",
            "outputMint": USDT_MINT,
            "outAmount": "180000000",
            "otherAmountThreshold": "179100000"
        })
        .to_string();
        let bad_output_mint = serde_json::json!({
            "inputMint": SOL_MINT,
            "inAmount": "1000000000",
            "outputMint": USDC_MINT,
            "outAmount": "180000000",
            "otherAmountThreshold": "179100000"
        })
        .to_string();
        let bad_in_amount = serde_json::json!({
            "inputMint": SOL_MINT,
            "inAmount": "1",
            "outputMint": USDT_MINT,
            "outAmount": "180000000",
            "otherAmountThreshold": "179100000"
        })
        .to_string();
        let missing_in_amount = serde_json::json!({
            "inputMint": SOL_MINT,
            "outputMint": USDT_MINT,
            "outAmount": "180000000",
            "otherAmountThreshold": "179100000"
        })
        .to_string();

        let (jup_url, hj) = spawn_mock_http_server(vec![
            ("200 OK", bad_input_mint),
            ("200 OK", bad_output_mint),
            ("200 OK", bad_in_amount),
            ("200 OK", missing_in_amount),
        ]);
        let transport = HttpSolanaTransport::new().unwrap();

        for label in [
            "bad_input_mint",
            "bad_output_mint",
            "bad_in_amount",
            "missing_in_amount",
        ] {
            let err = fetch_jupiter_quote(
                &transport,
                &jup_url,
                &allowlist,
                SOL_MINT,
                USDT_MINT,
                1_000_000_000,
                50,
                100,
            )
            .unwrap_err();
            assert!(
                err.starts_with("JUPITER_QUOTE_ERROR:"),
                "{label} returned unexpected error: {err}"
            );
        }
        hj.join().unwrap();
    }

    #[test]
    fn resolve_solana_rpc_falls_back_to_generic_rpc_when_network_solana() {
        // SOLANA_RPC_PRIMARY/FALLBACK_1/FALLBACK_2 được ưu tiên tuyệt đối.
        let mut env = BTreeMap::new();
        env.insert("NETWORK".into(), "Solana".into());
        env.insert("SOLANA_RPC_PRIMARY".into(), "https://sol-primary.example".into());
        env.insert("SOLANA_RPC_FALLBACK_1".into(), "https://sol-fb1.example".into());
        env.insert("SOLANA_RPC_FALLBACK_2".into(), "https://sol-fb2.example".into());
        env.insert("RPC_URL_PRIMARY".into(), "https://legacy-rpc.example".into());
        env.insert("RPC_URL_FALLBACK".into(), "https://legacy-fb.example".into());
        let eps = resolve_solana_rpc_endpoints(&env);
        assert_eq!(eps.len(), 3);
        assert_eq!(eps[0].label, "primary");
        assert_eq!(eps[0].url, "https://sol-primary.example");
        assert_eq!(eps[2].label, "fallback2");

        // SOLANA_RPC_* rỗng + network Solana ⇒ fallback RPC_URL_PRIMARY/RPC_URL_FALLBACK.
        let mut fallback_env = BTreeMap::new();
        fallback_env.insert("NETWORK".into(), "solana".into());
        fallback_env.insert("SOLANA_RPC_PRIMARY".into(), "   ".into());
        fallback_env.insert("RPC_URL_PRIMARY".into(), "https://legacy-rpc.example".into());
        fallback_env.insert("RPC_URL_FALLBACK".into(), "https://legacy-fb.example".into());
        let eps = resolve_solana_rpc_endpoints(&fallback_env);
        assert_eq!(eps.len(), 2);
        assert_eq!(eps[0].label, "primary");
        assert_eq!(eps[0].url, "https://legacy-rpc.example");
        assert_eq!(eps[1].label, "fallback1");
        assert_eq!(eps[1].url, "https://legacy-fb.example");

        // CHAIN_ID=101 (chain id Solana, khớp Network::parse) cũng phải fallback RPC_URL_*.
        let mut chain_id_env = BTreeMap::new();
        chain_id_env.insert("CHAIN_ID".into(), "101".into());
        chain_id_env.insert("RPC_URL_PRIMARY".into(), "https://legacy-101.example".into());
        let eps = resolve_solana_rpc_endpoints(&chain_id_env);
        assert_eq!(eps.len(), 1);
        assert_eq!(eps[0].url, "https://legacy-101.example");

        // Network không phải Solana ⇒ KHÔNG lấy nhầm RPC_URL_* của Arbitrum.
        let mut arb_env = BTreeMap::new();
        arb_env.insert("NETWORK".into(), "arbitrum".into());
        arb_env.insert("RPC_URL_PRIMARY".into(), "https://arb-rpc.example".into());
        assert!(resolve_solana_rpc_endpoints(&arb_env).is_empty());
    }

    #[test]
    fn jupiter_swap_tx_keeps_wsol_in_spl_ata_for_buy_and_sell() {
        struct CapturingTransport {
            bodies: Mutex<Vec<serde_json::Value>>,
        }
        impl SolanaTransport for CapturingTransport {
            fn get_json(&self, url: &str) -> Result<SolanaHttpResponse, String> {
                let query = |key: &str| -> Option<String> {
                    url.split_once('?')?
                        .1
                        .split('&')
                        .find_map(|kv| kv.strip_prefix(&format!("{key}=")))
                        .map(str::to_string)
                };
                let input = query("inputMint").ok_or("missing inputMint")?;
                let output = query("outputMint").ok_or("missing outputMint")?;
                let amount = query("amount").ok_or("missing amount")?;
                let out_amount = if input == SOL_MINT {
                    (amount.parse::<u64>().unwrap_or(0) / 1_000_000_000) * 200_000_000
                } else {
                    (amount.parse::<u64>().unwrap_or(0) / 1_000_000) * 5_000_000
                };
                Ok(SolanaHttpResponse {
                    status: 200,
                    body: serde_json::json!({
                        "inputMint": input,
                        "outputMint": output,
                        "inAmount": amount,
                        "outAmount": out_amount.max(1).to_string(),
                        "otherAmountThreshold": out_amount.max(1).to_string(),
                        "slippageBps": 50,
                        "priceImpactPct": "0.0001"
                    })
                    .to_string(),
                })
            }

            fn post_json(
                &self,
                _url: &str,
                body: &serde_json::Value,
            ) -> Result<SolanaHttpResponse, String> {
                self.bodies.lock().unwrap().push(body.clone());
                Ok(SolanaHttpResponse {
                    status: 200,
                    body: serde_json::json!({
                        "swapTransaction": encode_base58(&[7u8; 8]),
                        "lastValidBlockHeight": 1000
                    })
                    .to_string(),
                })
            }
        }

        let allowlist = test_solana_allowlist();
        let transport = CapturingTransport {
            bodies: Mutex::new(Vec::new()),
        };
        let kp = SolanaKeypair::from_str_secret(&bs58::encode([23u8; 32]).into_string()).unwrap();

        // BUY SOL-USDT: USDT -> WSOL (giữ WSOL ở ATA).
        let buy_quote = fetch_jupiter_quote(
            &transport,
            "https://mock-jup.local",
            &allowlist,
            USDT_MINT,
            SOL_MINT,
            100_000_000,
            50,
            100,
        )
        .unwrap();
        fetch_jupiter_swap_tx(
            &transport,
            "https://mock-jup.local",
            &buy_quote,
            &kp.pubkey_base58(),
            Some(50_000),
            None,
            false,
        )
        .unwrap();

        // SELL SOL-USDT từ WSOL ATA: false; SELL legacy native SOL: true (test ở tầng execution).
        let sell_quote = fetch_jupiter_quote(
            &transport,
            "https://mock-jup.local",
            &allowlist,
            SOL_MINT,
            USDT_MINT,
            1_000_000_000,
            50,
            100,
        )
        .unwrap();
        fetch_jupiter_swap_tx(
            &transport,
            "https://mock-jup.local",
            &sell_quote,
            &kp.pubkey_base58(),
            Some(50_000),
            None,
            false,
        )
        .unwrap();

        let bodies = transport.bodies.lock().unwrap();
        assert_eq!(bodies.len(), 2, "phải gọi /v6/swap cho cả BUY và SELL");
        for body in bodies.iter() {
            assert_eq!(
                body.get("wrapAndUnwrapSol"),
                Some(&serde_json::json!(false)),
                "BUY/SELL WSOL ATA phải giữ wrapAndUnwrapSol:false"
            );
        }
    }

    #[test]
    fn solana_status_fails_closed_on_missing_fields_and_verifies_jupiter_program_id() {
        let malformed = SolanaSignatureStatus {
            slot: 1,
            confirmations: None,
            confirmation_status: None,
            err: None,
        };
        assert!(!malformed.is_confirmed(), "missing confirmation fields must fail closed");

        let confirmed = SolanaSignatureStatus {
            slot: 1,
            confirmations: None,
            confirmation_status: Some("confirmed".to_string()),
            err: None,
        };
        assert!(confirmed.is_confirmed());

        let jup_id = "JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4";
        let jup_bytes = bs58::decode(jup_id).into_vec().unwrap();
        let mut msg_ok = vec![0x80, 1, 0, 1, 2];
        msg_ok.extend_from_slice(&[1u8; 32]);
        msg_ok.extend_from_slice(&jup_bytes);
        msg_ok.extend_from_slice(&[8u8; 32]);
        msg_ok.extend_from_slice(&[1, 1, 1, 0, 1, 0x99, 0]);
        assert!(verify_solana_message_invokes_program(&msg_ok, jup_id).is_ok());

        let mut msg_rogue = vec![0x80, 1, 0, 1, 2];
        msg_rogue.extend_from_slice(&[1u8; 32]);
        msg_rogue.extend_from_slice(&[7u8; 32]); // rogue program
        msg_rogue.extend_from_slice(&[8u8; 32]);
        msg_rogue.extend_from_slice(&[1, 1, 1, 0, 1, 0x99, 0]);
        let err = verify_solana_message_invokes_program(&msg_rogue, jup_id).unwrap_err();
        assert!(err.starts_with("TARGET_NOT_ALLOWED:"), "{err}");
    }
}
