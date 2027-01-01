use crate::common::{
    core_fixture, inspect_json, iqleb, run_on_two, run_with_stdin, stderr_of, stdout_of, utf16le,
    write_file,
};
use std::path::{Path, PathBuf};

const HUNGARIAN: &[u8] = b"id,n\xE9v,v\xE1ros\n1,Kov\xE1cs Ildik\xF3,Gy\xF5r\n2,Sz\xFBcs Ern\xF5,H\xF3dmez\xF5v\xE1s\xE1rhely\n";
const CZECH: &[u8] = b"id,jm\xE9no,m\xECsto\n1,Ji\xF8\xED Dvo\xF8\xE1k,Plze\xF2\n2,R\xF9\x9Eena Nov\xE1kov\xE1,\xC8esk\xE9 Bud\xECjovice\n";

fn fixture(name: &str) -> PathBuf {
    core_fixture("code-pages").join(name)
}

fn jsonl(input: &Path, args: &[&str]) -> std::process::Output {
    iqleb()
        .args(["convert", "--to", "jsonl", "-o", "-"])
        .args(args)
        .arg(input)
        .output()
        .expect("run convert")
}

#[test]
fn a_windows_1252_file_converts_like_the_declared_encoding_with_a_note() {
    let input = fixture("windows-1252.csv");
    let detected = jsonl(&input, &[]);
    let declared = jsonl(&input, &["--input-encoding", "windows-1252"]);
    assert!(detected.status.success(), "{}", stderr_of(&detected));
    assert_eq!(stdout_of(&detected), stdout_of(&declared));
    assert!(stdout_of(&detected).contains("\"name\":\"José Müller\",\"city\":\"Zürich\""));
    let stderr = stderr_of(&detected);
    assert!(
        stderr.contains("note: '")
            && stderr.contains("is read as Windows-1252")
            && stderr.contains("reads as Western European letters"),
        "{stderr}"
    );
    assert!(stderr.contains("--input-encoding"), "{stderr}");
    assert!(
        !stderr_of(&declared).contains("note:"),
        "{}",
        stderr_of(&declared)
    );
}

#[test]
fn a_windows_1256_file_converts_to_a_workbook_that_reads_back_in_arabic() {
    let dir = tempfile::tempdir().unwrap();
    let input = fixture("windows-1256.csv");
    let xlsx = dir.path().join("arabic.xlsx");
    let output = run_on_two(&["convert", "-o"], &xlsx, &input);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(
        stderr_of(&output).contains("is read as Windows-1256"),
        "{}",
        stderr_of(&output)
    );
    let back = jsonl(&xlsx, &[]);
    assert!(back.status.success(), "{}", stderr_of(&back));
    let text = stdout_of(&back);
    assert!(
        text.contains("\"الاسم\":\"محمد العلي\",\"المدينة\":\"القاهرة\""),
        "{text}"
    );
    assert!(!text.contains('\u{FFFD}'), "{text}");
}

#[test]
fn a_windows_1251_file_is_refused_with_the_encodings_to_pass() {
    let output = jsonl(&fixture("windows-1251.csv"), &[]);
    assert!(!output.status.success());
    assert!(stdout_of(&output).is_empty());
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains("set the input encoding to windows-1256")
            && stderr.contains("--input-encoding"),
        "{stderr}"
    );
    assert!(!stderr.contains("note:"), "{stderr}");
}

#[test]
fn inspect_json_reports_the_encoding_in_use() {
    let dir = tempfile::tempdir().unwrap();
    let utf8 = write_file(dir.path(), "utf8.csv", "id,name\n1,José\n");
    let utf16 = write_file(dir.path(), "utf16.csv", utf16le("id\n1\n"));
    let jsonl = write_file(dir.path(), "rows.jsonl", "{\"id\":1}\n");
    for (input, encoding) in [
        (
            fixture("windows-1252.csv"),
            serde_json::json!("windows-1252"),
        ),
        (
            fixture("windows-1256.csv"),
            serde_json::json!("windows-1256"),
        ),
        (utf8, serde_json::json!("utf-8")),
        (utf16, serde_json::json!("utf-16le")),
        (
            fixture("utf-16le-bom.csv.gz"),
            serde_json::json!("utf-16le"),
        ),
        (jsonl, serde_json::Value::Null),
    ] {
        assert_eq!(
            inspect_json(&input)["encoding"],
            encoding,
            "{}",
            input.display()
        );
    }
}

#[test]
fn convert_json_lists_the_encoding_note_first() {
    let output = run_on_two(
        &["convert", "--json", "--to", "jsonl", "-o"],
        tempfile::tempdir().unwrap().path().join("out.jsonl"),
        fixture("windows-1256.csv"),
    );
    assert!(output.status.success(), "{}", stderr_of(&output));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let note = report["results"][0]["notes"][0]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(note.contains("is read as Windows-1256"), "{report}");
}

#[test]
fn a_utf8_file_with_arabic_and_accents_has_no_encoding_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "utf8.csv", "id,name\n1,José\n2,محمد العلي\n");
    let output = jsonl(&input, &[]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        stdout_of(&output),
        "{\"id\":1,\"name\":\"José\"}\n{\"id\":2,\"name\":\"محمد العلي\"}\n"
    );
    assert!(
        !stderr_of(&output).contains("note:"),
        "{}",
        stderr_of(&output)
    );
}

