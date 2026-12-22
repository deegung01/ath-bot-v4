//! Ánh xạ 1-1 giữa **signal symbol** (Yahoo/OKX) và **execution pair** (DEX theo mạng).
//!
//! - Crypto (OKX pair): `BTC-USDT`, `ETH-USDT`, `SOL-USDT`. Trên Solana, BTC ưu tiên
//!   `CBBTC-USDT` nếu cặp này có trong allowlist (mặc định), fallback `BTC-USDT` nếu allowlist cấu
//!   hình cặp đó. Trên Arbitrum chỉ map 2 cặp execution thực có: `ETH-USDT` (WETH/USDT0) và
//!   `BTC-USDT` (WBTC/USDT0); `SOL-USDT` KHÔNG có execution pair trên Arbitrum.
//! - Tech (Yahoo ticker -> Solana xStock): `NVDA <-> NVDAX-USDT`, `GOOGL <-> GOOGLX-USDT`,
//!   `AAPL <-> AAPLX-USDT`, `MSFT <-> MSFTX-USDT`, `META <-> METAX-USDT`,
//!   `AMZN <-> AMZNX-USDT`, `AMD <-> AMDX-USDT`, `TSLA <-> TSLAX-USDT`.
//! - [`resolve_exec_pair`] trả cặp thực thi **khả dụng** theo mạng + allowlist; nếu không có
//!   (ví dụ Tech hoặc `SOL-USDT` trên Arbitrum, hoặc `AMDX-USDT` chưa có trong allowlist) trả lỗi mã
//!   [`EXEC_PAIR_UNAVAILABLE_ON_NETWORK`] để tầng gọi bỏ qua an toàn, không crash và không đặt
//!   nhầm mã.

use crate::config::Network;
use crate::v4_basket::AssetSector;

/// Mã lỗi khi signal symbol không có execution pair khả dụng trên mạng/allowlist hiện tại.
pub const EXEC_PAIR_UNAVAILABLE_ON_NETWORK: &str = "EXEC_PAIR_UNAVAILABLE_ON_NETWORK";

/// Lỗi phân giải execution pair (mã ổn định + chi tiết đọc được).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolMapError {
    pub code: String,
    pub signal_symbol: String,
    pub network: String,
    pub detail: String,
}

impl SymbolMapError {
    fn unavailable(signal_symbol: &str, network: &str, detail: impl Into<String>) -> Self {
        Self {
            code: EXEC_PAIR_UNAVAILABLE_ON_NETWORK.to_string(),
            signal_symbol: signal_symbol.trim().to_string(),
            network: network.trim().to_string(),
            detail: detail.into(),
        }
    }

    /// `true` khi lỗi là [`EXEC_PAIR_UNAVAILABLE_ON_NETWORK`].
    pub fn is_unavailable_on_network(&self) -> bool {
        self.code == EXEC_PAIR_UNAVAILABLE_ON_NETWORK
    }
}

impl std::fmt::Display for SymbolMapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "[{}] {} (symbol='{}', network='{}')",
            self.code, self.detail, self.signal_symbol, self.network
        )
    }
}

impl std::error::Error for SymbolMapError {}

/// Một dòng ánh xạ signal symbol <-> execution pair theo mạng.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SymbolMapping {
    /// Canonical signal symbol: OKX pair với Crypto (`BTC-USDT`) hoặc Yahoo ticker với Tech (`NVDA`).
    pub signal_symbol: &'static str,
    pub sector: AssetSector,
    /// Ứng viên execution pair trên Solana, theo thứ tự ưu tiên.
    pub exec_pairs_solana: &'static [&'static str],
    /// Ứng viên execution pair trên Arbitrum, theo thứ tự ưu tiên (rỗng: không giao dịch trên mạng).
    pub exec_pairs_arbitrum: &'static [&'static str],
}

impl SymbolMapping {
    /// Danh sách ứng viên execution pair của ánh xạ này trên `network`.
    pub fn exec_pairs(&self, network: Network) -> &'static [&'static str] {
        match network {
            Network::Solana => self.exec_pairs_solana,
            Network::Arbitrum => self.exec_pairs_arbitrum,
        }
    }
}

const NO_PAIRS: &[&str] = &[];

