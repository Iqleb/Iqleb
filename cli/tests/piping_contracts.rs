use crate::common::{iqleb, listing as names, stderr_of, write_file};
use crate::json_contracts::wav;
use std::io::Write;
use std::path::Path;
use std::process::{Output, Stdio};

const CSV: &str = "id,name\n1,Amina\n2,Omar\n";
const SRT: &str = "1\n00:00:01,000 --> 00:00:02,000\nhi\n";

pub(crate) fn piped(dir: &Path, args: &[&str], stdin: &[u8]) -> Output {
    let mut child = iqleb()
        .current_dir(dir)
        .arg("convert")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn iqleb");
    let mut input = child.stdin.take().expect("piped stdin");
    let bytes = stdin.to_vec();
    let feeder = std::thread::spawn(move || {
        let _ = input.write_all(&bytes);
    });
    let output = child.wait_with_output().expect("run iqleb");
    feeder.join().expect("feed stdin");
    output
}

#[test]
fn empty_stdin_of_every_family_is_refused_without_writing_anything() {
    let dir = tempfile::tempdir().unwrap();
    for (from, output_name) in [
        ("csv", "out.jsonl"),
        ("json", "out.csv"),
        ("parquet", "out.csv"),
        ("png", "out.bmp"),
        ("wav", "out.flac"),
        ("srt", "out.vtt"),
        ("zip", "out.tar"),
        ("stl", "out.obj"),
        ("ttf", "out.woff"),
        ("docx", "out.md"),
        ("pdf", "out.md"),
        ("mp4", "out.mov"),
    ] {
        let output = piped(dir.path(), &["-", "--from", from, "-o", output_name], b"");
        assert_eq!(output.status.code(), Some(1), "{from}");
        assert!(output.stdout.is_empty(), "{from}");
        let stderr = stderr_of(&output);
        assert!(
            stderr.contains("standard input contains no data"),
            "{from}: {stderr}"
        );
        assert!(names(dir.path()).is_empty(), "{from}");
    }
}

#[test]
fn damaged_stdin_of_every_family_names_standard_input_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    for (from, output_name) in [
        ("parquet", "out.csv"),
        ("png", "out.bmp"),
        ("wav", "out.flac"),
        ("srt", "out.vtt"),
        ("zip", "out.tar"),
        ("stl", "out.obj"),
        ("ttf", "out.woff"),
        ("docx", "out.md"),
        ("pdf", "out.md"),
        ("mp4", "out.mov"),
    ] {
        let output = piped(
            dir.path(),
            &["-", "--from", from, "-o", output_name],
            b"junkjunkjunk",
        );
        assert_eq!(output.status.code(), Some(1), "{from}");
        assert!(output.stdout.is_empty(), "{from}");
        let stderr = stderr_of(&output);
        assert!(stderr.contains("standard input"), "{from}: {stderr}");
        assert!(!stderr.contains("iqleb-stdin-"), "{from}: {stderr}");
        assert!(names(dir.path()).is_empty(), "{from}: {stderr}");
    }
}

#[test]
fn binary_and_caption_stdin_writes_the_same_bytes_as_the_file_route() {
    let dir = tempfile::tempdir().unwrap();
    for (from, to, bytes) in [
        ("wav", "flac", wav()),
        ("wav", "aiff", wav()),
        ("srt", "vtt", SRT.as_bytes().to_vec()),
        ("ppm", "png", b"P6\n2 2\n255\nabcdefghijkl".to_vec()),
        (
            "obj",
            "stl",
            b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n".to_vec(),
        ),
    ] {
        let input = format!("in.{from}");
        write_file(dir.path(), &input, &bytes);
        let from_file = format!("file-{from}.{to}");
        let from_pipe = format!("pipe-{from}.{to}");
        let direct = piped(dir.path(), &[&input, "-o", &from_file], b"");
        assert_eq!(direct.status.code(), Some(0), "{}", stderr_of(&direct));
        let streamed = piped(dir.path(), &["-", "--from", from, "-o", &from_pipe], &bytes);
        assert_eq!(streamed.status.code(), Some(0), "{}", stderr_of(&streamed));
        assert_eq!(
            std::fs::read(dir.path().join(&from_file)).unwrap(),
            std::fs::read(dir.path().join(&from_pipe)).unwrap(),
            "{from} to {to}"
        );
    }
}

#[test]
fn stdin_and_file_sources_stream_identical_bytes_to_stdout() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "in.csv", CSV);
    for to in ["tsv", "psv", "json", "jsonl"] {
        let from_file = piped(dir.path(), &["in.csv", "--to", to, "-o", "-"], b"");
        let from_pipe = piped(
            dir.path(),
            &["-", "--from", "csv", "--to", to],
            CSV.as_bytes(),
        );
        assert_eq!(from_file.status.code(), Some(0), "{to}");
        assert_eq!(from_pipe.status.code(), Some(0), "{to}");
        assert!(!from_file.stdout.is_empty(), "{to}");
        assert_eq!(from_file.stdout, from_pipe.stdout, "{to}");
    }
    assert_eq!(names(dir.path()), ["in.csv"]);
}

#[test]
fn from_accepts_any_letter_case_and_the_ndjson_alias() {
    let dir = tempfile::tempdir().unwrap();
    for (from, stdin) in [
        ("CSV", CSV),
        ("Csv", CSV),
        ("ndjson", "{\"id\":1}\n"),
        ("NDJSON", "{\"id\":1}\n"),
    ] {
        let output = piped(
            dir.path(),
            &["-", "--from", from, "--to", "tsv"],
            stdin.as_bytes(),
        );
        assert_eq!(
            output.status.code(),
            Some(0),
            "{from}: {}",
            stderr_of(&output)
        );
        assert!(output.stdout.starts_with(b"id"), "{from}");
    }
}

#[test]
fn a_dotted_from_value_is_a_usage_error() {
    let dir = tempfile::tempdir().unwrap();
    let output = piped(
        dir.path(),
        &["-", "--from", ".csv", "--to", "jsonl"],
        CSV.as_bytes(),
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(stderr_of(&output).contains("isn't a known input format"));
}

#[test]
fn a_delimiter_applies_to_delimited_stdin() {
    let dir = tempfile::tempdir().unwrap();
    let output = piped(
        dir.path(),
        &["-", "--from", "csv", "--delimiter", ";", "--to", "jsonl"],
        b"a;b\n1;2\n",
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr_of(&output));
    assert_eq!(output.stdout, b"{\"a\":1,\"b\":2}\n");
}

#[test]
fn a_cross_family_target_on_stdin_is_refused_without_output() {
    let dir = tempfile::tempdir().unwrap();
    let output = piped(
        dir.path(),
        &["-", "--from", "csv", "--to", "png", "-o", "out.png"],
        CSV.as_bytes(),
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr_of(&output).contains("isn't supported"));
    assert!(names(dir.path()).is_empty());
}
