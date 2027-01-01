use super::inflated::{check_cached, Cache};
use super::parts::related_parts_of;
use super::*;
use crate::test_support::Lcg;
use std::sync::Mutex;

fn seeded_xlsx_family_member(dir: &Path, seed: u64, count: usize) -> PathBuf {
    let mut random = Lcg(seed);
    let path = dir.join(format!("family-{count}.xlsx"));
    let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    let mut sheets = String::new();
    let mut rels = String::new();
    for index in 1..=count {
        sheets.push_str(&format!(
            r#"<sheet name="S{index}" sheetId="{index}" r:id="rId{index}"/>"#
        ));
        rels.push_str(&format!(
            r#"<Relationship Id="rId{index}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/missing{index}.xml"/>"#
        ));
    }
    let parts = [
        (
            "_rels/.rels".to_string(),
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.to_string(),
        ),
        (
            "xl/workbook.xml".to_string(),
            format!(
                r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>{sheets}</sheets></workbook>"#
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels".to_string(),
            format!(
                r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#
            ),
        ),
    ];
    for (name, body) in parts {
        zip.start_file(name, opts).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    for index in 0..count {
        zip.start_file(format!("docProps/pad{}-{index}.xml", random.next()), opts)
            .unwrap();
    }
    zip.finish().unwrap();
    path
}

fn preflight_steps(dir: &Path, count: usize) -> u64 {
    let path = seeded_xlsx_family_member(dir, 7, count);
    let related = related_parts_of(&path).unwrap();
    let before = crate::read::dimensions::resolve_steps();
    check_cached(&Mutex::new(None) as &Cache, &path, &related, u64::MAX).unwrap();
    crate::read::dimensions::resolve_steps() - before
}

#[test]
fn preflight_work_is_linear_in_the_part_count() {
    let dir = tempfile::tempdir().unwrap();
    let small = preflight_steps(dir.path(), 200);
    let large = preflight_steps(dir.path(), 1600);
    assert!(large <= 8 * small + 64, "{small} {large}");
}
