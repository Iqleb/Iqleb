use super::super::delta::{well_formed, widest_prefixed_value, widest_suffix_length, Delta};
use super::support::uleb;

fn short_page(declared: u64) -> Vec<u8> {
    let mut page = Vec::new();
    uleb(declared.next_multiple_of(128), &mut page);
    uleb(4, &mut page);
    uleb(declared, &mut page);
    uleb(0, &mut page);
    uleb(0, &mut page);
    page.extend([0u8; 4]);
    page
}

fn walk_steps(page: &[u8], declared: u64) -> u64 {
    let Some(mut stream) = Delta::new(page, 32, declared) else {
        return 0;
    };
    let mut steps = 0;
    while let Some(Some(_)) = stream.next_value() {
        steps += 1;
    }
    steps
}

#[test]
fn walk_steps_of_a_short_delta_page_do_not_grow_with_its_declared_count() {
    let n = 1u64 << 16;
    let (small, large) = (short_page(n), short_page(8 * n));
    let (at_n, at_8n) = (walk_steps(&small, n), walk_steps(&large, 8 * n));
    assert!(at_n <= small.len() as u64, "{at_n}");
    assert!(at_8n <= large.len() as u64, "{at_8n}");
}

#[test]
fn every_delta_check_refuses_a_page_that_declares_more_than_its_bytes_hold() {
    let n = 1u64 << 16;
    let page = short_page(n);
    assert!(!well_formed(&page, 32, n));
    assert!(widest_suffix_length(&page, n).is_none());
    assert!(widest_prefixed_value(&page, n).is_none());
}

#[test]
fn a_page_declaring_exactly_what_its_whole_blocks_hold_is_the_largest_one_admitted() {
    let mut page = Vec::new();
    for field in [128, 4, 129, 0] {
        uleb(field, &mut page);
    }
    page.extend([0u8; 5 + 4]);
    assert!(Delta::new(&page, 32, 129).is_some());
    page[3] = 0x82;
    assert!(Delta::new(&page, 32, 130).is_none());
}
