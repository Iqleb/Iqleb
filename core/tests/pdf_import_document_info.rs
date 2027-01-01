use std::fs;
use std::path::{Path, PathBuf};

use iqleb_core::rich_content::read_pdf;
use tempfile::TempDir;

fn info_pdf(directory: &TempDir, name: &str, extra: &[&[u8]], info: &[u8]) -> PathBuf {
    let content: &[u8] = b"BT /F1 12 Tf 72 720 Td (Hello World) Tj ET";
    let mut stream = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
    stream.extend_from_slice(content);
    stream.extend_from_slice(b"\nendstream");
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_vec(),
        stream,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ];
    objects.extend(extra.iter().map(|object| object.to_vec()));
    objects.push(info.to_vec());
    let mut out = b"%PDF-1.4\n".to_vec();
    for (index, body) in objects.iter().enumerate() {
        out.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info {} 0 R >>\n%%EOF\n",
            objects.len() + 1,
            objects.len()
        )
        .as_bytes(),
    );
    let path = directory.path().join(name);
    fs::write(&path, out).expect("write PDF fixture");
    path
}

fn title_and_authors(path: &Path) -> (Option<String>, Vec<String>) {
    let metadata = read_pdf(path).expect("PDF imports").document.metadata;
    (metadata.title, metadata.authors)
}

#[test]
fn info_literal_strings_decode_escapes_and_nested_parentheses() {
    let directory = tempfile::tempdir().unwrap();
    let path = info_pdf(
        &directory,
        "escapes.pdf",
        &[],
        br"<< /Title (Quarterly \(Q3\) report) /Author (J\351r\364me) >>",
    );
    assert_eq!(
        title_and_authors(&path),
        (
            Some("Quarterly (Q3) report".to_owned()),
            vec!["Jérôme".to_owned()]
        )
    );
}

#[test]
fn info_utf16be_literal_and_hex_strings_decode() {
    let directory = tempfile::tempdir().unwrap();
    let literal = info_pdf(
        &directory,
        "utf16.pdf",
        &[],
        br"<< /Title (\376\377\000R\000e\000p\000o\000r\000t) >>",
    );
    assert_eq!(title_and_authors(&literal).0.as_deref(), Some("Report"));
    let hex = info_pdf(
        &directory,
        "hex.pdf",
        &[],
        b"<< /Title <FEFF005200650070006F00720074> /Author (Finance Team) >>",
    );
    assert_eq!(
        title_and_authors(&hex),
        (Some("Report".to_owned()), vec!["Finance Team".to_owned()])
    );
}

#[test]
fn info_pdfdoc_encoded_title_decodes_instead_of_refusing() {
    let directory = tempfile::tempdir().unwrap();
    let path = info_pdf(
        &directory,
        "latin1.pdf",
        &[],
        b"<< /Title (Caf\xe9 menu) >>",
    );
    assert_eq!(title_and_authors(&path).0.as_deref(), Some("Café menu"));
}

#[test]
fn outline_titles_never_replace_the_info_title() {
    let directory = tempfile::tempdir().unwrap();
    let path = info_pdf(
        &directory,
        "outline.pdf",
        &[
            b"<< /Type /Outlines /First 7 0 R /Last 7 0 R /Count 1 >>",
            b"<< /Title (Chapter 1) /Parent 6 0 R /Dest [3 0 R /Fit] >>",
        ],
        b"<< /Title (Annual Report 2026) /Author (Finance Team) >>",
    );
    assert_eq!(
        title_and_authors(&path),
        (
            Some("Annual Report 2026".to_owned()),
            vec!["Finance Team".to_owned()]
        )
    );
}

#[test]
fn undecodable_info_strings_are_dropped_with_a_warning() {
    let directory = tempfile::tempdir().unwrap();
    let path = info_pdf(
        &directory,
        "undecodable.pdf",
        &[],
        b"<< /Title <FEFF00> /Author (Finance Team) >>",
    );
    let report = read_pdf(&path).expect("page content still imports");
    assert_eq!(report.document.metadata.title, None);
    assert_eq!(report.document.metadata.authors, ["Finance Team"]);
    assert_eq!(report.document.diagnostics.len(), 1);
}

fn info_diagnostics(path: &Path) -> usize {
    read_pdf(path)
        .expect("PDF imports")
        .document
        .diagnostics
        .len()
}

fn raw_pdf(directory: &TempDir, name: &str, extra: &[&str], tail: &str) -> PathBuf {
    let content = "BT /F1 12 Tf 72 720 Td (Hello World) Tj ET";
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    objects.extend(extra.iter().map(|object| (*object).to_owned()));
    let mut out = String::from("%PDF-1.5\n");
    for (index, body) in objects.iter().enumerate() {
        out += &format!("{} 0 obj\n{body}\nendobj\n", index + 1);
    }
    let size = objects.len() + 2;
    let offset = out.len();
    out += &tail
        .replace("{size}", &size.to_string())
        .replace("{xref}", &(size - 1).to_string())
        .replace("{offset}", &offset.to_string());
    let path = directory.path().join(name);
    fs::write(&path, out).expect("write PDF fixture");
    path
}

