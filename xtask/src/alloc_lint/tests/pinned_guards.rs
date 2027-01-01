use super::unbounded;
use crate::alloc_lint::bound::is_bounded;
use crate::alloc_lint::sites::Family;

#[test]
fn the_free_function_min_is_bounded_only_by_a_bounded_argument() {
    assert!(!is_bounded("min(n, m)"));
    assert!(!is_bounded("std::cmp::min(n, m)"));
    assert!(!is_bounded("min(a.len(), b.len())"));
    assert!(is_bounded("min(n, 4096)"));
    assert!(is_bounded("std::cmp::min(CAP, n)"));
}

#[test]
fn tokens_after_a_complete_expression_make_it_unbounded() {
    assert!(!is_bounded("4096 4096"));
    assert!(!is_bounded("CAP CAP"));
    assert!(!is_bounded("16 n"));
    assert!(!is_bounded("CAP)"));
    assert!(!is_bounded("4096 }"));
    assert!(is_bounded("(4096)"));
}

#[test]
fn try_reserve_exact_is_a_reserve_site() {
    assert_eq!(unbounded("v.try_reserve_exact(n)?;"), vec![Family::Reserve]);
    assert!(unbounded("v.try_reserve_exact(16)?;").is_empty());
    assert_eq!(unbounded("v.try_reserve(n)?;"), vec![Family::Reserve]);
    assert_eq!(unbounded("v.reserve_exact(n);"), vec![Family::Reserve]);
}

#[test]
fn align_of_and_size_of_are_constant_sizes() {
    assert!(is_bounded("align_of::<u64>()"));
    assert!(is_bounded("std::mem::align_of::<Header>() * 4"));
    assert!(is_bounded("size_of::<u64>()"));
    assert!(!is_bounded("align_of_val(x)"));
    assert!(!is_bounded("n * align_of::<u64>()"));
}
