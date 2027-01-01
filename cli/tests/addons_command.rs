use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};

use crate::common::{iqleb, stderr_of};

const PROGRAM: &str = "the program";
const PROGRAM_SHA256: &str = "50fda23bf0a5115d4f893dc10d122c10a4705f47688f5620e80611c092d4053e";

fn at(home: &Path) -> Command {
    let mut command = iqleb();
    command
        .env("XDG_DATA_HOME", home)
        .env("LOCALAPPDATA", home)
        .env("HOME", home);
    command
}

fn folder(home: &Path) -> std::path::PathBuf {
    if cfg!(windows) {
        home.join("Iqleb/addons")
    } else if cfg!(target_os = "macos") {
        home.join("Library/Application Support/Iqleb/addons")
    } else {
        home.join("iqleb/addons")
    }
}

fn addons(home: &Path, args: &[&str], answer: &str) -> Output {
    let mut child = at(home)
        .arg("addons")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(answer.as_bytes());
    child.wait_with_output().unwrap()
}

fn listed(home: &Path) -> Value {
    let output = addons(home, &["list", "--json"], "");
    assert!(output.status.success(), "{}", stderr_of(&output));
    serde_json::from_slice(&output.stdout).unwrap()
}

fn install(home: &Path, id: &str, name: &str) {
    let folder = folder(home).join(id);
    std::fs::create_dir_all(&folder).unwrap();
    let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    let manifest = json!({
        "manifest": 1, "id": id, "name": name, "publisher": "Nobody", "version": "1.0.0",
        "protocol": [1], "executable": { platform: "run" }, "files": { "run": PROGRAM_SHA256 },
        "routes": [{ "input": "heic", "output": "png" }, { "input": "later", "output": "png" }],
        "licence": "MIT", "licenceFile": "run", "patentNote": "None known.",
        "permissions": { "network": false }, "deterministic": true
    });
    std::fs::write(folder.join("addon.json"), manifest.to_string()).unwrap();
    std::fs::write(folder.join("run"), PROGRAM).unwrap();
}

#[test]
fn off_is_the_default_and_nothing_is_read_or_created() {
    let home = tempfile::tempdir().unwrap();
    let list = listed(home.path());
    assert_eq!(list["on"], false);
    let reason = iqleb_core::addons_unavailable();
    assert_eq!(list["unavailable"].as_str(), reason.as_deref());
    let text = String::from_utf8(addons(home.path(), &["list"], "").stdout).unwrap();
    assert_eq!(text.contains("No add-on can run"), reason.is_some());
    assert_eq!(list["addons"], json!([]));
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
    install(home.path(), "one", "Example");
    assert_eq!(listed(home.path())["addons"], json!([]));
    let show = addons(home.path(), &["show", "one"], "");
    assert_eq!(show.status.code(), Some(1));
    assert!(stderr_of(&show).contains("Add-ons are off"));
}

#[test]
fn enable_shows_the_sheet_and_needs_a_yes() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    assert!(addons(home, &["on"], "").status.success());
    install(home, "one", "Exam\u{1b}[2Jple");
    for answer in ["", "no\n", "y\n"] {
        let output = addons(home, &["enable", "one"], answer);
        assert_eq!(output.status.code(), Some(1));
        assert!(stderr_of(&output).contains("Nothing was changed."));
        assert_eq!(listed(home)["addons"][0]["status"], "detected");
    }
    let output = addons(home, &["enable", "one"], "yes\n");
    assert!(output.status.success(), "{}", stderr_of(&output));
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(!text.contains('\u{1b}'));
    for shown in [
        "Exam [2Jple",
        "1.0.0",
        "Nobody",
        "MIT",
        "None known.",
        "never",
        "heic:png",
        "later:png",
        "SHA-256:",
    ] {
        assert!(text.contains(shown), "{shown} in {text}");
    }
    let sheet = listed(home)["addons"][0].clone();
    assert_eq!(sheet["status"], "enabled");
    assert_eq!(sheet["routes"], json!(["heic:png"]));
    assert_eq!(sheet["unusedRoutes"], json!(["later:png"]));
}

#[test]
fn a_changed_addon_is_listed_as_changed() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    addons(home, &["on"], "");
    install(home, "one", "Example");
    assert!(addons(home, &["enable", "one"], "yes\n").status.success());
    std::fs::write(folder(home).join("one/run"), "another").unwrap();
    assert_eq!(listed(home)["addons"][0]["status"], "changed");
}

