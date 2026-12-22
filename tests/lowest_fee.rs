#![allow(unused_imports)]

mod common;
use bdk_coin_select::metrics::{Changeless, LowestFee};
use bdk_coin_select::{
    BnbMetric, Candidate, ChangePolicy, CoinSelector, Drain, DrainWeights, FeeRate, NoBnbSolution,
    Replace, Target, TargetFee, TargetOutputs, TXIN_BASE_WEIGHT, TXOUT_BASE_WEIGHT,
    TX_FIXED_FIELD_WEIGHT,
};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig {
        ..Default::default()
    })]

    #[test]
    #[cfg(not(debug_assertions))] // too slow if compiling for debug
    fn can_eventually_find_best_solution(
        n_candidates in 1..20_usize,        // candidates (n)
        target_value in 500..500_000_u64,   // target value (sats)
        n_target_outputs in 1usize..150,    // the number of outputs we're funding
        target_weight in 0..10_000_u32,         // the sum of the weight of the outputs (wu)
        replace in common::maybe_replace(0u64..10_000), // The weight of the transaction we're replacing
        feerate in 1.0..100.0_f64,          // feerate (sats/vb)
        feerate_lt_diff in -5.0..50.0_f64,  // longterm feerate diff (sats/vb)
        drain_weight in 100..=500_u32,      // drain weight (wu)
        drain_spend_weight in 1..=2000_u32, // drain spend weight (wu)
        drain_dust in 100..=1000_u64,       // drain dust (sats)
        n_drain_outputs in 1usize..150,     // the number of drain outputs
        max_weight in common::maybe_max_weight(500u64..4_000), // optional max tx weight cap (wu)
    ) {
        let params = common::StrategyParams { n_candidates, target_value, n_target_outputs, target_weight, replace, feerate, feerate_lt_diff, drain_weight, drain_spend_weight, drain_dust, n_drain_outputs , max_weight };
        let candidates = common::gen_candidates(params.n_candidates);
        let metric = params.lowest_fee_metric();
        common::can_eventually_find_best_solution(params, candidates, metric)?;
    }

    #[test]
    #[cfg(not(debug_assertions))] // too slow if compiling for debug
    fn ensure_bound_is_not_too_tight(
        n_candidates in 0..15_usize,        // candidates (n)
        target_value in 500..500_000_u64,   // target value (sats)
        n_target_outputs in 1usize..150,    // the number of outputs we're funding
        target_weight in 0..10_000_u32,         // the sum of the weight of the outputs (wu)
        replace in common::maybe_replace(0u64..10_000), // The weight of the transaction we're replacing
        feerate in 1.0..100.0_f64,          // feerate (sats/vb)
        feerate_lt_diff in -5.0..50.0_f64,  // longterm feerate diff (sats/vb)
        drain_weight in 100..=500_u32,      // drain weight (wu)
        drain_spend_weight in 1..=2000_u32, // drain spend weight (wu)
        drain_dust in 100..=1000_u64,       // drain dust (sats)
        n_drain_outputs in 1usize..150,     // the number of drain outputs
        max_weight in common::maybe_max_weight(500u64..4_000), // optional max tx weight cap (wu)
    ) {
        let params = common::StrategyParams { n_candidates, target_value, n_target_outputs, target_weight, replace, feerate, feerate_lt_diff, drain_weight, drain_spend_weight, drain_dust, n_drain_outputs , max_weight };
        let candidates = common::gen_candidates(params.n_candidates);
        let metric = params.lowest_fee_metric();
        common::ensure_bound_is_not_too_tight(params, candidates, metric)?;
    }

    #[test]
    #[cfg(not(debug_assertions))] // too slow if compiling for debug
    fn identical_candidates(
        n_candidates in 30..300_usize,
        target_value in 50_000..500_000_u64,   // target value (sats)
        n_target_outputs in 1usize..150,    // the number of outputs we're funding
        target_weight in 0..10_000_u32,         // the sum of the weight of the outputs (wu)
        replace in common::maybe_replace(0u64..10_000), // The weight of the transaction we're replacing
        feerate in 1.0..100.0_f64,          // feerate (sats/vb)
        feerate_lt_diff in -5.0..50.0_f64,  // longterm feerate diff (sats/vb)
        drain_weight in 100..=500_u32,      // drain weight (wu)
        drain_spend_weight in 1..=2000_u32, // drain spend weight (wu)
        drain_dust in 100..=1000_u64,       // drain dust (sats)
        n_drain_outputs in 1usize..150,     // the number of drain outputs
        // No `max_weight` here: `n` is too large for the exhaustive oracle, and this test's
        // impossibility check relies on the (value-only) `is_fundable`, so a weight cap
        // (which BnB could fail on while value is reachable) would break it. Cap handling is
        // covered by `bnb_respects_max_weight` and `can_eventually_find_best_solution`.
    ) {
        println!("== TEST ==");

        let params = common::StrategyParams { n_candidates, target_value, n_target_outputs, target_weight, replace, feerate, feerate_lt_diff, drain_weight, drain_spend_weight, drain_dust, n_drain_outputs, max_weight: None };
        println!("{:?}", params);

        let candidates = vec![
            Candidate {
                value: 20_000,
                weight: TXIN_BASE_WEIGHT + 64 + 32,
                input_count: 1,
            };
            params.n_candidates
        ];

        let mut cs = CoinSelector::new(&candidates, params.target());

        let metric = params.lowest_fee_metric();
        let is_impossible = !cs.is_fundable();
        match common::bnb_search(&mut cs, metric, params.n_candidates * 10) {
            Ok((score, rounds)) => {
                // the +1 is because the iterator will always try selecting nothing as a solution so we have
                // to do one extra iteration to try that
                prop_assert!(rounds <= params.n_candidates + 1, "\t\tscore={} rounds={}", score, rounds)
            },
            Err(_e) => assert!(is_impossible),
        }
    }

    #[test]
    #[cfg(not(debug_assertions))] // too slow if compiling for debug
    fn compare_against_benchmarks(
        // `n` is kept small: the no-solution branch asserts against `exact_selection_possible`,
        // an exhaustive O(2^n) oracle (needed because it must be exact w.r.t. the weight cap).
        n_candidates in 0..16_usize,        // candidates (n)
        target_value in 500..1_000_000_u64,   // target value (sats)
        n_target_outputs in 1usize..150,    // the number of outputs we're funding
        target_weight in 0..10_000_u32,         // the sum of the weight of the outputs (wu)
        replace in common::maybe_replace(0u64..10_000), // The weight of the transaction we're replacing
        feerate in 1.0..100.0_f64,          // feerate (sats/vb)
        feerate_lt_diff in -5.0..50.0_f64,  // longterm feerate diff (sats/vb)
        drain_weight in 100..=500_u32,      // drain weight (wu)
        drain_spend_weight in 1..=2000_u32, // drain spend weight (wu)
        drain_dust in 100..=1000_u64,       // drain dust (sats)
        n_drain_outputs in 1usize..150,     // the number of drain outputs
        max_weight in common::maybe_max_weight(500u64..4_000), // optional max tx weight cap (wu)
    ) {

        let params = common::StrategyParams { n_candidates, target_value, n_target_outputs, target_weight, replace, feerate, feerate_lt_diff, drain_weight, drain_spend_weight, drain_dust, n_drain_outputs , max_weight };
        let candidates = common::gen_candidates(params.n_candidates);
        let metric = params.lowest_fee_metric();
        common::compare_against_benchmarks(params, candidates, metric)?;
    }
}

