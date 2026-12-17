//! ĐỐI CHIẾU Rust ↔ TS (oracle) — trên **cùng một bộ bytes RPC thật**, không phải hai lần chạy khác block.
//!
//! ## Cách làm và vì sao làm thế
//! Chạy Rust và chạy TS hai lần rồi so số là phép so SAI: Arbitrum có block mới mỗi ~250 ms nên `amountOut`
//! đổi giữa hai lần gọi (đã quan sát: fee 500 dao động quanh 1,5382–1,5397e15 trong vài phút). Muốn "sai số 0"
//! có nghĩa thì phải so trên CÙNG ĐẦU VÀO.
//!
//! Vì vậy: probe TS (`build/p9/_probe9_3/`) chạy mã oracle thật, in ra **bytes thô** của từng `eth_call`;
//! các bytes đó được dán NGUYÊN VĂN vào đây, và Rust phải ra ĐÚNG con số mà TS đã in trên chính bộ bytes đó.
//! Bằng chứng đầy đủ: `build/p9/_P9-3_ts_probe.txt` (probe chỉ-ĐỌC, `PRIVATE_KEY` TRỐNG, `MODE=PAPER`).
//!
//! Đây không phải dữ liệu bịa: mọi chuỗi `RAW_*` dưới đây là output của `eth_call` trên Arbitrum One, chép
//! nguyên từ log probe. Ghi lại cả `RAW_GAS_PRICE`/`RAW_L1` để phép tính gas đối chiếu được cùng đầu vào.

use alloy::primitives::address;
use engine::chain::mock::mock_reader;
use engine::chain::types::{Address, Pricing, TokenSpec, U256};
use engine::gas::swap_cost_usd;
use engine::uniswap::encode::{
    compute_amount_out_minimum, decode_swap, encode_approve, encode_swap, SwapExpectation,
    SwapParams,
};
use engine::uniswap::quoter::{
    exec_price_str, factory_get_pool, pick_best_quote, pick_best_quote_net, quote_single,
    GasAwarePickParams, QuoteSet, TierQuote,
};

const USDT0: Address = address!("0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9");
const WETH: Address = address!("0x82aF49447D8a07e3bd95BD0d56f35241523fBab1");
const WALLET: Address = address!("0xf05749136b604669fA9d83125AD4f69c8d17d21A");
const ROUTER: Address = address!("0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45");
const QUOTER: Address = address!("0x61fFE014bA17989E743c5F6cB21bF9697530B21e");
const FACTORY: Address = address!("0x1F98431c8aD98523631AE4a59f267346ea31F984");

const AMOUNT_IN: u64 = 3_700_000;
const ETH_USD: f64 = 2714.4;
/// `eth_gasPrice` tại thời điểm probe (TS in `GAS_PRICE_WEI=20012000`).
const TS_GAS_PRICE_WEI: u64 = 20_012_000;
/// `ArbGasInfo.getL1BaseFeeEstimate` = 0x3eb894 (TS in `L1_BASE_FEE_WEI=4110484`).
const TS_L1_BASE_FEE_WEI: u64 = 4_110_484;

