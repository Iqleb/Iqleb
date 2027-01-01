use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::*;

const WORKFLOW: [(&str, &str); 4] = [
    ("Contents/Info.plist", "info"),
    ("Contents/document.wflow", "flow"),
    ("Contents/Resources/formats.tsv", "csv\tjson\n"),
    ("Contents/Resources/iqleb-quick-action.sh", "#!/bin/bash\n"),
];
const SCRIPT: &str = "Contents/Resources/iqleb-quick-action.sh";

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

struct Mac {
    root: tempfile::TempDir,
    exe: PathBuf,
}

impl Mac {
    fn new(folder: &str) -> Self {
        let root = tempfile::tempdir().unwrap();
        let contents = root.path().join(folder).join("Iqleb.app/Contents");
        let exe = contents.join("MacOS/iqleb-app");
        write(&exe, "app");
        write(&contents.join("MacOS/iqleb"), "cli");
        for (file, text) in WORKFLOW {
            write(&contents.join("Resources").join(NAME).join(file), text);
        }
        Self { root, exe }
    }

    fn home(&self) -> PathBuf {
        self.root.path().join("home")
    }

    fn cli(&self) -> PathBuf {
        self.exe.with_file_name("iqleb")
    }

    fn bundled(&self, file: &str) -> PathBuf {
        self.exe
            .parent()
            .unwrap()
            .with_file_name("Resources")
            .join(NAME)
            .join(file)
    }

    fn locate(&self, os: &str, overridden: bool, read_only: bool) -> Option<Places> {
        locate(os, overridden, &self.exe, &self.home(), |_| read_only)
    }

    fn places(&self) -> Places {
        self.locate("macos", false, false).unwrap()
    }

    fn menu(&self) -> PathBuf {
        self.home().join("Library/Services").join(NAME)
    }

    fn services_entries(&self) -> Vec<String> {
        fs::read_dir(self.home().join("Library/Services"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect()
    }
}

fn read(path: PathBuf) -> String {
    fs::read_to_string(path).unwrap()
}

fn commands(places: Option<&Places>, enabled: bool) -> Vec<Vec<String>> {
    let mut ran = Vec::new();
    change(
        places,
        || Ok(enabled),
        |program, arguments| {
            let command = [&[program], arguments].concat();
            ran.push(command.into_iter().map(String::from).collect());
        },
    )
    .unwrap();
    ran
}

fn switched_on_in_finder() -> [&'static [&'static str]; 3] {
    [
        &[
            "/usr/bin/defaults",
            "write",
            "pbs",
            "NSServicesStatus",
            "-dict-add",
            r#""(null) - Convert with Iqleb - runWorkflowAsService""#,
            "<dict><key>presentation_modes</key><dict>\
             <key>ContextMenu</key><true/>\
             <key>FinderPreview</key><true/>\
             <key>ServicesMenu</key><true/>\
             </dict></dict>",
        ],
        &["/System/Library/CoreServices/pbs", "-flush"],
        &["/System/Library/CoreServices/pbs", "-update"],
    ]
}

const REFRESHED: [&[&str]; 1] = [&["/System/Library/CoreServices/pbs", "-update"]];
const NOTHING: [&[&str]; 0] = [];

#[test]
fn the_menu_is_installed_with_the_bundled_tool_recorded() {
    let mac = Mac::new("Applications");

    assert!(apply(&mac.places(), true).unwrap());

    for (file, text) in WORKFLOW {
        assert_eq!(read(mac.menu().join(file)), text, "{file}");
    }
    assert_eq!(
        read(mac.menu().join(MARKER)),
        format!("{}\n", mac.cli().display())
    );
    assert_eq!(mac.services_entries(), [NAME]);
    assert_eq!(state(Some(&mac.places())), FinderMenuState::Installed);
}

#[cfg(unix)]
#[test]
fn the_installed_script_is_executable() {
    use std::os::unix::fs::PermissionsExt;
    let mac = Mac::new("Applications");

    apply(&mac.places(), true).unwrap();

    let mode = fs::metadata(mac.menu().join(SCRIPT))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o755);
}

