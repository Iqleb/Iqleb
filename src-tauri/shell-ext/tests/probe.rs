#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

fn built_dll() -> &'static Path {
    static DLL: OnceLock<PathBuf> = OnceLock::new();
    DLL.get_or_init(|| {
        let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("probe-dll");
        let output = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args(["build", "--locked", "-p", "iqleb-shell-ext", "--lib"])
            .arg("--target-dir")
            .arg(&target)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        target.join("debug").join("iqleb_shell_ext.dll")
    })
}

fn probe(file_name: &str) -> (bool, String) {
    probe_holding(file_name, b"a,b\n1,2\n")
}

fn probe_holding(file_name: &str, contents: &[u8]) -> (bool, String) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("probe-{}-{file_name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(file_name);
    std::fs::write(&file, contents).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_iqleb-menu-probe"))
        .arg("--in-proc")
        .arg("--dll")
        .arg(built_dll())
        .arg(&file)
        .output()
        .unwrap();
    std::fs::remove_dir_all(&dir).ok();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.success(), text)
}

#[test]
fn a_selection_with_a_beta_route_matches_the_matrix() {
    let (ok, text) = probe("rows.csv");
    assert!(ok, "{text}");
    assert!(text.contains("| yes |"), "{text}");
}

#[test]
fn a_selection_without_a_beta_route_matches_the_matrix() {
    let (ok, text) = probe("notes.srt");
    assert!(ok, "{text}");
    assert!(text.contains("| yes |"), "{text}");
}

#[test]
fn a_txt_offers_markdown_and_docx_through_the_dll() {
    let (ok, text) = probe("prose.txt");
    assert!(ok, "{text}");
    assert!(
        text.contains(", docx, md") || text.contains(", md, docx"),
        "{text}"
    );
}

#[test]
fn a_json_file_offers_open_in_excel_first_through_the_dll() {
    let (ok, text) = probe("rows.json");
    assert!(ok, "{text}");
    assert!(text.contains("| shown | Open in Excel, parquet"), "{text}");
    let (ok, text) = probe("rows.jsonl");
    assert!(ok, "{text}");
    assert!(!text.contains("| Open in Excel"), "{text}");
}

#[test]
fn a_ts_is_offered_only_when_it_holds_a_transport_stream() {
    let mut stream = vec![0; 188 * 5];
    stream.iter_mut().step_by(188).for_each(|byte| *byte = 0x47);
    let (ok, text) = (0..5)
        .map(|_| probe_holding("video.ts", &stream))
        .find(|(ok, _)| *ok)
        .unwrap_or_default();
    assert!(ok, "{text}");
    assert!(text.contains("| `video.ts` | shown | wav"), "{text}");
    let (ok, text) = probe_holding("code.ts", b"export const a = 1;\n");
    assert!(ok, "{text}");
    assert!(text.contains("| `code.ts` | hidden |"), "{text}");
}
