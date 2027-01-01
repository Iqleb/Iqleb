use std::fs;
use std::path::Path;

use crate::common::options::options_for as opts;
use iqleb_core::rich_content::{
    read_docx, read_text_clipping_bytes, read_text_clipping_resource_fork, write_plain_text,
    Document, MAX_RTFD_ATTACHMENT_BYTES, MAX_RTFD_ENTRIES,
};
use iqleb_core::{convert, inspect, InputFormat, IqlebError, OutputFormat};

fn attachment(raw: &[u8]) -> Vec<u8> {
    let name_len = usize::from(raw[1]);
    let data_len = usize::from(u16::from_be_bytes([raw[2], raw[3]]));
    let start = 4 + name_len;
    raw[start..start + data_len].to_vec()
}

fn minimal_png() -> Vec<u8> {
    attachment(include_bytes!(
        "../fuzz/corpus/rtfd_import/03_png_attachment.rtfd"
    ))
}

fn minimal_jpeg() -> Vec<u8> {
    attachment(include_bytes!(
        "../fuzz/corpus/rtfd_import/04_jpeg_attachment.rtfd"
    ))
}

fn seed_clipping(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fuzz/corpus/text_clipping_import")
        .join(name);
    fs::read(path).unwrap()
}

fn clipping_text(document: &Document) -> String {
    write_plain_text(document).unwrap().text
}

fn assert_refused(input: &Path, to: OutputFormat, code: &str, stage: &str) {
    let output = input.with_file_name(format!("refused.{}", to.extension()));
    match convert(input, &output, &opts(to), |_| {}) {
        Err(IqlebError::DocumentRefused {
            code: found,
            stage: at,
            ..
        }) => assert_eq!((found, at), (code, stage), "{}", input.display()),
        other => panic!("{}: {other:?}", input.display()),
    }
}

fn assert_bundle_refused(bundle: &Path, code: &str) {
    assert_refused(bundle, OutputFormat::Docx, code, "rtfd-read");
}

fn create_bundle(
    dir: &Path,
    name: &str,
    txt_rtf: &[u8],
    files: &[(&str, &[u8])],
) -> std::path::PathBuf {
    let bundle = dir.join(name);
    fs::create_dir_all(&bundle).unwrap();
    fs::write(bundle.join("TXT.rtf"), txt_rtf).unwrap();
    for (file, data) in files {
        fs::write(bundle.join(file), data).unwrap();
    }
    bundle
}

#[test]
fn rtfd_arabic_with_png_and_jpeg_converts_to_docx_markdown_and_plain_text() {
    let dir = tempfile::tempdir().unwrap();
    let png = minimal_png();
    let jpeg = minimal_jpeg();
    let rtf = br"{\rtf1\ansi\rtlpar\u1605?\u1585?\u1581?\u1576?\u1575? {{\NeXTGraphic pic.png \width20 \height20}}\uc0\u65532  {{\NeXTGraphic photo.jpg \width20 \height20}}\uc0\u65532 \par end}";
    let bundle = create_bundle(
        dir.path(),
        "note.rtfd",
        rtf,
        &[
            ("pic.png", &png),
            ("photo.jpg", &jpeg),
            (".DS_Store", b"junk"),
        ],
    );
    let expected_bytes = (rtf.len() + png.len() + jpeg.len() + 4) as u64;

    let docx_out = dir.path().join("note.docx");
    let report = convert(&bundle, &docx_out, &opts(OutputFormat::Docx), |_| {}).unwrap();
    assert_eq!(report.input_bytes, expected_bytes);
    let imported = read_docx(&docx_out).unwrap();
    assert_eq!(imported.document.media.len(), 2);

    let md_out = dir.path().join("note.md");
    convert(&bundle, &md_out, &opts(OutputFormat::Markdown), |_| {}).unwrap();
    let md = fs::read_to_string(&md_out).unwrap();
    assert!(md.contains("مرحبا"), "{md}");
    assert!(md.contains("end"), "{md}");
    assert!(!md.contains('\u{fffc}'), "{md}");

    let txt_out = dir.path().join("note.txt");
    convert(&bundle, &txt_out, &opts(OutputFormat::PlainText), |_| {}).unwrap();
    let txt = fs::read_to_string(&txt_out).unwrap();
    assert!(txt.contains("مرحبا"), "{txt}");
    assert!(!txt.contains('\u{fffc}'), "{txt}");

    let info = inspect(&bundle, None).unwrap();
    assert_eq!(info.format, InputFormat::Rtfd);
    assert_eq!(info.document.unwrap().images, 2);
}