#[test]
fn nothing_is_rewritten_while_the_menu_matches_the_app() {
    let mac = Mac::new("Applications");
    apply(&mac.places(), true).unwrap();
    write(&mac.menu().join("Contents/.DS_Store"), "finder");

    assert!(!apply(&mac.places(), true).unwrap());
    assert!(mac.menu().join("Contents/.DS_Store").exists());
}

#[test]
fn a_newer_bundled_menu_or_a_moved_app_rewrites_it() {
    let mac = Mac::new("Applications");
    apply(&mac.places(), true).unwrap();
    write(
        &mac.bundled("Contents/Resources/formats.tsv"),
        "tsv\tjson\n",
    );

    assert!(apply(&mac.places(), true).unwrap());
    assert_eq!(
        read(mac.menu().join("Contents/Resources/formats.tsv")),
        "tsv\tjson\n"
    );

    write(
        &mac.menu().join(MARKER),
        "/old/Iqleb.app/Contents/MacOS/iqleb\n",
    );
    assert!(apply(&mac.places(), true).unwrap());
    assert_eq!(
        read(mac.menu().join(MARKER)),
        format!("{}\n", mac.cli().display())
    );
    assert_eq!(mac.services_entries(), [NAME]);
}

#[test]
fn switching_off_removes_the_menu_the_app_wrote() {
    let mac = Mac::new("Applications");
    apply(&mac.places(), true).unwrap();

    assert!(apply(&mac.places(), false).unwrap());

    assert!(!mac.menu().exists());
    assert_eq!(state(Some(&mac.places())), FinderMenuState::Absent);
    assert!(!apply(&mac.places(), false).unwrap());
}

#[test]
fn a_menu_the_app_did_not_write_is_never_touched() {
    let mac = Mac::new("Applications");
    let script = mac.menu().join(SCRIPT);
    write(&script, "my own");

    for enabled in [true, false] {
        assert!(!apply(&mac.places(), enabled).unwrap());
        assert_eq!(read(script.clone()), "my own");
        assert!(!mac.menu().join(MARKER).exists());
    }
    assert_eq!(state(Some(&mac.places())), FinderMenuState::OtherMenuExists);
}

#[test]
fn a_translocated_or_read_only_app_never_installs_or_records_a_path() {
    let translocated = Mac::new("T/AppTranslocation/ABC/d");
    let disk_image = Mac::new("Volumes/Iqleb");

    for (mac, read_only) in [(&translocated, false), (&disk_image, true)] {
        let places = mac.locate("macos", false, read_only).unwrap();
        assert!(!apply(&places, true).unwrap());
        assert!(!mac.home().exists());
        assert_eq!(state(Some(&places)), FinderMenuState::MoveToApplications);
    }
}

#[test]
fn a_read_only_app_keeps_an_earlier_menu_until_it_is_switched_off() {
    let mac = Mac::new("Applications");
    apply(&mac.places(), true).unwrap();
    let before = read(mac.menu().join(MARKER));
    let places = mac.locate("macos", false, true).unwrap();

    assert!(!apply(&places, true).unwrap());
    assert_eq!(read(mac.menu().join(MARKER)), before);
    assert!(apply(&places, false).unwrap());
    assert!(!mac.menu().exists());
}

#[test]
fn asking_for_the_status_installs_a_wanted_menu() {
    let mac = Mac::new("Applications");

    let mut programs = 0;
    let answer = status(Some(&mac.places()), || true, |_, _| programs += 1);

    assert!(answer.enabled);
    assert_eq!(answer.state, FinderMenuState::Installed);
    assert_eq!(programs, switched_on_in_finder().len());
}

#[test]
fn a_menu_the_system_refuses_is_answered_as_wanted_and_absent() {
    let mac = Mac::new("Applications");
    write(&mac.home().join("Library"), "in the way");

    let answer = status(
        Some(&mac.places()),
        || true,
        |program, _| panic!("{program} ran"),
    );

    assert!(answer.enabled);
    assert_eq!(answer.state, FinderMenuState::Absent);
}

