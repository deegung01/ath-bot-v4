//! Unified Arbitrum One (`42161`) execution hardening (M2 / R4).
//!
//! Connects EOA/EIP-7702 checks, allowlist validation, L1+L2 gas-aware quoting,
//! non-zero `amount_out_minimum` guard, ERC-20 `allowance` + `approve`, `verify_encoded_swap`,
//! `eth_call` simulation, `NonceLane`, single-attempt `send_raw_once`, and post-receipt
//! `balanceOf` reconciliation.

use std::fmt;
use std::time::Duration;

use alloy::primitives::{Address, B256, U256};

use crate::chain::allowlist::BroadcastAllowlist;
use crate::chain::gas_l1::{self, GasCostBreakdown};
use crate::chain::nonce::NonceLane;
use crate::chain::signer::{SignParams, Signer};
use crate::chain::types::{ChainReader, TokenSpec, TxReceipt, TxStatus, CHAIN_ID_ARBITRUM};
use crate::chain::wallet;
use crate::chain::writer::{send_raw_once, BroadcastAttempt, RawSender};
use crate::uniswap::encode::{
    compute_amount_out_minimum, encode_approve, encode_swap, require_nonzero_amount_out_minimum,
    verify_encoded_swap, SwapExpectation, SwapParams, TxRequest,
};
use crate::uniswap::quoter::{
    pick_best_quote_net_with_l1, quote_all_fee_tiers, validate_fee_tiers, BestQuote,
    GasAwarePickParams, LocalRoute,
};
use crate::uniswap::simulate::{assert_simulatable_swap, simulate_tx, SimOutcome};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArbitrumExecError {
    pub code: String,
    pub message: String,
}

impl ArbitrumExecError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for ArbitrumExecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for ArbitrumExecError {}

#[derive(Debug, Clone)]
pub struct ArbitrumSwapRequest {
    pub wallet: Address,
    pub router: Address,
    pub factory: Address,
    pub quoter: Address,
    pub token_in: TokenSpec,
    pub token_out: TokenSpec,
    pub fee_tiers: Vec<u32>,
    pub amount_in: U256,
    pub slippage_bps: i64,
    pub approve_cap: U256,
    pub eth_usd: f64,
    pub out_token_usd_per_unit: f64,
    pub max_fee_per_gas: u128,
    pub max_priority_fee_per_gas: u128,
    pub approval_gas_limit: u64,
    pub receipt_poll_attempts: usize,
    pub receipt_poll_interval: Duration,
}

