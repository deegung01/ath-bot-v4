use engine::chain::solana::{
    calculate_solana_fee_lamports, encode_base58, simulate_jupiter_quote,
    solana_fee_usd, validate_solana_address, validate_solana_key,
    SOL_MINT, USDC_MINT, USDT_MINT,
};
use engine::config::Network;
use std::str::FromStr;

#[test]
fn stress_test_address_validation_matrix() {
    // 1. Valid EVM addresses (Arbitrum)
    let evm_addresses = [
        "0x1111111111111111111111111111111111111111",
        "0x95222290DD7278Aa3Ddd389Cc1E1d165CC4BAfe5",
        "0x0000000000000000000000000000000000000000",
        "0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045",
    ];

    for addr in evm_addresses {
        // Must be valid in EVM / engine::Address
        assert!(
            engine::Address::from_str(addr).is_ok(),
            "EVM address should be valid on Arbitrum: {}",
            addr
        );
        // Must FAIL on Solana
        let sol_res = validate_solana_address(addr);
        assert!(
            sol_res.is_err(),
            "EVM address must be REJECTED on Solana: {} => {:?}",
            addr,
            sol_res
        );
    }

    // 2. Valid Solana addresses
    let solana_addresses = [
        SOL_MINT,
        USDC_MINT,
        USDT_MINT,
        "4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU",
        "11111111111111111111111111111111", // 32 '1's = 32 zero bytes
    ];

    for addr in solana_addresses {
        // Must be valid on Solana
        let sol_res = validate_solana_address(addr);
        assert!(
            sol_res.is_ok(),
            "Solana address should be valid on Solana: {} => {:?}",
            addr,
            sol_res
        );
        assert_eq!(sol_res.unwrap().len(), 32);

        // Must FAIL on Arbitrum (engine::Address)
        let evm_res = engine::Address::from_str(addr);
        assert!(
            evm_res.is_err(),
            "Solana address must be REJECTED on Arbitrum: {} => {:?}",
            addr,
            evm_res
        );
    }

    // 3. Invalid/garbage addresses on BOTH networks
    let garbage_addresses = [
        "",
        "   ",
        "0x1234",
        "not_an_address",
        "00000000000000000000000000000000", // contains '0', illegal in Base58
        "IIIIIIIIIIIIIIIIIIIIIIIIIIIIIIII", // contains 'I', illegal in Base58
        "llllllllllllllllllllllllllllllll", // contains 'l', illegal in Base58
        "OOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOO", // contains 'O', illegal in Base58
        "0xGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGG",
        "12345",                             // too short
        "11111111111111111111111111111111111111111111111111111", // > 44 chars
    ];

    for addr in garbage_addresses {
        assert!(
            engine::Address::from_str(addr).is_err(),
            "Garbage address must fail on Arbitrum: {}",
            addr
        );
        assert!(
            validate_solana_address(addr).is_err(),
            "Garbage address must fail on Solana: {}",
            addr
        );
    }
}

#[test]
fn stress_test_solana_key_validation() {
    // 32-byte seed
    let seed = [99u8; 32];
    let encoded_seed = encode_base58(&seed);
    let key_res = validate_solana_key(&encoded_seed);
    assert!(key_res.is_ok());
    assert_eq!(key_res.unwrap().len(), 32);

    // 64-byte keypair
    let kp = [88u8; 64];
    let encoded_kp = encode_base58(&kp);
    let kp_res = validate_solana_key(&encoded_kp);
    assert!(kp_res.is_ok());
    assert_eq!(kp_res.unwrap().len(), 64);

    // Hex format 64 chars (32 bytes)
    let hex_key = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";
    assert!(validate_solana_key(hex_key).is_ok());
    assert!(validate_solana_key(&format!("0x{}", hex_key)).is_ok());

    // Hex format 128 chars (64 bytes)
    let hex_kp = "a1".repeat(64);
    assert!(validate_solana_key(&hex_kp).is_ok());

    // Invalid keys
    assert!(validate_solana_key("").is_err());
    assert!(validate_solana_key("short").is_err());
    assert!(validate_solana_key("0x123").is_err());
}

#[test]
fn stress_test_network_config_switching() {
    // Arbitrum explicit
    let net1 = Network::parse(Some("arbitrum"), None);
    assert_eq!(net1, Network::Arbitrum);
    assert_eq!(net1.chain_id(), "42161");
    assert_eq!(net1.native_symbol(), "ETH");
    assert_eq!(net1.native_decimals(), 18);
    assert_eq!(net1.default_rpc(), "https://arb1.arbitrum.io/rpc");
    assert!(net1.is_arbitrum());
    assert!(!net1.is_solana());

    // Arbitrum short
    let net2 = Network::parse(Some("ARB"), None);
    assert_eq!(net2, Network::Arbitrum);

    // Solana explicit
    let net3 = Network::parse(Some("solana"), None);
    assert_eq!(net3, Network::Solana);
    assert_eq!(net3.chain_id(), "solana-mainnet");
    assert_eq!(net3.native_symbol(), "SOL");
    assert_eq!(net3.native_decimals(), 9);
    assert_eq!(net3.default_rpc(), "https://api.mainnet-beta.solana.com");
    assert!(net3.is_solana());
    assert!(!net3.is_arbitrum());

    // Solana short
    let net4 = Network::parse(Some("SOL"), None);
    assert_eq!(net4, Network::Solana);

    // Solana via CHAIN_ID
    let net5 = Network::parse(None, Some("solana-mainnet"));
    assert_eq!(net5, Network::Solana);
    let net6 = Network::parse(None, Some("101"));
    assert_eq!(net6, Network::Solana);

    // Default fallback
    let net7 = Network::parse(None, None);
    assert_eq!(net7, Network::Arbitrum);
    let net8 = Network::parse(Some("unknown"), Some("99999"));
    assert_eq!(net8, Network::Arbitrum);
}

