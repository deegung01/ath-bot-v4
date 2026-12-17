//! Circuit breaker + hạn mức rủi ro (§89-92). **HAI LỚP**, phân biệt bằng hậu quả:
//!  - `OPERATIONAL`: chặn mở lệnh MỚI, nhưng vẫn cho PROTECTIVE/TRAIL exit chạy (thoát danh nghĩa).
//!  - `INTEGRITY`:   chặn TẤT CẢ, kể cả thoát — vì dữ liệu/trạng thái không đáng tin.
//!
//! Hàm **THUẦN**; trạng thái do tầng trên giữ. Port NGUYÊN từ `argx/src/engine/breaker.ts` (oracle, chỉ đọc).

use crate::gates::IntentType;
use crate::tier::Tier;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakerClass {
    Integrity,
    Operational,
}

impl BreakerClass {
    pub fn as_str(self) -> &'static str {
        match self {
            BreakerClass::Integrity => "INTEGRITY",
            BreakerClass::Operational => "OPERATIONAL",
        }
    }
}

/// Mã kích breaker (§89) — mirror `BREAKER` của bản TS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BreakerCode {
    DailyLossLimit,
    DrawdownSoft,
    DrawdownHard,
    DrawdownEmergency,
    MaxConsecutiveLosses,
    UnknownTxState,
    BalanceMismatch,
    DataInvalid,
    DuplicateExecution,
}

impl BreakerCode {
    pub fn as_str(self) -> &'static str {
        match self {
            BreakerCode::DailyLossLimit => "DAILY_LOSS_LIMIT",
            BreakerCode::DrawdownSoft => "DRAWDOWN_SOFT",
            BreakerCode::DrawdownHard => "DRAWDOWN_HARD",
            BreakerCode::DrawdownEmergency => "DRAWDOWN_EMERGENCY",
            BreakerCode::MaxConsecutiveLosses => "MAX_CONSECUTIVE_LOSSES",
            BreakerCode::UnknownTxState => "UNKNOWN_TX_STATE",
            BreakerCode::BalanceMismatch => "BALANCE_MISMATCH",
            BreakerCode::DataInvalid => "DATA_INVALID",
            BreakerCode::DuplicateExecution => "DUPLICATE_EXECUTION",
        }
    }

    /// Mọi mã kích breaker theo thứ tự khai của bản TS (dùng cho test khoá bất biến phân lớp).
    pub const ALL: [BreakerCode; 9] = [
        BreakerCode::DailyLossLimit,
        BreakerCode::DrawdownSoft,
        BreakerCode::DrawdownHard,
        BreakerCode::DrawdownEmergency,
        BreakerCode::MaxConsecutiveLosses,
        BreakerCode::UnknownTxState,
        BreakerCode::BalanceMismatch,
        BreakerCode::DataInvalid,
        BreakerCode::DuplicateExecution,
    ];
}

/// Mã thuộc lớp **INTEGRITY** ("thế giới không đáng tin") — còn lại là OPERATIONAL.
const INTEGRITY_CODES: [BreakerCode; 4] = [
    BreakerCode::UnknownTxState,
    BreakerCode::BalanceMismatch,
    BreakerCode::DataInvalid,
    BreakerCode::DuplicateExecution,
];

