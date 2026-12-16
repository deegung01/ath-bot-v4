//! Thread-safe multi-RPC failover wrapper for [`ChainReader`].
//!
//! Switches endpoints mid-flight on transport/timeout/429/5xx errors while NEVER failing over on
//! deterministic EVM contract reverts (`execution reverted`) or decode errors. Redacts RPC URLs,
//! paths, query strings, userinfo, and API keys from `Debug`, `telemetry()`, and returned errors.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use alloy::primitives::{Address, B256, U256};
use alloy::transports::http::reqwest::Url;
use serde::Serialize;

use crate::chain::alloy_reader::AlloyChainReader;
use crate::chain::types::{
    BlockTag, ChainReader, SimResult, StartupError, StateOverride, TokenMetadata, TxReceipt,
};

pub const DEFAULT_RECOVERY_COOLDOWN: Duration = Duration::from_secs(30);

/// Configured RPC endpoint prior to constructing an [`AlloyChainReader`].
#[derive(Clone, PartialEq, Eq)]
pub struct RpcEndpointConfig {
    pub label: String,
    pub url: String,
}

impl fmt::Debug for RpcEndpointConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RpcEndpointConfig")
            .field("label", &self.label)
            .field("host", &rpc_host_only(&self.url))
            .finish()
    }
}

/// Sanitized per-endpoint health and latency snapshot for `/api/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcEndpointTelemetry {
    pub label: String,
    pub host: String,
    pub active: bool,
    pub up: Option<bool>,
    pub latency_ms: Option<i64>,
    pub last_ok_at_ms: Option<i64>,
    pub consecutive_failures: u32,
}

/// Sanitized failover reader telemetry snapshot for `/api/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FailoverTelemetry {
    pub active_endpoint: String,
    pub active_host: String,
    pub last_ok_at_ms: Option<i64>,
    pub endpoints: Vec<RpcEndpointTelemetry>,
}

/// Pre-built slot used by [`FailoverChainReader::from_readers`] (tests and custom adapters).
pub struct FailoverSlot {
    pub label: String,
    pub host: String,
    pub reader: Arc<dyn ChainReader + Send + Sync>,
}

#[derive(Debug, Default)]
struct EndpointHealth {
    up: Option<bool>,
    latency_ms: Option<i64>,
    last_ok_at_ms: Option<i64>,
    last_err_at: Option<Instant>,
    last_probe_at: Option<Instant>,
    consecutive_failures: u32,
}

struct InternalSlot {
    label: String,
    host: String,
    reader: Arc<dyn ChainReader + Send + Sync>,
    health: Mutex<EndpointHealth>,
}

/// Thread-safe [`ChainReader`] wrapper providing mid-flight RPC failover and primary recovery.
pub struct FailoverChainReader {
    endpoints: Vec<InternalSlot>,
    expected_chain_id: u64,
    active_idx: AtomicUsize,
    recovery_cooldown: Duration,
}

impl fmt::Debug for FailoverChainReader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let active = self
            .active_idx
            .load(Ordering::Acquire)
            .min(self.endpoints.len().saturating_sub(1));
        let slots: Vec<(&str, &str)> = self
            .endpoints
            .iter()
            .map(|e| (e.label.as_str(), e.host.as_str()))
            .collect();
        f.debug_struct("FailoverChainReader")
            .field("expected_chain_id", &self.expected_chain_id)
            .field("active_idx", &active)
            .field("endpoints", &slots)
            .finish()
    }
}

/// Extracts `host` (with `:port` when explicitly specified) and strips scheme, userinfo, path,
/// query params, and fragments so RPC API keys are never exposed.
pub fn rpc_host_only(raw_url: &str) -> String {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Ok(parsed) = Url::parse(trimmed) {
        if let Some(host) = parsed.host_str() {
            return match parsed.port() {
                Some(port) => format!("{host}:{port}"),
                None => host.to_string(),
            };
        }
    }
    let without_scheme = trimmed
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(trimmed);
    let authority = without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, hp)| hp)
        .unwrap_or(authority);
    host_port.to_string()
}

