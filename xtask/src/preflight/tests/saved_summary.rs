use super::git_fixture::{git_in, saved_summary};
use super::*;

fn saved_files(git_dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(git_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("iqleb-preflight-"))
        .collect();
    names.sort();
    names
}

#[test]
fn a_full_summary_is_saved_with_its_head_and_a_fast_one_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let git = |args: &[&str]| git_in(root, args);
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "-m", "c"]);
    let head = command_stdout(root, "git", &["rev-parse", "HEAD"]);
    let results = [StepResult {
        name: "fmt".to_string(),
        outcome: Outcome::Pass,
        elapsed_secs: 0.1,
        detail: Vec::new(),
        build_secs: None,
    }];
    print_summary(Profile::Fast, root, &head, "(unavailable)", &results);
    assert!(saved_files(&root.join(".git")).is_empty());
    print_summary(Profile::Full, root, &head, "(unavailable)", &results);
    let names = saved_files(&root.join(".git"));
    assert_eq!(names.len(), 1);
    assert!(names[0].ends_with(".txt"));
    let text = std::fs::read_to_string(root.join(".git").join(&names[0])).unwrap();
    assert!(text.starts_with(&format!("HEAD {head}\nTREE ")));
    assert!(text.contains("\nDIRTY no\n---\nROOT  "));
    assert!(text.contains("PASS  fmt  (0.1s)\n"));
    std::fs::write(root.join("scratch"), "x").unwrap();
    print_summary(Profile::Full, root, &head, "(unavailable)", &results);
    let text = std::fs::read_to_string(root.join(".git").join(&names[0])).unwrap();
    assert!(text.contains("\nDIRTY yes\n---\n"));
}

#[test]
fn the_saved_base_is_the_origin_main_the_run_started_from() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let git = |args: &[&str]| git_in(root, args);
    git(&["init", "-q", "-b", "main"]);
    git(&["commit", "-q", "--allow-empty", "-m", "start"]);
    git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(&["checkout", "-q", "-b", "topic"]);
    git(&["commit", "-q", "--allow-empty", "-m", "topic"]);
    let head = command_stdout(root, "git", &["rev-parse", "HEAD"]);
    let start = command_stdout(root, "git", &["rev-parse", "origin/main"]);
    git(&["commit", "-q", "--allow-empty", "-m", "fetched"]);
    git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(&["reset", "-q", "--hard", &head]);
    let results = [StepResult {
        name: "fmt".to_string(),
        outcome: Outcome::Pass,
        elapsed_secs: 0.1,
        detail: Vec::new(),
        build_secs: None,
    }];
    print_summary(Profile::Full, root, &head, &start, &results);
    let text = saved_summary(root);
    assert!(text.contains(&format!("\nBASE {start}\n")), "{text}");
}
