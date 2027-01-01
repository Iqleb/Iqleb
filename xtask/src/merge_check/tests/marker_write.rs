use super::support::*;
use super::*;
use sha2::{Digest, Sha256};

fn marker(repo: &Repo) -> PathBuf {
    let digest = Sha256::digest(repo.path().to_string_lossy().as_bytes());
    let key: String = digest.iter().take(6).map(|b| format!("{b:02x}")).collect();
    repo.path()
        .join(".git")
        .join(format!("iqleb-merge-check-{key}.txt"))
}

fn moved_pr() -> Repo {
    diverged(("pr.txt", "pr"), ("moved", "moved"))
}

#[test]
fn a_clean_run_records_the_head_and_base_it_checked() {
    let repo = moved_pr();
    let head = git_in(repo.path(), &["rev-parse", "HEAD"]);
    let base = git_in(repo.path(), &["rev-parse", "origin/main"]);

    let code = run_single(
        repo.path(),
        repo.path(),
        "HEAD",
        "main",
        false,
        &file_runner,
    )
    .unwrap();

    assert_eq!(code, 0);
    assert_eq!(
        std::fs::read_to_string(marker(&repo)).unwrap(),
        format!("HEAD {head}\nBASE {base}\n")
    );
}

#[test]
fn a_run_with_a_new_finding_records_nothing() {
    let repo = moved_pr();
    commit_file(
        repo.path(),
        "clippy.txt",
        &diag("useless format", "a.rs", 3),
    );

    let code = run_single(
        repo.path(),
        repo.path(),
        "HEAD",
        "main",
        false,
        &file_runner,
    )
    .unwrap();

    assert_ne!(code, 0);
    assert!(!marker(&repo).exists());
}
