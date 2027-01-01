use std::fmt::Write;

use super::*;

fn random(state: &mut u64, below: usize) -> usize {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    ((*state >> 33) as usize) % below
}

fn record(state: &mut u64, parts: usize, words: usize) -> String {
    let space = "text ".repeat(1 + random(state, words));
    let mut out = format!("<row at='1' xmlns:n='{}{space}'>", random(state, 1000));
    for _ in 0..parts {
        let name = random(state, 20);
        let text = "text ".repeat(1 + random(state, words));
        match random(state, 4) {
            0 => write!(out, "<e{name} k='{text}'/><none{name}/>"),
            1 => write!(out, "<e{name}/>{text}"),
            2 => write!(out, "<e{name}><b>{text}</b>{text}</e{name}>"),
            _ => write!(out, "<e{name}>{text}&amp;{text}</e{name}>"),
        }
        .unwrap();
    }
    out + "</row>"
}

pub(super) fn file(body: &str) -> tempfile::NamedTempFile {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), format!("<rows version='1'>{body}</rows>")).unwrap();
    file
}

fn records(count: usize, parts: usize, words: usize) -> tempfile::NamedTempFile {
    let mut state = 7;
    file(
        &(0..count)
            .map(|_| record(&mut state, parts, words))
            .collect::<String>(),
    )
}

fn read(path: &Path, limit: u64) -> Result<(usize, usize, u64), IqlebError> {
    let budget = Budget::new(path, limit);
    let source = open_with(path, None, budget.clone())?;
    let (mut rows, mut batches) = (0, 0);
    for batch in source.batches {
        rows += batch?.num_rows();
        batches += 1;
    }
    Ok((rows, batches, budget.used()))
}

fn lengths<'a>(names: impl IntoIterator<Item = &'a String>) -> u64 {
    names.into_iter().map(|name| name.len() as u64).sum()
}

#[test]
fn a_held_record_is_charged_in_proportion_and_released() {
    let run = |parts: usize| {
        let file = records(1, parts, 8);
        let budget = Budget::new(file.path(), u64::MAX);
        let mut walker = Walker::open(file.path(), "row", &budget).unwrap();
        let found = walker.next_record().unwrap().unwrap();
        let held = lengths(
            found
                .values
                .iter()
                .flat_map(|(name, value)| std::iter::once(name).chain(value)),
        );
        let charged = found.charge.bytes();
        assert!(charged >= held + (found.values.len() * size_of::<(String, String)>()) as u64);
        assert!(budget.used() > charged + lengths(&walker.empty));
        let used = budget.used();
        drop(found);
        assert_eq!(budget.used(), used - charged);
        drop(walker);
        assert_eq!(budget.used(), 0);
        charged
    };
    let (small, large) = (run(50), run(400));
    assert!(
        large > 6 * small && large < 10 * small,
        "{small} then {large} bytes"
    );
}

#[test]
fn each_step_needs_room_for_what_it_holds() {
    let file = records(1, 80, 2000);
    let walk = |budget: &Budget| Walker::open(file.path(), "row", budget)?.next_record();
    let budget = Budget::new(file.path(), u64::MAX);
    let mut walker = Walker::open(file.path(), "row", &budget).unwrap();
    let found = walker.next_record().unwrap().unwrap();
    let used = budget.used();
    let length = |wanted: &dyn Fn(&str) -> bool| {
        let texts = found.values.iter().filter(|(name, _)| wanted(name));
        texts
            .filter_map(|(_, text)| text.as_ref())
            .map(|text| text.len() as u64)
            .collect::<Vec<_>>()
    };
    let longest = length(&|name| name.contains('@'))
        .into_iter()
        .max()
        .unwrap();
    assert!(used - found.charge.bytes() >= 2 * longest);

    let collected: u64 = length(&|name| name == RECORD_TEXT).iter().sum();
    let short = Budget::new(file.path(), used + collected * 29 / 10);
    assert_eq!(walk(&short).err().unwrap().kind(), "needs-memory");
    assert!(walk(&Budget::new(file.path(), used + 4 * collected)).is_ok());

    let limit = used + 3 * length(&|_| true).iter().sum::<u64>();
    let mut source = open_with(file.path(), None, Budget::new(file.path(), limit)).unwrap();
    let error = source.batches.next().unwrap().unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert!(source.batches.next().is_none());
    assert_eq!(read(file.path(), 2 * limit).unwrap().0, 1);
}

#[test]
fn the_names_a_file_uses_are_charged() {
    let file = records(20, 40, 100);
    let budget = Budget::new(file.path(), u64::MAX);
    let found = census(file.path(), &budget).unwrap();
    let kinds = [&found.namespaces, &found.candidates, &found.root_values];
    assert!(kinds.iter().all(|names| !names.is_empty()));
    let entries: usize = kinds.iter().map(|names| names.len()).sum();
    let held: u64 = kinds.into_iter().map(lengths).sum();
    assert!(found._charge.bytes() >= NAME_COPIES * held + entries as u64 * ENTRY_BYTES);
    let shape = shape(file.path(), "row", &budget).unwrap();
    assert!(!shape.empty.is_empty());
    let entries = shape.columns.names.len() + shape.empty.len();
    let held = lengths(shape.columns.names.iter().chain(&shape.empty));
    assert!(shape.charge.bytes() >= NAME_COPIES * held + entries as u64 * ENTRY_BYTES);
}

#[test]
fn a_file_larger_than_its_budget_is_read_whole() {
    let file = records(8000, 12, 8);
    let limit = 3 << 20;
    assert!(std::fs::metadata(file.path()).unwrap().len() > limit);
    let (rows, batches, used) = read(file.path(), limit).unwrap();
    assert_eq!((rows, used), (8000, 0));
    assert!(batches > 1);
    let (rows, batches, used) = read(file.path(), u64::MAX).unwrap();
    assert_eq!((rows, batches, used), (8000, 1, 0));
}

#[test]
fn a_record_that_does_not_fit_the_budget_is_refused() {
    let file = records(3, 4000, 8);
    let error = read(file.path(), 1 << 20).unwrap_err();
    assert_eq!(error.kind(), "needs-memory", "{error}");
    assert_eq!(read(file.path(), 1 << 26).unwrap().0, 3);
}
