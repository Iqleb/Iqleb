use std::ops::Range;

const MAX_RUN_CHARS: usize = 64;

#[derive(Default)]
pub(super) struct Raised {
    open: Option<usize>,
    runs: Vec<Range<usize>>,
}

impl Raised {
    pub(super) fn set(&mut self, raised: bool, at: usize) {
        match (self.open, raised) {
            (None, true) => self.open = Some(at),
            (Some(start), false) => {
                self.open = None;
                self.close(start, at);
            }
            _ => {}
        }
    }

    fn close(&mut self, start: usize, end: usize) {
        match self.runs.last_mut() {
            Some(last) if last.end == start => last.end = end,
            _ if start < end => self.runs.push(start..end),
            _ => {}
        }
    }

    pub(super) fn apply(self, text: String) -> String {
        if self.runs.is_empty() {
            return text;
        }
        let mut written = String::new();
        let mut has_base = false;
        let mut copied = 0;
        for run in self.runs {
            let before = &text[copied..run.start];
            has_base |= !before.trim().is_empty();
            written.push_str(before);
            let raised = &text[run.clone()];
            match superscripted(raised) {
                Some(mapped) => written.push_str(&mapped),
                None => written.push_str(raised),
            }
            copied = run.end;
        }
        let rest = &text[copied..];
        has_base |= !rest.trim().is_empty();
        written.push_str(rest);
        if has_base {
            written
        } else {
            text
        }
    }
}

pub(super) fn is_raised(position: &str) -> bool {
    let offset = position.split_whitespace().next().unwrap_or_default();
    offset == "super"
        || offset
            .strip_suffix('%')
            .and_then(|percent| percent.parse::<f64>().ok())
            .is_some_and(|percent| percent > 0.0)
}

fn superscripted(run: &str) -> Option<String> {
    if run.chars().nth(MAX_RUN_CHARS).is_some() {
        return None;
    }
    run.chars()
        .map(|character| {
            Some(match character {
                '0' => '⁰',
                '1' => '¹',
                '2' => '²',
                '3' => '³',
                '4'..='9' => char::from_u32(0x2070 + character.to_digit(10)?)?,
                '+' => '⁺',
                '-' | '−' => '⁻',
                '=' => '⁼',
                '(' => '⁽',
                ')' => '⁾',
                'n' => 'ⁿ',
                'i' => 'ⁱ',
                space if space.is_whitespace() => space,
                _ => return None,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
