use super::other_platform::{is_rust_input, STEP as OTHER_PLATFORM};
use super::steps::INDEPENDENT_READERS_STEP;
use crate::alloc_lint::{ALLOWLIST, ROOTS};
use crate::pr_evidence::DIFF_SAFE_MARK;

const TOOLING: &[&str] = &[
    "scripts/",
    "xtask/",
    ".agents/",
    ".claude/",
    ".codex/",
    ".githooks/",
    ".github/",
    "tools/",
];
const FRONTEND_TOOLING: &[&str] = &[
    "scripts/gui-smoke",
    "scripts/png-diff",
    "scripts/e2e/checks.mjs",
    ".github/",
];
const DOLLAR_TEXT: &[&str] = &[
    "test",
    "-p",
    "iqleb-core",
    "--locked",
    "--test",
    "integration_documents",
    "--",
    "docx_to_markdown::dollar_text::",
];
const VIDEO_TABLE: &[&str] = &[
    "test",
    "-p",
    "iqleb-core",
    "--locked",
    "--test",
    "integration_media",
    "--",
    "video_pipeline::capability_table::",
];
const NOTE_LOSS: &[&str] = &[
    "test",
    "-p",
    "iqleb-core",
    "--locked",
    "--test",
    "integration",
    "--",
    "note_loss_classification::",
];
const FOREIGN_SENTENCES: &[&str] = &[
    "test",
    "-p",
    "iqleb-core",
    "--locked",
    "--test",
    "integration_text",
    "--",
    "foreign_sentence_scan::",
];
const CLI_TESTS: &[&str] = &["test", "-p", "iqleb-cli", "--locked"];
pub(super) const DOC_READERS: &[(&str, &[&str])] = &[
    ("README.md", CLI_TESTS),
    ("docs/architecture/notes.md", DOLLAR_TEXT),
    (
        "docs/engineering/foreign-detail-sites.md",
        FOREIGN_SENTENCES,
    ),
    ("docs/reference/beta-routes.md", CLI_TESTS),
    ("docs/reference/cli.md", CLI_TESTS),
    ("docs/reference/formats/documents.md", DOLLAR_TEXT),
    ("docs/reference/formats/images.md", DOLLAR_TEXT),
    ("docs/reference/formats/tabular.md", DOLLAR_TEXT),
    ("docs/reference/formats/video.md", VIDEO_TABLE),
    ("docs/reference/notes.md", NOTE_LOSS),
];
const GUI_SMOKE_READS: &str = "docs/design/accessibility-table.md";
pub(super) const PAGE_TEST_READS: &[&str] = &[
    "DESIGN.md",
    "core-formats/src/subtitle.rs",
    "core/src/font/",
    "core/src/model/",
    "core/src/rich_content/model/presentation.rs",
    "core/src/rich_content/pptx/inspection.rs",
    "core/src/rich_content/reasons/",
    "core/src/subtitle/",
    "core/src/video/error.rs",
    "docs/design/",
];
const RUST_ONLY: &[&str] = &[
    "addons/",
    "addon-runner/",
    "addon-author/",
    "core/",
    "cli/",
    "iqleb-image/",
    "bench/",
];

fn is_doc(path: &str) -> bool {
    if path == crate::third_party_notices::OUTPUT {
        return false;
    }
    path.ends_with(".md") && (path.starts_with("docs/") || !path.contains('/'))
}

fn is_tooling(path: &str) -> bool {
    TOOLING.iter().any(|dir| path.starts_with(dir))
}

fn is_frontend_tooling(path: &str) -> bool {
    FRONTEND_TOOLING.iter().any(|dir| path.starts_with(dir))
}

fn is_rust_only(path: &str) -> bool {
    RUST_ONLY.iter().any(|dir| path.starts_with(dir))
}

fn is_read_by_a_page_test(path: &str) -> bool {
    PAGE_TEST_READS
        .iter()
        .any(|prefix| path.starts_with(prefix))
}

