use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sha2::{Digest, Sha256};

const USAGE: &str = "usage: cargo xtask pr-evidence [--fetch]";
const VERDICT: &str = "PREFLIGHT ON THE FINAL HEAD: ";
pub(crate) const DIFF_SAFE_MARK: &str = "diff-safe";
const CARRIED_MARK: &str = "  [carried over]";
const REQUIRED_STEPS: [&str; 9] = [
    "fmt",
    "clippy",
    "test",
    "ipc-contract",
    "api-surface",
    "typecheck",
    "frontend",
    "gui-smoke",
    "other-platform",
];
const EXPLICIT_SKIP_ACCEPTED: [&str; 2] = ["deny", "msrv"];
const MANIFESTS: [&str; 6] = [
    "Cargo.toml",
    "Cargo.lock",
    "package.json",
    "pnpm-lock.yaml",
    "rust-toolchain.toml",
    "deny.toml",
];
const UNAVAILABLE: &str = "(unavailable)";
const PRODUCT_PATHS: [&str; 23] = [
    "addons/",
    "addon-runner/",
    "addon-author/",
    "core/",
    "core-formats/",
    "cli/",
    "src-tauri/",
    "iqleb-image/",
    "bench/",
    "src/",
    "man/",
    "completions/",
    "data/",
    "tools/",
    "public/",
    "THIRD-PARTY-NOTICES.md",
    "Cargo.toml",
    "Cargo.lock",
    "package.json",
    "pnpm-lock.yaml",
    "rust-toolchain.toml",
    "deny.toml",
    ".github/workflows/ci.yml",
];

struct Saved {
    head: String,
    tree: String,
    base: String,
    rustc: Option<String>,
    dirty: bool,
    summary: String,
    unproven: Option<String>,
}

impl Saved {
    fn carries(&self) -> bool {
        has_carried_line(&self.summary)
    }
}

fn output(root: &Path, program: &str, args: &[&str]) -> Option<String> {
    Command::new(program)
        .current_dir(root)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

fn rustc_version(root: &Path) -> Option<String> {
    output(root, "rustc", &["--version"])
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    output(root, "git", args)
}

fn is_dirty(root: &Path) -> bool {
    git(root, &["status", "--porcelain"]).is_none_or(|status| !status.is_empty())
}

fn saved_path(root: &Path) -> Option<PathBuf> {
    state_path(root, "iqleb-preflight")
}

fn carried_path(root: &Path) -> Option<PathBuf> {
    state_path(root, "iqleb-carried-test")
}

fn merge_check_path(root: &Path) -> Option<PathBuf> {
    state_path(root, "iqleb-merge-check")
}

fn state_path(root: &Path, prefix: &str) -> Option<PathBuf> {
    let common = git(root, &["rev-parse", "--git-common-dir"])?;
    let digest = Sha256::digest(root.to_string_lossy().as_bytes());
    let key: String = digest.iter().take(6).map(|b| format!("{b:02x}")).collect();
    Some(root.join(common).join(format!("{prefix}-{key}.txt")))
}

pub(crate) fn save_summary(root: &Path, head: &str, base: &str, summary: &str) {
    let saved = (|| {
        let path = saved_path(root).ok_or("the git directory is unavailable")?;
        let tree = git(root, &["rev-parse", &format!("{head}^{{tree}}")]);
        let body = format!(
            "HEAD {head}\nTREE {}\nBASE {base}\nRUSTC {}\nDIRTY {}\n---\n{summary}",
            tree.as_deref().unwrap_or(UNAVAILABLE),
            rustc_version(root).as_deref().unwrap_or(UNAVAILABLE),
            if is_dirty(root) { "yes" } else { "no" },
        );
        let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temporary, body).map_err(|e| e.to_string())?;
        fs::rename(&temporary, &path).map_err(|e| e.to_string())?;
        match carried_path(root).filter(|kept| !has_carried_line(summary) && kept.exists()) {
            Some(kept) => fs::remove_file(kept).map_err(|e| e.to_string()),
            None => Ok(()),
        }
    })();
    if let Err(message) = saved {
        eprintln!("warning: could not save the preflight summary: {message}");
    }
}

pub(crate) fn save_merge_check(root: &Path, head: &str, base: &str) {
    if let Some(path) = merge_check_path(root) {
        if let Err(error) = fs::write(path, format!("HEAD {head}\nBASE {base}\n")) {
            eprintln!("warning: could not save the merge-check result: {error}");
        }
    }
}

fn merge_check_passed(root: &Path, head: &str, base: &str) -> bool {
    merge_check_path(root)
        .and_then(|path| fs::read_to_string(path).ok())
        .is_some_and(|text| text == format!("HEAD {head}\nBASE {base}\n"))
}

