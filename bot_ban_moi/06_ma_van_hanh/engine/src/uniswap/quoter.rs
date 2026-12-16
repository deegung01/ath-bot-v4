//! Đọc giá bằng Route A (E1): `UniswapV3Factory.getPool` + `QuoterV2.quoteExactInputSingle`.
//! Port `argx/src/uniswap/quoter.ts` + "LOCAL ADAPTER CONTRACT" bước 1–2 của spec Part B.
//!
//! **KHÔNG API, KHÔNG khoá Uniswap.** Mọi thứ đi qua `eth_call` (đọc) trên một RPC Arbitrum.
//!
//! ## Vì sao chọn pool theo NET SAU GAS, không theo `amountOut` thô
//! Đo THẬT ngày 2026-10-07: pool 0,01% cho `amountOut` cao hơn **507.068.531.522 wei WETH (~$0,0014)**
//! nhưng tốn thêm **38.755 gas (~$0,0021)** so với pool 0,05%. Chọn thô sẽ chọn ĐÚNG pool ĐẮT HƠN.
//! Đây là lỗi do dữ liệu thật bắt được, không phải suy luận — nên nó ở lại thành test có răng.

use alloy::primitives::{Address, U256};
use alloy::sol_types::SolCall;

use crate::chain::types::{ChainReader, TokenSpec};
use crate::uniswap::abis::{
    getPoolCall, liquidityCall, pool_reject, quoteExactInputSingleCall, QuoteExactInputSingleParams,
};

/// Kết quả thô của một lời gọi QuoterV2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuoteRaw {
    pub amount_out: U256,
    /// `QuoterV2.gasEstimate` — gas của lần MÔ PHỎNG quote, **KHÔNG** phải chi phí tx thật
    /// (thiếu 21.000 gas nội tại + overhead router + phí L1; xem `chain/gas_l1.rs`).
    pub gas_estimate: U256,
    pub ticks_crossed: u32,
}

/// Một quote của một fee tier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TierQuote {
    pub fee: u32,
    pub pool: Address,
    pub amount_in: U256,
    pub amount_out: U256,
    pub gas_estimate: U256,
    pub ticks_crossed: u32,
}

/// Một fee tier bị TỪ CHỐI — luôn kèm mã (§108: mọi từ chối có mã).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TierRejection {
    pub fee: u32,
    pub reason: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuoteSet {
    pub token_in: TokenSpec,
    pub token_out: TokenSpec,
    pub quotes: Vec<TierQuote>,
    pub rejected: Vec<TierRejection>,
}

/// Quote đã chọn + giá thực thi (chuỗi thập phân — KHÔNG dùng float cho tiền).
#[derive(Debug, Clone, PartialEq)]
pub struct BestQuote {
    pub fee: u32,
    pub pool: Address,
    pub amount_in: U256,
    pub amount_out: U256,
    pub gas_estimate: U256,
    pub ticks_crossed: u32,
    pub exec_price: String,
    pub decimals_in: u8,
    pub decimals_out: u8,
}

/// Gọi QuoterV2 cho MỘT fee tier. Không API, không khoá.
///
/// QuoterV2 là một hàm **không view** (nó revert nội bộ để trả dữ liệu) nên phải gọi bằng `eth_call`
/// — vẫn là ĐỌC, không tạo giao dịch, không tiêu gas.
pub fn quote_single(
    reader: &dyn ChainReader,
    quoter: Address,
    token_in: Address,
    token_out: Address,
    fee: u32,
    amount_in: U256,
) -> Result<QuoteRaw, String> {
    let params = QuoteExactInputSingleParams {
        tokenIn: token_in,
        tokenOut: token_out,
        amountIn: amount_in,
        fee: crate::uniswap::encode::u24(fee)?,
        sqrtPriceLimitX96: alloy::primitives::Uint::<160, 3>::ZERO,
    };
    let data = quoteExactInputSingleCall { params }.abi_encode();
    let raw = reader.call(quoter, &data)?;
    // `eth_call` trả về OUTPUT thuần (không kèm selector) ⇒ phải giải mã theo outputs của ABI.
    if raw.is_empty() || raw.len() < 32 * 4 {
        return Err(format!(
            "QUOTE_DECODE_ERROR: quoter trả về {}",
            if raw.is_empty() {
                "rỗng".to_string()
            } else {
                format!("{} bytes", raw.len())
            }
        ));
    }
    let out = quoteExactInputSingleCall::abi_decode_returns(&raw)
        .map_err(|e| format!("QUOTE_DECODE_ERROR: không giải mã được output của quoter ({e})"))?;
    Ok(QuoteRaw {
        amount_out: out.amountOut,
        gas_estimate: out.gasEstimate,
        // `uint32` của ABI được `sol!` ánh xạ thành `u32` sẵn (không phải Uint<32,1>).
        ticks_crossed: out.initializedTicksCrossed,
    })
}

