use super::*;
use crate::document_security::PdfLimits;

const TABLE_ENTRIES: usize = 100;

struct Document {
    control: WorkControl,
    limits: PdfLimits,
}

fn document() -> Document {
    Document {
        control: WorkControl::default(),
        limits: PdfLimits::default(),
    }
}

fn table() -> Result<BTreeMap<String, ObjectId>, SafetyError> {
    Ok((0..TABLE_ENTRIES)
        .map(|index| {
            (
                format!("N{index}"),
                ObjectId {
                    number: index as u32,
                    generation: 0,
                },
            )
        })
        .collect())
}

fn run(
    document: &Document,
    dictionaries: &[Vec<u8>],
    pages: usize,
    per_page: usize,
) -> (usize, u64) {
    let cache = CategoryCache::<BTreeMap<String, ObjectId>>::default();
    let mut budget = PdfBudget::new(document.limits, &document.control);
    let mut builds = 0;
    for page in 0..pages {
        budget.page().expect("page");
        let dictionary = &dictionaries[page % dictionaries.len()];
        for _ in 0..per_page {
            let built = cache
                .get(dictionary, &mut budget, || {
                    builds += 1;
                    table()
                })
                .expect("table");
            assert_eq!(built.len(), TABLE_ENTRIES);
        }
    }
    (builds, budget.cached_bytes())
}

fn dictionaries(count: usize) -> Vec<Vec<u8>> {
    (0..count).map(|index| vec![index as u8; 32]).collect()
}

#[test]
fn a_dictionary_looked_up_on_a_second_page_is_built_twice_for_any_number_of_pages() {
    let document = document();
    let (few, cached) = run(&document, &dictionaries(1), 8, 1);
    let (many, _) = run(&document, &dictionaries(1), 512, 1);
    assert_eq!((few, many), (2, 2));
    assert!(cached > 0);
}

#[test]
fn pages_that_each_have_their_own_dictionary_retain_no_table() {
    let (builds, cached) = run(&document(), &dictionaries(200), 200, 1);
    assert_eq!(builds, 200);
    assert_eq!(cached, 0);
}

#[test]
fn a_dictionary_looked_up_repeatedly_on_one_page_is_built_twice() {
    let (few, cached) = run(&document(), &dictionaries(1), 1, 3);
    let (many, _) = run(&document(), &dictionaries(1), 1, 300);
    assert_eq!((few, many), (2, 2));
    assert!(cached > 0);
}

#[test]
fn pages_that_each_look_their_own_dictionary_up_twice_keep_no_table_past_the_page() {
    let document = document();
    let dictionaries = dictionaries(201);
    let cache = CategoryCache::<Names>::default();
    let mut budget = PdfBudget::new(document.limits, &document.control);
    let (_, one) = run(&document, &dictionaries[..1], 8, 1);
    let mut builds = 0;
    for dictionary in &dictionaries[..200] {
        budget.page().expect("page");
        lookup(&cache, &mut budget, dictionary, &mut builds);
        assert_eq!(budget.cached_bytes(), 0);
        lookup(&cache, &mut budget, dictionary, &mut builds);
        assert_eq!(budget.cached_bytes(), one);
    }
    assert_eq!(builds, 400);
    budget.page().expect("page");
    lookup(&cache, &mut budget, &dictionaries[200], &mut builds);
    assert_eq!(budget.cached_bytes(), 0);
}

#[test]
fn a_table_kept_for_one_page_is_reused_and_kept_once_a_later_page_looks_it_up() {
    let document = document();
    let dictionaries = dictionaries(2);
    let cache = CategoryCache::<Names>::default();
    let mut budget = PdfBudget::new(document.limits, &document.control);
    let (_, one) = run(&document, &dictionaries[..1], 8, 1);
    let mut builds = 0;
    budget.page().expect("page");
    for _ in 0..3 {
        lookup(&cache, &mut budget, &dictionaries[0], &mut builds);
    }
    budget.page().expect("page");
    lookup(&cache, &mut budget, &dictionaries[0], &mut builds);
    assert_eq!(builds, 2);
    for _ in 0..2 {
        budget.page().expect("page");
        lookup(&cache, &mut budget, &dictionaries[1], &mut builds);
        lookup(&cache, &mut budget, &dictionaries[1], &mut builds);
    }
    assert_eq!(builds, 4);
    assert_eq!(budget.cached_bytes(), 2 * one);
    budget.page().expect("page");
    lookup(&cache, &mut budget, &dictionaries[0], &mut builds);
    assert_eq!(builds, 4);
}

#[test]
fn a_table_the_budget_cannot_afford_is_built_each_time_and_never_refuses() {
    let mut document = document();
    document.limits.max_retained_bytes = 1024;
    let (builds, cached) = run(&document, &dictionaries(1), 50, 1);
    assert_eq!(builds, 50);
    assert_eq!(cached, 0);
}

#[test]
fn the_number_of_retained_tables_is_bounded() {
    let document = document();
    let (_, one) = run(&document, &dictionaries(1), 8, 1);
    let (_, many) = run(&document, &dictionaries(300), 900, 1);
    assert_eq!(many, 64 * one);
}

#[test]
fn several_shared_dictionaries_are_each_built_twice_and_then_reused() {
    let (builds, cached) = run(&document(), &dictionaries(10), 100, 1);
    assert_eq!(builds, 20);
    let (_, one) = run(&document(), &dictionaries(1), 8, 1);
    assert_eq!(cached, 10 * one);
}

