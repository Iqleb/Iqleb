use crate::common::{iqleb, run_on, run_with_stdin, stderr_of, stdout_of, write_file};
use std::path::Path;

const WESTERN: &[u8] = b"Caf\xE9 \xE0 No\xEBl, d\xE9j\xE0 vu";
const ARABIC: &[u8] = b"\xE3\xD1\xCD\xC8\xC7 \xC8\xC7\xE1\xDA\xC7\xE1\xE3";
const RUSSIAN: &[u8] = b"\xCF\xF0\xE8\xE2\xE5\xF2 \xEC\xE8\xF0";

const CODE_PAGES: [(&[u8], &str, &str, &str, &str); 2] = [
    (
        WESTERN,
        "Windows-1252",
        "windows-1252",
        "Western European letters",
        "Café à Noël, déjà vu",
    ),
    (
        ARABIC,
        "Windows-1256",
        "windows-1256",
        "Arabic",
        "مرحبا بالعالم",
    ),
];

fn caption(extension: &str, text: &[u8]) -> Vec<u8> {
    let head: &[u8] = match extension {
        "vtt" => b"WEBVTT\n\n00:00:01.000 --> 00:00:02.500\n",
        "lrc" => b"[00:01.00]",
        _ => b"1\n00:00:01,000 --> 00:00:02,500\n",
    };
    [head, text, b"\n"].concat()
}

fn convert(input: &Path, output: &Path, to: &str, args: &[&str]) -> std::process::Output {
    iqleb()
        .args(["convert", "--overwrite", "--to", to, "-o"])
        .arg(output)
        .args(args)
        .arg(input)
        .output()
        .expect("run convert")
}

fn assert_note(output: &std::process::Output, encoding: &str, script: &str) {
    let stderr = stderr_of(output);
    assert!(output.status.success(), "{stderr}");
    assert!(
        stderr.contains(&format!("is read as {encoding}"))
            && stderr.contains(&format!("reads as {script}")),
        "{stderr}"
    );
}

#[test]
fn srt_webvtt_and_lrc_files_convert_like_the_declared_code_page_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    for (text, encoding, declared, script, expected) in CODE_PAGES {
        for extension in ["srt", "vtt", "lrc"] {
            let input = write_file(
                dir.path(),
                &format!("{declared}.{extension}"),
                caption(extension, text),
            );
            let detected_path = dir.path().join("detected.txt");
            let declared_path = dir.path().join("declared.txt");
            let detected = convert(&input, &detected_path, "plain-text", &[]);
            assert_note(&detected, encoding, script);
            let named = convert(
                &input,
                &declared_path,
                "plain-text",
                &["--input-encoding", declared],
            );
            assert!(named.status.success(), "{}", stderr_of(&named));
            assert!(
                !stderr_of(&named).contains("note: '"),
                "{}",
                stderr_of(&named)
            );
            let text = std::fs::read_to_string(&detected_path).unwrap();
            assert_eq!(text, std::fs::read_to_string(&declared_path).unwrap());
            assert!(text.contains(expected), "{extension}: {text}");
        }
    }
}

#[test]
fn a_plain_text_document_converts_like_the_declared_code_page_with_a_note() {
    let dir = tempfile::tempdir().unwrap();
    for (text, encoding, declared, script, expected) in CODE_PAGES {
        let input = write_file(
            dir.path(),
            &format!("{declared}.txt"),
            [text, b"\n"].concat(),
        );
        for (to, name) in [
            ("markdown", "out.md"),
            ("docx", "out.docx"),
            ("html", "out.html"),
            ("odt", "out.odt"),
            ("epub", "out.epub"),
        ] {
            let output = convert(&input, &dir.path().join(name), to, &[]);
            assert_note(&output, encoding, script);
        }
        let html = std::fs::read_to_string(dir.path().join("out.html")).unwrap();
        assert!(html.contains(expected), "{html}");
        for to in ["markdown", "html"] {
            let streamed = run_on(&["convert", "--to", to, "-o", "-"], &input);
            assert_note(&streamed, encoding, script);
            assert!(
                stdout_of(&streamed).contains(expected),
                "{}",
                stdout_of(&streamed)
            );
        }
    }
}

#[test]
fn inspect_reads_a_detected_plain_text_document() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "note.txt",
        b"Dear M\xFCller\n\nThe caf\xE9 in S\xE3o Paulo is open.\n",
    );
    let inspected = run_on(&["inspect", "--json"], &input);
    assert_note(&inspected, "Windows-1252", "Western European letters");
    let json: serde_json::Value = serde_json::from_slice(&inspected.stdout).unwrap();
    assert_eq!(json["family"], "document", "{json}");
}

#[test]
fn inspect_reads_a_detected_caption_file_and_names_its_encoding() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "arabic.srt", caption("srt", ARABIC));
    let output = run_on(&["inspect", "--json"], &input);
    assert_note(&output, "Windows-1256", "Arabic");
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["subtitle"]["encoding"], "windows-1256", "{json}");
}

#[test]
fn a_file_the_rule_cannot_decide_is_refused_without_a_note() {
    let dir = tempfile::tempdir().unwrap();
    let srt = write_file(dir.path(), "russian.srt", caption("srt", RUSSIAN));
    let txt = write_file(dir.path(), "russian.txt", [RUSSIAN, b"\n"].concat());
    for (input, to, name) in [
        (&srt, "plain-text", "out.txt"),
        (&txt, "markdown", "out.md"),
    ] {
        let output = convert(input, &dir.path().join(name), to, &[]);
        assert!(!output.status.success());
        let stderr = stderr_of(&output);
        assert!(stderr.contains("--input-encoding"), "{stderr}");
        assert!(!stderr.contains("note: '"), "{stderr}");
    }
}

#[test]
fn a_ttml_file_and_standard_input_are_not_detected() {
    let dir = tempfile::tempdir().unwrap();
    let ttml = write_file(
        dir.path(),
        "western.ttml",
        [
            &b"<tt xmlns=\"http://www.w3.org/ns/ttml\"><body><div><p begin=\"00:00:01.000\" end=\"00:00:02.000\">"[..],
            WESTERN,
            b"</p></div></body></tt>\n",
        ]
        .concat(),
    );
    let output = convert(&ttml, &dir.path().join("out.srt"), "srt", &[]);
    assert!(!output.status.success());
    assert!(
        !stderr_of(&output).contains("note: '"),
        "{}",
        stderr_of(&output)
    );
    let piped = run_with_stdin(
        &[
            "convert", "--from", "txt", "--to", "markdown", "-o", "-", "-",
        ],
        [WESTERN, b"\n"].concat(),
    );
    assert!(!piped.status.success(), "{}", stdout_of(&piped));
    assert!(
        !stderr_of(&piped).contains("note: '"),
        "{}",
        stderr_of(&piped)
    );
}

#[test]
fn a_valid_utf8_file_is_never_read_as_another_encoding() {
    let dir = tempfile::tempdir().unwrap();
    let srt = write_file(
        dir.path(),
        "utf8.srt",
        caption("srt", "Café São".as_bytes()),
    );
    let txt = write_file(dir.path(), "utf8.txt", "Café São\n");
    for (input, to, name) in [
        (&srt, "plain-text", "out.txt"),
        (&txt, "markdown", "out.md"),
    ] {
        let path = dir.path().join(name);
        let output = convert(input, &path, to, &[]);
        assert!(output.status.success(), "{}", stderr_of(&output));
        assert!(
            !stderr_of(&output).contains("note: '"),
            "{}",
            stderr_of(&output)
        );
        assert!(std::fs::read_to_string(&path).unwrap().contains("Café São"));
    }
}