// ── bytes THÔ, chép nguyên từ `build/p9/_P9-3_ts_probe.txt` ──
const RAW_L1: &str = "0x00000000000000000000000000000000000000000000000000000000003eb894";
const RAW_GETPOOL_100: &str = "0x00000000000000000000000042161084d0672e1d3f26a9b53e653be2084ff19c";
const RAW_GETPOOL_500: &str = "0x000000000000000000000000641c00a822e8b671738d32a431a4fb6074e5c79d";
const RAW_GETPOOL_3000: &str = "0x000000000000000000000000c82819f72a9e77e2c0c3a69b3196478f44303cf4";
const RAW_QUOTER_CALLDATA_100: &str = "0xc6a5026a000000000000000000000000fd086bc7cd5c481dcc9c85ebe478a1c0b69fcbb900000000000000000000000082af49447d8a07e3bd95bd0d56f35241523fbab1000000000000000000000000000000000000000000000000000000000038752000000000000000000000000000000000000000000000000000000000000000640000000000000000000000000000000000000000000000000000000000000000";
const RAW_QUOTER_100: &str = "0x000000000000000000000000000000000000000000000000000578e8c2a63a9d0000000000000000000000000000000000000000000336619f8e3a1f74c58a5900000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000018ffb";
const RAW_QUOTER_CALLDATA_500: &str = "0xc6a5026a000000000000000000000000fd086bc7cd5c481dcc9c85ebe478a1c0b69fcbb900000000000000000000000082af49447d8a07e3bd95bd0d56f35241523fbab1000000000000000000000000000000000000000000000000000000000038752000000000000000000000000000000000000000000000000000000000000001f40000000000000000000000000000000000000000000000000000000000000000";
const RAW_QUOTER_500: &str = "0x000000000000000000000000000000000000000000000000000576fc8a6069280000000000000000000000000000000000000000000336a1c40e4d0ba833800c00000000000000000000000000000000000000000000000000000000000000010000000000000000000000000000000000000000000000000000000000016ff4";
const RAW_QUOTER_CALLDATA_3000: &str = "0xc6a5026a000000000000000000000000fd086bc7cd5c481dcc9c85ebe478a1c0b69fcbb900000000000000000000000082af49447d8a07e3bd95bd0d56f35241523fbab100000000000000000000000000000000000000000000000000000000003875200000000000000000000000000000000000000000000000000000000000000bb80000000000000000000000000000000000000000000000000000000000000000";
const RAW_QUOTER_3000: &str = "0x0000000000000000000000000000000000000000000000000005770c29d554e4000000000000000000000000000000000000000000033596002d49a5a50363c900000000000000000000000000000000000000000000000000000000000000010000000000000000000000000000000000000000000000000000000000016fda";

/// Số TS in ra (`_P9-3_ts_probe.txt`).
const TS_QUOTE_100_AMOUNT_OUT: u128 = 1_540_315_976_972_957;
const TS_QUOTE_100_GAS: u128 = 102_395;
const TS_QUOTE_100_TICKS: u32 = 0;
const TS_QUOTE_500_AMOUNT_OUT: u128 = 1_538_201_908_963_624;
const TS_QUOTE_500_GAS: u128 = 94_196;
const TS_QUOTE_500_TICKS: u32 = 1;
const TS_QUOTE_3000_AMOUNT_OUT: u128 = 1_538_269_008_712_932;
const TS_QUOTE_3000_GAS: u128 = 94_170;
const TS_QUOTE_3000_TICKS: u32 = 1;

const TS_POOL_100: Address = address!("0x42161084d0672e1d3F26a9B53E653bE2084ff19C");
const TS_POOL_500: Address = address!("0x641C00A822e8b671738d32a431a4Fb6074E5c79d");
const TS_POOL_3000: Address = address!("0xc82819F72A9e77E2c0c3A69B3196478f44303cf4");

const TS_EXEC_PRICE_100: &str = "0.000416301615398096";
const TS_EXEC_PRICE_500: &str = "0.000415730245665844";
const TS_MIN_OUT: u64 = 1_530_510_899_418_805;
const TS_SWAP_DATA: &str = "0x04e45aaf000000000000000000000000fd086bc7cd5c481dcc9c85ebe478a1c0b69fcbb900000000000000000000000082af49447d8a07e3bd95bd0d56f35241523fbab100000000000000000000000000000000000000000000000000000000000001f4000000000000000000000000f05749136b604669fa9d83125ad4f69c8d17d21a000000000000000000000000000000000000000000000000000000000038752000000000000000000000000000000000000000000000000000056ffdd67c16b50000000000000000000000000000000000000000000000000000000000000000";
const TS_APPROVE_DATA: &str = "0x095ea7b300000000000000000000000068b3465833fb72a70ecdf485e0e4c7bd8665fc4500000000000000000000000000000000000000000000000000000000003d0900";
const TS_SWAP_COST_USD_NO_L1: f64 = 0.007_561_206_451_468_8;
const TS_SWAP_COST_USD_WITH_L1: f64 = 0.007_567_365_390_237_619;

