use super::pdf_import_support::{first_page_text, import_built};

const LINK_CONTENT: &str = "BT /F1 12 Tf 72 720 Td (Visit example.com) Tj ET";

const LINK_ANNOTATION: &str = "<< /Type /Annot /Subtype /Link /Rect [72 715 200 735] /Border [0 0 0] /A << /S /URI /URI (https://example.com/) >> >>";

fn built_pdf(
    content: &str,
    catalog_extra: &str,
    page_extra: &str,
    extra_objects: &[&str],
    trailer_extra: &str,
) -> Vec<u8> {
    let mut objects = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {catalog_extra} >>"),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> {page_extra} >>"
        ),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
    ];
    objects.extend(extra_objects.iter().map(|object| (*object).to_owned()));
    let mut bytes = String::from("%PDF-1.4\n");
    for (index, body) in objects.iter().enumerate() {
        bytes += &format!("{} 0 obj\n{body}\nendobj\n", index + 1);
    }
    bytes += &format!(
        "trailer\n<< /Size {} /Root 1 0 R {trailer_extra} >>\n%%EOF\n",
        objects.len() + 1
    );
    bytes.into_bytes()
}

const ACTIONS: [(&str, &str); 6] = [
    ("<< /S /Launch /F (calc.exe) >>", "active-content"),
    (
        "<< /S /JavaScript /JS (app.alert\\(1\\)) >>",
        "active-content",
    ),
    (
        "<< /S /GoToR /F (other.pdf) /D [0 /Fit] >>",
        "external-resource",
    ),
    (
        "<< /S /SubmitForm /F (https://example.com/) >>",
        "external-resource",
    ),
    ("<< /S /ImportData /F (data.fdf) >>", "external-resource"),
    (
        "<< /Type /Filespec /F (payload.exe) >>",
        "external-resource",
    ),
];

#[test]
fn uri_link_annotation_imports_with_its_text_and_its_inert_target() {
    let report = import_built(built_pdf(
        LINK_CONTENT,
        "",
        "/Annots [6 0 R]",
        &[LINK_ANNOTATION],
        "",
    ))
    .expect("link PDF imports");
    assert_eq!(first_page_text(&report), "Visit example.com");
    assert!(format!("{:?}", report.document).contains("https://example.com/"));
}

#[test]
fn uri_actions_in_the_catalog_and_escaped_uri_names_are_inert() {
    for (catalog, annotation) in [
        (
            "/OpenAction << /S /URI /URI (https://example.com/) >>",
            LINK_ANNOTATION,
        ),
        (
            "",
            "<< /Type /Annot /Subtype /Link /A << /S /#55RI /#55RI (https://example.com/) >> >>",
        ),
    ] {
        let report = import_built(built_pdf(
            LINK_CONTENT,
            catalog,
            "/Annots [6 0 R]",
            &[annotation],
            "",
        ))
        .expect("inert URI PDF imports");
        assert_eq!(first_page_text(&report), "Visit example.com");
    }
}

const FILESPEC: &str = "<< /Type /Filespec /F (notes.txt) /UF (notes.txt) /EF << /F 7 0 R >> >>";

const ATTACHED: &str = "<< /Type /EmbeddedFile /Length 13 >>\nstream\nattached text\nendstream";

const ATTACHMENT_CONTENT: &str = "BT /F1 12 Tf 72 720 Td (This page has an attached file) Tj ET";

fn attachment_warnings(report: &iqleb_core::rich_content::PdfImportReport) -> Vec<String> {
    report
        .document
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.construct == "embedded file attachment")
        .map(|diagnostic| diagnostic.message.clone())
        .collect()
}

fn assert_attachment_imports(bytes: Vec<u8>, count: &str) {
    let report = import_built(bytes).expect("embedded attachment imports");
    assert_eq!(first_page_text(&report), "This page has an attached file");
    let warnings = attachment_warnings(&report);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains(count), "{warnings:?}");
    assert!(warnings[0].contains("not read"), "{warnings:?}");
}

