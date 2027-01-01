use super::support::{bytes_of, refusal, write};

fn refused_after_flip(name: &str, offset: usize, bit: u8) -> String {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = bytes_of(name);
    bytes[offset] ^= 1 << bit;
    refusal(&write(dir.path(), "flip.dta", &bytes))
}

#[test]
fn a_flipped_bit_in_the_variable_count_is_refused() {
    let message = refused_after_flip("labelled_117_le.dta", 70, 1);
    assert!(message.contains("is damaged"), "{message}");
}

#[test]
fn a_flipped_bit_in_the_row_count_is_refused() {
    let message = refused_after_flip("strl_119_le.dta", 81, 0);
    assert!(message.contains("is damaged"), "{message}");
}

#[test]
fn a_flipped_bit_in_a_storage_type_code_is_refused() {
    let message = refused_after_flip("labelled_119_be.dta", 304, 0);
    assert!(message.contains("is damaged"), "{message}");
}

#[test]
fn any_flipped_bit_in_the_declared_counts_of_a_tagged_release_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut checked = 0;
    for release in [117, 118, 119] {
        for order in ["le", "be"] {
            for family in ["numbers", "labelled", "strl", "dates"] {
                let name = format!("{family}_{release}_{order}.dta");
                let bytes = bytes_of(&name);
                for (open, close) in [(&b"<K>"[..], &b"</K>"[..]), (b"<N>", b"</N>")] {
                    let start = bytes.windows(open.len()).position(|w| w == open).unwrap() + 3;
                    let end = bytes.windows(close.len()).position(|w| w == close).unwrap();
                    for at in start..end {
                        for bit in 0..8 {
                            let mut damaged = bytes.clone();
                            damaged[at] ^= 1 << bit;
                            let input = write(dir.path(), "flip.dta", &damaged);
                            assert!(
                                !refusal(&input).is_empty(),
                                "{name} offset {at} bit {bit} was accepted"
                            );
                            checked += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(checked > 0);
}

#[test]
fn a_section_map_entry_that_misstates_a_section_length_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut checked = 0;
    for release in [117, 118, 119] {
        for order in ["le", "be"] {
            let name = format!("numbers_{release}_{order}.dta");
            let bytes = bytes_of(&name);
            let map = bytes.windows(5).position(|w| w == b"<map>").unwrap() + 5;
            for entry in [4, 8] {
                let at = map + entry * 8..map + entry * 8 + 8;
                let mut damaged = bytes.clone();
                let mut field: [u8; 8] = damaged[at.clone()].try_into().unwrap();
                if order == "le" {
                    field = (u64::from_le_bytes(field) + 1).to_le_bytes();
                } else {
                    field = (u64::from_be_bytes(field) + 1).to_be_bytes();
                }
                damaged[at].copy_from_slice(&field);
                let message = refusal(&write(dir.path(), "map.dta", &damaged));
                assert!(
                    message.contains("is damaged"),
                    "{name} entry {entry}: {message}"
                );
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 12);
}
