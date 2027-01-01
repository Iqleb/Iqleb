#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use iqleb_formats::{hex, Sha256};
use serde_json::{json, Value};

use crate::common::{iqleb, listing, stderr_of};

const FAKE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fake_addon/main.rs");
const HELLO: &str = r#"say {"type":"hello","protocol":1,"id":"example-photo","version":"1.0.0"}"#;
pub const DONE: &str = r#"say {"type":"done"}"#;

pub struct Home(tempfile::TempDir);

fn program() -> &'static Path {
    static BUILT: std::sync::OnceLock<(tempfile::TempDir, PathBuf)> = std::sync::OnceLock::new();
    let (_, program) = BUILT.get_or_init(|| {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("fake");
        let built = Command::new(std::env::var_os("RUSTC").unwrap_or("rustc".into()))
            .args(["--edition", "2021", FAKE, "-o"])
            .arg(&program)
            .status()
            .unwrap();
        assert!(built.success());
        (folder, program)
    });
    program
}

pub fn converting(steps: &str) -> String {
    format!("hear hello\n{HELLO}\nhear convert\n{steps}\n")
}

impl Home {
    pub fn new(script: &str) -> Self {
        let home = Home(tempfile::tempdir().unwrap());
        for name in ["photo.heic", "song.wav", "voice.aac"] {
            std::fs::write(home.at(name), "input").unwrap();
        }
        std::fs::write(home.at("good.ppm"), b"P6\n2 1\n255\nabcdef").unwrap();
        for name in ["good.png", "good.jpg"] {
            let output = home.run(&["convert", "good.ppm", "-o", name]);
            assert!(output.status.success(), "{}", stderr_of(&output));
        }
        assert!(home.run(&["addons", "on"]).status.success());
        home.install_with(script, None);
        home
    }

    pub fn at(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    pub fn install_with(&self, script: &str, tool: Option<&Path>) {
        let folder = self.at("data/iqleb/addons/example-photo");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::copy(program(), folder.join("fake")).unwrap();
        std::fs::write(folder.join("script"), script).unwrap();
        for name in ["good.png", "good.jpg"] {
            std::fs::copy(self.at(name), folder.join(name)).unwrap();
        }
        let aac = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../core/tests/fixtures/m4a/aac-lc.m4a"
        );
        std::fs::copy(aac, folder.join("good.m4a")).unwrap();
        let good = std::fs::read(self.at("good.png")).unwrap();
        std::fs::write(folder.join("cut.png"), &good[..good.len() - 20]).unwrap();
        let hash = |name: &str| {
            let mut sum = Sha256::default();
            sum.update(&std::fs::read(folder.join(name)).unwrap());
            hex(&sum.finish())
        };
        let files: serde_json::Map<_, _> = [
            "fake", "script", "good.png", "good.jpg", "cut.png", "good.m4a",
        ]
        .map(|name| (name.to_string(), json!(hash(name))))
        .into_iter()
        .collect();
        let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
        let mut manifest = json!({
            "manifest": 1, "id": "example-photo", "name": "Example", "publisher": "Nobody",
            "version": "1.0.0", "protocol": [1], "executable": { platform: "fake" },
            "files": files,
            "routes": [
                { "input": "heic", "output": "png", "inspect": true },
                { "input": "heic", "output": "jpg" },
                { "input": "wav", "output": "aac" }
            ],
            "licence": "MIT", "licenceFile": "script", "patentNote": "None known.",
            "permissions": { "network": false }, "deterministic": true
        });
        let mut enable = self.command(&["addons", "enable", "example-photo"]);
        if let Some(tool) = tool {
            manifest["permissions"]["program"] = json!({
                "name": "fake program", "purpose": "It copies files.", "versionArgs": ["version"],
                "minVersion": "2.0", "belowVersion": "3.0"
            });
            enable.arg("--program").arg(tool);
        }
        std::fs::write(folder.join("addon.json"), manifest.to_string()).unwrap();
        let mut enable = enable
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        std::io::Write::write_all(&mut enable.stdin.take().unwrap(), b"yes\n").unwrap();
        assert!(enable.wait().unwrap().success());
    }

    pub fn command(&self, args: &[&str]) -> Command {
        let mut command = iqleb();
        command
            .current_dir(self.0.path())
            .env("XDG_DATA_HOME", self.at("data"))
            .args(args);
        command
    }

    pub fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    pub fn json(&self, args: &[&str]) -> Value {
        let output = self.run(args);
        serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{}", stderr_of(&output)))
    }

    pub fn names(&self) -> Vec<String> {
        listing(self.0.path())
    }
}

pub fn copying() -> String {
    converting(&format!("copy good.png output.png\n{DONE}"))
}

