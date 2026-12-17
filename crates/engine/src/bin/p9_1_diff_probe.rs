//! Probe đối chiếu vi sai Rust ↔ TS cho P9-1 (bản Rust).
//!
//! Chạy:  `cargo run -q -p engine --bin p9_1_diff_probe > rust.txt`
//!
//! In ra mỗi dòng `case<TAB>field<TAB>value` với CÙNG bộ khoá, CÙNG thứ tự và CÙNG định dạng như
//! `ts_probe.mjs` (script chạy trên `argx/dist` — oracle TS). So hai file bằng `diff` là biết lệch ở đâu;
//! mục tiêu của P9-1: **sai số 0**.
//!
//! Đây là bằng chứng "khớp số" (không phải "gần giống") — chạy được lại bất cứ lúc nào, không cần mạng.

use engine::capital::{
    order_size_usd, sell_size_raw, to_raw_amount_usd, OrderSizeInput, SellSizeInput,
};
use engine::economics::{
    gas_bps_of_notional, gas_cost_usd_raw, required_target_bps, round_trip_cost_bps,
    setup_bps_of_notional, RequiredTargetInput, RoundTripCostInput,
};
use engine::exits::{
    compute_stop_price, compute_target_price, compute_trail_price, decide_exit,
    decide_protective_only, mark_price, on_fill, ExitConfig, ExitCtx, FillEvent, FillKind,
    PositionKind, PositionState, ProtectiveExitCtx, FLAT_STATE,
};
use engine::features::compute_features;
use engine::grid::{
    buy_level, decide_recenter, grid_center, plan_grid_default, regime_changed_materially,
    spacing_bps, target_price, RecenterContext, GRID_DEFAULTS,
};
use engine::regime::{
    classify_regime, flat_candles, gen_candles, regime_allows_entry, regime_to_strategy, Candle,
    Regime,
};
use engine::tier::{
    initial_tier_state, next_tier_state, resolve_tier, Tier, TierState, TierThresholds,
    TIER_UPGRADE_STREAK,
};

fn num(case: &str, field: &str, v: impl std::fmt::Display) {
    println!("{case}\t{field}\t{v}");
}

fn num_opt_str(case: &str, field: &str, v: Option<&'static str>) {
    println!("{case}\t{field}\t{}", v.unwrap_or("null"));
}