/// `UniswapV3Factory.getPool(tokenA, tokenB, fee)` — trả `Address::ZERO` nếu pool không tồn tại.
pub fn factory_get_pool(
    reader: &dyn ChainReader,
    factory: Address,
    token_a: Address,
    token_b: Address,
    fee: u32,
) -> Result<Address, String> {
    let data = getPoolCall {
        tokenA: token_a,
        tokenB: token_b,
        fee: crate::uniswap::encode::u24(fee)?,
    }
    .abi_encode();
    let raw = reader.call(factory, &data)?;
    if raw.len() < 32 {
        return Err(format!(
            "POOL_DECODE_ERROR: factory trả về {} bytes",
            raw.len()
        ));
    }
    // Hàm trả MỘT giá trị KHÔNG đặt tên ⇒ `sol!` trả thẳng kiểu đó (không phải struct có field `pool`).
    getPoolCall::abi_decode_returns(&raw).map_err(|e| format!("POOL_DECODE_ERROR: {e}"))
}

/// `pool.liquidity()` — chỉ đọc để biết pool có dùng được không.
pub fn pool_liquidity(reader: &dyn ChainReader, pool: Address) -> Result<U256, String> {
    let raw = reader.call(pool, &liquidityCall {}.abi_encode())?;
    if raw.len() < 32 {
        return Err(format!("LIQUIDITY_DECODE_ERROR: {} bytes", raw.len()));
    }
    liquidityCall::abi_decode_returns(&raw)
        .map(|v| U256::from(v))
        .map_err(|e| format!("LIQUIDITY_DECODE_ERROR: {e}"))
}

/// Tham số của tuyến local (E1). Gom lại để không truyền 8 đối số rời.
pub struct LocalRoute<'a> {
    pub reader: &'a dyn ChainReader,
    pub factory: Address,
    pub quoter: Address,
    pub token_in: &'a TokenSpec,
    pub token_out: &'a TokenSpec,
    pub fee_tiers: &'a [u32],
    pub amount_in: U256,
}

/// Fee tier hợp lệ (khớp `config/load.ts:349-357`: chỉ nhận 100/500/3000/10000).
pub const ALLOWED_FEE_TIERS: [u32; 4] = [100, 500, 3000, 10_000];

/// Kiểm danh sách fee tier của cấu hình. Rỗng ⇒ từ chối (không có pool nào để thử).
pub fn validate_fee_tiers(tiers: &[u32]) -> Result<(), String> {
    if tiers.is_empty() {
        return Err("V3_FEE_TIERS_TO_TRY rỗng: không có pool nào để thử".to_string());
    }
    for t in tiers {
        if !ALLOWED_FEE_TIERS.contains(t) {
            return Err(format!(
                "V3_FEE_TIERS_TO_TRY có fee tier lạ \"{t}\" (chỉ nhận 100/500/3000/10000)"
            ));
        }
    }
    Ok(())
}