/// Scrubs `http://...` and `https://...` URLs from error strings down to `<scheme>://<host[:port]>/<redacted>`.
pub fn sanitize_rpc_error(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0usize;

    while i < bytes.len() {
        let scheme_len =
            if bytes[i..].len() >= 8 && bytes[i..i + 8].eq_ignore_ascii_case(b"https://") {
                Some((8usize, "https"))
            } else if bytes[i..].len() >= 7 && bytes[i..i + 7].eq_ignore_ascii_case(b"http://") {
                Some((7usize, "http"))
            } else {
                None
            };

        if let Some((len, scheme)) = scheme_len {
            let mut end = i + len;
            let mut in_authority = true;
            let mut in_ipv6_brackets = false;
            while end < bytes.len() {
                let b = bytes[end];
                if matches!(
                    b,
                    b' ' | b'\t' | b'\n' | b'\r' | b')' | b'"' | b'\'' | b',' | b';'
                ) {
                    break;
                }
                if b == b']' {
                    if in_ipv6_brackets {
                        in_ipv6_brackets = false;
                        end += 1;
                        continue;
                    }
                    break;
                }
                if in_authority {
                    if b == b'[' && (end == i + len || bytes[end - 1] == b'@') {
                        in_ipv6_brackets = true;
                    } else if matches!(b, b'/' | b'?' | b'#') {
                        in_authority = false;
                        in_ipv6_brackets = false;
                    }
                }
                end += 1;
            }
            let host = rpc_host_only(&raw[i..end]);
            if host.is_empty() {
                out.push_str("<redacted-url>");
            } else {
                out.push_str(scheme);
                out.push_str("://");
                out.push_str(&host);
                out.push_str("/<redacted>");
            }
            i = end;
        } else {
            let ch = raw[i..].chars().next().expect("valid utf-8 boundary");
            out.push(ch);
            i += ch.len_utf8();
        }
    }

    out
}

/// Resolves ordered, deduplicated Arbitrum RPC endpoints from environment key-values:
/// `ARB_RPC_PRIMARY` > `RPC_URL_PRIMARY`, `ARB_RPC_FALLBACK_1` > `RPC_URL_FALLBACK`,
/// `ARB_RPC_FALLBACK_2`. Returns an empty `Vec` if all are unset/empty (preserving offline mode).
pub fn resolve_rpc_endpoints(env: &BTreeMap<String, String>) -> Vec<RpcEndpointConfig> {
    let pick = |keys: &[&str]| -> Option<String> {
        keys.iter().find_map(|k| {
            env.get(*k)
                .map(|v| v.trim())
                .filter(|v| !v.is_empty())
                .map(ToString::to_string)
        })
    };

    let candidates = [
        ("primary", pick(&["ARB_RPC_PRIMARY", "RPC_URL_PRIMARY"])),
        (
            "fallback_1",
            pick(&["ARB_RPC_FALLBACK_1", "RPC_URL_FALLBACK"]),
        ),
        ("fallback_2", pick(&["ARB_RPC_FALLBACK_2"])),
    ];

    let mut out = Vec::with_capacity(3);
    let mut seen = HashSet::new();
    for (label, maybe_url) in candidates {
        if let Some(url) = maybe_url {
            if seen.insert(url.clone()) {
                out.push(RpcEndpointConfig {
                    label: label.to_string(),
                    url,
                });
            }
        }
    }
    out
}