#[test]
fn name_tree_attachment_imports_with_a_warning() {
    assert_attachment_imports(
        built_pdf(
            ATTACHMENT_CONTENT,
            "/Names << /EmbeddedFiles << /Names [(notes.txt) 6 0 R] >> >>",
            "",
            &[FILESPEC, ATTACHED],
            "",
        ),
        "1 ",
    );
}

#[test]
fn file_attachment_annotation_imports_with_a_warning() {
    assert_attachment_imports(
        built_pdf(
            ATTACHMENT_CONTENT,
            "",
            "/Annots [8 0 R]",
            &[
                FILESPEC,
                ATTACHED,
                "<< /Type /Annot /Subtype /FileAttachment /Rect [0 0 10 10] /FS 6 0 R >>",
            ],
            "",
        ),
        "1 ",
    );
}

#[test]
fn associated_files_array_attachment_imports_with_a_warning() {
    assert_attachment_imports(
        built_pdf(
            ATTACHMENT_CONTENT,
            "/AF [6 0 R]",
            "",
            &[FILESPEC, ATTACHED],
            "",
        ),
        "1 ",
    );
}

#[test]
fn attachment_stream_is_never_decoded() {
    let bomb = "<< /Type /EmbeddedFile /Filter /FlateDecode /Length 4294967296 >>\nstream\nnot deflate\nendstream";
    assert_attachment_imports(
        built_pdf(ATTACHMENT_CONTENT, "/AF [6 0 R]", "", &[FILESPEC, bomb], ""),
        "1 ",
    );
}

#[test]
fn twenty_thousand_attachments_import_in_linear_time() {
    let mut objects = Vec::new();
    let mut names = String::new();
    for index in 0..20_000 {
        let filespec = 6 + index * 2;
        names += &format!("(f{index}) {filespec} 0 R ");
        objects.push(format!(
            "<< /Type /Filespec /F (f{index}) /EF << /F {} 0 R >> >>",
            filespec + 1
        ));
        objects.push(ATTACHED.to_owned());
    }
    let objects: Vec<&str> = objects.iter().map(String::as_str).collect();
    let started = std::time::Instant::now();
    assert_attachment_imports(
        built_pdf(ATTACHMENT_CONTENT, &names_catalog(&names), "", &objects, ""),
        "20000",
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(30));
}

#[test]
fn repeated_attachment_slot_keys_scan_in_linear_time() {
    for key in ["/FS", "/AF"] {
        let annotation = format!(
            "<< /Type /Annot {} /Subtype /Text >>",
            format!("{key} 3 0 R ").repeat(20_000)
        );
        let started = std::time::Instant::now();
        import_built(built_pdf(
            ATTACHMENT_CONTENT,
            "/Names 6 0 R",
            "",
            &[annotation.as_str()],
            "",
        ))
        .expect("repeated slot keys import");
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "{key}"
        );
    }
}

#[test]
fn external_file_specifications_stay_refused() {
    let url = "<< /Type /Filespec /FS /URL /F (https://example.com/a) /EF << /F 7 0 R >> >>";
    let windows = "<< /Type /Filespec /F (a.exe) /Win << /F (a.exe) >> /EF << /F 7 0 R >> >>";
    let escaped = "<< /Type /Filespec /FS /#55RL /F (https://example.com/a) /EF << /F 7 0 R >> >>";
    let bare = "<< /Type /Filespec /F (a.exe) >>";
    for filespec in [url, windows, escaped, bare] {
        assert_external_refusal("/AF [6 0 R]", "", &[filespec, ATTACHED], filespec);
    }
}

