//! keys.rs — Cryptographic address derivation and validation for Arbitrum (EVM) and Solana.
//! Strictly verifies address derivation before saving private keys to .env (fail-closed invariant).

use sha3::{Digest, Keccak256};

/// Check if two addresses match according to network rules.
pub fn is_same_address(network: &str, a: &str, b: &str) -> bool {
    let net = network.trim().to_lowercase();
    if net.contains("solana") || net == "sol" {
        a.trim() == b.trim()
    } else {
        let norm_a = normalize_evm_address(a);
        let norm_b = normalize_evm_address(b);
        norm_a.is_ok() && norm_b.is_ok() && norm_a.unwrap().eq_ignore_ascii_case(&norm_b.unwrap())
    }
}

/// Validate address format for given network.
pub fn validate_address_for_network(network: &str, address: &str) -> Result<(), String> {
    let addr = address.trim();
    if addr.is_empty() {
        return Err("Địa chỉ ví trống".to_string());
    }
    let net = network.trim().to_lowercase();
    if net.contains("solana") || net == "sol" {
        if !is_valid_solana_address(addr) {
            return Err("Địa chỉ ví Solana không hợp lệ (phải là Base58 32-44 ký tự, giải mã đúng 32 byte)".to_string());
        }
        Ok(())
    } else {
        normalize_evm_address(addr).map(|_| ())
    }
}

/// Derive public wallet address from private key string.
pub fn derive_address(network: &str, private_key: &str) -> Result<String, String> {
    let key = private_key.trim();
    if key.is_empty() {
        return Err("Khoá riêng trống".to_string());
    }
    let net = network.trim().to_lowercase();
    if net.contains("solana") || net == "sol" {
        solana_address_from_key(key)
    } else {
        evm_address_from_key(key)
    }
}

// ---------------- Arbitrum / EVM Secp256k1 ----------------

fn normalize_evm_address(address: &str) -> Result<String, String> {
    let mut s = address.trim();
    if s.starts_with("0x") || s.starts_with("0X") {
        s = &s[2..];
    }
    if s.len() != 40 {
        return Err(format!("Địa chỉ ví EVM phải có 40 ký tự hex (nhận {})", s.len()));
    }
    if hex::decode(s).is_err() {
        return Err("Địa chỉ ví EVM có ký tự không phải hex".to_string());
    }
    Ok(format!("0x{}", s.to_ascii_lowercase()))
}

pub fn evm_address_from_key(raw_key: &str) -> Result<String, String> {
    let mut s = raw_key.trim();
    if s.starts_with("0x") || s.starts_with("0X") {
        s = &s[2..];
    }
    if s.is_empty() {
        return Err("Khoá riêng trống".to_string());
    }
    if s.len() > 64 {
        return Err(format!("Khoá riêng quá dài: tối đa 64 ký tự hex (nhận {})", s.len()));
    }

    // Pad leading zeros to 64 hex characters
    let padded = format!("{:0>64}", s);
    let bytes = hex::decode(&padded).map_err(|_| "Khoá riêng có ký tự không phải hex".to_string())?;

    let signing_key = k256::ecdsa::SigningKey::from_slice(&bytes)
        .map_err(|e| format!("Khoá riêng secp256k1 không hợp lệ: {}", e))?;

    let verifying_key = signing_key.verifying_key();
    let uncompressed = verifying_key.to_encoded_point(false);
    let pub_bytes = uncompressed.as_bytes();
    if pub_bytes.len() != 65 || pub_bytes[0] != 0x04 {
        return Err("Lỗi định dạng khoá công khai secp256k1".to_string());
    }

    // Hash the 64 bytes (excluding 0x04 prefix) with Keccak256
    let mut hasher = Keccak256::new();
    hasher.update(&pub_bytes[1..]);
    let hash = hasher.finalize();

    let addr_bytes = &hash[12..32];
    let lower_hex = hex::encode(addr_bytes);

    // EIP-55 Checksum
    to_eip55_checksum(&lower_hex)
}

