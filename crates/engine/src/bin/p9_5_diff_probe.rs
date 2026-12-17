//! Bin P9-5 — vỏ IN của harness đối chiếu vi sai Rust ↔ TS.
//!
//! Toàn bộ logic (đọc fixture nến THẬT đóng băng, chạy N chu kỳ qua
//! `cycle_runner` + `pipeline`, in `cycle<TAB>field<TAB>value`) nằm ở
//! [`engine::harness_p9_5::run_fixture`] để **test có răng**
//! (`engine/tests/p9_5_decisions.rs`) chạy được ĐÚNG đường code này.
//!
//! Chạy:  `cargo run -q -p engine --bin p9_5_diff_probe > build/p9/rust.txt`
//!        (tuỳ chọn: đối số 1 = đường dẫn fixture khác)
//!
//! **KHÔNG mạng · KHÔNG ký · KHÔNG phát · MODE=PAPER.**

use engine::harness_p9_5::run_fixture;

fn main() {
    let fixture_path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "build/p9/fixtures/candles_p9_5.json".to_string());
    print!("{}", run_fixture(&fixture_path));
}
