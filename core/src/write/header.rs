use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use arrow::datatypes::Schema;
use arrow::record_batch::RecordBatch;

use crate::format::OutputFormat;
use crate::note::{listed, quoted};
use crate::read::BatchSource;
use crate::{Detail, IqlebError, Note, NoteDetail, NoteKind};

fn generated(index: usize) -> String {
    format!("column_{}", index + 1)
}

fn is_blank(name: &str) -> bool {
    name.trim().is_empty()
}

fn replacements(names: &[&str]) -> Vec<(usize, String)> {
    if !names.iter().any(|name| is_blank(name)) {
        return Vec::new();
    }
    let written: HashSet<&str> = names
        .iter()
        .copied()
        .filter(|name| !is_blank(name))
        .collect();
    let colliding: Vec<usize> = (0..names.len())
        .filter(|&i| is_blank(names[i]) && written.contains(generated(i).as_str()))
        .collect();
    if colliding.is_empty() {
        return Vec::new();
    }
    let mut taken: HashSet<String> = written.iter().map(|name| name.to_string()).collect();
    taken.extend(
        (0..names.len())
            .filter(|&i| is_blank(names[i]))
            .map(generated),
    );
    let mut from = 0;
    colliding
        .into_iter()
        .map(|i| {
            let (k, name) = (from.max(i + 2)..)
                .map(|n| (n, format!("column_{n}")))
                .find(|(_, name)| taken.insert(name.clone()))
                .expect("an unbounded range holds a free name");
            from = k + 1;
            (i, name)
        })
        .collect()
}

fn note(renames: &[(usize, String)]) -> Note {
    let listed = listed(
        renames
            .iter()
            .map(|(i, name)| format!("unnamed column {} as {}", i + 1, quoted(name))),
        ", ",
    );
    Note::new(
        format!(
            "Wrote {listed}: a blank header reads back as 'column_N' from its position, which another column already uses."
        ),
        NoteDetail {
            columns: renames.iter().map(|(_, name)| name.clone()).collect(),
            count: Some(renames.len() as u64),
            ..NoteDetail::new(NoteKind::BlankHeaderRenamed)
        },
    )
}

