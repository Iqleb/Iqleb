use super::expand::{expand_inputs_within, Limits, LIMITS};
use super::expansion::write_files;
use super::walk::Walk;
use super::*;
use std::os::unix::fs::symlink;
use std::sync::mpsc;
use std::time::Duration;

const TIME_BOUND: Duration = Duration::from_secs(10);

fn expand_within_bound(pattern: PathBuf) -> Result<Vec<PathBuf>, String> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        sender.send(expand_inputs(vec![pattern])).ok();
    });
    receiver
        .recv_timeout(TIME_BOUND)
        .expect("expansion finished within the time bound")
}

fn tree_with_parent_links(links: usize) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    let folder = dir.path().join("d");
    std::fs::create_dir(&folder).expect("mkdir");
    std::fs::write(folder.join("a.csv"), b"x\n1\n").expect("write");
    for n in 0..links {
        symlink("..", folder.join(format!("up{n}"))).expect("symlink");
    }
    dir
}

#[test]
fn double_star_finishes_beside_links_to_the_parent() {
    for links in [2, 4] {
        let dir = tree_with_parent_links(links);
        let found = expand_within_bound(dir.path().join("d/**/*.csv")).expect("one match");
        assert_eq!(found, vec![dir.path().join("d/a.csv")], "{links} links");
    }
}

#[test]
fn double_star_does_not_enter_a_link_to_a_folder_outside_the_base() {
    let dir = tempfile::tempdir().expect("tempdir");
    let base = dir.path().join("base");
    let outside = dir.path().join("outside");
    for folder in [&base, &outside] {
        std::fs::create_dir(folder).expect("mkdir");
    }
    std::fs::write(base.join("in.csv"), b"").expect("write");
    std::fs::write(outside.join("out.csv"), b"").expect("write");
    symlink(&outside, base.join("out")).expect("symlink");

    let found = expand_inputs(vec![base.join("**/*.csv")]).expect("matches");
    assert_eq!(found, vec![base.join("in.csv")]);
    let named = expand_inputs(vec![base.join("out/**/*.csv")]).expect("named link is followed");
    assert_eq!(named, vec![base.join("out/out.csv")]);
    let one_level = expand_inputs(vec![base.join("*/*.csv")]).expect("one level is followed");
    assert_eq!(one_level, vec![base.join("out/out.csv")]);
}

#[test]
fn double_star_keeps_links_to_files() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(dir.path().join("sub")).expect("mkdir");
    std::fs::write(dir.path().join("sub/real.csv"), b"").expect("write");
    symlink("real.csv", dir.path().join("sub/alias.csv")).expect("symlink");
    symlink("missing.csv", dir.path().join("sub/dangling.csv")).expect("symlink");

    let found = expand_inputs(vec![dir.path().join("**/*.csv")]).expect("matches");
    let names: Vec<_> = found
        .iter()
        .map(|path| path.file_name().expect("name").to_owned())
        .collect();
    assert_eq!(names, ["alias.csv", "dangling.csv", "real.csv"]);
}

fn files_tree(files: usize) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    for n in 0..files {
        std::fs::write(dir.path().join(format!("f{n:03}.csv")), b"").expect("write");
    }
    dir
}

#[test]
fn match_cap_accepts_the_limit_and_refuses_one_above() {
    let dir = files_tree(5);
    let pattern = dir.path().join("*.csv");
    let limits = |matched| Limits { matched, ..LIMITS };
    let at = expand_inputs_within(vec![pattern.clone()], limits(5)).expect("at the limit");
    assert_eq!(at.len(), 5);
    let above = expand_inputs_within(vec![pattern.clone()], limits(4)).expect_err("one above");
    assert_eq!(
        above,
        format!(
            "'{}' matches more than 4 files; split it into narrower patterns.",
            pattern.display()
        )
    );
}

#[test]
fn walk_cap_accepts_the_limit_and_refuses_one_above() {
    let dir = files_tree(5);
    let pattern = dir.path().join("**/*.csv");
    let limits = |walked| Limits { walked, ..LIMITS };
    let at = expand_inputs_within(vec![pattern.clone()], limits(5)).expect("at the limit");
    assert_eq!(at.len(), 5);
    let above = expand_inputs_within(vec![pattern.clone()], limits(4)).expect_err("one above");
    assert_eq!(
        above,
        format!(
            "'{}' reaches more than 4 folders and files; name a narrower folder.",
            pattern.display()
        )
    );
}

fn walked(pattern: &Path, limit: usize) -> Vec<Result<PathBuf, ()>> {
    Walk::new(pattern.to_str().expect("utf-8"), true, limit)
        .expect("pattern")
        .map(|item| item.map_err(|_| ()))
        .collect()
}

const NESTED_FILES: [&str; 4] = ["a.csv", "b/c.csv", "b/d/e.csv", "f/g.csv"];

fn nested_tree() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    write_files(dir.path(), &NESTED_FILES);
    dir
}

#[test]
fn a_walk_that_exceeds_its_limit_reports_it_once_and_ends() {
    let dir = files_tree(5);
    let items = walked(&dir.path().join("**/*.csv"), 4);
    assert_eq!(items.len(), 1);
    assert!(items[0].is_err());
}

#[test]
fn a_trailing_double_star_yields_every_folder_and_no_file_in_order() {
    let dir = nested_tree();
    let found: Vec<_> = walked(&dir.path().join("**"), 100)
        .into_iter()
        .map(|item| item.expect("within the limit"))
        .collect();
    let base = dir.path();
    assert_eq!(
        found,
        vec![base.join("b"), base.join("b/d"), base.join("f")]
    );
}

