//! **Test CÓ RĂNG của P9-5** — ghim QUYẾT ĐỊNH + mã §108 mà engine Rust sinh ra trên
//! CHÍNH bộ nến THẬT đóng băng `build/p9/fixtures/candles_p9_5.json`.
//!
//! Vì sao đây là răng, không phải "chạy không panic":
//!  - mọi khẳng định là so BẰNG trên chuỗi quyết định + mã lý do §108 đã ghim, trên đúng
//!    đường code mà bin đối chiếu dùng ([`engine::harness_p9_5::run_fixture`]) — không chép lại logic;
//!  - đột biến MỘT ngưỡng (§61 `min_net_profit_bps` hoặc mốc lưới) làm test ĐỎ ngay
//!    (bằng chứng đã chạy trong `build/p9/notes_P9-5.md` §5: md5 trước/sau khi khôi phục).
//!
//! Bất biến của fixture (nến 1m ĐÃ ĐÓNG, §5148) được GHIM bằng sha256 ⇒ đổi fixture là test đỏ:
//! không thể "sửa fixture cho khớp".

use engine::harness_p9_5::run_fixture;
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

/// Fixture nến thật (OKX ETH-USDT 1m, 899 nến đã đóng) — cùng file mà probe TS đọc.
const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../build/p9/fixtures/candles_p9_5.json"
);
/// Bản lưu legacy dưới `bot_ban_moi/` (cùng sha256) sau khi restructure workspace.
const FIXTURE_LEGACY: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../bot_ban_moi/build/p9/fixtures/candles_p9_5.json"
);

fn fixture_path() -> &'static str {
    if std::path::Path::new(FIXTURE).is_file() {
        FIXTURE
    } else if std::path::Path::new(FIXTURE_LEGACY).is_file() {
        FIXTURE_LEGACY
    } else {
        FIXTURE
    }
}

/// sha256 của fixture (md5 `7f86af6971f9f751bc29fdffa6acf0ce`; xem notes_P9-5 §1).
const FIXTURE_SHA256: &str = "1e256b84a9e4f8ad52511e38d9b8067819222490c083540ab18377815f90b24e";
/// sha256 của bảng mà harness in ra (cũng là sha256 của `build/p9/rust.txt` và `build/p9/ts.txt`).
const OUTPUT_SHA256: &str = "24585e3c943e6ee5ffa7be584b6b513eac57ce7c32e0b01f915b17f0df7daefb";
/// Số dòng của bảng (800 chu kỳ × 40 trường + 25 dòng CONFIG + 2×5 dòng `-`… = 33 583).
const OUTPUT_LINES: usize = 33_583;
/// First cycle có intent (§128): chu kỳ 0..99 là giai đoạn khởi động (§100).
const FIRST_CYCLE: usize = 100;

/// Chuỗi quyết định + mã §108 đã ghim cho MỌI chu kỳ PHÁT LỆNH trong cửa sổ (3 ENTRY + 3 nhánh THOÁT).
const PINNED_ORDER: &str = "\
c459 ENTRY ENTRY_READY BUY 25000000 25
c474 TARGET_EXIT TARGET_HIT SELL 10271411785007026 0
c475 ENTRY ENTRY_READY BUY 25000000 25
c527 TARGET_EXIT TARGET_HIT SELL 10238558410975734 0
c639 ENTRY ENTRY_READY BUY 25000000 25
c769 TARGET_EXIT TARGET_HIT SELL 10247161536254459 0";

/// Số quyết định theo loại + mã §108 trên TOÀN cửa sổ 799 chu kỳ (không được rỗng).
const PINNED_COUNTS: &str = "\
intentType ENTRY=3 HOLD=793 TARGET_EXIT=3
reason DATA_INSUFFICIENT=299 ENTRY_READY=3 TARGET_HIT=3 WAIT_BUY_LEVEL=300 WAIT_EXIT=194
pipelineOk true=6";