const MAPPINGS: &[SymbolMapping] = &[
    SymbolMapping {
        signal_symbol: "BTC-USDT",
        sector: AssetSector::Crypto,
        // Solana: CBBTC-USDT được ưu tiên nếu có trong allowlist; fallback BTC-USDT.
        exec_pairs_solana: &["CBBTC-USDT", "BTC-USDT"],
        exec_pairs_arbitrum: &["BTC-USDT"],
    },
    SymbolMapping {
        signal_symbol: "ETH-USDT",
        sector: AssetSector::Crypto,
        exec_pairs_solana: &["ETH-USDT"],
        exec_pairs_arbitrum: &["ETH-USDT"],
    },
    SymbolMapping {
        signal_symbol: "SOL-USDT",
        sector: AssetSector::Crypto,
        exec_pairs_solana: &["SOL-USDT"],
        // Arbitrum execution chỉ hỗ trợ ETH-USDT (WETH/USDT0) và BTC-USDT (WBTC/USDT0).
        exec_pairs_arbitrum: NO_PAIRS,
    },
    SymbolMapping {
        signal_symbol: "NVDA",
        sector: AssetSector::Tech,
        exec_pairs_solana: &["NVDAX-USDT"],
        exec_pairs_arbitrum: NO_PAIRS,
    },
    SymbolMapping {
        signal_symbol: "GOOGL",
        sector: AssetSector::Tech,
        exec_pairs_solana: &["GOOGLX-USDT"],
        exec_pairs_arbitrum: NO_PAIRS,
    },
    SymbolMapping {
        signal_symbol: "AAPL",
        sector: AssetSector::Tech,
        exec_pairs_solana: &["AAPLX-USDT"],
        exec_pairs_arbitrum: NO_PAIRS,
    },
    SymbolMapping {
        signal_symbol: "MSFT",
        sector: AssetSector::Tech,
        exec_pairs_solana: &["MSFTX-USDT"],
        exec_pairs_arbitrum: NO_PAIRS,
    },
    SymbolMapping {
        signal_symbol: "META",
        sector: AssetSector::Tech,
        exec_pairs_solana: &["METAX-USDT"],
        exec_pairs_arbitrum: NO_PAIRS,
    },
    SymbolMapping {
        signal_symbol: "AMZN",
        sector: AssetSector::Tech,
        exec_pairs_solana: &["AMZNX-USDT"],
        exec_pairs_arbitrum: NO_PAIRS,
    },
    SymbolMapping {
        signal_symbol: "AMD",
        sector: AssetSector::Tech,
        exec_pairs_solana: &["AMDX-USDT"],
        exec_pairs_arbitrum: NO_PAIRS,
    },
    SymbolMapping {
        signal_symbol: "TSLA",
        sector: AssetSector::Tech,
        exec_pairs_solana: &["TSLAX-USDT"],
        exec_pairs_arbitrum: NO_PAIRS,
    },
];

/// Toàn bộ bảng ánh xạ signal symbol -> execution pair.
pub fn all_symbol_mappings() -> &'static [SymbolMapping] {
    MAPPINGS
}

/// Chuẩn hoá input thô: bỏ tiền tố network (`solana:`), uppercase, đổi `/` thành `-`.
fn normalize_raw(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_net = trimmed.rsplit(':').next().unwrap_or(trimmed).trim();
    without_net.to_ascii_uppercase().replace('/', "-")
}

fn parse_network(raw: &str) -> Option<Network> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    match t.to_ascii_lowercase().as_str() {
        "solana" | "sol" | "solana-mainnet" | "101" => Some(Network::Solana),
        "arbitrum" | "arb" | "arbitrum one" | "arbitrum-one" | "42161" => Some(Network::Arbitrum),
        _ => None,
    }
}

/// Tách quote (`-USDT`/`-USDC`/`-USD`) khỏi symbol đã chuẩn hoá.
fn split_quote(norm: &str) -> (&str, Option<&str>) {
    match norm.rsplit_once('-') {
        Some((base, quote)) if matches!(quote, "USDT" | "USDC" | "USD") => (base, Some(quote)),
        _ => (norm, None),
    }
}