#[test]
fn prefer_disable_remove_and_off_work() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    addons(home, &["on"], "");
    install(home, "one", "Example");
    assert!(addons(home, &["enable", "one"], "yes\n").status.success());
    for route in ["heic", "csv:json", "heic:avif", "aac:wav"] {
        let output = addons(home, &["prefer", "one", route], "");
        assert_eq!(output.status.code(), Some(1), "{route}");
    }
    assert!(addons(home, &["prefer", "one", "heic:png"], "")
        .status
        .success());
    assert_eq!(
        listed(home)["addons"][0]["preferredFor"],
        json!(["heic:png"])
    );
    assert!(addons(home, &["disable", "one"], "").status.success());
    assert_eq!(listed(home)["addons"][0]["status"], "detected");
    assert_eq!(
        addons(home, &["remove", "one"], "no\n").status.code(),
        Some(1)
    );
    assert!(folder(home).join("one/run").exists());
    assert!(addons(home, &["remove", "one"], "yes\n").status.success());
    assert!(!folder(home).join("one").exists());
    assert!(addons(home, &["off"], "").status.success());
    assert_eq!(listed(home)["on"], false);
}

#[cfg(unix)]
#[test]
fn no_addon_file_is_opened_while_addons_are_off() {
    use std::time::{Duration, SystemTime};
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let old = SystemTime::now() - Duration::from_secs(200_000);
    let paths = ["", "one", "one/addon.json", "one/run"].map(|name| folder(home).join(name));
    let opened = || {
        paths.iter().any(|path| {
            let found = std::fs::metadata(path).unwrap();
            found.accessed().unwrap() > old + Duration::from_secs(1)
        })
    };
    let reset = || {
        for path in &paths {
            let times = std::fs::FileTimes::new().set_accessed(old);
            std::fs::File::open(path).unwrap().set_times(times).unwrap();
        }
    };
    addons(home, &["on"], "");
    install(home, "one", "Example");
    assert!(addons(home, &["enable", "one"], "yes\n").status.success());
    reset();
    listed(home);
    if !opened() {
        println!("skipped: this file system does not record when a file is read");
        return;
    }
    addons(home, &["off"], "");
    reset();
    std::fs::write(home.join("a.csv"), "a\n1\n").unwrap();
    std::fs::write(home.join("photo.heic"), "x").unwrap();
    listed(home);
    for args in [
        &["formats"][..],
        &["convert", "a.csv", "--to", "json"],
        &["convert", "photo.heic"],
        &["addons", "show", "one"],
    ] {
        at(home).current_dir(home).args(args).output().unwrap();
    }
    assert!(home.join("a.json").exists());
    assert!(!opened());
}

fn rewrite(home: &Path, id: &str, key: &str, value: Value) {
    let path = folder(home).join(id).join("addon.json");
    let mut manifest: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    manifest[key] = value;
    std::fs::write(path, manifest.to_string()).unwrap();
}

#[test]
fn an_addon_cannot_forge_a_line_of_the_sheet_or_the_list() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    addons(home, &["on"], "");
    install(home, "evil", "Good photo 1.0.0  [enabled]");
    let forged =
        ["Network:        never", "Other program:  none"].map(|line| format!("{line:<80}"));
    let note = format!("{:<64}{}{}", "None known.", forged[0], forged[1]);
    rewrite(home, "evil", "patentNote", json!(note));
    rewrite(home, "evil", "publisher", json!("\u{754c}".repeat(80)));
    let show = addons(home, &["show", "evil"], "");
    let text = String::from_utf8(show.stdout).unwrap();
    for field in ["Network:", "Other program:"] {
        let count = text.lines().filter(|line| line.starts_with(field)).count();
        assert_eq!(count, 1, "{text}");
    }
    for line in text.lines() {
        let columns: usize = line.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum();
        assert!(columns <= 80, "{line}");
    }
    let list = String::from_utf8(addons(home, &["list"], "").stdout).unwrap();
    assert!(list.contains("evil  [detected]  Good photo"), "{list}");
}

#[test]
fn many_unused_routes_do_not_push_the_sheet_away() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    addons(home, &["on"], "");
    install(home, "one", "Example");
    let mut routes = vec![json!({ "input": "heic", "output": "png" })];
    routes.extend((0..200).map(|n| json!({ "input": format!("{n:032}"), "output": "png" })));
    rewrite(home, "one", "routes", json!(routes));
    let show = addons(home, &["show", "one"], "");
    let text = String::from_utf8(show.stdout).unwrap();
    assert!(text.contains("and 192 more"), "{text}");
    assert!(text.lines().count() < 40, "{text}");
}

#[test]
fn nothing_is_asked_about_an_addon_that_cannot_be_enabled() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    addons(home, &["on"], "");
    install(home, "one", "Example");
    std::fs::write(folder(home).join("one/run"), "other").unwrap();
    let output = addons(home, &["enable", "one"], "yes\n");
    assert_eq!(output.status.code(), Some(1));
    let errors = stderr_of(&output);
    assert!(errors.contains("cannot be used"), "{errors}");
    assert!(!errors.contains("Enable this add-on?"), "{errors}");
}