#[test]
fn a_table_is_charged_at_twice_its_entries_plus_their_names() {
    let (_, cached) = run(&document(), &dictionaries(1), 8, 1);
    let per_entry = 2 * (std::mem::size_of::<String>() + std::mem::size_of::<ObjectId>()) + 16;
    let names: usize = (0..TABLE_ENTRIES)
        .map(|index| format!("N{index}").len())
        .sum();
    assert_eq!(cached as usize, TABLE_ENTRIES * per_entry + names);
}

type Names = BTreeMap<String, ObjectId>;

fn lookup(
    cache: &CategoryCache<Names>,
    budget: &mut PdfBudget<'_>,
    dictionary: &[u8],
    builds: &mut usize,
) -> usize {
    cache
        .get(dictionary, budget, || {
            *builds += 1;
            table()
        })
        .expect("table")
        .len()
}

#[test]
fn shared_dictionaries_in_rotation_beyond_the_bound_are_built_for_every_page() {
    let document = document();
    let (within, _) = run(&document, &dictionaries(64), 64 * 6, 1);
    assert_eq!(within, 128);
    let (beyond, _) = run(&document, &dictionaries(65), 65 * 6, 1);
    assert_eq!(beyond, 65 * 6);
}

#[test]
fn the_oldest_retained_table_is_the_one_dropped() {
    let document = document();
    let dictionaries = dictionaries(65);
    let cache = CategoryCache::<Names>::default();
    let mut budget = PdfBudget::new(document.limits, &document.control);
    let mut builds = 0;
    for _ in 0..2 {
        for dictionary in &dictionaries {
            budget.page().expect("page");
            lookup(&cache, &mut budget, dictionary, &mut builds);
        }
    }
    assert_eq!(builds, 130);
    budget.page().expect("page");
    lookup(&cache, &mut budget, &dictionaries[64], &mut builds);
    lookup(&cache, &mut budget, &dictionaries[1], &mut builds);
    assert_eq!(builds, 130);
    lookup(&cache, &mut budget, &dictionaries[0], &mut builds);
    assert_eq!(builds, 131);
}

#[test]
fn a_retained_table_is_served_only_to_a_dictionary_with_the_same_start_and_length() {
    let document = document();
    let buffer = [7u8; 64];
    let cache = CategoryCache::<Names>::default();
    let mut budget = PdfBudget::new(document.limits, &document.control);
    let mut builds = 0;
    let mut sized = |length: usize, budget: &mut PdfBudget<'_>| {
        cache
            .get(&buffer[..length], budget, || {
                builds += 1;
                Ok((0..length)
                    .map(|index| {
                        (
                            format!("N{index}"),
                            ObjectId {
                                number: index as u32,
                                generation: 0,
                            },
                        )
                    })
                    .collect::<Names>())
            })
            .expect("table")
            .len()
    };
    for _ in 0..2 {
        budget.page().expect("page");
        assert_eq!(sized(32, &mut budget), 32);
    }
    budget.page().expect("page");
    assert_eq!(sized(32, &mut budget), 32);
    assert_eq!(sized(48, &mut budget), 48);
}

#[test]
fn tables_are_dropped_when_the_budget_needs_the_bytes_back() {
    let mut document = document();
    document.limits.max_retained_bytes = 400_000;
    let dictionary = vec![1u8; 32];
    let cache = CategoryCache::<Names>::default();
    let mut budget = PdfBudget::new(document.limits, &document.control);
    let mut builds = 0;
    for _ in 0..3 {
        budget.page().expect("page");
        lookup(&cache, &mut budget, &dictionary, &mut builds);
    }
    assert_eq!(builds, 2);
    assert!(budget.cached_bytes() > 0);
    budget
        .retain(document.limits.max_retained_bytes)
        .expect("the whole limit is available to retained bytes");
    assert_eq!(budget.cached_bytes(), 0);
    budget.page().expect("page");
    lookup(&cache, &mut budget, &dictionary, &mut builds);
    assert_eq!(builds, 3);
}

const TRACKED_DICTIONARIES: usize = 1 << 16;

#[test]
fn only_the_bounded_number_of_dictionaries_is_tracked_for_a_second_sighting() {
    let document = document();
    let buffer = vec![0u8; TRACKED_DICTIONARIES + 1];
    let cache = CategoryCache::<Names>::default();
    let mut budget = PdfBudget::new(document.limits, &document.control);
    let mut builds = 0;
    let mut look = |index: usize, budget: &mut PdfBudget<'_>| {
        cache
            .get(&buffer[index..=index], budget, || {
                builds += 1;
                Ok(Names::new())
            })
            .expect("table");
        builds
    };
    budget.page().expect("page");
    for index in 0..=TRACKED_DICTIONARIES {
        look(index, &mut budget);
    }
    budget.page().expect("page");
    let before = look(TRACKED_DICTIONARIES - 1, &mut budget);
    let before = look(TRACKED_DICTIONARIES, &mut budget).max(before);
    budget.page().expect("page");
    let at_cap = look(TRACKED_DICTIONARIES - 1, &mut budget);
    assert_eq!(at_cap, before);
    let past_cap = look(TRACKED_DICTIONARIES, &mut budget);
    assert_eq!(past_cap, at_cap + 1);
}