#[test]
fn attachment_reached_by_an_action_stays_refused() {
    for action in [
        "<< /S /Launch /F 6 0 R >>",
        "<< /S /GoToR /F 6 0 R /D [0 /Fit] >>",
        "<< /S /ImportData /F 6 0 R >>",
        "<< /S /SubmitForm /F 6 0 R >>",
        "<< /S /Thread /F 6 0 R /D 0 >>",
        "<< /S /Movie /F 6 0 R >>",
        "6 0 R",
    ] {
        for (catalog, annotation) in [
            (format!("/OpenAction {action}"), None),
            (
                String::new(),
                Some(format!(
                    "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A {action} >>"
                )),
            ),
        ] {
            let catalog =
                format!("/Names << /EmbeddedFiles << /Names [(notes.txt) 6 0 R] >> >> {catalog}");
            let annots = annotation.as_deref().unwrap_or("");
            let page = if annots.is_empty() {
                ""
            } else {
                "/Annots [8 0 R]"
            };
            let mut extra = vec![FILESPEC, ATTACHED];
            extra.extend(annotation.as_deref());
            let error = import_built(built_pdf(ATTACHMENT_CONTENT, &catalog, page, &extra, ""))
                .expect_err("an action reaching the attachment is refused");
            assert!(
                matches!(error.as_str(), "external-resource" | "active-content"),
                "{action}: {error}"
            );
        }
    }
}

#[test]
fn page_text_mentioning_action_or_encryption_names_imports() {
    for text in [
        "Use the /URI key for links",
        "The trailer /Encrypt entry marks protected files.",
        "(/Launch) /JavaScript /GoToR /SubmitForm /ImportData /Filespec",
    ] {
        let escaped = text.replace('(', "\\(").replace(')', "\\)");
        let content = format!("BT /F1 12 Tf 72 720 Td ({escaped}) Tj ET");
        let report = import_built(built_pdf(&content, "", "", &[], "")).expect("text PDF imports");
        assert_eq!(first_page_text(&report), text);
    }
}

#[test]
fn action_names_inside_dictionary_strings_and_comments_are_not_refused() {
    let annotation = "<< /Type /Annot /Subtype /Text /Contents (/Launch /JavaScript /Encrypt) /T <2F4C61756E6368> % /GoToR\n >>";
    let report = import_built(built_pdf(
        LINK_CONTENT,
        "",
        "/Annots [6 0 R]",
        &[annotation],
        "",
    ))
    .expect("string-only mentions import");
    assert_eq!(first_page_text(&report), "Visit example.com");
}

#[test]
fn trailer_encrypt_entry_is_refused_as_encrypted() {
    let error = import_built(built_pdf(LINK_CONTENT, "", "", &[], "/Encrypt 9 0 R"))
        .expect_err("trailer /Encrypt refuses");
    assert_eq!(error, "encrypted");
}

#[test]
fn escaped_trailer_and_xref_stream_encrypt_entries_refuse() {
    let error = import_built(built_pdf(LINK_CONTENT, "", "", &[], "/Encr#79pt 9 0 R"))
        .expect_err("escaped trailer /Encrypt refuses");
    assert_eq!(error, "encrypted");
    let xref_stream = "<< /Type /XRef /Encrypt 9 0 R /Length 0 >>\nstream\n\nendstream";
    let error = import_built(built_pdf(LINK_CONTENT, "", "", &[xref_stream], ""))
        .expect_err("xref stream /Encrypt refuses");
    assert_eq!(error, "encrypted");
}

#[test]
fn active_and_external_actions_refuse_wherever_they_sit() {
    for (action, expected) in ACTIONS {
        let annotation_a = format!("<< /Type /Annot /Subtype /Link /A {action} >>");
        let annotation_aa = format!("<< /Type /Annot /Subtype /Widget /AA << /E {action} >> >>");
        let catalog_open = format!("/OpenAction {action}");
        let catalog_aa = format!("/AA << /WC {action} >>");
        let unreferenced = [action];
        let cases: [(&str, &str, &[&str]); 5] = [
            ("", "/Annots [6 0 R]", &[annotation_a.as_str()]),
            ("", "/Annots [6 0 R]", &[annotation_aa.as_str()]),
            (catalog_open.as_str(), "", &[]),
            (catalog_aa.as_str(), "", &[]),
            ("", "", &unreferenced),
        ];
        for (index, (catalog, page, extra)) in cases.into_iter().enumerate() {
            let error = import_built(built_pdf(LINK_CONTENT, catalog, page, extra, ""))
                .expect_err("action refuses");
            assert_eq!(error, expected, "{action} placement {index}");
        }
    }
}

