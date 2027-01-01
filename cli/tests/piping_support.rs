use crate::common::{iqleb, stderr_of};

pub(super) const CSV: &str = "id,name\n1,Amina\n2,Omar\n";

pub(super) const SAMPLE_ROWS: usize = 10_000;

pub(super) fn refusal_without_reading_stdin(
    args: &[&str],
    env: &[(&str, &str)],
) -> std::process::Output {
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    let mut command = iqleb();
    for (name, value) in env {
        command.env(name, value);
    }
    let mut child = command
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn iqleb");
    let held_open = child.stdin.take().expect("piped stdin");
    let deadline = Instant::now() + Duration::from_secs(20);
    while child.try_wait().expect("poll iqleb").is_none() {
        if Instant::now() > deadline {
            child.kill().expect("kill iqleb");
            let _ = child.wait();
            panic!("iqleb kept waiting for standard input instead of refusing: {args:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    drop(held_open);
    child.wait_with_output().expect("collect iqleb output")
}

pub(super) fn assert_refused_before_stdin(args: &[&str], env: &[(&str, &str)], expected: &str) {
    let out = refusal_without_reading_stdin(args, env);
    assert!(!out.status.success(), "must be refused: {args:?}");
    assert!(
        stderr_of(&out).contains(expected),
        "expected {expected:?} in: {}",
        stderr_of(&out)
    );
}