#[test]
fn rtfd_omits_missing_unsupported_and_table_attachments_with_reason() {
    let dir = tempfile::tempdir().unwrap();
    let png = minimal_png();
    let rtf = br"{\rtf1\ansi {{\NeXTGraphic missing.png}} {{\NeXTGraphic doc.pdf}}\trowd\intbl {{\NeXTGraphic cell.png}}\cell\row}";
    let bundle = create_bundle(
        dir.path(),
        "warn.rtfd",
        rtf,
        &[("doc.pdf", b"%PDF-1.4"), ("cell.png", &png)],
    );
    let out = dir.path().join("warn.docx");
    let report = convert(&bundle, &out, &opts(OutputFormat::Docx), |_| {}).unwrap();
    let diagnostics = &report.document.unwrap().diagnostics;
    assert!(
        diagnostics.iter().any(|d| {
            d.reason
                .as_ref()
                .is_some_and(|r| r.id == "rtf-attachment-omitted")
        }),
        "{diagnostics:?}"
    );
}

#[test]
fn rtfd_refuses_hostile_names_nested_dirs_flat_files_missing_txt_and_limits() {
    let dir = tempfile::tempdir().unwrap();
    let png = minimal_png();

    for (name, rtf) in [
        (
            "dotdot.rtfd",
            &br"{\rtf1\ansi {{\NeXTGraphic ../secret.png}}}"[..],
        ),
        (
            "abs.rtfd",
            &br"{\rtf1\ansi {{\NeXTGraphic /etc/passwd}}}"[..],
        ),
        ("sub.rtfd", &br"{\rtf1\ansi {{\NeXTGraphic sub/a.png}}}"[..]),
        (
            "cell_dotdot.rtfd",
            &br"{\rtf1\ansi\trowd\intbl {{\NeXTGraphic ../escape.png}}\cell\row}"[..],
        ),
        (
            "nested_graphic.rtfd",
            &br"{\rtf1\ansi {\NeXTGraphic ../secret.png {\NeXTGraphic safe.png}}}"[..],
        ),
    ] {
        let bundle = create_bundle(dir.path(), name, rtf, &[("a.png", &png)]);
        assert_bundle_refused(&bundle, "unsafe-path");
    }

    let nested = create_bundle(dir.path(), "nested.rtfd", br"{\rtf1\ansi hi}", &[]);
    fs::create_dir(nested.join("sub")).unwrap();
    assert_bundle_refused(&nested, "unsafe-path");

    let flat = dir.path().join("flat.rtfd");
    fs::write(&flat, br"{\rtf1\ansi hi}").unwrap();
    assert_bundle_refused(&flat, "malformed");

    let empty = dir.path().join("empty.rtfd");
    fs::create_dir(&empty).unwrap();
    assert_bundle_refused(&empty, "malformed");

    let big = create_bundle(dir.path(), "big.rtfd", br"{\rtf1\ansi hi}", &[]);
    let big_file = fs::File::create(big.join("huge.png")).unwrap();
    big_file
        .set_len(MAX_RTFD_ATTACHMENT_BYTES as u64 + 1)
        .unwrap();
    assert_bundle_refused(&big, "limit-exceeded");

    let many = create_bundle(dir.path(), "many.rtfd", br"{\rtf1\ansi hi}", &[]);
    for i in 0..=MAX_RTFD_ENTRIES {
        fs::write(many.join(format!("e{i}")), b"").unwrap();
    }
    assert_bundle_refused(&many, "limit-exceeded");
}

#[cfg(unix)]
#[test]
fn rtfd_refuses_symlinks_at_root_and_inside_bundle() {
    let dir = tempfile::tempdir().unwrap();
    let real = create_bundle(dir.path(), "real.rtfd", br"{\rtf1\ansi hi}", &[]);
    let root_link = dir.path().join("link.rtfd");
    std::os::unix::fs::symlink(&real, &root_link).unwrap();
    assert_bundle_refused(&root_link, "unsafe-path");

    let root_link_slash = format!("{}/", root_link.display());
    let root_link_dot = root_link.join(".");
    for alias in [std::path::PathBuf::from(root_link_slash), root_link_dot] {
        assert_bundle_refused(&alias, "unsafe-path");
    }

    let child_bundle = create_bundle(
        dir.path(),
        "child.rtfd",
        br"{\rtf1\ansi {{\NeXTGraphic s.png}}}",
        &[],
    );
    let outside = dir.path().join("outside.png");
    fs::write(&outside, minimal_png()).unwrap();
    std::os::unix::fs::symlink(&outside, child_bundle.join("s.png")).unwrap();
    assert_bundle_refused(&child_bundle, "unsafe-path");
}

