//! Solana (SVM) multi-chain module (R4).
//!
//! Provides:
//! - Base58 encoding, decoding, and address validation (32 bytes pubkey).
//! - Private key validation (Base58 keypair 64 bytes / 32 bytes seed, or hex).
//! - Network fee estimation: 5,000 lamports base fee + Priority Fee Compute Units (MicroLamports).
//! - Jupiter v6 Quote & Swap simulation.

use thiserror::Error;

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

    let mut result = Vec::with_capacity(leading_ones + bytes.len());
    for _ in 0..leading_ones {
        result.push(0);
    }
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
        if hex_str.len() % 2 == 0 {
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
        let sol_amount = (effective_usd / sol_usd).max(0.0);
        (sol_amount * 1_000_000_000.0) as u64
    } else {
        // Input: SOL (9 decimals) -> Output: USDT (6 decimals)
        let in_sol = in_amount as f64 / 1_000_000_000.0;
        let effective_sol = in_sol * (1.0 - (pool_fee_bps as f64 / 10_000.0));
        let usd_amount = (effective_sol * sol_usd).max(0.0);
        (usd_amount * 1_000_000.0) as u64
    };

    let slip_factor = (10_000u64.saturating_sub(slippage_bps as u64)) as f64 / 10_000.0;
    let other_amount_threshold = ((out_amount as f64) * slip_factor) as u64;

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
    }
}
