use crate::common::{iqleb, stderr_of};
use crate::ods_namespace_prefixes::{write_ods, write_ods_content};
use crate::temp_folder_text;
use std::path::Path;
use std::process::Command;

const REMEDY: &str = "Free space there, make it writable, or point TMPDIR (TMP on Windows) at another folder, then try again.";
const WHAT: &str = "the temporary copy of this .ods workbook";

const INDENTED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0">
  <office:body>
    <office:spreadsheet>
      <table:table table:name="One">
        <table:table-row>
          <table:table-cell office:value-type="string">
            <text:p>id</text:p>
          </table:table-cell>
        </table:table-row>
        <table:table-row>
          <table:table-cell office:value-type="string">
            <text:p>a</text:p>
          </table:table-cell>
        </table:table-row>
      </table:table>
    </office:spreadsheet>
  </office:body>
</office:document-content>
"#;

fn failure(mut command: Command, temp: &Path) -> serde_json::Value {
    let output = command
        .env("TMPDIR", temp)
        .env("TMP", temp)
        .env("TEMP", temp)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    value["results"][0].clone()
}

fn conversion(input: &Path) -> Command {
    let mut command = iqleb();
    command
        .args(["convert", "--json", "--to", "csv"])
        .arg(input)
        .arg("-o")
        .arg(input.with_extension("csv"));
    command
}

#[test]
fn a_rewritten_ods_is_refused_when_the_temporary_folder_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    write_ods(dir.path(), "renamed.ods", "o", "t", "x");
    let input = dir.path().join("renamed.ods");
    let missing = dir.path().join("no-such-temp-folder");
    let folder = temp_folder_text::reported(&missing);
    let cause = temp_folder_text::cause(&missing);
    let sentence = format!("Failed while writing '{folder}': couldn't write {WHAT} in the temporary directory {folder}: {cause}. {REMEDY}");

    let result = failure(conversion(&input), &missing);
    assert_eq!(result["errorKind"], "write-failed", "{result}");
    assert_eq!(result["errorFields"]["path"], folder, "{result}");
    assert_eq!(result["error"], sentence);

    let inspection = iqleb()
        .args(["inspect", "--json"])
        .arg(&input)
        .env("TMPDIR", &missing)
        .env("TMP", &missing)
        .env("TEMP", &missing)
        .output()
        .unwrap();
    assert_eq!(inspection.status.code(), Some(1), "{inspection:?}");
    assert_eq!(stderr_of(&inspection).trim_end(), sentence);
    assert!(!input.with_extension("csv").exists());
}

#[cfg(unix)]
#[test]
fn a_rewritten_ods_is_refused_when_the_temporary_copy_cannot_be_written_in_full() {
    let dir = tempfile::tempdir().unwrap();
    let temp = dir.path().join("tmp");
    std::fs::create_dir(&temp).unwrap();
    write_ods(dir.path(), "renamed.ods", "o", "t", "x");
    let mut command = Command::new("sh");
    command
        .args(["-c", "trap '' XFSZ; ulimit -f 0; exec \"$@\"", "sh"])
        .arg(iqleb().get_program())
        .args(["convert", "--json", "--to", "csv"])
        .arg(dir.path().join("renamed.ods"))
        .arg("-o")
        .arg(dir.path().join("out.csv"));

    let result = failure(command, &temp);
    let folder = temp.display();
    assert_eq!(result["errorKind"], "write-failed", "{result}");
    assert_eq!(
        result["error"],
        format!(
            "Failed while writing '{folder}': couldn't write {WHAT} in the temporary directory {folder}: {}. {REMEDY}",
            std::io::Error::from_raw_os_error(27)
        )
    );
}

fn not_well_formed(prefix: &str) -> String {
    format!(
        r#"<{prefix}:document-content xmlns:{prefix}="urn:oasis:names:tc:opendocument:xmlns:office:1.0"><{prefix}:body></{prefix}:wrong>"#
    )
}

#[test]
fn an_ods_that_is_not_well_formed_is_not_blamed_on_the_temporary_folder() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("no-such-temp-folder");
    let standard = dir.path().join("standard.ods");
    write_ods_content(&standard, not_well_formed("office").as_bytes());
    let renamed = dir.path().join("renamed.ods");
    write_ods_content(&renamed, not_well_formed("o").as_bytes());

    for (input, temp) in [
        (&standard, dir.path()),
        (&standard, missing.as_path()),
        (&renamed, dir.path()),
    ] {
        let result = failure(conversion(input), temp);
        assert_eq!(result["errorKind"], "invalid-data", "{input:?} {result}");
    }
}

#[test]
fn an_indented_ods_never_converts_with_its_indentation_when_the_temporary_folder_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("indented.ods");
    write_ods_content(&input, INDENTED.as_bytes());
    let csv = input.with_extension("csv");
    let converted = conversion(&input).output().unwrap();
    assert!(converted.status.success(), "{converted:?}");
    assert_eq!(std::fs::read_to_string(&csv).unwrap(), "id\na\n");
    std::fs::remove_file(&csv).unwrap();

    let result = failure(conversion(&input), &dir.path().join("no-such-temp-folder"));
    assert_eq!(result["errorKind"], "write-failed", "{result}");
    assert!(!csv.exists());
}
