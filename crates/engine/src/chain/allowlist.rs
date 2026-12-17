//! Allowlist đích PHÁT. §E2/Rule 5/§171: đích broadcast phải nằm trong allowlist, và dưới E1 **chỉ**
//! `routersV3.swapRouter02` được làm đích — Universal Router vẫn nằm trong file allowlist nhưng
//! **KHÔNG** phải đích phát khi E1 còn hiệu lực (`argx/src/verify/allowlist.ts:88`).
//!
//! Vì sao tách khỏi `chain/types.rs`: đây là một QUYẾT ĐỊNH CHÍNH SÁCH (được phát tới đâu), không phải
//! một chi tiết kỹ thuật của ABI — và nó phải kiểm được bằng một hàm THUẦN, có test, không cần mạng.

use std::collections::HashSet;
use std::path::Path;
use std::str::FromStr;

use crate::chain::solana::validate_solana_address;
use crate::chain::types::{Address, Pricing, TokenSpec, CHAIN_ID_ARBITRUM};

/// Mã lý do khi đích phát không hợp lệ (§68 `targetAllowed` dùng đúng mã này).
pub const TARGET_NOT_ALLOWED: &str = "TARGET_NOT_ALLOWED";

/// Tập đích được phép phát của một chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BroadcastAllowlist {
    pub chain_id: u64,
    /// Đích ĐƯỢC phép phát (dưới E1: đúng một phần tử — `routersV3.swapRouter02`).
    pub allowed: Vec<Address>,
    /// Địa chỉ CÓ trong file allowlist nhưng KHÔNG được phát tới (Universal Router, Permit2, router 2.0).
    /// Giữ riêng để phản hồi nói đúng nguyên nhân: "có trong allowlist nhưng không phải đích phát".
    pub not_a_broadcast_target: Vec<Address>,
}

impl BroadcastAllowlist {
    /// Kiểm một đích phát. `Err` kèm mã + lý do đọc được.
    pub fn check(&self, to: Address) -> Result<(), AllowlistError> {
        if self.allowed.contains(&to) {
            return Ok(());
        }
        if self.not_a_broadcast_target.contains(&to) {
            return Err(AllowlistError {
                code: TARGET_NOT_ALLOWED.to_string(),
                detail: format!(
                    "đích {to} CÓ trong allowlist nhưng KHÔNG phải đích phát: dưới E1 chỉ routersV3.swapRouter02 \
                     được phát (E2) — Universal Router/Permit2/router 2.0 bị cấm."
                ),
            });
        }
        Err(AllowlistError {
            code: TARGET_NOT_ALLOWED.to_string(),
            detail: format!(
                "đích {to} không nằm trong allowlist của chain {}",
                self.chain_id
            ),
        })
    }

    /// Đúng một đích phát ⇒ đây là `router` dùng cho approve + swap (E2/E3).
    pub fn single_target(&self) -> Result<Address, AllowlistError> {
        match self.allowed.as_slice() {
            [only] => Ok(*only),
            other => Err(AllowlistError {
                code: TARGET_NOT_ALLOWED.to_string(),
                detail: format!(
                    "allowlist phải có ĐÚNG MỘT đích phát dưới E1, đang có {}",
                    other.len()
                ),
            }),
        }
    }
}

/// Lỗi allowlist (mã + chi tiết). Không dùng `StartupError` để tầng gọi phân biệt "cấu hình allowlist hỏng".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowlistError {
    pub code: String,
    pub detail: String,
}

impl std::fmt::Display for AllowlistError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.code, self.detail)
    }
}

/// Cổng kiểm dùng ở đường TIỀN: trả `Result<(), String>` để cắm thẳng vào bước `TARGET_NOT_ALLOWED`.
pub fn assert_broadcast_target_allowlisted(
    to: Address,
    al: &BroadcastAllowlist,
) -> Result<(), String> {
    al.check(to).map_err(|e| e.to_string())
}

