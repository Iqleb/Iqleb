use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

const VARIABLE: &str = "IQLEB_CHECKOUT";

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
}

fn line_naming_the_checkout(file: &str) -> String {
    std::fs::read_to_string(root().join(file))
        .unwrap()
        .lines()
        .find(|line| line.contains(VARIABLE))
        .unwrap_or_default()
        .to_string()
}

fn assert_reads_the_checkout(source: &Path) {
    let text = std::fs::read_to_string(source).unwrap();
    assert!(
        text.contains(&format!("option_env!(\"{VARIABLE}\")")),
        "{}",
        source.display()
    );
}

fn write_checkout(dir: &Path) {
    let name = dir.file_name().unwrap().to_str().unwrap();
    let package = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n")
    };
    let reads = line_naming_the_checkout("core-formats/src/lib.rs");
    let old = SystemTime::now() - Duration::from_secs(3600);
    for (file, text) in [
        (
            ".cargo/config.toml",
            format!(
                "[env]\n{}\n",
                line_naming_the_checkout(".cargo/config.toml")
            ),
        ),
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"bottom\", \"top\"]\nresolver = \"2\"\n".to_string(),
        ),
        ("bottom/Cargo.toml", package("bottom")),
        (
            "bottom/src/lib.rs",
            format!("{reads}\npub const NAME: &str = \"{name}\";\n"),
        ),
        (
            "top/Cargo.toml",
            package("top") + "[dependencies]\nbottom = { path = \"../bottom\" }\n",
        ),
        (
            "top/build.rs",
            format!(
                "{}\nfn main() {{\n    println!(\"cargo:rerun-if-changed=build.rs\");\n    \
                 println!(\"cargo:rustc-env=BUILT_IN={name}\");\n}}\n",
                line_naming_the_checkout("src-tauri/build.rs")
            ),
        ),
        (
            "top/src/main.rs",
            format!("fn main() {{\n    println!(\"{{}} {name} {{}}\", bottom::NAME, env!(\"BUILT_IN\"));\n}}\n"),
        ),
    ] {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        let written = std::fs::File::options().write(true).open(&path).unwrap();
        written.set_modified(old).unwrap();
    }
}

fn cargo_command(checkout: &Path, target: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("cargo");
    command
        .current_dir(checkout)
        .args(args)
        .arg("--offline")
        .env("CARGO_TARGET_DIR", target)
        .env_remove("CARGO_BUILD_BUILD_DIR")
        .env(VARIABLE, "another checkout")
        .env_remove("RUSTC_WORKSPACE_WRAPPER")
        .stdin(Stdio::null());
    command
}

fn cargo(checkout: &Path, target: &Path, args: &[&str]) -> (String, String) {
    let output = cargo_command(checkout, target, args).output().unwrap();
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "{errors}");
    (String::from_utf8_lossy(&output.stdout).into_owned(), errors)
}

#[test]
fn a_checkout_runs_its_own_code_in_a_target_directory_it_shares() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    let checkouts = ["first", "second"].map(|name| dir.path().join(name));
    for checkout in &checkouts {
        write_checkout(checkout);
    }
    for turn in 0..4 {
        let checkout = &checkouts[turn % 2];
        let name = checkout.file_name().unwrap().to_str().unwrap();
        let (printed, _) = cargo(checkout, &target, &["run", "--quiet"]);
        assert_eq!(
            printed.trim(),
            format!("{name} {name} {name}"),
            "turn {turn}"
        );
        let (_, again) = cargo(checkout, &target, &["build", "--verbose"]);
        assert_eq!(again.matches("Fresh").count(), 2, "{again}");
    }
}

#[test]
fn every_build_script_and_bottom_crate_reads_the_checkout() {
    let output = Command::new("cargo")
        .current_dir(root())
        .args([
            "metadata",
            "--no-deps",
            "--offline",
            "--format-version",
            "1",
        ])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut bottom = Vec::new();
    for package in metadata["packages"].as_array().unwrap() {
        let builds_on_the_workspace =
            package["dependencies"]
                .as_array()
                .unwrap()
                .iter()
                .any(|dependency| {
                    dependency["path"].is_string()
                        && dependency["kind"].is_null()
                        && dependency["optional"] == false
                        && dependency["target"].is_null()
                });
        let manifest = Path::new(package["manifest_path"].as_str().unwrap());
        let script = manifest.with_file_name("build.rs");
        if script.is_file() {
            assert_reads_the_checkout(&script);
        }
        if builds_on_the_workspace {
            continue;
        }
        let library = manifest.with_file_name("src").join("lib.rs");
        assert_reads_the_checkout(&library);
        bottom.push(package["name"].as_str().unwrap());
    }
    bottom.sort_unstable();
    assert_eq!(
        bottom,
        ["iqleb-addon-author", "iqleb-formats", "iqleb-image"]
    );
}

#[test]
fn cargo_command_clears_inherited_cargo_build_build_dir() {
    let command = cargo_command(Path::new("checkout"), Path::new("target"), &["build"]);
    assert!(command
        .get_envs()
        .any(|(key, value)| key == "CARGO_BUILD_BUILD_DIR" && value.is_none()));
}
