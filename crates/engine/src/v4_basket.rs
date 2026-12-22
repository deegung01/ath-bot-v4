//! Multi-Asset Basket Advisor & Preset Rổ Giao Dịch (Crypto + Tech).
//!
//! - Phân loại mã theo [`AssetSector`] (`Crypto` / `Tech` / `Other`) từ symbol hoặc cặp giao dịch.
//! - Preset cài sẵn (tuyệt đối không chứa `GLD`/`SLV`): `CRYPTO_TECH_CORE`, `CRYPTO_TECH_EXPANDED`,
//!   `CRYPTO_4H_TREND_ONLY`.
//! - [`evaluate_basket`] chấm điểm cấu trúc rổ (`optimal` / `warning` / `unbalanced`) và trả
//!   recommendations có `code` / `level` / `message` rõ ràng để API & UI hiển thị Advisor Banner.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Nhóm tài sản dùng cho sector caps và Advisor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetSector {
    Crypto,
    Tech,
    #[default]
    Other,
}

impl AssetSector {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Crypto => "crypto",
            Self::Tech => "tech",
            Self::Other => "other",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "crypto" => Some(Self::Crypto),
            "tech" => Some(Self::Tech),
            "other" => Some(Self::Other),
            _ => None,
        }
    }
}

/// Danh sách mã cổ phiếu công nghệ (và tokenized stock tương ứng, ví dụ `NVDAX`).
pub const TECH_TICKERS: &[&str] = &[
    "NVDA", "GOOGL", "AAPL", "MSFT", "META", "AMZN", "AMD", "TSLA", "AVGO", "NFLX",
    "ORCL", "PLTR", "CRM", "TSM", "QCOM",
];

/// Các mã không được khuyến nghị (vàng/bạc) — luôn rơi vào `Other` dù có hậu tố quote.
const NON_RECOMMENDED_COMMODITY_TICKERS: &[&str] = &["GLD", "SLV"];

/// Mã pre-IPO tokenized (SpaceX, Anthropic) — người dùng có thể thêm thủ công nhưng mặc định là
/// nhóm thử nghiệm `Other`, không bị đếm nhầm thành Crypto.
const PRE_IPO_TICKERS: &[&str] = &["SPCX", "ANT"];

/// Cổ phiếu/ETF token hoá trên Solana (SPYx, QQQx, COINx, MSTRx, CRCLx) — là tài sản cổ phiếu/ETF,
/// KHÔNG phải Crypto; xếp `Other` để không bị đếm nhầm vào nhóm Crypto.
const TOKENIZED_EQUITY_TICKERS: &[&str] = &["SPY", "QQQ", "COIN", "MSTR", "CRCL"];

fn is_tech_base(base: &str) -> bool {
    if TECH_TICKERS.contains(&base) {
        return true;
    }
    // Tokenized stock trên Solana DEX: NVDAX, TSLAX, AAPLX, MSFTX, GOOGLX, AMZNX, METAX.
    if let Some(stripped) = base.strip_suffix('X') {
        if !stripped.is_empty() && TECH_TICKERS.contains(&stripped) {
            return true;
        }
    }
    false
}

fn is_commodity_base(base: &str) -> bool {
    if NON_RECOMMENDED_COMMODITY_TICKERS.contains(&base) {
        return true;
    }
    if let Some(stripped) = base.strip_suffix('X') {
        return !stripped.is_empty() && NON_RECOMMENDED_COMMODITY_TICKERS.contains(&stripped);
    }
    false
}

fn is_tokenized_equity_base(base: &str) -> bool {
    if TOKENIZED_EQUITY_TICKERS.contains(&base) {
        return true;
    }
    if let Some(stripped) = base.strip_suffix('X') {
        return !stripped.is_empty() && TOKENIZED_EQUITY_TICKERS.contains(&stripped);
    }
    false
}

