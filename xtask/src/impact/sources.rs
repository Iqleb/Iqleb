use std::collections::BTreeMap;
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::process::{Command, Stdio};

pub(crate) type Sources = BTreeMap<String, String>;

pub(crate) fn at_commit(root: &Path, commit: &str) -> Result<Sources, String> {
    let listing = git(root, &["ls-tree", "-r", "-z", "--full-tree", commit], "")?;
    let mut paths = Vec::new();
    let mut requests = String::new();
    for entry in String::from_utf8_lossy(&listing).split('\0') {
        let Some((object, path)) = entry.split_once('\t') else {
            continue;
        };
        if path.ends_with(".rs") {
            paths.push(path.to_string());
            requests.push_str(object.rsplit(' ').next().unwrap_or(""));
            requests.push('\n');
        }
    }
    let answers = git(root, &["cat-file", "--batch"], &requests)?;
    let mut rest = answers.as_slice();
    let mut sources = Sources::new();
    for path in paths {
        let (content, after) =
            split_blob(rest).ok_or_else(|| format!("git cat-file gave no content for {path}"))?;
        sources.insert(path, source_text(content));
        rest = after;
    }
    Ok(sources)
}

pub(crate) fn in_work_tree(root: &Path) -> Result<Sources, String> {
    let args = [
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
        "--",
        "*.rs",
    ];
    let listing = git(root, &args, "")?;
    let mut sources = Sources::new();
    for path in String::from_utf8_lossy(&listing).split_terminator('\0') {
        match std::fs::read(root.join(path)) {
            Ok(content) => {
                sources.insert(path.to_string(), source_text(&content));
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(format!("failed to read {path}: {error}")),
        }
    }
    Ok(sources)
}

fn split_blob(answers: &[u8]) -> Option<(&[u8], &[u8])> {
    let header_end = answers.iter().position(|byte| *byte == b'\n')?;
    let header = std::str::from_utf8(&answers[..header_end]).ok()?;
    let size: usize = header.rsplit(' ').next()?.parse().ok()?;
    let start = header_end + 1;
    let end = start.checked_add(size)?;
    Some((answers.get(start..end)?, answers.get(end + 1..)?))
}

fn source_text(content: &[u8]) -> String {
    String::from_utf8_lossy(content).replace("\r\n", "\n")
}

pub(super) fn git(root: &Path, args: &[&str], input: &str) -> Result<Vec<u8>, String> {
    let failed = |reason: String| format!("git {} failed: {reason}", args.join(" "));
    let mut child = Command::new("git")
        .current_dir(root)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| failed(error.to_string()))?;
    let stdin = child.stdin.take();
    let output = std::thread::scope(|scope| {
        scope.spawn(move || stdin.map(|mut stdin| stdin.write_all(input.as_bytes())));
        child.wait_with_output()
    })
    .map_err(|error| failed(error.to_string()))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(failed(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ))
    }
}