pub(super) fn touches_alloc_lint(path: &str) -> bool {
    path == ALLOWLIST
        || path.starts_with("xtask/src/alloc_lint")
        || (path.ends_with(".rs")
            && ROOTS
                .iter()
                .any(|root| path.starts_with(&format!("{root}/"))))
}

pub(super) const REGISTRATION_CRATES: [&str; 4] = ["core", "cli", "iqleb-image", "xtask"];

pub(super) fn touches_registration(path: &str) -> bool {
    REGISTRATION_CRATES.iter().any(|krate| {
        path.strip_prefix(krate)
            .is_some_and(|rest| rest == "/Cargo.toml" || rest.starts_with("/tests/"))
    }) || path == "scripts/ci/classify-changes.mjs"
}

fn touches_independent_readers(path: &str) -> bool {
    path.starts_with("core/src/rich_content/odt_write")
        || path.starts_with("core/tests/independent_readers/")
        || path == "core/tests/common/outside_tool.rs"
        || path.starts_with("core/tests/image_pdf/jpeg_colour")
        || path.starts_with("core/tests/image_pdf/support/")
        || path == "iqleb-image/src/pdf_embed.rs"
        || path == "iqleb-image/src/jpeg_colour.rs"
        || path == "iqleb-image/src/jpeg_segments.rs"
        || path == "core/src/image_pdf.rs"
        || path.starts_with("core/src/image_pdf/")
        || path.starts_with("xtask/src/independent_readers")
}

fn runs_step(module: &str, path: &str) -> bool {
    [module, "cargo_step", "steps"]
        .iter()
        .any(|name| path == format!("xtask/src/preflight/{name}.rs"))
}

fn is_inert(step: &str, path: &str) -> bool {
    let doc = is_doc(path);
    let xtask = path.starts_with("xtask/");
    let tooling_outside_xtask = is_tooling(path) && !xtask;
    let no_frontend_effect =
        doc || (is_tooling(path) && !is_frontend_tooling(path)) || is_rust_only(path);
    match step {
        "fmt" | "clippy" | "ipc-contract" => doc || tooling_outside_xtask,
        "clippy-features" => doc || is_tooling(path),
        "fuzzing-build" => doc || (is_tooling(path) && !runs_step("shared_graph", path)),
        "test-workspace" => doc || is_tooling(path),
        "typecheck" => no_frontend_effect,
        "frontend" if is_read_by_a_page_test(path) => false,
        "gui-smoke" if path == GUI_SMOKE_READS => false,
        "frontend" | "gui-smoke" => no_frontend_effect || path.starts_with("core-formats/"),
        OTHER_PLATFORM => !is_rust_input(path),
        "alloc-lint" => !touches_alloc_lint(path),
        crate::api_surface::STEP => {
            !crate::api_surface::touches(path) && !runs_step("shared_rustdoc", path)
        }
        INDEPENDENT_READERS_STEP => {
            !touches_independent_readers(path) && !runs_step("shared_graph", path)
        }
        _ => false,
    }
}

pub(super) fn narrows_node_suites(changed: &Result<Vec<String>, String>) -> bool {
    changed.as_ref().is_ok_and(|paths| !paths.is_empty())
}

pub(super) fn doc_reader_tests(
    changed: &Result<Vec<String>, String>,
) -> Vec<&'static [&'static str]> {
    let mut runs: Vec<&'static [&'static str]> = Vec::new();
    for (doc, args) in DOC_READERS {
        let touched = changed
            .as_ref()
            .is_ok_and(|paths| paths.iter().any(|path| path == doc));
        if touched && !runs.contains(args) {
            runs.push(args);
        }
    }
    runs
}

pub(super) fn diff_skip_reason(
    step: &str,
    changed: &Result<Vec<String>, String>,
) -> Option<String> {
    let paths = changed.as_ref().ok().filter(|paths| !paths.is_empty())?;
    paths.iter().all(|path| is_inert(step, path)).then(|| {
        format!("only paths that cannot affect {step} changed vs origin/main [{DIFF_SAFE_MARK}]")
    })
}