#[test]
fn escaped_action_names_and_keys_refuse() {
    for (action, expected) in [
        ("<< /S /J#61vaScript /JS (x) >>", "active-content"),
        ("<< /S /Laun#63h /F (calc.exe) >>", "active-content"),
        ("<< /S /GoT#6fR /F (other.pdf) >>", "external-resource"),
        ("<< /S /Other /#4AS (app.alert\\(1\\)) >>", "active-content"),
    ] {
        let catalog = format!("/OpenAction {action}");
        let error = import_built(built_pdf(LINK_CONTENT, &catalog, "", &[], ""))
            .expect_err("escaped action refuses");
        assert_eq!(error, expected, "{action}");
    }
}

const INLINE_FILESPEC: &str =
    "<< /Type /Filespec /F (notes.txt) /UF (notes.txt) /EF << /F 6 0 R >> >>";

fn names_catalog(entries: &str) -> String {
    format!("/Names << /EmbeddedFiles << /Names [{entries}] >> >>")
}

fn assert_inline_refused(catalog: &str, page: &str, extra: &[&str], context: &str) {
    let mut objects = vec![ATTACHED];
    objects.extend(extra);
    import_built(built_pdf(ATTACHMENT_CONTENT, catalog, page, &objects, "")).expect_err(context);
}

#[test]
fn inline_attachments_in_every_slot_and_tree_shape_import() {
    let two = format!("(a) {INLINE_FILESPEC} (b) {INLINE_FILESPEC}");
    let mixed = format!("(a) {INLINE_FILESPEC} (b) 7 0 R");
    let tree = format!(
        "/Names << /EmbeddedFiles << /Kids [ << /Limits [(a) (b)] /Names [{two}] >> << /Kids [ << /Names [(c) {INLINE_FILESPEC}] >> ] >> ] >> >>"
    );
    let indirect = FILESPEC.replace("7 0 R", "6 0 R");
    for (catalog, count, extra) in [
        (
            names_catalog(&format!("(notes.txt) {INLINE_FILESPEC}")),
            "1 ",
            vec![ATTACHED],
        ),
        (names_catalog(&two), "2 ", vec![ATTACHED]),
        (
            names_catalog(&mixed),
            "2 ",
            vec![ATTACHED, indirect.as_str()],
        ),
        (tree, "3 ", vec![ATTACHED]),
        (
            format!("/AF [{INLINE_FILESPEC} {INLINE_FILESPEC}]"),
            "2 ",
            vec![ATTACHED],
        ),
        (format!("/AF {INLINE_FILESPEC}"), "1 ", vec![ATTACHED]),
        (
            format!("{} /AF [{INLINE_FILESPEC}]", names_catalog(&two)),
            "3 ",
            vec![ATTACHED],
        ),
    ] {
        assert_attachment_imports(
            built_pdf(ATTACHMENT_CONTENT, &catalog, "", &extra, ""),
            count,
        );
    }
}

#[test]
fn inline_annotation_attachments_import_beside_other_dictionaries() {
    let annotations = [
        format!("<< /Type /Annot /Subtype /FileAttachment /Rect [0 0 10 10] /FS {INLINE_FILESPEC} >>"),
        format!("<< /Type /Annot /Subtype /FileAttachment /FS {INLINE_FILESPEC} /BS << /W 1 >> /Rect [0 0 1 1] >>"),
        format!("<< /Subtype /FileAttachment /Border << /W 1 >> /FS {INLINE_FILESPEC} >>"),
    ];
    for annotation in annotations {
        assert_attachment_imports(
            built_pdf(
                ATTACHMENT_CONTENT,
                "",
                "/Annots [7 0 R]",
                &[ATTACHED, annotation.as_str()],
                "",
            ),
            "1 ",
        );
    }
}