proptest! {
    // Cheap cases (small n), so run many more than the default to stress the max_weight prune.
    #![proptest_config(ProptestConfig { cases: 512, ..Default::default() })]

    /// Cross-check `max_weight` handling against an exact, exhaustive feasibility oracle.
    ///
    /// BnB with unlimited rounds is itself an exact feasibility detector (nothing is pruned before
    /// the first incumbent; the only pre-incumbent prune is the weight hard-prune). So
    /// `bnb_found == exact_possible` must hold — a mismatch means the prune dropped a feasible
    /// subtree. `n` is kept small because the exact oracle is exponential.
    #[test]
    #[cfg(not(debug_assertions))] // too slow if compiling for debug
    fn bnb_respects_max_weight(
        n_candidates in 1..12_usize,
        target_value in 500..500_000_u64,
        n_target_outputs in 1usize..150,
        target_weight in 0..10_000_u32,
        replace in common::maybe_replace(0u64..10_000),
        feerate in 1.0..100.0_f64,
        feerate_lt_diff in -5.0..50.0_f64,
        drain_weight in 100..=500_u32,
        drain_spend_weight in 1..=2000_u32,
        drain_dust in 100..=1000_u64,
        n_drain_outputs in 1usize..150,
        max_weight in common::maybe_max_weight(500u64..4_000), // TRUC-tight -> binds often, small DP
    ) {
        let params = common::StrategyParams { n_candidates, target_value, n_target_outputs, target_weight, replace, feerate, feerate_lt_diff, drain_weight, drain_spend_weight, drain_dust, n_drain_outputs, max_weight };
        let candidates = common::gen_candidates(params.n_candidates);
        let target = params.target();
        let mut metric = params.lowest_fee_metric();

        let exact_possible = common::exact_selection_possible(&CoinSelector::new(&candidates, target), &mut metric);

        let mut cs = CoinSelector::new(&candidates, target);
        let bnb_found = common::bnb_search(&mut cs, metric, usize::MAX).is_ok();
        prop_assert_eq!(
            bnb_found, exact_possible,
            "bnb_found={} but exact_possible={} (weight prune may have dropped a feasible subtree)",
            bnb_found, exact_possible
        );
    }
}

