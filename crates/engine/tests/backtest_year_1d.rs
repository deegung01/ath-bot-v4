//! **BACKTEST 1 NĂM NẾN 1D** — chạy TOÀN BỘ 799 nến 1D đã đóng (`build/p9/fixtures/candles_year_1d.json`,
//! sha256 `df7204638fa2f8896360fcec8bc9f8c61073909521bea119425348264b301762`, OKX `bar=1Dutc`,
//! 2024-08-24 → 2026-10-31 UTC) qua **ĐÚNG đường quyết định của engine** —
//! `compute_features` + `classify_regime` → [`engine::cycle_runner::run_cycle`] (regime gate §32-39 →
//! lưới §28-30 → vốn §42-44 → cổng kinh tế §61 → trigger mức MUA) → khi có intent: `Pipeline`
//! (PAPER, cổng tiêm, 0 ký / 0 phát) → [`engine::cycle_runner::apply_fill`].
//!
//! KHÔNG chép lại logic quyết định — test chỉ LẮP các mảnh như harness đối chiếu P9-5
//! (`engine/src/harness_p9_5.rs`, đã được `p9_5_decisions.rs` ghim sha256). Cấu hình lấy NGUYÊN từ
//! `.env` hiện hành (`argx/.env`, CHỈ ĐỌC) qua `engine::config::parse_env` — một nguồn sự thật.
//!
//! KHÔNG mạng · KHÔNG ký · KHÔNG phát: nến đọc từ đĩa, quote/ví/đồng hồ là bản giả TẤT ĐỊNH
//! (cùng họ tham số với harness P9-5), pipeline chạy ở MODE=PAPER nên tự skip bước ký/phát (§134) —
//! test KHÓA `broadcasts == 0` ở MỌI intent.
//!
//! WARM-UP (§100/§5148): engine đòi >= 400 nến ĐÃ ĐÓNG ⇒ chu kỳ 0–398 (399 chu kỳ) HOLD
//! `DATA_INSUFFICIENT`; từ chu kỳ 399 (nến thứ 400 — 2025-09-27 UTC) mới có quyết định ⇒ 400 chu kỳ
//! cuối (≈ 1,1 năm) là phần CÓ QUYẾT ĐỊNH của đề bài "1 năm nến 1 ngày". Nến 1D ⇒ NGÀY là đơn vị.
//!
//! LƯU Ý 2026-10-28: chủ dự án NÂNG `MIN_SPACING_BPS` 40 → 110 trong `argx/.env` (backup
//! `build/p9/_backup_env_spacing_20261028/`) — quyết định CONFIG (không đụng engine logic); test
//! vẫn CHỈ ĐỌC `.env` và phải assert sàn 110 > required (cổng kinh tế §61 mở) + đếm lần chạm BUY LEVEL.
//!
//! Đầu ra: báo cáo markdown (mặc định `build/p9/backtest_year_1d.md`) — bảng ENTRY/EXIT kèm NGÀY-GIỜ,
//! top-5 dip (bot bắt/lỡ + lý do §108), spacing/BUY LEVEL, so required_target_bps với biên độ ATR% thật
//! của nến trong kỳ.
//!
//! THAM SỐ HOÁ BẰNG BIẾN MÔI TRƯỜNG (BRIEF_BACKTEST_YEAR_1D.md §2b — harness dùng lại được cho MỌI
//! fixture, KHÔNG đẻ thêm file test; bỏ trống hết = bộ 1D gốc, lượt cũ tái lập được):
//! - `ARGX_BT_FIXTURE`       (mặc định `build/p9/fixtures/candles_year_1d.json`) — đường dẫn fixture;
//! - `ARGX_BT_REPORT`        (mặc định `build/p9/backtest_year_1d.md`) — đường dẫn báo cáo;
//! - `ARGX_BT_SCENARIOS`     (mặc định `0.25,3.25,4,25,100`) — danh sách vốn, phân tách phẩy;
//! - `ARGX_BT_CAP_WHATIF`    (mặc định `100`) — trần lệnh cho RIÊNG dòng WHAT-IF (vốn của dòng này =
//!   kịch bản vốn lớn nhất; KHÔNG sửa `argx/.env` — LIVE_NOTIONAL_CAP_USD hiện hành vẫn 25);
//! - `ARGX_BT_EXPECT_SHA256` (mặc định trống) — đặt thì sha256 fixture PHẢI khớp, lệch ⇒ panic.
//! - `ARGX_BT_COST_MULT`     (mặc định `1`) — hệ số nhân chi phí CHO LƯỢT CHẨN ĐOÁN: trừ phí §61
//!   ×N TẠI FILL để chứng minh cột NET đổi theo chi phí (chống tái phát lớp lỗi "đường vốn GỘP").
//!   KHÔNG đụng cổng engine: required/round_trip bps dùng để GATE giữ nguyên — mult chỉ tác động
//!   lên sổ chi phí (trừ tại fill) và các cột NET của báo cáo.
//! - `ARGX_BT_COST_PROFILE`  (mặc định `CONSERVATIVE`) — HỒ SƠ CHI PHÍ của LƯỢT (BRIEF_SWEEP_REALCOST.md
//!   §0, số đo chain chỉ-đọc `build/probe/probe_fee_tiers_25usd.mjs`): `REAL` = impact 2,5 bps/chiều
//!   (đo được) + bỏ biên exit 10 bps (biên an toàn tự đặt, KHÔNG phải phí) ⇒ vòng ≈ 13,6 bps tại $25;
//!   `POOL_ONLY` = REAL + gas 0 ⇒ trần lạc quan ≈ 10,03 bps; `CONSERVATIVE` = đúng hằng số cũ
//!   (tái lập được mọi lượt trước). Pool fee 500 giữ nguyên — MẮT đã đo pool 500 là RẺ NHẤT cho $25.
//! - `ARGX_BT_QUOTE_FEE` · `ARGX_BT_QUOTE_IMPACT_BPS` · `ARGX_BT_EXIT_MARGIN_BPS` ·
//!   `ARGX_BT_GAS_PRICE_WEI` · `ARGX_BT_QUOTE_GAS_UNITS` — ghi đè LẺ từng input chi phí (đặt thì
//!   thắng preset của hồ sơ; không đặt thì dùng giá trị hồ sơ).
//! - `ARGX_BT_TREND_FILTER`  (mặc định `off`) — PROXY BỘ LỌC XU HƯỚNG ở TẦNG REPLAY (§2
//!   BRIEF_SWEEP_REALCOST.md): `sma200` = harness BỎ qua intent ENTRY khi `close < SMA200` (SMA trên
//!   nến ĐÃ ĐÓNG), EXIT xử lý bình thường. KHÔNG phải hành vi engine (engine chưa có bộ lọc này —
//!   muốn dùng thật phải sửa `engine/src/**` + MỘT vòng soi chéo khác họ model).
//!
//! SỔ KẾ TOÁN (vá 2026-11-02 — lỗ hổng cũ: đường vốn chỉ là GROSS, phí chưa trừ): harness giữ HAI
//! sổ song song — (1) **GROSS**: equity_gross = cash + units × close với cash KHÔNG bị phí đụng tới
//! (đường vốn cũ, giữ để đối chiếu); (2) **NET**: phí §61 trừ NGAY TẠI FILL — lúc VÀO trừ phần chi
//! phí phía ENTRY, lúc RA trừ phần phía EXIT, tách ĐÚNG công thức `economics.rs::round_trip_cost_bps`
//! (cùng notional = orderUsd cho cả hai phía, như engine tính gas MỘT lần rồi truyền xuống) — mọi số
//! "% so với vốn"/MaxDD/vốn cuối CHÍNH của báo cáo là NET, gross ghi kèm. RĂNG chống tái phát:
//! `|final_equity_gross − final_equity_net − Σ cost_usd| ≤ 0.01` USD ⇒ lệch là PANIC (mọi kịch bản),
//! kèm đối chiếu sổ ↔ lệnh (Σ phí lệnh đã đóng + phí ENTRY vị thế đang mở ≡ tổng đã trừ).

use engine::breaker::{RiskLimits, BREAKER_IDLE};
use engine::capital::to_raw_amount_usd;
use engine::config::parse_env;
use engine::cycle_runner::{apply_fill, run_cycle, CycleInputs, RUNNER_INIT};
use engine::db::{migrate, open_in_memory};
use engine::economics::{
    gas_bps_of_notional, gas_cost_usd_raw, required_target_bps, round_trip_cost_bps,
    setup_bps_of_notional, RequiredTargetInput, RoundTripCostInput,
};
use engine::exits::{ExitConfig, FillEvent, FillKind};
use engine::features::compute_features;
use engine::grid::GridConfig;
use engine::harness_p9_5::load_fixture;
use engine::pipeline::{
    AssetIdentity, EquitySnapshot, GasState, IntentType, InventoryReconcile, Pipeline,
    PipelineConfig, PipelinePorts, QuoteResult, SimResult, Sleeper, TokensConfig, TxRequest,
    WalletSnapshot,
};
use engine::recovery::TxReceipt;
use engine::regime::{js_max, js_min, Candle};
use engine::tier::{
    initial_tier_state, next_tier_state, TierState, TierThresholds, TIER_UPGRADE_STREAK,
};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

// ──────────────────── ĐƯỜNG DẪN (mặc định 1D — ghi đè bằng biến môi trường, §2b) ───────────────────
const FIXTURE_1D_DEFAULT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../build/p9/fixtures/candles_year_1d.json"
);
const FIXTURE_1D_LEGACY: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../build/p9/fixtures/candles_year_1d.json"
);
/// Bản lưu legacy dưới `bot_ban_moi/` (cùng sha256) sau khi restructure workspace.
const FIXTURE_1D_V5_FALLBACK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../bot_ban_moi/build/p9/fixtures/candles_year_1d.json"
);
const ENV_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../argx/.env");
const ENV_FILE_LEGACY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../argx/.env");
const ENV_FILE_V5_FALLBACK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../bot_ban_moi/argx/.env"
);
const ATH_ENV_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ath_bot/.env");
const ATH_ENV_FILE_LEGACY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../ath_bot/.env");
const ATH_ENV_FILE_V5_FALLBACK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../bot_ban_moi/ath_bot/.env"
);
const REPORT_1D_DEFAULT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../build/p9/backtest_year_1d.md"
);
const REPORT_1D_LEGACY: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../build/p9/backtest_year_1d.md"
);
const REPORT_1D_V5_FALLBACK: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../bot_ban_moi/build/p9/backtest_year_1d.md"
);

/// sha256 của dataset 1 năm nến 1D mà đề bài chỉ định (BRIEF_BACKTEST_YEAR_1D.md §1: OKX `bar=1Dutc`,
/// 799 nến đã đóng; cây không có crate md5 ⇒ ghim sha256 là đủ). Lệch = test ĐỎ, KHÔNG được tự ghi số mới.
/// Lượt fixture KHÁC: ghim bằng `ARGX_BT_EXPECT_SHA256` (đặt thì phải khớp, lệch ⇒ panic).
const FIXTURE_SHA256_1D: &str = "df7204638fa2f8896360fcec8bc9f8c61073909521bea119425348264b301762";

/// Biến môi trường có nghĩa (trim, bỏ giá trị rỗng).
fn env_var_nonempty(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Đọc biến môi trường ưu tiên tiền tố ATH_BT_*, fallback sang ARGX_BT_*.
fn env_var_compat(ath_name: &str, argx_name: &str) -> Option<String> {
    env_var_nonempty(ath_name).or_else(|| env_var_nonempty(argx_name))
}

/// Nẹp đường TƯƠNG ĐỐI vào gốc dự án (`CARGO_MANIFEST_DIR/../..` hoặc `/..`) — cargo chạy test binary với
/// cwd = thư mục package (`engine/`), KHÔNG phải gốc dự án, nên đường tương đối trong biến môi
/// trường (`ATH_BT_FIXTURE`/`ARGX_BT_FIXTURE`) sẽ không tìm thấy nếu không nẹp. Đường tuyệt đối
/// đi qua nguyên vẹn (mặc định 1D đã absolute nên so sánh ghim `== FIXTURE_1D_DEFAULT` vẫn đúng).
fn rooted_path(p: String) -> String {
    if std::path::Path::new(&p).is_absolute() {
        p
    } else {
        let p2 = format!("{}/../../{}", env!("CARGO_MANIFEST_DIR"), p);
        if std::path::Path::new(&p2).exists() {
            p2
        } else {
            format!("{}/../{}", env!("CARGO_MANIFEST_DIR"), p)
        }
    }
}

/// Fixture của lượt chạy (mặc định = bộ 1D để lượt cũ tái lập được).
fn fixture_path() -> String {
    if let Some(custom) = env_var_compat("ATH_BT_FIXTURE", "ARGX_BT_FIXTURE") {
        rooted_path(custom)
    } else if std::path::Path::new(FIXTURE_1D_DEFAULT).is_file() {
        FIXTURE_1D_DEFAULT.to_string()
    } else if std::path::Path::new(FIXTURE_1D_LEGACY).is_file() {
        FIXTURE_1D_LEGACY.to_string()
    } else {
        FIXTURE_1D_V5_FALLBACK.to_string()
    }
}

/// Báo cáo của lượt chạy (mặc định = `build/p9/backtest_year_1d.md`).
fn report_path() -> String {
    if let Some(custom) = env_var_compat("ATH_BT_REPORT", "ARGX_BT_REPORT") {
        rooted_path(custom)
    } else if std::path::Path::new(REPORT_1D_DEFAULT).parent().map_or(false, |p| p.is_dir()) {
        REPORT_1D_DEFAULT.to_string()
    } else if std::path::Path::new(REPORT_1D_V5_FALLBACK).parent().map_or(false, |p| p.is_dir()) {
        REPORT_1D_V5_FALLBACK.to_string()
    } else {
        REPORT_1D_LEGACY.to_string()
    }
}

/// Ghim sha256 của lượt (trống = không ghim; với fixture 1D mặc định vẫn khớp ghim đề bài ở test fixture).
fn expect_sha256() -> Option<String> {
    env_var_compat("ATH_BT_EXPECT_SHA256", "ARGX_BT_EXPECT_SHA256")
}

/// Danh sách vốn của lượt (mặc định đề bài: 0.25 · 3.25 · 4 · 25 · 100), phân tách phẩy.
fn scenarios_from_env() -> Vec<f64> {
    let raw = env_var_compat("ATH_BT_SCENARIOS", "ARGX_BT_SCENARIOS")
        .unwrap_or_else(|| "0.25,3.25,4,25,100".to_string());
    let mut out: Vec<f64> = Vec::new();
    for part in raw.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let v: f64 = p.parse().unwrap_or_else(|e| {
            panic!("ATH_BT_SCENARIOS/ARGX_BT_SCENARIOS: '{p}' không parse được thành số vốn: {e}")
        });
        assert!(
            v.is_finite() && v > 0.0,
            "ATH_BT_SCENARIOS/ARGX_BT_SCENARIOS: vốn {p} phải > 0"
        );
        out.push(v);
    }
    assert!(!out.is_empty(), "ATH_BT_SCENARIOS/ARGX_BT_SCENARIOS rỗng sau khi parse");
    out
}

/// Trần lệnh cho RIÊNG dòng WHAT-IF (mặc định 100 theo đề bài) — KHÔNG sửa `.env`.
fn cap_whatif_from_env() -> f64 {
    env_var_compat("ATH_BT_CAP_WHATIF", "ARGX_BT_CAP_WHATIF")
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(100.0)
}

/// Hệ số nhân chi phí CHO LƯỢT CHẨN ĐOÁN (mặc định 1.0 = số chuẩn).
fn cost_mult_from_env() -> f64 {
    let m = env_var_compat("ATH_BT_COST_MULT", "ARGX_BT_COST_MULT")
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(1.0);
    assert!(
        m.is_finite() && m >= 0.0,
        "ATH_BT_COST_MULT/ARGX_BT_COST_MULT phải là số hữu hạn ≥ 0, thấy {m}"
    );
    m
}

// ───────────── QUÉT THAM SỐ — GHI ĐÈ TỪ MÔI TRƯỜNG (BRIEF_SWEEP_PARAMS.md §1.1) ─────────────
/// Danh sách ghi đè `(KEY, VALUE)` — KEY = ĐÚNG tên khoá trong `.env` (không học từ vựng mới).
type Overrides = Vec<(String, String)>;

/// Parse `KEY=VALUE,KEY=VALUE` (dạng của `ATH_BT_OVERRIDES` / `ARGX_BT_OVERRIDES`).
fn parse_overrides_str(raw: &str) -> Overrides {
    let mut out: Overrides = Vec::new();
    for part in raw.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let (k, v) = p
            .split_once('=')
            .unwrap_or_else(|| panic!("override '{p}' thiếu '=' — đúng dạng KEY=VALUE,KEY=VALUE"));
        let k = k.trim();
        let v = v.trim();
        assert!(
            !k.is_empty() && !v.is_empty(),
            "override rỗng '{p}' — KEY/VALUE đều phải có giá trị"
        );
        out.push((k.to_string(), v.to_string()));
    }
    out
}

/// Ghi đè CƠ SỞ cho MỌI bộ của lượt quét (`ATH_BT_OVERRIDES` / `ARGX_BT_OVERRIDES`, brief §1.1).
fn global_overrides_from_env() -> Overrides {
    match env_var_compat("ATH_BT_OVERRIDES", "ARGX_BT_OVERRIDES") {
        Some(raw) => parse_overrides_str(&raw),
        None => Vec::new(),
    }
}