/// Chuẩn hoá một signal symbol bất kỳ (OKX pair, Yahoo ticker, execution pair, tokenized ticker,
/// có/không tiền tố network) về canonical signal symbol. Trả `None` nếu không có trong bảng.
pub fn normalize_signal_symbol(raw: &str) -> Option<&'static str> {
    let norm = normalize_raw(raw);
    if norm.is_empty() {
        return None;
    }
    let (base, quote) = split_quote(&norm);
    let mut bases: Vec<&str> = vec![base];
    if quote.is_none() {
        // Dạng viết liền không gạch: BTCUSDT, BTCUSD, NVDAXUSDT.
        for q in ["USDT", "USDC", "USD"] {
            if let Some(stripped) = norm.strip_suffix(q) {
                if !stripped.is_empty() && !bases.contains(&stripped) {
                    bases.push(stripped);
                }
            }
        }
    }
    for m in MAPPINGS {
        if norm == m.signal_symbol {
            return Some(m.signal_symbol);
        }
        for b in &bases {
            if *b == m.signal_symbol {
                return Some(m.signal_symbol);
            }
            for pair in m.exec_pairs_solana.iter().chain(m.exec_pairs_arbitrum.iter()) {
                let pair_base = pair.split('-').next().unwrap_or(pair);
                if norm == *pair || *b == pair_base {
                    return Some(m.signal_symbol);
                }
            }
            if m.sector == AssetSector::Crypto {
                let sig_base = m.signal_symbol.split('-').next().unwrap_or(m.signal_symbol);
                if *b == sig_base {
                    return Some(m.signal_symbol);
                }
            }
        }
    }
    None
}

/// Tìm dòng ánh xạ cho một signal symbol (chấp nhận mọi alias đã liệt kê).
pub fn mapping_for_signal(signal_symbol: &str) -> Option<&'static SymbolMapping> {
    let canonical = normalize_signal_symbol(signal_symbol)?;
    MAPPINGS.iter().find(|m| m.signal_symbol == canonical)
}

/// Ứng viên execution pair cho signal symbol trên `network` (không kiểm allowlist).
/// `None` nếu symbol hoặc network không được hỗ trợ; `Some(&[])` nếu có symbol nhưng mạng không
/// có cặp thực thi nào (ví dụ Tech trên Arbitrum).
pub fn mapped_exec_pairs(signal_symbol: &str, network: &str) -> Option<&'static [&'static str]> {
    let net = parse_network(network)?;
    let mapping = mapping_for_signal(signal_symbol)?;
    Some(mapping.exec_pairs(net))
}

/// Phân giải execution pair khả dụng cho `signal_symbol` trên `network` theo `allowlist`.
///
/// Trả lỗi mã [`EXEC_PAIR_UNAVAILABLE_ON_NETWORK`] kèm chi tiết khi symbol/network không hỗ trợ,
/// mạng không có cặp tương ứng (Tech trên Arbitrum), hoặc không ứng viên nào nằm trong allowlist.
pub fn resolve_exec_pair<S: AsRef<str>>(
    signal_symbol: &str,
    network: &str,
    allowlist: &[S],
) -> Result<&'static str, SymbolMapError> {
    let Some(net) = parse_network(network) else {
        return Err(SymbolMapError::unavailable(
            signal_symbol,
            network,
            format!(
                "mạng '{}' không được hỗ trợ (chỉ hỗ trợ solana/arbitrum)",
                network.trim()
            ),
        ));
    };
    let Some(mapping) = mapping_for_signal(signal_symbol) else {
        return Err(SymbolMapError::unavailable(
            signal_symbol,
            network,
            format!(
                "symbol '{}' không có trong bảng ánh xạ signal -> execution pair",
                signal_symbol.trim()
            ),
        ));
    };
    let candidates = mapping.exec_pairs(net);
    if candidates.is_empty() {
        return Err(SymbolMapError::unavailable(
            mapping.signal_symbol,
            network,
            format!(
                "{} ({}) không có cặp thực thi trên mạng {}",
                mapping.signal_symbol,
                mapping.sector.as_str(),
                net.as_str()
            ),
        ));
    }
    let allowed: Vec<String> = allowlist
        .iter()
        .map(|s| normalize_raw(s.as_ref()))
        .filter(|s| !s.is_empty())
        .collect();
    if let Some(pair) = candidates
        .iter()
        .copied()
        .find(|pair| allowed.iter().any(|a| a == pair))
    {
        return Ok(pair);
    }
    Err(SymbolMapError::unavailable(
        mapping.signal_symbol,
        network,
        format!(
            "không có cặp thực thi khả dụng cho {} trên mạng {}: ứng viên [{}] không nằm trong allowlist hiện tại",
            mapping.signal_symbol,
            net.as_str(),
            candidates.join(", ")
        ),
    ))
}

