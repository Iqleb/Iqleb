use crate::common::{run_on, run_on_two, stderr_of, stdout_of};
use std::fs;
use std::path::{Path, PathBuf};

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#;

const ROOT_RELATIONSHIPS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

const DOCUMENT_RELATIONSHIPS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rLink" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" TargetMode="External" Target="https://example.invalid/"/>
</Relationships>"#;

const DOCUMENT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <w:body>
    <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Title</w:t></w:r></w:p>
    <w:p><w:r><w:t>Read-only semantic </w:t></w:r><w:hyperlink r:id="rLink"><w:r><w:t>link</w:t></w:r></w:hyperlink></w:p>
    <w:tbl><w:tr><w:tc><w:p><w:r><w:t>Cell</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
    <w:altChunk r:id="missing"/>
    <w:sectPr></w:sectPr>
  </w:body>
</w:document>"#;

const STREAMING_WRITER_FLAGS: u16 = 0x0808;

#[test]
fn inspect_docx_reports_only_the_semantic_subset_and_its_warning() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_docx(dir.path(), "letter.docx", 0);
    let source_before = std::fs::read(&input).expect("read source before inspection");

    let human = run_on(&["inspect"], &input);
    assert!(human.status.success(), "stderr: {}", stderr_of(&human));
    let stdout = stdout_of(&human);
    for needle in [
        "format:  DOCX document",
        "semantic DOCX inspection (read-only; no conversion or full Word compatibility)",
        "sections: 1",
        "paragraphs: 3",
        "runs:     4",
        "headings: 1",
        "tables:   1",
        "links:    1",
        "preview:  Title Read-only semantic link Cell",
        "warnings (1):",
        "warning [unsupported-content] altChunk (word/document.xml)",
    ] {
        assert!(stdout.contains(needle), "missing {needle:?} in:\n{stdout}");
    }
    assert_eq!(
        std::fs::read(&input).expect("read source after inspection"),
        source_before,
        "inspection must not modify the DOCX source"
    );

    let json = run_on(&["inspect", "--json"], &input);
    assert!(json.status.success(), "stderr: {}", stderr_of(&json));
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).expect("valid JSON");
    assert_eq!(value["format"], "docx");
    assert_eq!(value["family"], "document");
    assert_eq!(value["columns"], serde_json::json!([]));
    assert!(value["rowCount"].is_null());
    assert_eq!(value["document"]["sections"], 1);
    assert_eq!(value["document"]["paragraphs"], 3);
    assert_eq!(value["document"]["runs"], 4);
    assert_eq!(value["document"]["headings"], 1);
    assert_eq!(value["document"]["tables"], 1);
    assert_eq!(value["document"]["hyperlinks"], 1);
    assert_eq!(
        value["document"]["diagnostics"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        value["document"]["diagnostics"][0]["code"],
        "unsupported-content"
    );
}

#[test]
fn docx_defaults_to_markdown_and_converts_deterministically() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_docx(dir.path(), "letter.docx", 0);
    let source_before = std::fs::read(&input).expect("read source before conversion");

    let bare = run_on(&["convert"], &input);
    assert!(bare.status.success(), "stderr: {}", stderr_of(&bare));
    let output_path = dir.path().join("letter.md");
    assert!(output_path.exists(), "DOCX must default to sibling .md");
    assert!(stdout_of(&bare).contains("DOCX content; semantic/editable"));
    let md_content = fs::read_to_string(&output_path).unwrap();
    assert!(md_content.contains("# Title"));
    assert!(md_content.contains("[link](<https://example.invalid/>)"));
    assert!(md_content.contains("| Cell |"));

    let explicit_alias = run_on_two(
        &["convert", "--to", "md", "-o"],
        dir.path().join("letter-alias.md"),
        &input,
    );
    assert!(
        explicit_alias.status.success(),
        "stderr: {}",
        stderr_of(&explicit_alias)
    );
    assert_eq!(
        fs::read(dir.path().join("letter-alias.md")).unwrap(),
        fs::read(&output_path).unwrap()
    );

    let explicit_name = run_on_two(
        &["convert", "--to", "markdown", "-o"],
        dir.path().join("letter-named.md"),
        &input,
    );
    assert!(
        explicit_name.status.success(),
        "stderr: {}",
        stderr_of(&explicit_name)
    );
    assert_eq!(
        fs::read(dir.path().join("letter-named.md")).unwrap(),
        fs::read(&output_path).unwrap()
    );

    let wrong_family = run_on(&["convert", "--to", "csv"], &input);
    assert!(
        !wrong_family.status.success(),
        "DOCX must not convert to a tabular format"
    );
    assert!(
        stderr_of(&wrong_family).contains("Iqleb has no converter between these two formats"),
        "stderr: {}",
        stderr_of(&wrong_family)
    );

    assert!(
        !dir.path().join("letter.parquet").exists(),
        "a DOCX must not acquire the tabular default output"
    );
    assert!(
        !dir.path().join("letter.csv").exists(),
        "a refused cross-family target must not write an output file"
    );
    assert_eq!(
        std::fs::read(&input).expect("read source after conversion"),
        source_before,
        "a conversion must leave the DOCX source unchanged"
    );
}

