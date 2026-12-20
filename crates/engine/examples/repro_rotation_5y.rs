//! Reproduce the 5-year Crypto+Tech rotation backtest offline from an exported daily candle JSON.
//! Usage: cargo run -p engine --example repro_rotation_5y -- <rotation_5y_daily_candles.json>
use std::collections::BTreeMap;
use std::env;
use std::fs;

use engine::v4_features::CandleBar;
use engine::v4_rotation::{run_rotation_backtest, RotationBacktestConfig, RotationSeries};
use serde::Deserialize;

#[derive(Deserialize)]
struct DataFile {
    series: BTreeMap<String, Vec<Row>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    ts_ms: i64,
    open: f64,
    high: f64,
    low: f64,
    close: f64,
    volume: f64,
}

fn main() {
    let path = env::args().nth(1).expect("usage: repro_rotation_5y <data.json>");
    let raw = fs::read_to_string(&path).expect("read data json");
    let data: DataFile = serde_json::from_str(&raw).expect("parse data json");
    let mut series: Vec<RotationSeries> = Vec::new();
    for (symbol, rows) in data.series {
        let candles: Vec<CandleBar> = rows
            .into_iter()
            .map(|r| CandleBar {
                ts_ms: r.ts_ms,
                open: r.open,
                high: r.high,
                low: r.low,
                close: r.close,
                volume: r.volume,
            })
            .collect();
        series.push(RotationSeries { symbol, candles });
    }
    let cfg = RotationBacktestConfig::default();
    let res = run_rotation_backtest(&series, &cfg);
    println!("{}", serde_json::to_string_pretty(&res.metrics).unwrap());
    println!(
        "yearlyReturns={}",
        serde_json::to_string(&res.yearly_returns).unwrap()
    );
    println!(
        "equityCurvePoints={} tradesCount={} rebalanceCount={}",
        res.equity_curve.len(),
        res.trades.len(),
        res.metrics.rebalance_count
    );
}