/// 6 chu kỳ PHÁT LỆNH phải chạy HẾT pipeline §128 (28 bước), PAPER ⇒ 0 lần phát.
/// 20 trường "có số" của 6 chu kỳ PHÁT LỆNH: side·orderUsd·gridCenter·spacing·buyLevel·
/// requiredTargetBps·effectiveTargetBps·recenter·position·entry·peak·target·stop·trail·
/// deployableUsd·tier·tierStreak·pipelineOk·pipelineSteps·pipelineBroadcasts.
const PINNED_ORDER_ROWS: &str = "\
c459|BUY|25|2458.815|20|2453.9022843532184|17.7869312|20|DISPLACEMENT_EXCEEDS_ATR|FLAT|0|0|0|0|0|300|T3|0|true|28|0
c474|SELL|0|2458.815|20|0|17.7869312|20|-|LONG|2433.94|2439.82|2438.8127511268767|2360.9218|2428.6296858699984|300|T3|0|true|28|0
c475|BUY|25|2458.815|20|2453.9022843532184|17.7869312|20|RECENTER_COOLDOWN|FLAT|0|0|0|0|0|300|T3|0|true|28|0
c527|SELL|0|2458.815|20|0|17.7869312|20|-|LONG|2441.75|2447.3|2446.6383867572954|2368.4975|2440.1767262853614|300|T3|0|true|28|0
c639|BUY|25|2446.735|20|2441.8464202093173|17.7869312|20|RECENTER_COOLDOWN|FLAT|0|0|0|0|0|25|T1|0|true|28|0
c769|SELL|0|2446.735|20|0|17.7869312|20|-|LONG|2439.7|2444.59|2444.5842826545604|2366.5089999999996|2440.873299986749|25|T1|0|true|28|0";

fn sha256_file(path: &str) -> String {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("không đọc được {path}: {e}"));
    let mut h = Sha256::new();
    h.update(&bytes);
    format!("{:x}", h.finalize())
}

/// Bảng `cycle<TAB>field<TAB>value` — chạy MỘT lần cho cả file test.
fn output() -> &'static str {
    static OUT: OnceLock<String> = OnceLock::new();
    OUT.get_or_init(|| run_fixture(fixture_path()))
}

fn rows() -> &'static Vec<(String, String, String)> {
    static ROWS: OnceLock<Vec<(String, String, String)>> = OnceLock::new();
    ROWS.get_or_init(|| {
        output()
            .lines()
            .map(|l| {
                let mut it = l.split('\t');
                let (c, f, v) = (it.next(), it.next(), it.next());
                assert!(
                    it.next().is_none(),
                    "dòng không đúng dạng cycle<TAB>field<TAB>value: {l}"
                );
                (
                    c.expect("cycle").to_string(),
                    f.expect("field").to_string(),
                    v.expect("value").to_string(),
                )
            })
            .collect()
    })
}

fn field(cycle: &str, key: &str) -> String {
    rows()
        .iter()
        .find(|(c, k, _)| c == cycle && k == key)
        .unwrap_or_else(|| panic!("thiếu dòng {cycle}\\t{key}"))
        .2
        .clone()
}

