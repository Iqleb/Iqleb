use crate::common::{iqleb, run_on, run_on_two, stderr_of, write_file};

fn cut_gzip(name: &str, source: &str, content: &str, dir: &std::path::Path) -> std::path::PathBuf {
    let plain = write_file(dir, source, content);
    let packed = dir.join(name);
    let status = iqleb()
        .args(["convert", "--overwrite", "-o"])
        .arg(&packed)
        .arg(&plain)
        .status()
        .unwrap();
    assert!(status.success());
    let bytes = std::fs::read(&packed).unwrap();
    std::fs::write(&packed, &bytes[..bytes.len() * 2 / 3]).unwrap();
    packed
}

fn rows(line: impl Fn(usize, usize) -> String) -> String {
    (0..5000_usize)
        .map(|i| line(i, i.wrapping_mul(2654435761) % 1_000_000_007))
        .collect()
}

fn jsonl_rows() -> String {
    rows(|x, y| format!("{{\"a\":\"x{x}\",\"b\":\"y{y}\"}}\n"))
}

#[test]
fn json_convert_reports_damaged_data_for_a_truncated_stream_of_any_format() {
    let dir = tempfile::tempdir().unwrap();
    let csv = format!("a,b\n{}", rows(|x, y| format!("x{x},y{y}\n")));
    let jsonl = jsonl_rows();
    let out = dir.path().join("o.parquet");
    for (name, source, content) in [
        ("cut.csv.gz", "src.jsonl", jsonl),
        ("cut.jsonl.gz", "src.csv", csv),
    ] {
        let input = cut_gzip(name, source, &content, dir.path());
        let output = run_on_two(
            &["convert", "--to", "parquet", "--overwrite", "--json", "-o"],
            &out,
            &input,
        );
        assert!(!output.status.success(), "{name}");
        let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let result = &json["results"][0];
        assert_eq!(result["errorKind"], "invalid-data", "{name}: {json}");
        assert!(
            result["error"].as_str().unwrap().ends_with(
                "the compressed data is damaged or cut short; download or copy the file again"
            ),
            "{name}: {json}"
        );
        assert!(!result["error"].as_str().unwrap().contains("Csv error"));
    }
}

#[test]
fn inspect_reports_a_truncated_csv_stream_without_the_csv_prefix() {
    let dir = tempfile::tempdir().unwrap();
    let jsonl = jsonl_rows();
    let input = cut_gzip("cut.csv.gz", "src.jsonl", &jsonl, dir.path());
    let output = run_on(&["inspect"], &input);
    assert!(!output.status.success());
    let message = stderr_of(&output);
    assert!(
        message.contains("isn't valid — expected gzip data"),
        "{message}"
    );
    assert!(message.contains("damaged or cut short"), "{message}");
    assert!(!message.contains("incomplete deflate stream"), "{message}");
    assert!(!message.contains("Csv error"), "{message}");
}
