use super::super::bound::is_bounded;

#[test]
fn literals_and_consts_are_bounded() {
    for arg in [
        "16",
        "0",
        "4_096",
        "0x1000",
        "8usize",
        "MAX_ROWS",
        "Self::CAPACITY",
        "limits::MAX_BYTES",
        "crate::read::guard::MIN_BUDGET",
        "4 * 1024",
        "MAX_ROWS * 8 + 4",
        "(MAX_ROWS + 1) as usize",
        "1 << 20",
        "CHUNK as usize",
        "FIELDS.len()",
        "std::mem::size_of::<u64>()",
        "size_of::<Header>() * 4",
    ] {
        assert!(is_bounded(arg), "{arg}");
    }
}

#[test]
fn names_calls_and_fields_are_not_bounded() {
    for arg in [
        "n",
        "len",
        "self.len",
        "header.count as usize",
        "n * 8",
        "n + 1",
        "rows.len()",
        "u64::from(count)",
        "usize::try_from(n)?",
        "n.saturating_mul(8)",
        "CAP.max(n)",
        "if a { 1 } else { n }",
        "",
        "n.min(m)",
        "MAX_ROWS.max(n)",
        "0x1000 + n",
    ] {
        assert!(!is_bounded(arg), "{arg}");
    }
}

#[test]
fn min_is_bounded_only_by_a_bounded_argument() {
    assert!(is_bounded("n.min(MAX_ROWS)"));
    assert!(is_bounded("n.min(4096)"));
    assert!(is_bounded("(n as usize).min(MAX_ROWS)"));
    assert!(is_bounded("std::cmp::min(n, 4096)"));
    assert!(is_bounded("min(MAX_ROWS, n)"));
    assert!(is_bounded("n.min(MAX_ROWS) as usize"));
    assert!(!is_bounded("n.min(m)"));
    assert!(!is_bounded("n.min(limit)"));
    assert!(!is_bounded("n.min(self.cap)"));
    assert!(!is_bounded("n.max(MAX_ROWS)"));
}

#[test]
fn clamp_is_bounded_by_its_upper_argument() {
    assert!(is_bounded("n.clamp(1, MAX_ROWS)"));
    assert!(!is_bounded("n.clamp(MAX_ROWS, m)"));
    assert!(!is_bounded("n.clamp(MAX_ROWS)"));
}

#[test]
fn masks_and_shifts_follow_the_bounding_operand() {
    assert!(is_bounded("n & 0xFFFF"));
    assert!(is_bounded("0xFF & n"));
    assert!(is_bounded("n % 16"));
    assert!(!is_bounded("16 % n"));
    assert!(is_bounded("MAX >> n"));
    assert!(!is_bounded("n >> 1"));
    assert!(!is_bounded("n / 2"));
    assert!(is_bounded("MAX_ROWS / 2"));
}

#[test]
fn only_helpers_named_in_the_constant_are_bounded_calls() {
    for helper in crate::alloc_lint::HELPERS {
        assert!(is_bounded(&format!("{helper}(budget, n)?")), "{helper}");
        assert!(
            is_bounded(&format!("guard::{helper}(budget, n)")),
            "{helper}"
        );
    }
    assert!(!is_bounded("checked_len(n)?"));
    assert!(!is_bounded("charge(n)"));
    assert!(!is_bounded("charged_other(n)"));
}

#[test]
fn saturating_arithmetic_on_a_const_stays_bounded() {
    assert!(is_bounded("CAP.saturating_mul(2)"));
    assert!(!is_bounded("CAP.saturating_mul(n)"));
    assert!(!is_bounded("n.saturating_mul(2)"));
}

#[test]
fn a_lowercase_name_that_looks_like_a_const_is_not_one() {
    assert!(!is_bounded("max_rows"));
    assert!(!is_bounded("Max"));
    assert!(!is_bounded("Self::max_rows"));
}