struct Lag {
    behind: usize,
    overlap: Vec<String>,
}

impl Lag {
    fn needs_build(&self) -> bool {
        self.overlap.iter().any(|file| {
            let name = file.rsplit('/').next().unwrap_or(file);
            file.ends_with(".rs") || MANIFESTS.contains(&name)
        })
    }
}

fn base_lag(root: &Path, saved_base: &str, head: &str, base: &str) -> Option<Lag> {
    let behind = git(
        root,
        &["rev-list", "--count", &format!("{saved_base}..{base}")],
    )?
    .parse()
    .ok()?;
    let incoming = git(
        root,
        &["diff", "--name-only", &format!("{saved_base}...{base}")],
    )?;
    let pr = git(root, &["diff", "--name-only", &format!("{base}...{head}")])?;
    let overlap = pr
        .lines()
        .filter(|file| incoming.lines().any(|f| f == *file))
        .map(str::to_string)
        .collect();
    Some(Lag { behind, overlap })
}

fn load_summary(path: Option<PathBuf>) -> Option<Saved> {
    let text = fs::read_to_string(path?).ok()?;
    let (header, summary) = text.split_once("\n---\n")?;
    let field = |name: &str| {
        header
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix(' '))
            .map(str::to_string)
    };
    Some(Saved {
        head: field("HEAD")?,
        tree: field("TREE")?,
        base: field("BASE")?,
        rustc: field("RUSTC").filter(|version| version != UNAVAILABLE),
        dirty: field("DIRTY")? == "yes",
        summary: summary.trim_end().to_string(),
        unproven: None,
    })
}

pub(crate) fn carried_line(line: &str) -> String {
    format!("{line}{CARRIED_MARK}")
}

fn has_carried_line(summary: &str) -> bool {
    summary.lines().any(|line| line.ends_with(CARRIED_MARK))
}

pub(crate) fn carry_test(
    root: &Path,
    base: &str,
    step: &str,
    narrowed: bool,
) -> Result<String, String> {
    let last = load_summary(saved_path(root)).ok_or("no saved preflight")?;
    let from_kept = last.carries();
    let saved = if from_kept {
        load_summary(carried_path(root)).ok_or("the carried result has no kept earlier run")?
    } else {
        last
    };
    let head = git(root, &["rev-parse", "HEAD"]).ok_or("HEAD is unavailable")?;
    let tree = git(root, &["rev-parse", "HEAD^{tree}"]).ok_or("the tree is unavailable")?;
    for (name, earlier, current) in [
        ("HEAD", &saved.head, head.as_str()),
        ("TREE", &saved.tree, tree.as_str()),
        ("BASE", &saved.base, base),
    ] {
        if earlier != current {
            return Err(format!("saved {name} {earlier}, current {name} {current}"));
        }
    }
    let rustc = rustc_version(root);
    if rustc.is_none() || saved.rustc != rustc {
        let name = |version: &Option<String>| version.clone().unwrap_or_else(|| UNAVAILABLE.into());
        return Err(format!(
            "saved RUSTC {}, current RUSTC {}",
            name(&saved.rustc),
            name(&rustc)
        ));
    }
    if saved.dirty {
        return Err("the saved preflight ran on a dirty tree".to_string());
    }
    if is_dirty(root) {
        return Err("the working tree is dirty".to_string());
    }
    let has = |text: &str| saved.summary.contains(text);
    if has("  test: ") || has("SKIP  test-workspace  ") != narrowed {
        return Err("the saved preflight ran another test scope".to_string());
    }
    let prefix = format!("PASS  {step}  (");
    let line = saved
        .summary
        .lines()
        .find(|line| line.starts_with(&prefix) && !line.ends_with(CARRIED_MARK))
        .ok_or_else(|| format!("the saved preflight has no PASS of its own for {step}"))?;
    if !from_kept {
        let record = carried_path(root).ok_or("the git directory is unavailable")?;
        let source = saved_path(root).ok_or("the git directory is unavailable")?;
        fs::copy(source, record).map_err(|e| format!("cannot keep the saved preflight: {e}"))?;
    }
    Ok(line.to_string())
}

fn unproven_carry(root: &Path, saved: &Saved) -> Option<String> {
    let carried: Vec<&str> = saved
        .summary
        .lines()
        .filter_map(|line| line.strip_suffix(CARRIED_MARK))
        .collect();
    if carried.is_empty() {
        return None;
    }
    let record = load_summary(carried_path(root)).filter(|record| {
        !record.dirty
            && record.head == saved.head
            && record.tree == saved.tree
            && record.base == saved.base
            && record.rustc.is_some()
            && record.rustc == saved.rustc
    });
    carried
        .into_iter()
        .find(|line| {
            let is_test = line.starts_with("PASS  test  (") || line.starts_with("PASS  test (");
            !is_test
                || line.ends_with(CARRIED_MARK)
                || !record
                    .as_ref()
                    .is_some_and(|record| record.summary.lines().any(|own| own == *line))
        })
        .map(|line| format!("no earlier run proves the carried line: {line}"))
}