/// Bước 1 của LOCAL ADAPTER CONTRACT: mọi fee tier được cấu hình phải được THỬ và có kết luận
/// (quote hoặc từ chối kèm mã). Không bao giờ bỏ im lặng một tier.
pub fn quote_all_fee_tiers(r: &LocalRoute<'_>) -> QuoteSet {
    let mut quotes = Vec::new();
    let mut rejected = Vec::new();
    for &fee in r.fee_tiers {
        match factory_get_pool(
            r.reader,
            r.factory,
            r.token_in.address,
            r.token_out.address,
            fee,
        ) {
            Err(e) => rejected.push(TierRejection {
                fee,
                reason: pool_reject::NO_POOL.to_string(),
                detail: format!("gọi getPool lỗi: {e}"),
            }),
            Ok(pool) if pool == Address::ZERO => rejected.push(TierRejection {
                fee,
                reason: pool_reject::NO_POOL.to_string(),
                detail: format!("factory không có pool cho fee {fee}"),
            }),
            Ok(pool) => match pool_liquidity(r.reader, pool) {
                Err(e) => rejected.push(TierRejection {
                    fee,
                    reason: pool_reject::QUOTE_REVERTED.to_string(),
                    detail: format!("đọc liquidity lỗi: {e}"),
                }),
                Ok(liq) if liq == U256::ZERO => rejected.push(TierRejection {
                    fee,
                    reason: pool_reject::ZERO_LIQUIDITY.to_string(),
                    detail: format!("pool {pool} có liquidity = 0"),
                }),
                Ok(_) => {
                    match quote_single(
                        r.reader,
                        r.quoter,
                        r.token_in.address,
                        r.token_out.address,
                        fee,
                        r.amount_in,
                    ) {
                        Err(e) => rejected.push(TierRejection {
                            fee,
                            reason: pool_reject::QUOTE_REVERTED.to_string(),
                            detail: e,
                        }),
                        Ok(q) if q.amount_out == U256::ZERO => rejected.push(TierRejection {
                            fee,
                            reason: pool_reject::BAD_AMOUNT.to_string(),
                            detail: "quoter trả amountOut = 0".to_string(),
                        }),
                        Ok(q) => quotes.push(TierQuote {
                            fee,
                            pool,
                            amount_in: r.amount_in,
                            amount_out: q.amount_out,
                            gas_estimate: q.gas_estimate,
                            ticks_crossed: q.ticks_crossed,
                        }),
                    }
                }
            },
        }
    }
    QuoteSet {
        token_in: r.token_in.clone(),
        token_out: r.token_out.clone(),
        quotes,
        rejected,
    }
}

/// Chọn quote tốt nhất theo `amountOut` lớn nhất; bằng nhau thì chọn fee THẤP hơn (rẻ hơn khi thoát).
pub fn pick_best_quote(qs: &QuoteSet) -> Option<BestQuote> {
    let sorted = sort_quotes(qs, |q| q.amount_out);
    sorted.first().map(|best| best_quote(qs, best))
}

/// Tham số cho phép chọn theo giá trị ròng.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GasAwarePickParams {
    pub gas_price_wei: U256,
    pub eth_usd: f64,
    /// Giá USD của 1 đơn vị tokenOut (WETH → `eth_usd`; stablecoin → 1).
    pub out_token_usd_per_unit: f64,
}

/// Chọn quote theo **giá trị ròng = amountOut − chi phí gas** (§61, hợp đồng adapter bước 2).
pub fn pick_best_quote_net(qs: &QuoteSet, p: &GasAwarePickParams) -> Option<BestQuote> {
    let mut scored: Vec<(TierQuote, U256)> = qs
        .quotes
        .iter()
        .map(|q| {
            let usd = gas_cost_usd(q.gas_estimate, p.gas_price_wei, p.eth_usd);
            let gas_in_out_units = if p.out_token_usd_per_unit > 0.0 {
                usd_to_out_units(usd, p.out_token_usd_per_unit, qs.token_out.decimals)
            } else {
                U256::ZERO
            };
            let net = if q.amount_out > gas_in_out_units {
                q.amount_out - gas_in_out_units
            } else {
                U256::ZERO
            };
            (q.clone(), net)
        })
        .collect();
    scored.sort_by(|a, b| {
        if a.1 == b.1 {
            a.0.fee.cmp(&b.0.fee)
        } else {
            b.1.cmp(&a.1)
        }
    });
    scored.first().map(|(best, _)| best_quote(qs, best))
}

