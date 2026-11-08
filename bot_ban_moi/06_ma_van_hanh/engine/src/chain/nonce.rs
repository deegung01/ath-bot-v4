//! Làn nonce (§77). Port `argx/src/chain/nonce.ts`.
//!
//! ## Bất biến
//! - **MỘT làn cho một ví** — tuần tự hoá: hai lời gọi `acquire` liên tiếp LUÔN nhận hai nonce khác nhau.
//! - Giao dịch không dùng được (ký lỗi / phát lỗi) ⇒ `release(used = false)` trả nonce lại, nhưng CHỈ
//!   khi nó vẫn là nonce CUỐI (nếu đã có tx sau dùng nonce lớn hơn thì trả lại là tạo lỗ hổng).
//! - Lệch với chain ⇒ `resync()` đọc LẠI từ chain, **KHÔNG tự đoán**.
//! - **KHÔNG** có đường replace/speed-up: §123 — Arbitrum không có mempool công khai, "đẩy giá" một tx
//!   không có nghĩa. Thiếu hàm đó là CỐ Ý (không có gì để gọi).
//!
//! ## §77 vs bản TS — LỆCH CÓ CHỦ Ý (ghi ở notes §5)
//! §77 viết: *"Use: **pending** nonce"*. Bản TS đọc nonce qua viem `getTransactionCount({address})`, mà
//! mặc định `blockTag` của viem là **`latest`** ⇒ bản TS đọc `latest`. Rust đọc `Pending` theo ĐÚNG spec.
//! Khác biệt này có thật về hành vi (ngay sau khi phát tx, `latest` vẫn là nonce cũ ⇒ phát lặp nonce).

use std::collections::BTreeSet;

use crate::chain::types::{Address, BlockTag, ChainReader};

/// Làn nonce đơn luồng của MỘT ví. Chỉ giữ TRẠNG THÁI; cổng đọc chain được truyền vào từng lời gọi
/// (tiêm được ⇒ test không cần mạng).
#[derive(Debug, Clone)]
pub struct NonceLane {
    address: Address,
    next: Option<u64>,
    outstanding: BTreeSet<u64>,
}

impl NonceLane {
    /// Một làn cho một ví — đúng như `new NonceLane(reader, WALLET)` của bản TS.
    pub fn new(address: Address) -> Self {
        Self {
            address,
            next: None,
            outstanding: BTreeSet::new(),
        }
    }

    pub fn address(&self) -> Address {
        self.address
    }

    /// Nonce kế tiếp sẽ cấp (`None` = chưa `init`).
    pub fn expected(&self) -> Option<u64> {
        self.next
    }

    /// Các nonce đang bay, sắp xếp tăng dần.
    pub fn in_flight(&self) -> Vec<u64> {
        self.outstanding.iter().copied().collect()
    }

    /// Có giao dịch CHƯA giải quyết ⇒ KHÔNG được mở làn mới (§87 `noPendingTx`).
    pub fn has_in_flight(&self) -> bool {
        !self.outstanding.is_empty()
    }

    /// Đọc nonce từ chain (`pending` theo §77) và bắt đầu làn mới. Xoá mọi `outstanding`.
    pub fn init(&mut self, reader: &dyn ChainReader) -> Result<u64, String> {
        let on_chain = reader.get_transaction_count(self.address, BlockTag::Pending)?;
        self.next = Some(on_chain);
        self.outstanding.clear();
        Ok(on_chain)
    }

    /// Cấp nonce kế tiếp. `acquire` nhận `&mut self` ⇒ **tuần tự hoá**, hai lời gọi liên tiếp không thể trùng.
    pub fn acquire(&mut self, reader: &dyn ChainReader) -> Result<u64, String> {
        let n = match self.next {
            Some(n) => n,
            None => reader.get_transaction_count(self.address, BlockTag::Pending)?,
        };
        self.next = Some(n + 1);
        self.outstanding.insert(n);
        Ok(n)
    }

    /// Trả nonce lại nếu giao dịch chưa được gửi (`used = false`) và nó vẫn là nonce CUỐI.
    pub fn release(&mut self, nonce: u64, used: bool) {
        self.outstanding.remove(&nonce);
        if !used && self.next == Some(nonce + 1) {
            self.next = Some(nonce);
        }
    }