fn xref_stream_pdf(directory: &TempDir, name: &str, extra: &[&str], entries: &str) -> PathBuf {
    let tail = format!(
        "{{xref}} 0 obj\n<< /Type /XRef /Size {{size}} /W [1 4 2] /Root 1 0 R {entries} /Length 0 >>\nstream\n\nendstream\nendobj\nstartxref\n{{offset}}\n%%EOF\n"
    );
    raw_pdf(directory, name, extra, &tail)
}

fn classic_pdf(directory: &TempDir, name: &str, extra: &[&str], trailer: &str) -> PathBuf {
    let tail = format!(
        "xref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size {{size}} /Root 1 0 R {trailer} >>\nstartxref\n{{offset}}\n%%EOF\n"
    );
    raw_pdf(directory, name, extra, &tail)
}

#[test]
fn info_in_a_cross_reference_stream_dictionary_is_read() {
    let directory = tempfile::tempdir().unwrap();
    let path = xref_stream_pdf(
        &directory,
        "stream.pdf",
        &["<< /Title (Direct Title) /Author (Au) >>"],
        "/Info 6 0 R",
    );
    assert_eq!(
        title_and_authors(&path),
        (Some("Direct Title".to_owned()), vec!["Au".to_owned()])
    );
    assert_eq!(info_diagnostics(&path), 0);
}

#[test]
fn indirect_string_values_are_followed_in_classic_and_stream_files() {
    let directory = tempfile::tempdir().unwrap();
    let objects = ["<< /Title 7 0 R /Author (Au) >>", "(Indirect Title)"];
    let classic = classic_pdf(&directory, "classic.pdf", &objects, "/Info 6 0 R");
    let stream = xref_stream_pdf(&directory, "stream.pdf", &objects, "/Info 6 0 R");
    for path in [classic, stream] {
        assert_eq!(
            title_and_authors(&path),
            (Some("Indirect Title".to_owned()), vec!["Au".to_owned()])
        );
        assert_eq!(info_diagnostics(&path), 0);
    }
}

#[test]
fn indirect_utf16be_and_hex_strings_decode() {
    let directory = tempfile::tempdir().unwrap();
    let path = classic_pdf(
        &directory,
        "utf16.pdf",
        &[
            "<< /Title 7 0 R /Author 8 0 R >>",
            r"(\376\377\000R\000e\000p\000o\000r\000t)",
            "<FEFF00410075>",
        ],
        "/Info 6 0 R",
    );
    assert_eq!(
        title_and_authors(&path),
        (Some("Report".to_owned()), vec!["Au".to_owned()])
    );
}

#[test]
fn reference_chains_follow_eight_hops_and_no_more() {
    let directory = tempfile::tempdir().unwrap();
    let chain = |hops: usize| {
        let mut objects = vec!["<< /Title 7 0 R >>".to_owned()];
        objects.extend((0..hops - 1).map(|hop| format!("{} 0 R", hop + 8)));
        objects.push("(Deep Title)".to_owned());
        let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
        classic_pdf(
            &directory,
            &format!("chain{hops}.pdf"),
            &refs,
            "/Info 6 0 R",
        )
    };
    let within = chain(8);
    assert_eq!(title_and_authors(&within).0.as_deref(), Some("Deep Title"));
    assert_eq!(info_diagnostics(&within), 0);
    let beyond = chain(9);
    assert_eq!(title_and_authors(&beyond).0, None);
    assert_eq!(info_diagnostics(&beyond), 1);
}

#[test]
fn cyclic_reference_chains_warn_instead_of_hanging() {
    let directory = tempfile::tempdir().unwrap();
    let path = classic_pdf(
        &directory,
        "cycle.pdf",
        &["<< /Title 7 0 R /Author (Au) >>", "8 0 R", "7 0 R"],
        "/Info 6 0 R",
    );
    assert_eq!(title_and_authors(&path), (None, vec!["Au".to_owned()]));
    assert_eq!(info_diagnostics(&path), 1);
}

#[test]
fn indirect_values_that_are_not_strings_still_warn() {
    let directory = tempfile::tempdir().unwrap();
    let path = classic_pdf(
        &directory,
        "nonstring.pdf",
        &[
            "<< /Title 7 0 R /Subject 8 0 R /Keywords 9 0 R /Author 10 0 R >>",
            "42",
            "<< /A 1 >>",
            "/Name",
            "(Au)",
        ],
        "/Info 6 0 R",
    );
    let report = read_pdf(&path).expect("PDF imports");
    assert_eq!(report.document.metadata.title, None);
    assert_eq!(report.document.metadata.subject, None);
    assert!(report.document.metadata.keywords.is_empty());
    assert_eq!(report.document.metadata.authors, ["Au"]);
    assert_eq!(report.document.diagnostics.len(), 3);
}

