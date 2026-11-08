//! Ví: phân loại EOA / ví hợp đồng / EIP-7702 + `assertSignerMatches`. Port `argx/src/chain/wallet.ts`
//! (phần danh tính + chặn ví), §Part F, §3, §129.
//!
//! ## Vì sao chặn ví có CODE (§Part F)
//! Bot ký bằng khoá riêng giả định ví là **EOA thuần**. Ví hợp đồng (multisig, smart account) không ký
//! được bằng secp256k1; ví **EIP-7702** thì "EOA" đã uỷ quyền code cho một delegate — chữ ký vẫn hợp lệ
//! nhưng hành vi tx do delegate quyết định, tức là **không còn là giao dịch mình dựng**. Cả hai ⇒ FAIL
//! STARTUP, không đoán, không "thử xem có chạy được không".
//!
//! Địa chỉ uỷ quyền EIP-7702 trên chain có dạng `0xef0100 || <địa chỉ delegate 20 byte>` — chính xác
//! 23 byte. Nhận ra tiền tố này để báo cho người ĐÚNG bản chất vấn đề (khác hẳn "ví hợp đồng").

use std::str::FromStr;

use alloy::primitives::Address;
use alloy::signers::local::PrivateKeySigner;

use crate::chain::types::{ChainReader, StartupError, TokenSpec, U256};

/// Tiền tố "designator" uỷ quyền EIP-7702 (EIP-7702 §Delegation Designator).
pub const EIP7702_DESIGNATOR_PREFIX: [u8; 3] = [0xef, 0x01, 0x00];

/// Loại ví theo CODE trên chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WalletKind {
    /// Không có code (`None` hoặc `0x`) — ký được bằng khoá riêng.
    Eoa,
    /// Có bytecode ⇒ ví hợp đồng (multisig/smart account) — bot KHÔNG dùng được.
    Contract,
    /// `0xef0100…` ⇒ EOA đã uỷ quyền cho một delegate (EIP-7702) — bot KHÔNG dùng được.
    Eip7702,
}

impl WalletKind {
    pub fn as_str(self) -> &'static str {
        match self {
            WalletKind::Eoa => "EOA",
            WalletKind::Contract => "CONTRACT",
            WalletKind::Eip7702 => "EIP7702",
        }
    }

    pub fn is_eoa(self) -> bool {
        self == WalletKind::Eoa
    }
}

/// Phân loại ví theo code trả về từ `eth_getCode`.
pub fn classify_wallet_code(code: Option<&[u8]>) -> WalletKind {
    match code {
        // `None` và code RỖNG (`0x`) đều là EOA — §Part F: `!code || code === '0x'`.
        None | Some([]) => WalletKind::Eoa,
        Some(c) if c.starts_with(&EIP7702_DESIGNATOR_PREFIX) => WalletKind::Eip7702,
        Some(_) => WalletKind::Contract,
    }
}

/// Ảnh chụp tối thiểu của ví cho đường ký: danh tính + loại + nonce + ETH trả phí.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WalletState {
    pub address: Address,
    pub kind: WalletKind,
    pub code_len: usize,
    /// §77: nonce đọc ở `pending` (đây là số làn nonce sẽ dùng).
    pub nonce_pending: u64,
    /// Nonce ở `latest` — giữ lại để ĐỐI CHIẾU, không dùng để cấp nonce.
    pub nonce_latest: u64,
    pub native_wei: U256,
}

/// Đọc trạng thái ví. Chỉ ĐỌC; không ký, không phát.
pub fn read_wallet_state(
    reader: &dyn ChainReader,
    address: Address,
) -> Result<WalletState, String> {
    let code = reader.get_code(address)?;
    let kind = classify_wallet_code(code.as_deref());
    let nonce_pending =
        reader.get_transaction_count(address, crate::chain::types::BlockTag::Pending)?;
    let nonce_latest =
        reader.get_transaction_count(address, crate::chain::types::BlockTag::Latest)?;
    let native_wei = reader.get_balance(address)?;
    Ok(WalletState {
        address,
        kind,
        code_len: code.map(|c| c.len()).unwrap_or(0),
        nonce_pending,
        nonce_latest,
        native_wei,
    })
}

/// Chặn ví không phải EOA (§Part F). Bản TS: `assertEoa(snapshot)` ném `StartupError('NOT_AN_EOA')`.
pub fn assert_eoa(reader: &dyn ChainReader, address: Address) -> Result<WalletState, StartupError> {
    let st = read_wallet_state(reader, address)
        .map_err(|e| StartupError::new("WALLET_READ_ERROR", e))?;
    check_eoa(&st)?;
    Ok(st)
}