#[test]
fn consecutive_double_stars_walk_like_one() {
    let dir = nested_tree();
    let single = walked(&dir.path().join("**/*.csv"), 100);
    let doubled = walked(&dir.path().join("**/**/*.csv"), 100);
    let tripled = walked(&dir.path().join("**/**/**/*.csv"), 100);
    assert_eq!(single.len(), 4);
    assert_eq!(doubled, single);
    assert_eq!(tripled, single);
}

#[test]
fn a_named_last_component_keeps_a_broken_link_and_drops_a_missing_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(dir.path().join("one")).expect("mkdir");
    std::fs::create_dir_all(dir.path().join("two")).expect("mkdir");
    symlink("missing.csv", dir.path().join("one/broken.csv")).expect("symlink");
    std::fs::write(dir.path().join("two/real.csv"), b"").expect("write");

    let broken = expand_inputs(vec![dir.path().join("*/broken.csv")]).expect("matches");
    assert_eq!(broken, vec![dir.path().join("one/broken.csv")]);
    let real = expand_inputs(vec![dir.path().join("*/real.csv")]).expect("matches");
    assert_eq!(real, vec![dir.path().join("two/real.csv")]);
    let missing = expand_inputs(vec![dir.path().join("*/absent.csv")]).expect_err("nothing");
    assert!(missing.contains("No files match"));
}

fn existing(pattern: &Path) -> Vec<PathBuf> {
    walked(pattern, usize::MAX)
        .into_iter()
        .map(|item| item.expect("within the limit"))
        .filter(|path| std::fs::symlink_metadata(path).is_ok())
        .collect()
}

fn special_tree(root: &Path) {
    write_files(root, &NESTED_FILES);
    write_files(
        root,
        &[
            ".hid/in.csv",
            ".dot.csv",
            "d.csv/y.csv",
            "x.csv",
            "two/x.csv",
            "three/x.csv/z.csv",
        ],
    );
}

fn glob_crate_walk(pattern: &str) -> Vec<PathBuf> {
    let options = glob::MatchOptions {
        case_sensitive: true,
        ..glob::MatchOptions::new()
    };
    glob::glob_with(pattern, options)
        .expect("pattern")
        .filter_map(Result::ok)
        .collect()
}

#[test]
fn the_walker_lists_what_the_glob_crate_lists_in_the_same_order() {
    let outer = tempfile::tempdir().expect("tempdir");
    let root = outer.path().join("root");
    special_tree(&root);
    let stray = outer
        .path()
        .parent()
        .expect("parent")
        .join("iqleb-stdin-race.csv");
    let running = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let churn = {
        let (stray, running) = (stray.clone(), running.clone());
        std::thread::spawn(move || {
            while running.load(std::sync::atomic::Ordering::Relaxed) {
                std::fs::write(&stray, b"").ok();
                std::fs::remove_file(&stray).ok();
            }
        })
    };
    let base = root.display().to_string();
    for suffix in [
        "*",
        "**",
        "**/*.csv",
        "**/",
        "*/",
        "*.csv/",
        "*/x.csv/",
        "*/x.csv",
        ".*",
        ".*/",
        ".*/*.csv",
        ".*/..",
        ".?",
        "..*",
        "*/..",
        "*/../*.csv",
        "./*.csv",
        "./*/*.csv",
        "b/../*.csv",
        "b/./*.csv",
        "b/d/../../a.csv",
        "**/../*.csv",
        "**/**/*.csv",
        "[ab]*/*.csv",
        "t*/x.csv",
        "nothing/**/*.csv",
        "d[0-9].csv",
        "[ab]/c.csv",
        "[!a]x.csv",
        "x[a-c]",
        "[bf]/[cg].csv",
        "[!b]/g.csv",
        "[.]dot.csv",
        "d[[]1].csv",
    ] {
        let pattern = format!("{base}/{suffix}");
        assert_eq!(
            existing(Path::new(&pattern)),
            glob_crate_walk(&pattern),
            "{suffix}"
        );
    }
    running.store(false, std::sync::atomic::Ordering::Relaxed);
    churn.join().expect("churn");
}

#[test]
fn a_trailing_separator_keeps_only_folders() {
    let dir = tempfile::tempdir().expect("tempdir");
    let base = dir.path();
    special_tree(base);
    assert_eq!(existing(&base.join("*.csv/")), vec![base.join("d.csv")]);
    assert_eq!(
        existing(&base.join("*/x.csv/")),
        vec![base.join("three/x.csv")]
    );
    assert_eq!(existing(&base.join("*/x.csv")).len(), 2);
    for pattern in ["*.csv/", "*/x.csv/", "*/"] {
        let error = expand_inputs(vec![base.join(pattern)]).expect_err("no file is a folder");
        assert!(error.contains("No files match"), "{pattern}: {error}");
    }
}

#[test]
fn a_walk_that_exceeds_its_limit_yields_nothing_after_the_error() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_files(
        dir.path(),
        &["a_dir/one.csv", "a_dir/two.csv", "b.csv", "c.csv"],
    );
    let items = walked(&dir.path().join("**/*.csv"), 4);
    assert!(items.last().is_some_and(Result::is_err));
    assert_eq!(items.iter().filter(|item| item.is_err()).count(), 1);
}

#[test]
fn a_malformed_class_is_refused_as_the_glob_crate_refuses_it() {
    for pattern in ["[", "a[b", "[!", "x/[a", "d[0-9", "[!]"] {
        let expected = glob::glob(pattern).expect_err(pattern).to_string();
        let error = Walk::new(pattern, true, usize::MAX)
            .map(|_| ())
            .expect_err(pattern);
        assert_eq!(error.to_string(), expected, "{pattern}");
    }
}
