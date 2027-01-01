use std::process::Command;

const _: Option<&str> = option_env!("IQLEB_CHECKOUT");

fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn build_input(name: &str, git_args: &[&str]) -> String {
    println!("cargo:rerun-if-env-changed={name}");
    std::env::var(name)
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(|| git(git_args))
        .unwrap_or_default()
}

fn main() {
    if std::env::var("TARGET").as_deref() == Ok("x86_64-unknown-linux-gnu") {
        println!("cargo:rustc-link-arg-bin=iqleb-app=-Wl,--wrap=pidfd_spawnp,--wrap=pidfd_getpid");
    }
    if let Some(head_log) = git(&[
        "rev-parse",
        "--path-format=absolute",
        "--git-path",
        "logs/HEAD",
    ]) {
        println!("cargo:rerun-if-changed={head_log}");
    }
    println!(
        "cargo:rustc-env=IQLEB_BUILD_EPOCH={}",
        build_input("SOURCE_DATE_EPOCH", &["log", "-1", "--format=%ct"])
    );
    println!(
        "cargo:rustc-env=IQLEB_BUILD_COMMIT={}",
        build_input("IQLEB_BUILD_COMMIT", &["rev-parse", "--short=9", "HEAD"])
    );
    tauri_build::build()
}