/// Phân loại symbol/cặp giao dịch thành `Crypto` / `Tech` / `Other`.
///
/// Nhận cả dạng trần (`NVDA`, `NVDAX`), dạng cặp (`BTC-USDT`, `NVDAX-USDT`, `SOL/USDC`) và cả
/// khóa có tiền tố network (`solana:NVDAX-USDT`).
pub fn classify_asset_sector(symbol_or_pair: &str) -> AssetSector {
    let raw = symbol_or_pair.trim();
    if raw.is_empty() {
        return AssetSector::Other;
    }
    // Bỏ tiền tố network nếu có (`solana:SOL-USDT`).
    let without_net = raw.rsplit(':').next().unwrap_or(raw).trim();
    if without_net.is_empty() {
        return AssetSector::Other;
    }
    let upper = without_net.to_ascii_uppercase().replace('/', "-");
    let (base, quote) = match upper.rsplit_once('-') {
        Some((b, q)) => (b, Some(q)),
        None => (upper.as_str(), None),
    };
    if is_tech_base(base) {
        return AssetSector::Tech;
    }
    if is_commodity_base(base) {
        return AssetSector::Other;
    }
    if PRE_IPO_TICKERS.contains(&base) {
        return AssetSector::Other;
    }
    if is_tokenized_equity_base(base) {
        return AssetSector::Other;
    }
    if matches!(quote, Some("USDT") | Some("USDC") | Some("USD")) {
        return AssetSector::Crypto;
    }
    AssetSector::Other
}

/// Bộ đếm số mã theo từng nhóm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BasketCounts {
    pub crypto: usize,
    pub tech: usize,
    pub other: usize,
    pub total: usize,
}

/// Một thông báo khuyến nghị có mã ổn định cho UI/tests (`code`), mức (`level`) và nội dung.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BasketRecommendation {
    pub code: String,
    pub level: String,
    pub message: String,
}

impl BasketRecommendation {
    fn new(code: &str, level: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            level: level.to_string(),
            message: message.into(),
        }
    }
}

/// Kết quả `POST /api/v4/portfolio/evaluate-basket`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BasketEvaluation {
    pub counts: BasketCounts,
    /// `"optimal" | "warning" | "unbalanced"`
    pub score: String,
    pub recommendations: Vec<BasketRecommendation>,
}

/// Đánh giá cấu trúc rổ cặp người dùng đang chọn theo bộ rule của Pair Selection Advisor.
pub fn evaluate_basket<S: AsRef<str>>(pairs: &[S]) -> BasketEvaluation {
    let mut counts = BasketCounts::default();
    for p in pairs {
        let s = p.as_ref().trim();
        if s.is_empty() {
            continue;
        }
        match classify_asset_sector(s) {
            AssetSector::Crypto => counts.crypto += 1,
            AssetSector::Tech => counts.tech += 1,
            AssetSector::Other => counts.other += 1,
        }
        counts.total += 1;
    }

    let mut recommendations: Vec<BasketRecommendation> = Vec::new();

    if counts.crypto > 4 {
        recommendations.push(BasketRecommendation::new(
            "TOO_MANY_CRYPTO",
            "warning",
            format!(
                "Bạn đang chọn {} mã Crypto. Crypto thường biến động rất đồng bộ (cùng tăng/cùng sập theo BTC), chọn nhiều altcoin không giúp đa dạng hóa mà tăng rủi ro và tải API. Khuyến nghị chỉ giữ 2–3 mã đại diện như BTC-USDT, ETH-USDT, SOL-USDT và đặt trần `crypto_max_slots = 1`.",
                counts.crypto
            ),
        ));
    }

    if counts.tech > 0 && counts.tech < 5 {
        recommendations.push(BasketRecommendation::new(
            "TOO_FEW_TECH",
            "warning",
            format!(
                "Nhóm công nghệ hiện chỉ có {} mã. Cổ phiếu công nghệ không phải lúc nào cũng chạy chung xu hướng như Crypto; nên chọn 6–8+ mã (ví dụ NVDA, GOOGL, AAPL, MSFT, META, AMZN, AMD, TSLA) để bot luôn có mã dẫn sóng để xoay vòng.",
                counts.tech
            ),
        ));
    }

    if counts.tech == 0 && counts.crypto >= 2 {
        recommendations.push(BasketRecommendation::new(
            "CRYPTO_ONLY",
            "info",
            "Rổ hiện chỉ có Crypto (tương quan nội bộ cao). Có thể thêm 6–8 mã cổ phiếu công nghệ để giảm phụ thuộc vào chu kỳ Crypto, hoặc chuyển sang preset `CRYPTO_4H_TREND_ONLY`.",
        ));
    }

    if counts.total > 20 {
        recommendations.push(BasketRecommendation::new(
            "BASKET_TOO_LARGE",
            "warning",
            format!(
                "Rổ {} mã sẽ tăng thời gian tải nến và dùng nhiều RAM trên Intel N6000 (4GB RAM). Khuyến nghị giữ 10–15 mã và luôn giữ `top_k = 3..4` để không pha loãng vốn.",
                counts.total
            ),
        ));
    }

    let balanced = (2..=3).contains(&counts.crypto) && counts.tech >= 6;
    if balanced {
        recommendations.push(BasketRecommendation::new(
            "BALANCED_BASKET",
            "optimal",
            "Cấu trúc rổ cân bằng: ít Crypto lõi (tránh đồng pha) kết hợp nhiều mã Tech phân hóa.",
        ));
    }

    let has_warning = recommendations.iter().any(|r| r.level == "warning");
    let score = if counts.total == 0 {
        "unbalanced"
    } else if has_warning {
        "warning"
    } else if balanced {
        "optimal"
    } else {
        "unbalanced"
    };

    BasketEvaluation {
        counts,
        score: score.to_string(),
        recommendations,
    }
}

