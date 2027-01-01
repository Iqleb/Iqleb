use super::*;

pub(super) fn git_in(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=xtask",
            "-c",
            "user.email=xtask@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

pub(super) fn commit_file(dir: &Path, path: &str, content: &str) {
    std::fs::create_dir_all(dir.join(path).parent().unwrap()).unwrap();
    std::fs::write(dir.join(path), content).unwrap();
    git_in(dir, &["add", path]);
    git_in(dir, &["commit", "-q", "-m", path]);
}

pub(super) fn commit_path_without_file(dir: &Path, path: &str, content: &str) {
    git_in(dir, &["config", "core.protectNTFS", "false"]);
    let blob = dir.join(".git").join("blob-source");
    std::fs::write(&blob, content).unwrap();
    let id = git_in(dir, &["hash-object", "-w", blob.to_str().unwrap()]);
    git_in(
        dir,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("100644,{id},{path}"),
        ],
    );
    git_in(dir, &["commit", "-q", "-m", "path without a file"]);
}

pub(super) fn diag(message: &str, file: &str, line: u32) -> String {
    format!("warning: {message}\n --> {file}:{line}:5\n")
}

pub(super) struct Repo {
    pub(super) dir: tempfile::TempDir,
}

impl Repo {
    pub(super) fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        git_in(dir.path(), &["init", "-q", "-b", "main"]);
        git_in(dir.path(), &["config", "user.name", ""]);
        commit_file(dir.path(), "seed", "seed");
        Repo { dir }
    }

    pub(super) fn path(&self) -> &Path {
        self.dir.path()
    }

    pub(super) fn publish_main(&self) {
        git_in(
            self.path(),
            &["update-ref", "refs/remotes/origin/main", "main"],
        );
    }

    pub(super) fn branch_from_main(&self, name: &str) {
        git_in(self.path(), &["checkout", "-q", "-b", name, "main"]);
    }

    pub(super) fn checkout(&self, name: &str) {
        git_in(self.path(), &["checkout", "-q", name]);
    }
}

pub(super) fn diverged(mine: (&str, &str), theirs: (&str, &str)) -> Repo {
    let repo = Repo::new();
    repo.branch_from_main("pr");
    commit_file(repo.path(), mine.0, mine.1);
    repo.checkout("main");
    commit_file(repo.path(), theirs.0, theirs.1);
    repo.publish_main();
    repo.checkout("pr");
    repo
}

pub(super) fn branch(repo: &Repo, name: &str, path: &str, content: &str) -> String {
    repo.branch_from_main(name);
    commit_file(repo.path(), path, content);
    let sha = git_in(repo.path(), &["rev-parse", "HEAD"]);
    repo.checkout("main");
    sha
}

pub(super) fn batch_args(heads: &[&str]) -> BatchArgs {
    BatchArgs {
        heads: owned(heads),
        base: "main".to_string(),
        tests: false,
        full: false,
        bisect: false,
        pr_bodies: Vec::new(),
    }
}

pub(super) fn set(list: &[&str]) -> std::collections::BTreeSet<String> {
    list.iter().map(|p| p.to_string()).collect()
}

pub(super) fn lint_steps() -> Vec<Step> {
    ["fmt", "clippy"]
        .into_iter()
        .map(|name| step(name, Vec::new()))
        .collect()
}

pub(super) fn file_runner(dir: &Path, step: &Step) -> Outcome {
    match std::fs::read_to_string(dir.join(format!("{}.txt", step.name))) {
        Ok(output) if !output.is_empty() => Outcome { ok: false, output },
        _ => Outcome {
            ok: true,
            output: String::new(),
        },
    }
}

pub(super) fn check(
    repo: &Path,
    base: &str,
    head: &str,
    steps: &[Step],
    runner: &dyn Fn(&Path, &Step) -> Outcome,
) -> Result<Checked, String> {
    check_with(repo, base, head, steps, None, runner)
}

pub(super) fn run_check(repo: &Repo, head: &str) -> Checked {
    check(repo.path(), "main", head, &lint_steps(), &file_runner).unwrap()
}

pub(super) fn findings(checked: Checked) -> Vec<Finding> {
    match checked {
        Checked::Done { findings, .. } => findings,
        Checked::Conflict(paths) => panic!("unexpected conflict in {paths:?}"),
    }
}

pub(super) fn assert_untouched(repo: &Repo, branch: &str, head: &str) {
    assert_eq!(git_in(repo.path(), &["status", "--short"]), "");
    assert_eq!(
        git_in(repo.path(), &["rev-parse", "--abbrev-ref", "HEAD"]),
        branch
    );
    assert_eq!(git_in(repo.path(), &["rev-parse", "HEAD"]), head);
    assert_eq!(
        git_in(repo.path(), &["worktree", "list", "--porcelain"])
            .matches("worktree ")
            .count(),
        1
    );
    let leftovers = std::fs::read_dir(repo.path().join(".git"))
        .unwrap()
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(WORKTREE_PREFIX)
        })
        .count();
    assert_eq!(leftovers, 0);
}

pub(super) fn warm_target() -> tempfile::TempDir {
    let target = tempfile::tempdir().unwrap();
    let deps = target.path().join("debug").join("deps");
    std::fs::create_dir_all(&deps).unwrap();
    std::fs::write(deps.join("integration_documents-0123abcd"), "").unwrap();
    target
}

pub(super) fn paths(list: &[&str]) -> Vec<String> {
    list.iter().map(|p| p.to_string()).collect()
}

pub(super) fn no_body(_: &[String], _: &str) -> Outcome {
    panic!("the PR body check must not run without --pr-body");
}