/// We wrap `LowestFee` in `Changeless` to derive a metric that finds the lowest-fee changeless
/// solution. Constraining to changeless should never take fewer rounds than the unconstrained
/// `LowestFee`.
#[test]
fn combined_changeless_metric() {
    let params = common::StrategyParams {
        n_candidates: 100,
        target_value: 100_000,
        target_weight: 1000 - TX_FIXED_FIELD_WEIGHT as u32 - 1,
        replace: None,
        feerate: 5.0,
        feerate_lt_diff: -4.0,
        drain_weight: 200,
        drain_spend_weight: 600,
        drain_dust: 200,
        n_target_outputs: 1,
        n_drain_outputs: 1,
        max_weight: None,
    };

    let candidates = common::gen_candidates(params.n_candidates);
    let target = params.target();
    let mut cs_a = CoinSelector::new(&candidates, target);
    let mut cs_b = CoinSelector::new(&candidates, target);
    let metric_lowest_fee = params.lowest_fee_metric();

    let metric_changeless = Changeless(params.lowest_fee_metric());

    // cs_a uses the unconstrained metric
    let (score, rounds) =
        common::bnb_search(&mut cs_a, metric_lowest_fee, usize::MAX).expect("must find solution");
    println!("score={:?} rounds={}", score, rounds);

    // cs_b uses the changeless-constrained metric
    let (combined_score, combined_rounds) =
        common::bnb_search(&mut cs_b, metric_changeless, usize::MAX).expect("must find solution");
    println!("score={:?} rounds={}", combined_score, combined_rounds);

    assert!(combined_rounds >= rounds);
}

