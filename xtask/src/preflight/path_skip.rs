const INERT_PATHS: &[&str] = &[
    "core/tests/",
    "cli/tests/",
    "xtask/tests/",
    "docs/",
    "scripts/",
    ".agents/",
    ".claude/",
    ".githooks/",
];

const TOOL_SOURCES: &str = "xtask/src/";
const STEP_READS: &[&str] = &[
    "core/tests/fixtures/",
    "scripts/windows/",
    "xtask/src/dev/",
    "xtask/src/frontend_formats",
    "xtask/src/ipc_contract",
    "xtask/src/main.rs",
    "xtask/src/preflight",
    "xtask/src/site_data",
];

const PATH_SKIPPED_STEPS: &[&str] = &[
    "frontend-formats",
    "site-data",
    "ipc-contract",
    "ipc-contract-tests",
    "typecheck",
];

fn is_inert(path: &str) -> bool {
    let within = |dirs: &[&str]| dirs.iter().any(|dir| path.starts_with(dir));
    (within(INERT_PATHS) || path.starts_with(TOOL_SOURCES)) && !within(STEP_READS)
}

pub(super) fn path_skip_reason(step: &str, staged: &[String], merging: bool) -> Option<String> {
    let skippable = PATH_SKIPPED_STEPS.contains(&step)
        && !merging
        && !staged.is_empty()
        && staged.iter().all(|path| is_inert(path));
    skippable.then(|| {
        format!(
            "no app or frontend path staged — fast-profile staged-path rule, only {} {TOOL_SOURCES} staged",
            INERT_PATHS.join(" ")
        )
    })
}
