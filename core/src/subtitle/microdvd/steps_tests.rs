use super::{parse_microdvd, STYLE_STEPS};

struct MicroDvdReaderSeed {
    seed: u64,
    scale: usize,
}

impl MicroDvdReaderSeed {
    fn entry(&self) -> String {
        const PIECES: [&str; 8] = ["{y:i}", "{Y:i}", "{Y:b}", "{y:u}", "{C:x}", "|", "a", " "];
        let mut state = self.seed;
        let mut block = String::new();
        for _ in 0..512 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            block.push_str(PIECES[(state >> 61) as usize]);
        }
        format!("{{1}}{{2}}{}", block.repeat(self.scale))
    }
}

fn steps(seed: &MicroDvdReaderSeed) -> u64 {
    let source = seed.entry();
    STYLE_STEPS.with(|steps| steps.set(0));
    assert_eq!(parse_microdvd(&source, Some(25.0)).unwrap().cues.len(), 1);
    STYLE_STEPS.with(std::cell::Cell::get)
}

#[test]
fn the_seeded_family_is_read_in_step_with_the_file() {
    let small = steps(&MicroDvdReaderSeed { seed: 1, scale: 1 });
    let large = steps(&MicroDvdReaderSeed { seed: 1, scale: 8 });
    assert!(large <= 8 * small + 64, "{small} {large}");
}