/// Because this metric decides change optimally, it never creates a change output whose value
/// wouldn't cover the future cost of spending it. Here a single input overshoots the target by only
/// ~130 sats — far less than the drain's spend cost — so the fee-optimal choice is to burn the
/// excess (changeless) rather than add not-worth-it change, and adding a further input to shed the
/// excess only raises the fee.
#[test]
fn does_not_create_change_below_spend_cost() {
    let target = Target {
        fee: TargetFee::default(),
        outputs: TargetOutputs {
            value_sum: 99_870,
            weight_sum: 200 - TX_FIXED_FIELD_WEIGHT - 1,
            n_outputs: 1,
        },
        max_weight: None,
    };

    let candidates = vec![
        Candidate {
            value: 100_000,
            weight: 100,
            input_count: 1,
        },
        Candidate {
            value: 50_000,
            weight: 100,
            input_count: 1,
        },
        // NOTE: this input has negative effective value
        Candidate {
            value: 10,
            weight: 100,
            input_count: 1,
        },
    ];

    let mut cs = CoinSelector::new(&candidates, target);

    let drain_weights = DrainWeights {
        output_weight: 100,
        spend_weight: 1_000,
        n_outputs: 1,
    };

    let mut metric = LowestFee {
        long_term_feerate: FeeRate::from_sat_per_vb(1.0),
        dust_relay_feerate: FeeRate::from_sat_per_vb(1.0),
        drain_weights,
        min_change_value: 0,
    };

    let (score, _) = common::bnb_search(&mut cs, metric, 10).expect("finds solution");

    // The optimal selection is candidate 0 alone, and it must be changeless.
    let expected = {
        let mut expected = CoinSelector::new(&candidates, target);
        expected.select(0);
        expected
    };
    assert_eq!(cs.selected_indices(), expected.selected_indices());
    assert!(
        metric.drain(&cs).is_none(),
        "optimal selection must be changeless"
    );

    // Adding the negative-effective-value input to shed the excess only raises the fee.
    let with_extra_input = {
        let mut with_extra_input = expected.clone();
        with_extra_input.select(2);
        with_extra_input
    };
    assert!(score <= metric.score(&with_extra_input).expect("target is met"));
}

#[test]
fn zero_fee_tx() {
    let target_feerate = FeeRate::ZERO;
    let long_term_feerate = FeeRate::DEFAULT_MIN_RELAY;

    let target = Target {
        fee: TargetFee {
            rate: target_feerate,
            replace: None,
            ..TargetFee::ZERO
        },
        outputs: TargetOutputs {
            value_sum: 99_870,
            weight_sum: 200 - TX_FIXED_FIELD_WEIGHT - 1,
            n_outputs: 1,
        },
        max_weight: None,
    };

    let candidates = vec![
        Candidate {
            value: 100_000,
            weight: 100,
            input_count: 1,
        },
        Candidate {
            value: 50_000,
            weight: 100,
            input_count: 1,
        },
    ];

    let drain_weights = DrainWeights {
        output_weight: 100,
        spend_weight: 1_000,
        n_outputs: 1,
    };

    let mut cs = CoinSelector::new(&candidates, target);
    let metric = LowestFee {
        long_term_feerate,
        dust_relay_feerate: FeeRate::from_sat_per_vb(1.0),
        drain_weights,
        min_change_value: 0,
    };
    let (_score, _rounds) = common::bnb_search(&mut cs, metric, 1000).expect("must find solution");
}

// --- `run_bnb` failure classification (`NoBnbSolution` variants) ---

fn err_candidate(value: u64) -> Candidate {
    Candidate {
        value,
        weight: 272, // ~1 P2WPKH input
        input_count: 1,
    }
}

fn err_metric() -> LowestFee {
    LowestFee {
        long_term_feerate: FeeRate::from_sat_per_vb(1.0),
        dust_relay_feerate: FeeRate::from_sat_per_vb(1.0),
        drain_weights: DrainWeights::TR_KEYSPEND,
        min_change_value: 0,
    }
}

fn err_outputs(value_sum: u64) -> TargetOutputs {
    TargetOutputs {
        value_sum,
        weight_sum: 100,
        n_outputs: 1,
    }
}

#[test]
fn run_bnb_reports_insufficient_funds() {
    // Two 100k inputs can't cover a 10M target: the value is simply unreachable.
    let candidates = [err_candidate(100_000), err_candidate(100_000)];
    let target = Target {
        outputs: err_outputs(10_000_000),
        fee: TargetFee::ZERO,
        max_weight: None,
    };
    let mut cs = CoinSelector::new(&candidates, target);
    assert_eq!(
        cs.run_bnb(err_metric(), 100_000).unwrap_err(),
        NoBnbSolution::InsufficientFunds,
    );
}

