//! Tầng **ĐẦU CHU KỲ** — người TIÊU THỤ tier Part J.5 (§C12.2 hướng (A)) và khung thời gian theo tier.
//!
//! Vì sao module này tồn tại: bản TS có đủ logic streak (`nextTierState` + test) nhưng **không ai gọi** —
//! đường chạy chỉ gọi `resolveTier` trần ⇒ *"lên T1 ngay ở chu kỳ kế tiếp, không cần streak"*
//! (`argx/SPEC_CONFLICTS.md` §C12.2, hệ quả đã QUAN SÁT ĐƯỢC ngày 14/10). Hàm thuần mà không có consumer
//! thì vẫn là code chết: module này là chỗ ĐẦU CHU KỲ thật sự tiêu thụ hàm đó.
//!
//! Ba bất biến của §C12.2 + Part J.5:
//!  1. tier được TÍNH LẠI mỗi chu kỳ từ snapshot vốn, **nhưng** chiều LÊN CẤP chỉ xảy ra khi đã đủ
//!     `required_streak` (`TIER_UPGRADE_STREAK` = 12) chu kỳ LIÊN TIẾP đủ điều kiện;
//!  2. XUỐNG cấp áp dụng **tức thời** (an toàn trước);
//!  3. mỗi lần ĐỔI tier phát **đúng một** bản ghi `TIER_CHANGE` (from/to/vốn/streak) — và tier bị KHOÁ
//!     trong suốt chu kỳ (đổi giữa chu kỳ ⇒ `Err`, không im lặng).
//!
//! Kèm theo (cùng §C12.2): `TIMEFRAMES_T0` **không tồn tại trong spec §169** ⇒ giữ fallback sang khung của
//! T1, nhưng hạ mức log từ `WARN` xuống **`info`** để log không ồn MỖI chu kỳ ở T0.

use crate::tier::{
    allowed_timeframes, next_tier_state, Tier, TierChange, TierState, TierThresholds,
    TierTimeframeMap, Timeframe,
};

/// Mức log — dùng CHUNG cho bản ghi tier/khung thời gian (tầng gọi ánh xạ sang logger thật ở P9-4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    /// Chuyện bình thường, vẫn phải thấy được (không phải WARN — tránh ồn mỗi chu kỳ ở T0).
    Info,
    Warn,
}

impl LogLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            LogLevel::Info => "info",
            LogLevel::Warn => "warn",
        }
    }
}

/// Một bản ghi log đã dựng sẵn (hàm thuần: KHÔNG tự ghi ra đâu, tầng gọi mới ghi).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRecord {
    pub level: LogLevel,
    /// Tên sự kiện (grep được) — vd `TIER_CHANGE`.
    pub event: &'static str,
    pub line: String,
}

/// Tên sự kiện log của việc đổi tier (§C12.2 (iii)).
pub const EVENT_TIER_CHANGE: &str = "TIER_CHANGE";

/// Tên sự kiện log khi T0 phải dùng khung của T1 (`TIMEFRAMES_T0` thiếu trong spec §169).
pub const EVENT_T0_TIMEFRAME_FALLBACK: &str = "tier_t0_timeframe_fallback";

/// Tier ĐANG CÓ HIỆU LỰC trong một chu kỳ — khoá theo `cycle_id` để không đổi giữa chu kỳ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CycleTier {
    pub cycle_id: String,
    pub tier: Tier,
}

/// Lỗi: ai đó hỏi tier của chu kỳ KHÁC ⇒ đổi tier giữa chu kỳ (Part J.5: không được phép).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MidCycleTierChange {
    pub bound_cycle_id: String,
    pub requested_cycle_id: String,
    pub frozen_tier: Tier,
}

/// Kết quả ĐẦU CHU KỲ: trạng thái tier mới, tier dùng cho chu kỳ này, bản ghi đổi tier (nếu có) và log.
#[derive(Debug, Clone, PartialEq)]
pub struct CycleTierOutcome {
    /// Trạng thái tier mang sang chu kỳ sau (đã tính lại từ vốn chu kỳ này).
    pub state: TierState,
    /// Tier có hiệu lực TRONG chu kỳ này (khoá theo `cycle_id`).
    pub cycle: CycleTier,
    /// Bản ghi đổi tier — `None` = không đổi (KHÔNG log ồn mỗi chu kỳ).
    pub change: Option<TierChange>,
    /// Log phát ra ở đầu chu kỳ (hiện tại: đúng 1 dòng `TIER_CHANGE` khi có đổi tier).
    pub logs: Vec<LogRecord>,
}