fn hex_bytes(s: &str) -> Vec<u8> {
    let s = s.trim_start_matches("0x");
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap())
        .collect()
}

fn hex0x(b: &[u8]) -> String {
    let mut s = String::from("0x");
    for x in b {
        s.push_str(&format!("{x:02x}"));
    }
    s
}

fn spec_in() -> TokenSpec {
    TokenSpec {
        key: "USDT0".into(),
        address: USDT0,
        decimals: 6,
        symbol: "USDT0".into(),
        tradable: true,
        pricing: Pricing::Usd,
    }
}

fn spec_out() -> TokenSpec {
    TokenSpec {
        key: "WETH".into(),
        address: WETH,
        decimals: 18,
        symbol: "WETH".into(),
        tradable: true,
        pricing: Pricing::Eth,
    }
}

// ══════════════════════════ CA 1 — QUOTE (3 fee tier) ══════════════════════════

/// Rust phải (a) SINH RA đúng calldata `quoteExactInputSingle` mà TS đã gửi, và (b) GIẢI MÃ đúng output
/// mà TS đã đọc. Cùng bytes ⇒ cùng số, sai số 0.
#[test]
fn doi_chieu_quote_3_fee_tier_voi_oracle_ts() {
    let cases = [
        (
            100u32,
            RAW_QUOTER_CALLDATA_100,
            RAW_QUOTER_100,
            TS_QUOTE_100_AMOUNT_OUT,
            TS_QUOTE_100_GAS,
            TS_QUOTE_100_TICKS,
        ),
        (
            500,
            RAW_QUOTER_CALLDATA_500,
            RAW_QUOTER_500,
            TS_QUOTE_500_AMOUNT_OUT,
            TS_QUOTE_500_GAS,
            TS_QUOTE_500_TICKS,
        ),
        (
            3000,
            RAW_QUOTER_CALLDATA_3000,
            RAW_QUOTER_3000,
            TS_QUOTE_3000_AMOUNT_OUT,
            TS_QUOTE_3000_GAS,
            TS_QUOTE_3000_TICKS,
        ),
    ];
    for (fee, ts_calldata, ts_raw, ts_out, ts_gas, ts_ticks) in cases {
        let r = mock_reader().with_call_exact(QUOTER, hex_bytes(ts_calldata), hex_bytes(ts_raw));
        let q = quote_single(&r, QUOTER, USDT0, WETH, fee, U256::from(AMOUNT_IN))
            .unwrap_or_else(|e| panic!("fee {fee}: quote_single lỗi: {e}"));
        assert_eq!(
            hex0x(&r.call_data(QUOTER, 0).unwrap()),
            ts_calldata,
            "fee {fee}: calldata Rust sinh ra phải TRÙNG BYTE calldata TS đã gửi"
        );
        assert_eq!(
            q.amount_out,
            U256::from(ts_out),
            "fee {fee}: amountOut lệch TS"
        );
        assert_eq!(
            q.gas_estimate,
            U256::from(ts_gas),
            "fee {fee}: gasEstimate lệch TS"
        );
        assert_eq!(q.ticks_crossed, ts_ticks, "fee {fee}: ticksCrossed lệch TS");
    }
}

// ══════════════════════════ CA 2 — FACTORY GETPOOL ══════════════════════════

#[test]
fn doi_chieu_getpool_3_fee_tier_voi_oracle_ts() {
    let cases = [
        (100u32, RAW_GETPOOL_100, TS_POOL_100),
        (500, RAW_GETPOOL_500, TS_POOL_500),
        (3000, RAW_GETPOOL_3000, TS_POOL_3000),
    ];
    for (fee, ts_raw, ts_pool) in cases {
        let r = mock_reader().with_call(FACTORY, hex_bytes(ts_raw));
        let pool = factory_get_pool(&r, FACTORY, USDT0, WETH, fee).unwrap();
        assert_eq!(pool, ts_pool, "fee {fee}: pool lệch TS");
    }
}

