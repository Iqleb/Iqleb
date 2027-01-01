use crate::common::{run_on, stderr_of, write_file};

const BOOK: &[u8] = include_bytes!("fixtures/book.fb2.zip");

const FB2: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0">
<description><title-info><genre>prose</genre><author><first-name>A</first-name><last-name>B</last-name></author><book-title>Plain Book</book-title><lang>en</lang></title-info></description>
<body><section><title><p>Plain Chapter</p></title><p>hello from a plain book</p></section></body>
</FictionBook>
"#;

#[test]
fn a_plain_or_zipped_fictionbook_streams_markdown_to_stdout() {
    let directory = tempfile::tempdir().expect("tempdir");
    for (name, book, title, body) in [
        (
            "novel.fb2",
            FB2.as_bytes(),
            "# Plain Chapter",
            "hello from a plain book",
        ),
        (
            "novel.fb2.zip",
            BOOK,
            "# Zipped Chapter",
            "hello from a zip",
        ),
    ] {
        let source = write_file(directory.path(), name, book);
        let output = run_on(&["convert", "--to", "markdown", "-o", "-"], &source);
        let stderr = stderr_of(&output);
        assert!(output.status.success(), "{name}: {stderr}");
        assert!(stderr.contains("→ stdout (FictionBook content"), "{name}");
        let text = String::from_utf8(output.stdout).expect("utf-8");
        assert!(text.contains(title), "{name}: {text}");
        assert!(text.contains(body), "{name}: {text}");
    }
}
