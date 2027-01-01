use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::exec_ready::write_executable;

fn staged_scripts() -> tempfile::TempDir {
    let staged = tempfile::tempdir().expect("create a staging directory");
    for script in ["install.sh", "uninstall.sh"] {
        fs::copy(repo_script(script), staged.path().join(script)).expect("stage a script");
    }
    crate::linux_actions::write_all(staged.path()).expect("generate the actions");
    staged
}

fn repo_script(script: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../scripts/linux")
        .join(script)
}

fn file_names(dir: &Path) -> BTreeSet<OsString> {
    fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("reading {}: {e}", dir.display()))
        .map(|entry| entry.expect("read a directory entry").file_name())
        .collect()
}

fn run(scripts: &Path, script: &str, home: &Path, bin: &Path, xdg: &[(&str, &Path)]) -> String {
    let output = Command::new("bash")
        .arg(scripts.join(script))
        .env_clear()
        .env("HOME", home)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .envs(xdg.iter().copied())
        .output()
        .expect("run bash");
    assert!(
        output.status.success(),
        "{script} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn assert_caja_round_trip(set_xdg_config_home: bool) {
    let staged = staged_scripts();
    let scripts = staged.path();
    let root = tempfile::tempdir().expect("create a temporary directory");
    let home = root.path().join("home");
    let bin = root.path().join("bin");
    let config = if set_xdg_config_home {
        root.path().join("xdg")
    } else {
        home.join(".config")
    };
    let xdg = [("XDG_CONFIG_HOME", config.as_path())];
    let xdg = if set_xdg_config_home { &xdg[..] } else { &[] };
    let installed = config.join("caja/scripts/Convert with Iqleb");
    let older_install = home.join(".local/share/caja/scripts/Convert with Iqleb");
    fs::create_dir(&home).expect("create a home directory");
    fs::create_dir(&bin).expect("create a bin directory");
    symlink("/bin/sh", bin.join("caja")).expect("put a caja stub on PATH");

    let stdout = run(scripts, "install.sh", &home, &bin, xdg);

    assert_eq!(
        file_names(&installed),
        file_names(&scripts.join("nautilus"))
    );
    assert!(
        stdout.contains(&format!("{}/", installed.display())),
        "{stdout}"
    );
    assert!(!home.join(".local/share/caja").exists());
    assert_eq!(home.join(".config/caja").exists(), !set_xdg_config_home);

    fs::create_dir_all(&older_install).expect("plant an older install");
    run(scripts, "uninstall.sh", &home, &bin, xdg);

    assert!(!installed.exists());
    assert!(!older_install.exists());
}

#[test]
fn caja_scripts_install_to_and_uninstall_from_home_config() {
    assert_caja_round_trip(false);
}

#[test]
fn caja_scripts_install_to_and_uninstall_from_xdg_config_home() {
    assert_caja_round_trip(true);
}

fn xdg_sandbox() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let root = tempfile::tempdir().expect("create a temporary directory");
    let home = root.path().join("home");
    let bin = root.path().join("bin");
    fs::create_dir(&home).expect("create a home directory");
    fs::create_dir(&bin).expect("create a bin directory");
    for manager in ["nautilus", "nemo", "dolphin", "thunar"] {
        symlink("/bin/sh", bin.join(manager)).expect("put a file manager stub on PATH");
    }
    (root, home, bin)
}

#[test]
fn data_and_config_dirs_follow_xdg_variables() {
    let staged = staged_scripts();
    let scripts = staged.path();
    let (root, home, bin) = xdg_sandbox();
    let data = root.path().join("data");
    let config = root.path().join("config");
    let xdg = [
        ("XDG_DATA_HOME", data.as_path()),
        ("XDG_CONFIG_HOME", config.as_path()),
    ];

    run(scripts, "install.sh", &home, &bin, &xdg);

    let generated = file_names(&scripts.join("nautilus"));
    for manager in ["nautilus", "nemo"] {
        let dest = data.join(manager).join("scripts/Convert with Iqleb");
        assert_eq!(file_names(&dest), generated);
    }
    assert!(data
        .join("kio/servicemenus/iqleb-convert-csv.desktop")
        .exists());
    assert!(config.join("Thunar/uca.xml").exists());
    assert!(home
        .join(".local/share/nautilus/scripts/Convert with Iqleb")
        .exists());
    assert!(!home.join(".local/share/nemo").exists());
    assert!(!home.join(".local/share/kio").exists());
    assert!(!home.join(".config/Thunar").exists());

    run(scripts, "uninstall.sh", &home, &bin, &xdg);

    for manager in ["nautilus", "nemo"] {
        assert!(!data
            .join(manager)
            .join("scripts/Convert with Iqleb")
            .exists());
    }
    assert!(!home
        .join(".local/share/nautilus/scripts/Convert with Iqleb")
        .exists());
    let remaining = fs::read_dir(data.join("kio/servicemenus"))
        .expect("read servicemenus")
        .count();
    assert_eq!(remaining, 0);
}

#[test]
fn empty_xdg_variables_fall_back_to_home_defaults() {
    let staged = staged_scripts();
    let scripts = staged.path();
    let (_root, home, bin) = xdg_sandbox();
    let empty = Path::new("");
    let xdg = [("XDG_DATA_HOME", empty), ("XDG_CONFIG_HOME", empty)];

    run(scripts, "install.sh", &home, &bin, &xdg);

    assert!(home
        .join(".local/share/nautilus/scripts/Convert with Iqleb")
        .exists());
    assert!(home
        .join(".local/share/nemo/scripts/Convert with Iqleb")
        .exists());
    assert!(home.join(".local/share/kio/servicemenus").exists());
    assert!(home.join(".config/Thunar/uca.xml").exists());

    run(scripts, "uninstall.sh", &home, &bin, &xdg);

    assert!(!home
        .join(".local/share/nautilus/scripts/Convert with Iqleb")
        .exists());
}

