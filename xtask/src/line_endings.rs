use std::path::{Path, PathBuf};
use std::process::Command;

const PINNED: [&str; 18] = [
    ".agents/skills/*/agents/openai.yaml",
    "cli/tests/integration.rs",
    "core/tests/fixtures/mail/*.mbox",
    "core/tests/integration.rs",
    "core/tests/integration_archives.rs",
    "core/tests/integration_columnar.rs",
    "core/tests/integration_documents.rs",
    "core/tests/integration_markup.rs",
    "core/tests/integration_media.rs",
    "core/tests/integration_spreadsheets.rs",
    "core/tests/integration_text.rs",
    "iqleb-image/tests/integration.rs",
    "src/formats.generated.ts",
    "src/i18n.oursParams.json",
    "src/ipc.generated.ts",
    "website/data/formats.json",
    "src-tauri/Cargo.toml",
    "xtask/tests/integration.rs",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn git(args: &[&str]) -> Vec<u8> {
    let output = Command::new("git")
        .current_dir(repo_root())
        .args(args)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

#[test]
fn pinned_files_check_out_with_lf_under_autocrlf() {
    let listing = git(&[&["ls-files", "--"][..], &PINNED].concat());
    let paths: Vec<&str> = std::str::from_utf8(&listing)
        .expect("utf8 listing")
        .lines()
        .collect();
    assert!(
        paths.len() >= PINNED.len(),
        "pinned files missing: {paths:?}"
    );
    let crlf: Vec<&str> = paths
        .into_iter()
        .filter(|path| {
            git(&[
                "-c",
                "core.autocrlf=true",
                "cat-file",
                "--filters",
                &format!("HEAD:{path}"),
            ])
            .contains(&b'\r')
        })
        .collect();
    assert!(
        crlf.is_empty(),
        "a core.autocrlf=true checkout writes these with CRLF while their generators write \
         LF, leaving the tree modified: {crlf:?}. Pin them with `text eol=lf` in .gitattributes."
    );
}