/// Arbitrum L1+L2-aware fee-tier selection using `ArbGasInfo` L1 base fee and `TX_OVERHEAD_GAS_UNITS`.
pub fn pick_best_quote_net_with_l1(
    qs: &QuoteSet,
    p: &GasAwarePickParams,
    l1_base_fee_wei: Option<U256>,
) -> Option<BestQuote> {
    let mut scored: Vec<(TierQuote, U256)> = qs
        .quotes
        .iter()
        .map(|q| {
            let quote_units = if q.gas_estimate.bit_len() > 128 {
                u128::MAX
            } else {
                q.gas_estimate.to::<u128>()
            };
            let breakdown = crate::chain::gas_l1::cost_from_quote(
                quote_units,
                p.gas_price_wei,
                p.eth_usd,
                l1_base_fee_wei,
                crate::gas::L1_GAS_UNITS_PER_SWAP,
            );
            let gas_in_out_units = if p.out_token_usd_per_unit > 0.0 {
                usd_to_out_units(
                    breakdown.total_usd,
                    p.out_token_usd_per_unit,
                    qs.token_out.decimals,
                )
            } else {
                U256::ZERO
            };
            let net = q.amount_out.saturating_sub(gas_in_out_units);
            (q.clone(), net)
        })
        .collect();
    scored.sort_by(|a, b| {
        if a.1 == b.1 {
            a.0.fee.cmp(&b.0.fee)
        } else {
            b.1.cmp(&a.1)
        }
    });
    scored.first().map(|(best, _)| best_quote(qs, best))
}

fn sort_quotes<F: Fn(&TierQuote) -> U256>(qs: &QuoteSet, key: F) -> Vec<&TierQuote> {
    let mut v: Vec<&TierQuote> = qs.quotes.iter().collect();
    // ỔN ĐỊNH như `Array.prototype.sort` của TS (bản TS cũng sort theo `amountOut` giảm dần).
    v.sort_by(|a, b| {
        let (ka, kb) = (key(a), key(b));
        if ka == kb {
            a.fee.cmp(&b.fee)
        } else {
            kb.cmp(&ka)
        }
    });
    v
}

fn best_quote(qs: &QuoteSet, q: &TierQuote) -> BestQuote {
    BestQuote {
        fee: q.fee,
        pool: q.pool,
        amount_in: q.amount_in,
        amount_out: q.amount_out,
        gas_estimate: q.gas_estimate,
        ticks_crossed: q.ticks_crossed,
        exec_price: exec_price_str(
            qs.token_in.decimals,
            qs.token_out.decimals,
            q.amount_in,
            q.amount_out,
        )
        .unwrap_or_else(|_| String::from("0")),
        decimals_in: qs.token_in.decimals,
        decimals_out: qs.token_out.decimals,
    }
}

/// Chi phí gas của MỘT quote quy ra USD — **một bản duy nhất** của phép tính
/// (`Number(gasUnits × gasPriceWei) / 1e18 × ethUsd`, đúng như bản TS).
pub fn gas_cost_usd(gas_units: U256, gas_price_wei: U256, eth_usd: f64) -> f64 {
    u256_to_f64(gas_units * gas_price_wei) / 1e18 * eth_usd
}

/// Đổi một khoản USD thành "đơn vị tokenOut thô": `round(usd / giá_1_đơn_vị × 10^decimals)`.
///
/// Bản TS dùng `BigInt(Math.round(…))`; JS ném `RangeError` khi ra `NaN`. Ở đây giá trị không hữu hạn
/// ⇒ 0 (KHÔNG cộng phí gas vào số trừ, tức là bất lợi cho pool đắt gas — fail theo hướng BẢO THỦ về
/// phía "đừng trừ bừa"). Ghi rõ ở notes §5 để P9-5 không tưởng là lệch.
pub fn usd_to_out_units(usd: f64, out_token_usd_per_unit: f64, decimals_out: u8) -> U256 {
    let scaled = (usd / out_token_usd_per_unit) * 10f64.powi(i32::from(decimals_out));
    if !scaled.is_finite() || scaled <= 0.0 {
        return U256::ZERO;
    }
    let rounded = scaled.round();
    if rounded >= u128::MAX as f64 {
        return U256::from(u128::MAX);
    }
    U256::from(rounded as u128)
}