// ══════════════════════════ CA 3 — CHỌN POOL THEO NET SAU GAS ══════════════════════════

/// Trên bộ số THẬT này TS chọn fee **100** cho cả hai cách chọn (`PICK_RAW` và `PICK_NET`) — pool 0,01%
/// out cao nhất và gas cũng cao nhất (102.395 vs 94.196). Rust phải chọn ĐÚNG như vậy và in ĐÚNG chuỗi
/// `execPrice` (số học bigint, không float).
#[test]
fn doi_chieu_chon_pool_net_sau_gas_va_exec_price_voi_oracle_ts() {
    let set = QuoteSet {
        token_in: spec_in(),
        token_out: spec_out(),
        quotes: vec![
            TierQuote {
                fee: 100,
                pool: TS_POOL_100,
                amount_in: U256::from(AMOUNT_IN),
                amount_out: U256::from(TS_QUOTE_100_AMOUNT_OUT),
                gas_estimate: U256::from(TS_QUOTE_100_GAS),
                ticks_crossed: TS_QUOTE_100_TICKS,
            },
            TierQuote {
                fee: 500,
                pool: TS_POOL_500,
                amount_in: U256::from(AMOUNT_IN),
                amount_out: U256::from(TS_QUOTE_500_AMOUNT_OUT),
                gas_estimate: U256::from(TS_QUOTE_500_GAS),
                ticks_crossed: TS_QUOTE_500_TICKS,
            },
            TierQuote {
                fee: 3000,
                pool: TS_POOL_3000,
                amount_in: U256::from(AMOUNT_IN),
                amount_out: U256::from(TS_QUOTE_3000_AMOUNT_OUT),
                gas_estimate: U256::from(TS_QUOTE_3000_GAS),
                ticks_crossed: TS_QUOTE_3000_TICKS,
            },
        ],
        rejected: vec![],
    };
    let raw = pick_best_quote(&set).unwrap();
    assert_eq!(raw.fee, 100, "PICK_RAW của TS là fee 100");
    assert_eq!(raw.pool, TS_POOL_100);

    let params = GasAwarePickParams {
        gas_price_wei: U256::from(TS_GAS_PRICE_WEI),
        eth_usd: ETH_USD,
        out_token_usd_per_unit: ETH_USD,
    };
    let net = pick_best_quote_net(&set, &params).unwrap();
    assert_eq!(net.fee, 100, "PICK_NET của TS là fee 100");
    assert_eq!(net.pool, TS_POOL_100);
    assert_eq!(
        net.exec_price, TS_EXEC_PRICE_100,
        "chuỗi execPrice phải TRÙNG TỪNG KÝ TỰ với TS"
    );
    // Và execPrice của fee 500 cũng phải trùng (kiểm cả nhánh không được chọn).
    let fee500 = exec_price_str(
        6,
        18,
        U256::from(AMOUNT_IN),
        U256::from(TS_QUOTE_500_AMOUNT_OUT),
    )
    .unwrap();
    assert_eq!(fee500, TS_EXEC_PRICE_500, "execPrice fee 500 lệch TS");
}

// ══════════════════════════ CA 4 — GAS: QUOTE + OVERHEAD + PHÍ L1 ══════════════════════════