pub(crate) fn name_colliding_blanks(
    source: BatchSource,
    input: &Path,
    to: OutputFormat,
    header: bool,
) -> (BatchSource, Option<Note>) {
    let writes_header = match to {
        OutputFormat::Xlsx | OutputFormat::Ods => true,
        OutputFormat::Csv | OutputFormat::Tsv | OutputFormat::Psv | OutputFormat::DelimitedText => {
            header
        }
        _ => false,
    };
    if !writes_header {
        return (source, None);
    }
    let names: Vec<&str> = source
        .schema
        .fields()
        .iter()
        .map(|f| f.name().as_str())
        .collect();
    let renames = replacements(&names);
    if renames.is_empty() {
        return (source, None);
    }
    let mut fields: Vec<_> = source
        .schema
        .fields()
        .iter()
        .map(|f| f.as_ref().clone())
        .collect();
    for (i, name) in &renames {
        fields[*i] = fields[*i].clone().with_name(name.clone());
    }
    let schema = Arc::new(Schema::new_with_metadata(
        fields,
        source.schema.metadata().clone(),
    ));
    let path = input.to_path_buf();
    let batch_schema = schema.clone();
    let batches = source.batches.map(move |batch| {
        batch.and_then(|batch| {
            RecordBatch::try_new(batch_schema.clone(), batch.columns().to_vec()).map_err(|e| {
                IqlebError::ReadFailed {
                    path: path.display().to_string(),
                    detail: Detail::foreign(e),
                }
            })
        })
    });
    let note = note(&renames);
    (
        BatchSource {
            schema,
            batches: Box::new(batches),
            ..source
        },
        Some(note),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(names: &[&str]) -> Vec<(usize, String)> {
        replacements(names)
    }

    fn pair(index: usize, name: &str) -> (usize, String) {
        (index, name.to_string())
    }

    #[test]
    fn a_blank_beside_its_generated_name_takes_the_next_free_position_name() {
        assert_eq!(named(&["column_2", "", "x"]), [pair(1, "column_3")]);
        assert_eq!(named(&["", "column_1"]), [pair(0, "column_2")]);
        assert_eq!(named(&["", "a", "column_1"]), [pair(0, "column_2")]);
    }

    #[test]
    fn the_replacement_avoids_written_and_generated_names_and_other_replacements() {
        assert_eq!(named(&["column_2", "", "\t"]), [pair(1, "column_4")]);
        assert_eq!(named(&["column_2", " ", "column_3"]), [pair(1, "column_4")]);
        assert_eq!(
            named(&["column_1", " ", "", "column_3"]),
            [pair(2, "column_4")]
        );
        assert_eq!(
            named(&["", " ", "column_1", "column_2"]),
            [pair(0, "column_3"), pair(1, "column_4")]
        );
    }

    #[test]
    fn the_position_counts_from_the_blank_not_from_one() {
        let mut names = vec!["a"; 9];
        names.extend(["", "column_10"]);
        assert_eq!(named(&names), [pair(9, "column_11")]);
    }

    #[test]
    fn names_that_only_look_alike_do_not_collide() {
        for names in [
            &["column_02", ""][..],
            &["COLUMN_2", ""],
            &["column_2 ", ""],
            &[" ", "column_2"],
            &["column_1", "column_2", "", "column_4"],
            &["a", "", "b"],
            &["a", "b"],
        ] {
            assert!(named(names).is_empty(), "{names:?}");
        }
    }

    fn naive(names: &[&str]) -> Vec<(usize, String)> {
        let blank = |name: &str| name.trim().is_empty();
        let generated = |i: usize| format!("column_{}", i + 1);
        let written: HashSet<&str> = names.iter().copied().filter(|n| !blank(n)).collect();
        let mut taken: HashSet<String> = written.iter().map(|n| n.to_string()).collect();
        taken.extend((0..names.len()).filter(|&i| blank(names[i])).map(generated));
        (0..names.len())
            .filter(|&i| blank(names[i]) && written.contains(generated(i).as_str()))
            .map(|i| {
                let name = (i + 2..)
                    .map(|n| format!("column_{n}"))
                    .find(|name| taken.insert(name.clone()))
                    .unwrap();
                (i, name)
            })
            .collect()
    }

    fn next(state: &mut u64) -> u64 {
        *state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *state >> 33
    }

    fn random_names(state: &mut u64, width: usize, density: u64) -> Vec<String> {
        (0..width)
            .map(|_| match next(state) % 4 {
                0 => ["", " ", "\t"][(next(state) % 3) as usize].to_string(),
                1 | 2 => format!(
                    "column_{}",
                    1 + next(state) % (width as u64 * density / 4 + 2)
                ),
                _ => format!("n{}", next(state) % 50),
            })
            .collect()
    }

    #[test]
    fn the_replacements_match_the_naive_search_on_seeded_random_names() {
        let mut state = 7;
        for round in 0..3000 {
            let width = if round % 100 == 0 {
                2500
            } else {
                1 + (next(&mut state) % 40) as usize
            };
            let density = 1 + next(&mut state) % 6;
            let owned = random_names(&mut state, width, density);
            let names: Vec<&str> = owned.iter().map(String::as_str).collect();
            assert_eq!(replacements(&names), naive(&names), "round {round}");
        }
    }

    #[test]
    fn a_long_run_of_taken_names_is_skipped_once() {
        let mut owned: Vec<String> = vec![" ".to_string(); 10_000];
        owned.extend((1..=20_000).map(|n| format!("column_{n}")));
        let names: Vec<&str> = owned.iter().map(String::as_str).collect();
        let found = replacements(&names);
        assert_eq!(found.len(), 10_000);
        assert_eq!(found[0], (0, "column_20001".to_string()));
        assert_eq!(found[9_999], (9_999, "column_30000".to_string()));
    }
}
