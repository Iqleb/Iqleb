#![cfg(unix)]

use crate::common::options::options_for;
use iqleb_core::{convert, OutputFormat};
use std::path::{Path, PathBuf};

fn deep_folder(root: &Path, destination_bytes: usize) -> Option<PathBuf> {
    let want = destination_bytes - "/a.jsonl".len();
    let mut folder = root.to_path_buf();
    while folder.as_os_str().len() < want {
        let width = 200.min(want - folder.as_os_str().len() - 1);
        folder.push("x".repeat(width));
    }
    std::fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

fn convert_at(destination_bytes: usize) -> Option<Result<PathBuf, String>> {
    let root = tempfile::tempdir().unwrap();
    let folder = deep_folder(root.path(), destination_bytes)?;
    let input = folder.join("a.csv");
    std::fs::write(&input, "id\n1\n").ok()?;
    let output = folder.join("a.jsonl");
    assert_eq!(output.as_os_str().len(), destination_bytes);
    let options = options_for(OutputFormat::Jsonl);
    let result = convert(&input, &output, &options, |_| {});
    let leftovers = std::fs::read_dir(&folder).unwrap().count();
    assert_eq!(leftovers, if result.is_ok() { 2 } else { 1 });
    Some(match result {
        Ok(_) => {
            assert_eq!(std::fs::read_to_string(&output).unwrap(), "{\"id\":1}\n");
            Ok(output)
        }
        Err(error) => Err(error.to_string()),
    })
}

#[test]
fn a_destination_path_near_the_limit_converts() {
    for bytes in [4075, 4080] {
        if let Some(result) = convert_at(bytes) {
            result.unwrap_or_else(|message| panic!("{bytes}: {message}"));
        }
    }
}

#[test]
fn a_destination_path_too_long_to_stage_names_the_path() {
    let Some(result) = convert_at(4095) else {
        return;
    };
    let message = result.unwrap_err();
    assert!(message.contains("too long to stage"), "{message}");
    assert!(
        !message.contains("Choose another output directory"),
        "{message}"
    );
}