#[test]
fn inline_external_file_specifications_stay_refused() {
    let external = [
        "<< /Type /Filespec /FS /URL /F (https://example.com/a) /EF << /F 6 0 R >> >>",
        "<< /Type /Filespec /FS /#55RL /F (https://example.com/a) /EF << /F 6 0 R >> >>",
        "<< /Type /Filespec /FS (URL) /F (a.txt) /EF << /F 6 0 R >> >>",
        "<< /Type /Filespec /F (a.exe) /Win << /F (a.exe) >> /EF << /F 6 0 R >> >>",
        "<< /Type /Filespec /F (a.exe) /Unix (/bin/sh) /EF << /F 6 0 R >> >>",
        "<< /Type /Filespec /F (a.exe) >>",
        "<< /Type /Filespec /F (a.exe) /EF << >> /DOS (a.exe) >>",
        "<< /Type /#46ilespec /F (a.exe) >>",
    ];
    for filespec in external {
        assert_inline_refused(
            &names_catalog(&format!("(a) {filespec}")),
            "",
            &[],
            filespec,
        );
        assert_inline_refused(&format!("/AF [{filespec}]"), "", &[], filespec);
        let annotation =
            format!("<< /Type /Annot /Subtype /FileAttachment /Rect [0 0 1 1] /FS {filespec} >>");
        assert_inline_refused("", "/Annots [7 0 R]", &[annotation.as_str()], filespec);
    }
}

#[test]
fn inline_file_specifications_outside_attachment_slots_stay_refused() {
    let nested_external =
        "<< /Type /Filespec /F (a.txt) /EF << /F 6 0 R >> /CI << /Type /Filespec /F (a.exe) >> >>";
    let cases = [
        format!("/Other {INLINE_FILESPEC}"),
        format!("/Other [{INLINE_FILESPEC}]"),
        format!("/Other << /AF [{INLINE_FILESPEC}] >>"),
        format!("/Other << /FS {INLINE_FILESPEC} >>"),
        format!("/OpenAction << /F {INLINE_FILESPEC} >>"),
        format!("/OpenAction {INLINE_FILESPEC}"),
        names_catalog(&format!("(a) {nested_external}")),
        names_catalog("(a) << /Kind /Filespec /F (a.txt) /EF << /F 6 0 R >> >>"),
        format!("/AF [{nested_external}]"),
        format!("/AF [{INLINE_FILESPEC} << /Type /Filespec /F (a.exe) >>]"),
    ];
    for catalog in cases {
        assert_inline_refused(&catalog, "", &[], &catalog);
    }
    for annotation in [
        format!("<< /Type /Annot /Subtype /Text /FS {INLINE_FILESPEC} >>"),
        format!("<< /Type /Annot /Subtype /Link /A {INLINE_FILESPEC} >>"),
        format!("<< /Type /Annot /Subtype /FileAttachment /Other << /FS {INLINE_FILESPEC} >> >>"),
        format!("<< /Type /Annot /Subtype /FileAttachment /FS {nested_external} >>"),
    ] {
        assert_inline_refused("", "/Annots [7 0 R]", &[annotation.as_str()], &annotation);
    }
}

#[test]
fn actions_naming_an_inline_file_specification_stay_refused() {
    for action in [
        "<< /S /Launch /F {F} >>",
        "<< /S /GoToR /F {F} /D [0 /Fit] >>",
        "<< /S /GoToE /F {F} >>",
        "<< /S /ImportData /F {F} >>",
        "<< /S /SubmitForm /F {F} >>",
        "<< /S /Launch /Win << /F {F} >> >>",
    ] {
        let action = action.replace("{F}", INLINE_FILESPEC);
        let attached = names_catalog(&format!("(a) {INLINE_FILESPEC}"));
        let catalog = format!("{attached} /OpenAction {action}");
        let error = import_built(built_pdf(ATTACHMENT_CONTENT, &catalog, "", &[ATTACHED], ""))
            .expect_err("an action naming an inline file specification is refused");
        assert!(
            matches!(error.as_str(), "external-resource" | "active-content"),
            "{action}: {error}"
        );
    }
}