/// Tra ngược execution pair -> canonical signal symbol theo mạng (strict theo cặp đã ánh xạ).
/// `None` nếu cặp không thuộc mạng đó hoặc network không hỗ trợ.
pub fn signal_symbol_for_exec_pair(exec_pair: &str, network: &str) -> Option<&'static str> {
    let net = parse_network(network)?;
    let norm = normalize_raw(exec_pair);
    if norm.is_empty() {
        return None;
    }
    MAPPINGS
        .iter()
        .find(|m| m.exec_pairs(net).iter().any(|p| *p == norm.as_str()))
        .map(|m| m.signal_symbol)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v4_basket::classify_asset_sector;

    /// Khớp `SOLANA_ALLOWED_PAIRS` trong `crates/api/src/app.rs` tại thời điểm viết test.
    const SOLANA_ALLOWED: [&str; 17] = [
        "CBBTC-USDT",
        "NVDAX-USDT",
        "SPCX-USDT",
        "ANT-USDT",
        "SOL-USDT",
        "AAPLX-USDT",
        "MSFTX-USDT",
        "TSLAX-USDT",
        "GOOGLX-USDT",
        "AMZNX-USDT",
        "METAX-USDT",
        "SPYX-USDT",
        "QQQX-USDT",
        "COINX-USDT",
        "MSTRX-USDT",
        "GLDX-USDT",
        "CRCLX-USDT",
    ];
    /// Khớp `ARBITRUM_ALLOWED_PAIRS` trong `crates/api/src/app.rs` (v4_symbol_map chỉ map 2 cặp
    /// execution thực có trên Arbitrum: ETH-USDT, BTC-USDT).
    const ARBITRUM_ALLOWED: [&str; 2] = ["ETH-USDT", "BTC-USDT"];
    /// Chỉ 2 execution pair thực sự được v4_symbol_map ánh xạ trên Arbitrum.
    const ARBITRUM_EXEC_PAIRS: [&str; 2] = ["ETH-USDT", "BTC-USDT"];

    #[test]
    fn crypto_signals_map_to_network_exec_pairs() {
        assert_eq!(
            resolve_exec_pair("BTC-USDT", "arbitrum", &ARBITRUM_ALLOWED).unwrap(),
            "BTC-USDT"
        );
        assert_eq!(
            resolve_exec_pair("BTC-USDT", "solana", &SOLANA_ALLOWED).unwrap(),
            "CBBTC-USDT"
        );
        assert_eq!(
            resolve_exec_pair("ETH-USDT", "arbitrum", &ARBITRUM_ALLOWED).unwrap(),
            "ETH-USDT"
        );
        assert_eq!(
            resolve_exec_pair("SOL-USDT", "solana", &SOLANA_ALLOWED).unwrap(),
            "SOL-USDT"
        );
        // SOL-USDT không có execution pair trên Arbitrum — kể cả khi allowlist thô có "SOL-USDT".
        let err = resolve_exec_pair("SOL-USDT", "arbitrum", &ARBITRUM_ALLOWED).unwrap_err();
        assert_eq!(err.code, EXEC_PAIR_UNAVAILABLE_ON_NETWORK);
        assert!(err.is_unavailable_on_network());
        assert_eq!(err.signal_symbol, "SOL-USDT");
        assert_eq!(err.network, "arbitrum");
        assert!(err.detail.contains("SOL-USDT"), "{}", err.detail);
        assert!(err.detail.contains("arbitrum"), "{}", err.detail);
        let err = resolve_exec_pair("SOL-USDT", "arbitrum", &["SOL-USDT"]).unwrap_err();
        assert_eq!(err.code, EXEC_PAIR_UNAVAILABLE_ON_NETWORK);
        assert_eq!(mapped_exec_pairs("SOL-USDT", "arbitrum"), Some(&[][..]));
        assert_eq!(signal_symbol_for_exec_pair("SOL-USDT", "arbitrum"), None);

        // Chỉ ánh xạ các cặp execution thực có trên Arbitrum (ETH-USDT, BTC-USDT).
        for m in all_symbol_mappings() {
            for pair in m.exec_pairs(Network::Arbitrum) {
                assert!(
                    ARBITRUM_EXEC_PAIRS.contains(pair),
                    "{} maps non-Arbitrum execution pair {pair}",
                    m.signal_symbol
                );
            }
        }
        assert_eq!(
            resolve_exec_pair("ETH-USDT", "arbitrum", &ARBITRUM_EXEC_PAIRS).unwrap(),
            "ETH-USDT"
        );
        assert_eq!(
            resolve_exec_pair("BTC-USDT", "arbitrum", &ARBITRUM_EXEC_PAIRS).unwrap(),
            "BTC-USDT"
        );
        assert_eq!(
            signal_symbol_for_exec_pair("ETH-USDT", "arbitrum"),
            Some("ETH-USDT")
        );
        assert_eq!(
            signal_symbol_for_exec_pair("BTC-USDT", "arbitrum"),
            Some("BTC-USDT")
        );

        // ETH-USDT trên Solana chỉ khả dụng nếu allowlist thực sự có cặp đó.
        let err = resolve_exec_pair("ETH-USDT", "solana", &SOLANA_ALLOWED).unwrap_err();
        assert_eq!(err.code, EXEC_PAIR_UNAVAILABLE_ON_NETWORK);
        assert!(err.is_unavailable_on_network());
        assert!(err.detail.contains("ETH-USDT"));
        assert_eq!(
            resolve_exec_pair("ETH-USDT", "solana", &["ETH-USDT"]).unwrap(),
            "ETH-USDT"
        );

        // BTC trên Solana: ưu tiên CBBTC-USDT khi có trong allowlist; fallback BTC-USDT.
        assert_eq!(
            resolve_exec_pair("BTC-USDT", "solana", &["BTC-USDT"]).unwrap(),
            "BTC-USDT"
        );
        assert_eq!(
            resolve_exec_pair("BTC-USDT", "solana", &["CBBTC-USDT", "BTC-USDT"]).unwrap(),
            "CBBTC-USDT"
        );
    }

    #[test]
    fn tech_signals_map_1_to_1_on_solana() {
        let expected = [
            ("NVDA", "NVDAX-USDT"),
            ("GOOGL", "GOOGLX-USDT"),
            ("AAPL", "AAPLX-USDT"),
            ("MSFT", "MSFTX-USDT"),
            ("META", "METAX-USDT"),
            ("AMZN", "AMZNX-USDT"),
            ("TSLA", "TSLAX-USDT"),
        ];
        for (signal, pair) in expected {
            assert_eq!(
                resolve_exec_pair(signal, "solana", &SOLANA_ALLOWED).unwrap(),
                pair,
                "{signal}"
            );
            assert_eq!(
                signal_symbol_for_exec_pair(pair, "solana"),
                Some(signal),
                "{pair}"
            );
            // Alias: prefix network, lowercase, slash, tokenized base.
            assert_eq!(
                resolve_exec_pair(
                    &format!("solana:{pair}").to_ascii_lowercase(),
                    "solana",
                    &SOLANA_ALLOWED
                )
                .unwrap(),
                pair
            );
            assert_eq!(
                resolve_exec_pair(
                    &pair.replace('-', "/").to_ascii_lowercase(),
                    "solana",
                    &SOLANA_ALLOWED
                )
                .unwrap(),
                pair
            );
            assert_eq!(
                normalize_signal_symbol(pair.trim_end_matches("-USDT")),
                Some(signal)
            );
        }

        // AMD có trong bảng nhưng chỉ khả dụng khi AMDX-USDT có trong allowlist.
        let err = resolve_exec_pair("AMD", "solana", &SOLANA_ALLOWED).unwrap_err();
        assert_eq!(err.code, EXEC_PAIR_UNAVAILABLE_ON_NETWORK);
        assert_eq!(
            resolve_exec_pair("AMD", "solana", &["AMDX-USDT"]).unwrap(),
            "AMDX-USDT"
        );
        assert_eq!(signal_symbol_for_exec_pair("AMDX-USDT", "solana"), Some("AMD"));
    }

    #[test]
    fn tech_signals_are_unavailable_on_arbitrum_with_explicit_code() {
        for signal in ["NVDA", "GOOGL", "AAPL", "MSFT", "META", "AMZN", "AMD", "TSLA"] {
            let err = resolve_exec_pair(signal, "arbitrum", &ARBITRUM_ALLOWED).unwrap_err();
            assert_eq!(err.code, EXEC_PAIR_UNAVAILABLE_ON_NETWORK, "{signal}");
            assert_eq!(err.signal_symbol, signal);
            assert_eq!(err.network, "arbitrum");
            assert!(!err.detail.is_empty());
            assert_eq!(signal_symbol_for_exec_pair("NVDAX-USDT", "arbitrum"), None);
        }
        // Kể cả allowlist cấu hình sai có chứa cặp xStock cũng không làm Tech khả dụng trên Arbitrum.
        for (signal, pair) in [("NVDA", "NVDAX-USDT"), ("AAPL", "AAPLX-USDT"), ("TSLA", "TSLAX-USDT")] {
            let err = resolve_exec_pair(signal, "arbitrum", &[pair]).unwrap_err();
            assert_eq!(err.code, EXEC_PAIR_UNAVAILABLE_ON_NETWORK);
        }
    }

    #[test]
    fn unknown_symbols_networks_and_empty_allowlist_fail_safely() {
        for bad in ["", "   ", "doge", "SPCX", "SPCX-USDT", "unknown"] {
            let err = resolve_exec_pair(bad, "solana", &SOLANA_ALLOWED).unwrap_err();
            assert_eq!(err.code, EXEC_PAIR_UNAVAILABLE_ON_NETWORK, "bad={bad:?}");
        }
        let err = resolve_exec_pair("BTC-USDT", "polygon", &["BTC-USDT"]).unwrap_err();
        assert_eq!(err.code, EXEC_PAIR_UNAVAILABLE_ON_NETWORK);
        let err = resolve_exec_pair("BTC-USDT", "", &["BTC-USDT"]).unwrap_err();
        assert_eq!(err.code, EXEC_PAIR_UNAVAILABLE_ON_NETWORK);
        let empty: [&str; 0] = [];
        let err = resolve_exec_pair("BTC-USDT", "arbitrum", &empty).unwrap_err();
        assert_eq!(err.code, EXEC_PAIR_UNAVAILABLE_ON_NETWORK);
        assert_eq!(normalize_signal_symbol("SPCX"), None);
        assert_eq!(normalize_signal_symbol("unknown-USDT"), None);
        assert_eq!(signal_symbol_for_exec_pair("SPCX-USDT", "solana"), None);
        assert_eq!(signal_symbol_for_exec_pair("NVDAX-USDT", "polygon"), None);
        assert_eq!(mapped_exec_pairs("nope", "solana"), None);
        assert_eq!(mapped_exec_pairs("NVDA", "polygon"), None);
    }

    #[test]
    fn alias_forms_normalize_to_canonical_signal_symbols() {
        assert_eq!(normalize_signal_symbol("btc-usdt"), Some("BTC-USDT"));
        assert_eq!(normalize_signal_symbol("BTC/USDT"), Some("BTC-USDT"));
        assert_eq!(normalize_signal_symbol("btcusdt"), Some("BTC-USDT"));
        assert_eq!(normalize_signal_symbol("btc-usd"), Some("BTC-USDT"));
        assert_eq!(normalize_signal_symbol("btcusd"), Some("BTC-USDT"));
        assert_eq!(normalize_signal_symbol("CBBTC-USDT"), Some("BTC-USDT"));
        assert_eq!(normalize_signal_symbol("cbbtc"), Some("BTC-USDT"));
        assert_eq!(normalize_signal_symbol("eth"), Some("ETH-USDT"));
        assert_eq!(normalize_signal_symbol("SOL"), Some("SOL-USDT"));
        assert_eq!(normalize_signal_symbol("nvda"), Some("NVDA"));
        assert_eq!(normalize_signal_symbol("NVDAX-USDT"), Some("NVDA"));
        assert_eq!(normalize_signal_symbol("solana:GOOGLX-USDT"), Some("GOOGL"));
        assert_eq!(normalize_signal_symbol("metax/usdt"), Some("META"));
        assert_eq!(normalize_signal_symbol("tslax"), Some("TSLA"));
        // Viết liền không gạch, chữ hoa.
        assert_eq!(normalize_signal_symbol("nvdaXUSDT"), Some("NVDA"));
    }

    #[test]
    fn allowlist_matching_normalizes_case_separators_and_network_prefix() {
        let allow = ["cbbtc/usdt", "Solana:Nvdax-UsDt", "tslax-usdt", ""];
        assert_eq!(resolve_exec_pair("btc", "solana", &allow).unwrap(), "CBBTC-USDT");
        assert_eq!(resolve_exec_pair("NVDA", "solana", &allow).unwrap(), "NVDAX-USDT");
        assert_eq!(resolve_exec_pair("TSLA", "solana", &allow).unwrap(), "TSLAX-USDT");
        assert!(resolve_exec_pair("AAPL", "solana", &allow).is_err());
        // Network alias forms accepted.
        for net in ["solana", "SOL", "Solana-Mainnet", "101"] {
            assert_eq!(
                resolve_exec_pair("NVDA", net, &SOLANA_ALLOWED).unwrap(),
                "NVDAX-USDT",
                "net={net}"
            );
        }
        for net in ["arbitrum", "ARB", "Arbitrum One", "42161"] {
            assert_eq!(
                resolve_exec_pair("BTC-USDT", net, &ARBITRUM_ALLOWED).unwrap(),
                "BTC-USDT",
                "net={net}"
            );
        }
    }

    #[test]
    fn mapping_table_is_consistent_and_covers_required_symbols() {
        let mappings = all_symbol_mappings();
        assert_eq!(mappings.len(), 11);
        let required_signals = [
            "BTC-USDT", "ETH-USDT", "SOL-USDT", "NVDA", "GOOGL", "AAPL", "MSFT", "META",
            "AMZN", "AMD", "TSLA",
        ];
        let signals: Vec<&str> = mappings.iter().map(|m| m.signal_symbol).collect();
        for s in required_signals {
            assert!(signals.contains(&s), "missing signal mapping {s}");
        }
        let mut seen_signals = std::collections::HashSet::new();
        for m in mappings {
            assert!(
                seen_signals.insert(m.signal_symbol),
                "duplicate signal symbol {}",
                m.signal_symbol
            );
            assert_eq!(
                classify_asset_sector(m.signal_symbol),
                m.sector,
                "sector mismatch for {}",
                m.signal_symbol
            );
            for pair in m
                .exec_pairs(Network::Solana)
                .iter()
                .chain(m.exec_pairs(Network::Arbitrum).iter())
            {
                assert_eq!(
                    classify_asset_sector(pair),
                    m.sector,
                    "pair {pair} sector mismatch"
                );
                assert_eq!(
                    normalize_signal_symbol(pair),
                    Some(m.signal_symbol),
                    "roundtrip pair {pair}"
                );
            }
            if m.sector == AssetSector::Tech {
                assert!(
                    m.exec_pairs_arbitrum.is_empty(),
                    "Tech {} must not map on Arbitrum",
                    m.signal_symbol
                );
            } else if m.signal_symbol == "SOL-USDT" {
                assert!(
                    m.exec_pairs_arbitrum.is_empty(),
                    "SOL-USDT must not map on Arbitrum"
                );
            } else {
                assert!(
                    !m.exec_pairs_arbitrum.is_empty(),
                    "{} must map an execution pair on Arbitrum",
                    m.signal_symbol
                );
            }
            assert!(!m.exec_pairs_solana.is_empty());
        }
        assert_eq!(mapped_exec_pairs("NVDA", "solana"), Some(&["NVDAX-USDT"][..]));
        assert!(mapped_exec_pairs("NVDA", "arbitrum").is_some_and(|p| p.is_empty()));
        assert!(mapped_exec_pairs("SOL-USDT", "arbitrum").is_some_and(|p| p.is_empty()));
        assert_eq!(
            mapping_for_signal("NVDAX-USDT").map(|m| m.signal_symbol),
            Some("NVDA")
        );
    }

    #[test]
    fn error_display_contains_code_symbol_and_network() {
        let err = resolve_exec_pair("NVDA", "arbitrum", &ARBITRUM_ALLOWED).unwrap_err();
        let text = err.to_string();
        assert!(text.contains(EXEC_PAIR_UNAVAILABLE_ON_NETWORK), "{text}");
        assert!(text.contains("NVDA"), "{text}");
        assert!(text.contains("arbitrum"), "{text}");

        let err = resolve_exec_pair("SOL-USDT", "arbitrum", &ARBITRUM_ALLOWED).unwrap_err();
        let text = err.to_string();
        assert!(text.contains(EXEC_PAIR_UNAVAILABLE_ON_NETWORK), "{text}");
        assert!(text.contains("SOL-USDT"), "{text}");
        assert!(text.contains("arbitrum"), "{text}");
    }
}
