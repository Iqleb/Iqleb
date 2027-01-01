#![cfg(target_os = "linux")]

use std::process::Stdio;

use serde_json::Value;

use crate::addon_conversion::{converting, copying, formats, Home, DONE};
use crate::addon_interrupt::wait_for;
use crate::common::{iqleb, stderr_of};

const FOLDER: &str = "data/iqleb/addons/example-photo";

fn many_while(change: impl FnOnce(&Home)) -> Vec<Value> {
    let home = Home::new(&copying());
    let names: Vec<_> = (0..60).map(|number| format!("{number}.heic")).collect();
    for name in &names {
        std::fs::write(home.at(name), "input").unwrap();
    }
    let mut args = vec!["convert", "--to", "png", "--jobs", "1", "--json"];
    args.extend(names.iter().map(String::as_str));
    let running = home
        .command(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    wait_for(|| home.at("0.png").exists());
    change(&home);
    let output = running.wait_with_output().unwrap();
    let summary: Value = serde_json::from_slice(&output.stdout).unwrap();
    summary["results"].as_array().unwrap().clone()
}

#[test]
fn a_file_that_changes_during_a_batch_stops_the_rest() {
    let results = many_while(|home| {
        std::fs::write(home.at(FOLDER).join("good.jpg"), "other").unwrap();
    });
    assert_eq!(results[0]["status"], "converted");
    assert_eq!(results[59]["errorKind"], "addon-changed", "{}", results[59]);
}

#[test]
fn turning_addons_off_during_a_batch_stops_the_rest() {
    let results = many_while(|home| {
        assert!(home.run(&["addons", "off"]).status.success());
    });
    assert_eq!(results[0]["status"], "converted");
    assert_eq!(results[59]["errorKind"], "missing-addon", "{}", results[59]);
}

pub fn enable_second(home: &Home) {
    let second = home.at("data/iqleb/addons/second-photo");
    std::fs::create_dir(&second).unwrap();
    for entry in std::fs::read_dir(home.at(FOLDER)).unwrap() {
        let entry = entry.unwrap();
        std::fs::copy(entry.path(), second.join(entry.file_name())).unwrap();
    }
    let manifest = std::fs::read_to_string(second.join("addon.json")).unwrap();
    let manifest = manifest.replace("example-photo", "second-photo");
    std::fs::write(second.join("addon.json"), manifest).unwrap();
    let mut enable = home
        .command(&["addons", "enable", "second-photo"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    std::io::Write::write_all(&mut enable.stdin.take().unwrap(), b"yes\n").unwrap();
    assert!(enable.wait().unwrap().success());
}

#[test]
fn formats_names_no_addon_for_a_route_that_convert_refuses() {
    let second = "data/iqleb/addons/second-photo";
    let named = |home: &Home| formats(home, &[]).contains("(add-on 'example-photo')");
    let refused = |home: &Home| !home.run(&["convert", "photo.heic"]).status.success();

    let home = Home::new(&copying());
    enable_second(&home);
    assert!(named(&home));
    std::fs::write(home.at(second).join("addon.json"), "{").unwrap();
    assert!(refused(&home));
    assert!(!named(&home));

    let home = Home::new(&copying());
    enable_second(&home);
    for route in ["heic:png", "heic:jpg", "wav:aac"] {
        let prefer = home.run(&["addons", "prefer", "second-photo", route]);
        assert!(prefer.status.success(), "{}", stderr_of(&prefer));
    }
    std::fs::rename(home.at(second), home.at("elsewhere")).unwrap();
    assert!(refused(&home));
    assert!(!named(&home));
}

#[test]
fn an_option_the_addon_did_not_list_is_not_sent() {
    let sent = r#"options":{},"#;
    let hello = converting(DONE).replace("hear convert", &format!("take {sent}"));
    let home = Home::new(&hello.replace(DONE, &format!("copy good.jpg output.jpg\n{DONE}")));
    let output = home.run(&["convert", "photo.heic", "--to", "jpg"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
}

#[test]
fn a_lower_limit_of_the_user_does_not_stop_an_addon() {
    let home = Home::new(&copying());
    let output = std::process::Command::new("sh")
        .current_dir(home.at(""))
        .env("XDG_DATA_HOME", home.at("data"))
        .args([
            "-c",
            "ulimit -f 100000; ulimit -t 90; exec \"$0\" convert photo.heic",
        ])
        .arg(iqleb().get_program())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr_of(&output));
}

#[test]
fn a_home_that_is_no_folder_means_addons_are_off() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("photo.heic"), "input").unwrap();
    for (args, wanted) in [
        (
            &["convert", "photo.heic"][..],
            "An add-on that you install yourself",
        ),
        (&["formats"], ""),
    ] {
        let output = iqleb()
            .current_dir(folder.path())
            .env("XDG_DATA_HOME", "/dev/null")
            .args(args)
            .output()
            .unwrap();
        let error = stderr_of(&output);
        assert!(
            error.contains(wanted) && !error.contains("Could not use"),
            "{error}"
        );
    }
}
