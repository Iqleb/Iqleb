use crate::common::options::options_for;
use crate::common::unqueued::convert;
use crate::common::xz_fixture;
use iqleb_core::{IqlebError, OutputFormat};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const FLOOR: usize = 64 * 1024 * 1024;
const PAD: usize = 16 * 1024;
const CLOSE: usize = 5_000;
const HEADER: &str = "id,name\n";

fn encode(extension: &str, parts: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for content in parts {
        match extension {
            "gz" => {
                let mut encoder =
                    flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
                encoder.write_all(content).unwrap();
                out.extend(encoder.finish().unwrap());
            }
            "bz2" => {
                let mut encoder =
                    bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::default());
                encoder.write_all(content).unwrap();
                out.extend(encoder.finish().unwrap());
            }
            "xz" => {
                out.extend(xz_fixture::xz(content));
            }
            _ => out.extend(zstd::stream::encode_all(*content, 0).unwrap()),
        }
    }
    out
}

fn write(dir: &Path, name: &str, extension: &str, parts: &[&[u8]]) -> PathBuf {
    let path = dir.join(format!("{name}.csv.{extension}"));
    std::fs::write(&path, encode(extension, parts)).unwrap();
    path
}

fn csv_of(len: usize) -> Vec<u8> {
    let mut content = HEADER.as_bytes().to_vec();
    let row = format!("1,{}\n", "A".repeat(PAD));
    while content.len() + row.len() <= len {
        content.extend_from_slice(row.as_bytes());
    }
    let rest = len - content.len();
    if rest > 0 {
        content.extend_from_slice(format!("1,{}\n", "A".repeat(rest - 3)).as_bytes());
    }
    assert_eq!(content.len(), len);
    content
}

fn tiny_rows_of(len: usize) -> Vec<u8> {
    let row = format!("1,{}\n", "A".repeat(4000)).into_bytes();
    let mut content = HEADER.as_bytes().to_vec();
    while content.len() < len {
        content.extend_from_slice(&row);
    }
    content.truncate(len);
    content
}

struct Outcome {
    result: Result<(), IqlebError>,
    events: u64,
    rows: u64,
    output: PathBuf,
}

fn run(input: &Path) -> Outcome {
    let output = input.with_extension("parquet");
    let events = AtomicU64::new(0);
    let rows = AtomicU64::new(0);
    let options = options_for(OutputFormat::Parquet);
    let result = convert(input, &output, &options, |progress| {
        events.fetch_add(1, Ordering::Relaxed);
        rows.fetch_max(progress.rows, Ordering::Relaxed);
    })
    .map(|_| ());
    Outcome {
        result,
        events: events.into_inner(),
        rows: rows.into_inner(),
        output,
    }
}

fn assert_refused_before_parsing(outcome: &Outcome, name: &str) {
    let error = outcome.result.as_ref().expect_err("the cap must refuse");
    assert_eq!(error.kind(), "decompression-bomb");
    let message = error.to_string();
    assert!(message.contains(name), "{message}");
    assert!(
        message.contains("above the 64.0 MiB safety limit"),
        "{message}"
    );
    assert_eq!(outcome.events, 0);
    assert_eq!(outcome.rows, 0);
    assert!(!outcome.output.exists());
}

fn boundary(extension: &str) {
    let dir = tempfile::tempdir().unwrap();
    let at = write(dir.path(), "at", extension, &[&csv_of(FLOOR)]);
    let outcome = run(&at);
    outcome
        .result
        .expect("a decoded size equal to the cap converts");
    assert!(outcome.rows > 0);
    let over = write(dir.path(), "over", extension, &[&csv_of(FLOOR + 1)]);
    assert_refused_before_parsing(&run(&over), &format!("over.csv.{extension}"));
}

#[test]
fn gzip_converts_at_the_cap_and_is_refused_one_byte_over() {
    boundary("gz");
}

#[test]
fn bzip2_converts_at_the_cap_and_is_refused_one_byte_over() {
    boundary("bz2");
}

#[test]
fn xz_converts_at_the_cap_and_is_refused_one_byte_over() {
    boundary("xz");
}

#[test]
fn zstd_converts_at_the_cap_and_is_refused_one_byte_over() {
    boundary("zst");
}

fn split_parts(extension: &str, name: &str, dir: &Path, whole: &[u8]) -> PathBuf {
    let (head, tail) = whole.split_at(whole.len() / 3);
    write(dir, name, extension, &[head, tail])
}

#[test]
fn members_and_frames_that_add_up_past_the_cap_are_refused_before_parsing() {
    let dir = tempfile::tempdir().unwrap();
    let whole = csv_of(FLOOR + 1);
    for extension in ["gz", "bz2", "xz", "zst"] {
        let input = split_parts(extension, "parts", dir.path(), &whole);
        assert_refused_before_parsing(&run(&input), &format!("parts.csv.{extension}"));
    }
}

