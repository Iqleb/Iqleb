use super::{calamine_size, overruns};

fn complete_tokens() -> Vec<(u8, Vec<u8>)> {
    let mut tokens = vec![
        (0x01, 4),
        (0x18, 5),
        (0x1C, 1),
        (0x1D, 1),
        (0x1E, 2),
        (0x1F, 8),
        (0x39, 6),
        (0x59, 6),
    ]
    .into_iter()
    .map(|(ptg, size)| (ptg, vec![0; size]))
    .collect::<Vec<_>>();
    for class in [0x00, 0x20, 0x40] {
        for (ptg, size) in [
            (0x20, 7),
            (0x21, 2),
            (0x22, 3),
            (0x23, 4),
            (0x3A, 6),
            (0x3B, 10),
            (0x3C, 6),
            (0x3D, 10),
        ] {
            tokens.push((ptg + class, vec![0; size]));
        }
    }
    tokens
}

#[test]
fn a_token_with_all_its_operand_bytes_does_not_overrun() {
    for (ptg, operand) in complete_tokens() {
        let tokens = [vec![ptg], operand].concat();
        assert!(!overruns(&tokens, false), "{ptg:#x}");
    }
}

#[test]
fn a_token_one_byte_short_overruns() {
    for (ptg, mut operand) in complete_tokens() {
        operand.pop();
        let tokens = [vec![ptg], operand].concat();
        assert!(overruns(&tokens, false), "{ptg:#x}");
    }
}

#[test]
fn references_and_areas_are_smaller_in_biff5() {
    for (ptg, biff5, biff8) in [(0x44, 3, 4), (0x45, 6, 8), (0x4A, 3, 4), (0x4B, 6, 8)] {
        for class in [0x00, 0x20, 0x40] {
            let ptg = ptg - 0x20 + class;
            assert_eq!(calamine_size(ptg, &[], true), Some(biff5), "{ptg:#x}");
            assert_eq!(calamine_size(ptg, &[], false), Some(biff8), "{ptg:#x}");
        }
    }
    assert!(!overruns(&[0x44, 0, 0, 0], true));
    assert!(overruns(&[0x44, 0, 0, 0], false));
}

#[test]
fn an_operatorless_token_never_overruns() {
    for ptg in 0x03..=0x16 {
        assert!(!overruns(&[ptg], false), "{ptg:#x}");
    }
}

#[test]
fn a_string_is_sized_by_its_count_plus_two_in_both_versions() {
    assert!(!overruns(&[0x17, 2, 0, b'a', b'b'], false));
    assert!(!overruns(&[0x17, 2, 0, b'a', b'b'], true));
    assert!(overruns(&[0x17, 2, 0, b'a'], false));
    assert!(overruns(&[0x17], false));
}

#[test]
fn a_biff5_string_swallows_the_next_token_as_calamine_reads_it() {
    let tokens = [&[0x17, 3][..], b"abc", &[0x42, 1, 0x7D, 0]].concat();
    assert!(overruns(&tokens, true));
}

#[test]
fn attribute_tokens_are_sized_by_their_kind() {
    for kind in [0x01, 0x02, 0x08, 0x10, 0x20, 0x21, 0x40, 0x41] {
        assert!(!overruns(&[0x19, kind, 0, 0], false), "{kind:#x}");
        assert!(overruns(&[0x19, kind, 0], false), "{kind:#x}");
    }
    assert!(overruns(&[0x19], false));
    assert!(overruns(&[0x19, 0x04, 1], false));
    assert!(overruns(&[0x19, 0x04, 0x16], false));
}

#[test]
fn a_choose_attribute_is_sized_by_its_count() {
    assert!(!overruns(&[0x19, 0x04, 1, 0, 0, 0, 0, 0], false));
    assert!(overruns(&[0x19, 0x04, 1, 0, 0, 0, 0], false));
    assert!(!overruns(&[0x19, 0x04, 0, 0, 0, 0], false));
}

#[test]
fn an_unrecognised_token_ends_the_walk_without_an_overrun() {
    for ptg in [0x00, 0x1A, 0x26, 0x29, 0x79, 0x80] {
        assert!(!overruns(&[ptg], false), "{ptg:#x}");
        assert!(!overruns(&[0x44, 0, 0, 0, 0, ptg, 0x1F], false), "{ptg:#x}");
    }
    assert!(!overruns(&[0x19, 0x30, 0], false));
}

#[test]
fn an_empty_token_stream_does_not_overrun() {
    assert!(!overruns(&[], false));
    assert!(!overruns(&[], true));
}