#[cfg(unix)]
#[test]
fn symlinked_rtf_reports_target_file_length_as_input_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target.rtf");
    let content = br"{\rtf1\ansi Hello symlinked RTF content}";
    fs::write(&target, content).unwrap();
    let link = dir.path().join("link.rtf");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let report = convert(
        &link,
        &dir.path().join("out.md"),
        &opts(OutputFormat::Markdown),
        |_| {},
    )
    .unwrap();
    assert_eq!(report.input_bytes, content.len() as u64);
}

#[test]
fn rtfd_textedit_attachment_placeholder_byte_is_not_text() {
    let dir = tempfile::tempdir().unwrap();
    let png = minimal_png();
    let rtf = b"{\\rtf1\\ansi\\ansicpg1252\\cocoartf2639\n\\pard First {{\\NeXTGraphic pic.png \\width7440 \\height9040 \\appleattachmentpadding0 \\appleembedtype0 \\appleaqc\n}\xac}\\pard Second {{\\NeXTGraphic missing.png \\width20 \\height20}\\pard\\qc\\f0 \\'ac} Third {{\\NeXTGraphic pic.png}} \\'ac Fourth {\\NeXTGraphic pic.png} x\\'ac\\par}";
    let bundle = create_bundle(dir.path(), "edit.rtfd", rtf, &[("pic.png", &png)]);
    let out = dir.path().join("edit.txt");
    convert(&bundle, &out, &opts(OutputFormat::PlainText), |_| {}).unwrap();
    let text = fs::read_to_string(&out).unwrap();
    assert_eq!(text.matches('\u{ac}').count(), 2, "{text}");
    for word in ["First", "Second", "Third", "Fourth"] {
        assert!(text.contains(word), "{word}: {text}");
    }
}

#[test]
fn rtfd_attachment_names_are_utf8_in_either_normal_form() {
    let dir = tempfile::tempdir().unwrap();
    let png = minimal_png();
    let rtf = "{\\rtf1\\ansi\\ansicpg1252 {{\\NeXTGraphic \\'c3\\'89cran 9.41\\'e2\\'80\\'afAM.png \\width20 \\height20}\\'ac}{{\\NeXTGraphic Caf\u{e9} \\{1\\}.png \\width20 \\height20}\\'ac}{{\\NeXTGraphic \\uc0\\u233 t\\u233 .png \\width20 \\height20}\\'ac}{{\\NeXTGraphic \\uc0 re\\u769 sume\\u769 .png \\width20 \\height20}\\'ac}\\par}";
    let names = [
        "E\u{301}cran 9.41\u{202f}AM.png",
        "Cafe\u{301} {1}.png",
        "\u{e9}t\u{e9}.png",
        "r\u{e9}sum\u{e9}.png",
    ];
    let files = names.map(|name| (name, png.as_slice()));
    let bundle = create_bundle(dir.path(), "names.rtfd", rtf.as_bytes(), &files);
    let info = inspect(&bundle, None).unwrap();
    assert_eq!(info.document.unwrap().images, 4);

    let entries = names
        .into_iter()
        .map(|name| (name.to_owned(), png.as_slice()))
        .collect();
    let report = iqleb_core::rich_content::read_rtfd_entries(rtf.as_bytes(), &entries).unwrap();
    assert_eq!(report.document.media.len(), 4);
}

#[test]
fn rtfd_attachment_names_in_the_document_code_page_still_resolve() {
    let dir = tempfile::tempdir().unwrap();
    let png = minimal_png();
    let rtf = "{\\rtf1\\ansi\\ansicpg1252 {{\\NeXTGraphic caf\\'e9 \\'c0.png \\width20 \\height20}\\'ac}\\par}";
    let files = [("caf\u{e9} \u{c0}.png", png.as_slice())];
    let bundle = create_bundle(dir.path(), "page.rtfd", rtf.as_bytes(), &files);

    assert_eq!(inspect(&bundle, None).unwrap().document.unwrap().images, 1);
}