fn assert_external_refusal(catalog: &str, page: &str, extra: &[&str], context: &str) {
    let error =
        import_built(built_pdf(ATTACHMENT_CONTENT, catalog, page, extra, "")).expect_err(context);
    assert_eq!(error, "external-resource", "{context}");
}

#[test]
fn unterminated_inline_file_specification_is_refused_as_external() {
    for entries in [
        "/F (evil.exe)",
        "/F (a.exe) /Unix (/bin/sh)",
        "/F (a.exe) /Win (c:/a.exe)",
        "/F (a.exe) /Mac (a.exe)",
        "/FS /URL /F (http://evil.example/x)",
    ] {
        let open = format!("/S /Foo << /Type /Filespec {entries} /X << << ");
        assert_external_refusal("", "", &[ATTACHED, &open], entries);
        assert_external_refusal(&open, "", &[ATTACHED], entries);
        let leaf = format!(
            "/Names << /EmbeddedFiles << /Kids [ << /Names [ (a) << /Type /Filespec {entries} /X << << ] >> ] >> >> >>"
        );
        assert_external_refusal(&leaf, "", &[ATTACHED], entries);
        let stream = format!(
            "<< /Length 3 /S /Foo << /Type /Filespec {entries} /X << << >>\nstream\nabc\nendstream"
        );
        assert_external_refusal("", "", &[ATTACHED, &stream], entries);
    }
    let with_data =
        "/S /Foo << /Type /Filespec /F (a.txt) /EF << /F 6 0 R >> /Win (c:/a.exe) /X << << ";
    assert_inline_refused(with_data, "", &[], with_data);
    for object in [
        "<< /Type /Filespec /F (a.exe) ",
        "<< /Type /Filespec /F (a.exe) /X << << ",
    ] {
        assert_inline_refused("", "", &[object], object);
    }
}

#[test]
fn a_stray_token_does_not_hide_an_external_key_in_a_file_specification() {
    let hidden = [
        "<< /Type /Filespec /F (a) /EF << /F 6 0 R >> 1 /Win (c:/a.exe) 2 >>",
        "<< /Type /Filespec /F (a) /EF << /F 6 0 R >> 1 /Unix (/bin/sh) 2 >>",
        "<< /Type /Filespec /F (a) /EF << /F 6 0 R >> 1 /FS /URL 2 >>",
        "<< /Type /Filespec /F (a) /EF << /F 6 0 R >> 1 2 /Mac (a) 3 >>",
        "<< /Type /Filespec /F (a) /EF << /F 6 0 R >> 1 2 >>",
        "<< /Type /Filespec /F (a) 1 /EF << /F 6 0 R >> >>",
        "<< /Type /Filespec /F (a) /EF << /F 6 0 R >> /DOS (a.exe) >>",
    ];
    for filespec in hidden {
        assert_external_refusal(
            &names_catalog(&format!("(a) {filespec}")),
            "",
            &[ATTACHED],
            filespec,
        );
        assert_external_refusal(&format!("/AF [{filespec}]"), "", &[ATTACHED], filespec);
        let annotation =
            format!("<< /Type /Annot /Subtype /FileAttachment /Rect [0 0 1 1] /FS {filespec} >>");
        assert_external_refusal(
            "",
            "/Annots [7 0 R]",
            &[ATTACHED, annotation.as_str()],
            filespec,
        );
        let indirect = filespec.replace("6 0 R", "7 0 R");
        assert_external_refusal("/AF [6 0 R]", "", &[indirect.as_str(), ATTACHED], filespec);
    }
}

#[test]
fn an_inline_file_specification_with_an_escaped_type_key_is_refused() {
    let filespec = "<< /T#79pe /Filespec /F (a.txt) /EF << /F 6 0 R >> >>";
    assert_external_refusal(
        &names_catalog(&format!("(a) {filespec}")),
        "",
        &[ATTACHED],
        filespec,
    );
}

