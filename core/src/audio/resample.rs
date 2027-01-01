use std::f64::consts::PI;

const HALF_WIDTH: f64 = 16.0;
const PHASES: usize = 512;

pub(super) struct Resampler {
    channels: usize,
    from: u128,
    to: u128,
    half_taps: usize,
    table: Vec<f64>,
    buffer: Vec<f64>,
    base: i64,
    emitted: u128,
    frames_in: u64,
}

fn blackman(u: f64) -> f64 {
    if u.abs() >= 1.0 {
        0.0
    } else {
        0.42 + 0.5 * (PI * u).cos() + 0.08 * (2.0 * PI * u).cos()
    }
}

fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

impl Resampler {
    pub fn new(from: u32, to: u32, channels: usize) -> Self {
        let cutoff = (f64::from(to) / f64::from(from)).min(1.0);
        let half_taps = (HALF_WIDTH / cutoff).ceil() as usize;
        let taps = half_taps * 2;
        let table = (0..=PHASES)
            .flat_map(|phase| {
                let fraction = phase as f64 / PHASES as f64;
                (0..taps).map(move |tap| {
                    let t = tap as f64 - (half_taps as f64 - 1.0) - fraction;
                    cutoff * sinc(cutoff * t) * blackman(t / half_taps as f64)
                })
            })
            .collect();
        Self {
            channels,
            from: u128::from(from),
            to: u128::from(to),
            half_taps,
            table,
            buffer: Vec::new(),
            base: 0,
            emitted: 0,
            frames_in: 0,
        }
    }

    pub fn state_bytes(&self) -> usize {
        (self.table.len() + self.buffer.capacity()) * size_of::<f64>()
    }

    pub fn push(&mut self, samples: &[f64]) -> Vec<f64> {
        self.buffer.extend_from_slice(samples);
        self.frames_in += (samples.len() / self.channels) as u64;
        self.drain(false)
    }

    pub fn finish(&mut self) -> Vec<f64> {
        self.drain(true)
    }

    fn drain(&mut self, flush: bool) -> Vec<f64> {
        let taps = self.half_taps * 2;
        let mut out = Vec::new();
        let frames = |buffer: &Vec<f64>| (buffer.len() / self.channels) as i64;
        loop {
            let numerator = self.emitted * self.from;
            let floor = (numerator / self.to) as i64;
            let end = self.base + frames(&self.buffer);
            let ready = if flush {
                numerator < u128::from(self.frames_in) * self.to
            } else {
                floor + (self.half_taps as i64) < end
            };
            if !ready {
                break;
            }
            let fraction = (numerator % self.to) as f64 / self.to as f64;
            let phase = fraction * PHASES as f64;
            let row = (phase.floor() as usize).min(PHASES - 1);
            let mix = phase - row as f64;
            let low = &self.table[row * taps..(row + 1) * taps];
            let high = &self.table[(row + 1) * taps..(row + 2) * taps];
            let first = floor - (self.half_taps as i64 - 1) - self.base;
            let weight = |tap: usize| low[tap] * (1.0 - mix) + high[tap] * mix;
            let weight_sum: f64 = (0..taps).map(weight).sum();
            let scale = if weight_sum.abs() < 1e-12 {
                0.0
            } else {
                1.0 / weight_sum
            };
            for channel in 0..self.channels {
                let mut sum = 0.0;
                for tap in 0..taps {
                    let index = first + tap as i64;
                    if index >= 0 && index < frames(&self.buffer) {
                        sum += weight(tap) * self.buffer[index as usize * self.channels + channel];
                    }
                }
                out.push(sum * scale);
            }
            self.emitted += 1;
        }
        let next_floor = (self.emitted * self.from / self.to) as i64;
        let keep_from = next_floor - (self.half_taps as i64 - 1);
        let drop = (keep_from - self.base).clamp(0, frames(&self.buffer));
        self.buffer.drain(..drop as usize * self.channels);
        self.base += drop;
        out
    }
}