/// Cùng phép kiểm nhưng trên ảnh chụp đã có (thuần ⇒ test trực tiếp được).
pub fn check_eoa(st: &WalletState) -> Result<(), StartupError> {
    match st.kind {
        WalletKind::Eoa => Ok(()),
        WalletKind::Eip7702 => Err(StartupError::new(
            "NOT_AN_EOA",
            format!(
                "Ví {} có code dạng 0xef0100… ⇒ EOA đã UỶ QUYỀN (EIP-7702): tx sẽ do delegate quyết định, \
                 không còn là giao dịch mình dựng. Bot cần EOA thuần để ký. FAIL STARTUP (§Part F).",
                st.address
            ),
        )),
        WalletKind::Contract => Err(StartupError::new(
            "NOT_AN_EOA",
            format!(
                "Ví {} có CODE trên chain ({} byte ⇒ ví hợp đồng/smart account). Bot cần EOA thuần để ký. \
                 FAIL STARTUP (§Part F).",
                st.address, st.code_len
            ),
        )),
    }
}

/// Signer phải khớp `WALLET_ADDRESS` (§Part F, §3). Chạy OFFLINE, không cần mạng.
/// Không bao giờ ghi log private key — chỉ so địa chỉ DẪN XUẤT ra.
pub fn assert_signer_matches(
    private_key: &str,
    wallet_address: &str,
) -> Result<Address, StartupError> {
    let expected = Address::from_str(wallet_address.trim()).map_err(|e| {
        StartupError::new(
            "BAD_WALLET_ADDRESS",
            format!("WALLET_ADDRESS không phải địa chỉ 20 byte: {e}"),
        )
    })?;
    let key = crate::chain::signer::normalize_private_key(private_key).map_err(|_| {
        StartupError::new(
            "BAD_PRIVATE_KEY",
            "PRIVATE_KEY không dẫn xuất được địa chỉ (không phải khoá secp256k1 hợp lệ).",
        )
    })?;
    let signer = PrivateKeySigner::from_str(&key).map_err(|_| {
        StartupError::new(
            "BAD_PRIVATE_KEY",
            "PRIVATE_KEY không dẫn xuất được địa chỉ (không phải khoá secp256k1 hợp lệ).",
        )
    })?;
    let derived = signer.address();
    if derived != expected {
        return Err(StartupError::new(
            "SIGNER_MISMATCH",
            format!(
                "PRIVATE_KEY dẫn xuất {derived} nhưng WALLET_ADDRESS={expected}. FAIL STARTUP."
            ),
        ));
    }
    Ok(derived)
}

/// Native ETH KHÔNG BAO GIỜ được bán/mua (D2: native ETH = gas only, `value == 0` trên mọi tx).
pub fn assert_not_native_eth(key: &str) -> Result<(), StartupError> {
    let k = key.trim().to_ascii_lowercase();
    if k == "native_eth" || k == "eth" {
        return Err(StartupError::new(
            "NATIVE_ETH_NOT_TRADABLE",
            format!(
                "Không được giao dịch \"{key}\": native ETH chỉ dùng trả gas (D2). Muốn giao dịch ETH thì \
                 dùng WETH (allowlist.tokens.WETH)."
            ),
        ));
    }
    Ok(())
}

