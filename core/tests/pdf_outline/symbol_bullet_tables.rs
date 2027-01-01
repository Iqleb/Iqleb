use super::support::{markdown, write};

const MARK: &str = "\u{1}";

fn pdf(rows: &[&[&str]], columns: &[u32], ruled: bool) -> Vec<u8> {
    let mut content = String::new();
    for (row, cells) in rows.iter().enumerate() {
        for (x, cell) in columns.iter().zip(*cells) {
            content.push_str(&show(*x, 700 - 20 * row, cell));
        }
    }
    if ruled {
        let (left, right) = (columns[0] - 6, columns[columns.len() - 1] + 100);
        let bottom = 714 - 20 * rows.len();
        for row in 0..=rows.len() {
            let y = 714 - 20 * row;
            content.push_str(&format!("{left} {y} m {right} {y} l S\n"));
        }
        for x in columns.iter().map(|x| x - 6).chain([right]) {
            content.push_str(&format!("{x} 714 m {x} {bottom} l S\n"));
        }
    }
    document(&content)
}

fn show(x: u32, y: usize, text: &str) -> String {
    let font = if text == MARK { "S" } else { "F" };
    if text.is_empty() {
        String::new()
    } else {
        format!("BT /{font} 11 Tf {x} {y} Td ({text}) Tj ET\n")
    }
}

fn document(content: &str) -> Vec<u8> {
    let cmap = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /X def /CMapType 2 def\n1 begincodespacerange <00> <FF> endcodespacerange\n1 beginbfchar\n<01> <F0FC>\nendbfchar\nendcmap end end";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F 4 0 R /S 5 0 R >> >> /Contents 6 0 R >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Symbol /FirstChar 1 /LastChar 1 /Widths [700] /ToUnicode 7 0 R >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        format!("<< /Length {} >>\nstream\n{cmap}\nendstream", cmap.len()),
    ];
    let mut out = "%PDF-1.5\n".to_owned();
    for (index, object) in objects.iter().enumerate() {
        out.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
    }
    out.push_str("trailer\n<< /Size 8 /Root 1 0 R >>\n%%EOF\n");
    out.into_bytes()
}

fn assert_table(rows: &[&[&str]], columns: &[u32], ruled: bool) {
    let directory = tempfile::tempdir().unwrap();
    let source = write(&directory, "marks.pdf", &pdf(rows, columns, ruled));
    let line = |cells: &[&str]| format!("| {} |", cells.join(" | "));
    let mut expected = vec![line(rows[0]), line(&vec!["---"; columns.len()])];
    expected.extend(rows[1..].iter().map(|cells| line(cells)));
    let expected = expected.join("\n").replace(MARK, "\u{F0FC}");

    let written = markdown(&source);

    assert_eq!(written.trim(), expected, "ruled {ruled}");
}

#[test]
fn a_table_with_marks_keeps_them_in_their_cells() {
    let tables: [(&[&[&str]], &[u32]); 5] = [
        (
            &[
                &["Plan", "SSO", "Seats"],
                &["Free", "no", "3"],
                &["Team", MARK, "25"],
            ],
            &[72, 220, 340],
        ),
        (
            &[
                &["Done", "Task"],
                &[MARK, "write report"],
                &[MARK, "send invoice"],
            ],
            &[72, 160],
        ),
        (
            &[
                &["Done", "Due", "Task"],
                &[MARK, "May", "write"],
                &[MARK, "", "send"],
            ],
            &[72, 160, 300],
        ),
        (
            &[
                &["Done", "Due", "Task"],
                &[MARK, "", "send"],
                &[MARK, "May", "write"],
            ],
            &[72, 160, 300],
        ),
        (
            &[
                &[MARK, "write report"],
                &[MARK, "send invoice"],
                &[MARK, "call bank"],
            ],
            &[72, 160],
        ),
    ];
    for (rows, columns) in tables {
        for ruled in [false, true] {
            assert_table(rows, columns, ruled);
        }
    }
}

fn markdown_of(content: &str) -> String {
    let directory = tempfile::tempdir().unwrap();
    markdown(&write(&directory, "page.pdf", &document(content)))
}

fn marked_list() -> String {
    show(72, 700, "Intro")
        + &[(680, "write report"), (660, "send invoice")]
            .map(|(y, task)| show(90, y, MARK) + &show(124, y, task))
            .concat()
}

#[test]
fn a_page_refused_without_its_marks_joins_only_the_lines_that_hold_one_piece() {
    let mut table: String = [
        (500, ["Plan", "SSO", "Seats"]),
        (480, ["Free", "no", "3"]),
        (460, ["Team", MARK, "25"]),
    ]
    .iter()
    .flat_map(|(y, cells)| {
        [72, 220, 340]
            .iter()
            .zip(cells)
            .map(|(x, cell)| show(*x, *y, cell))
    })
    .collect();
    for y in [514, 494, 474, 454] {
        table.push_str(&format!("66 {y} m 440 {y} l S\n"));
    }
    for x in [66, 214, 334, 440] {
        table.push_str(&format!("{x} 514 m {x} 454 l S\n"));
    }

    let written = markdown_of(&(marked_list() + &table));

    assert_eq!(
        written.trim(),
        "Intro\n\n- write report\n\n- send invoice\n\n| Plan | SSO | Seats |\n| --- | --- | --- |\n| Free | no | 3 |\n| Team | \u{F0FC} | 25 |"
    );
}

#[test]
fn a_page_with_thousands_of_strokes_converts_its_marked_list() {
    let strokes: String = (0..4000)
        .map(|index| {
            let x = 300 + index % 200;
            format!("{x} 100 m {x} 400 l S\n")
        })
        .collect();

    let written = markdown_of(&(marked_list() + &strokes));

    assert!(written.contains("- write report"), "{written}");
    assert!(written.contains("- send invoice"), "{written}");
}

#[test]
fn a_row_that_starts_with_an_empty_cell_and_a_mark_stays_in_its_table_below_a_marked_list() {
    let table: String = [
        (500, ["Plan", "SSO", "Notes"]),
        (480, ["Free", "no", "base"]),
        (460, ["", MARK, "more"]),
        (440, ["Team", "yes", "plus"]),
    ]
    .iter()
    .flat_map(|(y, cells)| {
        [72, 220, 340]
            .iter()
            .zip(cells)
            .map(|(x, cell)| show(*x, *y, cell))
    })
    .collect();

    let written = markdown_of(&(marked_list() + &table));

    assert!(
        written.contains("- write report\n\n- send invoice"),
        "{written}"
    );
    assert!(
        written.contains("| Free | no | base |\n|  | \u{F0FC} | more |\n| Team | yes | plus |"),
        "{written}"
    );
}
