use super::has_wide_string;

const WIDE: [u8; 7] = [0x17, 2, 1, 0x3D, 0xD8, 0x00, 0xDE];
const NARROW: [u8; 5] = [0x17, 2, 0, b'a', b'b'];

fn token(ptg: u8, operand: usize) -> Vec<u8> {
    let mut out = vec![ptg];
    out.extend(vec![0; operand]);
    out
}

fn sized_tokens() -> Vec<Vec<u8>> {
    let mut tokens = vec![
        token(0x01, 4),
        token(0x02, 4),
        token(0x1C, 1),
        token(0x1D, 1),
        token(0x1E, 2),
        token(0x1F, 8),
        token(0x19, 3),
        [vec![0x19, 0x04, 1, 0], vec![0; 4]].concat(),
        [vec![0x19, 0x04, 0, 0], vec![0; 2]].concat(),
    ];
    tokens.extend((0x03..=0x16).map(|ptg| token(ptg, 0)));
    for class in [0x00, 0x20, 0x40] {
        for (ptg, operand) in [
            (0x20, 7),
            (0x21, 2),
            (0x22, 3),
            (0x23, 4),
            (0x24, 4),
            (0x25, 8),
            (0x26, 6),
            (0x27, 6),
            (0x28, 6),
            (0x29, 2),
            (0x2A, 4),
            (0x2B, 8),
            (0x2C, 4),
            (0x2D, 8),
            (0x39, 6),
            (0x3A, 6),
            (0x3B, 10),
            (0x3C, 6),
            (0x3D, 10),
        ] {
            tokens.push(token(ptg + class, operand));
        }
    }
    tokens
}

#[test]
fn every_sized_token_is_skipped_to_reach_a_wide_string() {
    for prefix in sized_tokens() {
        let tokens = [prefix.clone(), WIDE.to_vec()].concat();
        assert_eq!(has_wide_string(&tokens), Some(true), "{prefix:02x?}");
    }
}

#[test]
fn a_narrow_string_is_not_wide_whatever_precedes_it() {
    for prefix in sized_tokens() {
        let tokens = [prefix.clone(), NARROW.to_vec()].concat();
        assert_eq!(has_wide_string(&tokens), Some(false), "{prefix:02x?}");
    }
}

#[test]
fn only_bit_zero_of_the_flag_byte_makes_a_string_wide() {
    assert_eq!(has_wide_string(&[0x17, 1, 2, b'a']), Some(false));
    assert_eq!(has_wide_string(&[0x17, 1, 3, 0x3D, 0xD8]), Some(true));
}

#[test]
fn an_empty_wide_string_is_still_wide() {
    assert_eq!(has_wide_string(&[0x17, 0, 1]), Some(true));
}

#[test]
fn a_string_token_byte_inside_an_operand_is_not_a_string() {
    assert_eq!(
        has_wide_string(&[0x1E, 0x17, 0x01, 0x1D, 0x17]),
        Some(false)
    );
    assert_eq!(has_wide_string(&[0x44, 0x17, 1, 1, 0x17]), Some(false));
}

#[test]
fn unsized_or_truncated_tokens_give_no_answer() {
    assert_eq!(has_wide_string(&[0x00]), None);
    assert_eq!(has_wide_string(&[0x18, 1, 2, 3, 4, 5]), None);
    assert_eq!(has_wide_string(&[0x80]), None);
    assert_eq!(has_wide_string(&[0x44, 1, 1]), None);
    assert_eq!(has_wide_string(&[0x17, 5, 1, 0x3D]), None);
    assert_eq!(has_wide_string(&[0x17]), None);
    assert_eq!(has_wide_string(&[0x19, 0x04, 9]), None);
}

#[test]
fn several_strings_are_wide_when_any_is() {
    let tokens = [NARROW.to_vec(), vec![0x08], WIDE.to_vec()].concat();
    assert_eq!(has_wide_string(&tokens), Some(true));
}

#[test]
fn an_unsizable_token_stops_the_walk_before_a_later_wide_string() {
    for lead in [0x00, 0x18, 0x1A, 0x1B, 0x2E, 0x38, 0x3E, 0x7F, 0x80, 0xFF] {
        let tokens = [vec![lead], WIDE.to_vec()].concat();
        assert_eq!(has_wide_string(&tokens), None, "{lead:#x}");
    }
}