fn to_eip55_checksum(lower_hex: &str) -> Result<String, String> {
    let mut hasher = Keccak256::new();
    hasher.update(lower_hex.as_bytes());
    let hash = hasher.finalize();

    let mut out = String::with_capacity(42);
    out.push_str("0x");

    for (i, c) in lower_hex.chars().enumerate() {
        if c >= 'a' && c <= 'f' {
            let nibble = if i % 2 == 0 {
                hash[i / 2] >> 4
            } else {
                hash[i / 2] & 0x0F
            };
            if nibble >= 8 {
                out.push(c.to_ascii_uppercase());
            } else {
                out.push(c);
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

// ---------------- Solana Ed25519 / Base58 ----------------

pub fn is_valid_solana_address(addr: &str) -> bool {
    let s = addr.trim();
    if s.len() < 32 || s.len() > 44 {
        return false;
    }
    match bs58::decode(s).into_vec() {
        Ok(bytes) => bytes.len() == 32,
        Err(_) => false,
    }
}

pub fn solana_address_from_key(key_str: &str) -> Result<String, String> {
    let s = key_str.trim();
    if s.is_empty() {
        return Err("Khoá riêng Solana trống".to_string());
    }

    let bytes = bs58::decode(s)
        .into_vec()
        .map_err(|e| format!("Khoá riêng Solana không phải Base58 hợp lệ: {}", e))?;

    if bytes.len() == 64 {
        // Standard Solana 64-byte keypair (32 bytes seed + 32 bytes pubkey)
        let pubkey = &bytes[32..64];
        Ok(bs58::encode(pubkey).into_string())
    } else if bytes.len() == 32 {
        // 32-byte private seed
        let seed: [u8; 32] = bytes.as_slice().try_into().unwrap();
        let signing_key = ed25519_dalek::SigningKey::from_bytes(&seed);
        let pubkey = signing_key.verifying_key().to_bytes();
        Ok(bs58::encode(&pubkey).into_string())
    } else {
        Err(format!(
            "Độ dài khoá Solana không hợp lệ: mong muốn 32 hoặc 64 byte, nhận {} byte",
            bytes.len()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_evm_derivation() {
        // Test vector 1: private key 0x1
        let derived = evm_address_from_key("1").unwrap();
        assert_eq!(derived, "0x7E5F4552091A69125d5DfCb7b8C2659029395Bdf");

        // Test vector 2: Anvil key 0
        let key0 = "0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80";
        let derived0 = evm_address_from_key(key0).unwrap();
        assert_eq!(derived0, "0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266");
        assert!(is_same_address("arbitrum", &derived0, "0xf39fd6e51aad88f6f4ce6ab8827279cfffb92266"));

        // Test vector 3: Anvil key 1
        let key1 = "0x59c6995e998f97a5a0044966f0945389dc9e86dae88c7a8412f4603b6b78690d";
        let derived1 = evm_address_from_key(key1).unwrap();
        assert_eq!(derived1, "0x70997970C51812dc3A010C7d01b50e0d17dc79C8");
    }

    #[test]
    fn test_solana_derivation() {
        // Known Solana keypair in Base58
        // 32-byte zeros seed
        let seed = [0u8; 32];
        let seed_b58 = bs58::encode(&seed).into_string();
        let addr = derive_address("solana", &seed_b58).unwrap();
        assert!(is_valid_solana_address(&addr));
        assert!(is_same_address("solana", &addr, &addr));

        // 64-byte keypair test vector (32-byte seed + 32-byte pubkey)
        let mut keypair = [0u8; 64];
        keypair[32..64].copy_from_slice(bs58::decode(&addr).into_vec().unwrap().as_slice());
        let kp_b58 = bs58::encode(&keypair).into_string();
        let derived_kp = derive_address("solana", &kp_b58).unwrap();
        assert_eq!(derived_kp, addr);
    }

    #[test]
    fn test_address_validation() {
        assert!(validate_address_for_network("Arbitrum One", "0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266").is_ok());
        assert!(validate_address_for_network("arbitrum", "0xf39fd6e51aad88f6f4ce6ab8827279cfffb92266").is_ok());
        assert!(validate_address_for_network("arbitrum", "0x123").is_err());

        // Solana validation
        let seed = [1u8; 32];
        let sol_addr = derive_address("solana", &bs58::encode(&seed).into_string()).unwrap();
        assert!(validate_address_for_network("solana", &sol_addr).is_ok());
        assert!(validate_address_for_network("solana", "not_a_valid_solana_address").is_err());
    }
}
