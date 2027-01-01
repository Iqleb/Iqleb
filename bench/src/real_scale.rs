mod columnar;
mod compress;
mod rows;
mod sheet;
mod sqlite;
#[cfg(test)]
mod tests;
mod text;
mod validate;

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

use columnar::Codec;
use compress::Stream;
pub use validate::{validate, Expected};

pub const SEED: u64 = 1_337_000_001;
pub const GENERATOR_VERSION: &str = "m6-v1";
const TINY_ROWS: u64 = 90;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Smoke,
    Standard,
    Large,
}

struct Sizes {
    csv: u64,
    jsonl: u64,
    json: u64,
    xlsx: u64,
    sqlite_table: u64,
    parquet: u64,
    arrow: u64,
}

impl Tier {
    pub fn parse(name: &str) -> Option<Self> {
        [Self::Smoke, Self::Standard, Self::Large]
            .into_iter()
            .find(|tier| tier.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Smoke => "smoke",
            Self::Standard => "standard",
            Self::Large => "large",
        }
    }

    fn sizes(self) -> Sizes {
        match self {
            Self::Smoke => Sizes {
                csv: 5_000,
                jsonl: 5_000,
                json: 2_000,
                xlsx: 1_000,
                sqlite_table: 1_000,
                parquet: 5_000,
                arrow: 5_000,
            },
            Self::Standard => Sizes {
                csv: 9_500_000,
                jsonl: 4_350_000,
                json: 200_000,
                xlsx: 100_000,
                sqlite_table: 200_000,
                parquet: 13_500_000,
                arrow: 2_000_000,
            },
            Self::Large => Sizes {
                csv: 21_000_000,
                jsonl: 9_600_000,
                json: 500_000,
                xlsx: 1_000_000,
                sqlite_table: 400_000,
                parquet: 56_000_000,
                arrow: 5_000_000,
            },
        }
    }
}

#[derive(Clone, Copy)]
enum Make {
    Csv,
    Jsonl,
    Json,
    Compressed(&'static str, Stream),
    Xlsx,
    Sqlite,
    Parquet(Codec),
    Arrow,
}

#[derive(Clone, Copy)]
pub struct Fixture {
    pub id: &'static str,
    pub format: &'static str,
    pub relative_path: &'static str,
    pub rows: u64,
    make: Make,
}

impl Fixture {
    pub fn tables(&self) -> Option<u64> {
        matches!(self.make, Make::Sqlite).then_some(sqlite::TABLES.len() as u64)
    }
}

pub fn fixtures(tier: Tier) -> Vec<Fixture> {
    let sizes = tier.sizes();
    let fixture = |id, format, relative_path, rows, make| Fixture {
        id,
        format,
        relative_path,
        rows,
        make,
    };
    vec![
        fixture(
            "csv_mixed",
            "csv",
            "tabular/mixed.csv",
            sizes.csv,
            Make::Csv,
        ),
        fixture(
            "csv_mixed_gz",
            "csv.gz",
            "tabular/mixed.csv.gz",
            sizes.csv,
            Make::Compressed("tabular/mixed.csv", Stream::Gzip),
        ),
        fixture(
            "jsonl_mixed",
            "jsonl",
            "tabular/mixed.jsonl",
            sizes.jsonl,
            Make::Jsonl,
        ),
        fixture(
            "jsonl_mixed_zst",
            "jsonl.zst",
            "tabular/mixed.jsonl.zst",
            sizes.jsonl,
            Make::Compressed("tabular/mixed.jsonl", Stream::Zstd),
        ),
        fixture(
            "json_array",
            "json",
            "tabular/mixed.json",
            sizes.json,
            Make::Json,
        ),
        fixture(
            "xlsx_shared_strings",
            "xlsx",
            "tabular/workbook.xlsx",
            sizes.xlsx,
            Make::Xlsx,
        ),
        fixture(
            "sqlite_multitable",
            "sqlite",
            "tabular/multi.sqlite",
            sizes.sqlite_table * sqlite::TABLES.len() as u64,
            Make::Sqlite,
        ),
        fixture(
            "parquet_snappy",
            "parquet",
            "tabular/data_snappy.parquet",
            sizes.parquet,
            Make::Parquet(Codec::Snappy),
        ),
        fixture(
            "parquet_zstd",
            "parquet",
            "tabular/data_zstd.parquet",
            sizes.parquet,
            Make::Parquet(Codec::Zstd),
        ),
        fixture(
            "arrow_ipc",
            "arrow",
            "tabular/data.arrow",
            sizes.arrow,
            Make::Arrow,
        ),
        fixture(
            "small_csv_cold",
            "csv",
            "cold_start/tiny.csv",
            TINY_ROWS,
            Make::Csv,
        ),
        fixture(
            "small_parquet_cold",
            "parquet",
            "cold_start/tiny.parquet",
            TINY_ROWS,
            Make::Parquet(Codec::Snappy),
        ),
        fixture(
            "small_xlsx_cold",
            "xlsx",
            "cold_start/tiny.xlsx",
            TINY_ROWS,
            Make::Xlsx,
        ),
    ]
}

pub fn fixture_seed(id: &str) -> u64 {
    let hash = id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    crate::support::Rng::new(SEED ^ hash).next()
}

fn make(fixture: &Fixture, dir: &Path, target: &Path) -> io::Result<Option<String>> {
    let (rows, seed) = (fixture.rows, fixture_seed(fixture.id));
    match fixture.make {
        Make::Csv => text::csv(target, rows, seed)?,
        Make::Jsonl => text::jsonl(target, rows, seed)?,
        Make::Json => text::json_array(target, rows, seed)?,
        Make::Compressed(source, stream) => {
            return compress::compress(&dir.join(source), target, stream).map(Some)
        }
        Make::Xlsx => sheet::xlsx(target, rows, seed)?,
        Make::Sqlite => sqlite::sqlite(target, rows / sqlite::TABLES.len() as u64, seed)?,
        Make::Parquet(codec) => columnar::parquet(target, rows, seed, codec)?,
        Make::Arrow => columnar::arrow_ipc(target, rows, seed)?,
    }
    Ok(None)
}

pub fn generate(tier: Tier, dir: &Path, force: bool) -> io::Result<Vec<Fixture>> {
    let fixtures = fixtures(tier);
    if !force {
        if let Some(found) = fixtures
            .iter()
            .map(|fixture| dir.join(fixture.relative_path))
            .find(|path| path.exists())
        {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!(
                    "{} already exists; pass --force to regenerate",
                    found.display()
                ),
            ));
        }
    }
    for fixture in &fixtures {
        let path = dir.join(fixture.relative_path);
        let parent = path.parent().unwrap_or(dir);
        fs::create_dir_all(parent)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let staging = parent.join(format!(".staging-{name}"));
        if staging.exists() {
            fs::remove_file(&staging)?;
        }
        let producer = make(fixture, dir, &staging)?;
        fs::rename(&staging, &path)?;
        match producer {
            Some(producer) => eprintln!("{}: {} ({producer})", fixture.id, path.display()),
            None => eprintln!("{}: {}", fixture.id, path.display()),
        }
    }
    Ok(fixtures)
}