#[test]
fn docx_converts_to_plain_text_with_deterministic_text_and_warnings() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_docx(dir.path(), "letter.docx", 0);

    let human = run_on(&["convert", "--to", "plain-text"], &input);
    assert!(human.status.success(), "stderr: {}", stderr_of(&human));
    let output_path = dir.path().join("letter.txt");
    assert_eq!(
        fs::read_to_string(&output_path).unwrap(),
        "Title\n\nRead-only semantic link\n\nCell\n"
    );
    assert!(stdout_of(&human).contains("DOCX content; flattened plain text"));
    let stderr = stderr_of(&human);
    assert!(
        stderr.contains("[unsupported-content] altChunk"),
        "stderr: {stderr}"
    );
    assert!(
        stderr.contains("[fidelity-loss] document formatting"),
        "stderr: {stderr}"
    );

    let json_output = dir.path().join("letter.json.txt");
    let json = run_on_two(
        &["convert", "--json", "--to", "plain-text", "-o"],
        &json_output,
        &input,
    );
    assert!(json.status.success(), "stderr: {}", stderr_of(&json));
    let value: serde_json::Value = serde_json::from_slice(&json.stdout).expect("JSON summary");
    let document = &value["results"][0]["document"];
    assert_eq!(document["fidelity"], "plain-text-flattened");
    assert!(document["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .any(|diagnostic| diagnostic["code"] == "unsupported-content"
            && diagnostic["construct"] == "altChunk"));
    assert_eq!(
        fs::read(&json_output).unwrap(),
        fs::read(&output_path).unwrap()
    );
}

#[test]
fn docx_from_a_streaming_zip_writer_converts_like_a_seekable_one() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (name, flags) in [("seekable", 0), ("streamed", STREAMING_WRITER_FLAGS)] {
        let input = write_docx(dir.path(), &format!("{name}.docx"), flags);
        let output = run_on_two(
            &["convert", "--to", "markdown", "-o"],
            dir.path().join(format!("{name}.md")),
            &input,
        );
        assert!(
            output.status.success(),
            "{name} stderr: {}",
            stderr_of(&output)
        );
    }
    assert_eq!(
        fs::read(dir.path().join("streamed.md")).unwrap(),
        fs::read(dir.path().join("seekable.md")).unwrap()
    );
}

#[test]
fn docx_markdown_on_stdout_keeps_the_file_conversion_warnings_and_measure() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_docx(dir.path(), "letter.docx", 0);
    let output_path = dir.path().join("letter.md");
    let file = run_on_two(&["convert", "--to", "markdown", "-o"], &output_path, &input);
    assert!(file.status.success(), "stderr: {}", stderr_of(&file));
    let warnings = stderr_of(&file);
    assert!(
        warnings.contains("warning: [unsupported-content] altChunk"),
        "stderr: {warnings}"
    );

    let piped = run_on(&["convert", "--to", "markdown", "-o", "-"], &input);
    assert!(piped.status.success(), "stderr: {}", stderr_of(&piped));
    assert_eq!(piped.stdout, fs::read(&output_path).unwrap());
    assert_eq!(
        stderr_of(&piped),
        format!(
            "{warnings}{} → stdout (DOCX content; semantic/editable)\n",
            input.display()
        )
    );
}

pub(crate) fn write_docx(dir: &Path, name: &str, flags: u16) -> PathBuf {
    let path = dir.join(name);
    write_stored_zip(
        &path,
        flags,
        &[
            ("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
            ("_rels/.rels", ROOT_RELATIONSHIPS.as_bytes()),
            ("word/document.xml", DOCUMENT.as_bytes()),
            (
                "word/_rels/document.xml.rels",
                DOCUMENT_RELATIONSHIPS.as_bytes(),
            ),
        ],
    );
    path
}

pub(crate) fn write_stored_zip(path: &Path, flags: u16, entries: &[(&str, &[u8])]) {
    let streamed = flags & 8 != 0;
    let mut archive = Vec::new();
    let mut directory = Vec::new();
    for (name, contents) in entries {
        let offset = archive.len() as u32;
        let size = contents.len() as u32;
        let sizes = [crc32(contents), size, size];
        let header = |sizes: [u32; 3]| {
            let mut header = [20, flags, 0, 0, 0].map(u16::to_le_bytes).concat();
            header.extend(sizes.map(u32::to_le_bytes).concat());
            header.extend([name.len() as u16, 0].map(u16::to_le_bytes).concat());
            header
        };
        archive.extend(b"PK\x03\x04");
        archive.extend(header(if streamed { [0; 3] } else { sizes }));
        archive.extend(name.as_bytes());
        archive.extend(*contents);
        if streamed {
            archive.extend(b"PK\x07\x08");
            archive.extend(sizes.map(u32::to_le_bytes).concat());
        }
        directory.extend(b"PK\x01\x02\x14\0");
        directory.extend(header(sizes));
        directory.extend([0; 10]);
        directory.extend(offset.to_le_bytes());
        directory.extend(name.as_bytes());
    }
    let count = entries.len() as u16;
    let (size, start) = (directory.len() as u32, archive.len() as u32);
    archive.extend(directory);
    archive.extend(b"PK\x05\x06");
    archive.extend([0, 0, count, count].map(u16::to_le_bytes).concat());
    archive.extend([size, start].map(u32::to_le_bytes).concat());
    archive.extend([0; 2]);
    std::fs::write(path, archive).expect("write ZIP fixture");
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |mut crc, byte| {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(crc & 1));
        }
        crc
    })
}