#[test]
fn members_and_frames_that_add_up_to_the_cap_convert() {
    let dir = tempfile::tempdir().unwrap();
    let whole = csv_of(FLOOR);
    for extension in ["gz", "bz2", "xz", "zst"] {
        let input = split_parts(extension, "parts", dir.path(), &whole);
        run(&input)
            .result
            .unwrap_or_else(|error| panic!("{extension}: {error}"));
    }
}

fn rows(count: usize, wide: usize, separator: char) -> String {
    let mut text = format!("id{separator}name{separator}score\n");
    for index in 0..count {
        let name = "x".repeat(wide + index % 7);
        text.push_str(&format!(
            "{index}{separator}{name}{separator}{}.5\n",
            index % 97
        ));
    }
    text
}

fn jsonl(count: usize, wide: usize) -> String {
    (0..count)
        .map(|index| {
            format!(
                "{{\"id\":{index},\"name\":\"{}\"}}\n",
                "y".repeat(wide + index % 5)
            )
        })
        .collect()
}

fn json(count: usize, wide: usize) -> String {
    let body: Vec<String> = (0..count)
        .map(|index| {
            format!(
                "{{\"id\":{index},\"name\":\"{}\"}}",
                "z".repeat(wide + index % 5)
            )
        })
        .collect();
    format!("[{}]", body.join(","))
}

#[test]
fn valid_compressed_files_convert_byte_identically_to_their_plain_twins() {
    let dir = tempfile::tempdir().unwrap();
    let mut files = 0;
    for (kind, ratio_width) in [(0, 1), (1, 10), (2, 100), (3, 400)] {
        for (name, plain_ext, text) in [
            ("csv", "csv", rows(300, ratio_width, ',')),
            ("tsv", "tsv", rows(300, ratio_width, '\t')),
            ("jsonl", "jsonl", jsonl(300, ratio_width)),
            ("json", "json", json(300, ratio_width)),
        ] {
            let plain = dir.path().join(format!("{name}{kind}.{plain_ext}"));
            std::fs::write(&plain, &text).unwrap();
            let expected = run(&plain);
            expected.result.expect("plain twin converts");
            let expected_bytes = std::fs::read(&expected.output).unwrap();
            for extension in ["gz", "bz2", "xz", "zst"] {
                let compressed = dir
                    .path()
                    .join(format!("{name}{kind}.{plain_ext}.{extension}"));
                std::fs::write(&compressed, encode(extension, &[text.as_bytes()])).unwrap();
                let outcome = run(&compressed);
                outcome
                    .result
                    .unwrap_or_else(|error| panic!("{}: {error}", compressed.display()));
                assert_eq!(
                    std::fs::read(&outcome.output).unwrap(),
                    expected_bytes,
                    "{}",
                    compressed.display()
                );
                files += 1;
            }
        }
    }
    assert!(files >= 40, "{files}");
}

#[test]
fn a_compressed_wrapper_over_parquet_is_refused_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("table.parquet.gz");
    std::fs::write(&input, encode("gz", &[b"PAR1"])).unwrap();
    let error = run(&input).result.expect_err("no wrapper over parquet");
    assert_eq!(error.kind(), "unsupported-compressed-input");
}

#[test]
fn a_file_named_with_the_words_of_the_refusal_still_converts() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir
        .path()
        .join("expands to over 64.0 MiB when decompressed.csv.gz");
    std::fs::write(&input, encode("gz", &[rows(10, 3, ',').as_bytes()])).unwrap();
    run(&input).result.expect("the name is not evidence");
}

#[test]
fn trailing_bytes_and_cut_streams_keep_their_own_sentences() {
    let dir = tempfile::tempdir().unwrap();
    let text = rows(2000, 20, ',');
    let mut with_tail = encode("gz", &[text.as_bytes()]);
    with_tail.extend_from_slice(b"trailing text");
    let tailed = dir.path().join("tailed.csv.gz");
    std::fs::write(&tailed, with_tail).unwrap();
    let error = run(&tailed).result.expect_err("trailing bytes");
    assert_ne!(error.kind(), "decompression-bomb");

    let mut cut = encode("gz", &[text.as_bytes()]);
    cut.truncate(cut.len() / 2);
    let cut_path = dir.path().join("cut.csv.gz");
    std::fs::write(&cut_path, cut).unwrap();
    let error = run(&cut_path).result.expect_err("cut stream");
    assert_ne!(error.kind(), "decompression-bomb");
}

#[test]
fn a_directory_named_like_a_compressed_file_keeps_the_io_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("folder.csv.gz");
    std::fs::create_dir(&input).unwrap();
    let error = run(&input).result.expect_err("a directory is not a file");
    assert_ne!(error.kind(), "decompression-bomb");
}

fn noisy_prefix() -> Vec<u8> {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut content = HEADER.as_bytes().to_vec();
    for _ in 0..150 {
        content.extend_from_slice(b"1,");
        for _ in 0..250 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            content.extend_from_slice(format!("{state:016x}").as_bytes());
        }
        content.push(b'\n');
    }
    content
}