/// Returns `true` for transient RPC/transport/rate-limit/5xx errors that warrant mid-flight
/// failover, and `false` for EVM contract reverts, client errors, or ABI decode errors.
pub fn is_retryable_rpc_error(raw: &str) -> bool {
    let s = raw.to_ascii_lowercase();

    // Deterministic EVM reverts and client/ABI errors MUST NEVER trigger failover.
    const NON_RETRYABLE: &[&str] = &[
        "execution reverted",
        "vm execution error",
        "reverted",
        "revert:",
        "invalid opcode",
        "out of gas",
        "stack underflow",
        "stack overflow",
        "insufficient funds",
        "nonce too low",
        "already known",
        "intrinsic gas too low",
        "gas required exceeds allowance",
        "invalid params",
        "method not found",
        "quote_decode_error",
        "pool_decode_error",
        "liquidity_decode_error",
        "không giải mã được",
        "bad_rpc_url",
        "wrong_chain",
    ];
    if NON_RETRYABLE.iter().any(|pat| s.contains(pat)) {
        return false;
    }

    const RETRYABLE: &[&str] = &[
        "429",
        "too many requests",
        "rate limit",
        "rate-limit",
        "ratelimit",
        "compute units",
        "server error",
        "bad gateway",
        "service unavailable",
        "gateway timeout",
        "500",
        "502",
        "503",
        "504",
        "520",
        "521",
        "522",
        "524",
        "timeout",
        "timed out",
        "deadline has elapsed",
        "error sending request",
        "transport",
        "tcp connect",
        "connection",
        "connect error",
        "dns",
        "resolve",
        "hyper",
        "reqwest",
        "broken pipe",
        "reset by peer",
        "forcibly closed",
        "refused",
        "unreachable",
        "eof",
        "channel closed",
        "closed before message",
        "tls",
        "rustls",
        "network",
        "expected value at line",
        "limit exceeded",
        "-32005",
        "-32016",
    ];
    RETRYABLE.iter().any(|pat| s.contains(pat))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

impl FailoverChainReader {
    /// Builds a production [`FailoverChainReader`] backed by [`AlloyChainReader`] instances.
    pub fn new(
        configs: Vec<RpcEndpointConfig>,
        expected_chain_id: u64,
        recovery_cooldown: Duration,
    ) -> Result<Self, StartupError> {
        let mut seen = HashSet::new();
        let mut slots = Vec::new();
        for cfg in configs {
            let trimmed = cfg.url.trim();
            if trimmed.is_empty() || !seen.insert(trimmed.to_string()) {
                continue;
            }
            let reader = AlloyChainReader::new(trimmed, expected_chain_id, &cfg.label).map_err(
                |e| StartupError::new(e.code, sanitize_rpc_error(&e.message)),
            )?;
            slots.push(FailoverSlot {
                label: cfg.label,
                host: rpc_host_only(trimmed),
                reader: Arc::new(reader),
            });
        }
        Self::from_readers(slots, expected_chain_id, recovery_cooldown)
    }

    /// Builds a [`FailoverChainReader`] from pre-constructed [`ChainReader`] slots (used by tests).
    pub fn from_readers(
        slots: Vec<FailoverSlot>,
        expected_chain_id: u64,
        recovery_cooldown: Duration,
    ) -> Result<Self, StartupError> {
        if slots.is_empty() {
            return Err(StartupError::new(
                "NO_RPC_ENDPOINTS",
                "No RPC endpoints configured for FailoverChainReader",
            ));
        }
        let endpoints = slots
            .into_iter()
            .map(|slot| InternalSlot {
                label: slot.label,
                host: slot.host,
                reader: slot.reader,
                health: Mutex::new(EndpointHealth::default()),
            })
            .collect();
        Ok(Self {
            endpoints,
            expected_chain_id,
            active_idx: AtomicUsize::new(0),
            recovery_cooldown,
        })
    }

    /// Verifies `chain_id` on startup (failing over if primary is unreachable).
    pub fn verify_startup(&self) -> Result<u64, StartupError> {
        self.verify_chain()
            .map_err(|e| StartupError::new("CHAIN_NOT_VERIFIED", sanitize_rpc_error(&e)))
    }

    /// Returns a secret-free snapshot of active endpoint, status, and per-endpoint latencies.
    pub fn telemetry(&self) -> FailoverTelemetry {
        let active = self
            .active_idx
            .load(Ordering::Acquire)
            .min(self.endpoints.len() - 1);
        let mut endpoints = Vec::with_capacity(self.endpoints.len());
        let mut max_ok_ms: Option<i64> = None;

        for (idx, slot) in self.endpoints.iter().enumerate() {
            let h = slot.health.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(ok_ms) = h.last_ok_at_ms {
                max_ok_ms = Some(max_ok_ms.map_or(ok_ms, |cur| cur.max(ok_ms)));
            }
            endpoints.push(RpcEndpointTelemetry {
                label: slot.label.clone(),
                host: slot.host.clone(),
                active: idx == active,
                up: h.up,
                latency_ms: h.latency_ms,
                last_ok_at_ms: h.last_ok_at_ms,
                consecutive_failures: h.consecutive_failures,
            });
        }

        FailoverTelemetry {
            active_endpoint: self.endpoints[active].label.clone(),
            active_host: self.endpoints[active].host.clone(),
            last_ok_at_ms: max_ok_ms,
            endpoints,
        }
    }

    fn candidate_order(&self) -> Vec<usize> {
        let n = self.endpoints.len();
        let cur = self.active_idx.load(Ordering::Acquire).min(n - 1);
        let mut order = Vec::with_capacity(n);

        if cur != 0 {
            let should_probe = {
                let mut h = self.endpoints[0]
                    .health
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let err_elapsed = h
                    .last_err_at
                    .is_none_or(|t| t.elapsed() >= self.recovery_cooldown);
                let probe_elapsed = h
                    .last_probe_at
                    .is_none_or(|t| t.elapsed() >= self.recovery_cooldown);
                if err_elapsed && probe_elapsed {
                    h.last_probe_at = Some(Instant::now());
                    true
                } else {
                    false
                }
            };

            if should_probe {
                order.push(0);
                order.push(cur);
                for idx in 1..n {
                    if idx != cur {
                        order.push(idx);
                    }
                }
            } else {
                order.push(cur);
                for idx in 1..n {
                    if idx != cur {
                        order.push(idx);
                    }
                }
                order.push(0);
            }
        } else {
            for idx in 0..n {
                order.push(idx);
            }
        }
        order
    }

    fn execute_with_failover<T>(
        &self,
        mut op: impl FnMut(&dyn ChainReader) -> Result<T, String>,
    ) -> Result<T, String> {
        let order = self.candidate_order();
        let mut last_err: Option<String> = None;

        for idx in order {
            let slot = &self.endpoints[idx];
            let started = Instant::now();
            // Never hold any Mutex while running blocking RPC I/O.
            let res = op(&*slot.reader);
            let elapsed_ms = started.elapsed().as_millis().min(i64::MAX as u128) as i64;

            match res {
                Ok(val) => {
                    let ok_ms = now_ms();
                    {
                        let mut h = slot.health.lock().unwrap_or_else(|e| e.into_inner());
                        h.up = Some(true);
                        h.latency_ms = Some(elapsed_ms);
                        h.last_ok_at_ms = Some(ok_ms);
                        h.last_err_at = None;
                        h.consecutive_failures = 0;
                    }
                    self.active_idx.store(idx, Ordering::Release);
                    return Ok(val);
                }
                Err(raw_err) => {
                    let err = sanitize_rpc_error(&raw_err);
                    if !is_retryable_rpc_error(&err) {
                        let ok_ms = now_ms();
                        let mut h = slot.health.lock().unwrap_or_else(|e| e.into_inner());
                        h.up = Some(true);
                        h.latency_ms = Some(elapsed_ms);
                        h.last_ok_at_ms = Some(ok_ms);
                        h.consecutive_failures = 0;
                        return Err(err);
                    }
                    {
                        let mut h = slot.health.lock().unwrap_or_else(|e| e.into_inner());
                        h.up = Some(false);
                        h.latency_ms = Some(elapsed_ms);
                        h.last_err_at = Some(Instant::now());
                        h.consecutive_failures = h.consecutive_failures.saturating_add(1);
                    }
                    last_err = Some(err);
                }
            }
        }

        Err(format!(
            "ALL_RPC_FAILED: {}",
            last_err.unwrap_or_else(|| "no endpoints available".to_string())
        ))
    }
}

impl ChainReader for FailoverChainReader {
    fn label(&self) -> &str {
        let active = self
            .active_idx
            .load(Ordering::Acquire)
            .min(self.endpoints.len() - 1);
        &self.endpoints[active].label
    }

    fn expected_chain_id(&self) -> u64 {
        self.expected_chain_id
    }

    fn get_chain_id(&self) -> Result<u64, String> {
        self.execute_with_failover(|r| r.get_chain_id())
    }

    fn get_code(&self, address: Address) -> Result<Option<Vec<u8>>, String> {
        self.execute_with_failover(|r| r.get_code(address))
    }

    fn get_balance(&self, address: Address) -> Result<U256, String> {
        self.execute_with_failover(|r| r.get_balance(address))
    }

    fn get_transaction_count(&self, address: Address, tag: BlockTag) -> Result<u64, String> {
        self.execute_with_failover(|r| r.get_transaction_count(address, tag))
    }

    fn get_gas_price(&self) -> Result<U256, String> {
        self.execute_with_failover(|r| r.get_gas_price())
    }

    fn get_token_metadata(&self, token: Address) -> Result<TokenMetadata, String> {
        self.execute_with_failover(|r| r.get_token_metadata(token))
    }

    fn get_token_balance(&self, token: Address, holder: Address) -> Result<U256, String> {
        self.execute_with_failover(|r| r.get_token_balance(token, holder))
    }

    fn get_allowance(
        &self,
        token: Address,
        owner: Address,
        spender: Address,
    ) -> Result<U256, String> {
        self.execute_with_failover(|r| r.get_allowance(token, owner, spender))
    }

    fn call(&self, to: Address, data: &[u8]) -> Result<Vec<u8>, String> {
        self.execute_with_failover(|r| r.call(to, data))
    }

    fn simulate(
        &self,
        from: Address,
        to: Address,
        data: &[u8],
        state_override: &[StateOverride],
    ) -> Result<SimResult, String> {
        self.execute_with_failover(|r| {
            // AlloyChainReader wraps eth_call errors into Ok(SimResult::revert(e)); inspect
            // raw_error so retryable RPC/transport failures still trigger mid-flight failover.
            match r.simulate(from, to, data, state_override) {
                Ok(sim)
                    if !sim.ok
                        && sim.raw_error.as_deref().is_some_and(is_retryable_rpc_error) =>
                {
                    Err(sim
                        .raw_error
                        .unwrap_or_else(|| "RPC simulate transport error".to_string()))
                }
                Ok(mut sim) => {
                    if let Some(raw) = sim.raw_error.as_mut() {
                        *raw = sanitize_rpc_error(raw);
                    }
                    if let Some(rev) = sim.revert_reason.as_mut() {
                        *rev = sanitize_rpc_error(rev);
                    }
                    Ok(sim)
                }
                Err(e) => Err(e),
            }
        })
    }

    fn get_tx_receipt(&self, hash: B256) -> Result<TxReceipt, String> {
        self.execute_with_failover(|r| r.get_tx_receipt(hash))
    }

    fn estimate_gas(
        &self,
        from: Option<Address>,
        to: Address,
        data: &[u8],
        value: U256,
    ) -> Result<u64, String> {
        self.execute_with_failover(|r| r.estimate_gas(from, to, data, value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::types::CHAIN_ID_ARBITRUM;
    use std::collections::VecDeque;

    #[derive(Clone)]
    enum ScriptStep {
        ChainId(Result<u64, String>),
        Call(Result<Vec<u8>, String>),
        Balance(Result<U256, String>),
        Simulate(Result<SimResult, String>),
    }

    struct ScriptedReader {
        label: String,
        chain_id: u64,
        calls: AtomicUsize,
        steps: Mutex<VecDeque<ScriptStep>>,
        default_chain_id: u64,
    }

    impl ScriptedReader {
        fn new(label: &str, steps: Vec<ScriptStep>) -> Arc<Self> {
            Arc::new(Self {
                label: label.to_string(),
                chain_id: CHAIN_ID_ARBITRUM,
                calls: AtomicUsize::new(0),
                steps: Mutex::new(steps.into()),
                default_chain_id: CHAIN_ID_ARBITRUM,
            })
        }

        fn call_count(&self) -> usize {
            self.calls.load(Ordering::Acquire)
        }

        fn push_step(&self, step: ScriptStep) {
            self.steps
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push_back(step);
        }

        fn next_step(&self) -> Option<ScriptStep> {
            self.calls.fetch_add(1, Ordering::AcqRel);
            self.steps
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .pop_front()
        }
    }

    impl ChainReader for ScriptedReader {
        fn label(&self) -> &str {
            &self.label
        }

        fn expected_chain_id(&self) -> u64 {
            self.chain_id
        }

        fn get_chain_id(&self) -> Result<u64, String> {
            match self.next_step() {
                Some(ScriptStep::ChainId(r)) => r,
                _ => Ok(self.default_chain_id),
            }
        }

        fn get_code(&self, _address: Address) -> Result<Option<Vec<u8>>, String> {
            Ok(None)
        }

        fn get_balance(&self, _address: Address) -> Result<U256, String> {
            match self.next_step() {
                Some(ScriptStep::Balance(r)) => r,
                _ => Ok(U256::from(123u64)),
            }
        }

        fn get_transaction_count(&self, _address: Address, _tag: BlockTag) -> Result<u64, String> {
            Ok(0)
        }

        fn get_gas_price(&self) -> Result<U256, String> {
            Ok(U256::from(100_000_000u64))
        }

        fn get_token_metadata(&self, _token: Address) -> Result<TokenMetadata, String> {
            Ok(TokenMetadata {
                symbol: "WETH".to_string(),
                name: "WETH".to_string(),
                decimals: 18,
            })
        }

        fn get_token_balance(&self, _token: Address, _holder: Address) -> Result<U256, String> {
            Ok(U256::ZERO)
        }

        fn get_allowance(
            &self,
            _token: Address,
            _owner: Address,
            _spender: Address,
        ) -> Result<U256, String> {
            Ok(U256::ZERO)
        }

        fn call(&self, _to: Address, _data: &[u8]) -> Result<Vec<u8>, String> {
            match self.next_step() {
                Some(ScriptStep::Call(r)) => r,
                _ => Ok(vec![0xaa, 0xbb]),
            }
        }

        fn simulate(
            &self,
            _from: Address,
            _to: Address,
            _data: &[u8],
            _state_override: &[StateOverride],
        ) -> Result<SimResult, String> {
            match self.next_step() {
                Some(ScriptStep::Simulate(r)) => r,
                _ => Ok(SimResult::success(vec![1])),
            }
        }

        fn get_tx_receipt(&self, _hash: B256) -> Result<TxReceipt, String> {
            Ok(TxReceipt::default())
        }

        fn estimate_gas(
            &self,
            _from: Option<Address>,
            _to: Address,
            _data: &[u8],
            _value: U256,
        ) -> Result<u64, String> {
            Ok(21_000)
        }
    }

    #[test]
    fn test_rpc_host_only_and_sanitize_error_redact_secrets() {
        assert_eq!(
            rpc_host_only("https://user:pass@arb-mainnet.g.alchemy.com/v2/secretKey99?apiKey=xyz#frag"),
            "arb-mainnet.g.alchemy.com"
        );
        assert_eq!(
            rpc_host_only("http://127.0.0.1:8545/v2/secretPath?token=abc"),
            "127.0.0.1:8545"
        );
        assert_eq!(rpc_host_only("   "), "");

        let raw = "error sending request for url (HTTPS://user:pw@arb-mainnet.g.alchemy.com/v2/SecretKey99?apiKey=Xyz): HTTP 429";
        let sanitized = sanitize_rpc_error(raw);
        assert!(!sanitized.contains("SecretKey99"), "{sanitized}");
        assert!(!sanitized.contains("apiKey"), "{sanitized}");
        assert!(!sanitized.contains("user:pw"), "{sanitized}");
        assert!(!sanitized.contains("/v2/"), "{sanitized}");
        assert!(
            sanitized.contains("https://arb-mainnet.g.alchemy.com/<redacted>"),
            "{sanitized}"
        );
        assert!(sanitized.contains("HTTP 429"), "{sanitized}");
    }

    #[test]
    fn test_sanitize_rpc_error_handles_multibyte_utf8_without_panicking() {
        let s1 = "lỗi kết nối tới https://arb1.arbitrum.io/v2/secretKey?k=1";
        assert_eq!(
            sanitize_rpc_error(s1),
            "lỗi kết nối tới https://arb1.arbitrum.io/<redacted>"
        );

        let s2 = "không giải mã được symbol(): EOF";
        assert_eq!(sanitize_rpc_error(s2), s2);

        let s3 = "http://user:pass@127.0.0.1:8545/v1/abc?k=1 lỗi";
        let r3 = sanitize_rpc_error(s3);
        assert_eq!(r3, "http://127.0.0.1:8545/<redacted> lỗi");
        assert!(!r3.contains("user:pass"), "{r3}");
        assert!(!r3.contains("abc"), "{r3}");

        let s4 = "🚨https://arb1.arbitrum.io/v2/secret_lỗi, thử lại";
        let r4 = sanitize_rpc_error(s4);
        assert_eq!(r4, "🚨https://arb1.arbitrum.io/<redacted>, thử lại");
        assert!(!r4.contains("secret_lỗi"), "{r4}");
    }

    #[test]
    fn test_sanitize_rpc_error_handles_ipv6_and_outer_brackets() {
        let ipv6_http = sanitize_rpc_error("http://[::1]:8545/v2/superSecretKey");
        assert_eq!(ipv6_http, "http://[::1]:8545/<redacted>");
        assert!(!ipv6_http.contains("superSecretKey"), "{ipv6_http}");

        let ipv6_auth_default_port =
            sanitize_rpc_error("https://user:pw@[2001:db8::1]:443/v2/key?a=1");
        assert_eq!(ipv6_auth_default_port, "https://[2001:db8::1]/<redacted>");
        assert!(!ipv6_auth_default_port.contains("user"), "{ipv6_auth_default_port}");
        assert!(!ipv6_auth_default_port.contains("pw"), "{ipv6_auth_default_port}");
        assert!(!ipv6_auth_default_port.contains("key"), "{ipv6_auth_default_port}");

        let ipv6_auth_custom_port =
            sanitize_rpc_error("https://user:pw@[2001:db8::1]:8443/v2/key?a=1");
        assert_eq!(
            ipv6_auth_custom_port,
            "https://[2001:db8::1]:8443/<redacted>"
        );

        let outer_brackets = sanitize_rpc_error("[https://arb1.arbitrum.io/v2/secret]");
        assert_eq!(outer_brackets, "[https://arb1.arbitrum.io/<redacted>]");
        assert!(!outer_brackets.contains("secret"), "{outer_brackets}");

        let wrapped_ipv6 = sanitize_rpc_error("[http://[::1]:8545/v2/secret]");
        assert_eq!(wrapped_ipv6, "[http://[::1]:8545/<redacted>]");
    }

    #[test]
    fn test_resolve_rpc_endpoints_precedence_and_dedup() {
        let mut env = BTreeMap::new();
        assert!(resolve_rpc_endpoints(&env).is_empty());

        env.insert("RPC_URL_PRIMARY".into(), "https://legacy-primary.io/k1".into());
        env.insert("RPC_URL_FALLBACK".into(), "https://legacy-fb.io/k2".into());
        env.insert("ARB_RPC_PRIMARY".into(), "  https://arb-primary.io/key1  ".into());
        env.insert("ARB_RPC_FALLBACK_1".into(), "https://arb-primary.io/key1".into()); // duplicate of primary
        env.insert("ARB_RPC_FALLBACK_2".into(), "https://arb-fb2.io/key3".into());

        let resolved = resolve_rpc_endpoints(&env);
        assert_eq!(resolved.len(), 2);
        assert_eq!(resolved[0].label, "primary");
        assert_eq!(resolved[0].url, "https://arb-primary.io/key1");
        assert_eq!(resolved[1].label, "fallback_2");
        assert_eq!(resolved[1].url, "https://arb-fb2.io/key3");

        // Fallback_1 uses ARB_RPC_FALLBACK_1 over RPC_URL_FALLBACK when distinct
        env.insert("ARB_RPC_FALLBACK_1".into(), "https://arb-fb1.io/key2".into());
        let resolved2 = resolve_rpc_endpoints(&env);
        assert_eq!(resolved2.len(), 3);
        assert_eq!(resolved2[1].label, "fallback_1");
        assert_eq!(resolved2[1].url, "https://arb-fb1.io/key2");
    }

    #[test]
    fn test_mid_flight_failover_on_timeout_429_5xx_and_transport() {
        let p = ScriptedReader::new(
            "primary",
            vec![
                ScriptStep::Call(Err("request timed out".into())),
                ScriptStep::Call(Err("HTTP status client error (429 Too Many Requests)".into())),
                ScriptStep::Call(Err("503 Service Unavailable".into())),
                ScriptStep::Call(Err(
                    "error sending request for url (https://rpc.example/v2/mySecretKey): tcp connect error"
                        .into(),
                )),
            ],
        );
        let fb1 = ScriptedReader::new(
            "fallback_1",
            vec![
                ScriptStep::Call(Ok(vec![1])),
                ScriptStep::Call(Ok(vec![2])),
                ScriptStep::Call(Ok(vec![3])),
                ScriptStep::Call(Err("502 Bad Gateway".into())),
            ],
        );
        let fb2 = ScriptedReader::new("fallback_2", vec![ScriptStep::Call(Ok(vec![4]))]);

        let reader = FailoverChainReader::from_readers(
            vec![
                FailoverSlot {
                    label: "primary".into(),
                    host: "primary.rpc".into(),
                    reader: p.clone(),
                },
                FailoverSlot {
                    label: "fallback_1".into(),
                    host: "fb1.rpc".into(),
                    reader: fb1.clone(),
                },
                FailoverSlot {
                    label: "fallback_2".into(),
                    host: "fb2.rpc".into(),
                    reader: fb2.clone(),
                },
            ],
            CHAIN_ID_ARBITRUM,
            Duration::from_secs(60),
        )
        .unwrap();

        // Call 1: primary timeout -> fallback_1 succeeds
        assert_eq!(reader.call(Address::ZERO, &[]).unwrap(), vec![1]);
        assert_eq!(reader.label(), "fallback_1");

        // Next two calls with cooldown not elapsed stay on fallback_1; test primary errors directly
        // by resetting active_idx via a reader with 0 cooldown:
        let reader2 = FailoverChainReader::from_readers(
            vec![
                FailoverSlot {
                    label: "primary".into(),
                    host: "primary.rpc".into(),
                    reader: p.clone(),
                },
                FailoverSlot {
                    label: "fallback_1".into(),
                    host: "fb1.rpc".into(),
                    reader: fb1.clone(),
                },
                FailoverSlot {
                    label: "fallback_2".into(),
                    host: "fb2.rpc".into(),
                    reader: fb2.clone(),
                },
            ],
            CHAIN_ID_ARBITRUM,
            Duration::from_millis(0),
        )
        .unwrap();

        // 429 -> fallback_1
        assert_eq!(reader2.call(Address::ZERO, &[]).unwrap(), vec![2]);
        // 503 -> fallback_1
        assert_eq!(reader2.call(Address::ZERO, &[]).unwrap(), vec![3]);
        // transport error on primary + 502 on fallback_1 -> fallback_2
        assert_eq!(reader2.call(Address::ZERO, &[]).unwrap(), vec![4]);
        assert_eq!(reader2.label(), "fallback_2");

        let tel = reader2.telemetry();
        assert_eq!(tel.active_endpoint, "fallback_2");
        assert_eq!(tel.active_host, "fb2.rpc");
        assert!(tel.last_ok_at_ms.is_some());
        assert_eq!(tel.endpoints[0].up, Some(false));
        assert_eq!(tel.endpoints[0].consecutive_failures, 3);
        assert_eq!(tel.endpoints[2].up, Some(true));
        assert!(tel.endpoints[2].latency_ms.is_some());
    }

    #[test]
    fn test_no_failover_on_evm_execution_reverted_and_simulate_split() {
        let p = ScriptedReader::new(
            "primary",
            vec![
                ScriptStep::Call(Err(
                    "server returned an error response: error code -32000: execution reverted"
                        .into(),
                )),
                ScriptStep::Simulate(Ok(SimResult::revert("execution reverted: STF"))),
                ScriptStep::Simulate(Ok(SimResult::revert(
                    "HTTP error 429 Too Many Requests for https://primary.rpc/v2/secretApiKey",
                ))),
            ],
        );
        let fb1 = ScriptedReader::new(
            "fallback_1",
            vec![ScriptStep::Simulate(Ok(SimResult::success(vec![9])))],
        );

        let reader = FailoverChainReader::from_readers(
            vec![
                FailoverSlot {
                    label: "primary".into(),
                    host: "primary.rpc".into(),
                    reader: p.clone(),
                },
                FailoverSlot {
                    label: "fallback_1".into(),
                    host: "fb1.rpc".into(),
                    reader: fb1.clone(),
                },
            ],
            CHAIN_ID_ARBITRUM,
            Duration::from_secs(60),
        )
        .unwrap();

        // 1. call() EVM execution reverted -> returns Err, does NOT call fallback_1
        let err = reader.call(Address::ZERO, &[]).unwrap_err();
        assert!(err.contains("execution reverted"), "{err}");
        assert_eq!(fb1.call_count(), 0);
        assert_eq!(reader.telemetry().endpoints[0].up, Some(true));

        // 2. simulate() EVM revert -> Ok(SimResult { ok: false }), does NOT call fallback_1
        let sim_rev = reader
            .simulate(Address::ZERO, Address::ZERO, &[], &[])
            .unwrap();
        assert!(!sim_rev.ok);
        assert_eq!(fb1.call_count(), 0);
        assert_eq!(reader.label(), "primary");

        // 3. simulate() wrapped HTTP 429 -> DOES fail over to fallback_1 and succeeds
        let sim_ok = reader
            .simulate(Address::ZERO, Address::ZERO, &[], &[])
            .unwrap();
        assert!(sim_ok.ok);
        assert_eq!(sim_ok.data, vec![9]);
        assert_eq!(fb1.call_count(), 1);
        assert_eq!(reader.label(), "fallback_1");
    }

    #[test]
    fn test_primary_recovery_after_cooldown() {
        let p = ScriptedReader::new(
            "primary",
            vec![ScriptStep::ChainId(Err("503 Service Unavailable".into()))],
        );
        let fb1 = ScriptedReader::new(
            "fallback_1",
            vec![
                ScriptStep::ChainId(Ok(CHAIN_ID_ARBITRUM)),
                ScriptStep::ChainId(Ok(CHAIN_ID_ARBITRUM)),
            ],
        );

        let reader = FailoverChainReader::from_readers(
            vec![
                FailoverSlot {
                    label: "primary".into(),
                    host: "primary.rpc".into(),
                    reader: p.clone(),
                },
                FailoverSlot {
                    label: "fallback_1".into(),
                    host: "fb1.rpc".into(),
                    reader: fb1.clone(),
                },
            ],
            CHAIN_ID_ARBITRUM,
            Duration::from_millis(25),
        )
        .unwrap();

        // Initial failure moves active to fallback_1
        assert_eq!(reader.get_chain_id().unwrap(), CHAIN_ID_ARBITRUM);
        assert_eq!(reader.label(), "fallback_1");
        assert_eq!(p.call_count(), 1);

        // Immediately (elapsed < cooldown): stays on fallback_1 without hitting primary
        assert_eq!(reader.get_chain_id().unwrap(), CHAIN_ID_ARBITRUM);
        assert_eq!(p.call_count(), 1);
        assert_eq!(fb1.call_count(), 2);

        // Wait past cooldown, primary becomes healthy -> probe restores active to primary
        std::thread::sleep(Duration::from_millis(35));
        p.push_step(ScriptStep::ChainId(Ok(CHAIN_ID_ARBITRUM)));
        assert_eq!(reader.get_chain_id().unwrap(), CHAIN_ID_ARBITRUM);
        assert_eq!(p.call_count(), 2);
        assert_eq!(reader.label(), "primary");
        assert_eq!(reader.telemetry().endpoints[0].up, Some(true));
        assert_eq!(reader.telemetry().endpoints[0].consecutive_failures, 0);
    }

    #[test]
    fn test_concurrent_calls_and_telemetry_thread_safety() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<FailoverChainReader>();

        let p = ScriptedReader::new(
            "primary",
            vec![ScriptStep::Balance(Err("429 Too Many Requests".into()))],
        );
        let fb1 = ScriptedReader::new("fallback_1", vec![]);
        let reader = Arc::new(
            FailoverChainReader::from_readers(
                vec![
                    FailoverSlot {
                        label: "primary".into(),
                        host: "primary.rpc".into(),
                        reader: p,
                    },
                    FailoverSlot {
                        label: "fallback_1".into(),
                        host: "fb1.rpc".into(),
                        reader: fb1,
                    },
                ],
                CHAIN_ID_ARBITRUM,
                Duration::from_millis(10),
            )
            .unwrap(),
        );

        std::thread::scope(|scope| {
            for _ in 0..6 {
                let r = Arc::clone(&reader);
                scope.spawn(move || {
                    for _ in 0..20 {
                        let _ = r.get_balance(Address::ZERO).unwrap();
                        let _ = r.call(Address::ZERO, &[]).unwrap();
                        let tel = r.telemetry();
                        assert!(!tel.active_endpoint.is_empty());
                    }
                });
            }
        });
    }

    #[test]
    fn test_debug_telemetry_and_errors_never_leak_url_secrets() {
        let secret_url = "http://127.0.0.1:1/v2/secret-key-xyz987?apiKey=mySecretToken";
        let reader = FailoverChainReader::new(
            vec![RpcEndpointConfig {
                label: "primary".into(),
                url: secret_url.to_string(),
            }],
            CHAIN_ID_ARBITRUM,
            DEFAULT_RECOVERY_COOLDOWN,
        )
        .unwrap();

        let dbg = format!("{reader:?}");
        let tel_json = serde_json::to_string(&reader.telemetry()).unwrap();
        let err = reader.get_chain_id().unwrap_err();

        for text in [&dbg, &tel_json, &err] {
            assert!(!text.contains("secret-key-xyz987"), "secret leaked: {text}");
            assert!(!text.contains("mySecretToken"), "apiKey leaked: {text}");
            assert!(!text.contains("apiKey"), "query key leaked: {text}");
            assert!(!text.contains("/v2/"), "path leaked: {text}");
        }
        assert!(tel_json.contains("\"host\":\"127.0.0.1:1\""), "{tel_json}");
        assert!(tel_json.contains("\"activeEndpoint\":\"primary\""), "{tel_json}");

        let empty_err = FailoverChainReader::new(vec![], CHAIN_ID_ARBITRUM, DEFAULT_RECOVERY_COOLDOWN)
            .unwrap_err();
        assert_eq!(empty_err.code, "NO_RPC_ENDPOINTS");
    }
}