#[test]
fn an_enabled_addon_converts_and_is_named_in_the_report() {
    let home = Home::new(&copying());
    let output = home.run(&["convert", "photo.heic"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let said = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        said,
        "photo.heic → photo.png (add-on: Example (example-photo) 1.0.0)\n"
    );
    let good = std::fs::read(home.at("good.png")).unwrap();
    assert_eq!(std::fs::read(home.at("photo.png")).unwrap(), good);

    let summary = home.json(&[
        "convert",
        "photo.heic",
        "good.ppm",
        "--to",
        "png",
        "--overwrite",
        "--json",
    ]);
    let provider = &summary["results"][0]["provider"];
    assert_eq!(provider["kind"], "addon");
    for (key, value) in [
        ("id", json!("example-photo")),
        ("name", json!("Example")),
        ("version", json!("1.0.0")),
        ("protocol", json!(1)),
        ("sandbox", json!("landlock and seccomp")),
        ("deterministic", json!(true)),
    ] {
        assert_eq!(provider[key], value, "{key}");
    }
    assert_eq!(provider["fingerprint"].as_str().unwrap().len(), 64);
    assert_eq!(
        summary["results"][1]["provider"],
        json!({ "kind": "built-in" })
    );
    assert_eq!(
        home.names(),
        [
            "data",
            "good.jpg",
            "good.png",
            "good.ppm",
            "photo.heic",
            "photo.png",
            "song.wav",
            "voice.aac"
        ]
    );
}

#[test]
fn an_output_only_an_addon_writes_can_be_asked_for() {
    let home = Home::new(&converting(&format!("copy good.m4a output.m4a\n{DONE}")));
    let output = home.run(&["convert", "song.wav", "--to", "aac"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(home.at("song.m4a").is_file());
    let refused = home.json(&["convert", "song.wav", "--to", "mp3", "--json"]);
    assert_eq!(refused["results"][0]["errorKind"], "missing-addon");
    home.run(&["addons", "off"]);
    let refused = home.json(&["convert", "song.wav", "--to", "aac", "--json"]);
    assert_eq!(refused["results"][0]["errorKind"], "missing-addon");
    let error = refused["results"][0]["error"].as_str().unwrap();
    assert!(error.contains("does not write AAC itself"), "{error}");
}

#[test]
fn what_an_addon_leaves_behind_is_checked_before_it_is_published() {
    for (name, steps) in [
        ("wrong format", format!("copy good.m4a output.png\n{DONE}")),
        ("no content", format!("grow output.png 0\n{DONE}")),
        ("only zeros", format!("grow output.png 4096\n{DONE}")),
        ("another name", format!("copy good.png other.png\n{DONE}")),
        ("cut off", format!("copy cut.png output.png\n{DONE}")),
        ("too large", format!("grow output.png 5000000000\n{DONE}")),
        (
            "too many files",
            format!("copy good.png output.png\nfiles 64\n{DONE}"),
        ),
        ("a script", format!("copy script output.png\n{DONE}")),
    ] {
        let home = Home::new(&converting(&steps));
        std::fs::write(home.at("photo.png"), "mine").unwrap();
        let before = home.names();
        let summary = home.json(&["convert", "photo.heic", "--overwrite", "--json"]);
        let result = &summary["results"][0];
        assert_eq!(
            result["errorKind"], "addon-output-rejected",
            "{name}: {result}"
        );
        assert!(!result.to_string().contains("iqleb-tmp"), "{result}");
        assert_eq!(result["provider"]["id"], "example-photo");
        assert_eq!(std::fs::read(home.at("photo.png")).unwrap(), b"mine");
        assert_eq!(home.names(), before, "{name}");
    }
}

#[test]
fn a_second_name_for_the_output_cannot_be_made() {
    let home = Home::new(&converting(&format!(
        "copy good.png made.png\nlink made.png output.png\n{DONE}"
    )));
    let before = home.names();
    let summary = home.json(&["convert", "photo.heic", "--json"]);
    assert_eq!(summary["results"][0]["errorKind"], "addon-crashed");
    assert_eq!(home.names(), before);
}

#[test]
fn an_extra_file_is_never_published() {
    let steps = format!("copy good.png output.png\ncopy script extra.png\n{DONE}");
    let home = Home::new(&converting(&steps));
    let mut names = home.names();
    assert!(home.run(&["convert", "photo.heic"]).status.success());
    names.push("photo.png".to_string());
    names.sort();
    assert_eq!(home.names(), names);
}

#[test]
fn an_existing_file_is_kept_when_asked() {
    let home = Home::new(&copying());
    std::fs::write(home.at("photo.png"), "mine").unwrap();
    let summary = home.json(&["convert", "photo.heic", "--skip-existing", "--json"]);
    assert_eq!(summary["results"][0]["status"], "skipped");
    assert_eq!(std::fs::read(home.at("photo.png")).unwrap(), b"mine");
}

#[test]
fn a_reported_loss_is_shown_and_can_be_refused() {
    let steps = format!(
        "say {{\"type\":\"note\",\"code\":\"metadata-dropped\",\"text\":\"No date\"}}\ncopy good.png output.png\n{DONE}"
    );
    let home = Home::new(&converting(&steps));
    let summary = home.json(&["convert", "photo.heic", "--json"]);
    assert_eq!(
        summary["results"][0]["notes"],
        json!(["Example (example-photo): No date"])
    );
    std::fs::remove_file(home.at("photo.png")).unwrap();
    let refused = home.run(&["convert", "photo.heic", "--fail-on-loss"]);
    assert_eq!(refused.status.code(), Some(3), "{}", stderr_of(&refused));
    assert!(!home.at("photo.png").exists());
}

#[test]
fn an_option_an_addon_cannot_honour_is_refused() {
    let home = Home::new(&copying());
    let output = home.run(&["convert", "photo.heic", "--max-size", "1MB"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr_of(&output).contains("--max-size does not apply"));
    let output = home.run(&["convert", "photo.heic", "--to", "csv"]);
    assert!(stderr_of(&output).contains("only to png, jpg, bmp, tiff, webp"));
}

#[test]
fn a_dry_run_names_the_addon_and_starts_nothing() {
    let home = Home::new("hang");
    let summary = home.json(&["convert", "photo.heic", "--dry-run", "--json"]);
    let text = summary.to_string();
    assert!(
        text.contains("add-on: Example (example-photo) 1.0.0"),
        "{text}"
    );
    assert!(!home.at("photo.png").exists());
}

#[test]
fn inspect_shows_what_the_addon_answers() {
    let answer = r#"say {"type":"inspected","container":"HEIF","streams":[{"kind":"image","codec":"hevc","width":4032,"height":3024}]}"#;
    let home = Home::new(&format!("hear hello\n{HELLO}\nhear inspect\n{answer}\n"));
    let found = home.json(&["inspect", "photo.heic", "--json"]);
    assert_eq!(found["container"], "HEIF");
    assert_eq!(found["streams"][0]["width"], 4032);
    assert_eq!(found["provider"]["id"], "example-photo");
    let shown = home.run(&["inspect", "photo.heic"]);
    let text = String::from_utf8(shown.stdout).unwrap();
    assert!(
        text.contains("Read by: Example (example-photo) 1.0.0 (add-on)"),
        "{text}"
    );
}

#[test]
fn a_new_output_folder_is_made_for_an_addon_too() {
    let home = Home::new(&copying());
    let output = home.run(&["convert", "photo.heic", "--output-dir", "new"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    assert!(home.at("new/photo.png").is_file());
}

#[test]
fn an_input_no_addon_was_chosen_for_has_no_provider() {
    let home = Home::new(&copying());
    let summary = home.json(&[
        "convert",
        "photo.heic",
        "voice.aac",
        "good.ppm",
        "--to",
        "png",
        "--json",
    ]);
    let results = &summary["results"];
    assert_eq!(results[0]["provider"]["kind"], "addon");
    assert_eq!(results[1]["provider"], Value::Null);
    assert_eq!(results[2]["provider"]["kind"], "built-in");
}

#[test]
fn a_dry_run_refuses_what_the_run_refuses() {
    let home = Home::new(&copying());
    std::os::unix::fs::symlink(home.at("photo.heic"), home.at("link.png")).unwrap();
    for output in ["nowhere/x.png", "link.png"] {
        for more in [&["--json"][..], &["--json", "--dry-run"]] {
            let args = [&["convert", "photo.heic", "-o", output], more].concat();
            assert!(!home.run(&args).status.success(), "{args:?}");
        }
    }
    assert_eq!(std::fs::read(home.at("photo.heic")).unwrap(), b"input");
}

#[test]
fn without_a_home_folder_addons_are_off() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("photo.heic"), "input").unwrap();
    for command in ["convert", "inspect"] {
        let mut run = iqleb();
        let output = run
            .current_dir(folder.path())
            .env_remove("HOME")
            .env_remove("XDG_DATA_HOME")
            .args([command, "photo.heic"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        let error = stderr_of(&output);
        assert!(
            error.contains("An add-on that you install yourself"),
            "{error}"
        );
    }
}

#[test]
fn an_addon_is_not_used_for_pipes_fanning_out_or_other_questions() {
    let home = Home::new(&copying());
    for args in [
        &["convert", "photo.heic", "-o", "-", "--to", "png"][..],
        &[
            "convert",
            "photo.heic",
            "good.ppm",
            "--combine",
            "-o",
            "all.pdf",
        ],
        &["convert", "photo.heic", "--sheet", "all", "--to", "csv"],
    ] {
        let error = stderr_of(&home.run(args));
        assert!(error.contains("one named file"), "{args:?}: {error}");
    }
    let error = stderr_of(&home.run(&["inspect", "photo.heic", "--list-sheets"]));
    assert!(error.contains("--list-sheets does not apply"), "{error}");
}

#[test]
fn an_addon_converts_with_the_program_you_named() {
    let home = Home::new(&copying());
    let tool = home.at("tool");
    std::fs::copy(program(), &tool).unwrap();
    let steps = [
        "copy good.png part.png",
        r#"say {"type":"run","args":["copy","part.png","output.png"]}"#,
        "hear ran",
        DONE,
    ];
    home.install_with(&converting(&steps.join("\n")), Some(&tool));
    let result = &home.json(&["convert", "photo.heic", "--to", "png", "--json"])["results"][0];
    assert_eq!(result["status"], "converted", "{result}");
    let used = &result["provider"]["program"];
    assert_eq!(used["name"], "fake program");
    assert_eq!(used["path"], tool.display().to_string());
    assert_eq!(used["version"], "fake program 2.3.1 (test)");
    assert_eq!(used["sha256"].as_str().unwrap().len(), 64);

    std::fs::remove_file(&tool).unwrap();
    std::fs::remove_file(home.at("photo.png")).unwrap();
    let result = &home.json(&["convert", "photo.heic", "--to", "png", "--json"])["results"][0];
    assert_eq!(result["errorKind"], "program-missing", "{result}");
    assert_eq!(result["provider"]["program"]["version"], Value::Null);
}

pub fn formats(home: &Home, args: &[&str]) -> String {
    let output = home.run(&[&["formats"], args].concat());
    assert!(output.status.success(), "{}", stderr_of(&output));
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn formats_labels_the_routes_of_an_enabled_addon_and_only_those() {
    let home = Home::new(&converting(DONE));
    let on = formats(&home, &[]);
    let (_, own) = on.split_once("(add-on 'example-photo'):\n").unwrap();
    let (own, needs) = own.split_once("Needs an add-on").unwrap();
    assert!(own.contains("  heic:          to png (add-on)"), "{own}");
    assert!(own
        .lines()
        .all(|line| line.is_empty() || line.contains("(add-on)")));
    assert!(needs.contains("  heic:          to "));
    assert!(!needs.contains("(add-on)"));
    let catalog: Value = serde_json::from_str(&formats(&home, &["--json"])).unwrap();
    let route = |output: &str| {
        let routes = catalog["addonRoutes"].as_array().unwrap();
        let found = routes
            .iter()
            .find(|route| route["input"] == "heic" && route["output"] == output);
        found.unwrap()["providers"].clone()
    };
    assert_eq!(
        route("png"),
        json!([{ "kind": "addon", "id": "example-photo", "name": "Example", "version": "1.0.0" }])
    );
    assert_eq!(route("webp"), Value::Null);
    std::fs::write(home.at("data/iqleb/addons/example-photo/script"), "other").unwrap();
    assert!(!formats(&home, &[]).contains("(add-on"));
}

#[test]
fn formats_is_the_same_with_addons_off_as_without_one() {
    let home = Home::new(&converting(DONE));
    assert!(home.run(&["addons", "off"]).status.success());
    let empty = tempfile::tempdir().unwrap();
    for args in [&["formats"][..], &["formats", "--json"]] {
        let without = iqleb()
            .args(args)
            .env("XDG_DATA_HOME", empty.path())
            .output()
            .unwrap();
        assert_eq!(home.run(args).stdout, without.stdout);
    }
}

#[test]
fn the_addon_is_named_before_it_starts() {
    let home = Home::new("hang");
    let mut running = home
        .command(&["convert", "photo.heic", "--to", "png"])
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = String::new();
    let mut lines = std::io::BufReader::new(running.stderr.take().unwrap());
    std::io::BufRead::read_line(&mut lines, &mut first).unwrap();
    running.kill().unwrap();
    running.wait().unwrap();
    assert_eq!(first, "Using the add-on Example (example-photo) 1.0.0.\n");
}

#[test]
fn an_addon_does_not_replace_a_file_unless_told_to() {
    let home = Home::new(&copying());
    std::fs::write(home.at("photo.png"), "mine").unwrap();
    let refused = home.json(&["convert", "photo.heic", "--json"]);
    assert_eq!(refused["results"][0]["errorKind"], "output-exists");
    assert_eq!(std::fs::read(home.at("photo.png")).unwrap(), b"mine");
    let output = home.run(&["convert", "photo.heic", "--overwrite"]);
    assert!(output.status.success(), "{}", stderr_of(&output));
    let good = std::fs::read(home.at("good.png")).unwrap();
    assert_eq!(std::fs::read(home.at("photo.png")).unwrap(), good);
}
