mod validation;

use std::fs;
use std::path::Path;

use iqleb_core::{convert, ConvertOptions, OutputFormat};
use parquet::file::reader::{FileReader, SerializedFileReader};
use rusqlite::Connection;

use super::columnar::{self, Codec};
use super::rows::{csv_header, iso_date, Rows};
use super::{fixture_seed, fixtures, sheet, sqlite, text, Tier, SEED};

const ROWS: u64 = 60;

#[test]
fn every_generated_day_is_the_date_sqlite_computes() {
    let connection = Connection::open_in_memory().unwrap();
    let mut query = connection
        .prepare("SELECT date(?1 * 86400, 'unixepoch')")
        .unwrap();
    for day in 0..60_000_i64 {
        let expected: String = query.query_row([day], |row| row.get(0)).unwrap();
        assert_eq!(iso_date(day), expected, "day {day}");
    }
}

#[test]
fn generated_rows_keep_their_ranges_and_shares() {
    let rows: Vec<_> = Rows::new(SEED).take(5_000).collect();
    for row in &rows {
        assert!((100_000..1_000_000).contains(&row.account_id));
        assert!((1..=500).contains(&row.quantity));
        assert!((0..10_000_000).contains(&row.amount_cents));
        assert!((0..=2_500).contains(&row.tax_bp));
        assert!((16_436..20_454).contains(&row.days));
        assert_eq!(row.micros.div_euclid(86_400_000_000), i64::from(row.days));
    }
    let active = rows.iter().filter(|row| row.active).count();
    assert!((3_800..=4_200).contains(&active), "{active} active");
    let empty = rows.iter().filter(|row| row.note.is_none()).count();
    assert!((400..=600).contains(&empty), "{empty} without a note");
    let quoted = rows
        .iter()
        .filter(|row| row.note.as_ref().is_some_and(|note| note.contains(',')))
        .count();
    assert!((1_150..=1_350).contains(&quoted), "{quoted} with a comma");
}

#[test]
fn each_tier_has_its_name_and_row_counts() {
    for (name, tier, rows) in [
        (
            "smoke",
            Tier::Smoke,
            [
                5_000, 5_000, 5_000, 5_000, 2_000, 1_000, 5_000, 5_000, 5_000, 5_000, 90, 90, 90,
            ],
        ),
        (
            "standard",
            Tier::Standard,
            [
                9_500_000, 9_500_000, 4_350_000, 4_350_000, 200_000, 100_000, 1_000_000,
                13_500_000, 13_500_000, 2_000_000, 90, 90, 90,
            ],
        ),
        (
            "large",
            Tier::Large,
            [
                21_000_000, 21_000_000, 9_600_000, 9_600_000, 500_000, 1_000_000, 2_000_000,
                56_000_000, 56_000_000, 5_000_000, 90, 90, 90,
            ],
        ),
    ] {
        assert_eq!(Tier::parse(name), Some(tier));
        assert_eq!(tier.name(), name);
        let listed: Vec<u64> = fixtures(tier).iter().map(|fixture| fixture.rows).collect();
        assert_eq!(listed, rows, "{name}");
    }
}

#[test]
fn every_fixture_has_its_own_seed() {
    let mut seeds: Vec<u64> = fixtures(Tier::Smoke)
        .iter()
        .map(|fixture| fixture_seed(fixture.id))
        .collect();
    seeds.sort_unstable();
    seeds.dedup();
    assert_eq!(seeds.len(), 13);
}

#[test]
fn a_parquet_file_longer_than_one_batch_holds_every_row() {
    let path = std::env::temp_dir().join(format!("iqleb-batches-{}.parquet", std::process::id()));
    columnar::parquet(&path, 70_000, SEED, Codec::Snappy).unwrap();
    let reader = SerializedFileReader::new(fs::File::open(&path).unwrap()).unwrap();
    let rows = reader.metadata().file_metadata().num_rows();
    drop(reader);
    fs::remove_file(&path).unwrap();
    assert_eq!(rows, 70_000);
}

