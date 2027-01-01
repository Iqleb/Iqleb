use std::io::{Read, Seek};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(120);

pub(crate) fn run_tool(command: &mut Command) -> String {
    outputs_of(command).0
}

pub(crate) fn outputs_of(command: &mut Command) -> (String, String) {
    run_within(command, LIMIT).unwrap_or_else(|error| panic!("{error}"))
}

pub(crate) fn run_within(
    command: &mut Command,
    limit: Duration,
) -> Result<(String, String), String> {
    let mut stdout = tempfile::tempfile().expect("a file for the output");
    let mut stderr = tempfile::tempfile().expect("a file for the errors");
    command
        .stdin(Stdio::null())
        .stdout(stdout.try_clone().expect("the output handle"))
        .stderr(stderr.try_clone().expect("the error handle"));
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    let mut child = command
        .spawn()
        .map_err(|error| format!("could not start {command:?}: {error}"))?;
    let deadline = Instant::now() + limit;
    let status = loop {
        if let Some(status) = child.try_wait().expect("wait for the tool") {
            break status;
        }
        if Instant::now() >= deadline {
            stop(&mut child);
            return Err(format!("{command:?} ran longer than {limit:?}"));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let read = |file: &mut std::fs::File| {
        let mut bytes = Vec::new();
        file.rewind().expect("rewind the output");
        file.read_to_end(&mut bytes).expect("read the output");
        bytes
    };
    let errors = String::from_utf8_lossy(&read(&mut stderr)).into_owned();
    let output = read(&mut stdout);
    if !status.success() {
        return Err(format!(
            "{command:?} failed: {status}\n{errors}\n{}",
            String::from_utf8_lossy(&output)
        ));
    }
    let output = String::from_utf8(output).map_err(|error| format!("{command:?}: {error}"))?;
    Ok((output, errors))
}

fn stop(child: &mut Child) {
    let id = child.id();
    let mut tree = if cfg!(windows) {
        let mut tree = Command::new("taskkill");
        tree.args(["/T", "/F", "/PID", &id.to_string()]);
        tree
    } else {
        let mut tree = Command::new("kill");
        tree.args(["-KILL", "--", &format!("-{id}")]);
        tree
    };
    let _ = tree.stdin(Stdio::null()).status();
    let _ = child.kill();
    let _ = child.wait();
}