#[derive(Debug, Clone)]
pub struct PreparedArbitrumSwap {
    pub wallet: Address,
    pub router: Address,
    pub token_in: Address,
    pub token_out: Address,
    pub best_quote: BestQuote,
    pub amount_in: U256,
    pub amount_out_minimum: U256,
    pub tx_request: TxRequest,
    pub expectation: SwapExpectation,
    pub gas_cost: GasCostBreakdown,
    pub approval_tx_hash: Option<B256>,
    pub allowance_after: U256,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArbitrumSwapExecution {
    pub tx_hash: B256,
    pub nonce: u64,
    pub raw_hash: Option<B256>,
    pub before_in: U256,
    pub before_out: U256,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalanceReconciliation {
    pub ok: bool,
    pub code: String,
    pub detail: String,
    pub delta_in: U256,
    pub delta_out: U256,
    pub after_in: U256,
    pub after_out: U256,
}

fn poll_receipt(
    reader: &dyn ChainReader,
    tx_hash: B256,
    attempts: usize,
    interval: Duration,
) -> Result<TxReceipt, ArbitrumExecError> {
    let max_attempts = attempts.max(1);
    for i in 0..max_attempts {
        let r = reader
            .get_tx_receipt(tx_hash)
            .map_err(|e| ArbitrumExecError::new("WALLET_READ_ERROR", e))?;
        if r.found && r.status.is_some() {
            return Ok(r);
        }
        if i + 1 < max_attempts && !interval.is_zero() {
            std::thread::sleep(interval);
        }
    }
    Ok(TxReceipt::default())
}

/// Preflight + quote + L1/L2 net selection + allowance/approve + verify + simulate + gas estimate.
pub fn prepare_arbitrum_swap(
    reader: &dyn ChainReader,
    signer: &dyn Signer,
    sender: &dyn RawSender,
    nonce_lane: &mut NonceLane,
    allowlist: &BroadcastAllowlist,
    req: &ArbitrumSwapRequest,
) -> Result<PreparedArbitrumSwap, ArbitrumExecError> {
    if allowlist.chain_id != CHAIN_ID_ARBITRUM {
        return Err(ArbitrumExecError::new(
            "TARGET_NOT_ALLOWED",
            format!(
                "allowlist chain_id {} != Arbitrum One ({CHAIN_ID_ARBITRUM})",
                allowlist.chain_id
            ),
        ));
    }
    if req.token_in.address == req.token_out.address {
        return Err(ArbitrumExecError::new(
            "INVALID_INTENT",
            format!(
                "token_in and token_out must differ ({})",
                req.token_in.address
            ),
        ));
    }
    if !req.token_in.tradable || !req.token_out.tradable {
        return Err(ArbitrumExecError::new(
            "ASSET_NOT_TRADABLE",
            "token_in or token_out has tradable=false in allowlist",
        ));
    }
    if req.amount_in == U256::ZERO {
        return Err(ArbitrumExecError::new(
            "BAD_AMOUNT",
            "amount_in must be > 0",
        ));
    }
    if signer.address() != req.wallet {
        return Err(ArbitrumExecError::new(
            "SIGNER_MISMATCH",
            format!(
                "signer {} does not match wallet {}",
                signer.address(),
                req.wallet
            ),
        ));
    }

    // 1. Reject EIP-7702 delegated accounts & contract wallets.
    wallet::assert_eoa(reader, req.wallet)
        .map_err(|e| ArbitrumExecError::new(e.code, e.message))?;

    // 2. Enforce broadcast target allowlist (SwapRouter02 only under E1).
    allowlist
        .check(req.router)
        .map_err(|e| ArbitrumExecError::new(e.code, e.detail))?;

    // 3. Validate fee tiers, quote all tiers, and pick best net of L1+L2 gas.
    validate_fee_tiers(&req.fee_tiers)
        .map_err(|e| ArbitrumExecError::new("QUOTE_ERROR", e))?;

    let quote_set = quote_all_fee_tiers(&LocalRoute {
        reader,
        factory: req.factory,
        quoter: req.quoter,
        token_in: &req.token_in,
        token_out: &req.token_out,
        fee_tiers: &req.fee_tiers,
        amount_in: req.amount_in,
    });

    let gas_price_wei = reader
        .get_gas_price()
        .map_err(|e| ArbitrumExecError::new("WALLET_READ_ERROR", e))?;
    let l1_base_fee_wei = gas_l1::read_l1_base_fee_wei(reader);

    let best = pick_best_quote_net_with_l1(
        &quote_set,
        &GasAwarePickParams {
            gas_price_wei,
            eth_usd: req.eth_usd,
            out_token_usd_per_unit: req.out_token_usd_per_unit,
        },
        l1_base_fee_wei,
    )
    .ok_or_else(|| {
        let code = quote_set
            .rejected
            .first()
            .map(|r| r.reason.as_str())
            .unwrap_or("NO_POOL");
        ArbitrumExecError::new(
            code,
            format!(
                "no valid Uniswap V3 quote across tiers {:?}: {:?}",
                req.fee_tiers, quote_set.rejected
            ),
        )
    })?;

    // 4. Compute and enforce non-zero amount_out_minimum.
    let amount_out_minimum = compute_amount_out_minimum(best.amount_out, req.slippage_bps)
        .map_err(|e| ArbitrumExecError::new("SLIPPAGE_TOO_HIGH", e))?;
    require_nonzero_amount_out_minimum(amount_out_minimum)
        .map_err(|e| ArbitrumExecError::new("ZERO_AMOUNT_OUT_MIN", e))?;

    // 5. ERC-20 allowance check + bounded approve if insufficient.
    let current_allowance = reader
        .get_allowance(req.token_in.address, req.wallet, req.router)
        .map_err(|e| ArbitrumExecError::new("WALLET_READ_ERROR", e))?;

    let mut approval_tx_hash = None;
    let mut allowance_after = current_allowance;
    if current_allowance < req.amount_in {
        if req.approve_cap == U256::ZERO {
            return Err(ArbitrumExecError::new(
                "APPROVAL_CAP_ZERO",
                "approve_cap == 0 when allowance is insufficient",
            ));
        }
        if req.approve_cap < req.amount_in {
            return Err(ArbitrumExecError::new(
                "APPROVAL_CAP_TOO_LOW",
                format!(
                    "approve_cap {} < amount_in {}",
                    req.approve_cap, req.amount_in
                ),
            ));
        }
        if req.approval_gas_limit < 21_000 {
            return Err(ArbitrumExecError::new(
                "APPROVAL_GAS_UNITS_TOO_LOW",
                format!("approval_gas_limit {} < 21000", req.approval_gas_limit),
            ));
        }

        let approve_tx = encode_approve(req.token_in.address, req.router, req.approve_cap);
        let nonce = nonce_lane
            .acquire(reader)
            .map_err(|e| ArbitrumExecError::new("NONCE_ERROR", e))?;

        let sign_params = SignParams {
            chain_id: allowlist.chain_id,
            nonce,
            gas: req.approval_gas_limit,
            max_fee_per_gas: req.max_fee_per_gas,
            max_priority_fee_per_gas: req.max_priority_fee_per_gas,
        };
        let signed = match signer.sign(&approve_tx, &sign_params) {
            Ok(s) => s,
            Err(e) => {
                nonce_lane.release(nonce, false);
                return Err(ArbitrumExecError::new("SIGN_ERROR", e));
            }
        };

        let mut attempt = BroadcastAttempt::new();
        let tx_hash = match send_raw_once(&mut attempt, sender, &signed.raw) {
            Ok(h) => {
                nonce_lane.release(nonce, true);
                h
            }
            Err(e) => {
                nonce_lane.release(nonce, true);
                return Err(ArbitrumExecError::new("BROADCAST_UNCERTAIN", e));
            }
        };
        approval_tx_hash = Some(tx_hash);

        let receipt = poll_receipt(
            reader,
            tx_hash,
            req.receipt_poll_attempts,
            req.receipt_poll_interval,
        )?;
        if !receipt.found {
            return Err(ArbitrumExecError::new(
                "APPROVE_NOT_CONFIRMED",
                format!("approve tx {tx_hash} receipt not found after polling"),
            ));
        }
        if receipt.status != Some(TxStatus::Success) {
            return Err(ArbitrumExecError::new(
                "APPROVAL_REVERTED",
                format!("approve tx {tx_hash} reverted on-chain"),
            ));
        }

        allowance_after = reader
            .get_allowance(req.token_in.address, req.wallet, req.router)
            .map_err(|e| ArbitrumExecError::new("WALLET_READ_ERROR", e))?;
        if allowance_after < req.amount_in {
            return Err(ArbitrumExecError::new(
                "INSUFFICIENT_ALLOWANCE_AFTER_APPROVE",
                format!(
                    "allowance after approve ({allowance_after}) < amount_in ({})",
                    req.amount_in
                ),
            ));
        }
    }

    // 6. Encode swap, decode & verify fields, assert simulatable, run eth_call simulation.
    let swap_params = SwapParams {
        token_in: req.token_in.address,
        token_out: req.token_out.address,
        fee: best.fee,
        recipient: req.wallet,
        amount_in: req.amount_in,
        amount_out_minimum,
        sqrt_price_limit_x96: None,
    };
    let tx_request = encode_swap(req.router, &swap_params)
        .map_err(|e| ArbitrumExecError::new("INVALID_TX", e))?;
    let expectation = SwapExpectation {
        router: req.router,
        wallet: req.wallet,
        token_in: req.token_in.address,
        token_out: req.token_out.address,
        fee: best.fee,
        amount_in: req.amount_in,
        amount_out_minimum,
    };
    let verify = verify_encoded_swap(&tx_request, &expectation);
    if !verify.ok {
        return Err(ArbitrumExecError::new(
            "VERIFY_ENCODED_FAILED",
            verify.problems.join("; "),
        ));
    }
    assert_simulatable_swap(&tx_request)
        .map_err(|e| ArbitrumExecError::new("INVALID_TX", e))?;

    match simulate_tx(reader, &tx_request, req.wallet, &[])
        .map_err(|e| ArbitrumExecError::new("SIMULATION_FAILED", e))?
    {
        SimOutcome::Success { .. } => {}
        SimOutcome::Revert { reason_code, raw } => {
            return Err(ArbitrumExecError::new(reason_code, raw));
        }
    }

    // 7. Measure real gas estimate + L1 data fee.
    let gas_cost = gas_l1::measure_gas_cost(
        reader,
        req.wallet,
        tx_request.to,
        &tx_request.data,
        tx_request.value,
        gas_price_wei,
        req.eth_usd,
    )
    .map_err(|e| ArbitrumExecError::new("GAS_LIMIT", e))?;

    Ok(PreparedArbitrumSwap {
        wallet: req.wallet,
        router: req.router,
        token_in: req.token_in.address,
        token_out: req.token_out.address,
        best_quote: best,
        amount_in: req.amount_in,
        amount_out_minimum,
        tx_request,
        expectation,
        gas_cost,
        approval_tx_hash,
        allowance_after,
    })
}

/// Snapshot pre-swap `balanceOf`, acquire nonce, sign EIP-1559 tx (§129 checked), and broadcast once.
pub fn execute_arbitrum_swap(
    reader: &dyn ChainReader,
    signer: &dyn Signer,
    sender: &dyn RawSender,
    nonce_lane: &mut NonceLane,
    attempt: &mut BroadcastAttempt,
    prepared: &PreparedArbitrumSwap,
    sign_params: &SignParams,
) -> Result<ArbitrumSwapExecution, ArbitrumExecError> {
    if attempt.attempted() {
        return Err(ArbitrumExecError::new(
            "BROADCAST_ALREADY_ATTEMPTED",
            format!(
                "swap broadcast already attempted (hash={:?}, err={:?})",
                attempt.hash(),
                attempt.error()
            ),
        ));
    }
    if signer.address() != prepared.wallet {
        return Err(ArbitrumExecError::new(
            "SIGNER_MISMATCH",
            "signer address mismatch on execute",
        ));
    }
    let verify = verify_encoded_swap(&prepared.tx_request, &prepared.expectation);
    if !verify.ok {
        return Err(ArbitrumExecError::new(
            "VERIFY_ENCODED_FAILED",
            verify.problems.join("; "),
        ));
    }
    assert_simulatable_swap(&prepared.tx_request)
        .map_err(|e| ArbitrumExecError::new("INVALID_TX", e))?;

    let before_in = reader
        .get_token_balance(prepared.token_in, prepared.wallet)
        .map_err(|e| ArbitrumExecError::new("WALLET_READ_ERROR", e))?;
    let before_out = reader
        .get_token_balance(prepared.token_out, prepared.wallet)
        .map_err(|e| ArbitrumExecError::new("WALLET_READ_ERROR", e))?;

    let nonce = nonce_lane
        .acquire(reader)
        .map_err(|e| ArbitrumExecError::new("NONCE_ERROR", e))?;
    let mut actual_params = sign_params.clone();
    actual_params.nonce = nonce;

    let signed = match signer.sign(&prepared.tx_request, &actual_params) {
        Ok(s) => s,
        Err(e) => {
            nonce_lane.release(nonce, false);
            return Err(ArbitrumExecError::new("SIGN_ERROR", e));
        }
    };

    let tx_hash = match send_raw_once(attempt, sender, &signed.raw) {
        Ok(h) => {
            nonce_lane.release(nonce, true);
            h
        }
        Err(e) => {
            nonce_lane.release(nonce, true);
            let code = if e.contains("BROADCAST_ALREADY_ATTEMPTED") && attempt.error().is_none() {
                "BROADCAST_ALREADY_ATTEMPTED"
            } else {
                "BROADCAST_UNCERTAIN"
            };
            return Err(ArbitrumExecError::new(code, e));
        }
    };

    Ok(ArbitrumSwapExecution {
        tx_hash,
        nonce,
        raw_hash: attempt.raw_hash(),
        before_in,
        before_out,
    })
}

/// Post-receipt ERC-20 `balanceOf` reconciliation verifying actual wallet deltas match receipt & min out.
#[allow(clippy::too_many_arguments)]
pub fn reconcile_arbitrum_balances(
    reader: &dyn ChainReader,
    wallet: Address,
    token_in: Address,
    token_out: Address,
    amount_in: U256,
    amount_out_minimum: U256,
    before_in: U256,
    before_out: U256,
    receipt: &TxReceipt,
) -> Result<BalanceReconciliation, ArbitrumExecError> {
    if !receipt.found || receipt.status.is_none() {
        return Ok(BalanceReconciliation {
            ok: false,
            code: "UNKNOWN_TX_STATE".to_string(),
            detail: "receipt missing or status unknown".to_string(),
            delta_in: U256::ZERO,
            delta_out: U256::ZERO,
            after_in: before_in,
            after_out: before_out,
        });
    }
    if receipt.status == Some(TxStatus::Reverted) {
        return Ok(BalanceReconciliation {
            ok: false,
            code: "TX_REVERTED".to_string(),
            detail: "swap transaction reverted on-chain".to_string(),
            delta_in: U256::ZERO,
            delta_out: U256::ZERO,
            after_in: before_in,
            after_out: before_out,
        });
    }

    let after_in = reader
        .get_token_balance(token_in, wallet)
        .map_err(|e| ArbitrumExecError::new("WALLET_READ_ERROR", e))?;
    let after_out = reader
        .get_token_balance(token_out, wallet)
        .map_err(|e| ArbitrumExecError::new("WALLET_READ_ERROR", e))?;

    let delta_in = before_in.saturating_sub(after_in);
    let delta_out = after_out.saturating_sub(before_out);

    if delta_in != amount_in || delta_out < amount_out_minimum {
        return Ok(BalanceReconciliation {
            ok: false,
            code: "BALANCE_MISMATCH".to_string(),
            detail: format!(
                "delta_in={delta_in} (expected {amount_in}), delta_out={delta_out} (min {amount_out_minimum})"
            ),
            delta_in,
            delta_out,
            after_in,
            after_out,
        });
    }

    Ok(BalanceReconciliation {
        ok: true,
        code: "RECONCILED".to_string(),
        detail: format!("verified delta_in={delta_in}, delta_out={delta_out}"),
        delta_in,
        delta_out,
        after_in,
        after_out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::gas_l1::ARB_GAS_INFO_ADDRESS;
    use crate::chain::mock::mock_reader;
    use crate::chain::signer::make_signer;
    use crate::chain::types::{Pricing, SimResult};
    use crate::uniswap::abis::{
        getPoolCall, liquidityCall, quoteExactInputSingleCall, quoteExactInputSingleReturn,
        QuoteExactInputSingleParams,
    };
    use alloy::primitives::address;
    use alloy::sol_types::SolCall;
    use std::cell::Cell;

    const USDT0: Address = address!("0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9");
    const WETH: Address = address!("0x82aF49447D8a07e3bd95BD0d56f35241523fBab1");
    const ROUTER: Address = address!("0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45");
    const FACTORY: Address = address!("0x1F98431c8aD98523631AE4a59f267346ea31F984");
    const QUOTER: Address = address!("0x61fFE014bA17989E743c5F6cB21bF9697530B21e");
    const POOL_500: Address = address!("0x641C00A822e8b671738d32a431a4Fb6074E5c79d");

    struct MockSender {
        calls: Cell<usize>,
        hash: B256,
        fail: bool,
    }

    impl RawSender for MockSender {
        fn send_raw_transaction(&self, _raw: &[u8]) -> Result<B256, String> {
            self.calls.set(self.calls.get() + 1);
            if self.fail {
                Err("rpc timeout".to_string())
            } else {
                Ok(self.hash)
            }
        }
    }

    fn pk_hex() -> String {
        format!("0x{}", "42".repeat(32))
    }

    fn allowlist() -> BroadcastAllowlist {
        BroadcastAllowlist {
            chain_id: CHAIN_ID_ARBITRUM,
            allowed: vec![ROUTER],
            not_a_broadcast_target: vec![],
        }
    }

    fn usdt_spec() -> TokenSpec {
        TokenSpec {
            key: "USDT0".into(),
            address: USDT0,
            decimals: 6,
            symbol: "USDT0".into(),
            tradable: true,
            pricing: Pricing::Usd,
        }
    }

    fn weth_spec() -> TokenSpec {
        TokenSpec {
            key: "WETH".into(),
            address: WETH,
            decimals: 18,
            symbol: "WETH".into(),
            tradable: true,
            pricing: Pricing::Eth,
        }
    }

    fn setup_quoted_reader(wallet: Address, allowance: U256, amount_in: U256, amount_out: U256) -> crate::chain::mock::MockChainReader {
        let get_pool_data = getPoolCall {
            tokenA: USDT0,
            tokenB: WETH,
            fee: crate::uniswap::encode::u24(500).unwrap(),
        }
        .abi_encode();
        let mut pool_ret = vec![0u8; 32];
        pool_ret[12..32].copy_from_slice(POOL_500.as_slice());

        let liq_data = liquidityCall {}.abi_encode();
        let mut liq_ret = vec![0u8; 32];
        liq_ret[31] = 100;

        let quote_data = quoteExactInputSingleCall {
            params: QuoteExactInputSingleParams {
                tokenIn: USDT0,
                tokenOut: WETH,
                amountIn: amount_in,
                fee: crate::uniswap::encode::u24(500).unwrap(),
                sqrtPriceLimitX96: alloy::primitives::Uint::<160, 3>::ZERO,
            },
        }
        .abi_encode();
        let quote_ret = quoteExactInputSingleCall::abi_encode_returns(&quoteExactInputSingleReturn {
            amountOut: amount_out,
            sqrtPriceX96After: alloy::primitives::Uint::<160, 3>::ZERO,
            initializedTicksCrossed: 1u32,
            gasEstimate: U256::from(94_169u64),
        });

        let l1_word = U256::from(1_000_000_000u64).to_be_bytes::<32>().to_vec();

        mock_reader()
            .with_code(wallet, Some(Vec::new()))
            .with_nonce(wallet, 5)
            .with_allowance(USDT0, wallet, ROUTER, allowance)
            .with_token_balance(USDT0, wallet, U256::from(10_000_000u64))
            .with_token_balance(WETH, wallet, U256::from(1_000_000u64))
            .with_call_exact(FACTORY, get_pool_data, pool_ret)
            .with_call_exact(POOL_500, liq_data, liq_ret)
            .with_call_exact(QUOTER, quote_data, quote_ret)
            .with_call(ARB_GAS_INFO_ADDRESS, l1_word)
            .with_simulate_default(SimResult::success(vec![0x01]))
            .with_estimate_gas_default(140_000)
    }

    fn base_request(wallet: Address, amount_in: U256) -> ArbitrumSwapRequest {
        ArbitrumSwapRequest {
            wallet,
            router: ROUTER,
            factory: FACTORY,
            quoter: QUOTER,
            token_in: usdt_spec(),
            token_out: weth_spec(),
            fee_tiers: vec![500],
            amount_in,
            slippage_bps: 50,
            approve_cap: amount_in,
            eth_usd: 2500.0,
            out_token_usd_per_unit: 2500.0,
            max_fee_per_gas: 100_000_000,
            max_priority_fee_per_gas: 1_000_000,
            approval_gas_limit: 60_000,
            receipt_poll_attempts: 1,
            receipt_poll_interval: Duration::ZERO,
        }
    }

    #[test]
    fn eip7702_wallet_is_rejected() {
        let signer = make_signer(&pk_hex()).unwrap();
        let wallet = signer.address();
        let mut code = vec![0xef, 0x01, 0x00];
        code.extend_from_slice(&[0x11u8; 20]);
        let reader = mock_reader().with_code(wallet, Some(code));
        let sender = MockSender {
            calls: Cell::new(0),
            hash: B256::repeat_byte(0xaa),
            fail: false,
        };
        let mut lane = NonceLane::new(wallet);
        let req = base_request(wallet, U256::from(1_000_000u64));
        let err = prepare_arbitrum_swap(&reader, &signer, &sender, &mut lane, &allowlist(), &req)
            .unwrap_err();
        assert_eq!(err.code, "NOT_AN_EOA");
    }

    #[test]
    fn zero_amount_out_minimum_is_rejected() {
        let signer = make_signer(&pk_hex()).unwrap();
        let wallet = signer.address();
        let amount_in = U256::from(1_000_000u64);
        // amount_out = 1 with 50 bps slippage -> floor(1 * 9950 / 10000) == 0 -> must reject!
        let reader = setup_quoted_reader(wallet, amount_in, amount_in, U256::from(1u64));
        let sender = MockSender {
            calls: Cell::new(0),
            hash: B256::repeat_byte(0xaa),
            fail: false,
        };
        let mut lane = NonceLane::new(wallet);
        let req = base_request(wallet, amount_in);
        let err = prepare_arbitrum_swap(&reader, &signer, &sender, &mut lane, &allowlist(), &req)
            .unwrap_err();
        assert_eq!(err.code, "ZERO_AMOUNT_OUT_MIN");
    }

    #[test]
    fn prepare_executes_approve_when_allowance_insufficient_and_rechecks() {
        let signer = make_signer(&pk_hex()).unwrap();
        let wallet = signer.address();
        let amount_in = U256::from(3_700_000u64);
        let approve_hash = B256::repeat_byte(0x11);

        // Allowance = 0 initially -> after approve, mock still returns 0 -> must fail INSUFFICIENT_ALLOWANCE_AFTER_APPROVE!
        let reader_bad = setup_quoted_reader(wallet, U256::ZERO, amount_in, U256::from(1_440_000_000_000_000u64))
            .with_receipt(
                approve_hash,
                TxReceipt {
                    found: true,
                    status: Some(TxStatus::Success),
                    block_number: Some(10),
                },
            );
        let sender = MockSender {
            calls: Cell::new(0),
            hash: approve_hash,
            fail: false,
        };
        let mut lane = NonceLane::new(wallet);
        let req = base_request(wallet, amount_in);
        let err = prepare_arbitrum_swap(&reader_bad, &signer, &sender, &mut lane, &allowlist(), &req)
            .unwrap_err();
        assert_eq!(err.code, "INSUFFICIENT_ALLOWANCE_AFTER_APPROVE");
        assert_eq!(sender.calls.get(), 1);

        // Reverted approval -> APPROVAL_REVERTED
        let reader_rev = setup_quoted_reader(wallet, U256::ZERO, amount_in, U256::from(1_440_000_000_000_000u64))
            .with_receipt(
                approve_hash,
                TxReceipt {
                    found: true,
                    status: Some(TxStatus::Reverted),
                    block_number: Some(10),
                },
            );
        let mut lane2 = NonceLane::new(wallet);
        let err_rev =
            prepare_arbitrum_swap(&reader_rev, &signer, &sender, &mut lane2, &allowlist(), &req)
                .unwrap_err();
        assert_eq!(err_rev.code, "APPROVAL_REVERTED");
    }

    #[test]
    fn full_arbitrum_prepare_execute_and_balance_reconciliation() {
        let signer = make_signer(&pk_hex()).unwrap();
        let wallet = signer.address();
        let amount_in = U256::from(3_700_000u64);
        let quoted_out = U256::from(1_440_000_000_000_000u64);
        let reader = setup_quoted_reader(wallet, amount_in, amount_in, quoted_out);
        let sender = MockSender {
            calls: Cell::new(0),
            hash: B256::repeat_byte(0xbb),
            fail: false,
        };
        let mut lane = NonceLane::new(wallet);
        let req = base_request(wallet, amount_in);

        let prepared =
            prepare_arbitrum_swap(&reader, &signer, &sender, &mut lane, &allowlist(), &req)
                .unwrap();
        assert!(prepared.gas_cost.l1_usd > 0.0);
        assert!(prepared.amount_out_minimum > U256::ZERO);

        let mut attempt = BroadcastAttempt::new();
        let sign_params = SignParams {
            chain_id: CHAIN_ID_ARBITRUM,
            nonce: 0,
            gas: 200_000,
            max_fee_per_gas: 100_000_000,
            max_priority_fee_per_gas: 1_000_000,
        };
        let exec = execute_arbitrum_swap(
            &reader,
            &signer,
            &sender,
            &mut lane,
            &mut attempt,
            &prepared,
            &sign_params,
        )
        .unwrap();
        assert_eq!(exec.nonce, 5);
        assert_eq!(sender.calls.get(), 1);

        // Single-attempt guard blocks second execution on same attempt.
        let second = execute_arbitrum_swap(
            &reader,
            &signer,
            &sender,
            &mut lane,
            &mut attempt,
            &prepared,
            &sign_params,
        )
        .unwrap_err();
        assert_eq!(second.code, "BROADCAST_ALREADY_ATTEMPTED");
        assert_eq!(sender.calls.get(), 1);

        // Reconciliation succeeds when balances reflect expected fill.
        let after_reader = mock_reader()
            .with_token_balance(USDT0, wallet, exec.before_in - amount_in)
            .with_token_balance(WETH, wallet, exec.before_out + prepared.amount_out_minimum);
        let ok_rec = reconcile_arbitrum_balances(
            &after_reader,
            wallet,
            USDT0,
            WETH,
            amount_in,
            prepared.amount_out_minimum,
            exec.before_in,
            exec.before_out,
            &TxReceipt {
                found: true,
                status: Some(TxStatus::Success),
                block_number: Some(42),
            },
        )
        .unwrap();
        assert!(ok_rec.ok);
        assert_eq!(ok_rec.code, "RECONCILED");

        // Shortfall in output -> BALANCE_MISMATCH.
        let short_reader = mock_reader()
            .with_token_balance(USDT0, wallet, exec.before_in - amount_in)
            .with_token_balance(WETH, wallet, exec.before_out + U256::from(1u64));
        let bad_rec = reconcile_arbitrum_balances(
            &short_reader,
            wallet,
            USDT0,
            WETH,
            amount_in,
            prepared.amount_out_minimum,
            exec.before_in,
            exec.before_out,
            &TxReceipt {
                found: true,
                status: Some(TxStatus::Success),
                block_number: Some(42),
            },
        )
        .unwrap();
        assert!(!bad_rec.ok);
        assert_eq!(bad_rec.code, "BALANCE_MISMATCH");
    }

    #[test]
    fn prepare_rejects_wrong_chain_id_and_identical_tokens() {
        let signer = make_signer(&pk_hex()).unwrap();
        let wallet = signer.address();
        let reader = mock_reader().with_code(wallet, Some(Vec::new()));
        let sender = MockSender {
            calls: Cell::new(0),
            hash: B256::repeat_byte(0xcc),
            fail: false,
        };
        let mut lane = NonceLane::new(wallet);
        let req = base_request(wallet, U256::from(1_000_000u64));

        let mut bad_chain = allowlist();
        bad_chain.chain_id = 1;
        let err_chain =
            prepare_arbitrum_swap(&reader, &signer, &sender, &mut lane, &bad_chain, &req)
                .unwrap_err();
        assert_eq!(err_chain.code, "TARGET_NOT_ALLOWED");

        let mut same_tok = base_request(wallet, U256::from(1_000_000u64));
        same_tok.token_out = usdt_spec();
        let err_same =
            prepare_arbitrum_swap(&reader, &signer, &sender, &mut lane, &allowlist(), &same_tok)
                .unwrap_err();
        assert_eq!(err_same.code, "INVALID_INTENT");
    }

    #[test]
    fn duplicate_execute_after_uncertain_broadcast_returns_already_attempted_without_burning_nonce()
    {
        let signer = make_signer(&pk_hex()).unwrap();
        let wallet = signer.address();
        let amount_in = U256::from(3_700_000u64);
        let quoted_out = U256::from(1_440_000_000_000_000u64);
        let reader = setup_quoted_reader(wallet, amount_in, amount_in, quoted_out);
        let sender = MockSender {
            calls: Cell::new(0),
            hash: B256::repeat_byte(0xdd),
            fail: true,
        };
        let mut lane = NonceLane::new(wallet);
        let req = base_request(wallet, amount_in);
        let prepared =
            prepare_arbitrum_swap(&reader, &signer, &sender, &mut lane, &allowlist(), &req)
                .unwrap();

        let mut attempt = BroadcastAttempt::new();
        let sign_params = SignParams {
            chain_id: CHAIN_ID_ARBITRUM,
            nonce: 0,
            gas: 200_000,
            max_fee_per_gas: 100_000_000,
            max_priority_fee_per_gas: 1_000_000,
        };

        let first = execute_arbitrum_swap(
            &reader,
            &signer,
            &sender,
            &mut lane,
            &mut attempt,
            &prepared,
            &sign_params,
        )
        .unwrap_err();
        assert_eq!(first.code, "BROADCAST_UNCERTAIN");
        assert!(attempt.attempted());
        assert_eq!(sender.calls.get(), 1);
        let nonce_before = lane.expected();
        assert_eq!(nonce_before, Some(6));

        let calls_before = sender.calls.get();
        let second = execute_arbitrum_swap(
            &reader,
            &signer,
            &sender,
            &mut lane,
            &mut attempt,
            &prepared,
            &sign_params,
        )
        .unwrap_err();
        assert_eq!(second.code, "BROADCAST_ALREADY_ATTEMPTED");
        assert_eq!(lane.expected(), nonce_before);
        assert!(!lane.has_in_flight());
        assert_eq!(sender.calls.get() - calls_before, 0);
    }
}