fn checkout_with_cargo_stub(cargo_body: &str) -> (tempfile::TempDir, PathBuf, PathBuf) {
    let (root, home, bin) = xdg_sandbox();
    let scripts = root.path().join("checkout/scripts/linux");
    fs::create_dir_all(&scripts).expect("create a scripts directory");
    fs::create_dir(root.path().join("checkout/xtask")).expect("create an xtask directory");
    fs::write(root.path().join("checkout/xtask/Cargo.toml"), "").expect("mark a checkout");
    fs::copy(repo_script("install.sh"), scripts.join("install.sh")).expect("copy install.sh");
    write_executable(&bin.join("cargo"), cargo_body);
    (root, home, bin)
}

fn install_from(root: &Path, home: &Path, bin: &Path) -> bool {
    Command::new("bash")
        .arg(root.join("checkout/scripts/linux/install.sh"))
        .env_clear()
        .env("HOME", home)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .output()
        .expect("run bash")
        .status
        .success()
}

#[test]
fn install_generates_the_actions_in_a_checkout_before_copying_them() {
    let (root, home, bin) = checkout_with_cargo_stub(
        r#"#!/bin/sh
[ "$*" = "xtask gen-linux-actions" ] || exit 1
mkdir -p scripts/linux/nautilus scripts/linux/kde scripts/linux/xfce
touch scripts/linux/nautilus/a.sh scripts/linux/kde/iqleb-convert-a.desktop
touch scripts/linux/xfce/iqleb-uca-fragment.xml
"#,
    );

    assert!(install_from(root.path(), &home, &bin));

    assert!(home
        .join(".local/share/nautilus/scripts/Convert with Iqleb/a.sh")
        .exists());
    assert!(home
        .join(".local/share/kio/servicemenus/iqleb-convert-a.desktop")
        .exists());
}

#[test]
fn install_stops_before_copying_when_generation_fails() {
    let (root, home, bin) =
        checkout_with_cargo_stub("#!/bin/sh\n[ \"$1\" = --ready ] && exit 0\nexit 1\n");

    assert!(!install_from(root.path(), &home, &bin));

    assert!(!home.join(".local").exists());
    assert!(!home.join(".config").exists());
}

#[test]
fn install_outside_a_checkout_without_generated_actions_installs_nothing() {
    let (root, home, bin) = xdg_sandbox();
    let scripts = root.path().join("checkout/scripts/linux");
    fs::create_dir_all(&scripts).expect("create a scripts directory");
    fs::copy(repo_script("install.sh"), scripts.join("install.sh")).expect("copy install.sh");

    assert!(!install_from(root.path(), &home, &bin));

    assert!(!home.join(".local").exists());
    assert!(!home.join(".config").exists());
}

#[test]
fn a_new_thunar_file_keeps_the_actions_of_the_system() {
    let staged = staged_scripts();
    let (root, home, bin) = xdg_sandbox();
    let system = root.path().join("etc");
    fs::create_dir_all(system.join("Thunar")).expect("create the system directory");
    fs::write(
        system.join("Thunar/uca.xml"),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<actions>\n<action>\n  <name>Open Terminal Here</name>\n</action>\n</actions>\n",
    )
    .expect("write the system actions");

    let xdg = [("XDG_CONFIG_DIRS", system.as_path())];
    run(staged.path(), "install.sh", &home, &bin, &xdg);

    let uca = fs::read_to_string(home.join(".config/Thunar/uca.xml")).expect("read uca.xml");
    assert!(uca.contains("Open Terminal Here"), "{uca}");
    assert!(uca.contains("com.iqleb.desktop.convert.csv"), "{uca}");
    assert_eq!(uca.matches("\n<actions>\n").count(), 1);
    assert!(uca.ends_with("</action>\n</actions>\n"));
    assert_eq!(uca.matches("\n</actions>\n").count(), 1);

    let stdout = run(staged.path(), "uninstall.sh", &home, &bin, &xdg);
    assert!(stdout.contains("still holds Iqleb's Thunar actions"));
}

#[test]
fn installing_again_removes_entries_that_are_no_longer_generated() {
    let staged = staged_scripts();
    let (_root, home, bin) = xdg_sandbox();
    let scripts = home.join(".local/share/nautilus/scripts/Convert with Iqleb");
    let menus = home.join(".local/share/kio/servicemenus");
    fs::create_dir_all(&scripts).expect("create the scripts folder");
    fs::create_dir_all(&menus).expect("create the menu folder");
    for stale in [
        scripts.join("Convert to Old.sh"),
        menus.join("iqleb-convert-old.desktop"),
        menus.join("other.desktop"),
    ] {
        fs::write(stale, "").expect("plant an entry");
    }

    run(staged.path(), "install.sh", &home, &bin, &[]);

    assert_eq!(
        file_names(&scripts),
        file_names(&staged.path().join("nautilus"))
    );
    assert!(!menus.join("iqleb-convert-old.desktop").exists());
    assert!(menus.join("other.desktop").exists());
}

#[test]
fn install_fails_when_an_entry_cannot_be_copied() {
    let staged = staged_scripts();
    let (_root, home, bin) = xdg_sandbox();
    fs::create_dir_all(home.join(".local/share")).expect("create the data folder");
    fs::write(home.join(".local/share/nautilus"), "").expect("block the scripts folder");

    let output = Command::new("bash")
        .arg(staged.path().join("install.sh"))
        .env_clear()
        .env("HOME", &home)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .output()
        .expect("run bash");

    assert!(!output.status.success());
    assert!(!String::from_utf8_lossy(&output.stdout).contains("Installed"));
}