#[test]
fn run_bnb_reports_max_weight_exceeded() {
    // The candidates *can* cover the value, but a 1 WU cap fits nothing, so the search exhausts
    // without ever finding a within-cap selection.
    let candidates = [
        err_candidate(100_000),
        err_candidate(100_000),
        err_candidate(100_000),
    ];
    let target = Target {
        outputs: err_outputs(250_000),
        fee: TargetFee::ZERO,
        max_weight: Some(1),
    };
    let mut cs = CoinSelector::new(&candidates, target);
    assert_eq!(
        cs.run_bnb(err_metric(), 100_000).unwrap_err(),
        NoBnbSolution::MaxWeightExceeded,
    );
}

#[test]
fn run_bnb_reports_round_limit() {
    // A solvable target, but zero rounds: we can't conclude infeasibility, only that we gave up.
    let candidates = [
        err_candidate(100_000),
        err_candidate(100_000),
        err_candidate(100_000),
    ];
    let target = Target {
        outputs: err_outputs(250_000),
        fee: TargetFee::ZERO,
        max_weight: None,
    };
    let mut cs = CoinSelector::new(&candidates, target);
    assert_eq!(
        cs.run_bnb(err_metric(), 0).unwrap_err(),
        NoBnbSolution::RoundLimit {
            max_rounds: 0,
            rounds: 0,
        },
    );
}

/// Branch and bound excludes identical candidates together, which relies on the sort placing them
/// next to each other. Candidates that differ only in `input_count` are not identical, so the sort
/// must not interleave them with each other, or nothing gets excluded together and the search blows
/// up: without the tie-break this takes 35,749 rounds.
#[test]
fn identical_candidates_are_excluded_together_when_interleaved() {
    // Equal value and weight, alternating input count.
    let candidates = (0..16)
        .map(|i| Candidate {
            value: 10_000,
            weight: 400,
            input_count: 1 + i % 2,
        })
        .collect::<Vec<_>>();
    let target = Target {
        outputs: TargetOutputs::fund_outputs([(TXOUT_BASE_WEIGHT + 22 * 4, 78_000)]),
        fee: TargetFee::from_feerate(FeeRate::from_sat_per_vb(10.0)),
        max_weight: None,
    };
    let metric = LowestFee {
        long_term_feerate: FeeRate::from_sat_per_vb(10.0),
        dust_relay_feerate: FeeRate::from_sat_per_vb(1.0),
        drain_weights: DrainWeights::TR_KEYSPEND,
        min_change_value: 0,
    };
    let rounds = CoinSelector::new(&candidates, target)
        .bnb_solutions(metric)
        .count();
    assert!(rounds <= 100, "took {} rounds", rounds);
}

#[test]
fn bound_does_not_panic_on_f32_rounding() {
    // At a zero feerate, the bound's ideal fee for an empty selection is
    // `(target / value) * value - target`. In f32, `(1 / 41) * 41` rounds to `1 - 2^-24`, so this
    // came out slightly negative and tripped the old `assert!` (#57).
    let candidates = [Candidate::new_tr_keyspend(41)];
    let target = Target {
        fee: TargetFee::ZERO,
        outputs: TargetOutputs {
            value_sum: 1,
            weight_sum: 0,
            n_outputs: 1,
        },
        max_weight: None,
    };
    let mut metric = LowestFee {
        long_term_feerate: FeeRate::ZERO,
        dust_relay_feerate: FeeRate::ZERO,
        drain_weights: DrainWeights::TR_KEYSPEND,
        min_change_value: 0,
    };
    let cs = CoinSelector::new(&candidates, target);
    let bound = metric.bound(&cs).expect("target is reachable");
    assert_eq!(bound.0, 0.0);
}

