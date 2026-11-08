//! Allowlist đích PHÁT. §E2/Rule 5/§171: đích broadcast phải nằm trong allowlist, và dưới E1 **chỉ**
//! `routersV3.swapRouter02` được làm đích — Universal Router vẫn nằm trong file allowlist nhưng
//! **KHÔNG** phải đích phát khi E1 còn hiệu lực (`argx/src/verify/allowlist.ts:88`).
//!
//! Vì sao tách khỏi `chain/types.rs`: đây là một QUYẾT ĐỊNH CHÍNH SÁCH (được phát tới đâu), không phải
//! một chi tiết kỹ thuật của ABI — và nó phải kiểm được bằng một hàm THUẦN, có test, không cần mạng.

use crate::chain::types::Address;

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
}
