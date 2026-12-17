//! Ma trận cổng §68 + các cổng riêng lẻ. Hàm **THUẦN**: mọi thứ cần thiết truyền vào qua [`GateInput`].
//!
//! Không đọc mạng, không đọc DB ⇒ test được TẤT CẢ các nhánh.
//!
//! Port NGUYÊN từ `argx/src/engine/gates.ts` (oracle, chỉ đọc). Thứ tự cổng trong mảng = thứ tự kiểm;
//! lần từ chối ĐẦU TIÊN thắng (và được GHI LẠI, không dừng im lặng).
//!
//! ⚠️ Số cổng (đã đối chiếu `argx/tests/gates.test.ts:30-58` + spec §68 dòng 2126-2135):
//! **ENTRY 21 · TARGET_EXIT 15 · TRAIL/PROTECTIVE 14** (không phải 12 như vài tài liệu cũ ghi — xem
//! `build/p9/notes_P9-2.md` §2). Lệnh THOÁT **KHÔNG** bị chặn bởi cổng chi phí/chất lượng, nhưng cổng
//! impact/lệch feed **vẫn ÁP**: PROTECTIVE được NỚI trần × hệ số (Part D dòng 5127-5128), TRAIL giữ trần đầy đủ.

use crate::breaker::BreakerClass;
use crate::Address;

/// Loại ý định giao dịch (§68) — mirror `IntentType` của bản TS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IntentType {
    Entry,
    TargetExit,
    TrailExit,
    ProtectiveExit,
}

impl IntentType {
    /// Chuỗi ĐÚNG như bản TS (`'ENTRY' | 'TARGET_EXIT' | 'TRAIL_EXIT' | 'PROTECTIVE_EXIT'`).
    pub fn as_str(self) -> &'static str {
        match self {
            IntentType::Entry => "ENTRY",
            IntentType::TargetExit => "TARGET_EXIT",
            IntentType::TrailExit => "TRAIL_EXIT",
            IntentType::ProtectiveExit => "PROTECTIVE_EXIT",
        }
    }

    /// Ba loại lệnh THOÁT (TARGET/TRAIL/PROTECTIVE).
    pub fn is_exit(self) -> bool {
        self != IntentType::Entry
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Buy,
    Sell,
}

impl Side {
    pub fn as_str(self) -> &'static str {
        match self {
            Side::Buy => "BUY",
            Side::Sell => "SELL",
        }
    }
}

