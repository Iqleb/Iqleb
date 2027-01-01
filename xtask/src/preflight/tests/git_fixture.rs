use super::*;

pub(in crate::preflight) fn git_in(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?} failed");
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

pub(in crate::preflight) fn saved_summary(root: &Path) -> String {
    let saved = std::fs::read_dir(root.join(".git"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.to_string_lossy().contains("iqleb-preflight-"))
        .unwrap();
    std::fs::read_to_string(saved).unwrap()
}
