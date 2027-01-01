use super::support::*;
use super::*;

fn style_parses_of(path: &Path) -> usize {
    count_in(&crate::read::excel::xlsx_stream::STYLE_PARSES, path)
}

fn fan_out_parses(sheets: usize, shared: bool, counted: fn(&Path) -> usize) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xlsx");
    write_styled_book(
        &path,
        sheets,
        BOOK_STYLES.as_bytes(),
        strings_part("x").as_bytes(),
    );
    fan_out_outputs(&path, sheets, shared);
    counted(&path)
}

#[test]
fn the_shared_string_table_is_parsed_once_for_every_fan_out_size() {
    for sheets in [2, 63, 64] {
        assert_eq!(fan_out_parses(sheets, true, table_parses_of), 1, "{sheets}");
    }
}

#[test]
fn the_styles_part_is_parsed_once_for_every_fan_out_size() {
    for sheets in [2, 63, 64] {
        assert_eq!(fan_out_parses(sheets, true, style_parses_of), 1, "{sheets}");
    }
}

#[test]
fn an_unshared_conversion_parses_the_styles_part_per_job() {
    assert_eq!(fan_out_parses(2, false, style_parses_of), 2);
}

#[test]
fn a_shared_fan_out_outputs_what_separate_jobs_output() {
    let dir = tempfile::tempdir().unwrap();
    for (name, sheets) in [("a.xlsx", 2), ("b.xlsx", 63), ("c.xlsx", 64)] {
        let path = dir.path().join(name);
        write_styled_book(
            &path,
            sheets,
            BOOK_STYLES.as_bytes(),
            strings_part(name).as_bytes(),
        );
        let shared = fan_out_outputs(&path, sheets, true);
        assert!(shared.iter().all(Result::is_ok));
        assert_eq!(shared, fan_out_outputs(&path, sheets, false));
    }
}

#[test]
fn two_workbooks_in_one_run_never_see_each_others_tables() {
    let dir = tempfile::tempdir().unwrap();
    let paths: Vec<PathBuf> = ["first", "second"]
        .into_iter()
        .map(|text| {
            let path = dir.path().join(format!("{text}.xlsx"));
            let styles = BOOK_STYLES.replace(
                r#"numFmtId="14""#,
                &format!(r#"numFmtId="{}""#, 100 + text.len()),
            );
            write_styled_book(&path, 2, styles.as_bytes(), strings_part(text).as_bytes());
            path
        })
        .collect();
    let mut run = share_archives(&[]);
    run.share_workbooks(&paths);
    for (path, text) in paths.iter().zip(["first", "second"]) {
        for output in fan_out_outputs(path, 2, true) {
            assert!(output.unwrap().contains(text), "{text}");
        }
    }
}