pub fn breaker_class(code: BreakerCode) -> BreakerClass {
    if INTEGRITY_CODES.contains(&code) {
        BreakerClass::Integrity
    } else {
        BreakerClass::Operational
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreakerState {
    pub active: bool,
    pub code: Option<BreakerCode>,
    pub cls: Option<BreakerClass>,
    pub since_ms: Option<i64>,
    pub detail: String,
}

/// Trạng thái nghỉ (không breaker nào bật).
pub const BREAKER_IDLE: BreakerState = BreakerState {
    active: false,
    code: None,
    cls: None,
    since_ms: None,
    detail: String::new(),
};

pub fn trip(code: BreakerCode, detail: impl Into<String>, now_ms: i64) -> BreakerState {
    BreakerState {
        active: true,
        code: Some(code),
        cls: Some(breaker_class(code)),
        since_ms: Some(now_ms),
        detail: detail.into(),
    }
}

/// Breaker có chặn intent này không? — ma trận Part D (spec dòng 5135-5144) + §89 (dòng 2655-2663):
///
///  - **INTEGRITY**: chặn **TẤT CẢ** — `block ALL trading including exits` (§89 dòng 2657-2660);
///    cột `Circuit breaker` của Part D dòng 5144 ghi cho TARGET/TRAIL/PROTECTIVE: *"INTEGRITY class blocks"*.
///  - **OPERATIONAL**: chặn **MỚI ENTRY**; với TARGET/TRAIL/PROTECTIVE thì *"OPERATIONAL class allows with
///    valid quote + simulation"* (Part D dòng 5144) / *"entries blocked; exits still allowed"* (§89 dòng 2661-2663).
///
/// **B4 FIX (P7):** bản TS cũ trả `true` cho cả `TARGET_EXIT` ở lớp OPERATIONAL ⇒ chặn OAN một lệnh THOÁT
/// (chốt lời) bằng luật chỉ nhằm hạn chế rủi ro MỚI — trái thẳng dòng 5146: *"risk-REDUCING exits must never
/// be blocked by rules whose purpose is to limit NEW risk. Otherwise a losing position can become unsellable."*
/// Ba lệnh thoát (TARGET/TRAIL/PROTECTIVE) đi qua cổng kinh tế + cổng toàn vẹn (quote/simulation) như cũ.
pub fn breaker_blocks(state: &BreakerState, intent_type: IntentType) -> bool {
    if !state.active {
        return false;
    }
    if state.cls == Some(BreakerClass::Integrity) {
        return true;
    }
    intent_type == IntentType::Entry
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RiskLimits {
    pub daily_loss_limit_bps: f64,
    pub drawdown_soft_bps: f64,
    pub drawdown_hard_bps: f64,
    pub drawdown_emergency_bps: f64,
    pub max_consecutive_losses: u32,
    pub cooldown_hours: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RiskInput {
    /// Vốn đầu ngày (UTC) và vốn hiện tại, cùng đơn vị USD.
    pub day_start_equity_usd: f64,
    pub current_equity_usd: f64,
    /// Đỉnh vốn từ trước tới nay (cho drawdown).
    pub peak_equity_usd: f64,
    pub consecutive_losses: u32,
    /// Lần đóng lệnh thua gần nhất (để tính cooldown).
    pub last_loss_at_ms: Option<i64>,
    pub now_ms: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RiskVerdict {
    pub daily_loss_bps: f64,
    pub drawdown_bps: f64,
    pub daily_loss_breached: bool,
    pub cooldown_active: bool,
    pub cooldown_remaining_ms: i64,
    pub trip: Option<BreakerCode>,
    pub detail: String,
}

/// Tỷ lệ sụt tính theo MẪU SỐ là vốn tham chiếu (vốn đầu ngày / đỉnh), không phải vốn hiện tại.
/// Kiểm chứng: vốn đầu ngày 25 → hiện tại 24,25 phải là 300 bps (0,75/25), không phải 309 bps (0,75/24,25).
fn drop_bps(reference: f64, current: f64) -> f64 {
    if reference <= 0.0 {
        0.0
    } else {
        ((reference - current) / reference) * 10_000.0
    }
}

/// Đánh giá §90-92. Trả về mức đo + có nên kích breaker không.
/// Thứ tự ưu tiên: khẩn cấp > cứng > mềm > lỗ ngày > chuỗi thua (mức nặng nhất thắng).
pub fn assess_risk(i: RiskInput, l: RiskLimits) -> RiskVerdict {
    let daily_loss_bps = drop_bps(i.day_start_equity_usd, i.current_equity_usd); // dương = lỗ
    let drawdown_bps = if i.peak_equity_usd > i.day_start_equity_usd {
        drop_bps(i.peak_equity_usd, i.current_equity_usd)
    } else {
        drop_bps(i.day_start_equity_usd, i.current_equity_usd)
    };
    let cooldown_ms = l.cooldown_hours * 3_600_000.0;
    let cooldown_remaining_ms = match i.last_loss_at_ms {
        None => 0,
        Some(t) => {
            let raw = t + cooldown_ms as i64 - i.now_ms;
            if raw > 0 {
                raw
            } else {
                0
            }
        }
    };
    let cooldown_active = cooldown_remaining_ms > 0;

    let mut trip: Option<BreakerCode> = None;
    let mut detail = "trong hạn mức".to_string();
    if drawdown_bps >= l.drawdown_emergency_bps {
        trip = Some(BreakerCode::DrawdownEmergency);
        detail = format!(
            "drawdown {:.0} bps >= khẩn cấp {}",
            drawdown_bps, l.drawdown_emergency_bps
        );
    } else if drawdown_bps >= l.drawdown_hard_bps {
        trip = Some(BreakerCode::DrawdownHard);
        detail = format!(
            "drawdown {:.0} bps >= cứng {}",
            drawdown_bps, l.drawdown_hard_bps
        );
    } else if drawdown_bps >= l.drawdown_soft_bps {
        trip = Some(BreakerCode::DrawdownSoft);
        detail = format!(
            "drawdown {:.0} bps >= mềm {}",
            drawdown_bps, l.drawdown_soft_bps
        );
    } else if daily_loss_bps >= l.daily_loss_limit_bps {
        trip = Some(BreakerCode::DailyLossLimit);
        detail = format!(
            "lỗ ngày {:.0} bps >= {}",
            daily_loss_bps, l.daily_loss_limit_bps
        );
    } else if i.consecutive_losses >= l.max_consecutive_losses {
        trip = Some(BreakerCode::MaxConsecutiveLosses);
        detail = format!(
            "{} lệnh thua liên tiếp >= {}",
            i.consecutive_losses, l.max_consecutive_losses
        );
    }

    RiskVerdict {
        daily_loss_bps,
        drawdown_bps,
        daily_loss_breached: daily_loss_bps >= l.daily_loss_limit_bps,
        cooldown_active,
        cooldown_remaining_ms,
        trip,
        detail,
    }
}

/// Hạn mức ghi đè theo tier (§J.2b): T1 có bps cao hơn nhưng phơi nhiễm USD thì không tăng.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RiskOverride {
    pub daily_loss_limit_bps: f64,
    pub max_consecutive_losses: u32,
    pub cooldown_hours: f64,
}

/// Ghi đè rủi ro theo tier — chỉ T1/T2 có (mirror `Partial<Record<'T1'|'T2', …>>` của bản TS).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RiskOverrides {
    pub t1: Option<RiskOverride>,
    pub t2: Option<RiskOverride>,
}

/// Hạn mức hiệu lực theo tier (§J.2b): T1 có bps cao hơn nhưng phơi nhiễm USD thì không tăng.
pub fn limits_for_tier(tier: Tier, base: RiskLimits, overrides: RiskOverrides) -> RiskLimits {
    let o = match tier {
        Tier::T1 => overrides.t1,
        Tier::T2 => overrides.t2,
        _ => None,
    };
    match o {
        Some(o) => RiskLimits {
            daily_loss_limit_bps: o.daily_loss_limit_bps,
            max_consecutive_losses: o.max_consecutive_losses,
            cooldown_hours: o.cooldown_hours,
            ..base
        },
        None => base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l() -> RiskLimits {
        RiskLimits {
            daily_loss_limit_bps: 300.0,
            drawdown_soft_bps: 500.0,
            drawdown_hard_bps: 1200.0,
            drawdown_emergency_bps: 1800.0,
            max_consecutive_losses: 3,
            cooldown_hours: 12.0,
        }
    }
    const NOW: i64 = 1_760_000_000_000;

    #[test]
    fn lo_ngay_tinh_theo_bps_25_usd_mat_075() {
        let v = assess_risk(
            RiskInput {
                day_start_equity_usd: 25.0,
                current_equity_usd: 24.25,
                peak_equity_usd: 25.0,
                consecutive_losses: 0,
                last_loss_at_ms: None,
                now_ms: NOW,
            },
            l(),
        );
        assert!(
            (v.daily_loss_bps - 300.0).abs() < 1e-9,
            "{}",
            v.daily_loss_bps
        );
        assert!(v.daily_loss_breached);
        assert_eq!(v.trip, Some(BreakerCode::DailyLossLimit));
    }

    #[test]
    fn drawdown_leo_thang_manh_nhat_thang() {
        // dayStart = current để CHỈ đo thang drawdown (nếu không sẽ lẫn sang cổng lỗ ngày)
        let at = |dd: f64| {
            let cur = 100.0 * (1.0 - dd / 10_000.0);
            assess_risk(
                RiskInput {
                    day_start_equity_usd: cur,
                    current_equity_usd: cur,
                    peak_equity_usd: 100.0,
                    consecutive_losses: 0,
                    last_loss_at_ms: None,
                    now_ms: NOW,
                },
                l(),
            )
            .trip
        };
        assert_eq!(at(400.0), None);
        assert_eq!(at(500.0), Some(BreakerCode::DrawdownSoft));
        assert_eq!(at(1200.0), Some(BreakerCode::DrawdownHard));
        assert_eq!(at(1800.0), Some(BreakerCode::DrawdownEmergency));
        assert_eq!(at(5000.0), Some(BreakerCode::DrawdownEmergency));
    }

    #[test]
    fn chuoi_thua_va_cooldown() {
        let v = assess_risk(
            RiskInput {
                day_start_equity_usd: 100.0,
                current_equity_usd: 100.0,
                peak_equity_usd: 100.0,
                consecutive_losses: 3,
                last_loss_at_ms: None,
                now_ms: NOW,
            },
            l(),
        );
        assert_eq!(v.trip, Some(BreakerCode::MaxConsecutiveLosses));

        let cd = assess_risk(
            RiskInput {
                day_start_equity_usd: 100.0,
                current_equity_usd: 100.0,
                peak_equity_usd: 100.0,
                consecutive_losses: 0,
                last_loss_at_ms: Some(NOW - 3_600_000),
                now_ms: NOW,
            },
            l(),
        );
        assert!(cd.cooldown_active);
        assert_eq!(cd.cooldown_remaining_ms, 11 * 3_600_000);

        let done = assess_risk(
            RiskInput {
                day_start_equity_usd: 100.0,
                current_equity_usd: 100.0,
                peak_equity_usd: 100.0,
                consecutive_losses: 0,
                last_loss_at_ms: Some(NOW - 13 * 3_600_000),
                now_ms: NOW,
            },
            l(),
        );
        assert!(!done.cooldown_active);
    }

    #[test]
    fn han_muc_theo_tier_t1_noi_bps_nhung_phoi_nhiem_usd_van_nho_hon_t2() {
        let t1 = limits_for_tier(
            Tier::T1,
            l(),
            RiskOverrides {
                t1: Some(RiskOverride {
                    daily_loss_limit_bps: 900.0,
                    max_consecutive_losses: 2,
                    cooldown_hours: 6.0,
                }),
                t2: None,
            },
        );
        assert_eq!(t1.daily_loss_limit_bps, 900.0);
        assert!((t1.daily_loss_limit_bps / 10_000.0) * 25.0 < (300.0 / 10_000.0) * 250.0);
        assert_eq!(
            limits_for_tier(Tier::T3, l(), RiskOverrides::default()).daily_loss_limit_bps,
            300.0
        );
        // T3/T4/T0 KHÔNG có ghi đè ⇒ giữ nguyên base (kể cả khi overrides có T1/T2).
        assert_eq!(
            limits_for_tier(
                Tier::T4,
                l(),
                RiskOverrides {
                    t1: Some(RiskOverride {
                        daily_loss_limit_bps: 900.0,
                        max_consecutive_losses: 2,
                        cooldown_hours: 6.0,
                    }),
                    t2: Some(RiskOverride {
                        daily_loss_limit_bps: 700.0,
                        max_consecutive_losses: 2,
                        cooldown_hours: 8.0,
                    }),
                }
            )
            .daily_loss_limit_bps,
            300.0
        );
        assert_eq!(
            limits_for_tier(
                Tier::T2,
                l(),
                RiskOverrides {
                    t1: None,
                    t2: Some(RiskOverride {
                        daily_loss_limit_bps: 700.0,
                        max_consecutive_losses: 2,
                        cooldown_hours: 8.0,
                    }),
                }
            )
            .daily_loss_limit_bps,
            700.0
        );
    }

    #[test]
    fn phan_lop_dung_ma() {
        assert_eq!(
            breaker_class(BreakerCode::UnknownTxState),
            BreakerClass::Integrity
        );
        assert_eq!(
            breaker_class(BreakerCode::BalanceMismatch),
            BreakerClass::Integrity
        );
        assert_eq!(
            breaker_class(BreakerCode::DataInvalid),
            BreakerClass::Integrity
        );
        assert_eq!(
            breaker_class(BreakerCode::DuplicateExecution),
            BreakerClass::Integrity
        );
        assert_eq!(
            breaker_class(BreakerCode::DailyLossLimit),
            BreakerClass::Operational
        );
        assert_eq!(
            breaker_class(BreakerCode::DrawdownHard),
            BreakerClass::Operational
        );
        // Mọi mã đều phải thuộc ĐÚNG MỘT lớp (không có mã "vùng mơ hồ").
        for c in BreakerCode::ALL {
            let cls = breaker_class(c);
            assert!(matches!(
                cls,
                BreakerClass::Integrity | BreakerClass::Operational
            ));
        }
    }

    #[test]
    fn b4_operational_chan_moi_entry_khong_chan_bat_ky_lenh_thoat_nao() {
        let op = trip(BreakerCode::DrawdownHard, "test", 0);
        assert!(breaker_blocks(&op, IntentType::Entry));
        assert!(!breaker_blocks(&op, IntentType::TargetExit));
        assert!(!breaker_blocks(&op, IntentType::TrailExit));
        assert!(!breaker_blocks(&op, IntentType::ProtectiveExit));
    }

    #[test]
    fn b4_integrity_chan_tat_ca_ke_ca_ba_loai_thoat() {
        let integ = trip(BreakerCode::BalanceMismatch, "test", 0);
        for t in [
            IntentType::Entry,
            IntentType::TargetExit,
            IntentType::TrailExit,
            IntentType::ProtectiveExit,
        ] {
            assert!(breaker_blocks(&integ, t), "{}", t.as_str());
        }
        assert!(!breaker_blocks(&BREAKER_IDLE, IntentType::Entry));
        assert!(!breaker_blocks(&BREAKER_IDLE, IntentType::TargetExit));
    }
}