fn encode_bplist(objects: &[Vec<u8>], top: usize) -> Vec<u8> {
    let mut out = b"bplist00".to_vec();
    let mut offsets = Vec::with_capacity(objects.len());
    for obj in objects {
        offsets.push(out.len());
        out.extend_from_slice(obj);
    }
    let offset_table_start = out.len();
    for offset in offsets {
        out.extend_from_slice(&(offset as u16).to_be_bytes());
    }
    let mut trailer = [0u8; 32];
    trailer[6] = 2;
    trailer[7] = 1;
    trailer[8..16].copy_from_slice(&(objects.len() as u64).to_be_bytes());
    trailer[16..24].copy_from_slice(&(top as u64).to_be_bytes());
    trailer[24..32].copy_from_slice(&(offset_table_start as u64).to_be_bytes());
    out.extend_from_slice(&trailer);
    out
}

fn bplist_ascii(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    if text.len() < 15 {
        out.push(0x50 | text.len() as u8);
    } else {
        out.push(0x5f);
        out.push(0x11);
        out.extend_from_slice(&(text.len() as u16).to_be_bytes());
    }
    out.extend_from_slice(text.as_bytes());
    out
}

fn bplist_dict(entries: &[(u8, u8)]) -> Vec<u8> {
    let mut out = Vec::new();
    if entries.len() < 15 {
        out.push(0xd0 | entries.len() as u8);
    } else {
        out.push(0xdf);
        out.push(0x11);
        out.extend_from_slice(&(entries.len() as u16).to_be_bytes());
    }
    for (k, _) in entries {
        out.push(*k);
    }
    for (_, v) in entries {
        out.push(*v);
    }
    out
}

#[test]
fn bplist_dag_duplicate_keys_and_cycles_are_bounded() {
    let mut objects = vec![
        bplist_ascii("UTI-Data"),
        bplist_ascii("public.utf8-plain-text"),
        bplist_ascii("DAG ok"),
        bplist_dict(&[(1, 2)]),
    ];
    for level in 0..7u8 {
        let child = 3 + level;
        objects.push(bplist_dict(&[
            (0, child),
            (0, child),
            (0, child),
            (0, child),
        ]));
    }
    let dag = encode_bplist(&objects, objects.len() - 1);
    let dag_text = clipping_text(&read_text_clipping_bytes(&dag).unwrap().document);
    assert_eq!(dag_text.trim(), "DAG ok");

    let dup_entries: Vec<(u8, u8)> = (0..20).map(|_| (1, 2)).collect();
    let dup = encode_bplist(
        &[
            bplist_dict(&dup_entries),
            bplist_ascii("public.utf8-plain-text"),
            bplist_ascii("first"),
        ],
        0,
    );
    let dup_text = clipping_text(&read_text_clipping_bytes(&dup).unwrap().document);
    assert_eq!(dup_text.trim(), "first");

    let cycle = encode_bplist(&[bplist_ascii("UTI-Data"), bplist_dict(&[(0, 1)])], 1);
    let err = read_text_clipping_bytes(&cycle).expect_err("cycle");
    assert_eq!(err.kind(), "malformed");
}

#[test]
fn text_clipping_reads_bom_xml_and_rejects_truncated_non_plist_and_paragraph_bombs() {
    let dir = tempfile::tempdir().unwrap();
    let mut bom_xml = b"\xEF\xBB\xBF".to_vec();
    bom_xml.extend_from_slice(
        br#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>public.utf8-plain-text</key><string>BOM ok</string></dict></plist>"#,
    );
    let bom_path = dir.path().join("bom.textClipping");
    fs::write(&bom_path, &bom_xml).unwrap();
    let bom_out = dir.path().join("bom.txt");
    convert(&bom_path, &bom_out, &opts(OutputFormat::PlainText), |_| {}).unwrap();
    assert_eq!(fs::read_to_string(&bom_out).unwrap().trim(), "BOM ok");

    for (name, to, payload) in [
        (
            "truncated.textClipping",
            OutputFormat::PlainText,
            &br#"<?xml version="1.0"?><plist version="1.0"><dict><key>public.utf8-plain-text</key><string>hi</string>"#[..],
        ),
        (
            "non_plist.textClipping",
            OutputFormat::PlainText,
            &br#"<?xml version="1.0"?><note><dict><key>public.utf8-plain-text</key><string>hi</string></dict></note>"#[..],
        ),
        (
            "bad.textClipping",
            OutputFormat::Docx,
            &b"not a plist"[..],
        ),
    ] {
        let path = dir.path().join(name);
        fs::write(&path, payload).unwrap();
        assert_refused(&path, to, "malformed", "text-clipping-read");
    }

    let mut bomb = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>public.utf8-plain-text</key><string>"#,
    );
    bomb.push_str(&"a\n\n".repeat(400_000));
    bomb.push_str("</string></dict></plist>");
    let err = read_text_clipping_bytes(bomb.as_bytes()).expect_err("bomb");
    assert_eq!(err.kind(), "limit-exceeded");
}

