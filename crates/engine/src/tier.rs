//! Bậc thang vốn T0-T4 (Part J.2) + chuyển tier có trễ (Part J.5). Hàm THUẦN, không I/O.
//!
//! **Port NGUYÊN** từ `argx/src/tiers/tier.ts` + **THI HÀNH hướng (A)** đã chốt trong
//! `argx/SPEC_CONFLICTS.md` §C12.2: nối `TIER_UPGRADE_STREAK` (12 chu kỳ LIÊN TIẾP) và phát bản ghi
//! `TIER_CHANGE` (from/to/vốn/streak).
//!
//! Lý do (Part J.5, dòng 5761-5772 — spec là thẩm quyền, rủi ro tiền thật): *"a single deposit spike
//! unlocking T4 behaviour on a wallet that is about to withdraw again"*. Bản TS chỉ có `resolveTier` trần
//! (logic streak là **code chết**) ⇒ đây là lỗ C12.2 phải bịt ở bản Rust, không phải "thực tế khác spec".
//!
//! Thuần nghĩa là: module **trả bản ghi** [`TierChange`] (có [`TierChange::log_line`] sinh đúng dòng
//! `TIER_CHANGE …`); việc GHI dòng đó ra log/DB là của tầng gọi (P9-2) — lõi không được I/O.

/// Khung thời gian (Part J/J.2) — dùng cho `allowed_timeframes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Timeframe {
    M5,
    M15,
    H1,
    H4,
    D1,
}

impl Timeframe {
    /// Chuỗi đúng như bản TS (`'5m' | '15m' | '1H' | '4H' | '1D'`).
    pub fn as_str(self) -> &'static str {
        match self {
            Timeframe::M5 => "5m",
            Timeframe::M15 => "15m",
            Timeframe::H1 => "1H",
            Timeframe::H4 => "4H",
            Timeframe::D1 => "1D",
        }
    }
}

/// Bậc thang vốn (Part J.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tier {
    T0,
    T1,
    T2,
    T3,
    T4,
}

/// Thứ tự tier, từ thấp tới cao.
pub const TIER_ORDER: [Tier; 5] = [Tier::T0, Tier::T1, Tier::T2, Tier::T3, Tier::T4];

/// Part J.5: số chu kỳ LIÊN TIẾP phải đủ điều kiện mới được LÊN tier (`TIER_UPGRADE_STREAK`).
///
/// Hằng số ĐẶT TÊN (không phải magic number rải trong code) — operator đổi qua config ở tầng gọi;
/// giá trị 12 là chốt của §C12.2.
pub const TIER_UPGRADE_STREAK: u32 = 12;

impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Tier::T0 => "T0",
            Tier::T1 => "T1",
            Tier::T2 => "T2",
            Tier::T3 => "T3",
            Tier::T4 => "T4",
        }
    }
}

/// Hạng của tier trong thang (0 = T0).
///
/// Bản TS `tierRank` NÉM lỗi khi tier không hợp lệ; ở Rust tier là `enum` nên trạng thái đó
/// **không biểu diễn được** — bảo đảm bởi kiểu, không cần nhánh chạy.
pub fn tier_rank(t: Tier) -> usize {
    TIER_ORDER.iter().position(|x| *x == t).unwrap_or(0)
}

/// Ngưỡng vốn phân tier (§169 — vd `MIN_ORDER_USD=3`, `T1_MAX_USD=25`, `T2_MAX_USD=250`, `T3_MAX_USD=2500`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TierThresholds {
    pub min_order_usd: f64,
    pub t1_max_usd: f64,
    pub t2_max_usd: f64,
    pub t3_max_usd: f64,
}

/// Suy tier từ số vốn triển khai được. T0 = dưới MIN_ORDER_USD ⇒ không vào lệnh.
pub fn resolve_tier(deployable_usd: f64, th: TierThresholds) -> Tier {
    if deployable_usd < th.min_order_usd {
        return Tier::T0;
    }
    if deployable_usd <= th.t1_max_usd {
        return Tier::T1;
    }
    if deployable_usd <= th.t2_max_usd {
        return Tier::T2;
    }
    if deployable_usd <= th.t3_max_usd {
        return Tier::T3;
    }
    Tier::T4
}

