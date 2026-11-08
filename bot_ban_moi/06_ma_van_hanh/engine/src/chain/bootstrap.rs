//! ĐIỂM KHỞI ĐỘNG của tầng EVM (P9-3) — nơi duy nhất biến "hằng số + hàm" thành "cổng đã sẵn sàng".
//!
//! Vì sao cần file này: [`AlloyChainReader`]/[`AlloyRawSender`] là hai cổng THẬT, nhưng chỉ được DỰNG ở
//! test thì chúng chưa phải sản phẩm. Tầng gọi (P9-4/P9-5) cần một hàm khởi động mà nó **không thể dùng
//! sai**: cấu hình sai ⇒ `Err` kèm mã, chứ không phải một reader "trông như chạy được".
//!
//! ## Hai bất biến được THI HÀNH ở đây (không chỉ ghi trong tài liệu)
//! 1. **`PRIVATE_KEY` phải TRỐNG khi chưa `MODE=LIVE`** (luật cứng của BRIEF_P9: *"KHÔNG ký, KHÔNG phát,
//!    KHÔNG ví thật cho tới P9-6. `PRIVATE_KEY` phải vẫn TRỐNG"*). Có khoá mà chạy PAPER/DRY_RUN ⇒ TỪ CHỐI.
//!    Đây là bất biến duy nhất trong dự án mà MỘT lần vi phạm là đủ để mất tiền thật.
//! 2. **chainId phải khớp** (§3/§153). Sai chain ⇒ FAIL STARTUP, KHÔNG BAO GIỜ tự chuyển mạng.
//!
//! ## NỢ ĐÃ GHI (không giấu)
//! `client.ts` của bản TS failover theo TỪNG LỜI GỌI (`withFailover`: lỗi ⇒ chuyển vĩnh viễn sang RPC dự
//! phòng). Ở đây mới có: chọn endpoint lúc KHỞI ĐỘNG (thử primary, không verify được thì sang fallback).
//! Failover giữa đường (RPC chết lúc đang chạy) **để lại P9-4** cùng chỗ với vòng đọc dashboard — ghi vào
//! notes §5 để không ai tưởng là đã xong.

use crate::chain::allowlist::BroadcastAllowlist;
use crate::chain::alloy_reader::{AlloyChainReader, AlloyRawSender};
use crate::chain::types::{ChainReader, StartupError, CHAIN_ID_ARBITRUM};
use crate::config::{Mode, RuntimeConfig};
use std::sync::Arc;

/// Cổng EVM đã sẵn sàng: ĐỌC + GHI (ghi vẫn phải đi qua [`crate::chain::writer::send_raw_once`]) + allowlist.
pub struct EvmPorts {
    reader: Arc<AlloyChainReader>,
    /// Endpoint dự phòng — `None` nếu cấu hình không có hoặc chính nó cũng không verify được.
    fallback: Option<Arc<AlloyChainReader>>,
    /// Nhãn endpoint đang dùng (`"primary"`/`"fallback"`).
    active: std::cell::Cell<bool>,
    sender: AlloyRawSender,
    allowlist: BroadcastAllowlist,
}

impl std::fmt::Debug for EvmPorts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EvmPorts")
            .field("label", &self.reader.label())
            .field("has_fallback", &self.fallback.is_some())
            .field("allowlist_targets", &self.allowlist.allowed.len())
            .finish()
    }
}

impl EvmPorts {
    /// Endpoint ĐANG dùng (as Arc để có thể clone).
    pub fn reader(&self) -> Arc<dyn ChainReader + Send + Sync> {
        match (&self.fallback, self.active.get()) {
            (Some(f), true) => f.clone(),
            _ => self.reader.clone(),
        }
    }

    /// Cổng PHÁT (chỉ được gọi qua MỘT cửa `writer::send_raw_once`).
    pub fn sender(&self) -> &dyn crate::chain::writer::RawSender {
        &self.sender
    }

    pub fn allowlist(&self) -> &BroadcastAllowlist {
        &self.allowlist
    }

