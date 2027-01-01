use super::super::rst_inline::{runs, Targets};
use super::Builder;
use crate::test_support::Lcg;

const WORDS: [&str; 5] = ["alpha", "bravo", "charlie", "delta", "echo"];
const JOINERS: [char; 4] = ['-', '.', '+', ':'];
const SLACK: usize = 8 * 64 * 64;

fn rst_reader_family(seed: u64, n: usize) -> String {
    let mut rng = Lcg(seed);
    let mut text = WORDS[rng.next() as usize % WORDS.len()].to_owned();
    for _ in 1..n {
        text.push(JOINERS[rng.next() as usize % JOINERS.len()]);
        text.push_str(WORDS[rng.next() as usize % WORDS.len()]);
    }
    text
}

fn steps(text: &str) -> usize {
    let mut builder = Builder::new(&|| false);
    runs(text, &Targets::new(), &mut builder);
    builder.work
}

#[test]
fn rst_reader_inline_steps_grow_with_the_text() {
    for seed in 1..=3 {
        let n = 128;
        let small = steps(&rst_reader_family(seed, n));
        let large = steps(&rst_reader_family(seed, 8 * n));
        assert!(small > 0);
        assert!(
            large <= 8 * small + SLACK,
            "seed {seed}: {small} -> {large}"
        );
    }
}
