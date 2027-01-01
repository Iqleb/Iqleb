use crate::common::inspect_text;

const NAMES: [(&str, usize); 6] = [
    ("日本語", 0),
    ("abc", 3),
    ("e\u{301}e\u{301}e\u{301}", 3),
    ("👨\u{200D}👩\u{200D}👧", 4),
    ("🇯🇵", 4),
    ("ＡＢ", 2),
];

#[test]
fn inspect_table_aligns_columns_by_display_width() {
    let header: Vec<&str> = NAMES.iter().map(|(name, _)| *name).collect();
    let values: Vec<String> = (1..=NAMES.len()).map(|n| n.to_string()).collect();
    let stdout = inspect_text(
        "wide.csv",
        &format!("{}\n{}\n", header.join(","), values.join(",")),
    );

    let mut expected = vec![
        "  name    type     nulls  distinct  min  max".to_string(),
        format!(
            "  {}  {}  -----  --------  ---  ---",
            "-".repeat(6),
            "-".repeat(7)
        ),
    ];
    for (index, (name, pad)) in NAMES.iter().enumerate() {
        let number = index + 1;
        expected.push(format!(
            "  {name}{}  integer      0         1  {number}    {number}",
            " ".repeat(*pad)
        ));
    }
    let table = format!("{}\n", expected.join("\n"));
    assert!(
        stdout.contains(&table),
        "stdout: {stdout}\nexpected: {table}"
    );
}

#[test]
fn inspect_truncates_wide_values_by_display_width() {
    let wide = "日".repeat(30);
    let stdout = inspect_text("long.csv", &format!("v\n{wide}\n"));
    let expected = format!("{}…", "日".repeat(11));
    let cells = format!("  {expected}  {expected}\n");
    assert!(stdout.contains(&cells), "stdout: {stdout}");
}

#[test]
fn inspect_truncation_keeps_combining_sequences_whole() {
    let value = "e\u{301}".repeat(30);
    let stdout = inspect_text("combining.csv", &format!("v\n{value}\n"));
    let expected = format!("{}…", "e\u{301}".repeat(23));
    let cells = format!("  {expected}  {expected}\n");
    assert!(stdout.contains(&cells), "stdout: {stdout}");
}
