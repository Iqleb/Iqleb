pub(super) const WRAP: i64 = 1 << 33;

pub(super) struct Unwrap {
    last: Option<i64>,
}

impl Unwrap {
    pub(super) fn new() -> Self {
        Self { last: None }
    }

    pub(super) fn apply(&mut self, raw: u64) -> i64 {
        let raw = (raw as i64) & (WRAP - 1);
        let value = match self.last {
            None => raw,
            Some(last) => {
                let base = last - last.rem_euclid(WRAP) + raw;
                [base - WRAP, base, base + WRAP]
                    .into_iter()
                    .min_by_key(|candidate| candidate.abs_diff(last))
                    .unwrap_or(base)
            }
        };
        self.last = Some(value);
        value
    }
}
