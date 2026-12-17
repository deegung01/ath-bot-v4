//! Cổng đọc chain "KHÔNG DÙNG ĐƯỢC" — mọi lời gọi trả `Err(CHAIN_OFFLINE: <lý do>)`.
//!
//! Vì sao cần một kiểu riêng thay vì dùng `engine::chain::mock::MockChainReader` ở tiến trình THẬT:
//! `MockChainReader` giữ nhật ký `RefCell<Vec<..>>` ⇒ **không** `Sync`, mà `AppState.reader` phải
//! `Send + Sync` để chạy trong `spawn_blocking` của Axum. Bản giả này chỉ có chuỗi ⇒ `Sync` thật, và
//! hành vi của nó đúng điều ta muốn nói với người vận hành: **cổng chain không dùng được** ⇒ mọi số suy
//! từ chain sẽ là `null` + `notes` (KHÔNG bịa số), dashboard vẫn mở được.

use alloy::primitives::{Address, B256, U256};

use engine::chain::types::{
    BlockTag, ChainReader, SimResult, StateOverride, TokenMetadata, TxReceipt, CHAIN_ID_ARBITRUM,
};

/// Reader "offline": trả lỗi cho MỌI lời gọi, kèm lý do đọc được.
#[derive(Debug, Clone)]
pub struct OfflineChainReader {
    /// Nhãn để log (`label()` của `ChainReader`).
    label: String,
    chain_id: u64,
    /// Vì sao cổng chain không dùng được (đã được lọc: không chứa URL/khoá).
    reason: String,
}

impl OfflineChainReader {
    /// Dựng reader offline với lý do đọc được (KHÔNG truyền URL RPC/khóa vào đây).
    pub fn new(label: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            chain_id: CHAIN_ID_ARBITRUM,
            reason: reason.into(),
        }
    }

    fn fail<T>(&self) -> Result<T, String> {
        Err(format!("CHAIN_OFFLINE: {}", self.reason))
    }
}

impl ChainReader for OfflineChainReader {
    fn label(&self) -> &str {
        &self.label
    }

    fn expected_chain_id(&self) -> u64 {
        self.chain_id
    }

    fn get_chain_id(&self) -> Result<u64, String> {
        self.fail()
    }

    fn get_code(&self, _address: Address) -> Result<Option<Vec<u8>>, String> {
        self.fail()
    }

    fn get_balance(&self, _address: Address) -> Result<U256, String> {
        self.fail()
    }

    fn get_transaction_count(&self, _address: Address, _tag: BlockTag) -> Result<u64, String> {
        self.fail()
    }

    fn get_gas_price(&self) -> Result<U256, String> {
        self.fail()
    }

    fn get_token_metadata(&self, _token: Address) -> Result<TokenMetadata, String> {
        self.fail()
    }

    fn get_token_balance(&self, _token: Address, _holder: Address) -> Result<U256, String> {
        self.fail()
    }

    fn get_allowance(
        &self,
        _token: Address,
        _owner: Address,
        _spender: Address,
    ) -> Result<U256, String> {
        self.fail()
    }

    fn call(&self, _to: Address, _data: &[u8]) -> Result<Vec<u8>, String> {
        self.fail()
    }

    fn simulate(
        &self,
        _from: Address,
        _to: Address,
        _data: &[u8],
        _state_override: &[StateOverride],
    ) -> Result<SimResult, String> {
        self.fail()
    }

    fn get_tx_receipt(&self, _hash: B256) -> Result<TxReceipt, String> {
        self.fail()
    }

    fn estimate_gas(
        &self,
        _from: Option<Address>,
        _to: Address,
        _data: &[u8],
        _value: U256,
    ) -> Result<u64, String> {
        self.fail()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RĂNG: reader offline phải trả LỖI cho mọi lời gọi (nếu một hàm lỡ trả `Ok`, dashboard sẽ hiện
    /// số bịa từ một cổng không tồn tại — đúng lớp lỗi B10).
    #[test]
    fn moi_loi_goi_deu_tra_loi_chu_khong_bia_so() {
        let reader = OfflineChainReader::new("offline-test", "RPC không trả lời");
        assert!(reader.get_chain_id().is_err());
        assert!(reader.get_code(Address::ZERO).is_err());
        assert!(reader.get_balance(Address::ZERO).is_err());
        assert!(reader
            .get_transaction_count(Address::ZERO, BlockTag::Pending)
            .is_err());
        assert!(reader.get_gas_price().is_err());
        assert!(reader.get_token_metadata(Address::ZERO).is_err());
        assert!(reader
            .get_token_balance(Address::ZERO, Address::ZERO)
            .is_err());
        assert!(reader
            .get_allowance(Address::ZERO, Address::ZERO, Address::ZERO)
            .is_err());
        assert!(reader.call(Address::ZERO, &[]).is_err());
        assert!(reader
            .simulate(Address::ZERO, Address::ZERO, &[], &[])
            .is_err());
        assert!(reader.get_tx_receipt(B256::ZERO).is_err());
        assert!(reader
            .estimate_gas(None, Address::ZERO, &[], U256::ZERO)
            .is_err());
        let error = reader.get_chain_id().unwrap_err();
        assert!(error.starts_with("CHAIN_OFFLINE"), "{error}");
        assert!(error.contains("RPC không trả lời"));
    }

    /// Reader offline phải `Send + Sync` (điều kiện để nằm trong `AppState` và `spawn_blocking`).
    #[test]
    fn reader_offline_la_send_va_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<OfflineChainReader>();
    }
}