/// Dữ liệu quote ĐÃ CHỌN (từ adapter local) — mirror `GateInput['quote']` của bản TS.
#[derive(Debug, Clone, PartialEq)]
pub struct QuoteInput {
    pub pool: Address,
    pub fee: u32,
    pub amount_out: u128,
    pub gas_estimate: u128,
    pub age_ms: u64,
    pub liquidity: u128,
    pub price_impact_bps: f64,
    pub feed_quote_deviation_bps: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slippage {
    pub requested_bps: f64,
    pub max_bps: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Simulation {
    pub attempted: bool,
    pub ok: bool,
}

/// Cờ rủi ro (§89/§90-92) đã được tầng trên đánh giá.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RiskFlags {
    /// `breakerActive` của TS đã là "breaker CHẶN intent này" (`breaker.active && breakerBlocks(...)`).
    pub breaker_active: bool,
    pub breaker_class: Option<BreakerClass>,
    pub daily_loss_breached: bool,
    pub cooldown_active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CapitalState {
    pub deployable_usd: f64,
    pub notional_usd: f64,
    pub min_order_usd: f64,
    pub min_viable_usd: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EconomicsState {
    pub required_target_bps: f64,
    pub planned_target_bps: f64,
    pub valid: bool,
}

/// Trần cấu hình dùng cho cổng (mọi ngưỡng từ config, KHÔNG hardcode).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GateLimits {
    pub max_quote_age_ms: u64,
    pub max_price_impact_bps: f64,
    pub max_feed_deviation_bps: f64,
    pub max_gas_bps_of_notional: f64,
    pub min_net_profit_bps: f64,
    /// Part D (spec dòng 5127): trần impact **ĐÃ NHÂN SẴN** cho `PROTECTIVE_EXIT`
    /// (`= MAX_PRICE_IMPACT_BPS × PROTECTIVE_PRICE_IMPACT_MULT`) — tầng gọi tính, cổng chỉ tiêu thụ.
    pub max_price_impact_bps_protective: f64,
    /// Part D (spec dòng 5128): trần lệch feed **ĐÃ NHÂN SẴN** cho `PROTECTIVE_EXIT` ("cap x3").
    pub max_feed_deviation_bps_protective: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GasState {
    pub ready: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InventoryState {
    pub enough: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExitReadinessState {
    pub ready: bool,
}

/// Mọi thứ một cổng cần — mirror `GateInput` của bản TS (giữ nguyên cấu trúc lồng để dễ đối chiếu).
#[derive(Debug, Clone, PartialEq)]
pub struct GateInput {
    pub intent_type: IntentType,
    pub side: Side,
    pub amount_in_raw: u128,
    pub quote: Option<QuoteInput>,
    pub tokens_allowed: bool,
    pub target_in_allowlist: bool,
    pub value_zero: bool,
    pub gas: GasState,
    /// Chi phí gas của lệnh này theo bps của notional (tính ở tầng TRÊN; cổng không hardcode giá).
    pub gas_cost_bps: f64,
    pub slippage: Slippage,
    pub simulation: Simulation,
    pub duplicate: bool,
    pub pending_tx: bool,
    pub risk: RiskFlags,
    pub regime_allowed: bool,
    pub capital: CapitalState,
    pub inventory: InventoryState,
    pub economics: EconomicsState,
    pub exit_readiness: ExitReadinessState,
    pub limits: GateLimits,
}

/// Kết luận của MỘT cổng.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateVerdict {
    pub ok: bool,
    /// Mã §108 (mã lý do) — `None` khi cổng cho qua.
    pub code: Option<&'static str>,
    pub detail: String,
}

impl GateVerdict {
    /// Cổng cho qua.
    pub fn pass() -> Self {
        GateVerdict {
            ok: true,
            code: None,
            detail: String::new(),
        }
    }
}

fn no(code: &'static str, detail: impl Into<String>) -> GateVerdict {
    GateVerdict {
        ok: false,
        code: Some(code),
        detail: detail.into(),
    }
}

/// Kiểu hàm của một cổng — tương ứng `(c: GateInput) => GateVerdict` của bản TS.
pub type GateFn = fn(&GateInput) -> GateVerdict;

/// Một mục trong danh sách cổng: (tên cổng, hàm kiểm).
pub type GateEntry = (&'static str, GateFn);

// ─────────────────────────── Cổng dùng chung cho MỌI loại intent ───────────────────────────

pub fn valid_data(c: &GateInput) -> GateVerdict {
    if c.amount_in_raw > 0 {
        GateVerdict::pass()
    } else {
        no("INVALID_INTENT", "amountIn phải > 0")
    }
}

pub fn quote_valid(c: &GateInput) -> GateVerdict {
    let Some(q) = &c.quote else {
        return no("QUOTE_ERROR", "chưa có quote");
    };
    if q.age_ms > c.limits.max_quote_age_ms {
        return no(
            "STALE_QUOTE",
            format!(
                "tuổi quote {}ms > {}ms",
                q.age_ms, c.limits.max_quote_age_ms
            ),
        );
    }
    if q.amount_out == 0 {
        return no("QUOTE_ERROR", "amountOut = 0");
    }
    GateVerdict::pass()
}

pub fn route_valid(c: &GateInput) -> GateVerdict {
    let Some(q) = &c.quote else {
        return no("NO_POOL", "chưa chọn được pool");
    };
    if q.liquidity == 0 {
        return no("ZERO_LIQUIDITY", format!("pool {} liquidity = 0", q.pool));
    }
    GateVerdict::pass()
}

pub fn token_allowed(c: &GateInput) -> GateVerdict {
    if c.tokens_allowed {
        GateVerdict::pass()
    } else {
        no("TOKEN_NOT_ALLOWED", "token không nằm trong allowlist")
    }
}

pub fn gas_allowed(c: &GateInput) -> GateVerdict {
    if !c.gas.ready {
        return no("GAS_STARVED", "dự trữ gas không đủ");
    }
    if c.gas_cost_bps <= c.limits.max_gas_bps_of_notional {
        GateVerdict::pass()
    } else {
        no(
            "GAS_TOO_EXPENSIVE",
            format!(
                "gas {:.0} bps > trần {} bps",
                c.gas_cost_bps, c.limits.max_gas_bps_of_notional
            ),
        )
    }
}

pub fn liquidity_valid(c: &GateInput) -> GateVerdict {
    let Some(q) = &c.quote else {
        return no("NO_POOL", "chưa có pool");
    };
    if q.liquidity > 0 {
        GateVerdict::pass()
    } else {
        no("ZERO_LIQUIDITY", "pool rỗng")
    }
}

pub fn price_impact_valid(c: &GateInput) -> GateVerdict {
    let Some(q) = &c.quote else {
        return no("QUOTE_ERROR", "chưa có quote");
    };
    // Part D (spec dòng 5127): PROTECTIVE được NỚI trần × PROTECTIVE_PRICE_IMPACT_MULT (trần đã nhân sẵn
    // ở tầng gọi — cổng thuần); ENTRY/TARGET/TRAIL giữ trần đầy đủ.
    let cap = if c.intent_type == IntentType::ProtectiveExit {
        c.limits.max_price_impact_bps_protective
    } else {
        c.limits.max_price_impact_bps
    };
    if q.price_impact_bps <= cap {
        GateVerdict::pass()
    } else {
        no(
            "PRICE_IMPACT_TOO_HIGH",
            format!("{:.1} bps > {} bps", q.price_impact_bps, cap),
        )
    }
}

pub fn slippage_valid(c: &GateInput) -> GateVerdict {
    if c.slippage.requested_bps <= c.slippage.max_bps {
        GateVerdict::pass()
    } else {
        no(
            "SLIPPAGE_TOO_HIGH",
            format!(
                "{} bps > {} bps",
                c.slippage.requested_bps, c.slippage.max_bps
            ),
        )
    }
}

pub fn feed_quote_deviation_valid(c: &GateInput) -> GateVerdict {
    let Some(q) = &c.quote else {
        return no("QUOTE_ERROR", "chưa có quote");
    };
    // Part D (spec dòng 5128): PROTECTIVE dùng trần nới ("cap x3", đã nhân sẵn ở tầng gọi); vượt trần nới
    // vẫn trả FEED_QUOTE_DEVIATION — tầng thực thi retry có backoff + alert, KHÔNG bỏ im lặng.
    let cap = if c.intent_type == IntentType::ProtectiveExit {
        c.limits.max_feed_deviation_bps_protective
    } else {
        c.limits.max_feed_deviation_bps
    };
    if q.feed_quote_deviation_bps <= cap {
        GateVerdict::pass()
    } else {
        no(
            "FEED_QUOTE_DEVIATION",
            format!("{:.1} bps > {} bps", q.feed_quote_deviation_bps, cap),
        )
    }
}

pub fn simulation_success(c: &GateInput) -> GateVerdict {
    if !c.simulation.attempted {
        return no("SIMULATION_NOT_RUN", "chưa mô phỏng");
    }
    if c.simulation.ok {
        GateVerdict::pass()
    } else {
        no("SIMULATION_FAILED", "mô phỏng thất bại")
    }
}

pub fn no_duplicate(c: &GateInput) -> GateVerdict {
    if c.duplicate {
        no("DUPLICATE_INTENT", "intentId đã chạy")
    } else {
        GateVerdict::pass()
    }
}

pub fn no_pending_tx(c: &GateInput) -> GateVerdict {
    if c.pending_tx {
        no("PENDING_TX_EXISTS", "đang có giao dịch chưa giải quyết")
    } else {
        GateVerdict::pass()
    }
}

pub fn target_allowed(c: &GateInput) -> GateVerdict {
    if c.target_in_allowlist {
        GateVerdict::pass()
    } else {
        no("TARGET_NOT_ALLOWED", "đích không nằm trong allowlist")
    }
}

pub fn value_zero(c: &GateInput) -> GateVerdict {
    if c.value_zero {
        GateVerdict::pass()
    } else {
        no("VALUE_NOT_ZERO", "value phải bằng 0 (§72)")
    }
}

/// 14 cổng dùng chung cho MỌI loại intent — ĐÚNG thứ tự chèn của `commonGates` bên TS
/// (thứ tự này quyết định "lần từ chối ĐẦU TIÊN thắng").
pub fn common_gates() -> Vec<GateEntry> {
    vec![
        ("validData", valid_data as GateFn),
        ("quoteValid", quote_valid),
        ("routeValid", route_valid),
        ("tokenAllowed", token_allowed),
        ("gasAllowed", gas_allowed),
        ("liquidityValid", liquidity_valid),
        ("priceImpactValid", price_impact_valid),
        ("slippageValid", slippage_valid),
        ("feedQuoteDeviationValid", feed_quote_deviation_valid),
        ("simulationSuccess", simulation_success),
        ("noDuplicate", no_duplicate),
        ("noPendingTx", no_pending_tx),
        ("targetAllowed", target_allowed),
        ("valueZero", value_zero),
    ]
}

/// "Còn ETH trả phí không" — TÁCH khỏi trần bps (`gas_allowed`).
///
/// Lệnh thoát không bị chặn vì gas ĐẮT, nhưng phải biết khi mình không trả nổi phí: mã lý do `GAS_STARVED`
/// phải nói đúng sự thật, chứ không phải im lặng rồi thất bại ở tầng broadcast.
pub fn gas_reserve_ok(c: &GateInput) -> GateVerdict {
    if c.gas.ready {
        GateVerdict::pass()
    } else {
        no(
            "GAS_STARVED",
            "dự trữ gas không đủ để trả phí — không thể thoát vị thế",
        )
    }
}

/// Danh sách cổng cho TRAIL/PROTECTIVE exit: giữ NGUYÊN bộ cổng chung (Part D dòng 5125-5128 áp cả impact
/// + lệch feed cho MỌI loại thoát) — chỉ thay `gasAllowed` (trần bps của gas) bằng `gasReserveOk`.
///
/// GIỮ `quoteValid` (STALE_QUOTE) và `simulationSuccess`: một tx chắc chắn revert thì không phải "thoát".
pub fn exit_gate_list() -> Vec<GateEntry> {
    common_gates()
        .into_iter()
        .map(|(name, f)| {
            if name == "gasAllowed" {
                ("gasReserveOk", gas_reserve_ok as GateFn)
            } else {
                (name, f)
            }
        })
        .collect()
}

// ─────────────────────────────── Cổng CHỈ áp cho ENTRY ───────────────────────────────

pub fn regime_allowed(c: &GateInput) -> GateVerdict {
    if c.regime_allowed {
        GateVerdict::pass()
    } else {
        no("REGIME_BLOCKED", "regime không cho phép mở lệnh")
    }
}

pub fn capital_allowed(c: &GateInput) -> GateVerdict {
    if c.capital.deployable_usd >= c.capital.min_viable_usd {
        GateVerdict::pass()
    } else {
        no(
            "CAPITAL_TOO_LOW",
            format!(
                "vốn {} < {}",
                c.capital.deployable_usd, c.capital.min_viable_usd
            ),
        )
    }
}

pub fn inventory_allowed(c: &GateInput) -> GateVerdict {
    if c.inventory.enough {
        GateVerdict::pass()
    } else {
        no("INSUFFICIENT_INVENTORY", "tồn kho không đủ cho lệnh này")
    }
}

pub fn risk_allowed(c: &GateInput) -> GateVerdict {
    // §108: phải nói ĐÚNG nguyên nhân, không nói chung chung.
    if c.risk.daily_loss_breached {
        return no("DAILY_LOSS_LIMIT", "đã chạm hạn mức lỗ ngày");
    }
    if c.risk.cooldown_active {
        return no("COOLDOWN", "đang trong thời gian chờ sau lệnh thua");
    }
    if c.risk.breaker_active && c.risk.breaker_class == Some(BreakerClass::Operational) {
        return no(
            "CIRCUIT_BREAKER",
            "breaker vận hành đang bật (drawdown/chuỗi thua)",
        );
    }
    GateVerdict::pass()
}

pub fn economics_valid(c: &GateInput) -> GateVerdict {
    if c.economics.valid && c.economics.planned_target_bps >= c.economics.required_target_bps {
        GateVerdict::pass()
    } else {
        no(
            "INSUFFICIENT_ECONOMIC_EDGE",
            format!(
                "cần {:.0} bps, kế hoạch {:.0} bps{}",
                c.economics.required_target_bps,
                c.economics.planned_target_bps,
                if c.economics.valid {
                    ""
                } else {
                    " (kinh tế không hợp lệ)"
                }
            ),
        )
    }
}

pub fn exit_readiness(c: &GateInput) -> GateVerdict {
    if c.exit_readiness.ready {
        GateVerdict::pass()
    } else {
        no("EXIT_NOT_READY", "chưa bảo đảm thoát được vị thế")
    }
}

pub fn no_circuit_breaker(c: &GateInput) -> GateVerdict {
    if c.risk.breaker_active {
        no("CIRCUIT_BREAKER", "circuit breaker đang bật")
    } else {
        GateVerdict::pass()
    }
}

/// 7 cổng CHỈ áp cho ENTRY — đúng thứ tự chèn của `entryGates` bên TS.
pub fn entry_gates() -> Vec<GateEntry> {
    vec![
        ("regimeAllowed", regime_allowed as GateFn),
        ("capitalAllowed", capital_allowed),
        ("inventoryAllowed", inventory_allowed),
        ("riskAllowed", risk_allowed),
        ("economicsValid", economics_valid),
        ("exitReadiness", exit_readiness),
        ("noCircuitBreaker", no_circuit_breaker),
    ]
}

/// Ma trận §68. Thứ tự cổng trong mảng = thứ tự kiểm; lần từ chối ĐẦU TIÊN thắng.
pub fn gates_for(intent_type: IntentType) -> Vec<GateEntry> {
    match intent_type {
        // 14 chung + 7 riêng = 21 (§68)
        IntentType::Entry => {
            let mut g = common_gates();
            g.extend(entry_gates());
            g
        }
        // chỉ thêm cổng kinh tế (chốt lời chủ động vẫn phải có lãi) ⇒ 15.
        // Hàng `Circuit breaker` của TARGET (Part D dòng 5144) nằm ở khối cuối `run_gates`:
        // INTEGRITY chặn, OPERATIONAL KHÔNG chặn (B4 FIX).
        IntentType::TargetExit => {
            let mut g = common_gates();
            g.push(("economicsValid", economics_valid as GateFn));
            g
        }
        // KHÔNG cổng kinh tế/regime/hạn mức lỗ ngày: một vị thế đang lỗ vẫn phải thoát được (Part D).
        // Impact/lệch feed: KHÔNG bỏ — PROTECTIVE nới trần × hệ số, TRAIL giữ trần đầy đủ (dòng 5127-5128);
        // gas chỉ giữ "còn ETH trả phí không". Chỉ cổng toàn vẹn (INTEGRITY) mới chặn được (cuối `run_gates`).
        IntentType::TrailExit | IntentType::ProtectiveExit => exit_gate_list(),
    }
}

/// Giai đoạn chạy cổng: `Preliminary` (bước 9, chưa mô phỏng) | `Final` (bước 18, đã mô phỏng).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatePhase {
    Preliminary,
    Final,
}

/// Cổng phụ thuộc kết quả mô phỏng ⇒ chỉ áp ở lần kiểm CUỐI (bước 18).
const SIMULATION_DEPENDENT: [&str; 1] = ["simulationSuccess"];

/// Một cổng bị từ chối, kèm TÊN cổng đã từ chối (bản TS gộp tên vào `detail`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateFailure {
    pub name: &'static str,
    pub code: &'static str,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateRunResult {
    pub ok: bool,
    pub failed: Vec<GateFailure>,
    pub passed: Vec<&'static str>,
}

pub fn run_gates(intent_type: IntentType, ctx: &GateInput, phase: GatePhase) -> GateRunResult {
    let mut failed: Vec<GateFailure> = Vec::new();
    let mut passed: Vec<&'static str> = Vec::new();
    for (name, f) in gates_for(intent_type) {
        if phase == GatePhase::Preliminary && SIMULATION_DEPENDENT.contains(&name) {
            continue;
        }
        let v = f(ctx);
        if v.ok {
            passed.push(name);
        } else {
            failed.push(GateFailure {
                name,
                // Cổng luôn trả mã khi từ chối; `GATE_FAILED` là lưới an toàn để KHÔNG có nhánh im lặng.
                code: v.code.unwrap_or("GATE_FAILED"),
                detail: format!("{name}: {}", v.detail),
            });
        }
    }
    // Part D dòng 5144 (hàng `Circuit breaker`, cột TARGET/TRAIL/PROTECTIVE): lớp **INTEGRITY** chặn CẢ BA
    // loại thoát (*"INTEGRITY class blocks"*, §89 dòng 2657-2660) — và phải chặn NGAY Ở CỔNG (trước bước
    // approve/ký/phát). Lớp **OPERATIONAL** KHÔNG chặn loại nào trong ba; chỉ ENTRY bị chặn (xử ở `riskAllowed`).
    let integrity_blocks_exits = intent_type.is_exit()
        && ctx.risk.breaker_class == Some(BreakerClass::Integrity)
        && ctx.risk.breaker_active;
    if integrity_blocks_exits {
        // Breaker toàn vẹn chặn được cả lệnh thoát ⇒ phải có MÃ LÝ DO để tầng trên ghi log/alert.
        failed.push(GateFailure {
            name: "circuitBreakerIntegrity",
            code: "CIRCUIT_BREAKER_INTEGRITY",
            detail: "breaker toàn vẹn (INTEGRITY) đang bật: chặn tất cả, kể cả lệnh thoát"
                .to_string(),
        });
    }
    GateRunResult {
        ok: failed.is_empty(),
        failed,
        passed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloy::primitives::address;

    pub(crate) const POOL: Address = address!("0x641C00A822e8b671738d32a431a4Fb6074E5c79d");

    pub(crate) fn q() -> QuoteInput {
        QuoteInput {
            pool: POOL,
            fee: 500,
            amount_out: 1_442_728_696_004_279u128,
            gas_estimate: 94_169u128,
            age_ms: 100,
            liquidity: 435_709_630_435_164_000u128,
            price_impact_bps: 5.0,
            feed_quote_deviation_bps: 3.0,
        }
    }

    /// Nền hợp lệ: MỌI cổng ENTRY cho qua (đúng bộ số của `gates.test.ts`).
    pub(crate) fn base() -> GateInput {
        GateInput {
            intent_type: IntentType::Entry,
            side: Side::Buy,
            amount_in_raw: 3_700_000u128,
            quote: Some(q()),
            tokens_allowed: true,
            target_in_allowlist: true,
            value_zero: true,
            gas: GasState { ready: true },
            gas_cost_bps: 14.0,
            slippage: Slippage {
                requested_bps: 50.0,
                max_bps: 100.0,
            },
            simulation: Simulation {
                attempted: true,
                ok: true,
            },
            duplicate: false,
            pending_tx: false,
            risk: RiskFlags {
                breaker_active: false,
                breaker_class: None,
                daily_loss_breached: false,
                cooldown_active: false,
            },
            regime_allowed: true,
            capital: CapitalState {
                deployable_usd: 3.91,
                notional_usd: 3.7,
                min_order_usd: 3.0,
                min_viable_usd: 3.0,
            },
            inventory: InventoryState { enough: true },
            economics: EconomicsState {
                required_target_bps: 129.0,
                planned_target_bps: 150.0,
                valid: true,
            },
            exit_readiness: ExitReadinessState { ready: true },
            limits: GateLimits {
                max_quote_age_ms: 5_000,
                max_price_impact_bps: 50.0,
                max_feed_deviation_bps: 100.0,
                max_gas_bps_of_notional: 100.0,
                min_net_profit_bps: 30.0,
                max_price_impact_bps_protective: 150.0,
                max_feed_deviation_bps_protective: 300.0,
            },
        }
    }

    fn names(t: IntentType) -> Vec<&'static str> {
        gates_for(t).into_iter().map(|(n, _)| n).collect()
    }

    #[test]
    fn ma_tran_68_so_cong_dung_21_15_14() {
        assert_eq!(gates_for(IntentType::Entry).len(), 21, "ENTRY = 14 + 7");
        assert_eq!(
            gates_for(IntentType::TargetExit).len(),
            15,
            "TARGET = 14 + economicsValid"
        );
        for t in [IntentType::TrailExit, IntentType::ProtectiveExit] {
            assert_eq!(gates_for(t).len(), 14, "{} = 14 cổng chung", t.as_str());
        }
    }

    #[test]
    fn target_co_hai_mot_khong_co_exit_readiness() {
        let n = names(IntentType::TargetExit);
        assert!(n.contains(&"economicsValid"));
        assert!(n.contains(&"quoteValid"));
        assert!(!n.contains(&"exitReadiness"));
        assert!(!n.contains(&"regimeAllowed"));
        assert!(!n.contains(&"riskAllowed"));
    }

    #[test]
    fn exit_giu_impact_va_feed_doi_gas_allowed_thanh_gas_reserve_ok() {
        for t in [IntentType::TrailExit, IntentType::ProtectiveExit] {
            let n = names(t);
            assert!(!n.contains(&"economicsValid"), "{}", t.as_str());
            assert!(!n.contains(&"regimeAllowed"), "{}", t.as_str());
            assert!(!n.contains(&"riskAllowed"), "{}", t.as_str());
            assert!(n.contains(&"simulationSuccess"), "{}", t.as_str());
            assert!(!n.contains(&"gasAllowed"), "{}", t.as_str());
            assert!(n.contains(&"priceImpactValid"), "{}", t.as_str());
            assert!(n.contains(&"feedQuoteDeviationValid"), "{}", t.as_str());
            assert!(n.contains(&"gasReserveOk"), "{}", t.as_str());
            assert!(n.contains(&"quoteValid"), "{}", t.as_str());
        }
    }

    #[test]
    fn entry_va_target_giu_du_ba_cong_chi_phi_chat_luong() {
        for t in [IntentType::Entry, IntentType::TargetExit] {
            let n = names(t);
            assert!(n.contains(&"gasAllowed"), "{}", t.as_str());
            assert!(n.contains(&"priceImpactValid"), "{}", t.as_str());
            assert!(n.contains(&"feedQuoteDeviationValid"), "{}", t.as_str());
            assert!(!n.contains(&"gasReserveOk"), "{}", t.as_str());
        }
    }

    #[test]
    fn thu_tu_cong_dung_nhu_oracle() {
        // Thứ tự quyết định "lần từ chối đầu tiên thắng" ⇒ khoá lại thành dữ liệu.
        assert_eq!(
            names(IntentType::Entry),
            vec![
                "validData",
                "quoteValid",
                "routeValid",
                "tokenAllowed",
                "gasAllowed",
                "liquidityValid",
                "priceImpactValid",
                "slippageValid",
                "feedQuoteDeviationValid",
                "simulationSuccess",
                "noDuplicate",
                "noPendingTx",
                "targetAllowed",
                "valueZero",
                "regimeAllowed",
                "capitalAllowed",
                "inventoryAllowed",
                "riskAllowed",
                "economicsValid",
                "exitReadiness",
                "noCircuitBreaker",
            ]
        );
    }

    #[test]
    fn protective_khong_bi_chot_loi_nhuan_bat_buoc() {
        let mut c = base();
        c.intent_type = IntentType::ProtectiveExit;
        c.economics = EconomicsState {
            required_target_bps: 9999.0,
            planned_target_bps: 0.0,
            valid: false,
        };
        assert!(run_gates(IntentType::ProtectiveExit, &c, GatePhase::Final).ok);
    }

    #[test]
    fn entry_bi_chan_khi_nguong_can_lon_hon_bien_do_ke_hoach() {
        let mut c = base();
        c.economics = EconomicsState {
            required_target_bps: 219.0,
            planned_target_bps: 121.0,
            valid: true,
        };
        let r = run_gates(IntentType::Entry, &c, GatePhase::Final);
        assert!(!r.ok);
        assert!(r
            .failed
            .iter()
            .any(|f| f.code == "INSUFFICIENT_ECONOMIC_EDGE"));
    }

    #[test]
    fn hoi_quy_exit_khong_bi_chan_vi_gas_dat() {
        for t in [IntentType::TrailExit, IntentType::ProtectiveExit] {
            let mut c = base();
            c.intent_type = t;
            c.gas_cost_bps = 250.0;
            let r = run_gates(t, &c, GatePhase::Final);
            assert!(
                !r.failed.iter().any(|f| f.code == "GAS_TOO_EXPENSIVE"),
                "{} gas đắt",
                t.as_str()
            );
            assert!(r.ok, "{}", t.as_str());
        }
    }

    #[test]
    fn hoi_quy_exit_van_bi_chan_khi_thoat_vo_nghia() {
        for t in [IntentType::TrailExit, IntentType::ProtectiveExit] {
            let mut starved = base();
            starved.intent_type = t;
            starved.gas = GasState { ready: false };
            let r = run_gates(t, &starved, GatePhase::Final);
            assert!(r.failed.iter().any(|f| f.code == "GAS_STARVED"));
            assert!(!r.ok);

            let mut stale = base();
            stale.intent_type = t;
            stale.quote = Some(QuoteInput {
                age_ms: 9_000,
                ..q()
            });
            let r2 = run_gates(t, &stale, GatePhase::Final);
            assert!(r2.failed.iter().any(|f| f.code == "STALE_QUOTE"));

            let mut sim = base();
            sim.intent_type = t;
            sim.simulation = Simulation {
                attempted: true,
                ok: false,
            };
            let r3 = run_gates(t, &sim, GatePhase::Final);
            assert!(r3.failed.iter().any(|f| f.code == "SIMULATION_FAILED"));
        }
    }

    #[test]
    fn hoi_quy_exit_binh_thuong_van_di_qua() {
        for t in [IntentType::TrailExit, IntentType::ProtectiveExit] {
            let mut c = base();
            c.intent_type = t;
            c.side = Side::Sell;
            let r = run_gates(t, &c, GatePhase::Final);
            assert!(r.ok, "{}: {:?}", t.as_str(), r.failed);
        }
    }

    #[test]
    fn breaker_operational_chan_entry_khong_chan_protective() {
        let mut c = base();
        c.risk = RiskFlags {
            breaker_active: true,
            breaker_class: Some(BreakerClass::Operational),
            daily_loss_breached: false,
            cooldown_active: false,
        };
        assert!(!run_gates(IntentType::Entry, &c, GatePhase::Final).ok);
        assert!(run_gates(IntentType::ProtectiveExit, &c, GatePhase::Final).ok);
    }

    #[test]
    fn breaker_integrity_chan_ca_exit_voi_ma_rieng() {
        let mut c = base();
        c.risk = RiskFlags {
            breaker_active: true,
            breaker_class: Some(BreakerClass::Integrity),
            daily_loss_breached: false,
            cooldown_active: false,
        };
        assert!(!run_gates(IntentType::Entry, &c, GatePhase::Final).ok);
        for t in [
            IntentType::TargetExit,
            IntentType::TrailExit,
            IntentType::ProtectiveExit,
        ] {
            let r = run_gates(t, &c, GatePhase::Final);
            assert!(!r.ok, "{}", t.as_str());
            assert!(r
                .failed
                .iter()
                .any(|f| f.code == "CIRCUIT_BREAKER_INTEGRITY"));
        }
    }

    #[test]
    fn tung_cong_don_le_bao_dung_ma() {
        struct Case {
            name: &'static str,
            over: Box<dyn Fn(&mut GateInput)>,
            code: &'static str,
        }
        let cases: Vec<Case> = vec![
            Case {
                name: "quote cũ",
                over: Box::new(|c| {
                    c.quote = Some(QuoteInput {
                        age_ms: 9_000,
                        ..q()
                    })
                }),
                code: "STALE_QUOTE",
            },
            Case {
                name: "không có quote",
                over: Box::new(|c| c.quote = None),
                code: "QUOTE_ERROR",
            },
            Case {
                name: "pool rỗng",
                over: Box::new(|c| {
                    c.quote = Some(QuoteInput {
                        liquidity: 0,
                        ..q()
                    })
                }),
                code: "ZERO_LIQUIDITY",
            },
            Case {
                name: "gas đắt",
                over: Box::new(|c| c.gas_cost_bps = 250.0),
                code: "GAS_TOO_EXPENSIVE",
            },
            Case {
                name: "hết gas",
                over: Box::new(|c| c.gas = GasState { ready: false }),
                code: "GAS_STARVED",
            },
            Case {
                name: "impact cao",
                over: Box::new(|c| {
                    c.quote = Some(QuoteInput {
                        price_impact_bps: 80.0,
                        ..q()
                    })
                }),
                code: "PRICE_IMPACT_TOO_HIGH",
            },
            Case {
                name: "slippage cao",
                over: Box::new(|c| {
                    c.slippage = Slippage {
                        requested_bps: 200.0,
                        max_bps: 100.0,
                    }
                }),
                code: "SLIPPAGE_TOO_HIGH",
            },
            Case {
                name: "lệch feed",
                over: Box::new(|c| {
                    c.quote = Some(QuoteInput {
                        feed_quote_deviation_bps: 400.0,
                        ..q()
                    })
                }),
                code: "FEED_QUOTE_DEVIATION",
            },
            Case {
                name: "chưa mô phỏng",
                over: Box::new(|c| {
                    c.simulation = Simulation {
                        attempted: false,
                        ok: false,
                    }
                }),
                code: "SIMULATION_NOT_RUN",
            },
            Case {
                name: "mô phỏng lỗi",
                over: Box::new(|c| {
                    c.simulation = Simulation {
                        attempted: true,
                        ok: false,
                    }
                }),
                code: "SIMULATION_FAILED",
            },
            Case {
                name: "trùng intent",
                over: Box::new(|c| c.duplicate = true),
                code: "DUPLICATE_INTENT",
            },
            Case {
                name: "đang có tx",
                over: Box::new(|c| c.pending_tx = true),
                code: "PENDING_TX_EXISTS",
            },
            Case {
                name: "token lạ",
                over: Box::new(|c| c.tokens_allowed = false),
                code: "TOKEN_NOT_ALLOWED",
            },
            Case {
                name: "đích lạ",
                over: Box::new(|c| c.target_in_allowlist = false),
                code: "TARGET_NOT_ALLOWED",
            },
            Case {
                name: "value != 0",
                over: Box::new(|c| c.value_zero = false),
                code: "VALUE_NOT_ZERO",
            },
            Case {
                name: "vốn thấp",
                over: Box::new(|c| {
                    c.capital = CapitalState {
                        deployable_usd: 1.0,
                        notional_usd: 1.0,
                        min_order_usd: 3.0,
                        min_viable_usd: 3.0,
                    }
                }),
                code: "CAPITAL_TOO_LOW",
            },
            Case {
                name: "hết tồn kho",
                over: Box::new(|c| c.inventory = InventoryState { enough: false }),
                code: "INSUFFICIENT_INVENTORY",
            },
            Case {
                name: "regime chặn",
                over: Box::new(|c| c.regime_allowed = false),
                code: "REGIME_BLOCKED",
            },
            Case {
                name: "cooldown",
                over: Box::new(|c| {
                    c.risk = RiskFlags {
                        breaker_active: false,
                        breaker_class: None,
                        daily_loss_breached: false,
                        cooldown_active: true,
                    }
                }),
                code: "COOLDOWN",
            },
            Case {
                name: "lỗ ngày",
                over: Box::new(|c| {
                    c.risk = RiskFlags {
                        breaker_active: false,
                        breaker_class: None,
                        daily_loss_breached: true,
                        cooldown_active: false,
                    }
                }),
                code: "DAILY_LOSS_LIMIT",
            },
            Case {
                name: "exit chưa sẵn",
                over: Box::new(|c| c.exit_readiness = ExitReadinessState { ready: false }),
                code: "EXIT_NOT_READY",
            },
            Case {
                name: "amountIn 0",
                over: Box::new(|c| c.amount_in_raw = 0),
                code: "INVALID_INTENT",
            },
        ];
        assert_eq!(cases.len(), 22, "22 ca đơn lẻ như bản TS");
        for case in cases {
            let mut c = base();
            (case.over)(&mut c);
            let r = run_gates(IntentType::Entry, &c, GatePhase::Final);
            assert!(!r.ok, "{} phải bị từ chối", case.name);
            assert!(
                r.failed.iter().any(|f| f.code == case.code),
                "{}: thực tế {:?}",
                case.name,
                r.failed.iter().map(|f| f.code).collect::<Vec<_>>()
            );
            // Mã lý do PHẢI nói đúng nguyên nhân đầu tiên theo thứ tự cổng (không nói chung chung).
            assert_eq!(r.failed[0].code, case.code, "{}: mã đầu tiên", case.name);
        }
    }

    #[test]
    fn ca_hop_le_di_qua_het_21_cong() {
        let r = run_gates(IntentType::Entry, &base(), GatePhase::Final);
        assert!(r.failed.is_empty(), "{:?}", r.failed);
        assert!(r.ok);
        assert_eq!(r.passed.len(), 21);
    }

    // ── SỬA 1 — Part D dòng 5127-5128: impact/feed NỚI cho PROTECTIVE, đầy đủ cho TRAIL ──

    fn prot(over: impl Fn(&mut GateInput)) -> GateInput {
        let mut c = base();
        c.intent_type = IntentType::ProtectiveExit;
        c.side = Side::Sell;
        over(&mut c);
        c
    }

    #[test]
    fn protective_impact_trong_khoang_noi_thi_qua() {
        let c = prot(|c| {
            c.quote = Some(QuoteInput {
                price_impact_bps: 60.0,
                ..q()
            })
        });
        let r = run_gates(IntentType::ProtectiveExit, &c, GatePhase::Final);
        assert!(r.ok, "{:?}", r.failed);
        assert!(r.passed.contains(&"priceImpactValid"));
        // đúng biên max×mult = 150 cũng đi qua (biên <=)
        let edge = prot(|c| {
            c.quote = Some(QuoteInput {
                price_impact_bps: 150.0,
                ..q()
            })
        });
        assert!(run_gates(IntentType::ProtectiveExit, &edge, GatePhase::Final).ok);
    }

    #[test]
    fn protective_impact_vuot_tran_noi_thi_chan() {
        let c = prot(|c| {
            c.quote = Some(QuoteInput {
                price_impact_bps: 150.5,
                ..q()
            })
        });
        let r = run_gates(IntentType::ProtectiveExit, &c, GatePhase::Final);
        assert!(!r.ok);
        assert!(r.failed.iter().any(|f| f.code == "PRICE_IMPACT_TOO_HIGH"));
    }

    #[test]
    fn protective_feed_trong_khoang_noi_thi_qua_vuot_thi_chan() {
        let inside = prot(|c| {
            c.quote = Some(QuoteInput {
                feed_quote_deviation_bps: 110.0,
                ..q()
            })
        });
        let r = run_gates(IntentType::ProtectiveExit, &inside, GatePhase::Final);
        assert!(r.ok);
        assert!(r.passed.contains(&"feedQuoteDeviationValid"));
        // đúng biên 300 = 100 × 3 đi qua (biên <=); 301 bị chặn
        let edge = prot(|c| {
            c.quote = Some(QuoteInput {
                feed_quote_deviation_bps: 300.0,
                ..q()
            })
        });
        assert!(run_gates(IntentType::ProtectiveExit, &edge, GatePhase::Final).ok);
        let over = prot(|c| {
            c.quote = Some(QuoteInput {
                feed_quote_deviation_bps: 301.0,
                ..q()
            })
        });
        let ro = run_gates(IntentType::ProtectiveExit, &over, GatePhase::Final);
        assert!(!ro.ok);
        assert!(ro.failed.iter().any(|f| f.code == "FEED_QUOTE_DEVIATION"));
    }

    #[test]
    fn trail_giu_tran_day_du() {
        let mut c = base();
        c.intent_type = IntentType::TrailExit;
        c.side = Side::Sell;
        c.quote = Some(QuoteInput {
            price_impact_bps: 60.0,
            feed_quote_deviation_bps: 110.0,
            ..q()
        });
        let r = run_gates(IntentType::TrailExit, &c, GatePhase::Final);
        assert!(!r.ok);
        let codes: Vec<&str> = r.failed.iter().map(|f| f.code).collect();
        assert!(codes.contains(&"PRICE_IMPACT_TOO_HIGH"));
        assert!(codes.contains(&"FEED_QUOTE_DEVIATION"));

        let mut at_cap = c.clone();
        at_cap.quote = Some(QuoteInput {
            price_impact_bps: 50.0,
            feed_quote_deviation_bps: 100.0,
            ..q()
        });
        assert!(
            run_gates(IntentType::TrailExit, &at_cap, GatePhase::Final).ok,
            "{:?}",
            run_gates(IntentType::TrailExit, &at_cap, GatePhase::Final).failed
        );
    }

    #[test]
    fn tran_noi_do_tang_goi_tinh_doi_limits_la_doi_hanh_vi() {
        let c = prot(|c| {
            c.quote = Some(QuoteInput {
                price_impact_bps: 60.0,
                ..q()
            });
            c.limits.max_price_impact_bps_protective = 50.0;
            c.limits.max_feed_deviation_bps_protective = 100.0;
        });
        let r = run_gates(IntentType::ProtectiveExit, &c, GatePhase::Final);
        assert!(!r.ok);
        assert!(r.failed.iter().any(|f| f.code == "PRICE_IMPACT_TOO_HIGH"));
    }

    #[test]
    fn entry_khong_huong_khoang_noi_cua_protective() {
        let mut c = base();
        c.quote = Some(QuoteInput {
            price_impact_bps: 60.0,
            feed_quote_deviation_bps: 110.0,
            ..q()
        });
        let r = run_gates(IntentType::Entry, &c, GatePhase::Final);
        assert!(!r.ok);
        let codes: Vec<&str> = r.failed.iter().map(|f| f.code).collect();
        assert!(codes.contains(&"PRICE_IMPACT_TOO_HIGH"));
        assert!(codes.contains(&"FEED_QUOTE_DEVIATION"));
    }

    #[test]
    fn giai_doan_preliminary_bo_qua_cong_mo_phong() {
        let mut c = base();
        c.simulation = Simulation {
            attempted: false,
            ok: false,
        };
        // Bước 9 chưa mô phỏng ⇒ cổng mô phỏng được BỎ QUA (không đỏ).
        let pre = run_gates(IntentType::Entry, &c, GatePhase::Preliminary);
        assert!(pre.ok, "{:?}", pre.failed);
        assert!(!pre.passed.contains(&"simulationSuccess"));
        assert_eq!(pre.passed.len(), 20);
        // Bước 18 đã mô phỏng ⇒ cổng ÁP, và đỏ đúng mã.
        let fin = run_gates(IntentType::Entry, &c, GatePhase::Final);
        assert!(!fin.ok);
        assert!(fin.failed.iter().any(|f| f.code == "SIMULATION_NOT_RUN"));
    }
}