// ───────────────────────────── ARBITRUM ALLOWLIST PARSER ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArbitrumAllowlistConfig {
    pub broadcast: BroadcastAllowlist,
    pub quoter_v2: Address,
    pub tokens: Vec<TokenSpec>,
}

impl ArbitrumAllowlistConfig {
    pub fn find_tradable_token_by_key(&self, key: &str) -> Option<&TokenSpec> {
        TokenSpec::find_by_key(&self.tokens, key).filter(|t| t.tradable)
    }

    pub fn find_tradable_token_by_address(&self, addr: Address) -> Option<&TokenSpec> {
        TokenSpec::find_by_address(&self.tokens, addr).filter(|t| t.tradable)
    }
}

pub fn parse_arbitrum_allowlist_json(raw: &str) -> Result<ArbitrumAllowlistConfig, AllowlistError> {
    let val: serde_json::Value = serde_json::from_str(raw).map_err(|e| AllowlistError {
        code: TARGET_NOT_ALLOWED.to_string(),
        detail: format!("allowlist.arbitrum.json khong hop le: {e}"),
    })?;

    let chain_id = val
        .get("chainId")
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| AllowlistError {
            code: TARGET_NOT_ALLOWED.to_string(),
            detail: "thieu chainId trong allowlist.arbitrum.json".to_string(),
        })?;
    if chain_id != CHAIN_ID_ARBITRUM {
        return Err(AllowlistError {
            code: TARGET_NOT_ALLOWED.to_string(),
            detail: format!("chainId={chain_id} khong phai Arbitrum One ({CHAIN_ID_ARBITRUM})"),
        });
    }

    let swap_router_raw = val
        .get("routersV3")
        .and_then(|r| r.get("swapRouter02"))
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| AllowlistError {
            code: TARGET_NOT_ALLOWED.to_string(),
            detail: "thieu routersV3.swapRouter02".to_string(),
        })?;
    let swap_router = Address::from_str(swap_router_raw.trim()).map_err(|e| AllowlistError {
        code: TARGET_NOT_ALLOWED.to_string(),
        detail: format!("routersV3.swapRouter02 dia chi sai: {e}"),
    })?;

    let quoter_raw = val
        .get("quoterV2")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| AllowlistError {
            code: TARGET_NOT_ALLOWED.to_string(),
            detail: "thieu quoterV2".to_string(),
        })?;
    let quoter_v2 = Address::from_str(quoter_raw.trim()).map_err(|e| AllowlistError {
        code: TARGET_NOT_ALLOWED.to_string(),
        detail: format!("quoterV2 dia chi sai: {e}"),
    })?;

    let mut not_a_broadcast_target = Vec::new();
    for (label, raw_addr) in [
        ("permit2", val.get("permit2").and_then(serde_json::Value::as_str)),
        (
            "routers.2.0",
            val.get("routers")
                .and_then(|r| r.get("2.0"))
                .and_then(serde_json::Value::as_str),
        ),
    ] {
        if let Some(s) = raw_addr {
            let parsed = Address::from_str(s.trim()).map_err(|e| AllowlistError {
                code: TARGET_NOT_ALLOWED.to_string(),
                detail: format!("{label} dia chi sai: {e}"),
            })?;
            not_a_broadcast_target.push(parsed);
        }
    }

    let tokens_obj = val
        .get("tokens")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| AllowlistError {
            code: TARGET_NOT_ALLOWED.to_string(),
            detail: "thieu tokens trong allowlist.arbitrum.json".to_string(),
        })?;

    let mut tokens = Vec::new();
    let mut seen_addrs = HashSet::new();
    for (key, item) in tokens_obj {
        let addr_raw = item
            .get("address")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| AllowlistError {
                code: TARGET_NOT_ALLOWED.to_string(),
                detail: format!("token {key} thieu address"),
            })?;
        let address = Address::from_str(addr_raw.trim()).map_err(|e| AllowlistError {
            code: TARGET_NOT_ALLOWED.to_string(),
            detail: format!("token {key} dia chi sai: {e}"),
        })?;
        if !seen_addrs.insert(address) {
            return Err(AllowlistError {
                code: TARGET_NOT_ALLOWED.to_string(),
                detail: format!("trung dia chi token {address}"),
            });
        }
        let decimals_u64 = item
            .get("decimals")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| AllowlistError {
                code: TARGET_NOT_ALLOWED.to_string(),
                detail: format!("token {key} thieu decimals"),
            })?;
        let decimals = u8::try_from(decimals_u64).map_err(|_| AllowlistError {
            code: TARGET_NOT_ALLOWED.to_string(),
            detail: format!("token {key} decimals khong hop le: {decimals_u64}"),
        })?;
        let tradable = item
            .get("tradable")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let pricing = match item.get("pricing").and_then(serde_json::Value::as_str) {
            Some("eth") => Pricing::Eth,
            Some("usd") => Pricing::Usd,
            _ => Pricing::Other,
        };
        tokens.push(TokenSpec {
            key: key.clone(),
            address,
            decimals,
            symbol: key.clone(),
            tradable,
            pricing,
        });
    }
    tokens.sort_by(|a, b| a.key.cmp(&b.key));

    Ok(ArbitrumAllowlistConfig {
        broadcast: BroadcastAllowlist {
            chain_id,
            allowed: vec![swap_router],
            not_a_broadcast_target,
        },
        quoter_v2,
        tokens,
    })
}