fn expected(fixture: &Fixture) -> String {
    let mut out = String::new();
    let rows = fixture.rows;
    let null = "null";
    match fixture.tables() {
        Some(tables) => {
            let per_table = rows / tables;
            let listed: Vec<String> = sqlite::TABLES
                .iter()
                .map(|table| {
                    format!(
                        "{{\"table\":\"{table}\",\"rows\":{per_table},\"columns\":{}}}",
                        sqlite::COLUMNS
                    )
                })
                .collect();
            write!(
                out,
                "{{\"rows\":{rows},\"columns\":{},\"tables\":{tables},\"pages\":{null},\"entries\":{null},\"width\":{null},\"height\":{null},\"schema\":{null},\"table_columns\":[{}],\"files\":{null},\"archive_entries\":{null}}}",
                sqlite::COLUMNS,
                listed.join(",")
            )
        }
        None => {
            let schema: Vec<String> = rows::SCHEMA
                .iter()
                .map(|(name, kind)| format!("{{\"name\":\"{name}\",\"kind\":\"{kind}\"}}"))
                .collect();
            write!(
                out,
                "{{\"rows\":{rows},\"columns\":{},\"tables\":{null},\"pages\":{null},\"entries\":{null},\"width\":{null},\"height\":{null},\"schema\":[{}],\"table_columns\":{null},\"files\":{null},\"archive_entries\":{null}}}",
                rows::SCHEMA.len(),
                schema.join(",")
            )
        }
    }
    .expect("write to a String");
    out
}

pub fn metadata_json(tier: Tier, fixtures: &[Fixture]) -> String {
    let entries: Vec<String> = fixtures
        .iter()
        .map(|fixture| {
            format!(
                "{{\"id\":\"{}\",\"family\":\"tabular\",\"format\":\"{}\",\"relative_path\":\"{}\",\"expected\":{}}}",
                fixture.id,
                fixture.format,
                fixture.relative_path,
                expected(fixture)
            )
        })
        .collect();
    format!(
        "{{\"generator_version\":\"{GENERATOR_VERSION}\",\"tier\":\"{}\",\"seed\":{SEED},\"entries\":[{}]}}\n",
        tier.name(),
        entries.join(",")
    )
}
