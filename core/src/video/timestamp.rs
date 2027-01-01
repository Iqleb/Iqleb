use std::cmp::Ordering;

pub const MICROS_PER_SECOND: u64 = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timebase {
    pub num: u32,
    pub den: u32,
}

impl Timebase {
    pub const MICROS: Timebase = Timebase {
        num: 1,
        den: MICROS_PER_SECOND as u32,
    };

    pub fn new(num: u32, den: u32) -> Option<Self> {
        (num > 0 && den > 0).then_some(Self { num, den })
    }

    pub fn to_micros(self, ticks: i64) -> i64 {
        rescale(ticks, self, Self::MICROS)
    }

    pub fn compare(self, a: i64, other: Timebase, b: i64) -> Ordering {
        let left = i128::from(a) * i128::from(self.num) * i128::from(other.den);
        let right = i128::from(b) * i128::from(other.num) * i128::from(self.den);
        left.cmp(&right)
    }
}

pub fn rescale(value: i64, from: Timebase, to: Timebase) -> i64 {
    let numerator = i128::from(value) * i128::from(from.num) * i128::from(to.den);
    let denominator = i128::from(from.den) * i128::from(to.num);
    let half = denominator / 2;
    let rounded = if numerator >= 0 {
        (numerator + half) / denominator
    } else {
        (numerator - half) / denominator
    };
    rounded.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}