fn since_saved(root: &Path, saved: &str, head: &str, base: &str) -> Result<usize, String> {
    let plain = || format!("saved HEAD {saved}, current HEAD {head}");
    let fail = |why: String| format!("{}: {why}", plain());
    if git(root, &["merge-base", "--is-ancestor", saved, head]).is_none() {
        return Err(plain());
    }
    let range = format!("{saved}..{head}");
    let log = git(root, &["rev-list", "--first-parent", "--parents", &range]).ok_or_else(plain)?;
    let pr_diff = git(root, &["diff", "--name-only", &format!("{base}...{head}")]);
    let pr_files: Vec<&str> = pr_diff.as_deref().ok_or_else(plain)?.lines().collect();
    if let Some(file) = pr_files.iter().find(|f| {
        PRODUCT_PATHS
            .iter()
            .any(|p| *f == p || (p.ends_with('/') && f.starts_with(p)))
    }) {
        return Err(fail(format!(
            "the PR touches {file}, a product or hot file"
        )));
    }
    let mut merges = 0;
    for line in log.lines() {
        let ids: Vec<&str> = line.split(' ').collect();
        let [commit, first, second] = ids[..] else {
            return Err(fail(format!(
                "commit {} is not a merge of origin/main",
                ids[0]
            )));
        };
        if git(root, &["merge-base", "--is-ancestor", second, base]).is_none() {
            return Err(fail(format!(
                "commit {commit} is not a merge of origin/main"
            )));
        }
        let replay = git(
            root,
            &["merge-tree", "--write-tree", "--no-messages", first, second],
        );
        if replay.is_none() || replay != git(root, &["rev-parse", &format!("{commit}^{{tree}}")]) {
            return Err(fail(format!("merge {commit} conflicted or was edited")));
        }
        let fork = git(root, &["merge-base", first, second]).ok_or_else(plain)?;
        let brought = git(root, &["diff", "--name-only", &fork, second]).ok_or_else(plain)?;
        if let Some(file) = brought.lines().find(|f| pr_files.contains(f)) {
            return Err(fail(format!(
                "origin/main changed {file}, a file of this PR"
            )));
        }
        merges += 1;
    }
    Ok(merges)
}