/// Áp ghi đè lên `BtEnv` — trả BẢN SAO đã ghi đè; `BtEnv` gốc (`.env` hiện hành) KHÔNG bị đụng.
/// Khoá lạ ⇒ PANIC: override sai chính tả phải ồn ào — nuốt lặng lẽ ⇒ cả bảng quét vô nghĩa
/// (đó là lý do phép kiểm "CÓ RĂNG" của brief §1.4 tồn tại).
fn apply_overrides(base: &BtEnv, ovs: &Overrides) -> BtEnv {
    let mut e = BtEnv {
        mode: base.mode.clone(),
        kill_switch: base.kill_switch,
        min_order_usd: base.min_order_usd,
        min_viable_usd: base.min_viable_usd,
        live_notional_cap_usd: base.live_notional_cap_usd,
        min_net_profit_bps: base.min_net_profit_bps,
        cost_safety_mult: base.cost_safety_mult,
        exit_cost_margin_bps: base.exit_cost_margin_bps,
        setup_amortization_trades: base.setup_amortization_trades,
        grid: base.grid,
        exit_cfg: base.exit_cfg,
        risk: base.risk,
        t1_max_usd: base.t1_max_usd,
    };
    for (k, v) in ovs {
        let num = || -> f64 {
            v.parse::<f64>()
                .unwrap_or_else(|err| panic!("override {k}={v} không parse được thành số: {err}"))
        };
        match k.as_str() {
            "MIN_ORDER_USD" => e.min_order_usd = num(),
            "MIN_VIABLE_CAPITAL_USD" => e.min_viable_usd = num(),
            "LIVE_NOTIONAL_CAP_USD" => e.live_notional_cap_usd = num(),
            "MIN_NET_PROFIT_BPS" => e.min_net_profit_bps = num(),
            "COST_SAFETY_MULT" => e.cost_safety_mult = num(),
            "EXIT_COST_MARGIN_BPS" => e.exit_cost_margin_bps = num(),
            "SETUP_AMORTIZATION_TRADES" => e.setup_amortization_trades = num(),
            "GRID_ATR_MULT" => e.grid.atr_mult = num(),
            "MIN_SPACING_BPS" => e.grid.min_spacing_bps = num(),
            "MAX_SPACING_BPS" => e.grid.max_spacing_bps = num(),
            "RECENTER_ATR_MULT" => e.grid.recenter_atr_mult = num(),
            "MIN_RECENTER_INTERVAL_MIN" => e.grid.min_recenter_interval_min = num(),
            "STOP_ATR_MULT" => e.exit_cfg.stop_atr_mult = num(),
            "STOP_MIN_BPS" => e.exit_cfg.stop_min_bps = num(),
            "STOP_MAX_BPS" => e.exit_cfg.stop_max_bps = num(),
            "MAX_HOLD_HOURS" => e.exit_cfg.max_hold_hours = num(),
            "TRAIL_ATR_MULT" => e.exit_cfg.trail_atr_mult = num(),
            "DAILY_LOSS_LIMIT_BPS" => e.risk.daily_loss_limit_bps = num(),
            "DRAWDOWN_SOFT_BPS" => e.risk.drawdown_soft_bps = num(),
            "DRAWDOWN_HARD_BPS" => e.risk.drawdown_hard_bps = num(),
            "DRAWDOWN_EMERGENCY_BPS" => e.risk.drawdown_emergency_bps = num(),
            "MAX_CONSECUTIVE_LOSSES" => e.risk.max_consecutive_losses = num() as u32,
            "COOLDOWN_HOURS" => e.risk.cooldown_hours = num(),
            "MICRO_MODE_THRESHOLD_USD" => e.t1_max_usd = num(),
            other => panic!(
                "override khoá '{other}' KHÔNG thuộc từ vựng `.env` mà harness tự dựng (GridConfig/ExitConfig/RiskLimits/ngưỡng economics) — sai chính tả?"
            ),
        }
    }
    e
}

/// CSV của lượt quét (mặc định `build/p9/sweep_1h.csv` theo brief §1.2; đường tương đối được
/// nẹp về gốc dự án như các biến `ARGX_BT_*` khác).
fn sweep_csv_path() -> String {
    rooted_path(
        env_var_nonempty("ARGX_BT_CSV").unwrap_or_else(|| "build/p9/sweep_1h.csv".to_string()),
    )
}

/// "0.25" · "3.25" (từ 3.248473) · "4" · "25" · "100" — nhãn kịch bản gọn.
fn fmt_cap(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}

// ─────────────────────── ĐẦU VÀO CHI PHÍ TẤT ĐỊNH (thay quote/gas THẬT — không mạng) ────────────
/// Cùng họ tham số với harness đối chiếu P9-5 (bản đã so vi sai 1:1 với oracle TS):
/// ETH 2400 USD, gas 20 gwei, quote 96 318 units, pool fee 500 (5 bps), impact 1 bps, approval
/// 46 000 units amortize theo `SETUP_AMORTIZATION_TRADES`. Số liệu này chỉ ảnh hưởng
/// `required_target_bps` (gas bps tuyến tính theo giá ETH) — không đổi kết luận; được ghi rõ
/// trong báo cáo.
const WALLET: alloy::primitives::Address =
    alloy::primitives::address!("0xf05749136b604669fA9d83125AD4f69c8d17d21A");
const USDT0: alloy::primitives::Address =
    alloy::primitives::address!("0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9");
const WETH: alloy::primitives::Address =
    alloy::primitives::address!("0x82aF49447D8a07e3bd95BD0d56f35241523fBab1");
const ROUTER: alloy::primitives::Address =
    alloy::primitives::address!("0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45");
const POOL: alloy::primitives::Address =
    alloy::primitives::address!("0x641C00A822e8b671738d32a431a4Fb6074E5c79d");
const ETH_USD: f64 = 2400.0;
const GAS_PRICE_WEI: u128 = 20_000_000;
const QUOTE_GAS_UNITS: u128 = 96_318;
const QUOTE_FEE: u32 = 500;
const QUOTE_IMPACT_BPS: f64 = 1.0;
const APPROVAL_GAS_UNITS: u128 = 46_000;
const ALLOWANCE: u128 = 10u128.pow(30);
const QUOTE_LIQUIDITY: u128 = 435_709_630_435_164_000;
const USDT0_DECIMALS: u32 = 6;
const WETH_DECIMALS: u32 = 18;
const EXIT_READINESS_WETH_MULT: f64 = 1.1; // cùng giá trị harness P9-5 (không có khoá tương ứng trong .env)

// ─────────────────── HỒ SƠ CHI PHÍ CỦA LƯỢT (BRIEF_SWEEP_REALCOST.md §0) ───────────────────
/// Mỗi lượt chạy có MỘT hồ sơ chi phí — 5 input ghi đè được bằng biến môi trường RIÊNG
/// (`ARGX_BT_QUOTE_FEE` · `ARGX_BT_QUOTE_IMPACT_BPS` · `ARGX_BT_EXIT_MARGIN_BPS` ·
/// `ARGX_BT_GAS_PRICE_WEI` · `ARGX_BT_QUOTE_GAS_UNITS`); biến nào không đặt thì dùng giá trị preset
/// của hồ sơ. Chỉ là THAM SỐ CỦA HARNESS — KHÔNG sửa `engine/src/**`, KHÔNG sửa `argx/.env`.
struct CostProfile {
    /// Nhãn hồ sơ ghi vào cột `cost_profile` của CSV sweep.
    name: String,
    /// Pool fee tier (500 = 5 bps) — giữ nguyên mọi hồ sơ (MẮT đo pool 500 rẻ nhất cho $25).
    quote_fee: u32,
    /// Impact một chiều, bps (CONSERVATIVE dùng 1,0 cũ; REAL/POOL_ONLY dùng 2,5 đo trên chain).
    quote_impact_bps: f64,
    /// `None` = dùng `EXIT_COST_MARGIN_BPS` của `.env` hiện hành (CONSERVATIVE); `Some(0.0)` = bỏ biên.
    exit_margin_bps: Option<f64>,
    /// Giá gas wei (POOL_ONLY = 0 ⇒ cả gas lẫn khấu hao approval = 0).
    gas_price_wei: u128,
    /// Gas units mỗi lượt quote (96 318 — không đổi giữa các hồ sơ).
    quote_gas_units: u128,
}

/// Đọc hồ sơ từ môi trường MỘT LẦN (OnceLock — mọi hàm dùng chung, test trong 1 tiến trình thấy
/// cùng giá trị). Preset theo bảng §0 của brief; biến lẻ nào đặt thì thắng preset (có assert).
fn cost_profile_from_env() -> CostProfile {
    let name = env_var_nonempty("ARGX_BT_COST_PROFILE")
        .unwrap_or_else(|| "CONSERVATIVE".to_string());
    let mut p = match name.as_str() {
        // Mốc cũ — đúng các hằng số phía trên ⇒ mọi lượt trước tái lập được từng chữ.
        "CONSERVATIVE" => CostProfile {
            name,
            quote_fee: QUOTE_FEE,
            quote_impact_bps: QUOTE_IMPACT_BPS,
            exit_margin_bps: None,
            gas_price_wei: GAS_PRICE_WEI,
            quote_gas_units: QUOTE_GAS_UNITS,
        },
        // Phí thật đo được: 10,03 bps vòng = 2×(2,5 phí) + 2×(2,5 impact) ⇒ impact 2,5 bps/chiều;
        // gas giữ 20e6 wei (≈3,6 bps). Bỏ biên exit 10 bps (biên an toàn lúc thoát xấu, KHÔNG phải phí).
        "REAL" => CostProfile {
            name,
            quote_fee: 500,
            quote_impact_bps: 2.5,
            exit_margin_bps: Some(0.0),
            gas_price_wei: GAS_PRICE_WEI,
            quote_gas_units: QUOTE_GAS_UNITS,
        },
        // Trần lạc quan: chỉ phí sàn thu (phí + impact), gas 0 ⇒ ≈ 10,03 bps tại $25.
        "POOL_ONLY" => CostProfile {
            name,
            quote_fee: 500,
            quote_impact_bps: 2.5,
            exit_margin_bps: Some(0.0),
            gas_price_wei: 0,
            quote_gas_units: QUOTE_GAS_UNITS,
        },
        other => panic!(
            "ARGX_BT_COST_PROFILE '{other}' không thuộc CONSERVATIVE|REAL|POOL_ONLY (BRIEF_SWEEP_REALCOST.md §0)"
        ),
    };
    let f64_var = |key: &str| -> Option<f64> {
        let v = env_var_nonempty(key).and_then(|s| s.parse::<f64>().ok());
        assert!(
            v.is_none() || v.is_some_and(|x| x.is_finite()),
            "{key} phải là số hữu hạn"
        );
        v
    };
    if let Some(v) = f64_var("ARGX_BT_QUOTE_IMPACT_BPS") {
        assert!(v >= 0.0, "ARGX_BT_QUOTE_IMPACT_BPS phải ≥ 0, thấy {v}");
        p.quote_impact_bps = v;
    }
    if let Some(v) = f64_var("ARGX_BT_EXIT_MARGIN_BPS") {
        assert!(v >= 0.0, "ARGX_BT_EXIT_MARGIN_BPS phải ≥ 0, thấy {v}");
        p.exit_margin_bps = Some(v);
    }
    if let Some(v) = env_var_nonempty("ARGX_BT_QUOTE_FEE") {
        p.quote_fee = v
            .parse::<u32>()
            .unwrap_or_else(|e| panic!("ARGX_BT_QUOTE_FEE '{v}' không parse được thành u32: {e}"));
    }
    if let Some(v) = env_var_nonempty("ARGX_BT_GAS_PRICE_WEI") {
        p.gas_price_wei = v
            .parse::<u128>()
            .unwrap_or_else(|e| panic!("ARGX_BT_GAS_PRICE_WEI '{v}' không parse được thành u128: {e}"));
    }
    if let Some(v) = env_var_nonempty("ARGX_BT_QUOTE_GAS_UNITS") {
        p.quote_gas_units = v
            .parse::<u128>()
            .unwrap_or_else(|e| panic!("ARGX_BT_QUOTE_GAS_UNITS '{v}' không parse được thành u128: {e}"));
    }
    p
}

static COST_PROFILE: std::sync::OnceLock<CostProfile> = std::sync::OnceLock::new();

/// Hồ sơ chi phí hiệu lực của tiến trình (đọc env lần đầu, rồi cache).
fn cost() -> &'static CostProfile {
    COST_PROFILE.get_or_init(cost_profile_from_env)
}

// ───────────── PROXY BỘ LỌC XU HƯỚNG — TẦNG REPLAY (BRIEF_SWEEP_REALCOST.md §2) ─────────────
/// Đây là PHÉP ĐO TRẦN, KHÔNG phải hành vi engine: khi bật `sma200`, HARNESS bỏ qua intent ENTRY
/// ở các chu kỳ `close < SMA200` (SMA tính trên chính chuỗi nến ĐÃ ĐÓNG), EXIT xử lý bình thường.
/// Muốn dùng thật phải sửa `engine/src/**` + MỘT vòng soi chéo khác họ model.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TrendFilter {
    Off,
    Sma200,
}

impl TrendFilter {
    fn label(self) -> &'static str {
        match self {
            TrendFilter::Off => "off",
            TrendFilter::Sma200 => "sma200",
        }
    }
}

fn trend_filter_from_env() -> TrendFilter {
    match env_var_nonempty("ARGX_BT_TREND_FILTER").as_deref() {
        None => TrendFilter::Off,
        Some("off") => TrendFilter::Off,
        Some("sma200") => TrendFilter::Sma200,
        Some(other) => panic!(
            "ARGX_BT_TREND_FILTER '{other}' không thuộc off|sma200 (BRIEF_SWEEP_REALCOST.md §2)"
        ),
    }
}

static TREND_FILTER: std::sync::OnceLock<TrendFilter> = std::sync::OnceLock::new();

fn trend_filter() -> TrendFilter {
    *TREND_FILTER.get_or_init(trend_filter_from_env)
}

/// SMA200 trên CHUỖI NẾN ĐÃ ĐÓNG (cửa sổ 200 nến cuối của cửa sổ quyết định) — `None` khi chưa đủ
/// 200 nến (sau warm-up 400 luôn đủ ⇒ không bao giờ None ở vùng có quyết định).
fn sma200_close(window: &[Candle]) -> Option<f64> {
    if window.len() < 200 {
        return None;
    }
    let seg = &window[window.len() - 200..];
    Some(seg.iter().map(|c| c.close).sum::<f64>() / 200.0)
}

/// Ngưỡng warm-up (§100/§5148): dưới 400 nến đóng ⇒ HOLD `DATA_INSUFFICIENT`.
const MIN_HISTORY_BARS: usize = 400;
/// Chu kỳ ĐẦU TIÊN đủ dữ liệu (window 0..=399 đã có 400 nến đóng) — warm-up là 0..=398 (399 chu kỳ).
const FIRST_TRADING_CYCLE: usize = MIN_HISTORY_BARS - 1;

// ───────────────────────────── CẤU HÌNH HIỆN HÀNH từ `argx/.env` (CHỈ ĐỌC) ──────────────────────
struct BtEnv {
    mode: String,
    kill_switch: bool,
    min_order_usd: f64,
    min_viable_usd: f64,
    live_notional_cap_usd: f64,
    min_net_profit_bps: f64,
    cost_safety_mult: f64,
    exit_cost_margin_bps: f64,
    setup_amortization_trades: f64,
    grid: GridConfig,
    exit_cfg: ExitConfig,
    risk: RiskLimits,
    t1_max_usd: f64,
}

fn env_f(map: &BTreeMap<String, String>, key: &str) -> f64 {
    map.get(key)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .unwrap_or_else(|| panic!(".env hiện hành thiếu khoá số {key}"))
}

fn load_bt_env() -> BtEnv {
    let candidates = [
        ATH_ENV_FILE,
        ATH_ENV_FILE_LEGACY,
        ENV_FILE,
        ENV_FILE_LEGACY,
        ATH_ENV_FILE_V5_FALLBACK,
        ENV_FILE_V5_FALLBACK,
    ];
    let mut chosen = ATH_ENV_FILE;
    for cand in candidates {
        if std::path::Path::new(cand).is_file() {
            chosen = cand;
            break;
        }
    }
    let text = std::fs::read_to_string(chosen).unwrap_or_else(|e| panic!("không đọc được .env hiện hành {chosen}: {e}"));
    let map = parse_env(&text);
    let mode = map.get("MODE").cloned().unwrap_or_default();
    assert_eq!(
        mode, "PAPER",
        "backtest bám cấu hình hiện hành: MODE trong .env phải là PAPER"
    );
    let kill = map
        .get("KILL_SWITCH")
        .map(|s| s.trim() == "true")
        .unwrap_or(false);
    assert!(
        !kill,
        "KILL_SWITCH=true trong .env hiện hành ⇒ bot đang dừng — kiểm tra lại .env"
    );
    BtEnv {
        mode,
        kill_switch: kill,
        min_order_usd: env_f(&map, "MIN_ORDER_USD"),
        min_viable_usd: env_f(&map, "MIN_VIABLE_CAPITAL_USD"),
        live_notional_cap_usd: env_f(&map, "LIVE_NOTIONAL_CAP_USD"),
        min_net_profit_bps: env_f(&map, "MIN_NET_PROFIT_BPS"),
        cost_safety_mult: env_f(&map, "COST_SAFETY_MULT"),
        // Hồ sơ chi phí có thể GHIM biên exit (REAL/POOL_ONLY = 0,0 — biến lẻ cũng ghi đè được);
        // None = giữ nguyên giá trị `.env` hiện hành (CONSERVATIVE).
        exit_cost_margin_bps: cost()
            .exit_margin_bps
            .unwrap_or_else(|| env_f(&map, "EXIT_COST_MARGIN_BPS")),
        setup_amortization_trades: env_f(&map, "SETUP_AMORTIZATION_TRADES"),
        grid: GridConfig {
            atr_mult: env_f(&map, "GRID_ATR_MULT"),
            min_spacing_bps: env_f(&map, "MIN_SPACING_BPS"),
            max_spacing_bps: env_f(&map, "MAX_SPACING_BPS"),
            recenter_atr_mult: env_f(&map, "RECENTER_ATR_MULT"),
            min_recenter_interval_min: env_f(&map, "MIN_RECENTER_INTERVAL_MIN"),
        },
        exit_cfg: ExitConfig {
            stop_atr_mult: env_f(&map, "STOP_ATR_MULT"),
            stop_min_bps: env_f(&map, "STOP_MIN_BPS"),
            stop_max_bps: env_f(&map, "STOP_MAX_BPS"),
            max_hold_hours: env_f(&map, "MAX_HOLD_HOURS"),
            trail_atr_mult: env_f(&map, "TRAIL_ATR_MULT"),
        },
        risk: RiskLimits {
            daily_loss_limit_bps: env_f(&map, "DAILY_LOSS_LIMIT_BPS"),
            drawdown_soft_bps: env_f(&map, "DRAWDOWN_SOFT_BPS"),
            drawdown_hard_bps: env_f(&map, "DRAWDOWN_HARD_BPS"),
            drawdown_emergency_bps: env_f(&map, "DRAWDOWN_EMERGENCY_BPS"),
            max_consecutive_losses: env_f(&map, "MAX_CONSECUTIVE_LOSSES") as u32,
            cooldown_hours: env_f(&map, "COOLDOWN_HOURS"),
        },
        t1_max_usd: env_f(&map, "MICRO_MODE_THRESHOLD_USD"),
    }
}

impl BtEnv {
    fn tier_thresholds(&self) -> TierThresholds {
        TierThresholds {
            min_order_usd: self.min_order_usd,
            t1_max_usd: self.t1_max_usd,
            t2_max_usd: 250.0,
            t3_max_usd: 2500.0,
        }
    }
}

// ───────────────────────────── CỔNG TIÊM (PAPER — tất định, không mạng) ─────────────────────────
struct NoopSleeper;
impl Sleeper for NoopSleeper {
    fn sleep(&self, _ms: u64) {}
}
static NOOP_SLEEPER: NoopSleeper = NoopSleeper;

struct BtPorts {
    conn: Rc<rusqlite::Connection>,
    cfg: PipelineConfig,
    now_ms: i64,
    price: f64,
    /// Vốn triển khai của kịch bản (snapshot ví phải khớp vốn đang chạy).
    capital: f64,
    inv_weth: u128,
    usdt0_raw: u128,
}

