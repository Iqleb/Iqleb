use super::expand::FOLDER_LISTING_LIMIT;
use super::*;
use glob::Pattern;
use std::path::Path;

fn refusal(root: &Path, name: &str, files: &[&str]) -> String {
    let folder = root.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    for file in files {
        std::fs::write(folder.join(file), "x").unwrap();
    }
    expand_inputs(vec![folder.clone()]).unwrap_err()
}

fn suggestion(root: &Path, name: &str, files: &[&str]) -> String {
    let message = refusal(root, name, files);
    let (_, glob) = message.rsplit_once("a glob such as '").unwrap();
    let base = Pattern::escape(&root.join(name).to_string_lossy());
    glob.strip_suffix("'.")
        .unwrap()
        .strip_prefix(&format!("{base}/*."))
        .unwrap()
        .to_string()
}

fn in_temp(check: impl FnOnce(&Path)) {
    let dir = tempfile::tempdir().unwrap();
    check(dir.path());
}

#[test]
fn a_parquet_folder_suggests_parquet() {
    in_temp(|root| {
        let files = ["part-00000.parquet", "part-00001.parquet", "_SUCCESS"];
        assert_eq!(suggestion(root, "table.parquet", &files), "parquet");
    });
}

#[test]
fn an_xlsx_folder_suggests_xlsx() {
    in_temp(|root| assert_eq!(suggestion(root, "d", &["a.xlsx", "b.xlsx"]), "xlsx"));
}

#[test]
fn a_mixed_folder_suggests_the_most_common_extension() {
    in_temp(|root| {
        let files = ["a.csv", "b.json", "c.json", "d.json", "e.txt"];
        assert_eq!(suggestion(root, "d", &files), "json");
    });
}

#[test]
fn ties_resolve_alphabetically() {
    in_temp(|root| assert_eq!(suggestion(root, "d", &["a.json", "b.csv", "c.xlsx"]), "csv"));
}

#[test]
fn an_empty_folder_keeps_csv() {
    in_temp(|root| assert_eq!(suggestion(root, "d", &[]), "csv"));
}

#[test]
fn a_folder_without_supported_files_keeps_csv() {
    in_temp(|root| {
        assert_eq!(
            suggestion(root, "d", &["a.ppt", "README", ".hidden.json"]),
            "csv"
        )
    });
}

#[cfg(not(windows))]
#[test]
fn an_upper_case_extension_is_suggested_as_spelled() {
    in_temp(|root| {
        assert_eq!(
            suggestion(root, "d", &["PART-1.PARQUET", "PART-2.PARQUET"]),
            "PARQUET"
        );
    });
}

#[test]
fn a_compressed_file_suggests_its_compound_extension() {
    in_temp(|root| {
        assert_eq!(
            suggestion(root, "d", &["a.csv.gz", "b.csv.gz", "c.csv"]),
            "csv.gz"
        )
    });
}

#[test]
fn a_folder_name_with_brackets_is_escaped_for_every_extension() {
    in_temp(|root| {
        let message = refusal(root, "d[1]", &["a.parquet"]);
        let expected = format!("{}d[[]1[]]/*.parquet'.", std::path::MAIN_SEPARATOR);
        assert!(message.ends_with(&expected), "{message}");
    });
}

#[test]
fn a_folder_of_ten_thousand_and_one_supported_files_still_answers() {
    in_temp(|root| {
        let folder = root.join("d");
        std::fs::create_dir_all(&folder).unwrap();
        for i in 0..=FOLDER_LISTING_LIMIT {
            std::fs::write(folder.join(format!("{i}.json")), "").unwrap();
        }
        let message = expand_inputs(vec![folder]).unwrap_err();
        assert!(message.ends_with("/*.json'."), "{message}");
    });
}

#[cfg(unix)]
#[test]
fn symlinks_and_non_utf8_names_are_not_counted() {
    in_temp(|root| {
        let folder = root.join("d");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(root.join("target.json"), "").unwrap();
        std::os::unix::fs::symlink(root.join("target.json"), folder.join("link.json")).unwrap();
        #[cfg(not(target_os = "macos"))]
        {
            use std::os::unix::ffi::OsStrExt;
            std::fs::write(folder.join(std::ffi::OsStr::from_bytes(b"\xff.json")), "").unwrap();
        }
        std::fs::write(folder.join("a.xlsx"), "").unwrap();
        let message = expand_inputs(vec![folder]).unwrap_err();
        assert!(message.ends_with("/*.xlsx'."), "{message}");
    });
}