/// Cùng đầu vào (quote 94.196 · gasPrice 20.012.000 · ethUsd 2714,4 · L1 base fee 4.110.484 · 552 gas L1)
/// ⇒ Rust phải ra ĐÚNG số của `swapCostUsd` bên TS. Sai số cho phép: 0 (chỉ nới 1 ULP cho phép tính f64).
#[test]
fn doi_chieu_gas_swap_cost_usd_voi_oracle_ts() {
    let no_l1 = swap_cost_usd(
        TS_QUOTE_500_GAS,
        TS_GAS_PRICE_WEI as u128,
        ETH_USD,
        None,
        None,
        None,
    );
    let with_l1 = swap_cost_usd(
        TS_QUOTE_500_GAS,
        TS_GAS_PRICE_WEI as u128,
        ETH_USD,
        None,
        Some(TS_L1_BASE_FEE_WEI as u128),
        None,
    );
    let d_no = (no_l1 - TS_SWAP_COST_USD_NO_L1).abs();
    let d_with = (with_l1 - TS_SWAP_COST_USD_WITH_L1).abs();
    assert!(
        d_no <= f64::EPSILON * TS_SWAP_COST_USD_NO_L1.abs() * 4.0,
        "không có phí L1: Rust {no_l1} vs TS {TS_SWAP_COST_USD_NO_L1} (chênh {d_no})"
    );
    assert!(
        d_with <= f64::EPSILON * TS_SWAP_COST_USD_WITH_L1.abs() * 4.0,
        "có phí L1: Rust {with_l1} vs TS {TS_SWAP_COST_USD_WITH_L1} (chênh {d_with})"
    );
    // Phí L1 đóng góp thật (không được bỏ sót — bài học B7): |with − no| = 0,0000061589 USD
    assert!(
        (with_l1 - no_l1 - 6.158_938_768_8e-6).abs() < 1e-12,
        "chênh L1 phải ≈ 6,1589e-6 USD — thực tế {}",
        with_l1 - no_l1
    );
    // Và Rust đọc ĐÚNG chuỗi bytes ArbGasInfo mà TS đã đọc.
    let r = mock_reader().with_call(
        engine::chain::gas_l1::ARB_GAS_INFO_ADDRESS,
        hex_bytes(RAW_L1),
    );
    assert_eq!(
        engine::chain::gas_l1::read_l1_base_fee_wei(&r),
        Some(U256::from(TS_L1_BASE_FEE_WEI))
    );
}

// ══════════════════════════ CA 5 — MÃ HOÁ CALLDATA (byte-identical) ══════════════════════════

/// Rust phải dựng ra ĐÚNG bytes TS dựng (cả `swap` và `approve`), và `amountOutMinimum` phải đúng công thức.
#[test]
fn doi_chieu_encode_calldata_byte_identical_voi_oracle_ts() {
    let min_out = compute_amount_out_minimum(U256::from(TS_QUOTE_500_AMOUNT_OUT), 50).unwrap();
    assert_eq!(min_out, U256::from(TS_MIN_OUT), "amountOutMinimum lệch TS");

    let params = SwapParams {
        token_in: USDT0,
        token_out: WETH,
        fee: 500,
        recipient: WALLET,
        amount_in: U256::from(AMOUNT_IN),
        amount_out_minimum: min_out,
        sqrt_price_limit_x96: None,
    };
    let tx = encode_swap(ROUTER, &params).unwrap();
    assert_eq!(hex0x(&tx.data), TS_SWAP_DATA, "swap calldata lệch TS");
    assert_eq!(tx.data.len(), 228);
    assert_eq!(tx.to, ROUTER);
    assert_eq!(tx.value, U256::ZERO);

    let approve = encode_approve(USDT0, ROUTER, U256::from(4_000_000u64));
    assert_eq!(
        hex0x(&approve.data),
        TS_APPROVE_DATA,
        "approve calldata lệch TS"
    );
    assert_eq!(approve.to, USDT0, "E3: approve gửi tới CHÍNH token");

    // Giải mã LẠI rồi kiểm (đường §E4 mà TS cũng đi).
    let back = decode_swap(&tx.data).unwrap();
    assert_eq!(back.recipient, WALLET);
    assert_eq!(back.amount_in, U256::from(AMOUNT_IN));
    assert_eq!(back.amount_out_minimum, min_out);
    assert_eq!(back.sqrt_price_limit_x96, Some(U256::ZERO));
    let expected = SwapExpectation {
        router: ROUTER,
        wallet: WALLET,
        token_in: USDT0,
        token_out: WETH,
        fee: 500,
        amount_in: U256::from(AMOUNT_IN),
        amount_out_minimum: min_out,
    };
    let v = engine::uniswap::encode::verify_encoded_swap(&tx, &expected);
    assert!(v.ok, "{:?}", v.problems);
}