fn verdict(
    saved: Option<&Saved>,
    base: &str,
    merged: bool,
    dirty: bool,
    moved: Option<Result<usize, String>>,
    lag: Option<&Lag>,
    checked: bool,
) -> String {
    let Some(saved) = saved else {
        return format!("{VERDICT}NO (no saved preflight)");
    };
    let skipped: Vec<&str> = saved
        .summary
        .lines()
        .filter(|line| line.starts_with("SKIP"))
        .filter(|line| !line.ends_with(&format!("[{DIFF_SAFE_MARK}]")))
        .filter_map(|line| {
            let step = line.split_whitespace().nth(1)?;
            let explicit = line.ends_with(&format!(" --skip {step}"))
                && !EXPLICIT_SKIP_ACCEPTED.contains(&step);
            (REQUIRED_STEPS.contains(&step) || explicit).then_some(step)
        })
        .collect();
    let missing: Vec<&str> = REQUIRED_STEPS
        .into_iter()
        .filter(|step| {
            !saved
                .summary
                .lines()
                .any(|line| line.split_whitespace().nth(1) == Some(*step))
        })
        .collect();
    let narrowed: Vec<&str> = saved
        .summary
        .lines()
        .filter(|line| line.starts_with("SKIP") && line.ends_with(&format!("[{DIFF_SAFE_MARK}]")))
        .filter_map(|line| line.split_whitespace().nth(1))
        .collect();
    let lagging = lag.filter(|_| moved.is_none() && saved.base != base);
    let reason = if let Some(Err(why)) = &moved {
        why.clone()
    } else if !merged && lagging.is_none() {
        "HEAD does not contain origin/main".to_string()
    } else if saved.summary.lines().any(|line| line.starts_with("FAIL")) {
        "the saved preflight failed".to_string()
    } else if let Some(why) = &saved.unproven {
        why.clone()
    } else if !skipped.is_empty() {
        format!("steps skipped: {}", skipped.join(", "))
    } else if !missing.is_empty() {
        format!("steps missing: {}", missing.join(", "))
    } else if saved.dirty {
        "the saved preflight ran on a dirty tree".to_string()
    } else if dirty {
        "the working tree is dirty".to_string()
    } else if let Some(lag) = lagging.filter(|lag| !lag.overlap.is_empty() && !checked) {
        format!(
            "overlap in {}; run cargo xtask merge-check",
            lag.overlap.join(", ")
        )
    } else if saved.base != base && moved.is_none() && lagging.is_none() {
        format!("saved BASE {}, current origin/main {base}", saved.base)
    } else {
        let mut notes = Vec::new();
        if let Some(Ok(count)) = moved {
            notes.push(format!(
                "tooling-only PR; {count} merge(s) of origin/main since the full run touch no file of this PR"
            ));
        }
        if !narrowed.is_empty() {
            notes.push(format!("diff-safe skips: {}", narrowed.join(", ")));
        }
        if saved.carries() {
            notes.push("test result carried over from an earlier run of this head".to_string());
        }
        return match notes.is_empty() {
            true => format!("{VERDICT}yes"),
            false => format!("{VERDICT}yes ({})", notes.join("; ")),
        };
    };
    format!("{VERDICT}NO ({reason})")
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let fetch = match args {
        [] => false,
        [flag] if flag == "--fetch" => true,
        _ => return Err(USAGE.to_string()),
    };
    let root = crate::repo_root()?;
    if fetch
        && !Command::new("git")
            .current_dir(&root)
            .args(["fetch", "origin", "main"])
            .stdin(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    {
        return Err("git fetch origin main failed".to_string());
    }
    let head = git(&root, &["rev-parse", "HEAD"]).ok_or("HEAD is unavailable")?;
    let tree = git(&root, &["rev-parse", "HEAD^{tree}"]).unwrap_or_else(|| UNAVAILABLE.into());
    let base = git(&root, &["rev-parse", "origin/main"]);
    let contains = |rev: &str| git(&root, &["merge-base", "--is-ancestor", rev, "HEAD"]).is_some();
    let merged = base.as_deref().is_some_and(contains);
    let branch = git(&root, &["branch", "--show-current"])
        .filter(|branch| !branch.is_empty())
        .unwrap_or_else(|| "(detached)".into());
    let dirty = is_dirty(&root);
    let host = output(&root, "uname", &["-sr"]).unwrap_or_else(|| UNAVAILABLE.into());
    let cpus = std::thread::available_parallelism().map_or(0, usize::from);
    let euid = output(&root, "id", &["-u"]).unwrap_or_else(|| UNAVAILABLE.into());
    let base = base.unwrap_or_else(|| UNAVAILABLE.into());
    let saved = load_summary(saved_path(&root)).map(|saved| Saved {
        unproven: unproven_carry(&root, &saved),
        ..saved
    });
    let moved = saved
        .as_ref()
        .filter(|saved| saved.head != head)
        .map(|saved| since_saved(&root, &saved.head, &head, &base));
    let lag = saved
        .as_ref()
        .filter(|_| moved.is_none())
        .and_then(|saved| base_lag(&root, &saved.base, &head, &base));
    let checked = merge_check_passed(&root, &head, &base);
    let base_line = if merged {
        format!("{base} (origin/main, merged: yes)")
    } else if let Some(saved) = saved.as_ref().filter(|saved| contains(&saved.base)) {
        format!(
            "{} (preflight base, origin/main {base} not merged)",
            saved.base
        )
    } else {
        let fork = git(&root, &["merge-base", &base, "HEAD"])
            .map(|fork| format!(" (HEAD contains {fork})"))
            .unwrap_or_default();
        return Err(format!(
            "origin/main {base} is not an ancestor of HEAD {head}{fork}; merge origin/main into the branch, rerun cargo xtask preflight --merged, then cargo xtask pr-evidence"
        ));
    };

    println!("### Evidence");
    println!("- Base: {base_line}");
    println!("- Head: {head}");
    println!("- Tree: {tree}");
    println!("- Branch: {branch}");
    println!("- Working tree clean: {}", yes_no(!dirty));
    println!("- Host: {host}, {cpus} CPUs, euid {euid}");
    if let Some(lag) = &lag {
        println!(
            "- Base lag: {} commits, {} overlapping files (.rs or manifest overlap: {}; merge-check passed: {})",
            lag.behind,
            lag.overlap.len(),
            yes_no(lag.needs_build()),
            yes_no(checked),
        );
    }
    if let Some(saved) = &saved {
        println!("\n```text\n{}\n```", saved.summary);
    }
    println!(
        "\n{}",
        verdict(
            saved.as_ref(),
            &base,
            merged,
            dirty,
            moved,
            lag.as_ref(),
            checked
        )
    );
    Ok(())
}

fn yes_no(value: bool) -> &'static str {
    if value {
        "yes"
    } else {
        "no"
    }
}