/// Giá thực thi dạng CHUỖI, không dùng float cho tiền. Port `execPriceStr`.
///
/// Bản TS dùng `BigInt` vô hạn; `U256` thì hữu hạn ⇒ trả `Err` khi TRÀN thay vì âm thầm bọc vòng.
/// Người gọi coi `Err` là "không tính được giá" (fail-closed), không phải một con số.
pub fn exec_price_str(
    in_dec: u8,
    out_dec: u8,
    amount_in: U256,
    amount_out: U256,
) -> Result<String, String> {
    if amount_in == U256::ZERO {
        return Ok("0".to_string());
    }
    let scale = U256::from(10u64).pow(U256::from(18u64));
    let num = amount_out
        .checked_mul(U256::from(10u64).pow(U256::from(u64::from(in_dec))))
        .and_then(|v| v.checked_mul(scale))
        .ok_or_else(|| "execPrice: tràn uint256 khi nhân (giá trị quote bất thường)".to_string())?;
    let den = amount_in
        .checked_mul(U256::from(10u64).pow(U256::from(u64::from(out_dec))))
        .ok_or_else(|| "execPrice: tràn uint256 ở mẫu số".to_string())?;
    if den == U256::ZERO {
        return Err("execPrice: mẫu số 0".to_string());
    }
    let q = num / den;
    let int_part = q / scale;
    let frac = q % scale;
    Ok(format!("{int_part}.{frac:0>18}"))
}

/// `entryQuoteCostBps` theo §61: `(execPrice − mid)/mid × 1e4`.
///
/// Dấu: chiều BUY — trả NHIỀU hơn mid ⇒ dương (chi phí). Giá vô lệ ⇒ `NaN`, **không đoán**.
pub fn quote_cost_bps(exec_price: &str, mid_price: f64) -> f64 {
    let exec = exec_price.parse::<f64>().unwrap_or(f64::NAN);
    if !exec.is_finite() || exec <= 0.0 || !mid_price.is_finite() || mid_price <= 0.0 {
        return f64::NAN;
    }
    ((exec - mid_price) / mid_price) * 10_000.0
}

/// Chiều SELL: nhận ÍT hơn mid ⇒ dương.
pub fn quote_cost_bps_sell(exec_price: &str, mid_price: f64) -> f64 {
    let buy = quote_cost_bps(exec_price, mid_price);
    if buy.is_nan() {
        buy
    } else {
        -buy
    }
}

