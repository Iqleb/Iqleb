use crate::common::packages::zip_part as part;
use iqleb_core::rich_content::{read_markdown, write_docx};
use iqleb_core::OutputFormat;

use super::common::{convert_to, inspect, write_file};

fn application(xml: &str) -> &str {
    let start = xml.find("<Application>").expect("Application element") + "<Application>".len();
    &xml[start..start + xml[start..].find('<').unwrap()]
}

fn workbook(csv: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("test directory");
    let xlsx = convert_to(&write_file(dir.path(), "t.csv", csv), OutputFormat::Xlsx);
    (dir, xlsx)
}

#[test]
fn the_workbook_does_not_claim_to_be_made_by_excel() {
    let (_dir, xlsx) = workbook("a,b\n1,2\n");
    let app = part(&xlsx, "docProps/app.xml");
    assert!(!app.contains("Microsoft Excel"), "{app}");
    assert!(!app.contains("AppVersion"), "{app}");
}

#[test]
fn the_workbook_names_itself_as_the_docx_writer_does() {
    let dir = tempfile::tempdir().expect("test directory");
    let docx = dir.path().join("h.docx");
    write_docx(&read_markdown("# h\n").expect("read").document, &docx).expect("write docx");
    let (_xlsx_dir, xlsx) = workbook("a,b\n1,2\n");
    assert_eq!(
        application(&part(&xlsx, "docProps/app.xml")),
        application(&part(&docx, "docProps/app.xml"))
    );
    assert_eq!(application(&part(&xlsx, "docProps/app.xml")), "Iqleb");
}

#[test]
fn the_core_properties_carry_no_author_and_the_fixed_time() {
    let (_dir, xlsx) = workbook("a,b\n1,2\n");
    let core = part(&xlsx, "docProps/core.xml");
    assert!(core.contains("<dc:creator></dc:creator>"), "{core}");
    assert!(
        core.contains("<cp:lastModifiedBy></cp:lastModifiedBy>"),
        "{core}"
    );
    assert_eq!(core.matches("1980-01-01T00:00:00Z").count(), 2, "{core}");
}

#[test]
fn neighbouring_shapes_keep_the_producer_and_read_back() {
    let shapes = [
        "a\n",
        "a,b\n",
        "a,b\n1,2\n3,4\n",
        "a,b\n\"x & <y>\",2.5\n,\n",
        "d,t\n2024-01-02,2024-01-02 03:04:05\n",
    ];
    for csv in shapes {
        let (_dir, xlsx) = workbook(csv);
        let app = part(&xlsx, "docProps/app.xml");
        assert_eq!(application(&app), "Iqleb", "{csv:?}");
        assert!(!app.contains("AppVersion"), "{csv:?}");
        assert_eq!(
            inspect(&xlsx).columns.len(),
            csv.lines().next().unwrap().split(',').count()
        );
    }
}