#[test]
fn a_menu_that_was_not_there_is_switched_on_in_finder() {
    let mac = Mac::new("Applications");

    assert_eq!(commands(Some(&mac.places()), true), switched_on_in_finder());
}

#[test]
fn an_update_of_the_menu_leaves_the_finder_switch_alone() {
    let mac = Mac::new("Applications");
    commands(Some(&mac.places()), true);

    assert_eq!(commands(Some(&mac.places()), true), NOTHING);
    write(
        &mac.bundled("Contents/Resources/formats.tsv"),
        "tsv\tjson\n",
    );
    assert_eq!(commands(Some(&mac.places()), true), REFRESHED);
}

#[test]
fn a_menu_switched_on_again_is_switched_on_in_finder_again() {
    let mac = Mac::new("Applications");
    commands(Some(&mac.places()), true);

    assert_eq!(commands(Some(&mac.places()), false), REFRESHED);
    assert_eq!(commands(Some(&mac.places()), true), switched_on_in_finder());
}

#[test]
fn without_a_menu_of_its_own_the_app_runs_nothing() {
    let mac = Mac::new("Applications");
    let transient = mac.locate("macos", false, true).unwrap();
    assert_eq!(commands(Some(&transient), true), NOTHING);
    assert_eq!(commands(Some(&mac.places()), false), NOTHING);
    assert_eq!(commands(None, true), NOTHING);

    write(&mac.menu().join(SCRIPT), "my own");
    assert_eq!(commands(Some(&mac.places()), true), NOTHING);
}

#[test]
fn only_a_complete_app_bundle_on_macos_without_the_test_override_has_a_menu() {
    let mac = Mac::new("Applications");
    assert!(mac.locate("linux", false, false).is_none());
    assert!(mac.locate("windows", false, false).is_none());
    assert!(mac.locate("macos", true, false).is_none());

    let loose = mac.root.path().join("target/debug/iqleb-app");
    write(&loose, "app");
    write(&loose.with_file_name("iqleb"), "cli");
    assert!(locate("macos", false, &loose, &mac.home(), |_| false).is_none());

    let without_tool = Mac::new("Applications");
    fs::remove_file(without_tool.cli()).unwrap();
    assert!(without_tool.locate("macos", false, false).is_none());

    let without_menu = Mac::new("Applications");
    fs::remove_dir_all(without_menu.bundled("Contents")).unwrap();
    fs::remove_dir(without_menu.bundled("")).unwrap();
    assert!(without_menu.locate("macos", false, false).is_none());

    assert_eq!(state(None), FinderMenuState::Unavailable);
}

#[test]
fn a_writable_folder_is_not_a_read_only_volume() {
    let dir = tempfile::tempdir().unwrap();
    assert!(!read_only(dir.path()));
    assert!(!read_only(&dir.path().join("missing")));
}

#[test]
fn the_menu_is_wanted_unless_the_person_switched_it_off() {
    let settings = |value: serde_json::Value| value.as_object().unwrap().clone();
    assert!(wanted(&settings(json!({}))));
    assert!(wanted(&settings(json!({ "finderMenu": true }))));
    assert!(wanted(&settings(json!({ "finderMenu": "no" }))));
    assert!(!wanted(&settings(json!({ "finderMenu": false }))));
}

#[test]
fn the_answer_uses_the_contract_spelling() {
    let answer = |state| {
        serde_json::to_value(FinderMenu {
            enabled: true,
            state,
        })
        .unwrap()
    };
    for (state, name) in [
        (FinderMenuState::Installed, "installed"),
        (FinderMenuState::Absent, "absent"),
        (FinderMenuState::MoveToApplications, "moveToApplications"),
        (FinderMenuState::OtherMenuExists, "otherMenuExists"),
        (FinderMenuState::Unavailable, "unavailable"),
    ] {
        assert_eq!(answer(state), json!({ "enabled": true, "state": name }));
    }
}