pub fn load_arbitrum_allowlist_file(path: &Path) -> Result<ArbitrumAllowlistConfig, AllowlistError> {
    let raw = std::fs::read_to_string(path).map_err(|e| AllowlistError {
        code: TARGET_NOT_ALLOWED.to_string(),
        detail: format!("khong doc duoc {}: {e}", path.display()),
    })?;
    parse_arbitrum_allowlist_json(&raw)
}

// ───────────────────────────── SOLANA ALLOWLIST PARSER ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolanaPrograms {
    pub jupiter_v6: String,
    pub spl_token: String,
    pub associated_token: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SolanaRentReserves {
    pub min_sol_balance_lamports: u64,
    pub spl_token_account_rent_lamports: u64,
    pub tx_base_fee_lamports: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolanaTokenSpec {
    pub key: String,
    pub mint: String,
    pub mint_bytes: [u8; 32],
    pub decimals: u8,
    pub tradable: bool,
    pub pricing: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolanaAllowlist {
    pub network: String,
    pub chain_id: String,
    pub programs: SolanaPrograms,
    pub jito_tips: Vec<String>,
    pub rent_reserves: SolanaRentReserves,
    pub tokens: Vec<SolanaTokenSpec>,
}

impl SolanaAllowlist {
    pub fn check_program(&self, program_id: &str) -> Result<(), AllowlistError> {
        let p = program_id.trim();
        if p == self.programs.jupiter_v6
            || p == self.programs.spl_token
            || p == self.programs.associated_token
        {
            return Ok(());
        }
        Err(AllowlistError {
            code: TARGET_NOT_ALLOWED.to_string(),
            detail: format!("program Solana {p} khong nam trong allowlist"),
        })
    }

    pub fn check_jito_tip(&self, tip_account: &str) -> Result<(), AllowlistError> {
        let t = tip_account.trim();
        if self.jito_tips.iter().any(|x| x == t) {
            return Ok(());
        }
        Err(AllowlistError {
            code: TARGET_NOT_ALLOWED.to_string(),
            detail: format!("tai khoan Jito tip {t} khong nam trong allowlist"),
        })
    }

    pub fn find_token_by_key(&self, key: &str) -> Option<&SolanaTokenSpec> {
        let k = key.trim();
        self.tokens.iter().find(|t| t.key.eq_ignore_ascii_case(k))
    }

    pub fn find_token_by_mint(&self, mint: &str) -> Option<&SolanaTokenSpec> {
        let m = mint.trim();
        self.tokens.iter().find(|t| t.mint == m)
    }

    pub fn assert_tradable_mint(&self, mint: &str) -> Result<&SolanaTokenSpec, AllowlistError> {
        let spec = self.find_token_by_mint(mint).ok_or_else(|| AllowlistError {
            code: "TOKEN_NOT_ALLOWED".to_string(),
            detail: format!("mint Solana {mint} khong nam trong allowlist"),
        })?;
        if !spec.tradable {
            return Err(AllowlistError {
                code: "ASSET_NOT_TRADABLE".to_string(),
                detail: format!("token Solana {} ({}) tradable=false", spec.key, spec.mint),
            });
        }
        Ok(spec)
    }
}

fn require_solana_addr(raw: Option<&str>, field: &str) -> Result<(String, [u8; 32]), AllowlistError> {
    let s = raw
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .ok_or_else(|| AllowlistError {
            code: TARGET_NOT_ALLOWED.to_string(),
            detail: format!("thieu truong Solana allowlist: {field}"),
        })?;
    let bytes = validate_solana_address(s).map_err(|e| AllowlistError {
        code: TARGET_NOT_ALLOWED.to_string(),
        detail: format!("dia chi Solana khong hop le ({field}): {e}"),
    })?;
    Ok((s.to_string(), bytes))
}

pub fn parse_solana_allowlist_json(raw: &str) -> Result<SolanaAllowlist, AllowlistError> {
    let val: serde_json::Value = serde_json::from_str(raw).map_err(|e| AllowlistError {
        code: TARGET_NOT_ALLOWED.to_string(),
        detail: format!("allowlist.solana.json khong hop le: {e}"),
    })?;

    let network = val
        .get("network")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AllowlistError {
            code: TARGET_NOT_ALLOWED.to_string(),
            detail: "thieu network trong allowlist.solana.json".to_string(),
        })?
        .to_string();
    let chain_id = val
        .get("chainId")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AllowlistError {
            code: TARGET_NOT_ALLOWED.to_string(),
            detail: "thieu chainId trong allowlist.solana.json".to_string(),
        })?
        .to_string();
    if !network.eq_ignore_ascii_case("solana-mainnet")
        || !chain_id.eq_ignore_ascii_case("solana-mainnet")
    {
        return Err(AllowlistError {
            code: TARGET_NOT_ALLOWED.to_string(),
            detail: format!("network/chainId Solana khong hop le: {network}/{chain_id}"),
        });
    }

    let programs_val = val.get("programs").ok_or_else(|| AllowlistError {
        code: TARGET_NOT_ALLOWED.to_string(),
        detail: "thieu programs".to_string(),
    })?;
    let (jupiter_v6, _) = require_solana_addr(
        programs_val.get("jupiterV6").and_then(serde_json::Value::as_str),
        "programs.jupiterV6",
    )?;
    let (spl_token, _) = require_solana_addr(
        programs_val.get("splToken").and_then(serde_json::Value::as_str),
        "programs.splToken",
    )?;
    let (associated_token, _) = require_solana_addr(
        programs_val
            .get("associatedToken")
            .and_then(serde_json::Value::as_str),
        "programs.associatedToken",
    )?;

    let tips_arr = val
        .get("jitoTips")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| AllowlistError {
            code: TARGET_NOT_ALLOWED.to_string(),
            detail: "thieu jitoTips".to_string(),
        })?;
    if tips_arr.is_empty() {
        return Err(AllowlistError {
            code: TARGET_NOT_ALLOWED.to_string(),
            detail: "jitoTips khong duoc rong".to_string(),
        });
    }
    let mut jito_tips = Vec::with_capacity(tips_arr.len());
    let mut seen_tips = HashSet::new();
    for (idx, item) in tips_arr.iter().enumerate() {
        let (addr, _) = require_solana_addr(item.as_str(), &format!("jitoTips[{idx}]"))?;
        if !seen_tips.insert(addr.clone()) {
            return Err(AllowlistError {
                code: TARGET_NOT_ALLOWED.to_string(),
                detail: format!("trung dia chi jitoTips: {addr}"),
            });
        }
        jito_tips.push(addr);
    }

    let rent_val = val.get("rentReserves").ok_or_else(|| AllowlistError {
        code: TARGET_NOT_ALLOWED.to_string(),
        detail: "thieu rentReserves".to_string(),
    })?;
    let rent_reserves = SolanaRentReserves {
        min_sol_balance_lamports: rent_val
            .get("minSolBalanceLamports")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| AllowlistError {
                code: TARGET_NOT_ALLOWED.to_string(),
                detail: "thieu rentReserves.minSolBalanceLamports".to_string(),
            })?,
        spl_token_account_rent_lamports: rent_val
            .get("splTokenAccountRentLamports")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| AllowlistError {
                code: TARGET_NOT_ALLOWED.to_string(),
                detail: "thieu rentReserves.splTokenAccountRentLamports".to_string(),
            })?,
        tx_base_fee_lamports: rent_val
            .get("txBaseFeeLamports")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| AllowlistError {
                code: TARGET_NOT_ALLOWED.to_string(),
                detail: "thieu rentReserves.txBaseFeeLamports".to_string(),
            })?,
    };

    let tokens_obj = val
        .get("tokens")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| AllowlistError {
            code: TARGET_NOT_ALLOWED.to_string(),
            detail: "thieu tokens trong allowlist.solana.json".to_string(),
        })?;
    let mut tokens = Vec::new();
    let mut seen_mints = HashSet::new();
    for (key, item) in tokens_obj {
        let (mint, mint_bytes) = require_solana_addr(
            item.get("mint").and_then(serde_json::Value::as_str),
            &format!("tokens.{key}.mint"),
        )?;
        if !seen_mints.insert(mint.clone()) {
            return Err(AllowlistError {
                code: TARGET_NOT_ALLOWED.to_string(),
                detail: format!("trung mint Solana: {mint}"),
            });
        }
        let decimals_u64 = item
            .get("decimals")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| AllowlistError {
                code: TARGET_NOT_ALLOWED.to_string(),
                detail: format!("tokens.{key} thieu decimals"),
            })?;
        let decimals = u8::try_from(decimals_u64).map_err(|_| AllowlistError {
            code: TARGET_NOT_ALLOWED.to_string(),
            detail: format!("tokens.{key} decimals khong hop le: {decimals_u64}"),
        })?;
        if decimals > 18 {
            return Err(AllowlistError {
                code: TARGET_NOT_ALLOWED.to_string(),
                detail: format!("tokens.{key} decimals vuot gioi han Solana: {decimals}"),
            });
        }
        let tradable = item
            .get("tradable")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let pricing = item
            .get("pricing")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("other")
            .trim()
            .to_ascii_lowercase();
        tokens.push(SolanaTokenSpec {
            key: key.clone(),
            mint,
            mint_bytes,
            decimals,
            tradable,
            pricing,
        });
    }
    tokens.sort_by(|a, b| a.key.cmp(&b.key));

    Ok(SolanaAllowlist {
        network,
        chain_id,
        programs: SolanaPrograms {
            jupiter_v6,
            spl_token,
            associated_token,
        },
        jito_tips,
        rent_reserves,
        tokens,
    })
}