impl BtPorts {
    fn snapshot_of(&self) -> WalletSnapshot {
        WalletSnapshot {
            is_eoa: true,
            nonce: 0,
            deployable_usd: self.capital,
            gas: GasState { ready: true },
            assets: vec![
                AssetIdentity {
                    address: USDT0,
                    key: "USDT0".to_string(),
                    decimals: USDT0_DECIMALS as u8,
                },
                AssetIdentity {
                    address: WETH,
                    key: "WETH".to_string(),
                    decimals: WETH_DECIMALS as u8,
                },
            ],
        }
    }

    /// Quote TIÊM — `amount_out` tính TẤT ĐỊNH từ `price` (cùng công thức với `fake_quote`
    /// của harness P9-5). KHÔNG bịa số đo thật.
    fn quote_of(&self, side: engine::gates::Side, amount_in_raw: u128) -> QuoteResult {
        let price = self.price;
        let amount_out = match side {
            engine::gates::Side::Buy => (((amount_in_raw as f64) * 1e12) / price).floor() as u128,
            engine::gates::Side::Sell => {
                (((amount_in_raw as f64) / 1e18) * price * 1e6).floor() as u128
            }
        };
        QuoteResult {
            pool: POOL,
            fee: cost().quote_fee,
            amount_out,
            gas_estimate: cost().quote_gas_units,
            age_ms: 0,
            liquidity: QUOTE_LIQUIDITY,
            price_impact_bps: cost().quote_impact_bps,
            feed_quote_deviation_bps: 0.0,
        }
    }
}

impl PipelinePorts for BtPorts {
    fn conn(&self) -> &rusqlite::Connection {
        self.conn.as_ref()
    }
    fn cfg(&self) -> &PipelineConfig {
        &self.cfg
    }
    fn now(&self) -> i64 {
        self.now_ms
    }
    fn halted(&self) -> bool {
        false
    }
    fn snapshot(&self) -> WalletSnapshot {
        self.snapshot_of()
    }
    fn breaker(&self) -> engine::breaker::BreakerState {
        BREAKER_IDLE
    }
    fn equity(&self) -> EquitySnapshot {
        EquitySnapshot {
            day_start_usd: self.capital,
            peak_usd: self.capital,
            current_usd: self.capital,
            consecutive_losses: 0,
            last_loss_at_ms: None,
        }
    }
    fn inventory_raw(&self) -> HashMap<String, u128> {
        let mut m = HashMap::new();
        m.insert(format!("{USDT0:#x}"), self.usdt0_raw);
        m.insert(format!("{WETH:#x}"), self.inv_weth);
        m
    }
    fn pending_tx(&self) -> bool {
        false
    }
    fn regime_allowed(&self) -> Option<Box<dyn Fn(engine::gates::Side) -> bool + Send + Sync>> {
        None
    }
    fn nonce_lane(&self) -> Option<&dyn engine::pipeline::NonceLane> {
        None
    }
    fn signer(&self) -> Option<&dyn engine::pipeline::Signer> {
        None
    }
    fn broadcaster(&self) -> Option<&dyn engine::pipeline::Broadcaster> {
        None
    }
    fn receipt_waiter(&self) -> Option<&dyn engine::pipeline::ReceiptWaiter> {
        None
    }
    fn sleeper(&self) -> &dyn Sleeper {
        &NOOP_SLEEPER
    }
    fn alert_sink(&self) -> Option<&dyn engine::pipeline::AlertSink> {
        None
    }
    fn obtain_quote(
        &self,
        side: engine::gates::Side,
        amount_in_raw: u128,
    ) -> Result<Option<QuoteResult>, String> {
        Ok(Some(self.quote_of(side, amount_in_raw)))
    }
    fn simulate(&self, _tx: &TxRequest, _with_funding: bool) -> Result<SimResult, String> {
        Ok(SimResult {
            ok: true,
            code: None,
            data: "0x".to_string(),
        })
    }
    fn get_allowance(
        &self,
        _token: &alloy::primitives::Address,
        _spender: &alloy::primitives::Address,
    ) -> Result<u128, String> {
        Ok(ALLOWANCE)
    }
    fn approve_cap_raw(&self) -> u128 {
        0
    }
    fn wait_receipt(&self, _tx_hash: &str) -> Result<TxReceipt, String> {
        Err("không tiêm cổng chờ biên lai (PAPER không phát tx)".to_string())
    }
    fn get_wallet_snapshot(
        &self,
        _address: &alloy::primitives::Address,
    ) -> Result<WalletSnapshot, String> {
        Ok(self.snapshot_of())
    }
    fn reconcile_inventory(
        &self,
        _wallet: &alloy::primitives::Address,
    ) -> Result<InventoryReconcile, String> {
        Ok(InventoryReconcile {
            ok: true,
            discrepancies: Vec::new(),
        })
    }
}

/// `PipelineConfig` cho kịch bản vốn `capital` — GIÁ TRỊ LẤY TỪ `.env` hiện hành (không đoán).
fn cfg_for(env: &BtEnv, _capital: f64, tier: engine::tier::Tier) -> PipelineConfig {
    PipelineConfig {
        mode: engine::config::Mode::Paper,
        wallet: WALLET,
        router: ROUTER,
        max_quote_age_ms: 5000,
        max_price_impact_bps: 50.0,
        max_feed_deviation_bps: 100.0,
        protective_price_impact_mult: 3.0,
        protective_feed_deviation_mult: 3.0,
        max_gas_bps_of_notional: 100.0,
        min_net_profit_bps: env.min_net_profit_bps,
        cost_safety_mult: env.cost_safety_mult,
        exit_cost_margin_bps: env.exit_cost_margin_bps,
        default_slippage_bps: 50.0,
        max_slippage_bps: 100.0,
        eth_usd: ETH_USD,
        gas_price_wei: cost().gas_price_wei,
        min_order_usd: env.min_order_usd,
        min_viable_usd: env.min_viable_usd,
        approval_gas_units: APPROVAL_GAS_UNITS,
        setup_amortization_trades: env.setup_amortization_trades,
        auto_approve_micro: false,
        max_approval_cost_bps: 100.0,
        exit_readiness_weth_mult: EXIT_READINESS_WETH_MULT,
        tokens: TokensConfig {
            usdt0: USDT0,
            weth: WETH,
        },
        risk: env.risk,
        tier,
        risk_overrides: engine::breaker::RiskOverrides { t1: None, t2: None },
        approve_confirm: None,
    }
}

// ───────────────────────────── MÔ HÌNH DỮ LIỆU BÁO CÁO ──────────────────────────────────────────
struct CycleRow {
    i: usize,
    ts: i64,
    price: f64,
    reason: &'static str,
    intent: Option<&'static str>,
    regime: &'static str,
    atr_pct: f64,
    spacing: f64,
    buy_level: f64,
    required: f64,
    order_usd: f64,
    pipeline_ok: Option<bool>,
    pipeline_reason: Option<String>,
    position: &'static str,
    equity: f64,
    /// Đường vốn NET = equity − phí §61 đã trừ tại fill tới thời điểm này.
    equity_net: f64,
    /// TRUE khi chu kỳ này có intent ENTRY bị PROXY bộ lọc xu hướng chặn (chỉ khi
    /// `ARGX_BT_TREND_FILTER=sma200` và `close < SMA200`) — ENTRY KHÔNG diễn ra, EXIT vẫn chạy.
    trend_blocked: bool,
}

struct Trade {
    entry_i: usize,
    entry_ts: i64,
    entry_price: f64,
    order_usd: f64,
    exit_i: usize,
    exit_ts: i64,
    exit_price: f64,
    exit_reason: &'static str,
    gross_bps: f64,
    gross_usd: f64,
    net_bps: f64,
    /// PnL ròng USD của lệnh (orderUsd × net_bps / 10⁴) — đúng bằng gross_usd − cost_usd.
    net_usd: f64,
    /// Tổng phí §61 đã trừ cho lệnh (phí ENTRY tại fill + phí EXIT tại fill), USD =
    /// cost_mult × rt_bps × orderUsd / 10⁴.
    cost_usd: f64,
    /// round-trip §61 tại notional của lệnh (bps — SỐ MÔ HÌNH CHI PHÍ gốc, CHƯA nhân cost_mult).
    rt_bps: f64,
    hold_bars: usize,
}

