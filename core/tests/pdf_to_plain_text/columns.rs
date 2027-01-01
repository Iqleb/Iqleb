use super::support::{docx_paragraph_texts, lines, plain_text_of, write_pdf};

fn staggered_columns() -> (String, Vec<String>) {
    let mut rows = Vec::new();
    let mut want = Vec::new();
    for (label, x, top) in [("Left", 72, 700), ("Right", 330, 693)] {
        for number in 1..=8 {
            let text = format!("{label} sentence {number} of ordinary prose");
            rows.push((x, top - 14 * (number - 1), text.clone()));
            want.push(text);
        }
    }
    let borrowed: Vec<(i32, i32, &str)> = rows
        .iter()
        .map(|(x, y, text)| (*x, *y, text.as_str()))
        .collect();
    (lines(&borrowed), want)
}

#[test]
fn staggered_columns_convert_to_plain_text_in_column_order() {
    let directory = tempfile::tempdir().expect("directory");
    let (content, want) = staggered_columns();
    let source = write_pdf(&directory, "columns.pdf", &[content]);
    assert_eq!(
        plain_text_of(&source, &directory),
        format!("{}\n", want.join("\n\n"))
    );
}

#[test]
fn staggered_columns_convert_to_docx_in_column_order() {
    let directory = tempfile::tempdir().expect("directory");
    let (content, want) = staggered_columns();
    let source = write_pdf(&directory, "columns.pdf", &[content]);
    assert_eq!(docx_paragraph_texts(&source, &directory), want);
}