#[test]
fn text_clipping_reads_bplist_xml_and_resource_fork_flavors_in_priority_order() {
    let dir = tempfile::tempdir().unwrap();
    for (seed, needle) in [
        ("01_bplist_utf8.textclipping", "Hello clipping"),
        ("02_bplist_rtf.textclipping", "Bold"),
        ("03_bplist_html.textclipping", "Hello HTML"),
        ("04_bplist_utf16_arabic.textclipping", "مرحبا"),
        ("05_bplist_macroman.textclipping", "élan"),
        ("06_xml_string.textclipping", "XML text"),
        ("07_xml_data_rtf.textclipping", "XML RTF"),
    ] {
        let input = dir.path().join(seed);
        fs::write(&input, seed_clipping(seed)).unwrap();
        let out = dir.path().join(format!("{seed}.txt"));
        convert(&input, &out, &opts(OutputFormat::PlainText), |_| {}).unwrap();
        let text = fs::read_to_string(&out).unwrap();
        assert!(text.contains(needle), "{seed}: {text}");
    }

    let rtf_over_utf8 = dir.path().join("02_bplist_rtf.textclipping");
    let txt = dir.path().join("prio.txt");
    convert(&rtf_over_utf8, &txt, &opts(OutputFormat::PlainText), |_| {}).unwrap();
    let content = fs::read_to_string(&txt).unwrap();
    assert!(
        content.contains("Bold") && !content.contains("Fallback"),
        "{content}"
    );

    let ignored = dir.path().join("06_xml_string.textclipping");
    let report = convert(
        &ignored,
        &dir.path().join("ign.docx"),
        &opts(OutputFormat::Docx),
        |_| {},
    )
    .unwrap();
    assert!(report
        .document
        .unwrap()
        .diagnostics
        .iter()
        .any(|d| d.message.contains("omitted: 1")),);

    let xml_array = br#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>public.url</key><array><string>https://example.invalid</string></array>
<key>public.utf8-plain-text</key><string>Kept</string>
<key>flag</key><true/>
</dict></plist>"#;
    let xml_path = dir.path().join("array.textClipping");
    fs::write(&xml_path, xml_array).unwrap();
    let out = dir.path().join("array.txt");
    convert(&xml_path, &out, &opts(OutputFormat::PlainText), |_| {}).unwrap();
    assert_eq!(fs::read_to_string(&out).unwrap().trim(), "Kept");

    let xml_bad_b64 = br#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict><key>public.rtf</key><data>QQ==QQ==</data></dict></plist>"#;
    let bad_path = dir.path().join("badb64.textClipping");
    fs::write(&bad_path, xml_bad_b64).unwrap();
    assert_refused(
        &bad_path,
        OutputFormat::PlainText,
        "malformed",
        "text-clipping-read",
    );

    let rsrc = |seed: &str| {
        let report = read_text_clipping_resource_fork(&seed_clipping(seed)).unwrap();
        clipping_text(&report.document)
    };
    assert!(rsrc("08_rsrc_utf8.textclipping").contains("مرحبا UTF-8"));
    let rsrc_rtf = rsrc("09_rsrc_rtf.textclipping");
    assert!(rsrc_rtf.contains("Rsrc RTF") && !rsrc_rtf.contains("fallback"));
    assert!(rsrc("10_rsrc_macroman.textclipping").contains("café"));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn empty_text_clipping_reports_resource_fork_unavailable_not_empty_input() {
    let dir = tempfile::tempdir().unwrap();
    let empty = dir.path().join("empty.textClipping");
    fs::write(&empty, b"").unwrap();
    let err = convert(
        &empty,
        &dir.path().join("empty.docx"),
        &opts(OutputFormat::Docx),
        |_| {},
    )
    .expect_err("resource fork unavailable");
    match err {
        IqlebError::DocumentRefused {
            code,
            stage,
            message,
            ..
        } => {
            assert_eq!((code, stage), ("unsupported-feature", "text-clipping-read"));
            assert!(
                message.contains("resource fork") && message.contains("macOS"),
                "{message}"
            );
        }
        other => panic!("{other:?}"),
    }
}
