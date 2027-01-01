use super::git_fixture::git_in;
use super::*;

#[test]
fn run_with_stdin_actually_pipes_the_given_bytes() {
    let repo = tempfile::tempdir().unwrap();
    git_in(repo.path(), &["init", "--quiet"]);
    let output = run_with_stdin(repo.path(), "git", &["hash-object", "--stdin"], b"hello\n")
        .expect("git hash-object should run");
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        "ce013625030ba8dba906f756967f9e9ca394464a"
    );
}

const STDIN_PROBE_ENV: &str = "IQLEB_PREFLIGHT_STDIN_PROBE";

#[test]
fn stdin_probe_child() {
    if std::env::var_os(STDIN_PROBE_ENV).is_none() {
        return;
    }
    let repo = tempfile::tempdir().unwrap();
    run_command(repo.path(), "git", &["hash-object", "--stdin"]).unwrap();
}

#[test]
fn run_command_gives_a_step_eof_while_the_caller_holds_stdin_open() {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["stdin_probe_child", "--nocapture"])
        .env(STDIN_PROBE_ENV, "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + std::time::Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("step blocked reading the caller's open stdin");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    assert!(status.success());
}
