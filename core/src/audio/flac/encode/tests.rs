use std::cell::OnceCell;

use super::{plan_subframe, predict_residual, FlacLevel, Kind, Settings};

#[test]
fn residuals_match_scalar_prediction_for_every_tap_count() {
    let samples = [
        4_294_967_295,
        -4_294_967_295,
        -(1 << 31),
        -17,
        -1,
        0,
        1,
        31,
        (1 << 31) - 1,
        4_294_967_293,
        -128,
        128,
        -7,
        5,
        19,
    ];
    let taps = [19, -31, 5, 37, 11, -3, 4095, 0, 7, -13, -4096, 17];

    for order in [0, 1, 2, 3, 4, 6, 8, 12] {
        let coefficients = &taps[..order];
        for count in [0, order, order.saturating_sub(1), order + 1, samples.len()] {
            for shift in 0..=15 {
                let expected: Vec<i64> = (order..count)
                    .map(|index| {
                        let prediction: i64 = coefficients
                            .iter()
                            .enumerate()
                            .map(|(tap, coefficient)| coefficient * samples[index - tap - 1])
                            .sum();
                        samples[index] - (prediction >> shift)
                    })
                    .collect();
                assert_eq!(
                    predict_residual(&samples[..count], coefficients, shift),
                    expected,
                    "order {order}, count {count}, shift {shift}"
                );
            }
        }
    }
}

#[test]
fn constant_subframes_skip_lpc_taper() {
    let settings = Settings::new(FlacLevel::default());
    let samples = [123; 32];
    let taper = OnceCell::new();

    let plan = plan_subframe(&samples, 16, &settings, &taper);

    assert!(matches!(plan.kind, Kind::Constant));
    assert!(taper.get().is_none());
}
