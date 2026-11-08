//! **MỘT cửa ghi duy nhất** + cờ "đã CỐ ghi" cấm retry. §78 (broadcast) + §79 (NO BLIND RETRY).
//!
//! ## Vì sao cờ phải được bật TRƯỚC lời gọi, không phải sau
//! Nếu bật cờ SAU khi `send_raw_transaction` trả về thì mọi lỗi của chính lời gọi đó (RPC timeout SAU
//! khi node ĐÃ nhận tx) sẽ để cờ = false ⇒ lần sau phát LẠI ⇒ **hai tx cho một lệnh**. Đây đúng là lỗ F3
//! đã bịt ở tầng pipeline P9-2 (`BROADCAST_UNCERTAIN`); ở tầng EVM nó được khoá bằng cờ bật TRƯỚC.
//!
//! ## Vì sao là một HÀM, không phải một phương thức của client
//! §79: *"If a transaction has been broadcast: DO NOT SEND ANOTHER TRANSACTION until its state is known"*.
//! Chỉ có ĐÚNG một đường ra chain; mọi thứ khác là ĐỌC. Không có `replace`, không có `speed_up` (§123:
//! Arbitrum không có mempool công khai).

use alloy::primitives::B256;

/// Cổng phát thô — bản THẬT bọc `eth_sendRawTransaction`, bản test đếm số lần gọi.
pub trait RawSender {
    fn send_raw_transaction(&self, raw: &[u8]) -> Result<B256, String>;
}

/// Trạng thái của lần ghi đang xét. `attempted` là cờ CẤM retry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BroadcastAttempt {
    attempted: bool,
    hash: Option<B256>,
    /// Lỗi của lần gọi (nếu có) — giữ lại vì "phát lỗi" KHÁC "chưa phát".
    error: Option<String>,
    /// keccak256(raw) để đối chiếu về sau kể cả khi không có hash tx.
    raw_hash: Option<B256>,
}

impl BroadcastAttempt {
    pub fn new() -> Self {
        Self::default()
    }

    /// Đã CỐ ghi ra chain chưa (cố = đã gọi, dù thành công hay không).
    pub fn attempted(&self) -> bool {
        self.attempted
    }

    pub fn hash(&self) -> Option<B256> {
        self.hash
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn raw_hash(&self) -> Option<B256> {
        self.raw_hash
    }
}

/// Mã lý do khi cố phát lần thứ hai trên cùng một lệnh.
pub const BROADCAST_ALREADY_ATTEMPTED: &str = "BROADCAST_ALREADY_ATTEMPTED";

/// Cửa ghi DUY NHẤT. Trả `Err` nếu đã từng CỐ ghi (kể cả lần trước thất bại) — §79.
pub fn send_raw_once(
    state: &mut BroadcastAttempt,
    sender: &dyn RawSender,
    raw: &[u8],
) -> Result<B256, String> {
    if state.attempted {
        return Err(format!(
            "{BROADCAST_ALREADY_ATTEMPTED}: đã CỐ phát cho lệnh này rồi (hash ghi nhận: {:?}, lỗi lần trước: {:?}) \
             — §79 cấm phát lần hai khi trạng thái tx chưa biết. Người vận hành đối chiếu chain.",
            state.hash, state.error
        ));
    }
    // ⚠️ Bật cờ TRƯỚC lời gọi: lỗi/timeout SAU khi node đã nhận tx vẫn phải khoá đường phát lại.
    state.attempted = true;
    state.raw_hash = Some(alloy::primitives::keccak256(raw));
    match sender.send_raw_transaction(raw) {
        Ok(hash) => {
            state.hash = Some(hash);
            Ok(hash)
        }
        Err(e) => {
            state.error = Some(e.clone());
            Err(format!(
                "{BROADCAST_ALREADY_ATTEMPTED}: phát lỗi ({e}) nhưng tx CÓ THỂ đã ra chain — KHÔNG phát lại. \
                 raw_hash={:?}",
                state.raw_hash
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// Bản giả đếm số lần THỰC SỰ gọi ra ngoài — răng cho "chỉ một cửa ghi".
    struct CountingSender {
        calls: Cell<usize>,
        fail: bool,
    }

    impl RawSender for CountingSender {
        fn send_raw_transaction(&self, _raw: &[u8]) -> Result<B256, String> {
            self.calls.set(self.calls.get() + 1);
            if self.fail {
                Err("RPC timeout (giả lập)".to_string())
            } else {
                Ok(B256::repeat_byte(0xab))
            }
        }
    }

    #[test]
    fn phat_thanh_cong_roi_thi_khong_phat_lan_hai() {
        let sender = CountingSender {
            calls: Cell::new(0),
            fail: false,
        };
        let mut st = BroadcastAttempt::new();
        let hash = send_raw_once(&mut st, &sender, &[1, 2, 3]).unwrap();
        assert_eq!(hash, B256::repeat_byte(0xab));
        assert!(st.attempted());
        assert_eq!(st.hash(), Some(B256::repeat_byte(0xab)));

        let e = send_raw_once(&mut st, &sender, &[1, 2, 3]).unwrap_err();
        assert!(e.contains(BROADCAST_ALREADY_ATTEMPTED), "{e}");
        assert_eq!(sender.calls.get(), 1, "cổng phát chỉ được gọi ĐÚNG MỘT lần");
    }

    /// RĂNG CHÍNH (m6 của P9-2, nay khoá ở tầng EVM): cờ phải bật TRƯỚC lời gọi.
    /// Nếu bật SAU, lần phát lại dưới đây sẽ lọt ra ngoài ⇒ test ĐỎ.
    #[test]
    fn phat_loi_van_phai_khoa_duong_phat_lai() {
        let sender = CountingSender {
            calls: Cell::new(0),
            fail: true,
        };
        let mut st = BroadcastAttempt::new();
        let e = send_raw_once(&mut st, &sender, &[9, 9]).unwrap_err();
        assert!(e.contains("CÓ THỂ đã ra chain"), "{e}");
        assert!(st.attempted(), "cờ 'đã CỐ ghi' phải bật dù lời gọi lỗi");
        assert!(st.hash().is_none());
        assert_eq!(st.error(), Some("RPC timeout (giả lập)"));
        assert!(
            st.raw_hash().is_some(),
            "phải lưu keccak256(raw) để đối chiếu"
        );

        let e2 = send_raw_once(&mut st, &sender, &[9, 9]).unwrap_err();
        assert!(e2.contains(BROADCAST_ALREADY_ATTEMPTED), "{e2}");
        assert_eq!(
            sender.calls.get(),
            1,
            "lỗi KHÔNG được mở lại đường phát — nếu không sẽ có HAI tx cho một lệnh"
        );
    }

    #[test]
    fn raw_khac_nhau_van_khong_mo_lai_duoc_cua_ghi() {
        let sender = CountingSender {
            calls: Cell::new(0),
            fail: false,
        };
        let mut st = BroadcastAttempt::new();
        send_raw_once(&mut st, &sender, &[1]).unwrap();
        // raw khác (tx khác) trên CÙNG lệnh ⇒ vẫn bị chặn: cờ thuộc về LỆNH, không thuộc về raw.
        assert!(send_raw_once(&mut st, &sender, &[2]).is_err());
        assert_eq!(sender.calls.get(), 1);
    }
}
