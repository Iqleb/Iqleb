use std::ffi::OsString;
use std::path::Path;

use super::fast::{
    merge_in_progress, staged_files, staged_index_env, staged_paths, staged_present_files,
};
use super::inert_prose::git_text;

const MAIN: &str = "refs/remotes/origin/main";

pub(super) struct GatePaths {
    pub(super) paths: Vec<String>,
    pub(super) present: Vec<String>,
    pub(super) linted: Vec<String>,
    pub(super) merging: bool,
}

pub(super) fn announced_heads(names: impl Iterator<Item = OsString>) -> Vec<String> {
    names
        .filter_map(|name| Some(name.to_str()?.strip_prefix("GITHEAD_")?.to_string()))
        .collect()
}

fn merged_main(repo_root: &Path, announced: &[String]) -> Option<String> {
    let head = match announced {
        [head] => head.clone(),
        [] => git_text(repo_root, &["rev-parse", "-q", "--verify", "MERGE_HEAD"])?
            .trim()
            .to_string(),
        _ => return None,
    };
    git_text(repo_root, &["merge-base", "--is-ancestor", &head, MAIN]).map(|_| head)
}

pub(super) fn gate_paths(repo_root: &Path, announced: &[String]) -> GatePaths {
    let staged = staged_files(repo_root);
    let Some(main) = merged_main(repo_root, announced) else {
        return GatePaths {
            linted: staged.clone(),
            paths: staged,
            present: staged_present_files(repo_root),
            merging: merge_in_progress(repo_root),
        };
    };
    let beside_main = |filter: &str| {
        let args = [
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "--no-renames",
            filter,
            &main,
        ];
        staged_paths(repo_root, staged_index_env(), &args)
    };
    let paths = beside_main("--diff-filter=ACDMRTUXB");
    let rust_input = [".rs", "Cargo.toml", "Cargo.lock"];
    let changes_rust = paths
        .iter()
        .any(|path| rust_input.iter().any(|end| path.ends_with(end)));
    let linted = changes_rust.then(|| [staged, paths.clone()].concat());
    GatePaths {
        linted: linted.unwrap_or_default(),
        paths,
        present: beside_main("--diff-filter=d"),
        merging: false,
    }
}
