#![cfg(all(feature = "addons", target_os = "linux"))]

use std::path::Path;
use std::process::Command;

use iqleb_core::{
    convert, resolve_addon, AddonStore, ConvertOptions, IqlebError, OutputFormat, ADDON_ROUTES,
};
use iqleb_formats::{hex, Sha256};

const HOME: &str = "IQLEB_TEST_LIBRARY_HOME";
const ASKS: &str = "IQLEB_TEST_LIBRARY_ASKS";

fn install(store: &AddonStore) {
    store.set_on(true).unwrap();
    let folder = store.folder().join("example-photo");
    std::fs::create_dir(&folder).unwrap();
    let program = std::fs::read("/bin/true").unwrap();
    std::fs::copy("/bin/true", folder.join("addon")).unwrap();
    let mut sum = Sha256::new();
    sum.update(&program);
    let platform = format!("linux-{}", std::env::consts::ARCH);
    let manifest = serde_json::json!({
        "manifest": 1, "id": "example-photo", "name": "Example", "publisher": "Nobody",
        "version": "1.0.0", "protocol": [1], "executable": { platform: "addon" },
        "files": { "addon": hex(&sum.finish()) },
        "routes": [{ "input": "heic", "output": "png" }],
        "licence": "MIT", "licenceFile": "addon", "patentNote": "None known.",
        "permissions": { "network": false }, "deterministic": true
    });
    std::fs::write(folder.join("addon.json"), manifest.to_string()).unwrap();
    let sheet = store.show("example-photo").unwrap();
    store.enable(&sheet, None).unwrap();
}

fn call_the_library(home: &Path) {
    let run = |input: &str, output: &str, to| {
        let options = ConvertOptions {
            to,
            ..Default::default()
        };
        convert(&home.join(input), &home.join(output), &options, |_| {})
    };
    let refused = run("photo.heic", "photo.png", OutputFormat::Png);
    assert!(matches!(refused, Err(IqlebError::MissingAddon(_))));
    run("table.csv", "table.json", OutputFormat::Json).unwrap();
}

fn ask_for_the_addon(home: &Path) {
    let route = ADDON_ROUTES
        .iter()
        .find(|route| route.input == "heic" && route.output == "png")
        .unwrap();
    let store = AddonStore::open_default().unwrap();
    let addon = resolve_addon(&store, route, &home.join("photo.heic")).unwrap();
    assert!(Command::new(addon.executable).status().unwrap().success());
}

fn traced(home: &Path, asks: bool) -> String {
    let log = home.join("trace");
    let mut caller = Command::new("strace");
    caller
        .args([
            "-f",
            "-qq",
            "-s",
            "4096",
            "-e",
            "trace=%file,%process",
            "-o",
        ])
        .arg(&log)
        .arg("--")
        .arg(std::env::current_exe().unwrap())
        .args(["the_library_uses_no_enabled_addon", "--nocapture"])
        .env(HOME, home)
        .env("XDG_DATA_HOME", home.join("data"));
    if asks {
        caller.env(ASKS, "1");
    }
    let output = caller.output().expect("this test needs strace");
    assert!(output.status.success(), "{output:?}");
    std::fs::read_to_string(log).unwrap()
}

fn programs(trace: &str) -> usize {
    trace.matches("execve(").count()
}

#[test]
fn the_library_uses_no_enabled_addon_unless_the_caller_asks_for_one() {
    if let Some(home) = std::env::var_os(HOME) {
        return match std::env::var_os(ASKS) {
            Some(_) => ask_for_the_addon(Path::new(&home)),
            None => call_the_library(Path::new(&home)),
        };
    }
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join("photo.heic"), "input").unwrap();
    std::fs::write(home.path().join("table.csv"), "a,b\n1,2\n").unwrap();
    let data = home.path().join("data/iqleb");
    install(&AddonStore::at(data.clone()));
    let quiet = traced(home.path(), false);
    assert!(quiet.contains("table.json"));
    assert!(!quiet.contains(data.to_str().unwrap()), "{quiet}");
    assert_eq!(programs(&quiet), 1);
    let asked = traced(home.path(), true);
    assert!(asked.contains(data.join("addons/example-photo/addon").to_str().unwrap()));
    assert_eq!(programs(&asked), 2);
}
