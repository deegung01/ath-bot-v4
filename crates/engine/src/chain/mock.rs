//! Bản GIẢ của [`ChainReader`] — test không cần mạng, không cần RPC thật.
//!
//! Port tinh thần `argx/tests/helpers/mockReader.ts`: tra kết quả `eth_call` theo **chính xác**
//! `(to, data)` trước, rồi tới ký tự đại diện theo `to` (hữu ích khi calldata do code sinh).

use std::cell::RefCell;
use std::collections::HashMap;

use crate::chain::types::*;

/// Bản giả có thể lập trình. Mọi map đều tra theo ĐỊA CHỈ (không theo tên/symbol — Rule 4).
#[derive(Debug, Default)]
pub struct MockChainReader {
    chain_id: u64,
    expected: u64,
    code: HashMap<Address, Option<Vec<u8>>>,
    balances: HashMap<Address, U256>,
    nonce_pending: HashMap<Address, u64>,
    nonce_latest: HashMap<Address, u64>,
    gas_price: U256,
    metadata: HashMap<Address, TokenMetadata>,
    token_balances: HashMap<(Address, Address), U256>,
    allowances: HashMap<(Address, Address, Address), U256>,
    calls_exact: HashMap<(Address, Vec<u8>), Vec<u8>>,
    calls_wildcard: HashMap<Address, Vec<u8>>,
    simulations: HashMap<(Address, Address, Vec<u8>), SimResult>,
    simulate_default: Option<SimResult>,
    receipts: HashMap<B256, TxReceipt>,
    gas_estimates: HashMap<(Address, Vec<u8>), u64>,
    gas_estimate_default: Option<u64>,
    /// Nhật ký mọi `eth_call` ĐỌC — dùng để khẳng định route A thật sự hỏi chain (E1).
    pub call_log: RefCell<Vec<(Address, Vec<u8>)>>,
}

/// Bản giả mặc định: chain 42161, gas 0,02 gwei (số đo thật 2026-10-07).
pub fn mock_reader() -> MockChainReader {
    MockChainReader {
        chain_id: CHAIN_ID_ARBITRUM,
        expected: CHAIN_ID_ARBITRUM,
        gas_price: U256::from(20_000_000u64),
        ..Default::default()
    }
}

impl MockChainReader {
    pub fn new() -> Self {
        mock_reader()
    }

    /// Trả cùng một kết quả cho MỌI `eth_call` tới `to` (kể cả calldata khác).
    pub fn with_call(mut self, to: Address, ret: Vec<u8>) -> Self {
        self.calls_wildcard.insert(to, ret);
        self
    }

    /// Trả kết quả cho ĐÚNG cặp `(to, data)`.
    pub fn with_call_exact(mut self, to: Address, data: Vec<u8>, ret: Vec<u8>) -> Self {
        self.calls_exact.insert((to, data), ret);
        self
    }

    /// `None` ⇔ EOA; `Some(&[])` ⇔ code rỗng (`0x`) — cũng là EOA. `Some(bytecode)` ⇔ ví hợp đồng.
    pub fn with_code(mut self, address: Address, code: Option<Vec<u8>>) -> Self {
        self.code.insert(address, code);
        self
    }

    pub fn with_balance(mut self, address: Address, wei: U256) -> Self {
        self.balances.insert(address, wei);
        self
    }

    pub fn with_nonce(mut self, address: Address, nonce: u64) -> Self {
        self.nonce_pending.insert(address, nonce);
        self.nonce_latest.insert(address, nonce);
        self
    }

    /// `pending` KHÁC `latest` — trạng thái thật ngay sau khi phát tx (tx đang bay).
    /// Dùng để chứng minh §77 (`pending`) khác `latest` về HÀNH VI, không chỉ về tham số.
    pub fn with_nonce_split(mut self, address: Address, latest: u64, pending: u64) -> Self {
        self.nonce_latest.insert(address, latest);
        self.nonce_pending.insert(address, pending);
        self
    }

    pub fn with_gas_price(mut self, wei: U256) -> Self {
        self.gas_price = wei;
        self
    }

    pub fn with_metadata(mut self, token: Address, m: TokenMetadata) -> Self {
        self.metadata.insert(token, m);
        self
    }

    pub fn with_token_balance(mut self, token: Address, holder: Address, raw: U256) -> Self {
        self.token_balances.insert((token, holder), raw);
        self
    }

    pub fn with_allowance(
        mut self,
        token: Address,
        owner: Address,
        spender: Address,
        raw: U256,
    ) -> Self {
        self.allowances.insert((token, owner, spender), raw);
        self
    }

    pub fn with_simulate(
        mut self,
        from: Address,
        to: Address,
        data: Vec<u8>,
        r: SimResult,
    ) -> Self {
        self.simulations.insert((from, to, data), r);
        self
    }

    pub fn with_simulate_default(mut self, r: SimResult) -> Self {
        self.simulate_default = Some(r);
        self
    }

    pub fn with_receipt(mut self, hash: B256, r: TxReceipt) -> Self {
        self.receipts.insert(hash, r);
        self
    }

