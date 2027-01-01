use std::path::Path;

use iqleb_core::font::{
    read_collection, read_font, read_member, write_font, FontError, FontFormat, FontLimits,
};
use iqleb_core::{convert, ConvertOptions, IqlebError, OutputFormat, SheetSelector};

use super::support::{fixture, fixture_path, read_fixture, tables};

fn limits() -> FontLimits {
    FontLimits::default()
}

fn member(name: &str, index: usize) -> iqleb_core::font::Font {
    let bytes = fixture(name);
    let collection = read_collection(&bytes, &limits()).unwrap();
    read_member(&bytes, &collection, index, &limits()).unwrap()
}

fn convert_member(
    name: &str,
    extension: &str,
    selector: Option<SheetSelector>,
    to: OutputFormat,
    dir: &Path,
) -> Result<(std::path::PathBuf, iqleb_core::ConvertReport), IqlebError> {
    let input = dir.join(format!("in.{extension}"));
    std::fs::write(&input, fixture(name)).unwrap();
    let output = dir.join(format!("out.{}", to.extension()));
    let options = ConvertOptions {
        to,
        sheet: selector,
        ..ConvertOptions::default()
    };
    let report = convert(&input, &output, &options, |_| {})?;
    Ok((output, report))
}

fn note_kinds(report: &iqleb_core::ConvertReport) -> Vec<String> {
    report
        .note_details
        .iter()
        .map(|detail| detail.kind.code())
        .collect()
}

#[test]
fn eot_of_every_version_unwraps_to_the_tables_of_the_ttf_it_holds() {
    let expected = tables(&read_fixture("latin.ttf"));
    for name in ["latin.eot", "latin-xor.eot", "latin-v1.eot", "latin-v2.eot"] {
        assert_eq!(tables(&read_fixture(name)), expected, "{name}");
    }
    assert_eq!(
        tables(&read_fixture("cjk.eot")),
        tables(&read_fixture("cjk.ttf"))
    );
}

#[test]
fn eot_converts_to_a_standalone_ttf_byte_for_byte_and_to_the_web_wrappers() {
    let dir = tempfile::tempdir().unwrap();
    let (ttf, report) =
        convert_member("latin.eot", "eot", None, OutputFormat::Ttf, dir.path()).unwrap();
    assert_eq!(std::fs::read(ttf).unwrap(), fixture("latin.ttf"));
    assert!(report.notes.is_empty());
    for to in [OutputFormat::Woff, OutputFormat::Woff2] {
        let dir = tempfile::tempdir().unwrap();
        let (out, _) = convert_member("latin-xor.eot", "eot", None, to, dir.path()).unwrap();
        let (_, font) = read_font(&std::fs::read(out).unwrap(), &limits()).unwrap();
        assert_eq!(tables(&font), tables(&read_fixture("latin.ttf")));
    }
}

#[test]
fn eot_to_otf_is_refused_by_outline_and_mtx_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let error =
        convert_member("latin.eot", "eot", None, OutputFormat::Otf, dir.path()).unwrap_err();
    assert_eq!(error.kind(), "font-refused");
    let dir = tempfile::tempdir().unwrap();
    let error =
        convert_member("latin-mtx.eot", "eot", None, OutputFormat::Ttf, dir.path()).unwrap_err();
    assert_eq!(error.kind(), "font-refused");
    assert!(error.to_string().contains("MicroType Express"));
}

#[test]
fn eot_conversion_reports_what_the_ttf_cannot_hold_and_fail_on_loss_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let (_, report) =
        convert_member("latin-v2.eot", "eot", None, OutputFormat::Woff2, dir.path()).unwrap();
    assert_eq!(
        note_kinds(&report),
        ["fontBlocksDropped", "fontBlocksDropped"]
    );
    assert_eq!(
        report.notes[0],
        "Left out the font's EOT root strings: the output has no place for it."
    );
    let input = dir.path().join("in.eot");
    let options = ConvertOptions {
        to: OutputFormat::Ttf,
        fail_on_loss: true,
        ..ConvertOptions::default()
    };
    let output = dir.path().join("strict.ttf");
    let error = convert(&input, &output, &options, |_| {}).unwrap_err();
    assert_eq!(error.kind(), "fidelity-loss");
    assert!(!output.exists());
}