struct ScenarioResult {
    label: String,
    /// Nhãn ngắn cho bảng dip ("V0.25", "WHAT-IF(100/100)"…).
    short: String,
    capital: f64,
    /// Trần lệnh dùng cho kịch bản này (= .env, RIÊNG dòng WHAT-IF = ARGX_BT_CAP_WHATIF).
    cap_usd: f64,
    notional_req: f64,
    required_bps: f64,
    round_trip_bps: f64,
    rows: Vec<CycleRow>,
    trades: Vec<Trade>,
    /// Intent pipeline TỪ CHỐNG (chu kỳ, mã runner, mã pipeline) — lệnh bị cổng chặn.
    rejected: Vec<(usize, &'static str, String)>,
    entry_is: Vec<usize>,
    reason_counts: BTreeMap<&'static str, usize>,
    max_dd_bps: f64,
    max_dd_usd: f64,
    final_equity: f64,
    // ── SỔ NET (phí §61 trừ TẠI FILL — vá 2026-11-02) ──
    /// Hệ số nhân chi phí của lượt (1.0 = số chuẩn; 2.0 = lượt chẩn đoán ×2).
    cost_mult: f64,
    /// Vốn cuối NET = gross − Σ phí đã trừ tại fill (gồm vị thế đang mở theo close cuối).
    final_equity_net: f64,
    /// Σ cost_usd trừ TẠI FILL (phí ENTRY của MỌI lệnh — kể cả lệnh chưa thoát — + phí EXIT lệnh đã đóng).
    cost_usd_total: f64,
    /// PnL ròng tổng = final_equity_net − vốn (bao gồm cả vị thế đang mở theo close cuối).
    pnl_net_usd_total: f64,
    /// Σ PnL ròng USD CHỈ đếm lệnh ĐÃ ĐÓNG (Σ orderUsd × net_bps — đối chiếu chéo với bảng lệnh).
    pnl_net_closed_usd: f64,
    max_dd_net_bps: f64,
    max_dd_net_usd: f64,
}

/// Một "chân dip": đoạn giá dưới đỉnh trượt dần, kết thúc khi close lập đỉnh trượt mới.
struct Dip {
    peak_i: usize,
    peak_p: f64,
    bottom_i: usize,
    bottom_p: f64,
    end_i: usize,
    depth_bps: f64,
}

fn find_dips(candles: &[Candle]) -> Vec<Dip> {
    let mut dips: Vec<Dip> = Vec::new();
    if candles.is_empty() {
        return dips;
    }
    let mut peak_p = candles[0].close;
    let mut peak_i = 0usize;
    let mut bottom_p = peak_p;
    let mut bottom_i = 0usize;
    let mut in_leg = false;
    for (i, c) in candles.iter().enumerate() {
        let close = c.close;
        if close > peak_p {
            if in_leg {
                dips.push(Dip {
                    peak_i,
                    peak_p,
                    bottom_i,
                    bottom_p,
                    end_i: i - 1,
                    depth_bps: (peak_p - bottom_p) / peak_p * 1e4,
                });
                in_leg = false;
            }
            peak_p = close;
            peak_i = i;
            bottom_p = close;
            bottom_i = i;
        } else if close < bottom_p {
            bottom_p = close;
            bottom_i = i;
            in_leg = true;
        }
    }
    if in_leg {
        dips.push(Dip {
            peak_i,
            peak_p,
            bottom_i,
            bottom_p,
            end_i: candles.len() - 1,
            depth_bps: (peak_p - bottom_p) / peak_p * 1e4,
        });
    }
    dips.sort_by(|a, b| {
        b.depth_bps
            .partial_cmp(&a.depth_bps)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    dips
}

// ───────────────────────────── CHẠY MỘT KỊCH BẢN VỐN ───────────────────────────────────────────
fn round_trip_at(env: &BtEnv, notional_usd: f64) -> f64 {
    let gas_usd = gas_cost_usd_raw(cost().quote_gas_units, cost().gas_price_wei, ETH_USD);
    let setup_gas_usd = gas_cost_usd_raw(APPROVAL_GAS_UNITS, cost().gas_price_wei, ETH_USD);
    round_trip_cost_bps(RoundTripCostInput {
        entry_quote_cost_bps: cost().quote_impact_bps + (cost().quote_fee as f64) / 100.0 / 2.0,
        exit_cost_margin_bps: env.exit_cost_margin_bps,
        gas_usd_entry: gas_usd,
        gas_usd_exit: gas_usd,
        notional_usd,
        setup_gas_usd: Some(setup_gas_usd),
        setup_amortize_cycles: Some(env.setup_amortization_trades),
        approvals_done: Some(false),
    })
}

/// Tách round-trip §61 thành HAI PHÍA theo ĐÚNG công thức `economics.rs::round_trip_cost_bps`
/// (KHÔNG bịa hệ số; dùng cùng notional cho cả hai phía — engine tính gas MỘT lần rồi truyền xuống
/// cho cả hai chiều, xem `round_trip_cost_bps` và pin test trong `economics.rs`):
/// - phí ENTRY = entryQuoteCostBps + gasBps(entry) + setupBps (khấu hao approval);
/// - phí EXIT  = entryQuoteCostBps + EXIT_COST_MARGIN_BPS + gasBps(exit).
///
/// Tổng hai phía ≡ round_trip_cost_bps(input) — assert 1e-9, lệch là PANIC (chống tách sai công thức).
fn split_rt_at(env: &BtEnv, notional_usd: f64) -> (f64, f64) {
    let gas_usd = gas_cost_usd_raw(cost().quote_gas_units, cost().gas_price_wei, ETH_USD);
    let setup_gas_usd = gas_cost_usd_raw(APPROVAL_GAS_UNITS, cost().gas_price_wei, ETH_USD);
    let entry_quote = cost().quote_impact_bps + (cost().quote_fee as f64) / 100.0 / 2.0;
    let entry = entry_quote
        + gas_bps_of_notional(gas_usd, notional_usd)
        + setup_bps_of_notional(setup_gas_usd, env.setup_amortization_trades, notional_usd);
    let exit = entry_quote + env.exit_cost_margin_bps + gas_bps_of_notional(gas_usd, notional_usd);
    let rt = round_trip_at(env, notional_usd);
    assert!(
        (entry + exit - rt).abs() < 1e-9,
        "tách phí §61 lệch tổng round-trip: entry {entry} + exit {exit} = {} vs rt {rt} (notional {notional_usd})",
        entry + exit
    );
    (entry, exit)
}

fn run_scenario(
    env: &BtEnv,
    label: &str,
    short: &str,
    capital: f64,
    cap_usd: f64,
    cost_mult: f64,
    candles: &[Candle],
) -> ScenarioResult {
    // notional để tính ngưỡng §61 = "cỡ lệnh bot sẽ dùng" (min(vốn, trần), kẹp dưới bằng sàn lệnh —
    // cùng quy ước bảng chi phí của api: notionalSource = MIN_ORDER_USD khi vốn chưa tới sàn).
    // `cap_usd` = trần lệnh hiệu lực của kịch bản (.env; RIÊNG dòng WHAT-IF là ARGX_BT_CAP_WHATIF).
    let notional_req = js_min(js_max(js_min(capital, cap_usd), env.min_order_usd), cap_usd);
    let round_trip_bps = round_trip_at(env, notional_req);
    let gas_usd = gas_cost_usd_raw(cost().quote_gas_units, cost().gas_price_wei, ETH_USD);
    let setup_gas_usd = gas_cost_usd_raw(APPROVAL_GAS_UNITS, cost().gas_price_wei, ETH_USD);
    let required_bps = required_target_bps(RequiredTargetInput {
        cost: RoundTripCostInput {
            entry_quote_cost_bps: cost().quote_impact_bps + (cost().quote_fee as f64) / 100.0 / 2.0,
            exit_cost_margin_bps: env.exit_cost_margin_bps,
            gas_usd_entry: gas_usd,
            gas_usd_exit: gas_usd,
            notional_usd: notional_req,
            setup_gas_usd: Some(setup_gas_usd),
            setup_amortize_cycles: Some(env.setup_amortization_trades),
            approvals_done: Some(false),
        },
        cost_safety_mult: env.cost_safety_mult,
        min_net_profit_bps: env.min_net_profit_bps,
    });

    let conn = Rc::new(open_in_memory().expect("mở SQLite in-memory"));
    migrate(&conn).expect("migrate schema (§87/§120)");

    let mut state: engine::cycle_runner::RunnerState = RUNNER_INIT;
    let mut tier_state: TierState = initial_tier_state(capital, env.tier_thresholds());
    let mut inv_weth: u128 = 0;
    let usdt0_raw: u128 = (capital * 1e6).floor() as u128;

    let mut cash = capital; // SỔ NET: phí §61 trừ NGAY TẠI FILL (đường gross tái lập = net + cum_cost)
    let mut cum_cost = 0.0f64; // Σ cost_usd đã trừ tại fill (phí ENTRY mọi lệnh + phí EXIT lệnh đã đóng)
    let mut open_cost = 0.0f64; // phí ENTRY của vị thế ĐANG MỞ (về 0 khi thoát) — đối chiếu sổ ↔ lệnh
    let mut units = 0.0f64;
    let mut open_entry: Option<(usize, i64, f64, f64)> = None; // (i, ts, giá vào, orderUsd)

    let mut rows: Vec<CycleRow> = Vec::with_capacity(candles.len());
    let mut trades: Vec<Trade> = Vec::new();
    let mut rejected: Vec<(usize, &'static str, String)> = Vec::new();
    let mut entry_is: Vec<usize> = Vec::new();
    let mut reason_counts: BTreeMap<&'static str, usize> = BTreeMap::new();

    for i in 0..candles.len() {
        let window = &candles[0..=i];
        let price = candles[i].close;
        let now_ms = (candles[i].ts + 60_000) as f64; // nến ĐÃ ĐÓNG — mốc quyết định ts+60s giữ nguyên từ khuôn P9-8 (khoảng cách giữa các chu kỳ 1D = 86 400 s nên mọi logic khoảng cách — hold/cooldown/recenter — không đổi)

        let tier_step = next_tier_state(
            tier_state,
            capital,
            env.tier_thresholds(),
            TIER_UPGRADE_STREAK,
        );
        tier_state = tier_step.state;

        let f = compute_features(window);
        let inputs = CycleInputs {
            now_ms,
            candles: window,
            price,
            atr_pct_1h: f.atr_pct,
            adverse_regime_bars: 0.0,
            deployable_usd: capital,
            min_order_usd: env.min_order_usd,
            live_notional_cap_usd: cap_usd,
            required_target_bps: required_bps,
            inventory_weth_raw: inv_weth,
            usdt0_decimals: USDT0_DECIMALS,
            weth_decimals: WETH_DECIMALS,
            usdt0_usd_price: 1.0,
            exit_cfg: env.exit_cfg,
            grid_cfg: Some(env.grid),
            cycle_id: format!("bt{i}"),
            intent_id: format!("bi{i}"),
        };

        let d = run_cycle(state, &inputs);
        *reason_counts.entry(d.reason.as_str()).or_insert(0) += 1;

        let mut pipeline_ok: Option<bool> = None;
        let mut pipeline_reason: Option<String> = None;

        // PROXY BỘ LỌC XU HƯỚNG (tầng replay — BRIEF_SWEEP_REALCOST.md §2, KHÔNG phải hành vi
        // engine): bật `sma200` ⇒ BỎ qua intent ENTRY khi `close < SMA200` (SMA trên nến ĐÃ ĐÓNG);
        // intent EXIT không bị đụng tới. State vẫn nhận `d.state` (chưa fill) — như chu kỳ không
        // có intent; chu kỳ vẫn đếm vào `entries_blocked_trend` để báo cáo.
        let trend_blocked = trend_filter() == TrendFilter::Sma200
            && d.intent_type == Some(IntentType::Entry)
            && sma200_close(window).is_some_and(|sma| price < sma);

        if trend_blocked {
            state = d.state;
        } else if let Some(intent) = d.intent.clone() {
            let ports = BtPorts {
                conn: Rc::clone(&conn),
                cfg: cfg_for(env, capital, tier_state.tier),
                now_ms: now_ms as i64,
                price,
                capital,
                inv_weth,
                usdt0_raw,
            };
            let mut pipeline = Pipeline::new(ports);
            let res = pipeline.run(intent);
            assert_eq!(res.broadcasts, 0, "c{i}: PAPER phải 0 lần phát (§134)");
            pipeline_ok = Some(res.ok);
            pipeline_reason = res
                .reason
                .as_ref()
                .map(|r| format!("{} — {}", r.code, r.human));
            if res.ok {
                match d.intent_type {
                    Some(IntentType::Entry) => {
                        state = apply_fill(
                            d.state,
                            FillEvent {
                                kind: FillKind::Buy,
                                price,
                                at_ms: now_ms,
                            },
                            Some(d.planned_spacing_bps),
                        );
                        inv_weth = to_raw_amount_usd(d.order_usd, price, WETH_DECIMALS);
                        // Phí phía VÀO trừ NGAY TẠI FILL (tách §61 đúng công thức — comment ở
                        // split_rt_at). Trừ vào cash, units vẫn = orderUsd/giá để khớp cột `orderUsd`.
                        let (entry_bps, _) = split_rt_at(env, d.order_usd);
                        let entry_cost_usd = cost_mult * entry_bps * d.order_usd / 1e4;
                        cash -= d.order_usd;
                        cash -= entry_cost_usd;
                        cum_cost += entry_cost_usd;
                        open_cost = entry_cost_usd;
                        units = d.order_usd / price;
                        open_entry = Some((i, candles[i].ts, price, d.order_usd));
                        entry_is.push(i);
                    }
                    Some(_) => {
                        let (ei, ets, ep, ou) = open_entry
                            .take()
                            .unwrap_or_else(|| panic!("c{i}: EXIT mà không có ENTRY đang mở"));
                        state = apply_fill(
                            d.state,
                            FillEvent {
                                kind: FillKind::Exit,
                                price,
                                at_ms: now_ms,
                            },
                            None,
                        );
                        inv_weth = 0;
                        cash += units * price;
                        // Phí phía RA trừ NGAY TẠI FILL (notional = orderUsd của lệnh — cùng notional
                        // engine dùng cho gas/setup, xem split_rt_at).
                        let (_, exit_bps) = split_rt_at(env, ou);
                        let rt_bps = round_trip_at(env, ou);
                        let exit_cost_usd = cost_mult * exit_bps * ou / 1e4;
                        cash -= exit_cost_usd;
                        cum_cost += exit_cost_usd;
                        open_cost = 0.0;
                        let gross_bps = (price / ep - 1.0) * 1e4;
                        let net_bps = gross_bps - cost_mult * rt_bps;
                        let cost_usd = cost_mult * rt_bps * ou / 1e4;
                        trades.push(Trade {
                            entry_i: ei,
                            entry_ts: ets,
                            entry_price: ep,
                            order_usd: ou,
                            exit_i: i,
                            exit_ts: candles[i].ts,
                            exit_price: price,
                            exit_reason: d.reason.as_str(),
                            gross_bps,
                            gross_usd: ou * (price / ep - 1.0),
                            net_bps,
                            net_usd: ou * net_bps / 1e4,
                            cost_usd,
                            rt_bps,
                            hold_bars: i - ei,
                        });
                        units = 0.0;
                    }
                    None => panic!("c{i}: intent Some mà intent_type None — bất hợp lệ"),
                }
            } else {
                rejected.push((
                    i,
                    d.reason.as_str(),
                    pipeline_reason.clone().unwrap_or_default(),
                ));
            }
        } else {
            state = d.state;
        }

        // equity GROSS = cash(NET) + cum_cost + units × price — tái lập ĐÚNG đường vốn cũ
        // (cash_gross = cash_net + phí đã trừ) để đối chiếu; equity NET = cash + units × price.
        let equity_net = cash + units * price;
        let equity = equity_net + cum_cost;
        rows.push(CycleRow {
            i,
            ts: candles[i].ts,
            price,
            reason: d.reason.as_str(),
            intent: d.intent_type.map(|t| t.as_str()),
            regime: d.regime.as_str(),
            atr_pct: f.atr_pct,
            spacing: d.planned_spacing_bps,
            buy_level: d.buy_level,
            required: d.required_target_bps,
            order_usd: d.order_usd,
            pipeline_ok,
            pipeline_reason,
            position: state.position.position.as_str(),
            equity,
            equity_net,
            trend_blocked,
        });
    }

    // Max drawdown trên HAI đường vốn: GROSS equity(t) = cash_gross + units × close(t) (đường cũ,
    // giữ để đối chiếu) và NET equity_net(t) = gross − phí §61 đã trừ tại fill (đường CHÍNH).
    let mut peak_eq = capital;
    let mut max_dd_bps = 0.0f64;
    let mut max_dd_usd = 0.0f64;
    for r in &rows {
        if r.equity > peak_eq {
            peak_eq = r.equity;
        }
        let dd_usd = peak_eq - r.equity;
        if peak_eq > 0.0 {
            let dd_bps = dd_usd / peak_eq * 1e4;
            if dd_bps > max_dd_bps {
                max_dd_bps = dd_bps;
                max_dd_usd = dd_usd;
            }
        }
    }
    let mut peak_net = capital;
    let mut max_dd_net_bps = 0.0f64;
    let mut max_dd_net_usd = 0.0f64;
    for r in &rows {
        if r.equity_net > peak_net {
            peak_net = r.equity_net;
        }
        let dd_usd = peak_net - r.equity_net;
        if peak_net > 0.0 {
            let dd_bps = dd_usd / peak_net * 1e4;
            if dd_bps > max_dd_net_bps {
                max_dd_net_bps = dd_bps;
                max_dd_net_usd = dd_usd;
            }
        }
    }

    // ĐỐI CHIẾU sổ ↔ lệnh: Σ phí lệnh đã đóng + phí ENTRY vị thế đang mở ≡ tổng đã trừ tại fill.
    // Lệch ⇒ tách phí/sổ bị sửa lệch nhau — PANIC ngay tại đây (chặn trước khi ghi báo cáo).
    let closed_cost_usd: f64 = trades.iter().map(|t| t.cost_usd).sum();
    assert!(
        (cum_cost - closed_cost_usd - open_cost).abs() <= 1e-9,
        "{label}: sổ phí lệch với bảng lệnh: cum_cost {cum_cost} ≠ Σ cost lệnh đóng {closed_cost_usd} + phí entry vị thế mở {open_cost}"
    );

    let last_close = candles.last().map(|c| c.close).unwrap_or(0.0);
    let final_equity_net = cash + units * last_close;
    let final_equity = final_equity_net + cum_cost;
    // Σ orderUsd × net_bps / 10⁴ của lệnh đã đóng — tính TRƯỚC khi `trades` được move vào struct.
    let pnl_net_closed_usd: f64 = trades.iter().map(|t| t.net_usd).sum();

    ScenarioResult {
        label: label.to_string(),
        short: short.to_string(),
        capital,
        cap_usd,
        notional_req,
        required_bps,
        round_trip_bps,
        rows,
        trades,
        rejected,
        entry_is,
        reason_counts,
        max_dd_bps,
        max_dd_usd,
        final_equity,
        cost_mult,
        final_equity_net,
        cost_usd_total: cum_cost,
        pnl_net_usd_total: final_equity_net - capital,
        pnl_net_closed_usd,
        max_dd_net_bps,
        max_dd_net_usd,
    }
}

// ───────────────────────────── ĐỊNH DẠNG SỐ / THỜI GIAN ─────────────────────────────────────────
fn f2(v: f64) -> String {
    format!("{v:.2}")
}
fn f4(v: f64) -> String {
    format!("{v:.4}")
}
fn iso_utc(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mth = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mth <= 2 { y + 1 } else { y };
    format!("{y:04}-{mth:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn reason_hist(rows: &[CycleRow], from: usize, to: usize) -> BTreeMap<&'static str, usize> {
    let mut m = BTreeMap::new();
    for r in rows.iter().skip(from).take(to + 1 - from) {
        *m.entry(r.reason).or_insert(0) += 1;
    }
    m
}

fn hist_line(m: &BTreeMap<&'static str, usize>) -> String {
    m.iter()
        .map(|(k, n)| format!("{k} × {n}"))
        .collect::<Vec<_>>()
        .join(" · ")
}

// ───────────── SWEEP: SPLIT TRAIN/TEST + HÀNG CSV (BRIEF_SWEEP_PARAMS.md §1.2/§1.3/§1.5) ─────────────
/// Cột CSV theo brief §1.2 (20 cột ĐÚNG THỨ TỰ) + cột regime theo §1.5 (5 regime × ENTRY + PnL ròng
/// USD) — regime điêm ở CUỐI để không lệch thứ tự cột bắt buộc.
const SWEEP_CSV_HEADER: &str = "label,params,split,capital_usd,entries,exits,wins,losses,win_rate,pnl_gross_bps_per_trade,pnl_net_bps_per_trade,final_equity_net_usd,final_equity_gross_usd,pnl_net_usd_total,max_dd_net_usd,max_dd_net_bps,gate_counts,candles_used,fixture_sha256,ts_iso,entries_trend_up,pnl_net_trend_up_usd,entries_trend_down,pnl_net_trend_down_usd,entries_sideways,pnl_net_sideways_usd,entries_volatile,pnl_net_volatile_usd,entries_quiet,pnl_net_quiet_usd,cost_profile,quote_fee,quote_impact_bps,exit_margin_bps,gas_price_wei,quote_gas_units,trend_filter,entries_blocked_trend";

/// Chỉ số cột metadata hồ sơ (đuôi bảng — đuôi thêm SAU cột regime nên không xê dịch 16 cột
/// metrics của phép kiểm "CÓ RĂNG", vốn dùng cells[2..=17]).
const CSV_COL_COST_PROFILE: usize = 30;
const CSV_COL_TREND_FILTER: usize = 36;

/// Số cột metrics dùng cho phép kiểm "CÓ RĂNG" (cột 2..=17 = split..candles_used, bỏ label/params/sha/ts).
/// Trả chuỗi để so 2 bộ có số GIỐNG nhau hay không — label/params/sha/ts bị loại trừ.
fn metric_sig(cells: &[&str]) -> String {
    cells[2..=17].join(";")
}

/// Một split (train/test) của MỘT bộ tham số — metrics để ghi CSV.
struct SplitMetrics {
    entries: usize,
    exits: usize,
    wins: usize,
    losses: usize,
    win_rate: f64,
    avg_gross_bps: f64,
    avg_net_bps: f64,
    final_equity_net: f64,
    final_equity_gross: f64,
    pnl_net_total: f64,
    max_dd_net_usd: f64,
    max_dd_net_bps: f64,
    gate_counts: BTreeMap<&'static str, usize>,
    cycles: usize,
    regime_entries: BTreeMap<&'static str, usize>,
    regime_pnl: BTreeMap<&'static str, f64>,
    /// Số intent ENTRY bị proxy bộ lọc xu hướng chặn trong split này (0 khi `trend_filter=off`).
    entries_blocked_trend: usize,
}

/// Metrics của MỘT split `[from, to]` (chu kỳ, INCLUSIVE) từ kết quả chạy FULL chuỗi.
/// - Lệnh gán cho split theo CHU KỲ VÀO (`entry_i ∈ [from, to]`); lệnh vào trước ranh giới/ra sau
///   tính vào split CŨ — đường vốn `equity_net` liên tục nên PnL không mất, không đếm đúp.
/// - `capital_start` = vốn ĐẦU split (train = vốn kịch bản; test = vốn cuối NET của train).
/// - Không có lệnh đóng ⇒ các trung bình = 0.0 (đọc kèm cột entries/exits).
fn split_metrics(s: &ScenarioResult, from: usize, to: usize, capital_start: f64) -> SplitMetrics {
    assert!(
        from <= to && to < s.rows.len(),
        "split [{from},{to}] lệch phạm vi {} chu kỳ",
        s.rows.len()
    );
    let mut entries = 0usize;
    for &ei in &s.entry_is {
        if ei >= from && ei <= to {
            entries += 1;
        }
    }
    let seg_trades: Vec<&Trade> = s
        .trades
        .iter()
        .filter(|t| t.entry_i >= from && t.entry_i <= to)
        .collect();
    let n = seg_trades.len();
    let wins = seg_trades.iter().filter(|t| t.gross_bps > 0.0).count();
    let avg_gross_bps = if n > 0 {
        seg_trades.iter().map(|t| t.gross_bps).sum::<f64>() / n as f64
    } else {
        0.0
    };
    let avg_net_bps = if n > 0 {
        seg_trades.iter().map(|t| t.net_bps).sum::<f64>() / n as f64
    } else {
        0.0
    };
    let final_equity_net = s.rows[to].equity_net;
    let final_equity_gross = s.rows[to].equity;
    let mut peak = capital_start;
    let mut max_dd_net_usd = 0.0f64;
    let mut max_dd_net_bps = 0.0f64;
    for r in s.rows.iter().take(to + 1).skip(from) {
        if r.equity_net > peak {
            peak = r.equity_net;
        }
        let dd = peak - r.equity_net;
        if peak > 0.0 {
            let dd_bps = dd / peak * 1e4;
            if dd_bps > max_dd_net_bps {
                max_dd_net_bps = dd_bps;
                max_dd_net_usd = dd;
            }
        }
    }
    let mut regime_entries: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut regime_pnl: BTreeMap<&'static str, f64> = BTreeMap::new();
    for &ei in &s.entry_is {
        if ei >= from && ei <= to {
            *regime_entries.entry(s.rows[ei].regime).or_insert(0) += 1;
        }
    }
    for t in &seg_trades {
        *regime_pnl.entry(s.rows[t.entry_i].regime).or_insert(0.0) += t.net_usd;
    }
    SplitMetrics {
        entries,
        exits: n,
        wins,
        losses: n - wins,
        win_rate: if n > 0 {
            wins as f64 / n as f64 * 100.0
        } else {
            0.0
        },
        avg_gross_bps,
        avg_net_bps,
        final_equity_net,
        final_equity_gross,
        pnl_net_total: final_equity_net - capital_start,
        max_dd_net_usd,
        max_dd_net_bps,
        gate_counts: reason_hist(&s.rows, from, to),
        cycles: to + 1 - from,
        regime_entries,
        regime_pnl,
        entries_blocked_trend: s.rows[from..=to].iter().filter(|r| r.trend_blocked).count(),
    }
}

/// Ô CSV: giá trị của harness không chứa phẩy (join bên trong ô dùng "; ") — bọc quote phòng hờ.
fn csv_cell(s: &str) -> String {
    if s.contains(',') || s.contains('"') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Một dòng CSV cho MỘT split (38 cột theo `SWEEP_CSV_HEADER` — 30 cột cũ + 8 cột hồ sơ chi phí /
/// bộ lọc xu hướng, BRIEF_SWEEP_REALCOST.md §0/§2). `cost_cells` = 8 ô đuôi ĐÃ TẠO (nhãn hồ sơ +
/// 5 input chi phí HIỆU LỰC + nhãn trend filter + số ENTRY bị chặn của split).
#[allow(clippy::too_many_arguments)]
fn sweep_row_cells(
    label: &str,
    params: &str,
    split: &str,
    m: &SplitMetrics,
    capital: f64,
    fixture_sha: &str,
    ts_iso: &str,
    cost_cells: &[String; 8],
) -> Vec<String> {
    let gc = m
        .gate_counts
        .iter()
        .map(|(k, n)| format!("{k} × {n}"))
        .collect::<Vec<_>>()
        .join("; ");
    let reg = |name: &str| -> (String, String) {
        (
            m.regime_entries.get(name).copied().unwrap_or(0).to_string(),
            f4(m.regime_pnl.get(name).copied().unwrap_or(0.0)),
        )
    };
    let (eu, pu) = reg("trend_up");
    let (ed, pd) = reg("trend_down");
    let (es, ps) = reg("sideways");
    let (ev, pv) = reg("volatile");
    let (eq, pq) = reg("quiet");
    let mut cells = vec![
        csv_cell(label),
        csv_cell(params),
        split.to_string(),
        f2(capital),
        m.entries.to_string(),
        m.exits.to_string(),
        m.wins.to_string(),
        m.losses.to_string(),
        format!("{:.1}", m.win_rate),
        f2(m.avg_gross_bps),
        f2(m.avg_net_bps),
        f4(m.final_equity_net),
        f4(m.final_equity_gross),
        f4(m.pnl_net_total),
        f4(m.max_dd_net_usd),
        f2(m.max_dd_net_bps),
        csv_cell(&gc),
        m.cycles.to_string(),
        fixture_sha.to_string(),
        ts_iso.to_string(),
        eu,
        pu,
        ed,
        pd,
        es,
        ps,
        ev,
        pv,
        eq,
        pq,
    ];
    // 8 cột đuôi: hồ sơ chi phí + 5 input HIỆU LỰC + trend filter + số ENTRY bị chặn (§0/§2).
    cells.extend(cost_cells.iter().cloned());
    cells
}

/// APPEND các dòng vào CSV (header chỉ ghi khi file mới/trống) — đứt giữa chừng không mất phần đã ghi
/// (luật cứng của chủ dự án: CSV append, một tiến trình nặng một lúc).
fn append_sweep_csv(path: &str, rows: &[Vec<String>]) {
    use std::io::Write;
    let ncols = SWEEP_CSV_HEADER.split(',').count();
    for r in rows {
        assert_eq!(r.len(), ncols, "dòng CSV sai số cột: {r:?} (mong {ncols})");
        assert!(
            r.iter().all(|c| !c.contains(',') && !c.contains('"')),
            "ô CSV chứa phẩy/quote — join bên trong ô phải dùng ';': {r:?}"
        );
    }
    let need_header = !std::path::Path::new(path).is_file()
        || std::fs::metadata(path)
            .map(|m| m.len() == 0)
            .unwrap_or(true);
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap_or_else(|e| panic!("mở CSV {path} để append: {e}"));
    if need_header {
        writeln!(f, "{SWEEP_CSV_HEADER}").unwrap_or_else(|e| panic!("ghi header CSV: {e}"));
    }
    for r in rows {
        writeln!(f, "{}", r.join(",")).unwrap_or_else(|e| panic!("ghi dòng CSV: {e}"));
    }
    f.flush().unwrap_or_else(|e| panic!("flush CSV: {e}"));
}

/// Các bộ ĐÃ CÓ trong CSV (label → "params|cost_profile|trend_filter", cùng fixture sha) — để
/// lượt ngắt giữa chừng chạy lại KHÔNG ghi trùng (resume). Hồ sơ chi phí + trend filter nằm trong
/// khóa vì CÙNG nhãn/bộ có thể chạy lại với hồ sơ KHÁC (BRIEF_SWEEP_REALCOST.md §0) — không được
/// bỏ qua nhầm. File CSV 30 cột (định dạng cũ, trước đợt realcost) không khớp số cột ⇒ bị bỏ qua.
fn sweep_labels_in_csv(path: &str, fixture_sha: &str) -> BTreeMap<String, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(_) => return BTreeMap::new(),
    };
    let mut out = BTreeMap::new();
    for line in text.lines().skip(1) {
        if line.trim().is_empty() {
            continue;
        }
        let cells: Vec<&str> = line.split(',').collect();
        if cells.len() < SWEEP_CSV_HEADER.split(',').count() {
            continue;
        }
        if cells[18] != fixture_sha {
            continue; // fixture khác ⇒ không tính là đã chạy bộ này
        }
        let key = format!(
            "{}|{}|{}",
            cells[1], cells[CSV_COL_COST_PROFILE], cells[CSV_COL_TREND_FILTER]
        );
        out.entry(cells[0].to_string())
            .or_insert_with(|| key);
    }
    out
}

/// Chữ ký metrics (16 cột × 2 split) của MỘT label từ CSV — dùng cho phép kiểm "CÓ RĂNG" khi
/// lượt resume bỏ qua bộ đã có. Chỉ lấy dòng CÙNG hồ sơ chi phí + trend filter.
fn sweep_metric_sig_from_csv(
    path: &str,
    label: &str,
    fixture_sha: &str,
    cost_profile: &str,
    trend_filter: &str,
) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut sigs: Vec<String> = Vec::new();
    for line in text.lines().skip(1) {
        if line.trim().is_empty() {
            continue;
        }
        let cells: Vec<&str> = line.split(',').collect();
        if cells.len() < SWEEP_CSV_HEADER.split(',').count()
            || cells[0] != label
            || cells[18] != fixture_sha
            || cells[CSV_COL_COST_PROFILE] != cost_profile
            || cells[CSV_COL_TREND_FILTER] != trend_filter
        {
            continue;
        }
        sigs.push(metric_sig(&cells));
    }
    if sigs.is_empty() {
        None
    } else {
        Some(sigs.join("|"))
    }
}

/// Một bộ tham số của lượt quét (một entry trong file JSON của `ARGX_BT_SWEEP`).
struct SweepSet {
    label: String,
    overrides: Overrides,
    capital: f64,
}

/// Parse file quét: mảng JSON `[{"label":"S400","STOP_MAX_BPS":"400"}, …]`; mỗi bộ có thể kèm
/// `capital` (số HOẶC chuỗi — mặc định 25 theo brief §1.2 "chỉ ở kịch bản vốn $25 trừ khi file ghi khác").
fn parse_sweep_file(path: &str) -> Vec<SweepSet> {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("không đọc được ARGX_BT_SWEEP {path}: {e}"));
    let arr: Vec<serde_json::Value> = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("ARGX_BT_SWEEP {path} không phải mảng JSON: {e}"));
    assert!(!arr.is_empty(), "ARGX_BT_SWEEP {path}: mảng rỗng");
    let mut out: Vec<SweepSet> = Vec::new();
    for (idx, item) in arr.iter().enumerate() {
        let obj = item
            .as_object()
            .unwrap_or_else(|| panic!("bộ #{idx} trong {path} không phải object"));
        let label = obj
            .get("label")
            .and_then(|v| v.as_str())
            .unwrap_or_else(|| panic!("bộ #{idx} trong {path} thiếu 'label'"))
            .to_string();
        let mut overrides: Overrides = Vec::new();
        let mut capital = 25.0;
        for (k, v) in obj {
            match k.as_str() {
                "label" => {}
                "capital" => {
                    let c = v
                        .as_str()
                        .and_then(|s| s.trim().parse::<f64>().ok())
                        .or_else(|| v.as_f64())
                        .unwrap_or_else(|| panic!("bộ '{label}': capital '{v}' không parse được"));
                    assert!(
                        c.is_finite() && c > 0.0,
                        "bộ '{label}': capital phải > 0, thấy {c}"
                    );
                    capital = c;
                }
                _ => {
                    let val = v.as_str().unwrap_or_else(|| {
                        panic!(
                            "bộ '{label}': giá trị của '{k}' phải là CHUỖI (giữ đúng dạng `.env`)"
                        )
                    });
                    overrides.push((k.clone(), val.to_string()));
                }
            }
        }
        out.push(SweepSet {
            label,
            overrides,
            capital,
        });
    }
    let mut seen = std::collections::HashSet::new();
    for s in &out {
        assert!(
            seen.insert(s.label.clone()),
            "label '{}' TRÙNG trong file quét — không biết dòng CSV nào của bộ nào",
            s.label
        );
    }
    out
}

// ───────────────────────────── DỰNG BÁO CÁO MARKDOWN ────────────────────────────────────────────
fn dip_caught_in(s: &ScenarioResult, dip: &Dip) -> Option<usize> {
    s.entry_is
        .iter()
        .find(|&&e| e >= dip.peak_i && e <= dip.end_i)
        .copied()
}

fn entry_table(s: &ScenarioResult) -> String {
    if s.entry_is.is_empty() {
        return "_Không có lệnh ENTRY nào trong toàn kỳ._\n".to_string();
    }
    let mut out = String::from(
        "| # | Chu kỳ (i) | Thời điểm (UTC) | Giá vào | Loại | Lý do §108 | orderUsd | BUY LEVEL | spacing bps | required bps | Regime | pipeline |\n\
         |---|---|---|---|---|---|---|---|---|---|---|---|\n",
    );
    for (n, &ei) in s.entry_is.iter().enumerate() {
        let r = &s.rows[ei];
        let pipe_cell = match (r.pipeline_ok, r.pipeline_reason.as_deref()) {
            (Some(true), _) => "true".to_string(),
            (Some(false), Some(c)) => format!("false · {c}"),
            (Some(false), None) => "false".to_string(),
            (None, _) => "-".to_string(),
        };
        out.push_str(&format!(
            "| {} | c{} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            n + 1,
            r.i,
            iso_utc(r.ts),
            f2(r.price),
            r.intent.unwrap_or("?"),
            r.reason,
            f2(r.order_usd),
            f2(r.buy_level),
            f2(r.spacing),
            f2(r.required),
            r.regime,
            pipe_cell,
        ));
    }
    out
}

fn exit_table(s: &ScenarioResult) -> String {
    if s.trades.is_empty() {
        return "_Không có lệnh THOÁT nào (không có vị thế nào được mở)._\n".to_string();
    }
    let mut out = String::from(
        "| # | Vào tại c | Thời điểm vào (UTC) | Giá vào | orderUsd | Thoát tại c | Thời điểm thoát (UTC) | Giá thoát | Lý do thoát §108 | Giữ (nến) | PnL gộp bps | PnL gộp USD | PnL ròng bps | PnL ròng USD |\n\
         |---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n",
    );
    for (n, t) in s.trades.iter().enumerate() {
        out.push_str(&format!(
            "| {} | c{} | {} | {} | {} | c{} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            n + 1,
            t.entry_i,
            iso_utc(t.entry_ts),
            f2(t.entry_price),
            f2(t.order_usd),
            t.exit_i,
            iso_utc(t.exit_ts),
            f2(t.exit_price),
            t.exit_reason,
            t.hold_bars,
            f2(t.gross_bps),
            f4(t.gross_usd),
            f2(t.net_bps),
            f4(t.net_usd),
        ));
    }
    out
}

fn scenario_summary_row(s: &ScenarioResult) -> String {
    let mut wins = 0usize;
    let mut total_gross_usd = 0.0f64;
    let mut sum_gross_bps = 0.0f64;
    let mut sum_net_bps = 0.0f64;
    for t in &s.trades {
        if t.gross_bps > 0.0 {
            wins += 1;
        }
        total_gross_usd += t.gross_usd;
        sum_gross_bps += t.gross_bps;
        sum_net_bps += t.net_bps;
    }
    let n = s.trades.len();
    let losses = n - wins;
    let avg_gross_bps = if n > 0 { sum_gross_bps / n as f64 } else { 0.0 };
    let avg_net_bps = if n > 0 { sum_net_bps / n as f64 } else { 0.0 };
    let win_rate = if n > 0 {
        format!("{:.1}%", wins as f64 / n as f64 * 100.0)
    } else {
        "—".to_string()
    };
    let net_pct = (s.final_equity_net / s.capital - 1.0) * 100.0;
    format!(
        "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
        s.label,
        f2(s.capital),
        f2(s.notional_req),
        f2(s.required_bps),
        s.entry_is.len(),
        n,
        wins,
        losses,
        win_rate,
        f4(total_gross_usd),
        f2(avg_gross_bps),
        f2(avg_net_bps),
        f4(s.pnl_net_usd_total),
        f2(net_pct),
        f4(s.final_equity_net),
        f4(s.final_equity),
        f2(s.max_dd_net_bps),
        f4(s.max_dd_net_usd),
        f2(s.max_dd_bps),
    )
}

#[allow(clippy::too_many_arguments)]
fn build_report(
    env: &BtEnv,
    candles: &[Candle],
    scenarios: &[ScenarioResult],
    dips: &[Dip],
    meta: &serde_json::Value,
    tf: &str,
    fpath: &str,
    fixture_sha: &str,
) -> String {
    let primary = &scenarios[0];
    let cost_mult = primary.cost_mult;
    // Kịch bản TRẦN .env (đối chiếu required tại cỡ lệnh trần) — tìm theo vốn, không ghim vị trí.
    let tran = scenarios
        .iter()
        .find(|s| (s.capital - env.live_notional_cap_usd).abs() < 1e-9)
        .unwrap_or(&scenarios[0]);
    let mut md = String::new();

    // Thanh `bar=` từ endpoint của meta ("... bar=1Dutc (nến ngày theo UTC), ..." → "1Dutc").
    let ep_full = meta["meta"]["endpoint"].as_str().unwrap_or("CẦN XÁC MINH");
    let bar = ep_full
        .split("bar=")
        .nth(1)
        .and_then(|s| s.split_whitespace().next())
        .map(|s| s.trim_end_matches(',').to_string())
        .unwrap_or_else(|| "?".to_string());

    md.push_str(&format!(
        "# BACKTEST REPORT — ARG-X trên 1 năm nến {tf} (OKX {bar})\n\n"
    ));
    if cost_mult != 1.0 {
        md.push_str(&format!(
            "> ⚠️ **LƯỢT CHẨN ĐOÁN — CHI PHÍ ×{cost_mult}** (`ARGX_BT_COST_MULT`): mọi cột NET (PnL ròng, vốn cuối NET, MaxDD NET, Σ phí) của lượt này trừ phí §61 ×{cost_mult} TẠI FILL — **KHÔNG phải số chuẩn** (số chuẩn = lượt ×1). Cổng engine (required/round_trip bps dùng để GATE) KHÔNG đổi — mult chỉ tác động lên sổ chi phí để chứng minh cột NET đổi theo chi phí.\n\n"
        ));
    }
    let pin_note = if expect_sha256().is_some() {
        " (khớp ghim `ARGX_BT_EXPECT_SHA256` của lượt chạy này)"
    } else if fpath == FIXTURE_1D_DEFAULT || fpath == FIXTURE_1D_V5_FALLBACK {
        " (khớp ghim đề bài BRIEF_BACKTEST_YEAR_1D.md §1)"
    } else {
        " (KHÔNG ghim cho lượt này — `ARGX_BT_EXPECT_SHA256` trống)"
    };
    md.push_str(&format!(
        "- **Dataset**: `{fpath}` — sha256 `{fixture_sha}`{pin_note}, source {} ETH-USDT `history-candles` **`bar={bar}`**, **timeframe {tf}**, {} nến ĐÃ ĐÓNG (closed_only), từ {} đến {} (UTC).\n",
        meta["meta"]["source"].as_str().unwrap_or("CẦN XÁC MINH"),
        candles.len(),
        iso_utc(candles.first().map(|c| c.ts).unwrap_or(0)),
        iso_utc(candles.last().map(|c| c.ts).unwrap_or(0)),
    ));
    let cc = &meta["meta"]["cross_check"];
    let warn_1d = if tf == "1D" {
        " Cảnh báo đề bài: OKX `bar=1D` (mở 00:00 UTC+8) sẽ lệch Kraken ~193 bps trung bình ⇒ fixture PHẢI là `1Dutc` (test ghim endpoint, lệch = đỏ)."
    } else {
        ""
    };
    md.push_str(&format!(
        "- **Đối chiếu 2 nguồn** (meta của fixture): {} `{}` — khớp {} bucket trên phần trùng nhau, lệch |close| trung bình {} bps · max {} bps ({}).{}\n",
        cc["source"].as_str().unwrap_or("CẦN XÁC MINH"),
        cc["endpoint"].as_str().unwrap_or("CẦN XÁC MINH"),
        cc["overlap_bars"].as_u64().map(|v| v.to_string()).unwrap_or_else(|| "CẦN XÁC MINH".into()),
        cc["close_dev_bps_mean"].as_f64().map(f2).unwrap_or_else(|| "CẦN XÁC MINH".into()),
        cc["close_dev_bps_max"].as_f64().map(f2).unwrap_or_else(|| "CẦN XÁC MINH".into()),
        cc["overlap_rule"].as_str().unwrap_or("khớp theo bucket thời gian"),
        warn_1d,
    ));
    md.push_str("- **Đường chạy**: mỗi chu kỳ đi ĐÚNG mã sẽ trade LIVE — `compute_features` + `classify_regime` → `cycle_runner::run_cycle` (regime gate §32-39 → lưới §28-30 → vốn §42-44 → cổng kinh tế §61 → trigger mức MUA §28) → `Pipeline` ở MODE=PAPER (cổng tiêm, **0 ký / 0 phát**, khẳng định `broadcasts == 0` tại mọi intent) → `apply_fill` khớp tại **giá CLOSE** của nến quyết định (cùng quy ước sổ ảo P9-5). KHÔNG mạng, KHÔNG ký, KHÔNG phát.\n");
    md.push_str(&format!(
        "- **Cấu hình hiện hành** (`argx/.env`, CHỈ ĐỌC, parse bằng `engine::config::parse_env`): MODE={} · KILL_SWITCH={} · MIN_ORDER_USD={} · MIN_VIABLE_CAPITAL_USD={} · LIVE_NOTIONAL_CAP_USD={} · MIN_NET_PROFIT_BPS={} · COST_SAFETY_MULT={} · EXIT_COST_MARGIN_BPS={} · GRID_ATR_MULT={} · MIN_SPACING_BPS={} · MAX_SPACING_BPS={} · RECENTER {}·{}ph · STOP {}·{}·{} bps · MAX_HOLD_HOURS={}h · TRAIL {} · RISK {}/{}/{}/{}/{}·{}h.\n",
        env.mode,
        env.kill_switch,
        f2(env.min_order_usd),
        f2(env.min_viable_usd),
        f2(env.live_notional_cap_usd),
        f2(env.min_net_profit_bps),
        f2(env.cost_safety_mult),
        f2(env.exit_cost_margin_bps),
        f2(env.grid.atr_mult),
        f2(env.grid.min_spacing_bps),
        f2(env.grid.max_spacing_bps),
        f2(env.grid.recenter_atr_mult),
        f2(env.grid.min_recenter_interval_min),
        f2(env.exit_cfg.stop_atr_mult),
        f2(env.exit_cfg.stop_min_bps),
        f2(env.exit_cfg.stop_max_bps),
        f2(env.exit_cfg.max_hold_hours),
        f2(env.exit_cfg.trail_atr_mult),
        f2(env.risk.daily_loss_limit_bps),
        f2(env.risk.drawdown_soft_bps),
        f2(env.risk.drawdown_hard_bps),
        f2(env.risk.drawdown_emergency_bps),
        env.risk.max_consecutive_losses,
        f2(env.risk.cooldown_hours),
    ));
    md.push_str("- **Chi phí tất định** (thay quote/gas thật vì dataset đóng băng — cùng họ tham số harness P9-5 đã so vi sai với oracle TS): ETH=2400 USD, gas 20 gwei, quote 96 318 units, pool fee 500 (5 bps), impact 1 bps, approval 46 000 units amortize theo SETUP_AMORTIZATION_TRADES; entry_quote_cost = 1 + 5/2 = 3.5 bps. Gas bps tuyến tính theo giá ETH → sai số vài bps trên `required_target_bps`, không đổi kết luận.\n");
    let n_decision = candles.len() - FIRST_TRADING_CYCLE;
    let span_days = (candles.last().map(|c| c.ts).unwrap_or(0) - candles[FIRST_TRADING_CYCLE].ts)
        as f64
        / 86_400_000.0;
    let span_note = if tf == "1D" {
        format!(
            "đề bài \"1 năm nến 1 ngày\" phải lấy 2,2 năm nến vì 400 nến đầu bị nuốt vào warm-up (≈ {:.1} năm có quyết định)",
            span_days / 365.0
        )
    } else {
        format!(
            "đề bài \"1 năm khung {tf}\" = {} nến ({:.0} ngày × 24) — 400 nến đầu bị nuốt vào warm-up (khớp `warmup_note` của fixture)",
            candles.len(),
            span_days
        )
    };
    md.push_str(&format!(
        "- **Warm-up**: chu kỳ 0–{} (< 400 nến đóng, §100/§5148) ⇒ HOLD `DATA_INSUFFICIENT` — quyết định ĐÚNG của engine, không phải lỗi backtest. Từ chu kỳ {} (nến thứ 400 — {} UTC) tới hết kỳ là **{} chu kỳ CÓ QUYẾT ĐỊNH** (≈ {:.0} ngày dữ liệu {tf}) — chỉ phần này mới đo được hành vi bot; {}.\n\n",
        MIN_HISTORY_BARS - 1,
        FIRST_TRADING_CYCLE,
        iso_utc(candles[FIRST_TRADING_CYCLE].ts),
        n_decision,
        span_days,
        span_note,
    ));

    // ── 1. Trả lời nhanh ──
    md.push_str("## 1. Trả lời nhanh\n\n");
    let any_entry: usize = scenarios.iter().map(|s| s.entry_is.len()).sum();
    if any_entry == 0 {
        md.push_str("**Không có ENTRY nào trong toàn kỳ ở cả 4 kịch bản vốn** — điểm vào đẹp CÓ THẬT trên biểu đồ nhưng bot KHÔNG bắt được, vì cổng engine chặn TRƯỚC khi tới trigger (chi tiết §4). Lãi/lỗ = 0 USD ở mọi kịch bản; win rate không xác định (không có lệnh).\n\n");
        for s in scenarios {
            let binding = if s.reason_counts.contains_key("CAPITAL_TOO_LOW") {
                "cổng VỐN `CAPITAL_TOO_LOW` (§42-44: vốn < MIN_ORDER_USD)"
            } else if s.reason_counts.contains_key("INSUFFICIENT_ECONOMIC_EDGE") {
                "cổng KINH TẾ `INSUFFICIENT_ECONOMIC_EDGE` (§61: spacing lưới < required_target_bps)"
            } else {
                "cổng khác (xem histogram §3.3)"
            };
            md.push_str(&format!(
                "- **{}**: 0 lệnh — chặn chính: {}.\n",
                s.label, binding
            ));
        }
        md.push('\n');
    } else {
        md.push_str("**Có ENTRY ở các kịch bản vốn đủ sàn**; kịch bản dưới sàn bị cổng vốn chặn TOÀN BỘ kỳ. Tóm tắt:\n\n");
        for s in scenarios {
            if s.entry_is.is_empty() {
                let binding = if s.reason_counts.contains_key("CAPITAL_TOO_LOW") {
                    "cổng VỐN `CAPITAL_TOO_LOW` (§42-44: vốn < MIN_ORDER_USD)"
                } else if s.reason_counts.contains_key("INSUFFICIENT_ECONOMIC_EDGE") {
                    "cổng KINH TẾ `INSUFFICIENT_ECONOMIC_EDGE` (§61: spacing lưới < required_target_bps)"
                } else {
                    "cổng khác (xem histogram §3.3)"
                };
                md.push_str(&format!(
                    "- **{}**: 0 lệnh — chặn chính: {}.\n",
                    s.label, binding
                ));
            } else {
                let wins = s.trades.iter().filter(|t| t.gross_bps > 0.0).count();
                let open_pos = s.entry_is.len() - s.trades.len();
                let net_pct = (s.final_equity_net / s.capital - 1.0) * 100.0;
                let gross_pct = (s.final_equity / s.capital - 1.0) * 100.0;
                md.push_str(&format!(
                    "- **{}**: {} ENTRY / {} EXIT ({} win / {} loss) — PnL gộp trung bình {} bps/lệnh · **PnL ròng trung bình {} bps/lệnh — TỔNG RÒNG {} USD ({}% so với vốn; gross: {} USD / {}%)** · MaxDD NET {} bps / {} USD (gross: {} bps / {} USD) · vốn cuối NET {} USD (gross: {} USD){}.\n",
                    s.label,
                    s.entry_is.len(),
                    s.trades.len(),
                    wins,
                    s.trades.len() - wins,
                    f2(s.trades.iter().map(|t| t.gross_bps).sum::<f64>() / s.trades.len() as f64),
                    f2(s.trades.iter().map(|t| t.net_bps).sum::<f64>() / s.trades.len() as f64),
                    f4(s.pnl_net_usd_total),
                    f2(net_pct),
                    f4(s.final_equity - s.capital),
                    f2(gross_pct),
                    f2(s.max_dd_net_bps),
                    f4(s.max_dd_net_usd),
                    f2(s.max_dd_bps),
                    f4(s.max_dd_usd),
                    f4(s.final_equity_net),
                    f4(s.final_equity),
                    if open_pos > 0 {
                        format!(
                            " · **{} vị thế VẪN MỞ cuối kỳ** (nến dữ liệu hết trước khi có tín hiệu thoát — vốn cuối là mark-to-market theo close cuối, trừ phí ENTRY đã trừ tại fill)",
                            open_pos
                        )
                    } else {
                        String::new()
                    },
                ));
            }
        }
        md.push('\n');
    }

    // ── 2. Tổng hợp theo kịch bản vốn ──
    md.push_str("## 2. Tổng hợp theo kịch bản vốn (MỌI số \"% so với vốn\" là NET — gross ghi rõ trong tên cột)\n\n");
    md.push_str("| Kịch bản | Vốn USD | Cỡ lệnh sẽ dùng | required bps | ENTRY | EXIT | Win | Loss | Win rate | PnL gộp USD (gross) | PnL gộp bps/lệnh | PnL ròng bps/lệnh | pnl_net_usd_total | % so vốn (NET) | final_equity_net_usd | final_equity_gross_usd | max_dd_net_bps | max_dd_net_usd | max_dd_gross_bps |\n");
    md.push_str("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n");
    for s in scenarios {
        md.push_str(&scenario_summary_row(s));
    }
    md.push_str("\nGhi chú: `Cỡ lệnh sẽ dùng` = min(max(min(vốn, trần), MIN_ORDER), trần) — với vốn dưới sàn, cổng vốn §42-44 chặn TRƯỚC cổng kinh tế nên mã lý do là `CAPITAL_TOO_LOW`; `required bps` khi đó là what-if tính tại sàn lệnh (cùng quy ước bảng chi phí của api: notional = MIN_ORDER_USD). `pnl_net_usd_total` = final_equity_net − vốn trên đường vốn NET (phí §61 trừ TẠI FILL, gồm cả vị thế đang mở theo close cuối); gross chỉ để đối chiếu.\n\n");
    if let Some(w) = scenarios.iter().find(|s| s.short.starts_with("WHAT-IF")) {
        md.push_str(&format!(
            "**Dòng WHAT-IF** (`{}`): chỉ truyền tham số trần lệnh **{} USD** vào HARNESS cho riêng dòng đó — `argx/.env` KHÔNG bị sửa (LIVE_NOTIONAL_CAP_USD hiện hành vẫn {}). Mục đích (đề bài mục 4): trả lời câu hỏi *\"nếu cho phép lệnh to hơn — vốn {} không bị kẹp ở trần {} — thì cổng kinh tế §61 mở/đóng thế nào\"* (required bps giảm theo cỡ lệnh vì chi phí vòng tính theo bps nhỏ dần khi notional lớn). Đây là WHAT-IF, KHÔNG phải config hiện hành.\n\n",
            w.short,
            f2(w.cap_usd),
            f2(env.live_notional_cap_usd),
            f2(w.capital),
            f2(env.live_notional_cap_usd),
        ));
    }
    // Trả lời thẳng câu "vốn 100 đô thì sao?" (đề bài mục 4): so kịch bản trần .env với kịch bản vốn
    // lớn hơn (nếu có) — điều gì ĐỔI / KHÔNG ĐỔI khi vốn tăng mà trần lệnh giữ nguyên.
    let big = scenarios
        .iter()
        .filter(|s| s.capital > env.live_notional_cap_usd + 1e-9 && !s.short.starts_with("WHAT-IF"))
        .max_by(|a, b| {
            a.capital
                .partial_cmp(&b.capital)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    if let (Some(big), true) = (big, (tran.capital - env.live_notional_cap_usd).abs() < 1e-9) {
        let wins = tran.trades.iter().filter(|t| t.gross_bps > 0.0).count();
        let wr = if tran.trades.is_empty() {
            "—".to_string()
        } else {
            format!("{:.1}%", wins as f64 / tran.trades.len() as f64 * 100.0)
        };
        let net_avg = if tran.trades.is_empty() {
            0.0
        } else {
            tran.trades.iter().map(|t| t.net_bps).sum::<f64>() / tran.trades.len() as f64
        };
        md.push_str(&format!(
            "**Trả lời thẳng — \"vốn {} đô thì sao?\"** ({} → {}, trần `.env` giữ {} USD):\n\n",
            f2(big.capital),
            tran.short,
            big.short,
            f2(env.live_notional_cap_usd),
        ));
        if (big.notional_req - tran.notional_req).abs() < 1e-9 {
            md.push_str(&format!(
                "- **KHÔNG ĐỔI** — `LIVE_NOTIONAL_CAP_USD={}` kẹp cỡ lệnh ở **{} USD** (`min(max(min(vốn, trần), MIN_ORDER), trần)`), nên lưới/BUY LEVEL, required (**{} bps**), số lệnh (**{} ENTRY / {} EXIT**, cùng NGÀY vào/ra), win rate (**{}**) và PnL ròng (**{} bps/lệnh**) đều GIỐNG HẾT {} — thêm vốn KHÔNG mua thêm lệnh, phần vốn dư chỉ nằm chờ (PnL gộp tổng vẫn {} USD).\n\n",
                f2(env.live_notional_cap_usd),
                f2(tran.notional_req),
                f2(tran.required_bps),
                tran.entry_is.len(),
                tran.trades.len(),
                wr,
                f2(net_avg),
                tran.short,
                f4(tran.trades.iter().map(|t| t.gross_usd).sum::<f64>()),
            ));
        } else {
            md.push_str(&format!(
                "- Cỡ lệnh ĐỔI ({} → {} USD) nên required cũng đổi: {} → {} bps — tăng vốn ở vùng DƯỚI sàn lệnh làm chi phí vòng theo bps giảm.\n\n",
                f2(tran.notional_req),
                f2(big.notional_req),
                f2(tran.required_bps),
                f2(big.required_bps),
            ));
        }
        md.push_str(&format!(
            "- **ĐỔI** — chỉ quy mô % trên nền vốn lớn: MaxDD NET {} bps → {} bps (gross: {} → {} bps; MaxDD NET USD {} → {} USD), vốn cuối NET {} → {} USD (gross: {} → {} USD).\n\n",
            f2(tran.max_dd_net_bps),
            f2(big.max_dd_net_bps),
            f2(tran.max_dd_bps),
            f2(big.max_dd_bps),
            f4(tran.max_dd_net_usd),
            f4(big.max_dd_net_usd),
            f4(tran.final_equity_net),
            f4(big.final_equity_net),
            f4(tran.final_equity),
            f4(big.final_equity),
        ));
        if let Some(w) = scenarios.iter().find(|s| s.short.starts_with("WHAT-IF")) {
            md.push_str(&format!(
                "- Muốn **lệnh to hơn** thì phải nâng TRẦN (không phải thêm vốn): dòng WHAT-IF trần {} USD cho required giảm {} → {} bps và mọi số PnL/MaxDD tính trên lệnh {} USD (xem dòng WHAT-IF ở bảng trên).\n\n",
                f2(w.cap_usd),
                f2(tran.required_bps),
                f2(w.required_bps),
                f2(w.notional_req),
            ));
        }
    }

    // ── 2b. PHÍ ĂN BAO NHIÊU ──
    md.push_str("## 2b. PHÍ ĂN BAO NHIÊU — gross vs round-trip vs net (mỗi lệnh)\n\n");
    md.push_str("Ba số CẠNH NHAU trên cùng một lệnh: **gross bps** (biên độ giá bot bắt được) − **round-trip bps** (chi phí §61: phí pool + impact + gas chiều vào/ra + khấu hao approval, tại notional của lệnh — `economics.rs`) = **net bps**. Net > 0 mới là bot THẮNG được phí.\n\n");
    md.push_str("| Kịch bản | Lệnh đã đóng | gross bps/lệnh | round-trip bps/lệnh | net bps/lệnh | Σ phí đã trừ USD (mọi fill) | Σ PnL ròng USD (lệnh đã đóng) | Kết luận |\n");
    md.push_str("|---|---|---|---|---|---|---|---|\n");
    for s in scenarios {
        let n = s.trades.len();
        let (g, r, nn, verdict) = if n > 0 {
            let ag = s.trades.iter().map(|t| t.gross_bps).sum::<f64>() / n as f64;
            let ar = s.trades.iter().map(|t| t.rt_bps).sum::<f64>() / n as f64;
            let an = s.trades.iter().map(|t| t.net_bps).sum::<f64>() / n as f64;
            let v = if an > 0.0 {
                "THẮNG phí (net > 0)".to_string()
            } else {
                "**THUA phí** (net ≤ 0)".to_string()
            };
            (f2(ag), f2(ar), f2(an), v)
        } else {
            (
                "—".to_string(),
                "—".to_string(),
                "—".to_string(),
                "— (không có lệnh)".to_string(),
            )
        };
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} |\n",
            s.short,
            n,
            g,
            r,
            nn,
            f4(s.cost_usd_total),
            f4(s.pnl_net_closed_usd),
            verdict,
        ));
    }
    md.push_str("\n`Σ phí đã trừ USD (mọi fill)` gồm cả phí ENTRY của vị thế VẪN MỞ cuối kỳ (phí EXIT của lệnh đó chưa phát sinh — 0 USD); chênh lệch gross−net của vốn cuối ĐÚNG bằng số này.\n");
    {
        // Đọc nhanh trên kịch bản TRẦN .env (tran) — trả lời thẳng "bot có thắng được phí không".
        let n = tran.trades.len();
        if n > 0 {
            let ag = tran.trades.iter().map(|t| t.gross_bps).sum::<f64>() / n as f64;
            let ar = tran.trades.iter().map(|t| t.rt_bps).sum::<f64>() / n as f64;
            let an = tran.trades.iter().map(|t| t.net_bps).sum::<f64>() / n as f64;
            let verb = if an > 0.0 { "THẮNG" } else { "THUA" };
            let net_pct = (tran.final_equity_net / tran.capital - 1.0) * 100.0;
            md.push_str(&format!(
                "- **Đọc nhanh ({})**: gross {} bps/lệnh vs round-trip {} bps/lệnh ⇒ net {} bps/lệnh — bot **{} phí** trung bình {} bps/lệnh; trên {} lệnh đã đóng Σ PnL ròng {} USD; vốn cuối NET {} USD ({}% so với vốn; gross {} USD) — chênh gross−net {} USD ĐÚNG bằng Σ phí đã trừ tại fill.\n\n",
                tran.short,
                f2(ag),
                f2(ar),
                f2(an),
                verb,
                f2(an.abs()),
                n,
                f4(tran.pnl_net_closed_usd),
                f4(tran.final_equity_net),
                f2(net_pct),
                f4(tran.final_equity),
                f4(tran.final_equity - tran.final_equity_net),
            ));
        } else {
            md.push_str(&format!(
                "- **Đọc nhanh ({})**: không có lệnh nào đã đóng — 0 USD phí phát sinh (chi phí chỉ là NGƯỠNG GATE §61, chưa từng bị trừ).\n\n",
                tran.short,
            ));
        }
    }

    // ── 3. Kịch bản chính ──
    md.push_str(&format!("## 3. Kịch bản chính — {}\n\n", primary.label));
    md.push_str("### 3.1 Mọi ENTRY\n\n");
    md.push_str(&entry_table(primary));
    md.push_str("\n### 3.2 Mọi EXIT\n\n");
    md.push_str(&exit_table(primary));
    md.push_str(&format!(
        "\n### 3.3 Histogram lý do §108 toàn kỳ ({} chu kỳ)\n\n",
        primary.rows.len()
    ));
    md.push_str(&format!(
        "```\n{}\n```\n\n",
        hist_line(&primary.reason_counts)
    ));
    if !primary.rejected.is_empty() {
        md.push_str("### 3.4 Intent bị pipeline từ chối\n\n");
        for (i, r, p) in &primary.rejected {
            md.push_str(&format!("- c{i}: runner={} · pipeline={}\n", r, p));
        }
        md.push('\n');
    }

    // Đề bài: giá vào + PnL TỪNG lệnh — kịch bản chính V0.25 không có lệnh (cổng vốn) nên bảng
    // lệnh thật của các kịch bản còn lại in ở đây (kèm intent bị từ chối, nếu có).
    for s in scenarios.iter().skip(1) {
        if s.entry_is.is_empty() && s.trades.is_empty() && s.rejected.is_empty() {
            continue;
        }
        md.push_str(&format!(
            "### 3.5 {} — required {} bps (đối chiếu cổng kinh tế §61)\n\n",
            s.label,
            f2(s.required_bps)
        ));
        md.push_str("Mọi ENTRY:\n\n");
        md.push_str(&entry_table(s));
        md.push_str("\nMọi EXIT:\n\n");
        md.push_str(&exit_table(s));
        if !s.rejected.is_empty() {
            md.push_str("\nIntent bị pipeline từ chối:\n\n");
            for (i, r, p) in &s.rejected {
                md.push_str(&format!("- c{i}: runner={} · pipeline={}\n", r, p));
            }
        }
        md.push('\n');
    }

    // ── 4. Top 5 dip ──
    md.push_str("## 4. ĐIỂM VÀO ĐẸP — Top 5 đoạn giá rơi sâu nhất (theo close)\n\n");
    md.push_str("_Chia chuỗi giá thành các \"chân dip\" (đoạn giá dưới đỉnh, kết thúc khi close lập đỉnh mới); xếp theo độ sâu peak→bottom. Dip nằm trong warm-up (chu kỳ 0–398) không thể trade theo thiết kế._\n\n");
    let shorts = scenarios
        .iter()
        .map(|s| s.short.as_str())
        .collect::<Vec<_>>()
        .join(" / ");
    md.push_str(&format!(
        "| # | Đỉnh | Đáy | Độ sâu | Thời lượng (nến) | Bot bắt? ({shorts}) |\n",
    ));
    md.push_str("|---|---|---|---|---|---|\n");
    for (n, d) in dips.iter().take(5).enumerate() {
        let caught: Vec<String> = scenarios
            .iter()
            .map(|s| {
                if dip_caught_in(s, d).is_some() {
                    "✅".to_string()
                } else {
                    "❌".to_string()
                }
            })
            .collect();
        md.push_str(&format!(
            "| {} | c{} @ {} | c{} @ {} | {} bps | {} | {} |\n",
            n + 1,
            d.peak_i,
            f2(d.peak_p),
            d.bottom_i,
            f2(d.bottom_p),
            f2(d.depth_bps),
            d.end_i - d.peak_i + 1,
            caught.join(" / "),
        ));
    }
    md.push('\n');
    for (n, d) in dips.iter().take(5).enumerate() {
        md.push_str(&format!(
            "### Dip {} — đỉnh c{} @ {} → đáy c{} @ {} (rơi {} bps)\n\n",
            n + 1,
            d.peak_i,
            f2(d.peak_p),
            d.bottom_i,
            f2(d.bottom_p),
            f2(d.depth_bps),
        ));
        if d.bottom_i < FIRST_TRADING_CYCLE {
            md.push_str(&format!(
                "- Đáy nằm trong giai đoạn khởi động (c{} < {} nến đóng) ⇒ engine ở trạng thái `DATA_INSUFFICIENT` — KHÔNG giao dịch theo thiết kế (§100).\n\n",
                d.bottom_i, MIN_HISTORY_BARS,
            ));
            continue;
        }
        // Trigger đã từng chạm trong đoạn dip? (khoảng cách gần nhất giữa giá và BUY LEVEL cả đoạn —
        // spacing/BUY LEVEL không phụ thuộc vốn nên dùng rows của kịch bản bất kỳ)
        let mut min_gap_bps: Option<f64> = None;
        for r in primary.rows.iter().take(d.end_i + 1).skip(d.peak_i) {
            if r.buy_level > 0.0 {
                let gap = (r.price / r.buy_level - 1.0) * 1e4;
                min_gap_bps = Some(match min_gap_bps {
                    Some(m) if m < gap => m,
                    _ => gap,
                });
            }
        }
        for s in scenarios {
            let row = &s.rows[d.bottom_i];
            if dip_caught_in(s, d).is_some() {
                md.push_str(&format!(
                    "- **{}**: ĐÃ BẮT (entry trong đoạn dip).\n",
                    s.label
                ));
            } else {
                let hist = reason_hist(&s.rows, d.peak_i, d.end_i);
                let buy_note = match min_gap_bps {
                    Some(g) if g <= 0.0 => format!(
                        "BUY LEVEL tại đáy {} — giá {} (giá ĐÃ TỪNG chạm DƯỚI mức MUA trong đoạn — gần nhất lệch {} bps ⇒ grid CÓ nằm đúng chỗ, chặn nằm ở cổng TRƯỚC trigger)",
                        f2(row.buy_level),
                        f2(row.price),
                        f2(g),
                    ),
                    Some(g) => format!(
                        "BUY LEVEL tại đáy {} — giá {} (giá KHÔNG BAO GIỜ chạm mức MUA trong đoạn — gần nhất còn TRÊN {} bps ⇒ grid cũ/tâm lệch, không có mức mua đúng chỗ)",
                        f2(row.buy_level),
                        f2(row.price),
                        f2(g),
                    ),
                    None => "BUY LEVEL chưa dựng được trong đoạn (0)".to_string(),
                };
                md.push_str(&format!(
                    "- **{}**: LỠ. Tại đáy: reason `{}` · regime `{}` · vị thế `{}` · spacing {} bps vs required {} bps · {} · lý do cả đoạn dip: {}.\n",
                    s.label,
                    row.reason,
                    row.regime,
                    row.position,
                    f2(row.spacing),
                    f2(row.required),
                    buy_note,
                    hist_line(&hist),
                ));
            }
        }
        md.push('\n');
    }

    // ── 5. Biên độ thật vs required ──
    md.push_str("## 5. Biên độ thật của thị trường trong kỳ vs required_target_bps\n\n");
    let mut spacings: Vec<f64> = primary
        .rows
        .iter()
        .filter(|r| r.spacing > 0.0)
        .map(|r| r.spacing)
        .collect();
    spacings.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let at_min = spacings
        .iter()
        .filter(|&&x| (x - env.grid.min_spacing_bps).abs() < 1e-9)
        .count();
    let below_buy = primary
        .rows
        .iter()
        .skip(FIRST_TRADING_CYCLE)
        .filter(|r| r.buy_level > 0.0 && r.price <= r.buy_level)
        .count();
    let mut touch_episodes = 0usize;
    let mut was_below = false;
    for r in primary.rows.iter().skip(FIRST_TRADING_CYCLE) {
        let below = r.buy_level > 0.0 && r.price <= r.buy_level;
        if below && !was_below {
            touch_episodes += 1;
        }
        was_below = below;
    }
    let mut atrs: Vec<f64> = primary
        .rows
        .iter()
        .skip(FIRST_TRADING_CYCLE)
        .map(|r| r.atr_pct)
        .collect();
    atrs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    md.push_str(&format!(
        "- **Spacing lưới thực tế** (ATR% × {} kẹp [{}, {}] bps): p50 = {} bps · p90 = {} bps · max = {} bps · {} / {} chu kỳ có lưới dừng ở SÀN {} bps (ATR {tf} là biên độ nến chu kỳ {tf} — tỷ lệ này cho biết lưới có bị kẹp ở sàn hay không).\n",
        f2(env.grid.atr_mult),
        f2(env.grid.min_spacing_bps),
        f2(env.grid.max_spacing_bps),
        f2(percentile(&spacings, 0.5)),
        f2(percentile(&spacings, 0.9)),
        f2(spacings.last().copied().unwrap_or(0.0)),
        at_min,
        spacings.len(),
        f2(env.grid.min_spacing_bps),
    ));
    md.push_str(&format!(
        "- **ATR% ({tf})**: p50 = {} % · p90 = {} % · max = {} % (chỉ tính sau warm-up).\n",
        f4(percentile(&atrs, 0.5)),
        f4(percentile(&atrs, 0.9)),
        f4(atrs.last().copied().unwrap_or(0.0)),
    ));
    md.push_str(&format!(
        "- **Biên độ rơi lớn nhất của giá trong kỳ**: {} bps (dip sâu nhất, §4) — lớn hơn spacing lưới nhưng spaced lưới là ĐIỀU KIỆN VÀO (spacing ≥ required), không phải biên độ đo được sau khi rơi.\n",
        f2(dips.first().map(|d| d.depth_bps).unwrap_or(0.0)),
    ));
    md.push_str("- **So required từng kịch bản với spacing thực tế**:\n");
    for s in scenarios {
        let gap = percentile(&spacings, 1.0) - s.required_bps;
        md.push_str(&format!(
            "  - {} — required {} bps vs spacing max {} bps ⇒ cách nhau {} bps (spacing PHẢI ≥ required mới được ENTRY — §61).\n",
            s.label,
            f2(s.required_bps),
            f2(percentile(&spacings, 1.0)),
            f2(gap),
        ));
    }
    md.push_str(&format!(
        "- **required vs biên độ ATR% {tf} thật** (sau warm-up): ATR% p50 = {} % = {} bps · p90 = {} % = {} bps · max = {} % = {} bps — với required của kịch bản trần ({}) = {} bps = {} %; spacing = ATR% × {} phải ≥ required mới được ENTRY (§61).\n",
        f4(percentile(&atrs, 0.5)),
        f2(percentile(&atrs, 0.5) * 100.0),
        f4(percentile(&atrs, 0.9)),
        f2(percentile(&atrs, 0.9) * 100.0),
        f4(atrs.last().copied().unwrap_or(0.0)),
        f2(atrs.last().copied().unwrap_or(0.0) * 100.0),
        tran.short,
        f2(tran.required_bps),
        f4(tran.required_bps / 100.0),
        f2(env.grid.atr_mult),
    ));
    md.push_str("- **Phân rã required_target_bps (§61 — công thức của engine, `economics.rs`)**: required = round_trip_cost × COST_SAFETY_MULT + MIN_NET_PROFIT_BPS:\n");
    for s in scenarios {
        md.push_str(&format!(
            "  - {}: round-trip {} bps × {} + {} = **{} bps**.\n",
            s.label,
            f2(s.round_trip_bps),
            f2(env.cost_safety_mult),
            f2(env.min_net_profit_bps),
            f2(s.required_bps),
        ));
    }
    md.push_str(&format!(
        "  - Chi phí vòng theo notional (gas 20 gwei × ETH 2400 nhỏ so với notional): round-trip {} bps tại notional {} USD (kịch bản {}) ⇒ required {} bps; notional {} USD (kịch bản {}) ⇒ required {} bps — chi phí vòng tăng mạnh khi notional nhỏ.\n",
        f2(scenarios[0].round_trip_bps),
        f2(scenarios[0].notional_req),
        scenarios[0].short,
        f2(scenarios[0].required_bps),
        f2(tran.notional_req),
        tran.short,
        f2(tran.required_bps),
    ));
    if let Some(w) = scenarios.iter().find(|s| s.short.starts_with("WHAT-IF")) {
        md.push_str(&format!(
            "  - WHAT-IF trần lệnh {} USD (vốn {} không bị kẹp ở trần {}): round-trip {} bps ⇒ required **{} bps** — cỡ lệnh càng lớn, chi phí vòng theo bps càng nhỏ, cổng kinh tế §61 càng dễ mở.\n",
            f2(w.cap_usd),
            f2(w.capital),
            f2(env.live_notional_cap_usd),
            f2(w.round_trip_bps),
            f2(w.required_bps),
        ));
    }
    md.push_str(&format!(
        "- **Giá đã chạm dưới BUY LEVEL** (chỉ tính sau warm-up): {} / {} chu kỳ có giá ≤ mức MUA của lưới, gộp thành **{} đợt chạm rời rạc**. Với sàn spacing 110 bps, giá phải rơi ~1,1% từ tâm lưới mới chạm BUY LEVEL (sàn cũ 40 bps = 0,4%) ⇒ số lần chạm ÍT hơn trước một cách CÓ CHỦ ĐÍCH (lưu ý trung thực — đề bài mục 4).\n\n",
        below_buy,
        primary.rows.len() - FIRST_TRADING_CYCLE,
        touch_episodes,
    ));

    // ── 6. Đọc số này thế nào ──
    md.push_str("## 6. Đọc số này thế nào (cảnh báo trung thực)\n\n");
    if n_decision >= 5000 {
        md.push_str(&format!(
            "- **Mẫu DÀY hơn hẳn bộ P9-5** (bộ 1m đóng băng: 500 chu kỳ có quyết định, chỉ 1 lệnh): **{} chu kỳ có quyết định** ({} → {}) trên nến {tf}. Số quan sát lớn giúp đọc hành vi engine đáng tin hơn, NHƯNG vẫn là backtest MỘT cặp (ETH-USDT), MỘT chiều (chỉ mua/thoát), MỘT quá khứ cụ thể — win rate/PnL đo được KHÔNG chứng minh lợi nhuận tương lai.\n",
            n_decision,
            iso_utc(candles[FIRST_TRADING_CYCLE].ts),
            iso_utc(candles[candles.len() - 1].ts),
        ));
    } else {
        md.push_str(&format!(
            "- **Mẫu MỎNG**: chỉ **{} chu kỳ có quyết định** ({} → {}) trên nến {tf}. Vài trăm quan sát là mẫu mỏng về mặt thống kê — win rate/PnL đo được KHÔNG đủ để kết luận \"bot có lợi thế\", càng KHÔNG chứng minh lợi nhuận tương lai.\n",
            n_decision,
            iso_utc(candles[FIRST_TRADING_CYCLE].ts),
            iso_utc(candles[candles.len() - 1].ts),
        ));
    }
    md.push_str("- **Chi phí trong harness là TẤT ĐỊNH**: ETH 2400 USD, gas 20 gwei, pool fee 5 bps, impact 1 bps — KHÔNG phải quote/gas thật của từng ngày giao dịch; sai số vài bps trên `required_target_bps` (gas bps tuyến tính theo giá ETH).\n");
    md.push_str("- **Khớp tại CLOSE** của nến quyết định, không trượt giá, không có tx thất bại — kết quả là HÀNH VI ENGINE trên dữ liệu quá khứ, không phải mô phỏng thực thi đầy đủ.\n");
    md.push_str("- **0 lệnh (nếu xảy ra) là KẾT QUẢ ĐO ĐƯỢC**: báo cáo phải chỉ ra cổng nào chặn (mã §108 + số lần) — không phải \"bot dở\", cũng KHÔNG được nới ngưỡng để \"có lệnh\" (đề xuất chỉ ghi vào notes cho chủ dự án quyết).\n\n");

    // ── 7. Phụ lục ──
    md.push_str("## 7. Phụ lục — quy ước & giới hạn\n\n");
    md.push_str("- Lệnh khớp tại CLOSE của chu kỳ quyết định (khớp giả định lập tức, không trượt giá — slippage của .env là bảo vệ thực thi qua amountOutMinimum, không nằm trong cost model §61).\n");
    md.push_str("- `adverse_regime_bars = 0` (cùng harness P9-5 — không có chuỗi regime xấu tích lũy giữa các chu kỳ trong replay đơn luồng).\n");
    md.push_str("- **HAI SỔ song song (vá 2026-11-02)**: (1) **GROSS** — equity_gross(t) = cash + units × close(t) với cash KHÔNG bị phí đụng tới (đường vốn cũ, giữ để đối chiếu); (2) **NET** — equity_net(t) = equity_gross(t) − Σ phí §61 đã trừ TẠI FILL. Mọi số \"% so với vốn\"/MaxDD/vốn cuối CHÍNH của báo cáo là NET; gross ghi kèm trong ngoặc.\n");
    md.push_str("- **Tách phí §61 theo ĐÚNG công thức** (`economics.rs::round_trip_cost_bps`, cùng notional = orderUsd cho cả hai phía — engine tính gas MỘT lần rồi truyền xuống): phí ENTRY = entryQuoteCostBps + gasBps(entry) + setupBps; phí EXIT = entryQuoteCostBps + EXIT_COST_MARGIN_BPS + gasBps(exit). Tổng hai phía ≡ round_trip_cost_bps — assert 1e-9 tại MỌI fill (`split_rt_at`); đối chiếu sổ ↔ lệnh: Σ phí lệnh đã đóng + phí ENTRY vị thế đang mở ≡ Σ đã trừ (assert 1e-9). KHÔNG bịa hệ số.\n");
    md.push_str("- PnL gộp (gross) = (giá thoát / giá vào − 1) × 10⁴ bps; USD tính trên `orderUsd`. PnL ròng = gross − cost_mult × round-trip §61 tại notional của lệnh (economics.rs — cùng công thức LIVE); PnL ròng USD = orderUsd × net_bps / 10⁴ = gross_usd − cost_usd (assert 1e-9 mỗi lệnh).\n");
    md.push_str("- **RĂNG chống tái phát lớp lỗi \"equity GỘP\"**: `|final_equity_gross − final_equity_net − Σ cost_usd| ≤ 0.01` USD — lệch là PANIC (mọi kịch bản). Bằng chứng răng: chạy lượt chẩn đoán `ARGX_BT_COST_MULT=2` — Δ(net) phải đổi theo ×2 (báo cáo `*_costx2.md`, banner ⚠️ đầu báo cáo).\n");
    md.push_str(
        "- MaxDD đo trên HAI đường vốn: gross và NET (đều có tính vị thế đang mở theo close cuối; đường NET đã trừ phí tại fill).\n",
    );
    md.push_str("- Chỉ-file đọc: `argx/.env` (CHỈ ĐỌC lúc chạy; RIÊNG `MIN_SPACING_BPS` đã đổi 40→110 theo chỉ thị chủ dự án 2026-10-28 — backup `build/p9/_backup_env_spacing_20261028/`), fixture (không sửa). Không mạng, không ký, không phát.\n");
    md
}

// ───────────────────────────── TEST ─────────────────────────────────────────────────────────────
fn sha256_file(path: &str) -> String {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("không đọc được {path}: {e}"));
    let mut h = Sha256::new();
    h.update(&bytes);
    format!("{:x}", h.finalize())
}

