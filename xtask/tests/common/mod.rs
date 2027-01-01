pub mod git;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

pub const SHARED_BUILD: &str = "IQLEB_BENCH_SHARED_BUILD";

#[cfg(windows)]
pub fn write_executable(path: &Path, body: impl AsRef<[u8]>) {
    std::fs::write(path, body).unwrap();
}

#[cfg(unix)]
pub fn write_executable(path: &Path, body: impl AsRef<[u8]>) {
    use std::io::Write;

    let mut writer = Command::new("sh")
        .args(["-c", r#"cat > "$0" && chmod 755 "$0""#])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    writer
        .stdin
        .take()
        .unwrap()
        .write_all(body.as_ref())
        .unwrap();
    assert!(writer.wait().unwrap().success());
}

pub fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

pub fn read_json(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

pub fn path_str(path: &Path) -> &str {
    path.to_str().unwrap()
}

pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

pub fn xtask(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

pub fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

pub fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

pub fn preflight_steps(list: &str) -> Vec<String> {
    let source = include_str!("../../src/preflight/steps.rs");
    let start = source
        .find(&format!("const {list}: &[&str] = &["))
        .expect(list);
    let body = &source[start..];
    body[..body.find("];").unwrap()]
        .split('"')
        .skip(1)
        .step_by(2)
        .map(String::from)
        .collect()
}

pub fn read_repo_file(relative: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    std::fs::read_to_string(root.join(relative))
        .unwrap()
        .replace("\r\n", "\n")
}

pub fn built_iqleb() -> PathBuf {
    let output = Command::new("cargo")
        .args(["test", "--workspace", "--locked", "--no-run"])
        .args(["--features", "iqleb/ts-export", "--test", "program_starts"])
        .arg("--message-format=json-render-diagnostics")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|message| {
            message["target"]["name"] == "iqleb" && message["profile"]["test"] == false
        })
        .find_map(|message| message["executable"].as_str().map(PathBuf::from))
        .unwrap()
}