#[test]
fn every_member_of_a_ttc_is_a_complete_font_with_the_shared_tables_duplicated() {
    let bytes = fixture("cjk-pair.ttc");
    let collection = read_collection(&bytes, &limits()).unwrap();
    assert_eq!(collection.len(), 2);
    let regular = member("cjk-pair.ttc", 0);
    let bold = member("cjk-pair.ttc", 1);
    let source = read_fixture("cjk.ttf");
    for tag in [b"glyf", b"loca", b"hmtx", b"cmap", b"maxp", b"hhea"] {
        assert_eq!(regular.table(tag), source.table(tag));
    }
    for tag in [b"glyf", b"loca", b"hmtx", b"cmap", b"maxp"] {
        assert_eq!(regular.table(tag), bold.table(tag));
        assert!(regular.table(tag).is_some());
    }
    assert_ne!(regular.table(b"name"), bold.table(b"name"));
    for font in [&regular, &bold] {
        let ttf = write_font(font, FontFormat::Ttf).unwrap();
        let again = read_font(&ttf, &limits()).unwrap().1;
        for table in &font.tables {
            if &table.tag != b"head" {
                assert_eq!(again.table(&table.tag), Some(table.data.as_slice()));
            }
        }
    }
}

#[test]
fn an_otc_unpacks_cff_members_and_a_mixed_collection_refuses_per_member() {
    for index in 0..2 {
        let font = member("cff-pair.otc", index);
        assert!(font.is_cff());
        assert!(write_font(&font, FontFormat::Otf).is_ok());
    }
    let mixed = fixture("mixed.ttc");
    let collection = read_collection(&mixed, &limits()).unwrap();
    assert_eq!(collection.len(), 3);
    let cff = read_member(&mixed, &collection, 2, &limits()).unwrap();
    assert!(matches!(
        write_font(&cff, FontFormat::Ttf),
        Err(FontError::Refused(refusal)) if refusal.code == "font-outline-mismatch"
    ));
    assert!(write_font(&cff, FontFormat::Otf).is_ok());
}

#[test]
fn a_ttc_converts_the_selected_member_and_names_the_count_when_none_is_selected() {
    let dir = tempfile::tempdir().unwrap();
    let (out, report) = convert_member(
        "cjk-pair.ttc",
        "ttc",
        Some(SheetSelector::Index(1)),
        OutputFormat::Ttf,
        dir.path(),
    )
    .unwrap();
    assert_eq!(
        std::fs::read(out).unwrap(),
        write_font(&member("cjk-pair.ttc", 1), FontFormat::Ttf).unwrap()
    );
    assert!(report.notes.is_empty());
    let dir = tempfile::tempdir().unwrap();
    let (out, report) =
        convert_member("cjk-pair.ttc", "ttc", None, OutputFormat::Ttf, dir.path()).unwrap();
    assert_eq!(
        std::fs::read(out).unwrap(),
        write_font(&member("cjk-pair.ttc", 0), FontFormat::Ttf).unwrap()
    );
    assert_eq!(note_kinds(&report), ["fontMemberChosen"]);
    assert_eq!(report.note_details[0].count, Some(2));
}

#[test]
fn a_member_selector_outside_the_collection_or_a_name_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let error = convert_member(
        "cjk-pair.ttc",
        "ttc",
        Some(SheetSelector::Index(2)),
        OutputFormat::Ttf,
        dir.path(),
    )
    .unwrap_err();
    assert!(matches!(
        error,
        IqlebError::FrameIndexOutOfRange {
            index: 2,
            count: 2,
            ..
        }
    ));
    let error = convert_member(
        "cjk-pair.ttc",
        "ttc",
        Some(SheetSelector::Name("bold".into())),
        OutputFormat::Ttf,
        dir.path(),
    )
    .unwrap_err();
    assert!(matches!(error, IqlebError::InvalidPageSelector { .. }));
}