/// Fixture ĐƯỢC CHỈ ĐỊNH của lượt chạy phải nguyên vẹn: mặc định 1D ghim sha256 đề bài;
/// đặt `ARGX_BT_FIXTURE` + `ARGX_BT_EXPECT_SHA256` để chạy bộ khác (lệch ghim = test ĐỎ,
/// KHÔNG được tự ghi số mới khi dữ liệu đổi).
#[test]
fn fixture_duoc_chi_dinh_khong_doi() {
    let path = fixture_path();
    assert!(
        std::path::Path::new(&path).is_file(),
        "thiếu fixture {path}"
    );
    let actual = sha256_file(&path);
    match expect_sha256() {
        Some(exp) => assert_eq!(
            actual, exp,
            "fixture {path} lệch ARGX_BT_EXPECT_SHA256 (dữ liệu ĐỔI?) — không được tự ghi số mới"
        ),
        None if path == FIXTURE_1D_DEFAULT
            || path == FIXTURE_1D_LEGACY
            || path == FIXTURE_1D_V5_FALLBACK =>
        {
            assert_eq!(
                actual, FIXTURE_SHA256_1D,
                "fixture 1D mặc định đã ĐỔI (không còn là dataset ghim ở đề bài)"
            )
        }
        None => {} // fixture tự chọn chưa ghim — báo cáo ghi rõ trạng thái "chưa ghim"
    }
    let (candles, meta) = load_fixture(&path);
    assert_eq!(
        meta["meta"]["closed_only"].as_bool(),
        Some(true),
        "fixture phải closed_only (§5148)"
    );
    assert_eq!(
        candles.len() as u64,
        meta["meta"]["count"].as_u64().unwrap_or(0),
        "meta.count phải khớp số nến đọc được"
    );
    assert!(
        meta["meta"]["timeframe"].as_str().is_some(),
        "meta.timeframe thiếu"
    );
    assert!(
        meta["meta"]["source"].as_str().is_some(),
        "meta.source thiếu"
    );
    if path == FIXTURE_1D_DEFAULT || path == FIXTURE_1D_V5_FALLBACK {
        assert_eq!(meta["meta"]["count"].as_u64(), Some(799));
        // Timeframe + nguồn: đề bài đòi OKX `1Dutc` (bar=1D mở 00:00 UTC+8 sẽ lệch Kraken ~193 bps).
        assert_eq!(meta["meta"]["timeframe"].as_str(), Some("1D"));
        assert_eq!(meta["meta"]["source"].as_str(), Some("okx"));
        assert!(
            meta["meta"]["endpoint"]
                .as_str()
                .unwrap_or_default()
                .contains("1Dutc"),
            "fixture phải là nến `1Dutc`, không phải `bar=1D`"
        );
    }
}

