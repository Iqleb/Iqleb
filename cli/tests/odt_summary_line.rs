use crate::common;

use common::{iqleb, stderr_of, stdout_of, write_file};

#[test]
fn an_odt_conversion_names_its_content_and_not_zero_pages() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "n.md", "# Title\n\nSome text.\n");
    write_file(
        dir.path(),
        "p.txt",
        "Hello world.\n\nA second paragraph of prose.\n",
    );
    for (input, line) in [
        ("n.md", "n.md → n.odt (Markdown content; reflowed/editable)"),
        (
            "p.txt",
            "p.txt → p.odt (plain-text content; reflowed/editable)",
        ),
    ] {
        let output = iqleb()
            .current_dir(dir.path())
            .args(["convert", input, "--to", "odt"])
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", stderr_of(&output));
        assert!(stdout_of(&output).contains(line), "{}", stdout_of(&output));
    }
}