#[test]
fn a_missing_note_is_null_in_json() {
    let mut row = Rows::new(SEED).next().unwrap();
    row.note = None;
    let mut line = String::new();
    row.write_json(&mut line);
    assert!(line.ends_with(",\"note\":null}"), "{line}");
}

#[test]
fn a_database_holds_nulls_and_blobs_in_their_shares() {
    let dir = std::env::temp_dir().join(format!("iqleb-shares-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("shares.sqlite");
    sqlite::sqlite(&path, 1_000, SEED).unwrap();
    let connection = Connection::open(&path).unwrap();
    let [amount, note, payload, shortest, longest]: [i64; 5] = connection
        .query_row(
            "SELECT sum(amount IS NULL), sum(note IS NULL), sum(payload IS NULL), \
             min(length(payload)), max(length(payload)) FROM orders",
            [],
            |row| {
                Ok([
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ])
            },
        )
        .unwrap();
    let shared: i64 = connection
        .query_row(
            "SELECT count(*) FROM orders JOIN events USING (id, label, created)",
            [],
            |row| row.get(0),
        )
        .unwrap();
    connection.close().unwrap();
    fs::remove_dir_all(&dir).unwrap();
    assert!((25..=75).contains(&amount), "{amount} NULL amounts");
    assert!((70..=130).contains(&note), "{note} NULL notes");
    assert!((150..=250).contains(&payload), "{payload} NULL payloads");
    assert_eq!((shortest, longest), (8, 31));
    assert!(shared < 10, "{shared} equal rows in two tables");
}

fn cells_match(name: &str, write: impl FnOnce(&Path)) {
    let dir = std::env::temp_dir().join(format!("iqleb-cells-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let (source, target) = (dir.join(name), dir.join("out.csv"));
    write(&source);
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        ..ConvertOptions::default()
    };
    convert(&source, &target, &options, |_| {}).unwrap();
    let text = fs::read_to_string(&target).unwrap().replace("\r\n", "\n");
    fs::remove_dir_all(&dir).unwrap();
    let mut expected = csv_header();
    Rows::new(SEED)
        .take(ROWS as usize)
        .for_each(|row| row.write_csv(&mut expected));
    assert_eq!(text.lines().count(), expected.lines().count(), "{name}");
    for (got, want) in text.lines().zip(expected.lines()) {
        let got: Vec<&str> = got.splitn(12, ',').collect();
        let want: Vec<&str> = want.splitn(12, ',').collect();
        assert_eq!(got.len(), want.len(), "{name}: {got:?}");
        for (column, (got, want)) in got.into_iter().zip(want).enumerate() {
            let same = match (got.parse::<f64>(), want.parse::<f64>()) {
                (Ok(got), Ok(want)) => got == want,
                _ if column == 5 => got.eq_ignore_ascii_case(want),
                _ if column == 7 => got.replace(' ', "T") == want,
                _ => got == want,
            };
            assert!(same, "{name} column {column}: {got} instead of {want}");
        }
    }
}

#[test]
fn a_workbook_holds_the_generated_cells() {
    cells_match("cells.xlsx", |path| sheet::xlsx(path, ROWS, SEED).unwrap());
}

#[test]
fn columnar_files_hold_the_generated_cells() {
    cells_match("snappy.parquet", |path| {
        columnar::parquet(path, ROWS, SEED, Codec::Snappy).unwrap();
    });
    cells_match("cells.arrow", |path| {
        columnar::arrow_ipc(path, ROWS, SEED).unwrap();
    });
}

#[test]
fn json_files_hold_the_generated_cells() {
    cells_match("cells.json", |path| {
        text::json_array(path, ROWS, SEED).unwrap();
    });
    cells_match("cells.jsonl", |path| text::jsonl(path, ROWS, SEED).unwrap());
}