/// `U256 → f64` như `Number(bigint)` của JS (đúng nhất có thể trong ~1 ulp).
/// Không dùng chuyển đổi bit của ruint để tránh phụ thuộc trait nội bộ; chuỗi thập phân là đường ổn định.
pub fn u256_to_f64(v: U256) -> f64 {
    v.to_string().parse::<f64>().unwrap_or(f64::INFINITY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::mock::{mock_reader, MockChainReader};
    use alloy::primitives::address;

    const USDT0: Address = address!("0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9");
    const WETH: Address = address!("0x82aF49447D8a07e3bd95BD0d56f35241523fBab1");
    const QUOTER: Address = address!("0x61fFE014bA17989E743c5F6cB21bF9697530B21e");
    const FACTORY: Address = address!("0x1F98431c8aD98523631AE4a59f267346ea31F984");
    const POOL_500: Address = address!("0x641C00A822e8b671738d32a431a4Fb6074E5c79d");
    /// Pool fee 0,01% (mock): tồn tại nhưng `liquidity() = 0` ⇒ phải bị từ chối kèm mã ZERO_LIQUIDITY.
    const POOL_100: Address = address!("0xC6962004f452bE9203591991D15f6b388e09E8D0");

    fn spec_in() -> TokenSpec {
        TokenSpec {
            key: "USDT0".into(),
            address: USDT0,
            decimals: 6,
            symbol: "USDT0".into(),
            tradable: true,
            pricing: crate::chain::types::Pricing::Usd,
        }
    }

    fn spec_out() -> TokenSpec {
        TokenSpec {
            key: "WETH".into(),
            address: WETH,
            decimals: 18,
            symbol: "WETH".into(),
            tradable: true,
            pricing: crate::chain::types::Pricing::Eth,
        }
    }

    /// Mã hoá kết quả QuoterV2 y như thật: (amountOut, sqrtPriceX96After, ticksCrossed, gasEstimate)
    /// = 4 word 32 byte big-endian canh PHẢI. Viết thẳng word để test ĐỘC LẬP với bộ mã hoá của code.
    fn quoter_return(amount_out: U256, gas: U256, ticks: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity(128);
        out.extend_from_slice(&amount_out.to_be_bytes::<32>());
        out.extend_from_slice(&U256::from(1u64).to_be_bytes::<32>()); // sqrtPriceX96After
        out.extend_from_slice(&U256::from(ticks).to_be_bytes::<32>()); // initializedTicksCrossed
        out.extend_from_slice(&gas.to_be_bytes::<32>()); // gasEstimate
        out
    }

    fn mk(fee: u32, out: u128) -> TierQuote {
        TierQuote {
            fee,
            pool: POOL_500,
            amount_in: U256::from(3_700_000u64),
            amount_out: U256::from(out),
            gas_estimate: U256::from(94_169u64),
            ticks_crossed: 0,
        }
    }

    fn qs(quotes: Vec<TierQuote>) -> QuoteSet {
        QuoteSet {
            token_in: spec_in(),
            token_out: spec_out(),
            quotes,
            rejected: Vec::new(),
        }
    }

    // ─────────────────────────── quoteSingle ───────────────────────────

    #[test]
    fn giai_ma_dung_ket_qua_quoter_va_khong_can_api_key() {
        let r = MockChainReader::new().with_call(
            QUOTER,
            quoter_return(
                U256::from(1_442_728_696_004_279u128),
                U256::from(94_169u64),
                2,
            ),
        );
        let q = quote_single(&r, QUOTER, USDT0, WETH, 500, U256::from(3_700_000u64)).unwrap();
        assert_eq!(q.amount_out, U256::from(1_442_728_696_004_279u128));
        assert_eq!(q.gas_estimate, U256::from(94_169u64));
        assert_eq!(q.ticks_crossed, 2);
    }

    #[test]
    fn quoter_tra_du_lieu_rong_thi_loi_ro_rang_khong_doan_bua() {
        let r = MockChainReader::new().with_call(QUOTER, Vec::new());
        let e = quote_single(&r, QUOTER, USDT0, WETH, 500, U256::from(1u64)).unwrap_err();
        assert!(e.contains("QUOTE_DECODE_ERROR"), "{e}");
        assert!(e.contains("rỗng"), "{e}");
    }

    #[test]
    fn quoter_tra_du_lieu_qua_ngan_cung_la_loi() {
        let r = MockChainReader::new().with_call(QUOTER, vec![0u8; 64]);
        let e = quote_single(&r, QUOTER, USDT0, WETH, 500, U256::from(1u64)).unwrap_err();
        assert!(e.contains("QUOTE_DECODE_ERROR"), "{e}");
    }

    // ─────────────────────────── chọn pool ───────────────────────────

    #[test]
    fn chon_amount_out_lon_nhat() {
        let best =
            pick_best_quote(&qs(vec![mk(3000, 1400), mk(500, 1442), mk(100, 1430)])).unwrap();
        assert_eq!(best.fee, 500);
    }

    #[test]
    fn bang_nhau_thi_chon_fee_thap_hon() {
        let best = pick_best_quote(&qs(vec![mk(3000, 1442), mk(100, 1442)])).unwrap();
        assert_eq!(best.fee, 100);
    }

    #[test]
    fn khong_co_quote_nao_thi_none_khong_bia() {
        assert!(pick_best_quote(&qs(vec![])).is_none());
    }

    /// Số ĐO THẬT 2026-10-07: pool 0,01% out cao hơn nhưng gas đắt hơn.
    #[test]
    fn chon_theo_net_sau_gas_phai_chon_pool_re_hon() {
        let set = qs(vec![
            TierQuote {
                fee: 100,
                pool: POOL_500,
                amount_in: U256::from(3_700_000u64),
                amount_out: U256::from(1_441_874_379_531_453u128),
                gas_estimate: U256::from(132_957u64),
                ticks_crossed: 0,
            },
            TierQuote {
                fee: 500,
                pool: POOL_500,
                amount_in: U256::from(3_700_000u64),
                amount_out: U256::from(1_441_367_310_999_931u128),
                gas_estimate: U256::from(94_202u64),
                ticks_crossed: 0,
            },
        ]);
        let eth_usd = 2714.4;
        let p = GasAwarePickParams {
            gas_price_wei: U256::from(20_000_000u64),
            eth_usd,
            out_token_usd_per_unit: eth_usd,
        };
        assert_eq!(
            pick_best_quote(&set).unwrap().fee,
            100,
            "chọn thô ⇒ pool ĐẮT"
        );
        assert_eq!(
            pick_best_quote_net(&set, &p).unwrap().fee,
            500,
            "trừ gas ⇒ pool RẺ (đây là lỗi đã bị dữ liệu thật bắt được)"
        );
        // Chênh lệch out ($0,0014) THẬT SỰ nhỏ hơn chênh gas ($0,0021).
        let gas_usd =
            |units: u64| gas_cost_usd(U256::from(units), U256::from(20_000_000u64), eth_usd);
        let out_diff_usd = u256_to_f64(U256::from(
            1_441_874_379_531_453u128 - 1_441_367_310_999_931u128,
        )) / 1e18
            * eth_usd;
        let gas_diff_usd = gas_usd(132_957) - gas_usd(94_202);
        assert!(
            out_diff_usd < gas_diff_usd,
            "{out_diff_usd} < {gas_diff_usd}"
        );
    }

    #[test]
    fn net_khong_co_quote_thi_none() {
        let p = GasAwarePickParams {
            gas_price_wei: U256::from(20_000_000u64),
            eth_usd: 2714.4,
            out_token_usd_per_unit: 2714.4,
        };
        assert!(pick_best_quote_net(&qs(vec![]), &p).is_none());
    }

    // ─────────────────────────── giá & chi phí (§61) ───────────────────────────

    #[test]
    fn exec_price_dung_voi_quote_that() {
        // 3,7 USD₮0 → 0,001442728696004279 WETH ⇒ WETH/USDT0
        let s = exec_price_str(
            6,
            18,
            U256::from(3_700_000u64),
            U256::from(1_442_728_696_004_279u128),
        )
        .unwrap();
        let got = s.parse::<f64>().unwrap();
        let want = 0.001442728696 / 3.7;
        // Oracle dùng `toBeCloseTo(x, 12)` của vitest (sai số < 0,5e-12): số của Rust là giá trị BIGINT
        // CHÍNH XÁC, còn `want` là phép chia f64 ⇒ chênh ~1,2e-15. Ngưỡng 1e-12 khớp oracle.
        assert!((got - want).abs() < 1e-12, "{got} vs {want}");
    }

    #[test]
    fn exec_price_luong_0_thi_tra_0() {
        assert_eq!(
            exec_price_str(6, 18, U256::ZERO, U256::from(1u64)).unwrap(),
            "0"
        );
    }

    #[test]
    fn chi_phi_bps_buy_duong_sell_dao_dau() {
        let mid = 2564.6_f64;
        assert!((quote_cost_bps(&format!("{}", mid * 1.001), mid) - 10.0).abs() < 1e-6);
        assert_eq!(quote_cost_bps(&format!("{mid}"), mid), 0.0);
        assert!((quote_cost_bps(&format!("{}", mid * 0.999), mid) + 10.0).abs() < 1e-6);
        assert!((quote_cost_bps_sell(&format!("{}", mid * 0.999), mid) - 10.0).abs() < 1e-6);
    }

    #[test]
    fn gia_vo_le_thi_nan_khong_doan() {
        assert!(quote_cost_bps("0", 100.0).is_nan());
        assert!(quote_cost_bps("1", 0.0).is_nan());
        assert!(quote_cost_bps("khong-phai-so", 100.0).is_nan());
    }

    // ─────────────────────────── LOCAL ADAPTER: mọi tier có kết luận ───────────────────────────

    #[test]
    fn moi_fee_tier_deu_co_ket_luan_quote_hoac_tu_choi_co_ma() {
        // fee 500: pool tồn tại + liquidity > 0 + quote được.
        // fee 3000: factory trả address(0) ⇒ NO_POOL.
        // fee 100: pool tồn tại nhưng liquidity = 0 ⇒ ZERO_LIQUIDITY.
        use alloy::sol_types::SolCall;
        // Word ABI của một `address` (canh PHẢI 20 byte) / `uint128` — viết thẳng để test độc lập.
        let mk_pool_ret = |pool: Address| {
            let mut w = [0u8; 32];
            w[12..].copy_from_slice(pool.as_slice());
            w.to_vec()
        };
        let fee_call = |fee: u32| {
            getPoolCall {
                tokenA: USDT0,
                tokenB: WETH,
                fee: crate::uniswap::encode::u24(fee).unwrap(),
            }
            .abi_encode()
        };
        let r = mock_reader()
            .with_call_exact(FACTORY, fee_call(500), mk_pool_ret(POOL_500))
            .with_call_exact(FACTORY, fee_call(3000), mk_pool_ret(Address::ZERO))
            .with_call_exact(FACTORY, fee_call(100), mk_pool_ret(POOL_100))
            .with_call_exact(
                POOL_500,
                liquidityCall {}.abi_encode(),
                U256::from(435_709_630_435_164_000u128)
                    .to_be_bytes::<32>()
                    .to_vec(),
            )
            .with_call_exact(
                POOL_100,
                liquidityCall {}.abi_encode(),
                U256::ZERO.to_be_bytes::<32>().to_vec(),
            );
        // fee 500 quote được; fee 100 (pool riêng) có liquidity 0 nên KHÔNG tới bước quote.
        let r = r.with_call(
            QUOTER,
            quoter_return(
                U256::from(1_441_367_310_999_931u128),
                U256::from(94_202u64),
                0,
            ),
        );
        let tiers = [500u32, 3000, 100];
        let route = LocalRoute {
            reader: &r,
            factory: FACTORY,
            quoter: QUOTER,
            token_in: &spec_in(),
            token_out: &spec_out(),
            fee_tiers: &tiers,
            amount_in: U256::from(3_700_000u64),
        };
        let set = quote_all_fee_tiers(&route);
        assert_eq!(set.quotes.len(), 1, "chỉ fee 500 quote được: {:?}", set);
        assert_eq!(set.quotes[0].fee, 500);
        assert_eq!(set.quotes[0].pool, POOL_500);
        let reasons: Vec<(u32, &str)> = set
            .rejected
            .iter()
            .map(|r| (r.fee, r.reason.as_str()))
            .collect();
        assert!(reasons.contains(&(3000, "NO_POOL")), "{reasons:?}");
        assert!(reasons.contains(&(100, "ZERO_LIQUIDITY")), "{reasons:?}");
        assert_eq!(set.rejected.len(), 2, "mọi tier phải có kết luận");
    }

    #[test]
    fn fee_tier_la_thi_tu_choi() {
        assert!(validate_fee_tiers(&[100, 500, 3000]).is_ok());
        assert!(validate_fee_tiers(&[]).is_err());
        assert!(validate_fee_tiers(&[250]).is_err());
    }

    #[test]
    fn pick_best_quote_net_with_l1_accounts_for_overhead_and_l1_fee() {
        let qs = QuoteSet {
            token_in: spec_in(),
            token_out: spec_out(),
            quotes: vec![
                TierQuote {
                    fee: 100,
                    pool: POOL_100,
                    amount_in: U256::from(3_700_000u64),
                    amount_out: U256::from(1_440_500_000_000_000u64),
                    gas_estimate: U256::from(160_000u64),
                    ticks_crossed: 1,
                },
                TierQuote {
                    fee: 500,
                    pool: POOL_500,
                    amount_in: U256::from(3_700_000u64),
                    amount_out: U256::from(1_440_000_000_000_000u64),
                    gas_estimate: U256::from(94_000u64),
                    ticks_crossed: 1,
                },
            ],
            rejected: vec![],
        };
        let p = GasAwarePickParams {
            gas_price_wei: U256::from(100_000_000u64), // 0.1 gwei
            eth_usd: 2500.0,
            out_token_usd_per_unit: 2500.0,
        };
        let best = pick_best_quote_net_with_l1(&qs, &p, Some(U256::from(5_000_000_000u64))).unwrap();
        assert_eq!(best.fee, 500);
    }
}