/// ĐẦU CHU KỲ: tính lại tier từ vốn, áp luật streak (§C12.2) rồi KHOÁ tier cho chu kỳ này.
///
/// `required_streak` truyền vào (không hardcode) để tầng gọi dùng đúng `TIER_UPGRADE_STREAK` của config;
/// giá trị chốt của dự án là [`crate::tier::TIER_UPGRADE_STREAK`].
pub fn begin_cycle(
    prev: TierState,
    cycle_id: &str,
    deployable_usd: f64,
    thresholds: TierThresholds,
    required_streak: u32,
) -> CycleTierOutcome {
    let step = next_tier_state(prev, deployable_usd, thresholds, required_streak);
    let mut logs = Vec::new();
    if let Some(change) = step.change {
        logs.push(LogRecord {
            level: LogLevel::Info,
            event: EVENT_TIER_CHANGE,
            line: change.log_line(),
        });
    }
    CycleTierOutcome {
        state: step.state,
        cycle: CycleTier {
            cycle_id: cycle_id.to_string(),
            tier: step.state.tier,
        },
        change: step.change,
        logs,
    }
}

/// Tier dùng cho một chu kỳ — CHỈ trả khi đúng chu kỳ đã khoá; hỏi chu kỳ khác ⇒ `Err` (Part J.5:
/// *"không đổi tier giữa chu kỳ"*).
pub fn tier_frozen_for_cycle(
    bound: &CycleTier,
    cycle_id: &str,
) -> Result<Tier, MidCycleTierChange> {
    if bound.cycle_id == cycle_id {
        Ok(bound.tier)
    } else {
        Err(MidCycleTierChange {
            bound_cycle_id: bound.cycle_id.clone(),
            requested_cycle_id: cycle_id.to_string(),
            frozen_tier: bound.tier,
        })
    }
}

/// Khung thời gian dùng được ở tier hiện tại + mức log kèm theo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeframeResolution {
    pub timeframes: Vec<Timeframe>,
    /// `Info` khi phải dùng fallback T0 (chốt §C12.2: hạ `WARN` → `info`); `Warn` chỉ khi danh sách RỖNG.
    pub level: LogLevel,
    pub event: Option<&'static str>,
    pub note: String,
}