#[test]
fn a_file_specification_without_embedded_data_or_with_a_file_system_is_refused() {
    for filespec in [
        "<< /Type /Filespec /F (a.txt) /EF << >> >>",
        "<< /Type /Filespec /F (a.txt) /EF (data) >>",
        "<< /Type /Filespec /F (a.txt) /EF 5 >>",
        "<< /Type /Filespec /F (a.txt) /EF << /F (x) >> >>",
        "<< /Type /Filespec /F (a.txt) /EF << /F 6 0 R >> /FS /Foo >>",
        "<< /Type /Filespec /F (a.txt) /EF << /F 6 0 R >> /FS (URL) >>",
        "<< /Type /Filespec /F (a.txt) /EF << /F 6 0 R >> /Mac (a.txt) >>",
        "<< /Type /Filespec /F (a.txt) /EF << /F 6 0 R >> /DOS (a.txt) >>",
        "<< /Type /Fil#65spec /F (a.txt) /EF << /F 6 0 R >> >>",
    ] {
        assert_external_refusal(
            &names_catalog(&format!("(a) {filespec}")),
            "",
            &[ATTACHED],
            filespec,
        );
        let indirect = filespec.replace("6 0 R", "7 0 R");
        assert_external_refusal("/AF [6 0 R]", "", &[indirect.as_str(), ATTACHED], filespec);
    }
}

#[test]
fn annotations_written_inline_in_the_page_annots_array_import() {
    let direct = "/Annots [ << /Type /Annot /Subtype /FileAttachment /Rect [0 0 1 1] /FS 6 0 R >> << /Type /Annot /Subtype /Text /Rect [0 0 1 1] >> ]";
    assert_attachment_imports(
        built_pdf(ATTACHMENT_CONTENT, "", direct, &[FILESPEC, ATTACHED], ""),
        "1 ",
    );
    let inline = format!(
        "/Annots [ << /Subtype /FileAttachment /Rect [0 0 1 1] /FS {INLINE_FILESPEC} >> << /Subtype /FileAttachment /Rect [0 0 1 1] /FS {INLINE_FILESPEC} >> ]"
    );
    assert_attachment_imports(
        built_pdf(ATTACHMENT_CONTENT, "", &inline, &[ATTACHED], ""),
        "2 ",
    );
}

#[test]
fn file_specifications_in_misplaced_inline_annotations_stay_refused() {
    for page in [
        "/Annots [ << /Subtype /Text /FS 6 0 R >> ]",
        "/Annots [ << /Subtype /FileAttachment /Other << /FS 6 0 R >> >> ]",
        "/Other << /Annots [ << /Subtype /FileAttachment /FS 6 0 R >> ] >>",
    ] {
        assert_external_refusal("", page, &[FILESPEC, ATTACHED], page);
    }
}

#[test]
fn many_inline_annotations_scan_in_linear_time() {
    let annotations = "<< /Subtype /Text /FS 3 0 R /AF 3 0 R >> ".repeat(20_000);
    let started = std::time::Instant::now();
    import_built(built_pdf(
        ATTACHMENT_CONTENT,
        "",
        &format!("/Annots [ {annotations} ]"),
        &[],
        "",
    ))
    .expect("inline annotations import");
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
}

#[test]
fn an_ef_reference_is_not_resolved_and_file_names_are_labels() {
    for filespec in [
        "<< /Type /Filespec /F (a.txt) /EF << /F 99 0 R >> >>",
        "<< /Type /Filespec /F (a.txt) /EF << /F 6 0 R >> >>",
        "<< /Type /Filespec /F (http://example.invalid/a) /UF (/etc/passwd) /EF << /F 99 0 R >> >>",
        "<< /Type /Filespec /F (\\\\host\\share\\a.txt) /EF << /F 99 0 R >> >>",
    ] {
        assert_attachment_imports(
            built_pdf(
                ATTACHMENT_CONTENT,
                &names_catalog(&format!("(a) {filespec}")),
                "",
                &[ATTACHED],
                "",
            ),
            "1 ",
        );
    }
}