#[test]
fn a_reference_to_a_missing_object_or_a_stream_warns() {
    let directory = tempfile::tempdir().unwrap();
    let path = classic_pdf(
        &directory,
        "missing.pdf",
        &[
            "<< /Title 99 0 R /Subject 7 0 R >>",
            "<< /Length 2 >>\nstream\nab\nendstream",
        ],
        "/Info 6 0 R",
    );
    assert_eq!(info_diagnostics(&path), 2);
    assert_eq!(title_and_authors(&path).0, None);
}

#[test]
fn a_missing_info_object_or_entry_stays_silent() {
    let directory = tempfile::tempdir().unwrap();
    let dangling = classic_pdf(&directory, "dangling.pdf", &[], "/Info 99 0 R");
    let absent = classic_pdf(&directory, "absent.pdf", &[], "");
    for path in [dangling, absent] {
        assert_eq!(title_and_authors(&path), (None, Vec::new()));
        assert_eq!(info_diagnostics(&path), 0);
    }
}

#[test]
fn a_direct_info_dictionary_in_either_trailer_is_read() {
    let directory = tempfile::tempdir().unwrap();
    let info = "/Info << /Title (Direct) /Author 6 0 R >>";
    let classic = classic_pdf(&directory, "classic.pdf", &["(Au)"], info);
    let stream = xref_stream_pdf(&directory, "stream.pdf", &["(Au)"], info);
    for path in [classic, stream] {
        assert_eq!(
            title_and_authors(&path),
            (Some("Direct".to_owned()), vec!["Au".to_owned()])
        );
    }
}

fn append_update(bytes: &mut Vec<u8>, entries: &str) {
    let first = String::from_utf8_lossy(bytes)
        .find("xref\n0 1")
        .expect("first xref");
    let update = format!(
        "xref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size 9 /Root 1 0 R {entries} /Prev {first} >>\nstartxref\n{}\n%%EOF\n",
        bytes.len()
    );
    bytes.extend_from_slice(update.as_bytes());
}

fn updated_pdf(directory: &TempDir, name: &str, second: &str) -> PathBuf {
    let path = classic_pdf(
        directory,
        name,
        &[
            "<< /Title (Old Title) /Author (Old) >>",
            "<< /Title (New Title) >>",
        ],
        "/Info 6 0 R",
    );
    let mut bytes = fs::read(&path).unwrap();
    append_update(&mut bytes, second);
    fs::write(&path, bytes).expect("write PDF fixture");
    path
}

#[test]
fn an_incremental_update_takes_the_newest_info_and_falls_back_to_the_older_one() {
    let directory = tempfile::tempdir().unwrap();
    let replaced = updated_pdf(&directory, "replaced.pdf", "/Info 7 0 R");
    assert_eq!(
        title_and_authors(&replaced),
        (Some("New Title".to_owned()), Vec::new())
    );
    let inherited = updated_pdf(&directory, "inherited.pdf", "");
    let mut branched = fs::read(&inherited).unwrap();
    append_update(&mut branched, "/Info 7 0 R");
    let stale = directory.path().join("stale.pdf");
    fs::write(&stale, &branched).unwrap();
    assert_eq!(title_and_authors(&stale).0.as_deref(), Some("New Title"));
    append_update(&mut branched, "");
    fs::write(&stale, &branched).unwrap();
    assert_eq!(title_and_authors(&stale).0.as_deref(), Some("Old Title"));
    assert_eq!(
        title_and_authors(&inherited),
        (Some("Old Title".to_owned()), vec!["Old".to_owned()])
    );
}

#[test]
fn without_a_startxref_the_last_trailer_with_an_info_decides() {
    let directory = tempfile::tempdir().unwrap();
    let objects = ["<< /Title (Old Title) >>", "<< /Title (New Title) >>"];
    let trailers = |first: &str, second: &str| {
        format!(
            "trailer\n<< /Size {{size}} /Root 1 0 R {first} >>\n%%EOF\ntrailer\n<< /Size {{size}} /Root 1 0 R {second} >>\n%%EOF\n"
        )
    };
    let replaced = raw_pdf(
        &directory,
        "replaced.pdf",
        &objects,
        &trailers("/Info 6 0 R", "/Info 7 0 R"),
    );
    assert_eq!(title_and_authors(&replaced).0.as_deref(), Some("New Title"));
    let kept = raw_pdf(
        &directory,
        "kept.pdf",
        &objects,
        &trailers("/Info 6 0 R", ""),
    );
    assert_eq!(title_and_authors(&kept).0.as_deref(), Some("Old Title"));
    let broken = raw_pdf(
        &directory,
        "broken.pdf",
        &objects,
        &(trailers("/Info 6 0 R", "/Info 7 0 R") + "startxref\n999999\n%%EOF\n"),
    );
    assert_eq!(title_and_authors(&broken).0.as_deref(), Some("New Title"));
}

#[test]
fn a_hybrid_file_uses_the_classic_trailer_info() {
    let directory = tempfile::tempdir().unwrap();
    let path = classic_pdf(
        &directory,
        "hybrid.pdf",
        &["<< /Title (Classic) >>", "<< /Title (Stream) >>"],
        "/Info 6 0 R /XRefStm 0",
    );
    assert_eq!(title_and_authors(&path).0.as_deref(), Some("Classic"));
}
