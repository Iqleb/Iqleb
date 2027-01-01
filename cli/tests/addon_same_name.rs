#![cfg(target_os = "linux")]

use crate::addon_changes::enable_second;
use crate::addon_conversion::{converting, copying, Home, DONE};
use crate::common::{stderr_of, stdout_of};

fn prefer(home: &Home, id: &str) {
    let preferred = home.run(&["addons", "prefer", id, "heic:png"]);
    assert!(preferred.status.success(), "{}", stderr_of(&preferred));
}

#[test]
fn two_addons_with_one_name_are_told_apart_when_they_convert_or_fail() {
    let home = Home::new(&copying());
    enable_second(&home);

    prefer(&home, "example-photo");
    let output = home.run(&["convert", "photo.heic"]);
    assert_eq!(
        stdout_of(&output),
        "photo.heic → photo.png (add-on: Example (example-photo) 1.0.0)\n"
    );
    assert!(
        stderr_of(&output).contains("Using the add-on Example (example-photo) 1.0.0."),
        "{}",
        stderr_of(&output)
    );

    prefer(&home, "second-photo");
    let output = home.run(&["convert", "photo.heic", "--overwrite"]);
    let said = stderr_of(&output);
    assert!(!output.status.success());
    assert!(
        said.contains("Using the add-on Example (second-photo) 1.0.0."),
        "{said}"
    );
    assert!(
        said.contains("The add-on Example (second-photo) did not convert"),
        "{said}"
    );
    let plan = home.json(&[
        "convert",
        "photo.heic",
        "--dry-run",
        "--overwrite",
        "--json",
    ]);
    assert!(
        plan.to_string()
            .contains("add-on: Example (second-photo) 1.0.0"),
        "{plan}"
    );
}

#[test]
fn two_addons_with_one_name_are_told_apart_when_they_inspect() {
    let answer = r#"say {"type":"note","code":"other","text":"Turned"}
say {"type":"inspected","container":"HEIF","streams":[{"kind":"image"}]}"#;
    let script = converting(DONE)
        .replace("hear convert", "hear inspect")
        .replace(DONE, answer);
    let home = Home::new(&script);
    enable_second(&home);

    prefer(&home, "example-photo");
    let read = stdout_of(&home.run(&["inspect", "photo.heic"]));
    assert!(
        read.contains("Read by: Example (example-photo) 1.0.0 (add-on)")
            && read.contains("Note: Example (example-photo): Turned"),
        "{read}"
    );
    prefer(&home, "second-photo");
    let failed = stderr_of(&home.run(&["inspect", "photo.heic"]));
    assert!(
        failed.contains("The add-on Example (second-photo) did not convert"),
        "{failed}"
    );
}