    /// Đích approve/broadcast duy nhất dưới E1 (E2/E3).
    pub fn router(&self) -> Result<crate::Address, StartupError> {
        self.allowlist
            .single_target()
            .map_err(|e| StartupError::new(e.code, e.detail))
    }

    /// Kiểm chain ở STARTUP: primary trước, không được thì thử fallback (và ở lại fallback).
    /// Sai cả hai ⇒ `CHAIN_NOT_VERIFIED` (fail-closed, không "đoán" chain).
    pub fn verify_startup(&self) -> Result<u64, StartupError> {
        match self.reader.verify_chain() {
            Ok(id) => Ok(id),
            Err(primary_err) => match &self.fallback {
                Some(f) => match f.verify_chain() {
                    Ok(id) => {
                        self.active.set(true);
                        Ok(id)
                    }
                    Err(fb_err) => Err(StartupError::new(
                        "CHAIN_NOT_VERIFIED",
                        format!("cả RPC chính và dự phòng đều không verify được chain — chính: {primary_err}; dự phòng: {fb_err}"),
                    )),
                },
                None => Err(StartupError::new(
                    "CHAIN_NOT_VERIFIED",
                    format!("không verify được chainId qua RPC chính: {primary_err}"),
                )),
            },
        }
    }
}

/// Dựng cổng EVM từ cấu hình. **Không** chạm mạng (mạng do [`EvmPorts::verify_startup`] làm) ⇒ test được
/// không cần internet, còn production thì gọi cả hai.
pub fn connect(
    cfg: &RuntimeConfig,
    rpc_url_primary: &str,
    rpc_url_fallback: Option<&str>,
    allowlist: BroadcastAllowlist,
) -> Result<EvmPorts, StartupError> {
    if !matches!(cfg.mode, Mode::Live) && cfg.private_key_present {
        return Err(StartupError::new(
            "PRIVATE_KEY_NOT_EMPTY_WHEN_NOT_LIVE",
            format!(
                "MODE={} nhưng PRIVATE_KEY CÓ giá trị. Luật cứng của P9: chưa LIVE thì PRIVATE_KEY phải \
                 TRỐNG (không ký, không phát, không ví thật). TỪ CHỐI KHỞI ĐỘNG.",
                cfg.mode.as_str()
            ),
        ));
    }
    if allowlist.chain_id != CHAIN_ID_ARBITRUM {
        return Err(StartupError::new(
            "CHAIN_NOT_VERIFIED",
            format!(
                "allowlist khai chainId={} nhưng bot chỉ chạy Arbitrum One ({CHAIN_ID_ARBITRUM})",
                allowlist.chain_id
            ),
        ));
    }
    let reader = Arc::new(AlloyChainReader::new(
        rpc_url_primary,
        allowlist.chain_id,
        "primary",
    )?);
    let fallback = match rpc_url_fallback.map(str::trim).filter(|s| !s.is_empty()) {
        Some(url) => Some(Arc::new(AlloyChainReader::new(
            url,
            allowlist.chain_id,
            "fallback",
        )?)),
        None => None,
    };
    let sender = AlloyRawSender::new(rpc_url_primary, "primary")?;
    Ok(EvmPorts {
        reader,
        fallback,
        active: std::cell::Cell::new(false),
        sender,
        allowlist,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::allowlist::BroadcastAllowlist;
    use alloy::primitives::address;

    const ROUTER: crate::Address = address!("0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45");

    /// Allowlist tối thiểu (đúng một đích phát, như E2).
    fn allowlist() -> BroadcastAllowlist {
        BroadcastAllowlist {
            chain_id: CHAIN_ID_ARBITRUM,
            allowed: vec![ROUTER],
            not_a_broadcast_target: vec![],
        }
    }

    fn cfg(mode: Mode, key_present: bool) -> RuntimeConfig {
        // Dựng qua CHÍNH `load_from_env_text` (không tự lắp struct) ⇒ test cũng phủ đường đọc `.env`.
        let text = format!(
            "MODE={}\nDASHBOARD_HOST=127.0.0.1\nDASHBOARD_PORT=8787\nDASHBOARD_AUTH_TOKEN=token-test\nPRIVATE_KEY={}\n",
            mode.as_str(),
            if key_present { "0x1111111111111111111111111111111111111111111111111111111111111111" } else { "" }
        );
        crate::config::load_from_env_text(&text).expect("cấu hình mẫu phải hợp lệ")
    }

    /// RĂNG: luật cứng "chưa LIVE ⇒ PRIVATE_KEY TRỐNG" phải được THI HÀNH, không phải ghi chú.
    #[test]
    fn private_key_co_gia_tri_khi_chua_live_thi_tu_choi_khoi_dong() {
        for mode in [Mode::DryRun, Mode::Paper] {
            let e = connect(&cfg(mode, true), "http://127.0.0.1:1", None, allowlist()).unwrap_err();
            assert_eq!(
                e.code,
                "PRIVATE_KEY_NOT_EMPTY_WHEN_NOT_LIVE",
                "MODE={} + có khoá ⇒ phải TỪ CHỐI",
                mode.as_str()
            );
            assert!(e.message.contains("TRỐNG"), "{}", e.message);
        }
        // LIVE + có khoá ⇒ cho phép DỰNG cổng (việc ký/phát thật vẫn chờ P9-6).
        assert!(connect(
            &cfg(Mode::Live, true),
            "http://127.0.0.1:1",
            None,
            allowlist()
        )
        .is_ok());
    }

    #[test]
    fn chain_id_cua_allowlist_khac_arbitrum_thi_tu_choi() {
        let mut al = allowlist();
        al.chain_id = 1; // mainnet
        let e = connect(&cfg(Mode::Paper, false), "http://127.0.0.1:1", None, al).unwrap_err();
        assert_eq!(e.code, "CHAIN_NOT_VERIFIED");
        assert!(e.message.contains("42161"), "{}", e.message);
    }

    #[test]
    fn rpc_url_hong_thi_bad_rpc_url() {
        let e = connect(
            &cfg(Mode::Paper, false),
            "khong-phai-url",
            None,
            allowlist(),
        )
        .unwrap_err();
        assert_eq!(e.code, "BAD_RPC_URL");
        // Fallback hỏng cũng bị bắt (không nuốt).
        let e2 = connect(
            &cfg(Mode::Paper, false),
            "http://127.0.0.1:1",
            Some("cung-khong-phai-url"),
            allowlist(),
        )
        .unwrap_err();
        assert_eq!(e2.code, "BAD_RPC_URL");
    }

    #[test]
    fn dung_duoc_cong_evm_khong_can_mang_va_router_lay_tu_allowlist() {
        let p = connect(
            &cfg(Mode::Paper, false),
            "http://127.0.0.1:1",
            Some("http://127.0.0.1:2"),
            allowlist(),
        )
        .unwrap();
        assert_eq!(
            p.router().unwrap(),
            ROUTER,
            "đích phát = swapRouter02 của allowlist"
        );
        assert!(format!("{p:?}").contains("has_fallback: true"));
        assert!(
            !format!("{p:?}").contains("127.0.0.1"),
            "Debug không in URL"
        );
    }

    /// Endpoint chết: startup phải FAIL-CLOSED với `CHAIN_NOT_VERIFIED`, không "đoán" chain.
    #[test]
    fn verify_startup_voi_rpc_chet_thi_fail_closed() {
        let p = connect(
            &cfg(Mode::Paper, false),
            "http://127.0.0.1:1",
            None,
            allowlist(),
        )
        .unwrap();
        let e = p.verify_startup().unwrap_err();
        assert_eq!(e.code, "CHAIN_NOT_VERIFIED");
        assert!(e.message.contains("không verify được"), "{}", e.message);
    }

    /// Allowlist rỗng ⇒ `router()` phải Err (không có đích phát nào để dùng).
    #[test]
    fn allowlist_rong_thi_khong_co_router() {
        let al = BroadcastAllowlist {
            chain_id: CHAIN_ID_ARBITRUM,
            allowed: vec![],
            not_a_broadcast_target: vec![],
        };
        let p = connect(&cfg(Mode::Paper, false), "http://127.0.0.1:1", None, al).unwrap();
        let e = p.router().unwrap_err();
        assert_eq!(e.code, "TARGET_NOT_ALLOWED");
    }
}