fn with_filler(prefix: &[u8], total: usize) -> Vec<u8> {
    let row = format!("1,{}\n", "A".repeat(4000)).into_bytes();
    let mut content = prefix.to_vec();
    while content.len() < total {
        content.extend_from_slice(&row);
    }
    content.truncate(total);
    content
}

fn crossing((x0, y0): (usize, usize), (x1, y1): (usize, usize)) -> usize {
    let slope = (y1 as f64 - y0 as f64) / (x1 as f64 - x0 as f64);
    let step = (y1 as f64 - x1 as f64) / (1.0 - slope);
    (x1 as f64 + step) as usize / 500 * 500
}

fn ratio_boundary(extension: &str) {
    let dir = tempfile::tempdir().unwrap();
    let prefix = noisy_prefix();
    let compressed = |total: usize| encode(extension, &[&with_filler(&prefix, total)]);
    let mut total = FLOOR + 1;
    let mut previous = None;
    let mut found = None;
    for _ in 0..40 {
        let at = compressed(total);
        let cap = 500 * at.len();
        if total == cap {
            let over = compressed(total + 1);
            if 500 * over.len() < total + 1 {
                found = Some((total, at, over));
                break;
            }
        }
        let next = match previous {
            Some(earlier) if cap.abs_diff(total) > CLOSE => crossing(earlier, (total, cap)),
            _ => cap,
        };
        previous = Some((total, cap));
        total = next;
    }
    let (total, at, over) = found.unwrap_or_else(|| panic!("{extension}: no fixed point"));
    assert!(total > FLOOR);
    let input = dir.path().join(format!("at.csv.{extension}"));
    std::fs::write(&input, at).unwrap();
    run(&input)
        .result
        .expect("a decoded size equal to 500 times the file converts");
    let input = dir.path().join(format!("over.csv.{extension}"));
    std::fs::write(&input, over).unwrap();
    let error = run(&input)
        .result
        .expect_err("one byte over the ratio refuses");
    assert_eq!(error.kind(), "decompression-bomb");
}

#[test]
fn gzip_ratio_ceiling_above_the_floor_is_exact() {
    ratio_boundary("gz");
}

#[test]
fn xz_ratio_ceiling_above_the_floor_is_exact() {
    ratio_boundary("xz");
}

#[test]
fn zstd_ratio_ceiling_above_the_floor_is_exact() {
    ratio_boundary("zst");
}

fn json_lines_of(len: usize, array: bool) -> Vec<u8> {
    let record = format!("{{\"id\":1,\"name\":\"{}\"}}", "A".repeat(PAD));
    let separator = if array { "," } else { "\n" };
    let mut content = Vec::with_capacity(len + record.len());
    if array {
        content.push(b'[');
    }
    while content.len() < len {
        content.extend_from_slice(record.as_bytes());
        content.extend_from_slice(separator.as_bytes());
    }
    content.truncate(len);
    content
}

#[test]
fn every_text_format_is_refused_before_any_row_is_parsed() {
    let dir = tempfile::tempdir().unwrap();
    let delimited = csv_of(FLOOR + 1);
    let cases: [(&str, &[u8]); 6] = [
        ("csv", &delimited),
        ("tsv", &delimited),
        ("psv", &delimited),
        ("txt", &delimited),
        ("json", &json_lines_of(FLOOR + 1, true)),
        ("jsonl", &json_lines_of(FLOOR + 1, false)),
    ];
    for (format, content) in cases {
        let input = dir.path().join(format!("bomb.{format}.zst"));
        std::fs::write(&input, encode("zst", &[content])).unwrap();
        assert_refused_before_parsing(&run(&input), &format!("bomb.{format}.zst"));
    }
}

#[test]
fn a_file_invalid_in_its_first_rows_and_past_the_cap_gets_the_expansion_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let rest = tiny_rows_of(FLOOR + 1);
    let mut ragged = b"id,name\n1,a,b,c\n".to_vec();
    ragged.extend_from_slice(&rest[HEADER.len()..]);
    let mut bad_line = b"{not json}\n".to_vec();
    bad_line.extend_from_slice(&json_lines_of(FLOOR + 1, false));
    for (format, content) in [("csv", ragged), ("jsonl", bad_line)] {
        let input = dir.path().join(format!("invalid.{format}.zst"));
        std::fs::write(&input, encode("zst", &[&content])).unwrap();
        let error = run(&input).result.expect_err("past the cap");
        assert_eq!(error.kind(), "decompression-bomb", "{format}");
    }
}

#[test]
fn a_file_invalid_in_its_first_rows_and_under_the_cap_keeps_the_parse_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("invalid.csv.zst");
    std::fs::write(
        &input,
        encode("zst", &[b"id,name\n1,a,b,c\n2,x\n".as_slice()]),
    )
    .unwrap();
    let error = run(&input).result.expect_err("ragged");
    assert_ne!(error.kind(), "decompression-bomb");
}