    pub fn with_estimate_gas(mut self, to: Address, data: Vec<u8>, gas: u64) -> Self {
        self.gas_estimates.insert((to, data), gas);
        self
    }

    pub fn with_estimate_gas_default(mut self, gas: u64) -> Self {
        self.gas_estimate_default = Some(gas);
        self
    }

    /// Số lời gọi ĐỌC tới `to` (đếm được bao nhiêu lần route A thật sự hỏi chain).
    pub fn call_count(&self, to: Address) -> usize {
        self.call_log
            .borrow()
            .iter()
            .filter(|(a, _)| *a == to)
            .count()
    }

    /// Dữ liệu của lời gọi ĐỌC thứ `i` tới `to`.
    pub fn call_data(&self, to: Address, i: usize) -> Option<Vec<u8>> {
        self.call_log
            .borrow()
            .iter()
            .filter(|(a, _)| *a == to)
            .nth(i)
            .map(|(_, d)| d.clone())
    }
}

impl ChainReader for MockChainReader {
    fn label(&self) -> &str {
        "mock"
    }

    fn expected_chain_id(&self) -> u64 {
        self.expected
    }

    fn get_chain_id(&self) -> Result<u64, String> {
        Ok(self.chain_id)
    }

    fn get_code(&self, address: Address) -> Result<Option<Vec<u8>>, String> {
        Ok(self.code.get(&address).cloned().unwrap_or(None))
    }

    fn get_balance(&self, address: Address) -> Result<U256, String> {
        Ok(self.balances.get(&address).copied().unwrap_or(U256::ZERO))
    }

    fn get_transaction_count(&self, address: Address, tag: BlockTag) -> Result<u64, String> {
        let m = match tag {
            BlockTag::Pending => &self.nonce_pending,
            BlockTag::Latest => &self.nonce_latest,
        };
        Ok(m.get(&address).copied().unwrap_or(0))
    }

    fn get_gas_price(&self) -> Result<U256, String> {
        Ok(self.gas_price)
    }

    fn get_token_metadata(&self, token: Address) -> Result<TokenMetadata, String> {
        self.metadata
            .get(&token)
            .cloned()
            .ok_or_else(|| format!("không có metadata cho {token} (giả lập)"))
    }

    fn get_token_balance(&self, token: Address, holder: Address) -> Result<U256, String> {
        Ok(self
            .token_balances
            .get(&(token, holder))
            .copied()
            .unwrap_or(U256::ZERO))
    }

    fn get_allowance(
        &self,
        token: Address,
        owner: Address,
        spender: Address,
    ) -> Result<U256, String> {
        Ok(self
            .allowances
            .get(&(token, owner, spender))
            .copied()
            .unwrap_or(U256::ZERO))
    }

    fn call(&self, to: Address, data: &[u8]) -> Result<Vec<u8>, String> {
        self.call_log.borrow_mut().push((to, data.to_vec()));
        if let Some(r) = self.calls_exact.get(&(to, data.to_vec())) {
            return Ok(r.clone());
        }
        if let Some(r) = self.calls_wildcard.get(&to) {
            return Ok(r.clone());
        }
        Ok(Vec::new())
    }

    fn simulate(
        &self,
        from: Address,
        to: Address,
        data: &[u8],
        _state_override: &[StateOverride],
    ) -> Result<SimResult, String> {
        if let Some(r) = self.simulations.get(&(from, to, data.to_vec())) {
            return Ok(r.clone());
        }
        if let Some(r) = &self.simulate_default {
            return Ok(r.clone());
        }
        Ok(SimResult::success(Vec::new()))
    }

    fn get_tx_receipt(&self, hash: B256) -> Result<TxReceipt, String> {
        Ok(self.receipts.get(&hash).cloned().unwrap_or_default())
    }

    fn estimate_gas(
        &self,
        _from: Option<Address>,
        to: Address,
        data: &[u8],
        _value: U256,
    ) -> Result<u64, String> {
        if let Some(g) = self.gas_estimates.get(&(to, data.to_vec())) {
            return Ok(*g);
        }
        self.gas_estimate_default
            .ok_or_else(|| "estimate_gas chưa được lập trình trong bản giả".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloy::primitives::address;

    #[test]
    fn ban_gia_tra_dung_theo_dia_chi_khong_theo_ten() {
        let a = address!("0x1111111111111111111111111111111111111111");
        let r = mock_reader().with_code(a, Some(vec![0xef, 0x01, 0x00]));
        assert_eq!(r.get_code(a).unwrap(), Some(vec![0xef, 0x01, 0x00]));
        assert_eq!(
            r.get_code(address!("0x2222222222222222222222222222222222222222"))
                .unwrap(),
            None
        );
    }

    #[test]
    fn doc_nonce_pending_va_latest_tach_biet() {
        let a = address!("0x1111111111111111111111111111111111111111");
        let mut r = mock_reader();
        r.nonce_pending.insert(a, 9);
        r.nonce_latest.insert(a, 7);
        assert_eq!(r.get_transaction_count(a, BlockTag::Pending).unwrap(), 9);
        assert_eq!(r.get_transaction_count(a, BlockTag::Latest).unwrap(), 7);
    }
}