#[test]
fn stress_test_solana_fee_model_edges() {
    // 1. Zero CU, zero priority -> exactly base fee 5,000 lamports
    let fee_zero = calculate_solana_fee_lamports(0, 0);
    assert_eq!(fee_zero, 5_000);

    // 2. Default swap CU (200k) with zero priority -> 5,000 lamports
    let fee_default_no_prio = calculate_solana_fee_lamports(200_000, 0);
    assert_eq!(fee_default_no_prio, 5_000);

    // 3. Default swap CU (200k) with 50,000 micro-lamports:
    // (200_000 * 50_000) / 1_000_000 = 10_000 lamports. Total = 15,000 lamports.
    let fee_std = calculate_solana_fee_lamports(200_000, 50_000);
    assert_eq!(fee_std, 15_000);

    // 4. Extreme CU (1,400,000 max block CU) and high priority (1,000,000 micro-lamports / CU):
    // (1,400_000 * 1_000_000) / 1_000_000 = 1,400,000 lamports. Total = 1,405,000 lamports.
    let fee_heavy = calculate_solana_fee_lamports(1_400_000, 1_000_000);
    assert_eq!(fee_heavy, 1_405_000);

    // USD fee conversion
    let sol_price = 150.0;
    let fee_usd = solana_fee_usd(15_000, sol_price);
    // 15,000 / 1e9 * 150 = 0.00225 USD
    assert!((fee_usd - 0.00225).abs() < 1e-9);

    // Zero SOL price
    assert_eq!(solana_fee_usd(15_000, 0.0), 0.0);
}

#[test]
fn stress_test_jupiter_quote_simulation_edges() {
    let sol_price = 180.0;

    // 1. Swap SOL -> USDT: 2 SOL = 2e9 lamports
    // 2 SOL * $180 = $360.
    // Pool fee 25 bps (0.25%): $360 * (1 - 0.0025) = $359.10 = 359_100_000 micro-USDT.
    let quote_sell = simulate_jupiter_quote(SOL_MINT, USDT_MINT, 2_000_000_000, sol_price, 50, 50_000);
    assert_eq!(quote_sell.in_amount, 2_000_000_000);
    assert_eq!(quote_sell.out_amount, 359_100_000);
    // Slippage 50 bps (0.5%): 359_100_000 * (10000 - 50) / 10000 = 357_304_500
    assert_eq!(quote_sell.other_amount_threshold, 357_304_500);
    assert_eq!(quote_sell.fee_lamports, 15_000);

    // 2. Swap USDT -> SOL: $1,000 USDT = 1_000_000_000 micro-USDT
    // $1,000 * (1 - 0.0025) = $997.5.
    // In SOL: $997.5 / $180 = 5.5416666666... SOL = 5_541_666_666 lamports.
    let quote_buy = simulate_jupiter_quote(USDT_MINT, SOL_MINT, 1_000_000_000, sol_price, 100, 50_000);
    assert_eq!(quote_buy.in_amount, 1_000_000_000);
    assert_eq!(quote_buy.out_amount, 5_541_666_666);
    // Slippage 100 bps (1.0%): 5_541_666_666 * 0.99 = 5486249999.34 -> 5_486_249_999
    assert_eq!(quote_buy.other_amount_threshold, 5_486_249_999);

    // 3. Zero amount input
    let quote_zero = simulate_jupiter_quote(SOL_MINT, USDT_MINT, 0, sol_price, 50, 50_000);
    assert_eq!(quote_zero.out_amount, 0);
    assert_eq!(quote_zero.other_amount_threshold, 0);

    // 4. Slippage = 0 bps (Exact expected)
    let quote_no_slip = simulate_jupiter_quote(SOL_MINT, USDT_MINT, 1_000_000_000, sol_price, 0, 50_000);
    assert_eq!(quote_no_slip.other_amount_threshold, quote_no_slip.out_amount);

    // 5. Slippage = 10,000 bps (100% tolerance)
    let quote_full_slip = simulate_jupiter_quote(SOL_MINT, USDT_MINT, 1_000_000_000, sol_price, 10_000, 50_000);
    assert_eq!(quote_full_slip.other_amount_threshold, 0);
}