pub const PRESET_CRYPTO_TECH_CORE: &str = "CRYPTO_TECH_CORE";
pub const PRESET_CRYPTO_TECH_EXPANDED: &str = "CRYPTO_TECH_EXPANDED";
pub const PRESET_CRYPTO_4H_TREND_ONLY: &str = "CRYPTO_4H_TREND_ONLY";

/// Preset rổ cặp cài sẵn trả về cho `GET /api/v4/portfolio/presets`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortfolioPreset {
    pub id: String,
    pub name: String,
    pub pairs: Vec<String>,
    pub allocation_mode: String,
    pub strategy_preset: String,
    pub rebalance_days: usize,
    pub top_k: usize,
    pub buffer_k: usize,
    pub sector_caps: BTreeMap<AssetSector, usize>,
    pub portfolio_target_vol: f64,
    /// V4.2 rebalance deadband (default `0.05`).
    #[serde(default = "default_preset_min_weight_delta")]
    pub min_weight_delta: f64,
    pub summary: String,
    pub recommended: bool,
}

fn default_preset_min_weight_delta() -> f64 {
    0.05
}

fn sector_caps(crypto: usize, tech: usize, other: usize) -> BTreeMap<AssetSector, usize> {
    let mut caps = BTreeMap::new();
    caps.insert(AssetSector::Crypto, crypto);
    caps.insert(AssetSector::Tech, tech);
    caps.insert(AssetSector::Other, other);
    caps
}