/// Trạng thái tier giữa các chu kỳ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TierState {
    pub tier: Tier,
    /// Số chu kỳ LIÊN TIẾP đang đủ điều kiện lên tier.
    pub upgrade_streak: u32,
}

/// Trạng thái khởi động — chưa suy ra gì.
pub const INITIAL_TIER_STATE: TierState = TierState {
    tier: Tier::T0,
    upgrade_streak: 0,
};

/// Trạng thái khởi động: nhận NGAY tier suy ra từ số dư.
///
/// Trễ (hysteresis) chỉ áp cho việc LÊN tier trong lúc chạy, không áp cho lần boot đầu.
pub fn initial_tier_state(deployable_usd: f64, th: TierThresholds) -> TierState {
    TierState {
        tier: resolve_tier(deployable_usd, th),
        upgrade_streak: 0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TierChangeReason {
    DowngradeImmediate,
    UpgradeConfirmed,
}

impl TierChangeReason {
    pub fn as_str(self) -> &'static str {
        match self {
            TierChangeReason::DowngradeImmediate => "DOWNGRADE_IMMEDIATE",
            TierChangeReason::UpgradeConfirmed => "UPGRADE_CONFIRMED",
        }
    }
}

/// Một lần ĐỔI tier — mang đủ dữ liệu để phát bản ghi `TIER_CHANGE` (§C12.2: from/to/vốn/streak).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TierChange {
    pub from: Tier,
    pub to: Tier,
    pub reason: TierChangeReason,
    /// Vốn triển khai được ở chu kỳ gây ra thay đổi (đúng con số đã dùng để suy tier).
    pub deployable_usd: f64,
    /// Số chu kỳ liên tiếp đã tích được tại thời điểm đổi (0 khi xuống tier).
    pub streak_cycles: u32,
}