#[test]
fn bound_is_admissible_at_large_values() {
    // With `a` selected, the bound is `scale * b + (a - target)`. f32 rounds `a` up to
    // 100_000_008 and `target` down to 100_000_000, so subtracting after casting gave 8 instead of
    // 2, and the bound came out at 104, above the fee of selecting both (101), pruning it.
    let candidates = [
        Candidate::new_tr_keyspend(100_000_005),
        Candidate::new_tr_keyspend(99),
    ];
    let target = Target {
        fee: TargetFee {
            absolute: 100,
            ..TargetFee::ZERO
        },
        outputs: TargetOutputs {
            value_sum: 100_000_003,
            weight_sum: 0,
            n_outputs: 1,
        },
        max_weight: None,
    };
    let mut metric = LowestFee {
        long_term_feerate: FeeRate::from_sat_per_vb(10.0),
        dust_relay_feerate: FeeRate::ZERO,
        drain_weights: DrainWeights::TR_KEYSPEND,
        min_change_value: 0,
    };
    let mut cs = CoinSelector::new(&candidates, target);
    cs.select(0);
    let bound = metric.bound(&cs).expect("target is reachable");
    cs.select(1);
    let score = metric.score(&cs).expect("target is met");
    assert_eq!(score.0, 101.0);
    assert!(bound <= score, "bound {} > score {}", bound, score);
}

#[test]
fn score_tells_apart_fees_above_2_pow_24() {
    // f32 spaces values 4 apart at 2^25, so fees of 2^25 and 2^25 + 1 used to score the same and
    // BnB could keep the dearer selection (#82).
    let fee = 1 << 25;
    let target = Target {
        fee: TargetFee {
            absolute: fee,
            ..TargetFee::ZERO
        },
        outputs: TargetOutputs {
            value_sum: 1_000,
            weight_sum: 0,
            n_outputs: 1,
        },
        max_weight: None,
    };
    let mut metric = LowestFee {
        long_term_feerate: FeeRate::ZERO,
        dust_relay_feerate: FeeRate::from_sat_per_vb(1.0),
        drain_weights: DrainWeights::TR_KEYSPEND,
        min_change_value: 0,
    };
    let candidates = [
        Candidate::new_tr_keyspend(1_000 + fee),
        Candidate::new_tr_keyspend(1_000 + fee + 1),
    ];
    let mut cheap = CoinSelector::new(&candidates, target);
    cheap.select(0);
    let mut dear = CoinSelector::new(&candidates, target);
    dear.select(1);
    assert!(metric.score(&cheap) < metric.score(&dear));
}

/// Change below `min_change_value` goes to fee, so branch and bound must not pick a selection for
/// its change when another selection keeps change at or above the minimum.
#[test]
fn does_not_create_change_below_min_change_value() {
    let target = Target {
        fee: TargetFee::from_feerate(FeeRate::from_sat_per_vb(2.0)),
        outputs: TargetOutputs::fund_outputs([(172, 10_000)]),
        max_weight: None,
    };
    let candidates = vec![
        // Light: leaves about 20,000 sats of change.
        Candidate {
            value: 31_000,
            weight: 230,
            input_count: 1,
        },
        // Heavy: leaves change far above the minimum.
        Candidate {
            value: 1_000_000,
            weight: 600,
            input_count: 1,
        },
    ];
    let metric = |min_change_value| LowestFee {
        long_term_feerate: FeeRate::from_sat_per_vb(1.0),
        dust_relay_feerate: FeeRate::from_sat_per_vb(3.0),
        drain_weights: DrainWeights::TR_KEYSPEND,
        min_change_value,
    };

    // With no minimum, the light candidate with change is cheapest.
    let mut cs = CoinSelector::new(&candidates, target);
    common::bnb_search(&mut cs, metric(0), 100).expect("finds solution");
    assert!(cs.is_selected(0) && !cs.is_selected(1));

    // With a 50,000 sat minimum, the light candidate's change would go to fee, so the heavy
    // candidate wins and keeps its change.
    let mut metric = metric(50_000);
    let mut cs = CoinSelector::new(&candidates, target);
    common::bnb_search(&mut cs, metric, 100).expect("finds solution");
    assert!(cs.is_selected(1) && !cs.is_selected(0));
    assert!(metric.drain(&cs).is_some(), "change must be kept");
}

/// Value a lone candidate of `weight` needs for its change, after paying for the change output, to
/// be `change`. Excess grows one for one with value, so probe once and shift.
fn value_for_change(target: Target, weight: u64, drain_weights: DrainWeights, change: i64) -> u64 {
    const PROBE: u64 = 1_000_000;
    let probe = [Candidate {
        value: PROBE,
        weight,
        input_count: 1,
    }];
    let mut cs = CoinSelector::new(&probe, target);
    cs.select(0);
    let excess = cs.excess(Drain {
        weights: drain_weights,
        value: 0,
    });
    (PROBE as i64 - excess + change) as u64
}