/// Tài sản theo KEY phải có trong allowlist VÀ `tradable = true` (§139).
pub fn assert_tradable_key<'a>(
    specs: &'a [TokenSpec],
    key: &str,
) -> Result<&'a TokenSpec, StartupError> {
    let spec = TokenSpec::find_by_key(specs, key).ok_or_else(|| {
        StartupError::new(
            "UNKNOWN_ASSET",
            format!("Không có tài sản nào tên \"{key}\" trong allowlist."),
        )
    })?;
    if !spec.tradable {
        return Err(StartupError::new(
            "ASSET_NOT_TRADABLE",
            format!(
                "Tài sản \"{}\" không được phép giao dịch (allowlist tradable=false).",
                spec.key
            ),
        ));
    }
    Ok(spec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::mock::mock_reader;
    use crate::chain::types::Pricing;
    use alloy::primitives::address;

    const WALLET: Address = address!("0xf05749136b604669fA9d83125AD4f69c8d17d21A");

    fn spec(key: &str, tradable: bool) -> TokenSpec {
        TokenSpec {
            key: key.to_string(),
            address: address!("0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9"),
            decimals: 6,
            symbol: key.to_string(),
            tradable,
            pricing: Pricing::Usd,
        }
    }

    #[test]
    fn phan_loai_vi_theo_code() {
        assert_eq!(classify_wallet_code(None), WalletKind::Eoa);
        assert_eq!(classify_wallet_code(Some(&[])), WalletKind::Eoa);
        assert_eq!(
            classify_wallet_code(Some(&[0x60, 0x80])),
            WalletKind::Contract
        );
        // 0xef0100 || delegate (23 byte) ⇒ EIP-7702
        let mut d = vec![0xef, 0x01, 0x00];
        d.extend_from_slice(&[0x11u8; 20]);
        assert_eq!(classify_wallet_code(Some(&d)), WalletKind::Eip7702);
    }

    /// RĂNG: ví EIP-7702 (dù "trông giống EOA" khi đọc code lần đầu) PHẢI bị chặn.
    #[test]
    fn vi_eip7702_thi_chan_khong_ky() {
        let mut d = vec![0xef, 0x01, 0x00];
        d.extend_from_slice(&[0x11u8; 20]);
        let r = mock_reader().with_code(WALLET, Some(d));
        let e = assert_eoa(&r, WALLET).unwrap_err();
        assert_eq!(e.code, "NOT_AN_EOA");
        assert!(
            e.message.contains("EIP-7702") && e.message.contains("0xef0100"),
            "phải nói rõ là uỷ quyền EIP-7702: {}",
            e.message
        );
    }

    #[test]
    fn vi_hop_dong_thi_chan() {
        let r = mock_reader().with_code(WALLET, Some(vec![0x60, 0x80, 0x60, 0x40]));
        let e = assert_eoa(&r, WALLET).unwrap_err();
        assert_eq!(e.code, "NOT_AN_EOA");
        assert!(e.message.contains("ví hợp đồng"), "{}", e.message);
    }

    #[test]
    fn vi_eoa_thuan_thi_qua_va_doc_nonce_pending() {
        let r = mock_reader()
            .with_code(WALLET, Some(Vec::new()))
            .with_nonce_split(WALLET, 7, 9)
            .with_balance(WALLET, U256::from(155_438_737_969_750u64));
        let st = assert_eoa(&r, WALLET).unwrap();
        assert_eq!(st.kind, WalletKind::Eoa);
        assert_eq!(st.nonce_pending, 9);
        assert_eq!(st.nonce_latest, 7);
        assert_eq!(st.native_wei, U256::from(155_438_737_969_750u64));
    }

    /// Port `chain.test.ts:334-345` — ba ca của `assertSignerMatches`.
    #[test]
    fn khoa_khong_khop_dia_chi_thi_signer_mismatch() {
        let pk = format!("0x{}", "11".repeat(32));
        let e = assert_signer_matches(&pk, &WALLET.to_string()).unwrap_err();
        assert_eq!(e.code, "SIGNER_MISMATCH");
    }

    #[test]
    fn khoa_khong_hop_le_thi_bad_private_key() {
        let e = assert_signer_matches("0xzz", &WALLET.to_string()).unwrap_err();
        assert_eq!(e.code, "BAD_PRIVATE_KEY");
    }

    /// Khoá NGẮN được pad-0 TRƯỚC (khớp vỏ Go) — khoá viết thiếu số 0 đầu vẫn dẫn xuất ĐÚNG ví.
    #[test]
    fn khoa_ngan_pad_0_van_khop_neu_vi_dung() {
        let padded = format!("0x{}11", "0".repeat(62)); // "11" đã pad đủ 64
        let signer = PrivateKeySigner::from_str(&padded).unwrap();
        let got = assert_signer_matches("11", &signer.address().to_string()).unwrap();
        assert_eq!(got, signer.address());
    }

    #[test]
    fn dia_chi_vi_hong_thi_bad_wallet_address() {
        let pk = format!("0x{}", "11".repeat(32));
        let e = assert_signer_matches(&pk, "0xkhong-phai-dia-chi").unwrap_err();
        assert_eq!(e.code, "BAD_WALLET_ADDRESS");
    }

    #[test]
    fn khoa_khop_thi_tra_ve_dung_dia_chi() {
        // PK cố định ⇒ địa chỉ dẫn xuất cố định; test khẳng định tính ĐỐI XỨNG (khớp thì qua).
        let pk = format!("0x{}", "42".repeat(32));
        let signer = PrivateKeySigner::from_str(&pk).unwrap();
        let got = assert_signer_matches(&pk, &signer.address().to_string()).unwrap();
        assert_eq!(got, signer.address());
    }

    #[test]
    fn native_eth_va_tai_san_khong_tradable_thi_chan() {
        assert!(assert_not_native_eth("WETH").is_ok());
        assert_eq!(
            assert_not_native_eth("ETH").unwrap_err().code,
            "NATIVE_ETH_NOT_TRADABLE"
        );
        assert_eq!(
            assert_not_native_eth("native_eth").unwrap_err().code,
            "NATIVE_ETH_NOT_TRADABLE"
        );
        let specs = vec![spec("USDT0", true), spec("USDC", false)];
        assert!(assert_tradable_key(&specs, "usdt0").is_ok());
        assert_eq!(
            assert_tradable_key(&specs, "USDC").unwrap_err().code,
            "ASSET_NOT_TRADABLE"
        );
        assert_eq!(
            assert_tradable_key(&specs, "ARB").unwrap_err().code,
            "UNKNOWN_ASSET"
        );
    }
}