fn histogram(key: &str) -> String {
    let mut m: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for (_, k, v) in rows() {
        if k == key {
            *m.entry(v.as_str()).or_insert(0) += 1;
        }
    }
    m.into_iter()
        .map(|(k, n)| format!("{k}={n}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn fixture_la_nen_that_dong_bang_khong_doi() {
    let p = fixture_path();
    assert!(
        std::path::Path::new(p).is_file(),
        "thiếu fixture nến đóng băng: {p}"
    );
    assert_eq!(
        sha256_file(p),
        FIXTURE_SHA256,
        "fixture đã ĐỔI (không còn là bộ nến đóng băng của P9-5)"
    );
    assert_eq!(field("CONFIG", "fixture.source"), "okx");
    assert_eq!(field("CONFIG", "fixture.count"), "899");
    assert_eq!(field("CONFIG", "fixture.closedOnly"), "true");
}

#[test]
fn chuoi_quyet_dinh_va_ma_108_dung_nhu_ghim() {
    let mut seq: Vec<String> = Vec::new();
    for i in FIRST_CYCLE..899 {
        let c = format!("c{i}");
        let it = field(&c, "intentType");
        if it == "HOLD" {
            continue;
        }
        seq.push(format!(
            "{c} {it} {} {} {} {}",
            field(&c, "reason"),
            field(&c, "side"),
            field(&c, "amountInRaw"),
            field(&c, "orderUsd")
        ));
    }
    assert_eq!(seq.join("\n"), PINNED_ORDER);
}

#[test]
fn cua_so_co_that_entry_va_nhanh_thoat_chu_khong_rong() {
    let it = histogram("intentType");
    let rs = histogram("reason");
    let mut ok = std::collections::BTreeMap::<&str, usize>::new();
    for (_, k, v) in rows() {
        if k == "pipelineOk" && v != "-" {
            *ok.entry(v.as_str()).or_insert(0) += 1;
        }
    }
    let okline = ok
        .into_iter()
        .map(|(k, n)| format!("{k}={n}"))
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(
        format!("intentType {it}\nreason {rs}\npipelineOk {okline}"),
        PINNED_COUNTS
    );
    // Răng chống "đối chiếu rỗng": phải có ≥1 lệnh VÀO và ≥1 lệnh THOÁT.
    let n_entry = rows()
        .iter()
        .filter(|(_, k, v)| k == "intentType" && v == "ENTRY")
        .count();
    let n_exit = rows()
        .iter()
        .filter(|(_, k, v)| k == "intentType" && v.ends_with("_EXIT"))
        .count();
    assert!(
        n_entry >= 1 && n_exit >= 1,
        "cửa sổ rỗng: entry={n_entry} exit={n_exit}"
    );
}

#[test]
fn moi_lenh_chay_het_pipeline_28_buoc_va_khong_phat() {
    let mut got: Vec<String> = Vec::new();
    for i in FIRST_CYCLE..899 {
        let c = format!("c{i}");
        if field(&c, "intentType") == "HOLD" {
            continue;
        }
        got.push(format!(
            "{c}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            field(&c, "side"),
            field(&c, "orderUsd"),
            field(&c, "gridCenter"),
            field(&c, "plannedSpacingBps"),
            field(&c, "buyLevel"),
            field(&c, "requiredTargetBps"),
            field(&c, "effectiveTargetBps"),
            field(&c, "recenter"),
            field(&c, "position"),
            field(&c, "entryPrice"),
            field(&c, "peakPrice"),
            field(&c, "targetPrice"),
            field(&c, "stopPrice"),
            field(&c, "trailPrice"),
            field(&c, "deployableUsd"),
            field(&c, "tier"),
            field(&c, "tierStreak"),
            field(&c, "pipelineOk"),
            field(&c, "pipelineSteps"),
            field(&c, "pipelineBroadcasts"),
        ));
        assert_eq!(
            field(&c, "pipelineReason"),
            "-",
            "{c}: pipeline PHẢI thành công"
        );
        assert_eq!(
            field(&c, "pipelineBreakerActive"),
            "false",
            "{c}: breaker không được bật"
        );
    }
    assert_eq!(got.join("\n"), PINNED_ORDER_ROWS);
}

#[test]
fn toan_bo_bang_khop_tung_byte() {
    let mut h = Sha256::new();
    h.update(output().as_bytes());
    assert_eq!(
        format!("{:x}", h.finalize()),
        OUTPUT_SHA256,
        "bảng harness đã đổi: một con số/quyết định/mã §108 nào đó đã trôi"
    );
    assert_eq!(rows().len(), OUTPUT_LINES);
}