impl TierChange {
    /// Sinh ĐÚNG MỘT dòng log `TIER_CHANGE` (grep/audit được): `from`, `to`, `reason`, vốn, streak.
    ///
    /// Hàm THUẦN (trả chuỗi, không tự ghi ra đâu) — tầng gọi ở P9-2 mới ghi vào logger/DB.
    pub fn log_line(&self) -> String {
        format!(
            "TIER_CHANGE from={} to={} reason={} capitalUsd={:.6} streakCycles={}",
            self.from.as_str(),
            self.to.as_str(),
            self.reason.as_str(),
            self.deployable_usd,
            self.streak_cycles
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TierStep {
    pub state: TierState,
    pub change: Option<TierChange>,
}

/// Tính trạng thái tier cho chu kỳ kế tiếp.
///
/// - Xuống tier: áp dụng NGAY (an toàn trước, Part J.5).
/// - Lên tier: cần `required_streak` chu kỳ liên tiếp đủ điều kiện.
/// - Về đúng tier hiện tại: reset streak (không tích luỹ qua lần tụt).
pub fn next_tier_state(
    prev: TierState,
    deployable_usd: f64,
    th: TierThresholds,
    required_streak: u32,
) -> TierStep {
    let desired = resolve_tier(deployable_usd, th);
    let prev_rank = tier_rank(prev.tier);
    let want_rank = tier_rank(desired);

    if want_rank < prev_rank {
        return TierStep {
            state: TierState {
                tier: desired,
                upgrade_streak: 0,
            },
            change: Some(TierChange {
                from: prev.tier,
                to: desired,
                reason: TierChangeReason::DowngradeImmediate,
                deployable_usd,
                streak_cycles: 0,
            }),
        };
    }
    if want_rank > prev_rank {
        let streak = prev.upgrade_streak + 1;
        if streak >= required_streak {
            return TierStep {
                state: TierState {
                    tier: desired,
                    upgrade_streak: 0,
                },
                change: Some(TierChange {
                    from: prev.tier,
                    to: desired,
                    reason: TierChangeReason::UpgradeConfirmed,
                    deployable_usd,
                    streak_cycles: streak,
                }),
            };
        }
        return TierStep {
            state: TierState {
                tier: prev.tier,
                upgrade_streak: streak,
            },
            change: None,
        };
    }
    TierStep {
        state: TierState {
            tier: prev.tier,
            upgrade_streak: 0,
        },
        change: None,
    }
}

/// Khung dùng được ở tier hiện tại, theo thứ tự ưu tiên rộng → hẹp.
///
/// Việc CHỌN khung thật vẫn do cổng kinh tế quyết định (Part J.4), hàm này chỉ lọc danh sách.
pub fn allowed_timeframes(tier: Tier, map: &TierTimeframeMap) -> &[Timeframe] {
    match tier {
        Tier::T0 => &map.t0,
        Tier::T1 => &map.t1,
        Tier::T2 => &map.t2,
        Tier::T3 => &map.t3,
        Tier::T4 => &map.t4,
    }
}

/// Bản đồ khung theo tier (tương ứng `Record<Tier, readonly Timeframe[]>` của bản TS).
#[derive(Debug, Clone, PartialEq)]
pub struct TierTimeframeMap {
    pub t0: Vec<Timeframe>,
    pub t1: Vec<Timeframe>,
    pub t2: Vec<Timeframe>,
    pub t3: Vec<Timeframe>,
    pub t4: Vec<Timeframe>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const TH: TierThresholds = TierThresholds {
        min_order_usd: 3.0,
        t1_max_usd: 25.0,
        t2_max_usd: 250.0,
        t3_max_usd: 2500.0,
    };

    #[test]
    fn bien_tier_dung_theo_nguong() {
        assert_eq!(resolve_tier(0.0, TH), Tier::T0);
        assert_eq!(resolve_tier(2.99, TH), Tier::T0);
        assert_eq!(resolve_tier(3.0, TH), Tier::T1);
        assert_eq!(resolve_tier(25.0, TH), Tier::T1);
        assert_eq!(resolve_tier(25.01, TH), Tier::T2);
        assert_eq!(resolve_tier(250.0, TH), Tier::T2);
        assert_eq!(resolve_tier(250.01, TH), Tier::T3);
        assert_eq!(resolve_tier(2500.0, TH), Tier::T3);
        assert_eq!(resolve_tier(2500.01, TH), Tier::T4);
    }

    #[test]
    fn vi_hien_tai_391_usd_la_t1() {
        assert_eq!(resolve_tier(3.91, TH), Tier::T1);
    }

    #[test]
    fn thu_tu_tier_dung() {
        assert_eq!(tier_rank(Tier::T0), 0);
        assert_eq!(tier_rank(Tier::T4), 4);
    }

    /// C12.2 (ii): xuống tier áp dụng NGAY — kể cả khi đang có streak.
    #[test]
    fn xuong_tier_ap_dung_ngay() {
        let step = next_tier_state(
            TierState {
                tier: Tier::T2,
                upgrade_streak: 5,
            },
            4.0,
            TH,
            TIER_UPGRADE_STREAK,
        );
        assert_eq!(step.state.tier, Tier::T1);
        assert_eq!(
            step.change.map(|c| c.reason),
            Some(TierChangeReason::DowngradeImmediate)
        );
        assert_eq!(step.state.upgrade_streak, 0);
    }

    /// C12.2 (i): LÊN tier KHÔNG xảy ra trước 12 chu kỳ liên tiếp; đúng chu kỳ 12 mới đổi.
    #[test]
    fn len_tier_can_du_12_chu_ky_lien_tiep() {
        let mut st = TierState {
            tier: Tier::T1,
            upgrade_streak: 0,
        };
        for i in 1..=11u32 {
            let step = next_tier_state(st, 100.0, TH, TIER_UPGRADE_STREAK);
            assert!(step.change.is_none(), "chu kỳ {i} chưa được đổi tier");
            st = step.state;
            assert_eq!(st.tier, Tier::T1);
            assert_eq!(st.upgrade_streak, i);
        }
        let last = next_tier_state(st, 100.0, TH, TIER_UPGRADE_STREAK);
        assert_eq!(
            last.change.map(|c| c.reason),
            Some(TierChangeReason::UpgradeConfirmed)
        );
        assert_eq!(last.state.tier, Tier::T2);
        assert_eq!(last.state.upgrade_streak, 0);
    }

    /// C12.2 (iii): có bản ghi `TIER_CHANGE` với from/to/vốn/streak.
    #[test]
    fn co_ban_ghi_tier_change() {
        let mut st = TierState {
            tier: Tier::T1,
            upgrade_streak: 11,
        };
        let up = next_tier_state(st, 100.0, TH, TIER_UPGRADE_STREAK);
        let change = up.change.expect("phải có bản ghi khi lên tier");
        let line = change.log_line();
        assert!(line.starts_with("TIER_CHANGE "), "dòng log: {line}");
        assert!(line.contains("from=T1"));
        assert!(line.contains("to=T2"));
        assert!(line.contains("reason=UPGRADE_CONFIRMED"));
        assert!(line.contains("capitalUsd=100.000000"));
        assert!(line.contains("streakCycles=12"));
        assert_eq!(
            change,
            TierChange {
                from: Tier::T1,
                to: Tier::T2,
                reason: TierChangeReason::UpgradeConfirmed,
                deployable_usd: 100.0,
                streak_cycles: TIER_UPGRADE_STREAK,
            }
        );

        let down = next_tier_state(
            TierState {
                tier: Tier::T2,
                upgrade_streak: 7,
            },
            4.0,
            TH,
            TIER_UPGRADE_STREAK,
        );
        let dline = down
            .change
            .expect("phải có bản ghi khi xuống tier")
            .log_line();
        assert!(dline.contains("from=T2"));
        assert!(dline.contains("to=T1"));
        assert!(dline.contains("reason=DOWNGRADE_IMMEDIATE"));
        assert!(dline.contains("streakCycles=0"));

        // Không đổi tier ⇒ KHÔNG có bản ghi (không log ồn mỗi chu kỳ)
        st.upgrade_streak = 3;
        let same = next_tier_state(st, 10.0, TH, TIER_UPGRADE_STREAK);
        assert!(same.change.is_none());
    }

    #[test]
    fn streak_reset_khi_von_tut_ve_dung_tier_hien_tai() {
        let a = next_tier_state(
            TierState {
                tier: Tier::T1,
                upgrade_streak: 7,
            },
            100.0,
            TH,
            TIER_UPGRADE_STREAK,
        );
        assert_eq!(a.state.upgrade_streak, 8);
        let b = next_tier_state(a.state, 10.0, TH, TIER_UPGRADE_STREAK);
        assert_eq!(b.state.upgrade_streak, 0);
        assert!(b.change.is_none());
    }

    #[test]
    fn boot_dau_tien_nhan_ngay_tier_tu_so_du() {
        assert_eq!(
            initial_tier_state(3.91, TH),
            TierState {
                tier: Tier::T1,
                upgrade_streak: 0
            }
        );
        assert_eq!(initial_tier_state(0.5, TH).tier, Tier::T0);
    }

    #[test]
    fn tu_t0_voi_von_391_chua_du_streak_thi_khong_tu_len_t1() {
        let s = next_tier_state(INITIAL_TIER_STATE, 3.91, TH, TIER_UPGRADE_STREAK);
        assert_eq!(s.state.tier, Tier::T0);
        assert_eq!(s.state.upgrade_streak, 1);
        assert!(s.change.is_none());
    }

    #[test]
    fn khung_theo_tier_loc_dung_danh_sach() {
        let map = TierTimeframeMap {
            t0: vec![Timeframe::M15],
            t1: vec![Timeframe::M5, Timeframe::M15],
            t2: vec![Timeframe::M15, Timeframe::H1],
            t3: vec![Timeframe::H1, Timeframe::H4],
            t4: vec![Timeframe::H4, Timeframe::D1],
        };
        assert_eq!(
            allowed_timeframes(Tier::T1, &map),
            &[Timeframe::M5, Timeframe::M15]
        );
        assert_eq!(
            allowed_timeframes(Tier::T4, &map),
            &[Timeframe::H4, Timeframe::D1]
        );
        assert_eq!(Timeframe::H1.as_str(), "1H");
    }
}