/// Change worth keeping that fits `max_weight` only by being dropped must not be paid as fee: the
/// selection is rejected, and branch and bound reports that nothing fits.
#[test]
fn rejects_change_dropped_by_max_weight() {
    let uncapped = Target {
        fee: TargetFee::from_feerate(FeeRate::from_sat_per_vb(2.0)),
        outputs: TargetOutputs::fund_outputs([(172, 10_000)]),
        max_weight: None,
    };
    let candidates = [Candidate::new_tr_keyspend(1_000_000)];
    let mut metric = LowestFee {
        long_term_feerate: FeeRate::from_sat_per_vb(1.0),
        dust_relay_feerate: FeeRate::from_sat_per_vb(3.0),
        drain_weights: DrainWeights::TR_KEYSPEND,
        min_change_value: 0,
    };

    let mut cs = CoinSelector::new(&candidates, uncapped);
    cs.select(0);
    assert!(metric.drain(&cs).is_some(), "change is worth keeping");

    // Cap at the changeless weight: the tx fits, its change output does not.
    let capped = Target {
        max_weight: Some(cs.weight(DrainWeights::NONE)),
        ..uncapped
    };
    let cs = cs.with_target(capped);
    assert!(metric.drain(&cs).is_none(), "change never exceeds the cap");
    assert_eq!(metric.score(&cs), None, "dropping the change is rejected");

    let mut cs = CoinSelector::new(&candidates, capped);
    assert!(matches!(
        cs.run_bnb(metric, 100),
        Err(NoBnbSolution::MaxWeightExceeded)
    ));
}

/// Branch and bound must skip a selection that fits `max_weight` only by dropping change worth
/// keeping, even when paying that change as fee would score lower than the alternative.
#[test]
fn keeps_searching_past_change_dropped_by_max_weight() {
    let uncapped = Target {
        fee: TargetFee::from_feerate(FeeRate::from_sat_per_vb(2.0)),
        outputs: TargetOutputs::fund_outputs([(172, 10_000)]),
        max_weight: None,
    };
    let drain_weights = DrainWeights::TR_KEYSPEND;
    let mut metric = LowestFee {
        long_term_feerate: FeeRate::from_sat_per_vb(1.0),
        dust_relay_feerate: FeeRate::from_sat_per_vb(3.0),
        drain_weights,
        min_change_value: 5_000,
    };
    let candidates = [
        // Light: leaves change just above `min_change_value`.
        Candidate {
            value: value_for_change(uncapped, 230, drain_weights, 5_010),
            weight: 230,
            input_count: 1,
        },
        // Heavy: leaves change just below it, so it is changeless.
        Candidate {
            value: value_for_change(uncapped, 380, drain_weights, 4_990),
            weight: 380,
            input_count: 1,
        },
    ];
    let alone = |i: usize, target: Target| {
        let mut cs = CoinSelector::new(&candidates, target);
        cs.select(i);
        cs
    };
    assert!(metric.drain(&alone(0, uncapped)).is_some());
    assert!(metric.drain(&alone(1, uncapped)).is_none());

    // Cap at the heavy candidate's changeless weight. The light one fits only without its change.
    let capped = Target {
        max_weight: Some(alone(1, uncapped).weight(DrainWeights::NONE)),
        ..uncapped
    };
    assert!(alone(0, capped).is_within_max_weight(DrainWeights::NONE));
    assert!(!alone(0, capped).is_within_max_weight(drain_weights));
    // Paying the light candidate's change as fee would be the cheaper changeless tx.
    assert!(alone(0, capped).fee(0) < alone(1, capped).fee(0));

    let mut cs = CoinSelector::new(&candidates, capped);
    let (_, drain) = cs.run_bnb(metric, 100).expect("the heavy candidate fits");
    assert!(cs.is_selected(1) && !cs.is_selected(0));
    assert!(drain.is_none());
}