fn pairs(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

impl PortfolioPreset {
    /// Chuyển preset thành [`crate::v4_portfolio::PortfolioConfig`] để engine dùng trực tiếp.
    pub fn to_portfolio_config(&self) -> crate::v4_portfolio::PortfolioConfig {
        let mut cfg = crate::v4_portfolio::PortfolioConfig::default();
        cfg.top_k = self.top_k;
        cfg.buffer_k = self.buffer_k;
        cfg.rebalance_days = self.rebalance_days;
        cfg.portfolio_target_vol = self.portfolio_target_vol;
        cfg.min_weight_delta = self.min_weight_delta;
        cfg.sector_caps = self.sector_caps.clone();
        cfg
    }
}

/// Danh sách preset (mặc định khuyến nghị đứng đầu: `CRYPTO_TECH_CORE`).
/// Không preset nào chứa `GLD`/`SLV`.
pub fn portfolio_presets() -> Vec<PortfolioPreset> {
    let crypto_core = ["BTC-USDT", "ETH-USDT", "SOL-USDT"];
    let tech_core = [
        "NVDA", "GOOGL", "AAPL", "MSFT", "META", "AMZN", "AMD", "TSLA",
    ];
    let mut core_pairs: Vec<&str> = Vec::with_capacity(11);
    core_pairs.extend_from_slice(&crypto_core);
    core_pairs.extend_from_slice(&tech_core);

    let tech_expanded = [
        "NVDA", "GOOGL", "AAPL", "MSFT", "META", "AMZN", "AMD", "TSLA", "AVGO", "NFLX",
        "PLTR", "TSM",
    ];
    let mut expanded_pairs: Vec<&str> = Vec::with_capacity(15);
    expanded_pairs.extend_from_slice(&crypto_core);
    expanded_pairs.extend_from_slice(&tech_expanded);

    vec![
        PortfolioPreset {
            id: PRESET_CRYPTO_TECH_CORE.to_string(),
            name: "Khuyến nghị: 3 Crypto + 8 Tech".to_string(),
            pairs: pairs(&core_pairs),
            allocation_mode: "rotation".to_string(),
            strategy_preset: "ROTATION_1D".to_string(),
            rebalance_days: 14,
            top_k: 3,
            buffer_k: 2,
            sector_caps: sector_caps(1, 3, 1),
            portfolio_target_vol: 0.28,
            min_weight_delta: 0.05,
            summary: "3 Crypto lõi + 8 Tech phân hóa — tối ưu xoay vòng, tránh rủi ro đồng pha altcoin.".to_string(),
            recommended: true,
        },
        PortfolioPreset {
            id: PRESET_CRYPTO_TECH_EXPANDED.to_string(),
            name: "Mở rộng: 3 Crypto + 12 Tech".to_string(),
            pairs: pairs(&expanded_pairs),
            allocation_mode: "rotation".to_string(),
            strategy_preset: "ROTATION_1D".to_string(),
            rebalance_days: 7,
            top_k: 3,
            buffer_k: 2,
            sector_caps: sector_caps(1, 3, 1),
            portfolio_target_vol: 0.22,
            min_weight_delta: 0.05,
            summary: "3 Crypto lõi + 12 Tech phân hóa — mở rộng cơ hội xoay vòng khi người dùng muốn quét 15 mã.".to_string(),
            recommended: false,
        },
        PortfolioPreset {
            id: PRESET_CRYPTO_4H_TREND_ONLY.to_string(),
            name: "Chỉ Crypto (4H Trend)".to_string(),
            pairs: pairs(&crypto_core),
            allocation_mode: "equal_weight".to_string(),
            strategy_preset: "DONCHIAN_4H".to_string(),
            rebalance_days: 7,
            top_k: 3,
            buffer_k: 2,
            sector_caps: sector_caps(3, 0, 0),
            portfolio_target_vol: 0.22,
            min_weight_delta: 0.05,
            summary: "Chỉ 3 Crypto lõi với chiến lược Donchian 4H — không cần feed cổ phiếu.".to_string(),
            recommended: false,
        },
    ]
}

/// Preset mặc định khuyến nghị (`CRYPTO_TECH_CORE`).
pub fn default_portfolio_preset() -> PortfolioPreset {
    portfolio_presets()
        .into_iter()
        .find(|p| p.id == PRESET_CRYPTO_TECH_CORE)
        .expect("CRYPTO_TECH_CORE preset must exist")
}

#[cfg(test)]
mod tests {
    use super::*;

    const CORE_CRYPTO: [&str; 3] = ["BTC-USDT", "ETH-USDT", "SOL-USDT"];
    const CORE_TECH: [&str; 8] = [
        "NVDA", "GOOGL", "AAPL", "MSFT", "META", "AMZN", "AMD", "TSLA",
    ];

    #[test]
    fn classify_asset_sector_handles_pairs_tickers_and_tokenized_stocks() {
        for p in ["BTC-USDT", "ETH-USDT", "SOL-USDT", "BNB-USDT", "XRP-USDC", "SUI-USD", "LINK/USDT"] {
            assert_eq!(classify_asset_sector(p), AssetSector::Crypto, "{p}");
        }
        for p in ["NVDA", "NVDAX-USDT", "TSLAX-USDT", "AAPLX-USDT", "GOOGLX-USDT", "AVGO", "TSM", "solana:MSFTX-USDT"] {
            assert_eq!(classify_asset_sector(p), AssetSector::Tech, "{p}");
        }
        for p in ["GLD", "SLV", "GLDX-USDT", "SLV-USDC", "SPCX", "SPCX-USDT", "ANT-USDT", "", "UNKNOWN"] {
            assert_eq!(classify_asset_sector(p), AssetSector::Other, "{p}");
        }
        for p in ["SPYX-USDT", "QQQX-USDT", "COINX-USDT", "MSTRX-USDT", "CRCLX-USDT"] {
            assert_eq!(classify_asset_sector(p), AssetSector::Other, "{p} là cổ phiếu/ETF token hoá, không phải Crypto");
        }
    }

    #[test]
    fn presets_have_no_gold_or_silver_and_core_is_default() {
        let presets = portfolio_presets();
        assert_eq!(presets.len(), 3);
        assert_eq!(presets[0].id, PRESET_CRYPTO_TECH_CORE);
        assert!(presets[0].recommended);
        assert_eq!(default_portfolio_preset().id, PRESET_CRYPTO_TECH_CORE);

        for preset in &presets {
            for p in &preset.pairs {
                let upper = p.to_ascii_uppercase();
                assert!(!upper.contains("GLD"), "{} contains GLD: {p}", preset.id);
                assert!(!upper.contains("SLV"), "{} contains SLV: {p}", preset.id);
                assert_ne!(classify_asset_sector(p), AssetSector::Other, "{} contains Other: {p}", preset.id);
            }
        }

        let core = &presets[0];
        assert_eq!(core.pairs.len(), 11);
        assert_eq!(core.allocation_mode, "rotation");
        assert_eq!(core.rebalance_days, 14);
        assert_eq!(core.top_k, 3);
        assert_eq!(core.buffer_k, 2);
        assert_eq!(core.sector_caps.get(&AssetSector::Crypto), Some(&1));
        assert_eq!(core.sector_caps.get(&AssetSector::Tech), Some(&3));
        assert_eq!(core.sector_caps.get(&AssetSector::Other), Some(&1));
        assert!((core.portfolio_target_vol - 0.28).abs() < 1e-12);
        assert!((core.min_weight_delta - 0.05).abs() < 1e-12);
        let core_cfg = core.to_portfolio_config();
        assert_eq!(core_cfg.rebalance_days, 14);
        assert!((core_cfg.portfolio_target_vol - 0.28).abs() < 1e-12);
        assert!((core_cfg.min_weight_delta - 0.05).abs() < 1e-12);
        assert_eq!(
            core.summary,
            "3 Crypto lõi + 8 Tech phân hóa — tối ưu xoay vòng, tránh rủi ro đồng pha altcoin."
        );

        let expanded = &presets[1];
        assert_eq!(expanded.id, PRESET_CRYPTO_TECH_EXPANDED);
        assert_eq!(expanded.pairs.len(), 15);
        assert_eq!(expanded.top_k, 3);
        assert_eq!(expanded.buffer_k, 2);
        assert_eq!(expanded.sector_caps.get(&AssetSector::Crypto), Some(&1));
        assert_eq!(expanded.sector_caps.get(&AssetSector::Tech), Some(&3));

        let trend = &presets[2];
        assert_eq!(trend.id, PRESET_CRYPTO_4H_TREND_ONLY);
        assert_eq!(trend.pairs, vec!["BTC-USDT", "ETH-USDT", "SOL-USDT"]);
        assert_eq!(trend.strategy_preset, "DONCHIAN_4H");

        // `sector_caps` phải serialize thành object JSON khóa snake_case.
        let json = serde_json::to_value(core).unwrap();
        assert_eq!(json["sectorCaps"]["crypto"], 1);
        assert_eq!(json["sectorCaps"]["tech"], 3);
        assert_eq!(json["sectorCaps"]["other"], 1);
    }

    #[test]
    fn test_basket_advisor_rules() {
        let mut balanced: Vec<String> = Vec::new();
        balanced.extend(CORE_CRYPTO.iter().map(|s| s.to_string()));
        balanced.extend(CORE_TECH.iter().map(|s| s.to_string()));
        let eval = evaluate_basket(&balanced);
        assert_eq!(eval.counts.crypto, 3);
        assert_eq!(eval.counts.tech, 8);
        assert_eq!(eval.counts.other, 0);
        assert_eq!(eval.counts.total, 11);
        assert_eq!(eval.score, "optimal");
        assert_eq!(eval.recommendations.len(), 1);
        assert_eq!(eval.recommendations[0].level, "optimal");
        assert_eq!(eval.recommendations[0].code, "BALANCED_BASKET");
        // Không có GLD/SLV trong preset hay khuyến nghị.
        for preset in portfolio_presets() {
            assert!(preset.pairs.iter().all(|p| !p.contains("GLD") && !p.contains("SLV")));
        }
        for rec in &eval.recommendations {
            assert!(!rec.message.contains("GLD") && !rec.message.contains("SLV"));
        }

        // 7 Crypto + 2 Tech -> đúng 2 cảnh báo warning (quá nhiều crypto + thiếu tech).
        let mut risky: Vec<String> = vec![
            "BTC-USDT", "ETH-USDT", "SOL-USDT", "BNB-USDT", "XRP-USDT", "LINK-USDT", "AVAX-USDT",
            "NVDA", "AAPL",
        ]
        .into_iter()
        .map(|s| s.to_string())
        .collect();
        let eval = evaluate_basket(&risky);
        assert_eq!(eval.counts.crypto, 7);
        assert_eq!(eval.counts.tech, 2);
        assert_eq!(eval.counts.total, 9);
        assert_eq!(eval.score, "warning");
        let warnings: Vec<_> = eval.recommendations.iter().filter(|r| r.level == "warning").collect();
        assert_eq!(warnings.len(), 2, "7 Crypto + 2 Tech must yield exactly 2 warnings");
        assert!(warnings.iter().any(|r| r.code == "TOO_MANY_CRYPTO"));
        assert!(warnings.iter().any(|r| r.code == "TOO_FEW_TECH"));

        // Crypto-only -> info, không phải optimal.
        let crypto_only: Vec<&str> = vec!["BTC-USDT", "ETH-USDT", "SOL-USDT"];
        let eval = evaluate_basket(&crypto_only);
        assert_eq!(eval.score, "unbalanced");
        assert!(eval.recommendations.iter().any(|r| r.code == "CRYPTO_ONLY" && r.level == "info"));
        assert!(eval.recommendations.iter().all(|r| r.level != "optimal"));

        // Rổ quá lớn (>20) -> warning dù có cấu trúc cân bằng.
        risky.clear();
        risky.extend(CORE_CRYPTO.iter().map(|s| s.to_string()));
        risky.extend(CORE_TECH.iter().map(|s| s.to_string()));
        for extra in ["AVGO", "NFLX", "PLTR", "TSM", "ORCL", "CRM", "QCOM", "NVDAX-USDT", "AAPLX-USDT", "GOOGLX-USDT"] {
            risky.push(extra.to_string());
        }
        assert_eq!(risky.len(), 21);
        let eval = evaluate_basket(&risky);
        assert_eq!(eval.counts.total, 21);
        assert_eq!(eval.score, "warning");
        assert!(eval.recommendations.iter().any(|r| r.code == "BASKET_TOO_LARGE"));

        // Empty -> unbalanced, không panic.
        let empty: Vec<String> = Vec::new();
        let eval = evaluate_basket(&empty);
        assert_eq!(eval.counts.total, 0);
        assert_eq!(eval.score, "unbalanced");
    }
}