/// Khung thời gian theo tier, có FALLBACK cho T0 (spec §169 thiếu `TIMEFRAMES_T0`).
///
/// - T0 mà `TIMEFRAMES_T0` rỗng ⇒ dùng khung của T1, phát bản ghi mức **`info`** (không ồn mỗi chu kỳ);
/// - tier khác mà danh sách rỗng ⇒ mức `warn` (đó là cấu hình thiếu thật, §170 đòi phải biết);
/// - bình thường ⇒ không log.
pub fn resolve_timeframes(tier: Tier, map: &TierTimeframeMap) -> TimeframeResolution {
    let own = allowed_timeframes(tier, map);
    if !own.is_empty() {
        return TimeframeResolution {
            timeframes: own.to_vec(),
            level: LogLevel::Info,
            event: None,
            note: String::new(),
        };
    }
    if tier == Tier::T0 {
        return TimeframeResolution {
            timeframes: map.t1.clone(),
            level: LogLevel::Info,
            event: Some(EVENT_T0_TIMEFRAME_FALLBACK),
            note: "TIMEFRAMES_T0 không có trong spec §169 — dùng khung của T1 (fallback, mức info)"
                .to_string(),
        };
    }
    TimeframeResolution {
        timeframes: Vec::new(),
        level: LogLevel::Warn,
        event: Some("tier_timeframes_empty"),
        note: format!(
            "TIMEFRAMES_{} rỗng: tier này không có khung nào để chạy (§170)",
            tier.as_str()
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tier::{initial_tier_state, Timeframe, TIER_UPGRADE_STREAK};

    const TH: TierThresholds = TierThresholds {
        min_order_usd: 3.0,
        t1_max_usd: 25.0,
        t2_max_usd: 250.0,
        t3_max_usd: 2500.0,
    };

    fn map_with_t0(t0: Vec<Timeframe>) -> TierTimeframeMap {
        TierTimeframeMap {
            t0,
            t1: vec![Timeframe::M5, Timeframe::M15],
            t2: vec![Timeframe::M15, Timeframe::H1],
            t3: vec![Timeframe::H1, Timeframe::H4],
            t4: vec![Timeframe::H4, Timeframe::D1],
        }
    }

    /// §C12.2 (i): LÊN tier KHÔNG xảy ra trước 12 chu kỳ LIÊN TIẾP — và chu kỳ thứ 12 thì ĐỔI + có log.
    #[test]
    fn len_tier_can_du_12_chu_ky_lien_tiep_va_co_log_tier_change() {
        let mut state = initial_tier_state(3.91, TH); // T1 (ví hiện tại $3.91)
        assert_eq!(state.tier, Tier::T1);

        let mut changes = Vec::new();
        for i in 1..=11u32 {
            let out = begin_cycle(state, &format!("c{i}"), 100.0, TH, TIER_UPGRADE_STREAK);
            assert!(out.change.is_none(), "chu kỳ {i} CHƯA được lên tier");
            assert_eq!(out.cycle.tier, Tier::T1, "chu kỳ {i} vẫn ở T1");
            assert!(out.logs.is_empty(), "không đổi tier ⇒ KHÔNG log ồn");
            state = out.state;
        }
        let last = begin_cycle(state, "c12", 100.0, TH, TIER_UPGRADE_STREAK);
        let change = last.change.expect("chu kỳ 12 phải LÊN tier");
        assert_eq!(change.from, Tier::T1);
        assert_eq!(change.to, Tier::T2);
        assert_eq!(change.streak_cycles, 12);
        assert_eq!(last.cycle.tier, Tier::T2);
        assert_eq!(last.logs.len(), 1);
        let line = &last.logs[0].line;
        assert_eq!(last.logs[0].event, EVENT_TIER_CHANGE);
        assert!(line.starts_with("TIER_CHANGE "), "dòng log: {line}");
        assert!(line.contains("from=T1") && line.contains("to=T2"), "{line}");
        assert!(line.contains("capitalUsd=100.000000"), "{line}");
        assert!(line.contains("streakCycles=12"), "{line}");
        changes.push(change);
        assert_eq!(changes.len(), 1);
    }

    /// §C12.2 (ii): XUỐNG tier áp dụng TỨC THỜI (kể cả đang có streak) — và có log.
    #[test]
    fn xuong_tier_ap_dung_tuc_thoi() {
        let state = TierState {
            tier: Tier::T2,
            upgrade_streak: 9,
        };
        let out = begin_cycle(state, "c-down", 4.0, TH, TIER_UPGRADE_STREAK);
        assert_eq!(out.cycle.tier, Tier::T1);
        let change = out.change.expect("xuống tier phải có bản ghi");
        assert_eq!(change.from, Tier::T2);
        assert_eq!(change.to, Tier::T1);
        assert_eq!(change.streak_cycles, 0);
        assert!(out.logs[0].line.contains("reason=DOWNGRADE_IMMEDIATE"));
    }

    /// Part J.5: KHÔNG đổi tier giữa chu kỳ — tier bị KHOÁ theo `cycle_id`.
    #[test]
    fn tier_khong_doi_giua_chu_ky() {
        let out = begin_cycle(
            TierState {
                tier: Tier::T1,
                upgrade_streak: 0,
            },
            "cyc-7",
            100.0,
            TH,
            TIER_UPGRADE_STREAK,
        );
        assert_eq!(tier_frozen_for_cycle(&out.cycle, "cyc-7"), Ok(Tier::T1));
        let err =
            tier_frozen_for_cycle(&out.cycle, "cyc-8").expect_err("chu kỳ khác phải bị từ chối");
        assert_eq!(err.frozen_tier, Tier::T1);
        assert_eq!(err.bound_cycle_id, "cyc-7");
    }

    /// §C12.2 (kèm): `TIMEFRAMES_T0` thiếu ⇒ fallback khung T1 nhưng mức log là **info** (KHÔNG phải warn).
    #[test]
    fn t0_thieu_khung_thi_fallback_va_ha_log_ve_info() {
        let map = map_with_t0(Vec::new());
        let r = resolve_timeframes(Tier::T0, &map);
        assert_eq!(r.timeframes, vec![Timeframe::M5, Timeframe::M15]);
        assert_eq!(r.level, LogLevel::Info, "phải là info, không ồn mỗi chu kỳ");
        assert_ne!(r.level, LogLevel::Warn);
        assert_eq!(r.event, Some(EVENT_T0_TIMEFRAME_FALLBACK));
        assert!(r.note.contains("TIMEFRAMES_T0"));
    }

    #[test]
    fn t0_co_khung_thi_dung_khung_cua_minh_va_khong_log() {
        let map = map_with_t0(vec![Timeframe::M15]);
        let r = resolve_timeframes(Tier::T0, &map);
        assert_eq!(r.timeframes, vec![Timeframe::M15]);
        assert_eq!(r.event, None);
    }

    #[test]
    fn tier_khac_thieu_khung_thi_van_la_warn() {
        // §170: "MODE != DRY_RUN with an empty TIMEFRAMES_T<n> set for the current tier" — cấu hình thiếu
        // THẬT thì phải ồn; chỉ riêng T0 (không tồn tại trong §169) mới được hạ xuống info.
        let mut map = map_with_t0(vec![Timeframe::M15]);
        map.t3 = Vec::new();
        let r = resolve_timeframes(Tier::T3, &map);
        assert!(r.timeframes.is_empty());
        assert_eq!(r.level, LogLevel::Warn);
        assert!(r.note.contains("TIMEFRAMES_T3"));
    }

    /// Vòng chạy thật: nạp tiền một cú KHÔNG mở khoá tier cao ngay (rủi ro J.5 nêu tên).
    #[test]
    fn cu_nap_tien_don_le_khong_mo_khoa_tier_ngay() {
        let mut state = initial_tier_state(4.0, TH); // T1
        let out = begin_cycle(state, "c1", 300.0, TH, TIER_UPGRADE_STREAK); // nạp lên $300 (đủ T3)
        assert_eq!(out.cycle.tier, Tier::T1, "chưa đủ streak ⇒ vẫn T1");
        assert!(out.change.is_none());
        state = out.state;
        // Rút tiền lại: streak về 0, không có chuyện "nhảy cóc".
        let back = begin_cycle(state, "c2", 4.0, TH, TIER_UPGRADE_STREAK);
        assert_eq!(back.cycle.tier, Tier::T1);
        assert_eq!(back.state.upgrade_streak, 0);
    }
}