pub fn load_solana_allowlist_file(path: &Path) -> Result<SolanaAllowlist, AllowlistError> {
    let raw = std::fs::read_to_string(path).map_err(|e| AllowlistError {
        code: TARGET_NOT_ALLOWED.to_string(),
        detail: format!("khong doc duoc {}: {e}", path.display()),
    })?;
    parse_solana_allowlist_json(&raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloy::primitives::address;

    const SWAP_ROUTER_02: Address = address!("0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45");
    const UNIVERSAL_ROUTER: Address = address!("0x3fC91A3afd70395Cd496C647d5a6CC9D4B2b7FAD");
    const PERMIT2: Address = address!("0x000000000022D473030F116dDEE9F6B43aC78BA3");
    const ROUTER_2_0: Address = address!("0xa51afafe0263b40edaef0df8781ea9aa03e381a3");

    fn al() -> BroadcastAllowlist {
        BroadcastAllowlist {
            chain_id: 42161,
            allowed: vec![SWAP_ROUTER_02],
            not_a_broadcast_target: vec![UNIVERSAL_ROUTER, PERMIT2, ROUTER_2_0],
        }
    }

    #[test]
    fn chi_swap_router02_duoc_phep_phat() {
        assert!(assert_broadcast_target_allowlisted(SWAP_ROUTER_02, &al()).is_ok());
        assert_eq!(al().single_target().unwrap(), SWAP_ROUTER_02);
    }

    #[test]
    fn universal_router_va_permit2_bi_cam_phat_du_co_trong_allowlist() {
        for bad in [UNIVERSAL_ROUTER, PERMIT2, ROUTER_2_0] {
            let e = assert_broadcast_target_allowlisted(bad, &al()).unwrap_err();
            assert!(e.contains(TARGET_NOT_ALLOWED), "{e}");
            assert!(e.contains("KHÔNG phải đích phát"), "{e}");
        }
    }

    #[test]
    fn dia_chi_la_hoan_toan_bi_cam() {
        let e = assert_broadcast_target_allowlisted(
            address!("0x1111111111111111111111111111111111111111"),
            &al(),
        )
        .unwrap_err();
        assert!(e.contains("không nằm trong allowlist"), "{e}");
    }

    #[test]
    fn allowlist_nhieu_dich_phat_thi_tu_choi_vi_e1_chi_mot() {
        let mut a = al();
        a.allowed.push(UNIVERSAL_ROUTER);
        let e = a.single_target().unwrap_err();
        assert!(e.detail.contains("ĐÚNG MỘT"), "{}", e.detail);
    }

    #[test]
    fn parse_real_arbitrum_allowlist_with_wbtc() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../config/allowlist.arbitrum.json");
        let cfg = load_arbitrum_allowlist_file(&path).unwrap();
        assert_eq!(cfg.broadcast.chain_id, 42161);
        assert_eq!(cfg.broadcast.single_target().unwrap(), SWAP_ROUTER_02);
        let wbtc = cfg.find_tradable_token_by_key("WBTC").unwrap();
        assert_eq!(wbtc.decimals, 8);
        assert_eq!(
            wbtc.address,
            address!("0x2f2a2543B76A4166549F7aaB2e75Bef0aefC5B0f")
        );
        assert_eq!(wbtc.pricing, Pricing::Other);
        assert!(cfg.find_tradable_token_by_key("WETH").is_some());
        assert!(cfg.find_tradable_token_by_key("USDT0").is_some());
        assert!(cfg.find_tradable_token_by_key("USDC").is_none());
    }

    #[test]
    fn parse_real_solana_allowlist_and_reject_invalid() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../config/allowlist.solana.json");
        let sol = load_solana_allowlist_file(&path).unwrap();
        assert_eq!(sol.network, "solana-mainnet");
        assert_eq!(sol.jito_tips.len(), 8);
        assert_eq!(
            sol.programs.jupiter_v6,
            "JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4"
        );
        assert!(sol.check_jito_tip(&sol.jito_tips[0]).is_ok());
        assert!(sol
            .check_jito_tip("11111111111111111111111111111111")
            .is_err());

        let wsol = sol.find_token_by_key("WSOL").unwrap();
        assert!(wsol.tradable);
        assert_eq!(wsol.decimals, 9);
        assert!(sol.assert_tradable_mint(&wsol.mint).is_ok());

        let usdc = sol.find_token_by_key("USDC").unwrap();
        assert!(!usdc.tradable);
        assert_eq!(
            sol.assert_tradable_mint(&usdc.mint).unwrap_err().code,
            "ASSET_NOT_TRADABLE"
        );

        let bad_json = std::fs::read_to_string(&path)
            .unwrap()
            .replace(&sol.jito_tips[0], "invalid-base58-0OIl");
        assert!(parse_solana_allowlist_json(&bad_json).is_err());
    }
}