/// Chạy TOÀN BỘ fixture của lượt (mặc định 799 nến 1D; đặt ARGX_BT_FIXTURE cho bộ khác) qua ĐÚNG
/// đường quyết định, kiểm bất biến sổ cái, xuất báo cáo theo `ARGX_BT_REPORT`.
#[test]
fn backtest_chay_toan_bo_fixture_va_xuat_bao_cao() {
    if env_var_nonempty("ARGX_BT_SWEEP").is_some() {
        // Chế độ QUÉT (BRIEF_SWEEP_PARAMS.md): lượt này chạy ở `sweep_quet_tham_so_train_test_csv`
        // — KHÔNG chạy thêm kịch bản báo cáo thường (luật "một tiến trình nặng một lúc" + tránh
        // ghi đè `build/p9/backtest_year_1d.md` của lượt 1D).
        println!(
            "ARGX_BT_SWEEP đang đặt — bỏ qua chế độ báo cáo thường (chạy test sweep thay thế)"
        );
        return;
    }
    let fpath = fixture_path();
    assert!(
        std::path::Path::new(&fpath).is_file(),
        "thiếu fixture {fpath}"
    );
    let env = load_bt_env();
    let cost_mult = cost_mult_from_env();
    let (candles, meta) = load_fixture(&fpath);
    let n = candles.len();
    let tf = meta["meta"]["timeframe"]
        .as_str()
        .unwrap_or("?")
        .to_string();
    assert_eq!(
        n as u64,
        meta["meta"]["count"].as_u64().unwrap_or(0),
        "meta.count phải khớp số nến đọc được"
    );

    // Chốt chủ dự án 2026-10-28 (lựa chọn 1): sàn spacing = 110 bps để cổng kinh tế §61 mở ở vốn .25
    // (required ~99 bps < 110; sàn cũ 40 < 99 ⇒ spacing bị kẹp dưới required MỌI chu kỳ ⇒ 0 lệnh).
    assert_eq!(
        env.grid.min_spacing_bps, 110.0,
        "MIN_SPACING_BPS trong argx/.env phải là 110 (quyết định chủ dự án 2026-10-28)"
    );

    // Kịch bản vốn từ ARGX_BT_SCENARIOS (mặc định đề bài BRIEF_BACKTEST_YEAR_1D.md §2.4:
    // 0.25 · 3.25 · 4.00 · 25.00 · 100.00 — 0.25 CHÍNH; 3.25 equity hiện hành của bot paper
    // (argx/data/paper-summary.json); 4.00 mốc "$4" của spec §5672 "4H: 48.6% @ $4"; 25 trần
    // LIVE_NOTIONAL_CAP_USD; 100 trả lời câu "vốn 100 đô thì sao").
    let caps = scenarios_from_env();
    let mut scenarios: Vec<ScenarioResult> = Vec::with_capacity(caps.len() + 1);
    for c in &caps {
        let name = fmt_cap(*c);
        scenarios.push(run_scenario(
            &env,
            &format!("V{name} — vốn {name} USD"),
            &format!("V{name}"),
            *c,
            env.live_notional_cap_usd,
            cost_mult,
            &candles,
        ));
    }
    // Dòng WHAT-IF (đề bài mục 4): vốn = kịch bản lớn nhất, trần lệnh = ARGX_BT_CAP_WHATIF (mặc định
    // 100) — chỉ truyền tham số vào HARNESS, KHÔNG sửa argx/.env (trần hiện hành vẫn 25).
    let whatif_cap = cap_whatif_from_env();
    let whatif_capital = caps.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let wname = fmt_cap(whatif_capital);
    let wcap = fmt_cap(whatif_cap);
    scenarios.push(run_scenario(
        &env,
        &format!("WHAT-IF — vốn {wname} / trần lệnh {wcap} USD (KHÔNG phải config hiện hành)"),
        &format!("WHAT-IF({wname}/{wcap})"),
        whatif_capital,
        whatif_cap,
        cost_mult,
        &candles,
    ));

    for s in &scenarios {
        assert_eq!(s.rows.len(), n, "{}: đủ {n} chu kỳ", s.label);
        assert_eq!(
            s.reason_counts.get("DATA_INSUFFICIENT"),
            Some(&(MIN_HISTORY_BARS - 1)),
            "{}: chu kỳ 0–{} phải HOLD DATA_INSUFFICIENT (warm-up <400 nến)",
            s.label,
            MIN_HISTORY_BARS - 1
        );
        assert!(
            s.final_equity.is_finite() && s.final_equity >= 0.0,
            "{}: đường vốn hợp lệ",
            s.label
        );
        assert!(
            s.final_equity_net.is_finite() && s.final_equity_net >= 0.0,
            "{}: đường vốn NET hợp lệ",
            s.label
        );
        for t in &s.trades {
            assert!(t.exit_i > t.entry_i, "EXIT phải sau ENTRY");
            assert!((t.gross_bps - (t.exit_price / t.entry_price - 1.0) * 1e4).abs() < 1e-9);
            // RĂNG cấp LỆNH: gross − net ≡ phí đã trừ cho lệnh (USD) — chặn PnL ròng lệch sổ phí.
            assert!(
                (t.gross_usd - t.net_usd - t.cost_usd).abs() <= 1e-9,
                "{}: lệnh c{}→c{} lệch sổ phí: gross {} − net {} ≠ cost {}",
                s.label,
                t.entry_i,
                t.exit_i,
                t.gross_usd,
                t.net_usd,
                t.cost_usd
            );
        }
        // RĂNG CHỐNG TÁI PHÁT lớp lỗi "equity GỘP": gross − net ≡ Σ phí trừ tại fill (±0.01 USD).
        // Lệch ⇒ đường vốn NET không còn khớp phí trừ tại fill ⇒ PANIC (chặn trước khi ghi báo cáo).
        let ledger_gap = (s.final_equity - s.final_equity_net - s.cost_usd_total).abs();
        assert!(
            ledger_gap <= 0.01,
            "{}: ĐỘ LỆCH SỔ PHÍ {ledger_gap} USD > 0.01 — final_gross {} − final_net {} ≠ Σ cost {}: đường vốn NET không khớp phí trừ tại fill (lớp lỗi 'equity GỘP' quay lại?)",
            s.label,
            s.final_equity,
            s.final_equity_net,
            s.cost_usd_total
        );
        if s.entry_is.is_empty() {
            assert_eq!(
                s.cost_usd_total, 0.0,
                "{}: không có lệnh ⇒ không được trừ phí nào",
                s.label
            );
            assert!(
                (s.final_equity_net - s.capital).abs() <= 1e-9,
                "{}: không có lệnh ⇒ vốn cuối NET phải bằng vốn",
                s.label
            );
        }
    }

    // Cổng kinh tế §61 phải MỞ với sàn mới: spacing 110 > required (đo tại cỡ lệnh từng kịch bản).
    for s in &scenarios {
        assert!(
            env.grid.min_spacing_bps > s.required_bps,
            "{}: sàn spacing {} bps phải > required {} bps ⇒ cổng kinh tế §61 MỞ (chốt chủ dự án 2026-10-28)",
            s.label,
            env.grid.min_spacing_bps,
            f2(s.required_bps)
        );
    }

    // Vốn dưới sàn lệnh (< MIN_ORDER_USD 3.00) ⇒ cổng vốn chặn: KHÔNG lệnh, mã §108 phải lộ ra.
    for s in scenarios.iter().filter(|s| s.capital < env.min_order_usd) {
        assert!(
            s.entry_is.is_empty() && s.trades.is_empty(),
            "{}: vốn dưới sàn không được có lệnh",
            s.label
        );
        assert!(
            s.reason_counts.contains_key("CAPITAL_TOO_LOW"),
            "{}: vốn dưới sàn phải hiện rõ CAPITAL_TOO_LOW (§44) — không im lặng",
            s.label
        );
        assert_eq!(
            s.max_dd_bps, 0.0,
            "{}: không có vị thế ⇒ không drawdown",
            s.label
        );
        assert_eq!(
            s.max_dd_net_bps, 0.0,
            "{}: không có vị thế ⇒ không drawdown NET",
            s.label
        );
    }

    let dips = find_dips(&candles);
    assert!(!dips.is_empty(), "chuỗi giá phải có ít nhất một chân dip");
    assert!(
        dips.iter().take(5).all(|d| d.bottom_i >= d.peak_i),
        "đáy dip phải sau đỉnh"
    );

    // (Đề bài mục 4 — trung thực): sàn 110 bps ⇒ giá phải rơi ~1,1% từ tâm lưới mới chạm BUY LEVEL
    // ⇒ số lần chạm ÍT hơn sàn cũ 40 bps (0,4%). Đếm cả chu kỳ ≤ BUY LEVEL lẫn số ĐỢT chạm rời rạc.
    let mut below_buy_cycles = 0usize;
    let mut touch_episodes = 0usize;
    let mut was_below = false;
    for r in scenarios[0].rows.iter().skip(FIRST_TRADING_CYCLE) {
        let below = r.buy_level > 0.0 && r.price <= r.buy_level;
        if below {
            below_buy_cycles += 1;
            if !was_below {
                touch_episodes += 1;
            }
        }
        was_below = below;
    }
    println!(
        "Giá chạm BUY LEVEL (sau warm-up): {} chu kỳ có giá ≤ BUY LEVEL · {} đợt chạm rời rạc (sàn spacing 110 bps)",
        below_buy_cycles, touch_episodes
    );

    let fixture_sha = sha256_file(&fpath);
    let md = build_report(
        &env,
        &candles,
        &scenarios,
        &dips,
        &meta,
        &tf,
        &fpath,
        &fixture_sha,
    );
    let rp = report_path();
    std::fs::write(&rp, &md).unwrap_or_else(|e| panic!("ghi báo cáo {rp}: {e}"));
    assert!(md.contains("## 4. ĐIỂM VÀO ĐẸP"), "báo cáo thiếu mục dip");
    assert!(md.contains("Top 5"), "báo cáo thiếu bảng top 5 dip");

    println!(
        "== BACKTEST {tf} (1 năm, {n} nến): {n} chu kỳ × {} kịch bản ({} thường + 1 WHAT-IF) = OK, báo cáo đã ghi {rp} (cost_mult={cost_mult})",
        scenarios.len(),
        scenarios.len() - 1
    );
    for s in &scenarios {
        println!(
            "{}: ENTRY={} EXIT={} required={} bps · final_gross={} · final_net={} (Σ phí trừ tại fill {} USD ×{}) · reasons: {}",
            s.label,
            s.entry_is.len(),
            s.trades.len(),
            f2(s.required_bps),
            f4(s.final_equity),
            f4(s.final_equity_net),
            f4(s.cost_usd_total),
            s.cost_mult,
            hist_line(&s.reason_counts)
        );
    }
}