    /// Đọc lại nonce từ chain (khi nghi ngờ trạng thái) — KHÔNG đoán.
    pub fn resync(&mut self, reader: &dyn ChainReader) -> Result<u64, String> {
        self.init(reader)
    }

    /// Lấy nonce kế tiếp KHÔNG mark used (dùng để peek).
    pub fn peek_next(&mut self, reader: &dyn ChainReader) -> Result<u64, String> {
        match self.next {
            Some(n) => Ok(n),
            None => {
                let n = reader.get_transaction_count(self.address, BlockTag::Pending)?;
                self.next = Some(n);
                Ok(n)
            }
        }
    }

    /// Đánh dấu nonce đã dùng (success) hoặc trả lại (failure).
    pub fn mark_used(&mut self, nonce: u64, success: bool) {
        if success {
            self.outstanding.remove(&nonce);
        } else {
            self.release(nonce, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::mock::mock_reader;
    use crate::chain::types::{SimResult, StateOverride, TokenMetadata, TxReceipt, U256};
    use alloy::primitives::{address, B256};

    const WALLET: Address = address!("0xf05749136b604669fA9d83125AD4f69c8d17d21A");

    /// Bản giả ghi lại `blockTag` mà làn nonce ĐÃ hỏi ⇒ test §77 có răng (đọc `pending`, không `latest`).
    #[derive(Debug)]
    struct TagSpy {
        inner: crate::chain::mock::MockChainReader,
        pub tags: std::cell::RefCell<Vec<BlockTag>>,
    }

    impl ChainReader for TagSpy {
        fn label(&self) -> &str {
            "spy"
        }
        fn expected_chain_id(&self) -> u64 {
            self.inner.expected_chain_id()
        }
        fn get_chain_id(&self) -> Result<u64, String> {
            self.inner.get_chain_id()
        }
        fn get_code(&self, a: Address) -> Result<Option<Vec<u8>>, String> {
            self.inner.get_code(a)
        }
        fn get_balance(&self, a: Address) -> Result<U256, String> {
            self.inner.get_balance(a)
        }
        fn get_transaction_count(&self, a: Address, tag: BlockTag) -> Result<u64, String> {
            self.tags.borrow_mut().push(tag);
            self.inner.get_transaction_count(a, tag)
        }
        fn get_gas_price(&self) -> Result<U256, String> {
            self.inner.get_gas_price()
        }
        fn get_token_metadata(&self, t: Address) -> Result<TokenMetadata, String> {
            self.inner.get_token_metadata(t)
        }
        fn get_token_balance(&self, t: Address, h: Address) -> Result<U256, String> {
            self.inner.get_token_balance(t, h)
        }
        fn get_allowance(&self, t: Address, o: Address, s: Address) -> Result<U256, String> {
            self.inner.get_allowance(t, o, s)
        }
        fn call(&self, to: Address, data: &[u8]) -> Result<Vec<u8>, String> {
            self.inner.call(to, data)
        }
        fn simulate(
            &self,
            f: Address,
            t: Address,
            d: &[u8],
            o: &[StateOverride],
        ) -> Result<SimResult, String> {
            self.inner.simulate(f, t, d, o)
        }
        fn get_tx_receipt(&self, h: B256) -> Result<TxReceipt, String> {
            self.inner.get_tx_receipt(h)
        }
        fn estimate_gas(
            &self,
            f: Option<Address>,
            t: Address,
            d: &[u8],
            v: U256,
        ) -> Result<u64, String> {
            self.inner.estimate_gas(f, t, d, v)
        }
    }

    /// Port `chain.test.ts:291-307`.
    #[test]
    fn cap_tuan_tu_tra_lai_khi_khong_dung_va_resync_tu_chain() {
        let r = mock_reader().with_nonce(WALLET, 7);
        let mut lane = NonceLane::new(WALLET);
        assert_eq!(lane.init(&r).unwrap(), 7);

        let a = lane.acquire(&r).unwrap();
        let b = lane.acquire(&r).unwrap();
        let mut two = [a, b];
        two.sort_unstable();
        assert_eq!(
            two,
            [7, 8],
            "hai lời gọi liên tiếp phải nhận 2 nonce KHÁC nhau"
        );
        assert!(lane.has_in_flight());

        lane.release(b, true); // nonce 8 đã dùng
        lane.release(a, false); // nonce 7 không dùng NHƯNG không còn là nonce cuối
        assert_eq!(lane.expected(), Some(9), "không thu hồi được nonce giữa");
        assert!(!lane.has_in_flight());

        assert_eq!(lane.resync(&r).unwrap(), 7, "resync đọc LẠI từ chain");
    }

    /// Port `chain.test.ts:309-320`.
    #[test]
    fn thu_hoi_duoc_nonce_cuoi_khi_chua_dung() {
        let r = mock_reader().with_nonce(WALLET, 3);
        let mut lane = NonceLane::new(WALLET);
        lane.init(&r).unwrap();
        let n = lane.acquire(&r).unwrap();
        assert_eq!(n, 3);
        assert_eq!(lane.expected(), Some(4));
        lane.release(n, false);
        assert_eq!(
            lane.expected(),
            Some(3),
            "nonce cuối chưa dùng ⇒ trả lại được"
        );
    }

    /// Port `chain.test.ts:322-330`.
    #[test]
    fn dang_co_tx_bay_thi_bao_in_flight() {
        let r = mock_reader().with_nonce(WALLET, 0);
        let mut lane = NonceLane::new(WALLET);
        lane.init(&r).unwrap();
        lane.acquire(&r).unwrap();
        assert!(lane.has_in_flight());
        assert_eq!(lane.in_flight(), vec![0]);
    }

    /// RĂNG cho §77: làn nonce PHẢI hỏi `pending`. Đổi sang `latest` ⇒ test này ĐỎ.
    #[test]
    fn lan_nonce_doc_pending_chu_khong_latest_theo_spec_77() {
        let spy = TagSpy {
            inner: mock_reader().with_nonce(WALLET, 5),
            tags: std::cell::RefCell::new(Vec::new()),
        };
        let mut lane = NonceLane::new(WALLET);
        lane.init(&spy).unwrap();
        lane.acquire(&spy).unwrap();
        lane.resync(&spy).unwrap();
        let tags = spy.tags.borrow().clone();
        assert!(!tags.is_empty());
        assert!(
            tags.iter().all(|t| *t == BlockTag::Pending),
            "§77 bắt buộc `pending`; thực tế {tags:?}"
        );
    }

    /// Bằng chứng HÀNH VI (không chỉ tham số): khi `pending ≠ latest`, làn phải lấy số `pending`.
    #[test]
    fn nonce_pending_khac_latest_thi_dung_so_pending() {
        let r = mock_reader().with_nonce_split(WALLET, 7, 9);
        let mut lane = NonceLane::new(WALLET);
        assert_eq!(
            lane.init(&r).unwrap(),
            9,
            "pending = 9 (7 chỉ là `latest`, đã cũ sau khi phát tx)"
        );
        assert_eq!(
            r.get_transaction_count(WALLET, BlockTag::Latest).unwrap(),
            7
        );
    }

    #[test]
    fn peek_next_khong_mark_used() {
        let r = mock_reader().with_nonce(WALLET, 11);
        let mut lane = NonceLane::new(WALLET);
        assert_eq!(lane.peek_next(&r).unwrap(), 11);
        assert_eq!(lane.peek_next(&r).unwrap(), 11, "peek không tiêu nonce");
        assert!(!lane.has_in_flight());
    }

    #[test]
    fn mark_used_that_bai_thi_tra_lai_con_thanh_cong_thi_khong() {
        let r = mock_reader().with_nonce(WALLET, 1);
        let mut lane = NonceLane::new(WALLET);
        lane.init(&r).unwrap();
        let n = lane.acquire(&r).unwrap();
        lane.mark_used(n, true);
        assert_eq!(lane.expected(), Some(2), "thành công ⇒ KHÔNG trả lại");
        let n2 = lane.acquire(&r).unwrap();
        lane.mark_used(n2, false);
        assert_eq!(lane.expected(), Some(2), "thất bại ⇒ trả lại nonce cuối");
    }
}
