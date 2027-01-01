pub(super) const BYTES_PER_MIB: f64 = 1_048_576.0;

pub(super) fn percentile(samples: &[f64], share: f64) -> f64 {
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let position = share * (sorted.len() - 1) as f64;
    let (below, above) = (position.floor() as usize, position.ceil() as usize);
    sorted[below] + (sorted[above] - sorted[below]) * position.fract()
}

pub(super) fn median(samples: &[f64]) -> f64 {
    percentile(samples, 0.5)
}

pub(super) fn iqr(samples: &[f64]) -> f64 {
    percentile(samples, 0.75) - percentile(samples, 0.25)
}

pub(super) fn throughput(input_bytes: u64, wall_ms: f64) -> f64 {
    input_bytes as f64 / (BYTES_PER_MIB * (wall_ms / 1_000.0))
}
