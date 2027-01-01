use super::{codebook_bytes, table_blocks, CodewordLengths, MAX_CODEWORD_BITS};

fn lengths(counts: &[(usize, u64)]) -> CodewordLengths {
    let mut lengths = [0; MAX_CODEWORD_BITS + 1];
    for (length, count) in counts {
        lengths[*length] = *count;
    }
    lengths
}

struct Bits(Vec<bool>);

impl Bits {
    fn put(&mut self, value: u64, count: u32) {
        self.0
            .extend((0..count).map(|bit| value.checked_shr(bit).unwrap_or(0) & 1 == 1));
    }

    fn setup(&self) -> Vec<u8> {
        let mut setup = b"\x05vorbis".to_vec();
        setup.extend(self.0.chunks(8).map(|bits| {
            bits.iter()
                .rev()
                .fold(0, |byte, bit| byte << 1 | u8::from(*bit))
        }));
        setup
    }
}

fn setup(codebooks: u64, entry_bits: u32) -> Vec<u8> {
    let entries = 1_u64 << entry_bits;
    let mut bits = Bits(Vec::new());
    bits.put(codebooks - 1, 8);
    for _ in 0..codebooks {
        bits.put(0x56_4342, 24);
        bits.put(1, 16);
        bits.put(entries, 24);
        bits.put(1, 1);
        bits.put(u64::from(entry_bits) - 1, 5);
        bits.put(entries, entry_bits + 1);
        bits.put(0, 4);
    }
    bits.setup()
}

#[test]
fn the_blocks_of_a_codebook_follow_its_codeword_lengths() {
    for (counts, expected) in [
        (vec![(1, 2)], 1),
        (vec![(8, 256)], 1),
        (vec![(9, 512)], 1 + 256),
        (vec![(1, 1), (9, 256)], 1 + 128),
        (vec![(16, 1 << 16)], 1 + 256),
        (vec![(17, 1 << 17)], 1 + 256 + 65_536),
        (
            (1..=31)
                .map(|length| (length, 1))
                .chain([(32, 2)])
                .collect(),
            4,
        ),
    ] {
        assert_eq!(table_blocks(&lengths(&counts)), expected, "{counts:?}");
    }
}

#[test]
fn a_codebook_that_does_not_fill_its_tree_is_bounded_by_its_entries() {
    assert_eq!(table_blocks(&lengths(&[(32, 5)])), 1 + 3 * 5);
    assert_eq!(table_blocks(&lengths(&[(1, 3), (32, 5)])), 1);
}

#[test]
fn the_charge_covers_the_tables_and_grows_in_step_with_the_codebooks() {
    let one = codebook_bytes(&setup(1, 17)).unwrap().0;
    let small = codebook_bytes(&setup(2, 17)).unwrap().0;
    let large = codebook_bytes(&setup(16, 17)).unwrap().0;
    let held = small - one;
    assert!(held >= (1 + 256 + 65_536) * 256 * 8, "{held}");
    assert_eq!(large - small, 14 * held);
}

#[test]
fn a_small_codebook_is_charged_a_small_table() {
    let one = codebook_bytes(&setup(1, 3)).unwrap().0;
    let two = codebook_bytes(&setup(2, 3)).unwrap().0;
    assert_eq!(two - one, 16 * 8);
}