// ───────────────────────────── SWEEP: QUÉT THAM SỐ TRAIN/TEST ──────────────────────────────────
/// Chế độ quét (BRIEF_SWEEP_PARAMS.md §1): đặt `ARGX_BT_SWEEP=<file.json>` — file chứa danh sách
/// bộ tham số `[{"label":"S400","STOP_MAX_BPS":"400"}, …]`; chạy LẦN LƯỢT từng bộ (một tiến trình
/// nặng một lúc, mỗi lượt ≤ 8 bộ), mỗi bộ ghi 2 dòng CSV (train/test) APPEND vào `ARGX_BT_CSV`
/// (mặc định `build/p9/sweep_1h.csv`). Split theo THỜI GIAN sau warm-up 400 nến: 70% ĐẦU = train,
/// 30% CUỐI = test (brief §1.3); xếp hạng theo test do bước phân tích CSV + báo cáo đảm nhiệm.
/// Bỏ `ARGX_BT_SWEEP` ⇒ test này là no-op (chế độ báo cáo thường của test kia giữ nguyên).
///
/// Phép kiểm "override CÓ RĂNG" (brief §1.4): đặt `ARGX_BT_TEETH_LABELS=L1,L2` — hai bộ NHẮN theo
/// tên phải cho số KHÁC nhau (so 16 cột metrics × 2 split); GIỐNG ⇒ panic (ĐỎ — override không ăn
/// ⇒ toàn bộ bảng quét vô nghĩa).
#[test]
fn sweep_quet_tham_so_train_test_csv() {
    let sweep_path = match env_var_nonempty("ARGX_BT_SWEEP") {
        Some(p) => rooted_path(p),
        None => return, // không quét ⇒ no-op
    };
    let env_base = load_bt_env();
    let cost_mult = cost_mult_from_env();
    let fpath = fixture_path();
    let (candles, _meta) = load_fixture(&fpath);
    let n = candles.len();
    let fixture_sha = sha256_file(&fpath);
    if let Some(exp) = expect_sha256() {
        assert_eq!(
            fixture_sha, exp,
            "fixture {fpath} lệch ghim ARGX_BT_EXPECT_SHA256 (dữ liệu ĐỔI?)"
        );
    }

    // SPLIT THEO THỜI GIAN sau warm-up (brief §1.3): 70% ĐẦU vùng có quyết định = train, 30% CUỐI
    // = test. Warm-up (0..=398) không thuộc split nào (chưa có quyết định).
    let n_decision = n - FIRST_TRADING_CYCLE;
    let train_n = n_decision * 7 / 10;
    let boundary = FIRST_TRADING_CYCLE + train_n; // chu kỳ ĐẦU TIÊN của test
    assert!(
        boundary > FIRST_TRADING_CYCLE && boundary < n,
        "split 70/30 phải chia đôi vùng có quyết định: n={n}, boundary={boundary}"
    );
    println!(
        "SWEEP: {n} nến · {n_decision} chu kỳ có quyết định → train [{},{}] ({} chu kỳ) · test [{},{}] ({} chu kỳ) · fixture sha {}…",
        FIRST_TRADING_CYCLE,
        boundary - 1,
        train_n,
        boundary,
        n - 1,
        n_decision - train_n,
        &fixture_sha[..8],
    );

    let sets = parse_sweep_file(&sweep_path);
    assert!(
        sets.len() <= 8,
        "một lượt chạy ≤ 8 bộ (luật RAM của chủ dự án) — thấy {} bộ, hãy chia file quét",
        sets.len()
    );
    let global_ov = global_overrides_from_env();
    let csv_path = sweep_csv_path();
    let done = sweep_labels_in_csv(&csv_path, &fixture_sha); // resume: bỏ qua bộ đã ghi đúng bộ
    // Banner hồ sơ chi phí + trend filter — bằng chứng trong log rằng lượt này chạy hồ sơ NÀO
    // (cột CSV `cost_profile` chỉ là nhãn; dòng này in ĐỦ 5 input hiệu lực).
    println!(
        "COST PROFILE: {} — fee={} · impact={} bps/chiều · exit_margin={} bps · gas_price_wei={} · gas_units={} (BRIEF_SWEEP_REALCOST.md §0)",
        cost().name,
        cost().quote_fee,
        cost().quote_impact_bps,
        match cost().exit_margin_bps {
            Some(v) => format!("{v}"),
            None => "theo .env".to_string(),
        },
        cost().gas_price_wei,
        cost().quote_gas_units,
    );
    println!(
        "TREND FILTER: {} (ARGX_BT_TREND_FILTER — proxy tầng replay, §2 BRIEF_SWEEP_REALCOST.md)",
        trend_filter().label()
    );
    let now_iso = || -> String {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        iso_utc(ms)
    };

    let mut rows_to_write: Vec<Vec<String>> = Vec::new();
    // Chữ ký metrics (16 cột × 2 split) theo label — cho phép kiểm "CÓ RĂNG".
    let mut sig_by_label: BTreeMap<String, String> = BTreeMap::new();

    for set in &sets {
        let params_str = if set.overrides.is_empty() {
            "(none)".to_string()
        } else {
            set.overrides
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(";")
        };
        if done
            .get(&set.label)
            .map(|p| {
                *p
                    == format!(
                        "{params_str}|{}|{}",
                        cost().name,
                        trend_filter().label()
                    )
            })
            .unwrap_or(false)
        {
            println!(
                "SWEEP {}: đã có trong CSV với đúng bộ tham số + hồ sơ {} + trend {} — BỎ QUA (resume)",
                set.label,
                cost().name,
                trend_filter().label()
            );
            if let Some(sig) = sweep_metric_sig_from_csv(
                &csv_path,
                &set.label,
                &fixture_sha,
                &cost().name,
                trend_filter().label(),
            ) {
                sig_by_label.insert(set.label.clone(), sig);
            }
            continue;
        }
        let mut ovs = global_ov.clone();
        ovs.extend(set.overrides.iter().cloned()); // bộ riêng ĐÈ lên cơ sở
        let eff = apply_overrides(&env_base, &ovs);
        let t0 = std::time::Instant::now();
        let res = run_scenario(
            &eff,
            &set.label,
            &set.label,
            set.capital,
            eff.live_notional_cap_usd,
            cost_mult,
            &candles,
        );
        // Bất biến harness trong CHẾ ĐỘ QUÉT (giữ răng như lượt thường):
        assert_eq!(res.rows.len(), n, "{}: đủ {n} chu kỳ", set.label);
        assert_eq!(
            res.reason_counts.get("DATA_INSUFFICIENT"),
            Some(&(MIN_HISTORY_BARS - 1)),
            "{}: warm-up 0–{} phải HOLD DATA_INSUFFICIENT",
            set.label,
            MIN_HISTORY_BARS - 1
        );
        let m_train = split_metrics(&res, FIRST_TRADING_CYCLE, boundary - 1, res.capital);
        let m_test = split_metrics(&res, boundary, n - 1, m_train.final_equity_net);
        let ts = now_iso();
        // 8 ô đuôi CSV: hồ sơ chi phí + 5 input HIỆU LỰC (exit margin lấy từ `eff` — sau ghi đè
        // hồ sơ + ghi đè bộ) + trend filter + số ENTRY bị chặn RIÊNG của từng split.
        let cost_cells_of = |blocked: usize| -> [String; 8] {
            [
                cost().name.clone(),
                cost().quote_fee.to_string(),
                f2(cost().quote_impact_bps),
                f2(eff.exit_cost_margin_bps),
                cost().gas_price_wei.to_string(),
                cost().quote_gas_units.to_string(),
                trend_filter().label().to_string(),
                blocked.to_string(),
            ]
        };
        let row_train = sweep_row_cells(
            &set.label,
            &params_str,
            "train",
            &m_train,
            res.capital,
            &fixture_sha,
            &ts,
            &cost_cells_of(m_train.entries_blocked_trend),
        );
        let row_test = sweep_row_cells(
            &set.label,
            &params_str,
            "test",
            &m_test,
            res.capital,
            &fixture_sha,
            &ts,
            &cost_cells_of(m_test.entries_blocked_trend),
        );
        sig_by_label.insert(
            set.label.clone(),
            format!(
                "{}|{}",
                metric_sig(&row_train.iter().map(String::as_str).collect::<Vec<_>>()),
                metric_sig(&row_test.iter().map(String::as_str).collect::<Vec<_>>())
            ),
        );
        println!(
            "SWEEP {:<12} ({}) → train: {} entry / {} đóng · net {} bps/lệnh · vốn cuối NET {} · test: {} entry / {} đóng · net {} bps/lệnh · vốn cuối NET {} · {:.1}s",
            set.label,
            params_str,
            m_train.entries,
            m_train.exits,
            f2(m_train.avg_net_bps),
            f4(m_train.final_equity_net),
            m_test.entries,
            m_test.exits,
            f2(m_test.avg_net_bps),
            f4(m_test.final_equity_net),
            t0.elapsed().as_secs_f64(),
        );
        rows_to_write.push(row_train);
        rows_to_write.push(row_test);
    }

    if !rows_to_write.is_empty() {
        append_sweep_csv(&csv_path, &rows_to_write);
    }
    println!(
        "SWEEP: đã APPEND {} dòng CSV ({} bộ × train/test) → {csv_path}",
        rows_to_write.len(),
        rows_to_write.len() / 2,
    );

    // ── PHÉP KIỂM "OVERRIDE CÓ RĂNG" (brief §1.4) ──
    if let Some(pair) = env_var_nonempty("ARGX_BT_TEETH_LABELS") {
        let mut it = pair.split(',');
        let l1 = it.next().unwrap_or_default().trim().to_string();
        let l2 = it.next().unwrap_or_default().trim().to_string();
        assert!(
            !l1.is_empty() && !l2.is_empty(),
            "ARGX_BT_TEETH_LABELS cần ĐÚNG 2 nhãn: '{pair}'"
        );
        let s1 = sig_by_label
            .get(&l1)
            .unwrap_or_else(|| panic!("teeth: thiếu metrics của bộ '{l1}' trong lượt này"));
        let s2 = sig_by_label
            .get(&l2)
            .unwrap_or_else(|| panic!("teeth: thiếu metrics của bộ '{l2}' trong lượt này"));
        assert_ne!(
            s1, s2,
            "override CÓ RĂNG THẤT BẠI: '{l1}' và '{l2}' cho số GIỐNG HẾT trên 16 cột metrics × 2 split ⇒ cơ chế ghi đè KHÔNG ăn ⇒ TOÀN BỘ bảng quét vô nghĩa (ĐỎ)"
        );
        println!("TEETH OK: '{l1}' ≠ '{l2}' trên 16 cột metrics × 2 split ⇒ cơ chế ghi đè CÓ ĂN");
    }
}
