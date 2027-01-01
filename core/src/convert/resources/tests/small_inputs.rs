use super::*;

const TEXT_FLOOR: usize = 32 * MIB;
const PARQUET_FLOOR: usize = 112 * MIB;

fn reserved(input: &Path, to: OutputFormat, budget: usize) -> Result<(usize, usize), String> {
    let resources = ResourceArbiter::new(4, budget);
    let permit = acquire(&resources, input, to).map_err(|error| error.to_string())?;
    Ok((
        resources.usage().memory_bytes,
        permit.allocation.parquet_memory,
    ))
}

#[test]
fn a_small_delimited_file_takes_a_cap_below_the_usual_floor() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["s.csv", "s.tsv", "s.psv", "s.txt"] {
        let input = file(dir.path(), name, SMALL_INPUT_BYTES);
        for budget in [TEXT_FLOOR, 100 * MIB, READER_BYTES - 1] {
            let (memory, _) = reserved(&input, OutputFormat::Xlsx, budget).unwrap();
            assert_eq!(memory, budget, "{name}");
        }
        for (budget, encode) in [
            (PARQUET_FLOOR, 80 * MIB),
            (128 * MIB, 96 * MIB),
            (255 * MIB, MIN_ENCODE_BYTES),
        ] {
            assert_eq!(
                reserved(&input, OutputFormat::Parquet, budget),
                Ok((budget, encode)),
                "{name}"
            );
        }
    }
}

#[test]
fn a_cap_that_holds_the_usual_floor_reserves_what_it_did_before() {
    let dir = tempfile::tempdir().unwrap();
    let small = file(dir.path(), "s.csv", 100);
    for budget in [READER_BYTES, 200 * MIB] {
        let (memory, _) = reserved(&small, OutputFormat::Xlsx, budget).unwrap();
        assert_eq!(memory, READER_BYTES);
    }
    assert_eq!(
        reserved(
            &small,
            OutputFormat::Parquet,
            READER_BYTES + MIN_ENCODE_BYTES
        ),
        Ok((READER_BYTES + MIN_ENCODE_BYTES, MIN_ENCODE_BYTES))
    );
}

#[test]
fn below_the_small_floor_the_refusal_names_that_floor() {
    let dir = tempfile::tempdir().unwrap();
    let small = file(dir.path(), "s.csv", 100);
    for (to, floor) in [
        (OutputFormat::Xlsx, TEXT_FLOOR),
        (OutputFormat::Parquet, PARQUET_FLOOR),
    ] {
        let error = reserved(&small, to, floor - MIB).unwrap_err();
        assert!(
            error.contains(&format!("requires {} MiB", floor / MIB)),
            "{error}"
        );
    }
}

#[test]
fn a_text_document_keeps_the_usual_floor() {
    let dir = tempfile::tempdir().unwrap();
    let input = file(dir.path(), "s.txt", 100);
    assert_eq!(
        reserved(&input, OutputFormat::Pdf, TEXT_FLOOR).map(|(memory, _)| memory),
        Ok(TEXT_FLOOR)
    );
    for to in [OutputFormat::Docx, OutputFormat::Html] {
        assert!(reserved(&input, to, READER_BYTES - 1).is_err(), "{to:?}");
    }
}

#[test]
fn a_larger_or_compressed_or_other_file_keeps_the_usual_floor() {
    let dir = tempfile::tempdir().unwrap();
    for input in [
        file(dir.path(), "large.csv", SMALL_INPUT_BYTES + 1),
        file(dir.path(), "packed.csv.gz", 100),
        file(dir.path(), "book.xlsx", 100),
    ] {
        for (to, floor) in [(OutputFormat::Json, 128), (OutputFormat::Parquet, 256)] {
            let error = reserved(&input, to, floor * MIB - 1).unwrap_err();
            assert!(error.contains(&format!("requires {floor} MiB")), "{error}");
        }
    }
}