fn main() {
    // ───────────────────────────── economics (§59/§61/§62/§63/§65) ─────────────────────────────
    const ETH_USD: f64 = 2714.0;
    const GAS_PRICE_WEI: u128 = 20_000_000;
    const Q005_IMPACT: f64 = 2.5;
    const Q005_FEE: f64 = 500.0;
    const Q005_GAS: u128 = 96318;

    let target_bps_for = |notional_usd: f64, approvals_done: Option<bool>| {
        let gas_usd = gas_cost_usd_raw(Q005_GAS, GAS_PRICE_WEI, ETH_USD);
        required_target_bps(RequiredTargetInput {
            cost: RoundTripCostInput {
                entry_quote_cost_bps: Q005_IMPACT + (Q005_FEE / 100.0) / 2.0,
                exit_cost_margin_bps: 10.0,
                gas_usd_entry: gas_usd,
                gas_usd_exit: gas_usd,
                notional_usd,
                setup_gas_usd: Some(0.05),
                setup_amortize_cycles: Some(10.0),
                approvals_done,
            },
            cost_safety_mult: 1.5,
            min_net_profit_bps: 30.0,
        })
    };

    num(
        "economics.gas_cost_usd.96318@0.02gwei",
        "usd",
        gas_cost_usd_raw(Q005_GAS, GAS_PRICE_WEI, ETH_USD),
    );
    num(
        "economics.gas_bps_of_notional.3.54",
        "bps",
        gas_bps_of_notional(gas_cost_usd_raw(Q005_GAS, GAS_PRICE_WEI, ETH_USD), 3.54),
    );
    num(
        "economics.setup_bps_of_notional.0.05/10/3.54",
        "bps",
        setup_bps_of_notional(0.05, 10.0, 3.54),
    );
    num(
        "economics.required_target_bps.n3.54",
        "bps",
        target_bps_for(3.54, None),
    );
    num(
        "economics.required_target_bps.n25",
        "bps",
        target_bps_for(25.0, None),
    );
    num(
        "economics.required_target_bps.n23.5",
        "bps",
        target_bps_for(23.5, None),
    );
    num(
        "economics.required_target_bps.n3.54.approvalsDone",
        "bps",
        target_bps_for(3.54, Some(true)),
    );
    {
        let gas = gas_cost_usd_raw(94150, GAS_PRICE_WEI, ETH_USD);
        let base = RoundTripCostInput::new(6.2, 10.0, gas, gas, 3.7);
        // §65: bản Rust KHÔNG có trường slippage (không có đường trừ nó như chi phí); bản TS nhét thêm
        // `slippageBps: 75` và phải ra CÙNG số này.
        num(
            "economics.round_trip.base",
            "bps",
            round_trip_cost_bps(base),
        );
        num(
            "economics.round_trip.base.approvalsDone",
            "bps",
            round_trip_cost_bps(RoundTripCostInput {
                approvals_done: Some(true),
                ..base
            }),
        );
    }

    // ───────────────────────────── grid (§28-30) ─────────────────────────────
    num(
        "grid.spacing.atr0.05",
        "bps",
        spacing_bps(0.05, GRID_DEFAULTS),
    );
    num(
        "grid.spacing.atr10",
        "bps",
        spacing_bps(10.0, GRID_DEFAULTS),
    );
    num(
        "grid.spacing.atr1.507",
        "bps",
        spacing_bps(1.507, GRID_DEFAULTS),
    );
    num("grid.spacing.atr1", "bps", spacing_bps(1.0, GRID_DEFAULTS));
    num("grid.spacing.atr2", "bps", spacing_bps(2.0, GRID_DEFAULTS));
    num(
        "grid.spacing.atrNaN",
        "bps",
        spacing_bps(f64::NAN, GRID_DEFAULTS),
    );
    num(
        "grid.center.mk5",
        "center",
        grid_center(&mk(&[10.0, 20.0, 30.0, 40.0, 50.0]), 96.0),
    );
    num(
        "grid.center.mk5.w4",
        "center",
        grid_center(&mk(&[999.0, 1.0, 2.0, 3.0, 4.0]), 4.0),
    );
    num("grid.buy_level.2000/121", "price", buy_level(2000.0, 121.0));
    num(
        "grid.target_price.1975.95/150",
        "price",
        target_price(1975.95, 150.0),
    );
    {
        let c = gen_candles(500, 0.0, 1.5, 9);
        let f = compute_features(&c);
        let plan = plan_grid_default(&c, f.atr_pct, GRID_DEFAULTS)
            .expect("500 nến hợp lệ ⇒ phải có kế hoạch");
        num("grid.plan.500c.seed9", "center", plan.center);
        num("grid.plan.500c.seed9", "spacingBps", plan.spacing_bps);
        num("grid.plan.500c.seed9", "buyLevel", plan.buy_level);
        num("grid.plan.500c.seed9", "bars", plan.bars);
    }
    {
        let base = RecenterContext {
            center: 2000.0,
            price: 2000.0,
            atr_abs: 10.0,
            regime: Regime::Sideways,
            prev_regime: Regime::Sideways,
            last_recenter_ms: 0.0,
            now_ms: 10.0 * 3_600_000.0,
        };
        let cases: [(&str, RecenterContext); 7] = [
            (
                "price1975.bien",
                RecenterContext {
                    price: 1975.0,
                    ..base
                },
            ),
            (
                "price2026.vuot",
                RecenterContext {
                    price: 2026.0,
                    ..base
                },
            ),
            (
                "regimeChanged.trend_up",
                RecenterContext {
                    regime: Regime::TrendUp,
                    price: 2001.0,
                    ..base
                },
            ),
            (
                "centerNaN",
                RecenterContext {
                    center: f64::NAN,
                    ..base
                },
            ),
            (
                "cooldown59p",
                RecenterContext {
                    price: 2100.0,
                    last_recenter_ms: 1_000_000.0,
                    now_ms: 1_000_000.0 + 59.0 * 60_000.0,
                    ..base
                },
            ),
            (
                "cooldown60p",
                RecenterContext {
                    price: 2100.0,
                    last_recenter_ms: 1_000_000.0,
                    now_ms: 1_000_000.0 + 60.0 * 60_000.0,
                    ..base
                },
            ),
            (
                "atr0.gia150",
                RecenterContext {
                    center: 100.0,
                    price: 150.0,
                    atr_abs: 0.0,
                    regime: Regime::Quiet,
                    prev_regime: Regime::Quiet,
                    ..base
                },
            ),
        ];
        for (tag, ctx) in cases {
            let d = decide_recenter(ctx, GRID_DEFAULTS);
            num(&format!("grid.recenter.{tag}"), "recenter", d.recenter);
            num(&format!("grid.recenter.{tag}"), "reason", d.reason.as_str());
        }
        num(
            "grid.regime_class.sideways/quiet",
            "changed",
            regime_changed_materially(Regime::Sideways, Regime::Quiet),
        );
    }

    // ───────────────────────────── regime (§31-39, §100/§5148) ─────────────────────────────
    {
        let c = gen_candles(500, 0.3, 1.5, 7);
        let m = classify_regime(&c);
        for (k, v) in [
            ("adx", m.adx),
            ("plusDI", m.plus_di),
            ("minusDI", m.minus_di),
            ("atrPct", m.atr_pct),
            ("bbWidth", m.bb_width),
            ("ema50Slope", m.ema50_slope),
            ("range50", m.range50),
        ] {
            num("regime.classify.500c.seed7", k, v);
        }
        num("regime.classify.500c.seed7", "regime", m.regime.as_str());
        num(
            "regime.classify.500c.seed7",
            "dataSufficient",
            m.data_sufficient,
        );
        num(
            "regime.classify.500c.seed7",
            "trendStrength",
            m.scores.trend_strength,
        );
        num(
            "regime.classify.500c.seed7",
            "panicScore",
            m.scores.panic_score,
        );
        num(
            "regime.classify.500c.seed7",
            "rangeScore",
            m.scores.range_score,
        );
    }
    {
        let m399 = classify_regime(&gen_candles(399, 0.2, 1.0, 42));
        num(
            "regime.classify.399c",
            "dataSufficient",
            m399.data_sufficient,
        );
        num("regime.classify.399c", "regime", m399.regime.as_str());
        let up = classify_regime(&gen_candles(500, 1.2, 0.4, 42));
        num("regime.classify.500c.trendUp", "regime", up.regime.as_str());
        num(
            "regime.classify.500c.trendUp",
            "trendStrength",
            up.scores.trend_strength,
        );
        let trend_wide_bb = classify_regime(&gen_candles(260, 1.5, 3.0, 42));
        num(
            "regime.classify.260c.trendTruocVolatile",
            "regime",
            trend_wide_bb.regime.as_str(),
        );
        num(
            "regime.classify.260c.trendTruocVolatile",
            "bbWidth",
            trend_wide_bb.bb_width,
        );
        // VÙNG GIAO: thỏa điều kiện volatile (atrPct>4 && bbWidth>4) VÀ điều kiện trend (thô >= 70)
        // ⇒ chỉ THỨ TỰ XÉT quyết định kết quả (§31).
        let overlap_trend = classify_regime(&gen_candles(260, 4.0, 12.0, 2));
        num(
            "regime.classify.260c.vungGiao.trendUp",
            "regime",
            overlap_trend.regime.as_str(),
        );
        num(
            "regime.classify.260c.vungGiao.trendUp",
            "atrPct",
            overlap_trend.atr_pct,
        );
        num(
            "regime.classify.260c.vungGiao.trendUp",
            "bbWidth",
            overlap_trend.bb_width,
        );
        num(
            "regime.classify.260c.vungGiao.trendUp",
            "adx",
            overlap_trend.adx,
        );
        let overlap_vol = classify_regime(&gen_candles(260, 2.0, 15.0, 3));
        num(
            "regime.classify.260c.vungGiao.volatile",
            "regime",
            overlap_vol.regime.as_str(),
        );
        num(
            "regime.classify.260c.vungGiao.volatile",
            "atrPct",
            overlap_vol.atr_pct,
        );
        num(
            "regime.classify.260c.vungGiao.volatile",
            "bbWidth",
            overlap_vol.bb_width,
        );
        num(
            "regime.classify.260c.vungGiao.volatile",
            "adx",
            overlap_vol.adx,
        );
        num(
            "regime.classify.260c.vungGiao.volatile",
            "trendStrengthRounded",
            overlap_vol.scores.trend_strength,
        );
        let wild = classify_regime(&gen_candles(260, 0.0, 9.0, 42));
        num(
            "regime.classify.260c.noise9",
            "regime",
            wild.regime.as_str(),
        );
        num(
            "regime.classify.260c.noise9",
            "panicScore",
            wild.scores.panic_score,
        );
        let flat_m = classify_regime(&flat_candles(80, 100.0));
        num("regime.classify.flat80", "adx", flat_m.adx);
        num("regime.classify.flat80", "atrPct", flat_m.atr_pct);
        num(
            "regime.classify.flat80",
            "dataSufficient",
            flat_m.data_sufficient,
        );
        for r in [
            Regime::TrendUp,
            Regime::TrendDown,
            Regime::Sideways,
            Regime::Volatile,
            Regime::Quiet,
        ] {
            num(
                &format!("regime.to_strategy.{}.dataSufficient=false", r.as_str()),
                "strategy",
                regime_to_strategy(r, false),
            );
        }
        num(
            "regime.to_strategy.sideways.dataSufficient=true",
            "strategy",
            regime_to_strategy(Regime::Sideways, true),
        );
        num(
            "regime.to_strategy.trend_down.dataSufficient=true",
            "strategy",
            regime_to_strategy(Regime::TrendDown, true),
        );
        num(
            "regime.allows_entry.399c",
            "allows",
            regime_allows_entry(&m399),
        );
        num(
            "regime.allows_entry.trendUp",
            "allows",
            regime_allows_entry(&up),
        );
    }

    // ───────────────────────────── features (§28-39) ─────────────────────────────
    {
        let f = compute_features(&gen_candles(500, 0.3, 1.5, 7));
        for (k, v) in [
            ("atrPct", f.atr_pct),
            ("atrAbs", f.atr_abs),
            ("adx", f.adx),
            ("plusDI", f.plus_di),
            ("minusDI", f.minus_di),
            ("bbWidthPct", f.bb_width_pct),
            ("ema50SlopePct", f.ema50_slope_pct),
            ("range50Pct", f.range50_pct),
            ("lastClose", f.last_close),
        ] {
            num("features.500c.seed7", k, v);
        }
        num("features.500c.seed7", "bars", f.bars);
        num("features.500c.seed7", "regime", f.regime.as_str());
        num("features.500c.seed7", "dataSufficient", f.data_sufficient);
        let f_flat = compute_features(&flat_candles(80, 100.0));
        num("features.flat80", "atrPct", f_flat.atr_pct);
        num("features.flat80", "bbWidthPct", f_flat.bb_width_pct);
        num("features.flat80", "range50Pct", f_flat.range50_pct);
        num("features.flat80", "regime", f_flat.regime.as_str());
        let f299 = compute_features(&gen_candles(299, 0.3, 1.0, 42));
        num("features.299c", "dataSufficient", f299.data_sufficient);
        let f_empty = compute_features(&[]);
        num("features.empty", "bars", f_empty.bars);
        num("features.empty", "lastClose", f_empty.last_close);
        num("features.empty", "atrPct", f_empty.atr_pct);
    }

    // ───────────────────────────── exits (Part D, §85-86/§99/§108) ─────────────────────────────
    const ENTRY_MS: f64 = 1_000_000.0;
    let exit_cfg = ExitConfig {
        stop_atr_mult: 2.5,
        stop_min_bps: 300.0,
        stop_max_bps: 800.0,
        max_hold_hours: 96.0,
        trail_atr_mult: 2.5,
    };
    let long_state = PositionState {
        position: PositionKind::Long,
        entry_price: 100.0,
        entry_at_ms: ENTRY_MS,
        peak_price: 100.0,
    };
    let exit_ctx = ExitCtx {
        now_ms: ENTRY_MS + 3_600_000.0,
        price: 100.0,
        atr_pct_1h: 1.57,
        regime: Regime::Sideways,
        adverse_regime_bars: 0.0,
        planned_spacing_bps: 200.0,
        required_target_bps: 150.0,
    };
    num(
        "exits.stop_price.atr0.5.kepSan",
        "price",
        compute_stop_price(100.0, 0.5, exit_cfg),
    );
    num(
        "exits.stop_price.atr8.kepTran",
        "price",
        compute_stop_price(100.0, 8.0, exit_cfg),
    );
    num(
        "exits.stop_price.atr1.57",
        "price",
        compute_stop_price(100.0, 1.57, exit_cfg),
    );
    num(
        "exits.trail_price.peak110.atr1.57.price104",
        "price",
        compute_trail_price(110.0, 1.57, 104.0, exit_cfg),
    );
    num(
        "exits.target_price.100.spacing200",
        "price",
        compute_target_price(100.0, 200.0),
    );
    {
        let target = 100.0 * (200.0_f64 / 10_000.0).exp();
        let cases: [(&str, PositionState, ExitCtx); 11] = [
            ("long.wait", long_state, exit_ctx),
            (
                "long.targetHitBienBang",
                long_state,
                ExitCtx {
                    price: target,
                    ..exit_ctx
                },
            ),
            (
                "long.trendUp.trail",
                PositionState {
                    peak_price: 110.0,
                    ..long_state
                },
                ExitCtx {
                    regime: Regime::TrendUp,
                    price: 104.0,
                    ..exit_ctx
                },
            ),
            (
                "long.trendUp.trailingChuaBat",
                PositionState {
                    peak_price: 110.0,
                    ..long_state
                },
                ExitCtx {
                    regime: Regime::TrendUp,
                    price: 104.0,
                    required_target_bps: 2000.0,
                    ..exit_ctx
                },
            ),
            (
                "long.stopAtr",
                long_state,
                ExitCtx {
                    price: 96.0,
                    ..exit_ctx
                },
            ),
            (
                "long.timeStop",
                long_state,
                ExitCtx {
                    now_ms: ENTRY_MS + 96.0 * 3_600_000.0,
                    ..exit_ctx
                },
            ),
            (
                "long.regimeExit",
                long_state,
                ExitCtx {
                    regime: Regime::TrendDown,
                    adverse_regime_bars: 1.0,
                    ..exit_ctx
                },
            ),
            (
                "long.volatileKhongPhaiPanic",
                long_state,
                ExitCtx {
                    regime: Regime::Volatile,
                    adverse_regime_bars: 5.0,
                    ..exit_ctx
                },
            ),
            (
                "long.priceNaN",
                long_state,
                ExitCtx {
                    price: f64::NAN,
                    ..exit_ctx
                },
            ),
            (
                "long.peakRac",
                PositionState {
                    peak_price: 90.0,
                    ..long_state
                },
                exit_ctx,
            ),
            ("flat", FLAT_STATE, exit_ctx),
        ];
        for (tag, s, c) in cases {
            let d = decide_exit(s, c, exit_cfg);
            num_opt_str(
                &format!("exits.decide.{tag}"),
                "intent",
                d.intent.map(|i| i.as_str()),
            );
            num(&format!("exits.decide.{tag}"), "reason", d.reason.as_str());
        }
    }
    {
        let p = ProtectiveExitCtx {
            now_ms: ENTRY_MS + 3_600_000.0,
            price: 100.0,
            atr_pct_1h: 1.57,
        };
        let cases: [(&str, PositionState, ProtectiveExitCtx); 6] = [
            ("long.wait", long_state, p),
            (
                "long.stopAtr.atr0(=>san300)",
                long_state,
                ProtectiveExitCtx {
                    price: 96.5,
                    atr_pct_1h: 0.0,
                    ..p
                },
            ),
            (
                "long.timeStop",
                long_state,
                ProtectiveExitCtx {
                    now_ms: ENTRY_MS + 96.0 * 3_600_000.0,
                    ..p
                },
            ),
            (
                "long.targetKhongApDung",
                long_state,
                ProtectiveExitCtx {
                    price: 100.0 * (200.0_f64 / 10_000.0).exp() * 1.001,
                    ..p
                },
            ),
            (
                "long.peakRac.vanThoat",
                PositionState {
                    peak_price: 90.0,
                    ..long_state
                },
                ProtectiveExitCtx { price: 95.0, ..p },
            ),
            ("flat", FLAT_STATE, p),
        ];
        for (tag, s, c) in cases {
            let d = decide_protective_only(s, c, exit_cfg);
            num_opt_str(
                &format!("exits.protective.{tag}"),
                "intent",
                d.intent.map(|i| i.as_str()),
            );
            num(
                &format!("exits.protective.{tag}"),
                "reason",
                d.reason.as_str(),
            );
        }
    }
    {
        let s = on_fill(
            FLAT_STATE,
            FillEvent {
                kind: FillKind::Buy,
                price: 101.25,
                at_ms: 42_000.0,
            },
        );
        num("exits.onFill.buy", "position", s.position.as_str());
        num("exits.onFill.buy", "entryPrice", s.entry_price);
        num("exits.onFill.buy", "peakPrice", s.peak_price);
        let marked = mark_price(s, 112.5);
        num("exits.markPrice.set112.5", "peakPrice", marked.peak_price);
        let marked_down = mark_price(marked, 107.0);
        num(
            "exits.markPrice.khongGiam",
            "peakPrice",
            marked_down.peak_price,
        );
        let after = on_fill(
            marked,
            FillEvent {
                kind: FillKind::Exit,
                price: 140.0,
                at_ms: 999.0,
            },
        );
        num("exits.onFill.exit", "position", after.position.as_str());
        num("exits.onFill.exit", "entryPrice", after.entry_price);
    }

    // ───────────────────────────── capital (§42-44, P4 GATE) ─────────────────────────────
    for (tag, deployable) in [
        ("d3.dungSan", 3.0),
        ("d2.999", 2.999),
        ("d25.dungTran", 25.0),
        ("d100", 100.0),
    ] {
        let r = order_size_usd(OrderSizeInput {
            deployable_usd: deployable,
            min_order_usd: 3.0,
            live_notional_cap_usd: 25.0,
        });
        num(&format!("capital.order_size.{tag}"), "usd", r.usd);
        num_opt_str(
            &format!("capital.order_size.{tag}"),
            "reason",
            r.reason.map(|c| c.as_str()),
        );
    }
    {
        let r = order_size_usd(OrderSizeInput {
            deployable_usd: 10.0,
            min_order_usd: 3.0,
            live_notional_cap_usd: 2.0,
        });
        num("capital.order_size.tranDuoiSan", "usd", r.usd);
        num_opt_str(
            "capital.order_size.tranDuoiSan",
            "reason",
            r.reason.map(|c| c.as_str()),
        );
    }
    {
        let sell0 = sell_size_raw(SellSizeInput {
            inventory_raw: 0,
            decimals: 18,
        });
        num("capital.sell_size.rong", "raw", sell0.raw);
        num_opt_str(
            "capital.sell_size.rong",
            "reason",
            sell0.reason.map(|c| c.as_str()),
        );
        let sell = sell_size_raw(SellSizeInput {
            inventory_raw: 5_500_000_000_000_000,
            decimals: 18,
        });
        num("capital.sell_size.0.0055weth", "raw", sell.raw);
        num("capital.sell_size.0.0055weth", "units", sell.units);
    }
    num(
        "capital.to_raw.3.54/1/6",
        "raw",
        to_raw_amount_usd(3.54, 1.0, 6),
    );
    num(
        "capital.to_raw.3.7/2714/18",
        "raw",
        to_raw_amount_usd(3.7, 2714.0, 18),
    );
    num(
        "capital.to_raw.3.7/2714/6",
        "raw",
        to_raw_amount_usd(3.7, 2714.0, 6),
    );
    num(
        "capital.to_raw.5.9/2/0",
        "raw",
        to_raw_amount_usd(5.9, 2.0, 0),
    );
    num(
        "capital.to_raw.4/2/0",
        "raw",
        to_raw_amount_usd(4.0, 2.0, 0),
    );

    // ───────────────────────────── tier (Part J.2/J.5, §C12.2 hướng A) ─────────────────────────────
    let th = TierThresholds {
        min_order_usd: 3.0,
        t1_max_usd: 25.0,
        t2_max_usd: 250.0,
        t3_max_usd: 2500.0,
    };
    for v in [
        0.0, 2.99, 3.0, 3.91, 25.0, 25.01, 250.0, 250.01, 2500.0, 2500.01,
    ] {
        num(
            &format!("tier.resolve.{v}"),
            "tier",
            resolve_tier(v, th).as_str(),
        );
    }
    {
        let mut st = TierState {
            tier: Tier::T1,
            upgrade_streak: 0,
        };
        for i in 1..=12u32 {
            let step = next_tier_state(st, 100.0, th, TIER_UPGRADE_STREAK);
            num(
                &format!("tier.upgrade.chuKy{i}"),
                "tier",
                step.state.tier.as_str(),
            );
            num(
                &format!("tier.upgrade.chuKy{i}"),
                "streak",
                step.state.upgrade_streak,
            );
            num_opt_str(
                &format!("tier.upgrade.chuKy{i}"),
                "reason",
                step.change.map(|c| c.reason.as_str()),
            );
            st = step.state;
        }
    }
    {
        let down = next_tier_state(
            TierState {
                tier: Tier::T2,
                upgrade_streak: 5,
            },
            4.0,
            th,
            TIER_UPGRADE_STREAK,
        );
        num("tier.downgrade.t2->t1", "tier", down.state.tier.as_str());
        num_opt_str(
            "tier.downgrade.t2->t1",
            "reason",
            down.change.map(|c| c.reason.as_str()),
        );
        num("tier.downgrade.t2->t1", "streak", down.state.upgrade_streak);
        let boot = initial_tier_state(3.91, th);
        num("tier.initial.3.91", "tier", boot.tier.as_str());
        num("tier.initial.3.91", "streak", boot.upgrade_streak);
    }
}

/// Nến có giá đóng cho trước (mọi trường = `v`) — để kiểm trung vị bằng tay.
fn mk(closes: &[f64]) -> Vec<Candle> {
    closes
        .iter()
        .enumerate()
        .map(|(i, v)| Candle {
            ts: i as i64,
            open: *v,
            high: *v,
            low: *v,
            close: *v,
            volume: 1.0,
        })
        .collect()
}
