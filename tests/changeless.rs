#![allow(unused)]
mod common;
use bdk_coin_select::{
    float::Ordf64,
    metrics::{Changeless, LowestFee},
    Candidate, CoinSelector, DrainWeights, FeeRate, Target, TargetFee, TargetOutputs,
};
use proptest::{prelude::*, proptest, test_runner::*};
use rand::{prelude::IteratorRandom, Rng, RngCore};

fn test_wv(mut rng: impl RngCore) -> impl Iterator<Item = Candidate> {
    core::iter::repeat_with(move || {
        let value = rng.random_range(0..1_000);
        Candidate {
            value,
            weight: rng.random_range(0..100),
            input_count: rng.random_range(1..2),
        }
    })
}

proptest! {
    #![proptest_config(ProptestConfig {
        ..Default::default()
    })]

    #[test]
    #[cfg(not(debug_assertions))] // too slow if compiling for debug
    fn compare_against_benchmarks(
        n_candidates in 0..15_usize,        // candidates (n)
        target_value in 500..1_000_000_u64,   // target value (sats)
        n_target_outputs in 1..150_usize,    // the number of outputs we're funding
        target_weight in 0..10_000_u32,         // the sum of the weight of the outputs (wu)
        replace in common::maybe_replace(0..10_000u64), // The weight of the transaction we're replacing
        feerate in 1.0..100.0_f64,          // feerate (sats/vb)
        feerate_lt_diff in -5.0..50.0_f64,  // longterm feerate diff (sats/vb)
        drain_weight in 100..=500_u32,      // drain weight (wu)
        drain_spend_weight in 1..=2000_u32, // drain spend weight (wu)
        drain_dust in 100..=1000_u64,       // drain dust (sats)
        n_drain_outputs in 1..150usize,     // the number of drain outputs
    ) {
        println!("=======================================");
        let start = std::time::Instant::now();
        let mut rng = TestRng::deterministic_rng(RngAlgorithm::ChaCha);
        let feerate = FeeRate::from_sat_per_vb(feerate);
        let drain_weights = DrainWeights {
            output_weight: drain_weight as u64,
            spend_weight: drain_spend_weight as u64,
            n_outputs: n_drain_outputs,
        };

        let wv = test_wv(&mut rng);
        let candidates = wv.take(n_candidates).collect::<Vec<_>>();


        let target = Target {
            outputs: TargetOutputs {
                n_outputs: n_target_outputs,
                value_sum: target_value,
                weight_sum: target_weight as u64,
            },
            fee: TargetFee {
                rate: feerate,
                replace,
                ..TargetFee::ZERO
            },
            max_weight: None,
        };
        let cs = CoinSelector::new(&candidates, target);

        let make_metric = || {
            Changeless(LowestFee {
                long_term_feerate: feerate,
                dust_relay_feerate: FeeRate::from_sat_per_vb(1.0),
                drain_weights,
                min_change_value: 0,
            })
        };

        let solutions = cs.bnb_solutions(make_metric());

        println!("candidates: {:#?}", cs.candidates().collect::<Vec<_>>());

        let best = solutions
            .enumerate()
            .filter_map(|(i, sol)| Some((i, sol?)))
            .last();


        match best {
            Some((_i, (_sol, _score))) => {
                /* there is nothing to check about a changeless solution */
            }
            None => {
                let mut cs = cs.clone();
                let mut metric = make_metric();
                let has_solution = common::exhaustive_search(&mut cs, &mut metric).is_some();
                dbg!(format!("{}", cs));
                assert!(!has_solution);
            }
        }
        dbg!(start.elapsed());
    }
}

/// `Changeless` prunes a branch once even its lowest-excess selection keeps change. With a cap,
/// adding an input can push that change over `max_weight`. If `LowestFee` then dropped the change
/// and scored the selection, `Changeless` would accept it, and the pruned branch would hide a
/// solution that exhaustive search finds.
#[test]
fn bnb_agrees_with_exhaustive_search_when_cap_drops_change() {
    use bdk_coin_select::BnbMetric;

    let candidates = [
        Candidate::new_tr_keyspend(10_000),
        // Worth spending, but heavy enough that its change no longer fits the cap.
        Candidate {
            value: 5_000,
            weight: 2_000,
            input_count: 1,
        },
    ];
    let uncapped = Target {
        fee: TargetFee::from_feerate(FeeRate::from_sat_per_vb(1.0)),
        outputs: TargetOutputs::fund_outputs([(172, 8_000)]),
        max_weight: None,
    };
    let mut lowest_fee = LowestFee {
        long_term_feerate: FeeRate::from_sat_per_vb(1.0),
        dust_relay_feerate: FeeRate::from_sat_per_vb(1.0),
        drain_weights: DrainWeights::TR_KEYSPEND,
        min_change_value: 0,
    };

    let mut both = CoinSelector::new(&candidates, uncapped);
    both.select_all();
    let capped = Target {
        max_weight: Some(both.weight(DrainWeights::NONE)),
        ..uncapped
    };
    let mut first = CoinSelector::new(&candidates, capped);
    first.select(0);
    assert!(
        lowest_fee.drain(&first).is_some(),
        "first alone keeps change"
    );
    assert!(
        lowest_fee.drain(&both).is_some(),
        "both keep change without a cap"
    );
    assert!(
        lowest_fee.drain(&both.with_target(capped)).is_none(),
        "the cap drops the change of both"
    );

    let mut exhaustive_cs = CoinSelector::new(&candidates, capped);
    let exhaustive = common::exhaustive_search(&mut exhaustive_cs, &mut Changeless(lowest_fee));
    let mut bnb_cs = CoinSelector::new(&candidates, capped);
    let bnb = bnb_cs.run_bnb(Changeless(lowest_fee), 1_000);
    assert_eq!(bnb.is_ok(), exhaustive.is_some());
    assert!(
        exhaustive.is_none(),
        "dropping change worth keeping is not a solution"
    );
}