#[test]
fn an_outline_mismatch_fails_that_member_alone() {
    let dir = tempfile::tempdir().unwrap();
    let ok = convert_member(
        "mixed.ttc",
        "ttc",
        Some(SheetSelector::Index(1)),
        OutputFormat::Ttf,
        dir.path(),
    );
    assert!(ok.is_ok());
    let error = convert_member(
        "mixed.ttc",
        "ttc",
        Some(SheetSelector::Index(2)),
        OutputFormat::Ttf,
        dir.path(),
    )
    .unwrap_err();
    assert_eq!(error.kind(), "font-refused");
}

#[test]
fn a_ttf_file_that_holds_a_collection_still_names_the_extension_to_use() {
    let dir = tempfile::tempdir().unwrap();
    let error =
        convert_member("cjk-pair.ttc", "ttf", None, OutputFormat::Woff2, dir.path()).unwrap_err();
    assert_eq!(error.kind(), "font-refused");
    assert!(error.to_string().contains(".ttc"));
}

#[test]
fn a_plain_font_named_like_a_container_converts_by_its_content() {
    for (name, extension) in [
        ("latin.ttf", "ttc"),
        ("latin.ttf", "otc"),
        ("latin.ttf", "eot"),
        ("latin.eot", "ttc"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (out, report) =
            convert_member(name, extension, None, OutputFormat::Ttf, dir.path()).unwrap();
        assert_eq!(std::fs::read(out).unwrap(), fixture("latin.ttf"));
        assert!(report.notes.is_empty());
    }
}

#[test]
fn a_plain_font_named_ttc_counts_as_one_member_and_is_inspected_as_a_font() {
    let dir = tempfile::tempdir().unwrap();
    let convert_page = |index| {
        convert_member(
            "latin.ttf",
            "ttc",
            Some(SheetSelector::Index(index)),
            OutputFormat::Ttf,
            dir.path(),
        )
    };
    assert!(convert_page(0).is_ok());
    assert!(matches!(
        convert_page(1),
        Err(IqlebError::FrameIndexOutOfRange {
            index: 1,
            count: 1,
            ..
        })
    ));
    let input = dir.path().join("in.ttc");
    assert_eq!(iqleb_core::font::member_count(&input).unwrap(), 1);
    let info = iqleb_core::inspect_collection(&input)
        .unwrap()
        .font
        .unwrap();
    assert_eq!(info.format, "ttf");
    assert_eq!(info.members, None);
}

#[test]
fn a_file_that_holds_no_font_is_still_refused_under_a_container_name() {
    let dir = tempfile::tempdir().unwrap();
    for (extension, reason) in [
        ("ttc", "not a font collection"),
        ("eot", "unknown EOT version"),
    ] {
        let input = dir.path().join(format!("in.{extension}"));
        std::fs::write(&input, "this is a line of plain text, not a font").unwrap();
        let output = dir.path().join("out.ttf");
        let options = ConvertOptions {
            to: OutputFormat::Ttf,
            ..ConvertOptions::default()
        };
        let error = convert(&input, &output, &options, |_| {}).unwrap_err();
        assert!(error.to_string().contains(reason), "{error}");
    }
}

#[test]
fn the_fixtures_exist() {
    for name in [
        "latin.eot",
        "latin-xor.eot",
        "latin-v1.eot",
        "latin-v2.eot",
        "latin-mtx.eot",
        "cjk.eot",
        "cjk-pair.ttc",
        "cff-pair.otc",
        "mixed.ttc",
    ] {
        assert!(fixture_path(name).is_file(), "{name}");
    }
}
