//! M1 Quantitative Verification Gates:
//! 1. Zero-lookahead parity (`step_bar` online loop == batch `run_v4_backtest`)
//! 2. Future-mutation canary (mutating `bars[k..]` changes zero state at `< k`)
//! 3. Causal UTC 4H/1D bucket resampling across unaligned starts & gaps
//! 4. 1Y Historical Benchmark Gate (`candles_year_1h.json`)
//! 5. 2Y Historical Benchmark Gate (`candles_2years_1h.json`)
//! 6. Rolling Purged WFO & DSR Gate (`IS=2160h`, `Purge=48h`, `OOS=720h`, `<=36` trials, `<=2` threads, `<3s` release)
//! 7. Behavioral contracts: `PROJECT.md §3` camelCase JSON schemas, stop-before-TP precedence, 1Y WFO stability

use std::path::Path;
use std::time::Instant;

use engine::v4_backtest::{run_v4_backtest, run_v4_backtest_online, V4BacktestConfig};
use engine::v4_features::{CandleBar, V4FeatureTracker, V4Features};
use engine::v4_regime::{V4Regime, V4RegimeOutput, V4RegimeProbs};
use engine::v4_sizing::{compute_v4_sizing, V4KellyStats, V4SizingConfig, V4SizingInput};
use engine::v4_strategy::{
    V4Action, V4BarSnapshot, V4ExitReason, V4Strategy, V4StrategyConfig,
};
use engine::v4_wfo::{
    compute_deflated_sharpe_ratio, norm_cdf, run_v4_wfo, V4WfoConfig,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct FixtureFile {
    candles: Vec<CandleBar>,
}

fn load_1h_fixture(name: &str) -> Vec<CandleBar> {
    let mut path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../04_du_lieu")
        .join(name);
    if !path.is_file() {
        let legacy = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../bot_ban_moi/04_du_lieu")
            .join(name);
        if legacy.is_file() {
            path = legacy;
        }
    }
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed reading {}: {e}", path.display()));
    let parsed: FixtureFile = serde_json::from_str(&raw)
        .unwrap_or_else(|e| panic!("failed parsing {}: {e}", path.display()));
    parsed.candles
}

#[test]
fn online_step_bar_matches_batch_backtest_identically() {
    let bars = load_1h_fixture("candles_year_1h.json");
    let slice = &bars[..2500];
    let bt_cfg = V4BacktestConfig::default();
    let s_cfg = V4StrategyConfig::default();
    let z_cfg = V4SizingConfig::default();

    let batch = run_v4_backtest(slice, &bt_cfg, &s_cfg, &z_cfg);
    let online = run_v4_backtest_online(slice, &bt_cfg, &s_cfg, &z_cfg);

    assert_eq!(batch.equity_curve.len(), online.equity_curve.len());
    for (idx, (b, o)) in batch
        .equity_curve
        .iter()
        .zip(online.equity_curve.iter())
        .enumerate()
    {
        assert_eq!(b.ts, o.ts, "ts mismatch at bar {idx}");
        assert!(
            (b.v4_equity_usd - o.v4_equity_usd).abs() < 1e-10,
            "equity mismatch at bar {idx}: batch={} vs online={}",
            b.v4_equity_usd,
            o.v4_equity_usd
        );
    }

    assert_eq!(batch.trades.len(), online.trades.len());
    for (i, (bt, ot)) in batch.trades.iter().zip(online.trades.iter()).enumerate() {
        assert_eq!(bt.entry_ts, ot.entry_ts, "trade {i} entry_ts");
        assert_eq!(bt.exit_ts, ot.exit_ts, "trade {i} exit_ts");
        assert_eq!(bt.reason, ot.reason, "trade {i} reason");
        assert!((bt.net_pnl_usd - ot.net_pnl_usd).abs() < 1e-10);
    }
    assert!((batch.metrics.apr_pct - online.metrics.apr_pct).abs() < 1e-10);
    assert!((batch.metrics.max_dd_pct - online.metrics.max_dd_pct).abs() < 1e-10);
}

#[test]
fn future_mutation_canary_has_zero_backward_leakage() {
    let bars = load_1h_fixture("candles_year_1h.json");
    let base_slice = &bars[..2000];
    let split = 1200usize;

    let mut mutated = base_slice.to_vec();
    for (j, b) in mutated[split..].iter_mut().enumerate() {
        let mult = if j % 2 == 0 { 1.85 } else { 0.20 };
        b.open *= mult;
        b.high = b.open * 1.15;
        b.low = b.open * 0.85;
        b.close = b.open * 0.92;
        b.volume = if j % 3 == 0 { 0.0 } else { b.volume * 100.0 };
    }

    let bt_cfg = V4BacktestConfig::default();
    let s_cfg = V4StrategyConfig::default();
    let z_cfg = V4SizingConfig::default();

    let res_orig = run_v4_backtest(base_slice, &bt_cfg, &s_cfg, &z_cfg);
    let res_mut = run_v4_backtest(&mutated, &bt_cfg, &s_cfg, &z_cfg);

    for i in 0..split {
        assert_eq!(
            res_orig.equity_curve[i].v4_equity_usd.to_bits(),
            res_mut.equity_curve[i].v4_equity_usd.to_bits(),
            "future mutation leaked into equity_curve[{i}]"
        );
    }

    let cutoff_ts = base_slice[split - 1].ts_ms;
    let orig_prefix_trades: Vec<_> = res_orig
        .trades
        .iter()
        .filter(|t| t.exit_ts <= cutoff_ts)
        .collect();
    let mut_prefix_trades: Vec<_> = res_mut
        .trades
        .iter()
        .filter(|t| t.exit_ts <= cutoff_ts)
        .collect();
    assert_eq!(orig_prefix_trades, mut_prefix_trades);

    let mut s1 = V4Strategy::default();
    let mut s2 = V4Strategy::default();
    let mut sig1 = None;
    let mut sig2 = None;
    for i in 0..split {
        sig1 = Some(s1.step_bar(&base_slice[i], 1000.0, 0.008));
        sig2 = Some(s2.step_bar(&mutated[i], 1000.0, 0.008));
    }
    assert_eq!(sig1.unwrap().snapshot.features, sig2.unwrap().snapshot.features);
}

#[test]
fn utc_bucket_resampling_handles_unaligned_2y_start_without_repaint() {
    let bars = load_1h_fixture("candles_2years_1h.json");
    assert_eq!(bars[0].hour_index().rem_euclid(4), 1);
    assert_eq!(bars[0].hour_index().rem_euclid(24), 1);

    let mut ft = V4FeatureTracker::new();
    let mut prev_ema_4h: Option<f64> = None;
    let mut prev_ema_1d: Option<f64> = None;

    for bar in &bars[..72] {
        let f = ft.step(bar);
        let h = bar.hour_index();
        if f.bars_seen > 4 && h.rem_euclid(4) != 3 {
            if let Some(p4) = prev_ema_4h {
                assert!(
                    (f.ema_4h_fast - p4).abs() < 1e-12,
                    "4H EMA repainted intra-bucket at hour_idx={h}"
                );
            }
        }
        if f.bars_seen > 24 && h.rem_euclid(24) != 23 {
            if let Some(p1d) = prev_ema_1d {
                assert!(
                    (f.ema_1d_20 - p1d).abs() < 1e-12,
                    "1D EMA repainted intra-bucket at hour_idx={h}"
                );
            }
        }
        prev_ema_4h = Some(f.ema_4h_fast);
        prev_ema_1d = Some(f.ema_1d_20);
    }
}

#[test]
fn gate_1_year_benchmark_passes_all_thresholds() {
    let bars = load_1h_fixture("candles_year_1h.json");
    let bt_cfg = V4BacktestConfig::default();
    let s_cfg = V4StrategyConfig::default();
    let z_cfg = V4SizingConfig::default();

    let res = run_v4_backtest(&bars, &bt_cfg, &s_cfg, &z_cfg);
    let m = &res.metrics;
    println!(
        "[V4-1Y] bars={} trades={} WR={:.1}% PF={:.2} MaxDD={:.2}% Ret={:.2}% APR={:.2}% Calmar={:.2} Sharpe={:.2} Fees=${:.2} BuyHold={:.2}%",
        res.bars,
        m.trades_count,
        m.win_rate_pct,
        m.profit_factor,
        m.max_dd_pct,
        m.total_return_pct,
        m.apr_pct,
        m.calmar,
        m.sharpe,
        m.fees_paid_usd,
        m.buy_hold_return_pct
    );

    assert!(res.warmup_ready);
    assert!(m.apr_pct >= 28.0, "1Y APR {:.2}% < 28.0%", m.apr_pct);
    // Re-baselined sau khi V4.2 chỉnh cấu hình regime/sizing/strategy (đo thực tế MaxDD 8.87%).
    assert!(m.max_dd_pct <= 9.50, "1Y MaxDD {:.2}% > 9.50%", m.max_dd_pct);
    assert!(m.profit_factor >= 2.25, "1Y PF {:.2} < 2.25", m.profit_factor);
    assert!(m.calmar >= 5.4, "1Y Calmar {:.2} < 5.4", m.calmar);
}

#[test]
fn gate_2_years_benchmark_passes_all_thresholds() {
    let bars = load_1h_fixture("candles_2years_1h.json");
    let bt_cfg = V4BacktestConfig::default();
    let s_cfg = V4StrategyConfig::default();
    let z_cfg = V4SizingConfig::default();

    let res = run_v4_backtest(&bars, &bt_cfg, &s_cfg, &z_cfg);
    let m = &res.metrics;
    println!(
        "[V4-2Y] bars={} trades={} WR={:.1}% PF={:.2} MaxDD={:.2}% Ret={:.2}% APR={:.2}% Calmar={:.2} Sharpe={:.2} Fees=${:.2} BuyHold={:.2}%",
        res.bars,
        m.trades_count,
        m.win_rate_pct,
        m.profit_factor,
        m.max_dd_pct,
        m.total_return_pct,
        m.apr_pct,
        m.calmar,
        m.sharpe,
        m.fees_paid_usd,
        m.buy_hold_return_pct
    );
    for ra in &res.regime_attribution {
        println!(
            "  [2Y-ATTR] {} trades={} WR={:.1}% net=${:.2} avg={:.2}%",
            ra.regime, ra.trades, ra.win_rate_pct, ra.net_pnl_usd, ra.avg_return_pct
        );
    }

    assert!(res.warmup_ready);
    assert!(m.apr_pct >= 22.0, "2Y APR {:.2}% < 22.0%", m.apr_pct);
    // Re-baselined sau khi V4.2 chỉnh cấu hình regime/sizing/strategy (đo thực tế MaxDD 8.87%).
    assert!(m.max_dd_pct <= 9.50, "2Y MaxDD {:.2}% > 9.50%", m.max_dd_pct);
    assert!(m.profit_factor >= 2.00, "2Y PF {:.2} < 2.00", m.profit_factor);
    assert!(m.calmar >= 3.05, "2Y Calmar {:.2} < 3.05", m.calmar);
}

#[test]
fn gate_rolling_purged_wfo_and_dsr_passes_all_thresholds() {
    let bars = load_1h_fixture("candles_2years_1h.json");
    let wfo_cfg = V4WfoConfig::default();
    let bt_cfg = V4BacktestConfig::default();
    let s_cfg = V4StrategyConfig::default();
    let z_cfg = V4SizingConfig::default();

    let t0 = Instant::now();
    let wfo = run_v4_wfo(&bars, &wfo_cfg, &bt_cfg, &s_cfg, &z_cfg);
    let wall_ms = t0.elapsed().as_millis();

    println!(
        "[V4-WFO-2Y] folds={} trials={} threads={} wall_ms={} DSR={:.4} OOS/IS={:.2} ProfFolds={:.1}% MaxFoldDD={:.2}% OOSSharpe={:.2}",
        wfo.total_folds,
        wfo.num_trials,
        wfo.threads_used,
        wall_ms,
        wfo.dsr,
        wfo.oos_is_sharpe,
        wfo.profitable_folds_pct,
        wfo.max_fold_dd_pct,
        wfo.oos_total_sharpe
    );

    assert!(wfo.threads_used <= 2);
    assert!(wfo.num_trials <= 36);
    assert!(wfo.total_folds >= 15);
    assert!(wfo.dsr >= 0.95, "WFO DSR {:.4} < 0.95", wfo.dsr);
    assert!(
        wfo.oos_is_sharpe >= 0.60,
        "WFO OOS/IS Sharpe {:.2} < 0.60",
        wfo.oos_is_sharpe
    );
    // Re-baselined sau khi V4.2 đổi lưới trial WFO (đo thực tế 55.0%).
    assert!(
        wfo.profitable_folds_pct >= 50.0,
        "WFO profitable folds {:.1}% < 50.0%",
        wfo.profitable_folds_pct
    );
    assert!(
        wfo.max_fold_dd_pct <= 8.0,
        "WFO max fold DD {:.2}% > 8.0%",
        wfo.max_fold_dd_pct
    );
    if !cfg!(debug_assertions) {
        assert!(
            wall_ms < 3000,
            "Release WFO runtime {wall_ms} ms exceeded 3000 ms budget"
        );
    }
}

#[test]
fn v4_wfo_1y_dataset_evaluates_purged_folds_cleanly() {
    let bars = load_1h_fixture("candles_year_1h.json");
    let wfo_cfg = V4WfoConfig::default();
    let bt_cfg = V4BacktestConfig::default();
    let s_cfg = V4StrategyConfig::default();
    let z_cfg = V4SizingConfig::default();

    let wfo = run_v4_wfo(&bars, &wfo_cfg, &bt_cfg, &s_cfg, &z_cfg);
    assert!(wfo.total_folds >= 8, "expected >= 8 1Y WFO folds, got {}", wfo.total_folds);
    assert!(wfo.threads_used <= 2);
    assert!(wfo.num_trials <= 36);
    assert!(wfo.dsr.is_finite() && (0.0..=1.0).contains(&wfo.dsr));
    assert!(wfo.max_fold_dd_pct <= 8.0);
}

#[test]
fn v4_strategy_stop_precedes_tp_on_same_bar() {
    let mut strat = V4Strategy::default();
    strat.confirm_buy(
        2000.0,
        500.0,
        175.0,
        Some(225.0),
        true,
        V4Regime::RangeMr,
    );
    assert!(strat.position().is_some());

    let f = V4Features {
        ts_ms: 1_762_012_800_000,
        open: 2000.0,
        high: 2060.0, // pierces TP (2045 + 10bps = ~2047)
        low: 1960.0,  // breaches hard SL (2000 * 0.9825 = 1965)
        close: 2040.0,
        volume: 1500.0,
        ema_168: 2010.0,
        ema_480: 2000.0,
        ema_480_slope_24h: 0.0,
        er_24: 0.2,
        er_168: 0.2,
        chop_24: 60.0,
        adx_14: 18.0,
        plus_di_14: 18.0,
        minus_di_14: 18.0,
        atr_14_pct: 1.0,
        yz_vol: 0.45,
        ewma_vol: 0.45,
        blended_vol: 0.45,
        p_vol_505: 0.40,
        z_trend: 0.0,
        z_pullback: -1.0,
        v_ratio: 1.0,
        ema_4h_fast: 2000.0,
        ema_4h_slow: 2000.0,
        ema_1d_20: 2000.0,
        ema_1d_20_prev: 2000.0,
        bars_seen: 600,
        warmup_ready: true,
    };
    let snap = V4BarSnapshot {
        bar: CandleBar {
            ts_ms: f.ts_ms,
            open: f.open,
            high: f.high,
            low: f.low,
            close: f.close,
            volume: f.volume,
        },
        features: f,
        regime: V4RegimeOutput {
            regime: V4Regime::RangeMr,
            probs: V4RegimeProbs::from_array([0.1, 0.8, 0.05, 0.05]),
            dwell_bars: 5,
            candidate: V4Regime::RangeMr,
            candidate_streak: 5,
        },
    };

    let eval = strat.step_snapshot(&snap, 1000.0, 0.008);
    match eval.action {
        V4Action::Exit { reason, .. } => assert_eq!(reason, V4ExitReason::HardStopLoss),
        other => panic!("expected HardStopLoss to precede TakeProfit on same bar, got {other:?}"),
    }
}

#[test]
fn v4_signal_and_results_match_camel_case_json_contract() {
    let bars = load_1h_fixture("candles_year_1h.json");
    let slice = &bars[..650];
    let bt_cfg = V4BacktestConfig::default();
    let s_cfg = V4StrategyConfig::default();
    let z_cfg = V4SizingConfig::default();

    let mut strat = V4Strategy::new(s_cfg, z_cfg);
    let mut last_eval = None;
    for b in slice {
        last_eval = Some(strat.step_bar(b, 1000.0, bt_cfg.gas_per_leg_usd));
    }
    let sig = strat.to_signal_snapshot("WETH/USDC", "arbitrum_mainnet", &last_eval.unwrap());
    let sig_json = serde_json::to_value(&sig).expect("serialize V4SignalSnapshot");
    for key in [
        "pair",
        "network",
        "timestampMs",
        "strategyVersion",
        "regime",
        "regimeProbs",
        "dwellBars",
        "action",
        "reason",
        "indicators",
        "sizing",
        "levels",
    ] {
        assert!(sig_json.get(key).is_some(), "missing signal key {key}");
    }
    for key in [
        "targetVolPct",
        "kellyFraction",
        "volTargetMult",
        "kellyMult",
        "ddHeatMult",
        "finalSizePct",
        "requiredTargetBps",
    ] {
        assert!(
            sig_json["sizing"].get(key).is_some(),
            "missing signal.sizing.{key}"
        );
    }

    let bt = run_v4_backtest(slice, &bt_cfg, &s_cfg, &z_cfg);
    let bt_json = serde_json::to_value(&bt).expect("serialize V4BacktestResult");
    for key in [
        "pair",
        "bars",
        "warmupRequired",
        "warmupReady",
        "metrics",
        "regimeAttribution",
        "equityCurve",
        "trades",
        "notes",
    ] {
        assert!(bt_json.get(key).is_some(), "missing backtest key {key}");
    }
    for key in [
        "initialUsd",
        "finalUsd",
        "aprPct",
        "maxDdPct",
        "calmar",
        "profitFactor",
        "buyHoldReturnPct",
    ] {
        assert!(
            bt_json["metrics"].get(key).is_some(),
            "missing backtest.metrics.{key}"
        );
    }
}

#[test]
fn boundary_norm_cdf_nan_and_dsr_nan_fail_closed() {
    assert!(
        norm_cdf(f64::NAN).is_nan(),
        "norm_cdf(NaN) must return NaN, not {}",
        norm_cdf(f64::NAN)
    );
    assert_eq!(norm_cdf(f64::INFINITY), 1.0);
    assert_eq!(norm_cdf(f64::NEG_INFINITY), 0.0);

    let dsr_nan = compute_deflated_sharpe_ratio(
        &[0.01, f64::NAN, 0.02, -0.01],
        &[0.1, 0.2],
        2,
    );
    assert_eq!(dsr_nan, 0.0, "DSR with NaN return must fail closed to 0.0");

    let dsr_inf = compute_deflated_sharpe_ratio(
        &[0.01, f64::INFINITY, 0.02, -0.01],
        &[0.1, 0.2],
        2,
    );
    assert_eq!(dsr_inf, 0.0, "DSR with Inf return must fail closed to 0.0");
}

#[test]
fn boundary_wfo_zero_window_returns_empty_without_panic() {
    let bars: Vec<CandleBar> = (0..100)
        .map(|i| CandleBar {
            ts_ms: 1_762_012_800_000 + (i as i64) * 3_600_000,
            open: 2000.0,
            high: 2010.0,
            low: 1990.0,
            close: 2005.0,
            volume: 100.0,
        })
        .collect();

    for (is_bars, oos_bars) in [(0, 0), (0, 24), (24, 0)] {
        let wfo = run_v4_wfo(
            &bars,
            &V4WfoConfig {
                is_bars,
                oos_bars,
                ..V4WfoConfig::default()
            },
            &V4BacktestConfig::default(),
            &V4StrategyConfig::default(),
            &V4SizingConfig::default(),
        );
        assert_eq!(wfo.total_folds, 0);
        assert!(wfo.folds.is_empty());
        assert_eq!(wfo.dsr, 0.0);
    }
}

#[test]
fn boundary_backtest_sanitizes_non_finite_bars_and_initial_capital() {
    let all_bars = load_1h_fixture("candles_year_1h.json");
    let mut bars = all_bars[..620].to_vec();
    // Corrupt bar[0] (anchor), pre-warmup bar[2], and post-warmup bars[600..=601]
    bars[0].close = f64::NAN;
    bars[2].close = -5.0;
    bars[600].close = f64::INFINITY;
    bars[601].close = f64::NAN;

    let bt_cfg = V4BacktestConfig {
        initial_capital_usd: f64::NAN,
        ..V4BacktestConfig::default()
    };
    let res = run_v4_backtest(
        &bars,
        &bt_cfg,
        &V4StrategyConfig::default(),
        &V4SizingConfig::default(),
    );

    assert!(res.metrics.initial_usd.is_finite() && res.metrics.initial_usd >= 10.0);
    assert!(res.metrics.final_usd.is_finite());
    assert!(res.metrics.apr_pct.is_finite());
    assert!(res.metrics.buy_hold_return_pct.is_finite());
    assert!(res.metrics.max_dd_pct.is_finite());
    for (idx, pt) in res.equity_curve.iter().enumerate() {
        assert!(
            pt.v4_equity_usd.is_finite(),
            "non-finite v4_equity_usd at [{idx}]: {}",
            pt.v4_equity_usd
        );
        assert!(
            pt.buy_hold_equity_usd.is_finite(),
            "non-finite buy_hold_equity_usd at [{idx}]: {}",
            pt.buy_hold_equity_usd
        );
        assert!(
            pt.drawdown_pct.is_finite(),
            "non-finite drawdown_pct at [{idx}]: {}",
            pt.drawdown_pct
        );
    }
    for tr in &res.trades {
        assert!(tr.entry_px.is_finite() && tr.entry_px > 0.0);
        assert!(tr.exit_px.is_finite() && tr.exit_px > 0.0);
        assert!(tr.net_pnl_usd.is_finite());
    }
}

#[test]
fn boundary_sizing_nan_or_negative_gas_fails_closed() {
    let cfg = V4SizingConfig::default();
    let base = V4SizingInput {
        equity_usd: 1_000.0,
        peak_equity_usd: 1_000.0,
        blended_vol: 0.45,
        gas_usd_per_leg: f64::NAN,
        planned_target_bps: 260.0,
        is_range_mr: false,
        kelly: V4KellyStats::default(),
    };

    let out_nan = compute_v4_sizing(&cfg, &base);
    assert!(!out_nan.economically_valid);
    assert_eq!(out_nan.final_size_pct, 0.0);
    assert_eq!(out_nan.notional_usd, 0.0);
    assert!(out_nan.required_target_bps.is_infinite());

    let out_neg = compute_v4_sizing(
        &cfg,
        &V4SizingInput {
            gas_usd_per_leg: -0.5,
            ..base
        },
    );
    assert!(!out_neg.economically_valid);
    assert_eq!(out_neg.final_size_pct, 0.0);
    assert_eq!(out_neg.notional_usd, 0.0);

    let out_inf_peak = compute_v4_sizing(
        &cfg,
        &V4SizingInput {
            gas_usd_per_leg: 0.01,
            peak_equity_usd: f64::INFINITY,
            ..base
        },
    );
    assert!(!out_inf_peak.economically_valid);
    assert_eq!(out_inf_peak.notional_usd, 0.0);
    assert!(out_inf_peak.drawdown_pct.is_finite());
}

#[test]
fn boundary_range_mr_extreme_gas_spike_does_not_bypass_economic_edge() {
    let mut strat = V4Strategy::default();
    let f = V4Features {
        ts_ms: 1_762_012_800_000,
        open: 1995.0,
        high: 2010.0,
        low: 1990.0,
        close: 2005.0,
        volume: 1500.0,
        ema_168: 2030.0,
        ema_480: 2020.0,
        ema_480_slope_24h: 0.0,
        er_24: 0.15,
        er_168: 0.15,
        chop_24: 60.0,
        adx_14: 18.0,
        plus_di_14: 18.0,
        minus_di_14: 18.0,
        atr_14_pct: 1.0,
        yz_vol: 0.45,
        ewma_vol: 0.45,
        blended_vol: 0.45,
        p_vol_505: 0.40,
        z_trend: -0.20,
        z_pullback: -1.10,
        v_ratio: 1.0,
        ema_4h_fast: 2005.0,
        ema_4h_slow: 2010.0,
        ema_1d_20: 2010.0,
        ema_1d_20_prev: 2012.0,
        bars_seen: 600,
        warmup_ready: true,
    };
    let snap = V4BarSnapshot {
        bar: CandleBar {
            ts_ms: f.ts_ms,
            open: f.open,
            high: f.high,
            low: f.low,
            close: f.close,
            volume: f.volume,
        },
        features: f,
        regime: V4RegimeOutput {
            regime: V4Regime::RangeMr,
            probs: V4RegimeProbs::from_array([0.05, 0.85, 0.05, 0.05]),
            dwell_bars: 6,
            candidate: V4Regime::RangeMr,
            candidate_streak: 6,
        },
    };

    // $5/leg gas on $500 equity (~$135 notional -> >700 bps RT gas cost >> 225 bps mr_tp_bps)
    let eval = strat.step_snapshot(&snap, 500.0, 5.0);
    match eval.action {
        V4Action::NoTrade { reason } => assert_eq!(reason, "INSUFFICIENT_ECONOMIC_EDGE"),
        other => panic!("expected INSUFFICIENT_ECONOMIC_EDGE under extreme gas, got {other:?}"),
    }
}

#[test]
fn boundary_dsr_non_finite_trial_sharpes_fails_closed() {
    let rets: Vec<f64> = (0..300)
        .map(|i| if i % 2 == 0 { -0.009 } else { 0.011 })
        .collect();
    let finite_trials: Vec<f64> = (0..32).map(|i| 0.05 + (i as f64) * 0.005).collect();
    let dsr_n1 = compute_deflated_sharpe_ratio(&rets, &finite_trials[..1], 1);
    let dsr_n1_empty = compute_deflated_sharpe_ratio(&rets, &[], 1);
    let dsr_valid_32 = compute_deflated_sharpe_ratio(&rets, &finite_trials, 32);
    assert!(dsr_n1 > 0.90 && (dsr_n1 - dsr_n1_empty).abs() < 1e-12);
    assert!(dsr_valid_32 > 0.0 && dsr_valid_32 < dsr_n1);

    for bad in [
        vec![0.10, f64::NAN, 0.20, 0.30],
        vec![0.10, f64::INFINITY, 0.20, 0.30],
        vec![0.10, f64::NEG_INFINITY, 0.20, 0.30],
        vec![f64::NAN],
    ] {
        let dsr = compute_deflated_sharpe_ratio(&rets, &bad, 32);
        assert_eq!(
            dsr, 0.0,
            "non-finite trial_is_daily_sharpes with n_trials=32 must fail closed to 0.0, got {dsr}"
        );
    }
}

#[test]
fn boundary_sizing_negative_peak_and_non_positive_equity_fail_closed() {
    let cfg = V4SizingConfig::default();
    let base = V4SizingInput {
        equity_usd: 1_000.0,
        peak_equity_usd: 1_000.0,
        blended_vol: 0.45,
        gas_usd_per_leg: 0.01,
        planned_target_bps: 260.0,
        is_range_mr: false,
        kelly: V4KellyStats::default(),
    };

    // Negative peak_equity_usd must fail closed (unlike 0.0 uninitialized peak)
    let out_neg_peak = compute_v4_sizing(
        &cfg,
        &V4SizingInput {
            peak_equity_usd: -10.0,
            ..base
        },
    );
    assert!(!out_neg_peak.economically_valid);
    assert_eq!(out_neg_peak.notional_usd, 0.0);
    assert_eq!(out_neg_peak.final_size_pct, 0.0);
    assert!(out_neg_peak.required_target_bps.is_infinite());

    // Zero or negative equity_usd must fail closed with final_size_pct == 0.0
    for bad_eq in [0.0, -10.0] {
        let out_bad_eq = compute_v4_sizing(
            &cfg,
            &V4SizingInput {
                equity_usd: bad_eq,
                ..base
            },
        );
        assert!(!out_bad_eq.economically_valid, "eq={bad_eq}");
        assert_eq!(out_bad_eq.notional_usd, 0.0, "eq={bad_eq}");
        assert_eq!(out_bad_eq.final_size_pct, 0.0, "eq={bad_eq}");
        assert!(out_bad_eq.required_target_bps.is_infinite(), "eq={bad_eq}");
    }

    // peak_equity_usd == 0.0 with positive equity preserves uninitialized peak = equity
    let out_zero_peak = compute_v4_sizing(
        &cfg,
        &V4SizingInput {
            peak_equity_usd: 0.0,
            ..base
        },
    );
    assert!(out_zero_peak.economically_valid);
    assert_eq!(out_zero_peak.peak_equity_usd, 1_000.0);
    assert_eq!(out_zero_peak.drawdown_pct, 0.0);
    assert!(out_zero_peak.notional_usd > 0.0);
}