#[test]
fn standard_input_is_not_detected_and_keeps_the_refusal() {
    let bytes = std::fs::read(fixture("windows-1252.csv")).unwrap();
    let output = run_with_stdin(
        &["convert", "--from", "csv", "--to", "jsonl", "-o", "-", "-"],
        &bytes,
    );
    assert!(!output.status.success());
    assert!(stdout_of(&output).is_empty());
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains("set the input encoding to windows-1252")
            && stderr.contains("--input-encoding on the command line"),
        "{stderr}"
    );
    assert!(!stderr.contains("note:"), "{stderr}");
}

#[test]
fn a_windows_1256_tsv_and_txt_are_read_with_their_delimiter() {
    let dir = tempfile::tempdir().unwrap();
    let arabic = b"\xC7\xE1\xC7\xD3\xE3\t\xC7\xE1\xE3\xCF\xED\xE4\xC9\r\n\xE3\xCD\xE3\xCF\t\xC7\xE1\xDE\xC7\xE5\xD1\xC9\r\n";
    for name in ["arabic.tsv", "arabic.txt"] {
        let input = write_file(dir.path(), name, arabic);
        let output = jsonl(&input, &[]);
        assert!(output.status.success(), "{name}: {}", stderr_of(&output));
        assert_eq!(
            stdout_of(&output),
            "{\"الاسم\":\"محمد\",\"المدينة\":\"القاهرة\"}\n",
            "{name}"
        );
    }
}

#[test]
fn a_compressed_windows_1252_file_is_not_detected_and_keeps_the_refusal() {
    let output = jsonl(&fixture("windows-1252.csv.gz"), &[]);
    assert!(!output.status.success());
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains("set the input encoding to windows-1252")
            && stderr.contains("--input-encoding on the command line"),
        "{stderr}"
    );
    assert!(!stderr.contains("note:"), "{stderr}");
    let declared = jsonl(
        &fixture("windows-1252.csv.gz"),
        &["--input-encoding", "windows-1252"],
    );
    assert!(declared.status.success(), "{}", stderr_of(&declared));
    assert!(stdout_of(&declared).contains("José Müller"));
}

#[test]
fn a_windows_1252_file_past_the_parallel_threshold_converts_like_the_declared_encoding() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = b"id,name,city\n".to_vec();
    let mut id = 0u64;
    while bytes.len() < 9 * 1024 * 1024 {
        id += 1;
        bytes.extend_from_slice(format!("{id},Jos").as_bytes());
        bytes.extend_from_slice(b"\xE9 M\xFCller,Z\xFCrich\n");
    }
    let input = write_file(dir.path(), "big.csv", &bytes);
    let detected = jsonl(&input, &[]);
    let declared = jsonl(&input, &["--input-encoding", "windows-1252"]);
    assert!(detected.status.success(), "{}", stderr_of(&detected));
    assert_eq!(detected.stdout, declared.stdout);
    assert!(stdout_of(&detected).contains("\"name\":\"José Müller\",\"city\":\"Zürich\""));
}

#[test]
fn a_windows_1256_file_with_a_sep_line_gets_only_the_encoding_note() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "sep.csv",
        b"sep=;\r\n\xC7\xE1\xC7\xD3\xE3;\xC7\xE1\xE3\xCF\xED\xE4\xC9\r\n\xE3\xCD\xE3\xCF;\xC7\xE1\xDE\xC7\xE5\xD1\xC9\r\n",
    );
    let output = jsonl(&input, &[]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert_eq!(
        stdout_of(&output),
        "{\"الاسم\":\"محمد\",\"المدينة\":\"القاهرة\"}\n"
    );
    let stderr = stderr_of(&output);
    assert!(stderr.contains("is read as Windows-1256"), "{stderr}");
    assert!(stderr.contains("reads as Arabic"), "{stderr}");
    assert!(!stderr.contains("as its delimiter"), "{stderr}");
}

#[test]
fn central_european_files_name_windows_1250_and_convert_correctly_with_it() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes, misread, expected) in [
        ("hu.csv", HUNGARIAN, "Gyõr", ["Győr", "Szűcs Ernő"]),
        (
            "cs.csv",
            CZECH,
            "Dvoøák",
            ["Jiří Dvořák", "České Budějovice"],
        ),
    ] {
        let input = write_file(dir.path(), name, bytes);
        let detected = jsonl(&input, &[]);
        assert!(detected.status.success(), "{}", stderr_of(&detected));
        assert!(stdout_of(&detected).contains(misread), "{name}");
        let stderr = stderr_of(&detected);
        assert!(
            stderr.contains("its letters also fit Windows-1250")
                && stderr.contains("pass --input-encoding windows-1250,"),
            "{stderr}"
        );
        let chosen = jsonl(&input, &["--input-encoding", "windows-1250"]);
        assert!(chosen.status.success(), "{}", stderr_of(&chosen));
        for text in expected {
            assert!(stdout_of(&chosen).contains(text), "{name}: {text}");
        }
        assert!(!stderr_of(&chosen).contains("note:"), "{name}");
    }
}

#[test]
fn a_file_both_code_pages_read_alike_names_no_other_code_page() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "de.csv", b"name,city\nM\xFCller,K\xF6ln\n");
    let stderr = stderr_of(&jsonl(&input, &[]));
    assert!(stderr.contains("is read as Windows-1252"), "{stderr}");
    assert!(!stderr.contains("Windows-1250"), "{stderr}");
}

#[test]
fn a_shift_jis_katakana_file_is_refused_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "kana.csv", b"name,n\n\x83h\x83C\x83c,1\n");
    let out = dir.path().join("kana.jsonl");
    let output = run_on_two(&["convert", "-o"], &out, &input);
    let stderr = stderr_of(&output);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("--input-encoding"), "{stderr}");
    assert!(!out.exists());
}
