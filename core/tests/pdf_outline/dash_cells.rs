use super::support::{markdown, write};
use iqleb_core::rich_content::read_pdf;

const GLYPHS: [&str; 7] = ["-", "\\226", "\\227", "\\225", "\\267", "\\227 ", "-  "];

const DASHES: [&str; 5] = ["-", "\\226", "\\227", "\\227 ", "-  "];

fn page(pieces: &[(u32, u32, &str)], strokes: &str) -> Vec<u8> {
    let content: String = pieces
        .iter()
        .filter(|(.., text)| !text.is_empty())
        .map(|(x, y, text)| format!("BT /F 11 Tf {x} {y} Td ({text}) Tj ET\n"))
        .chain([strokes.to_owned()])
        .collect();
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F 4 0 R >> >> /Contents 5 0 R >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
    ];
    let mut out = "%PDF-1.5\n".to_owned();
    for (index, object) in objects.iter().enumerate() {
        out.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
    }
    out.push_str("trailer\n<< /Size 6 /Root 1 0 R >>\n%%EOF\n");
    out.into_bytes()
}

fn read(pieces: &[(u32, u32, &str)], strokes: &str) -> String {
    let directory = tempfile::tempdir().unwrap();
    markdown(&write(&directory, "page.pdf", &page(pieces, strokes)))
}

fn grid(rows: &[&[&str]], columns: &[u32]) -> String {
    let (left, right) = (columns[0] - 6, columns[columns.len() - 1] + 100);
    let bottom = 714 - 20 * rows.len();
    (0..=rows.len())
        .map(|row| 714 - 20 * row)
        .map(|y| format!("{left} {y} m {right} {y} l S\n"))
        .chain(
            columns
                .iter()
                .map(|x| x - 6)
                .chain([right])
                .map(|x| format!("{x} 714 m {x} {bottom} l S\n")),
        )
        .collect()
}

fn placed<'a>(rows: &[&[&'a str]], columns: &[u32]) -> Vec<(u32, u32, &'a str)> {
    rows.iter()
        .zip((0..).map(|row| 700 - 20 * row))
        .flat_map(|(cells, y)| {
            columns
                .iter()
                .zip(*cells)
                .map(move |(x, cell)| (*x, y, *cell))
        })
        .collect()
}

fn cells(markdown: &str) -> Vec<Vec<String>> {
    markdown
        .lines()
        .filter(|line| line.starts_with('|') && !line.contains("---"))
        .map(|line| {
            line.trim_matches('|')
                .split(" | ")
                .map(|cell| cell.trim().trim_start_matches('\\').to_owned())
                .collect()
        })
        .collect()
}

fn assert_cells(rows: &[&[&str]], columns: &[u32]) {
    assert_cells_of(&GLYPHS, rows, columns);
}

fn assert_cells_of(glyphs: &[&str], rows: &[&[&str]], columns: &[u32]) {
    for &glyph in glyphs {
        let drawn: Vec<Vec<&str>> = rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|cell| if *cell == "@" { glyph } else { cell })
                    .collect()
            })
            .collect();
        let drawn: Vec<&[&str]> = drawn.iter().map(Vec::as_slice).collect();
        for ruled in [false, true] {
            let strokes = if ruled {
                grid(rows, columns)
            } else {
                String::new()
            };
            let written = read(&placed(&drawn, columns), &strokes);
            let found = cells(&written);
            assert_eq!(found.len(), rows.len(), "{glyph} ruled {ruled}: {written}");
            for (found, row) in found.iter().zip(rows) {
                assert_eq!(found.len(), row.len(), "{glyph} ruled {ruled}: {written}");
                for (found, cell) in found.iter().zip(*row) {
                    if *cell == "@" {
                        assert_eq!(found.chars().count(), 1, "{glyph} ruled {ruled}: {written}");
                    } else {
                        assert_eq!(found, cell, "{glyph} ruled {ruled}: {written}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_dash_between_two_cells_stays_its_own_cell() {
    assert_cells(
        &[
            &["Plan", "SSO", "Seats"],
            &["Free", "@", "3"],
            &["Team", "yes", "25"],
            &["Biz", "@", "50"],
        ],
        &[72, 220, 340],
    );
}

#[test]
fn a_column_of_only_dashes_stays_a_column() {
    assert_cells(
        &[
            &["Tax", "@", "20"],
            &["Fee", "@", "30"],
            &["Due", "@", "40"],
        ],
        &[72, 220, 340],
    );
}

#[test]
fn a_dash_after_an_empty_first_cell_keeps_its_row_in_the_table() {
    assert_cells(
        &[
            &["Plan", "SSO", "Notes"],
            &["Free", "no", "base"],
            &["Team", "yes", "plus"],
            &["Biz", "yes", "full"],
            &["", "@", "more"],
        ],
        &[72, 220, 340],
    );
}

#[test]
fn a_dash_in_a_narrow_column_stays_its_own_cell() {
    assert_cells(
        &[
            &["Item", "VAT", "Sum"],
            &["Pen", "@", "3"],
            &["Ink", "yes", "25"],
            &["Pad", "@", "50"],
        ],
        &[72, 130, 172],
    );
}

#[test]
fn a_dash_in_the_first_column_stays_its_own_cell() {
    assert_cells(
        &[
            &["No", "Item", "Sum"],
            &["@", "Pen", "3"],
            &["7", "Ink", "25"],
            &["@", "Pad", "50"],
        ],
        &[72, 100, 160],
    );
}

#[test]
fn a_list_drawn_with_separate_markers_stays_a_list() {
    for glyph in GLYPHS {
        for indent in [14, 18, 36] {
            let written = read(
                &[
                    (72, 700, "Intro"),
                    (72, 680, glyph),
                    (72 + indent, 680, "write report"),
                    (72, 660, glyph),
                    (72 + indent, 660, "send invoice"),
                ],
                "",
            );
            assert_eq!(
                written.trim(),
                "Intro\n\n- write report\n\n- send invoice",
                "{glyph} {indent}"
            );
        }
    }
}

#[test]
fn a_list_beside_a_column_of_text_keeps_its_markers() {
    let left = [
        "The first column holds plain text",
        "that runs on for several lines and",
        "is set beside a list of tasks that",
        "stands in the second column of the",
        "same page, line beside line.",
    ];
    let right = [
        "write report",
        "send invoice",
        "call the bank",
        "book a room",
    ];
    let mut pieces = vec![(330, 700, "Tasks for the week")];
    for (row, text) in left.iter().enumerate() {
        pieces.push((72, 700 - 14 * row as u32, text));
    }
    for (row, text) in right.iter().enumerate() {
        let y = 686 - 14 * row as u32;
        pieces.push((330, y, "\\225"));
        pieces.push((348, y, text));
    }

    let written = read(&pieces, "");

    for task in right {
        assert!(written.contains(&format!("\u{2022} {task}")), "{written}");
    }
}

#[test]
fn a_list_above_a_table_with_dashes_leaves_both_whole() {
    for (glyph, row) in GLYPHS
        .iter()
        .flat_map(|glyph| [["Biz", *glyph, "50"], ["", *glyph, "50"]].map(|row| (*glyph, row)))
    {
        let mut pieces = vec![
            (72, 700, "Intro"),
            (72, 680, glyph),
            (90, 680, "write report"),
            (72, 660, glyph),
            (90, 660, "send invoice"),
        ];
        let rows = [
            ["Plan", "SSO", "Seats"],
            ["Free", "no", "3"],
            ["Team", "yes", "25"],
            row,
        ];
        for (row, y) in rows.iter().zip([500, 480, 460, 440]) {
            pieces.extend(
                [72, 220, 340]
                    .iter()
                    .zip(row)
                    .map(|(x, cell)| (*x, y, *cell)),
            );
        }

        let written = read(&pieces, "");

        assert!(
            written.contains("- write report\n\n- send invoice"),
            "{glyph}: {written}"
        );
        let found = cells(&written);
        assert_eq!(found.len(), 4, "{glyph}: {written}");
        assert_eq!(found[3].len(), 3, "{glyph}: {written}");
        assert_eq!(found[3][2], "50", "{glyph}: {written}");
    }
}

#[test]
fn a_long_table_of_dashes_converts_in_its_columns() {
    let rows: Vec<[&str; 3]> = std::iter::once(["Item", "VAT", "Sum"])
        .chain(std::iter::repeat_n(["Pen", "-", "3"], 70))
        .collect();
    let pieces: Vec<(u32, u32, &str)> = rows
        .iter()
        .zip((0..).map(|row| 780 - 11 * row))
        .flat_map(|(row, y)| {
            [72, 130, 172]
                .into_iter()
                .zip(*row)
                .map(move |(x, cell)| (x, y, cell))
        })
        .collect();

    let written = read(&pieces, "");

    let found = cells(&written);
    assert_eq!(found.len(), 71, "{written}");
    assert!(
        found[1..].iter().all(|row| *row == ["Pen", "-", "3"]),
        "{written}"
    );
}

fn repeated(header: &[&'static str], row: &[&'static str], count: usize) -> Vec<Vec<&'static str>> {
    std::iter::once(header.to_vec())
        .chain(std::iter::repeat_n(row.to_vec(), count))
        .collect()
}

#[test]
fn a_long_table_of_many_columns_keeps_every_dash() {
    let rows = repeated(
        &["Item", "VAT", "Sum", "Aa", "Bb", "Cc", "Dd", "Ee"],
        &["Pen", "-", "yes", "yes", "yes", "yes", "yes", "yes"],
        30,
    );
    let rows: Vec<&[&str]> = rows.iter().map(Vec::as_slice).collect();

    let written = read(&placed(&rows, &[72, 130, 172, 222, 272, 322, 372, 422]), "");

    let found = cells(&written);
    assert_eq!(found.len(), 31, "{written}");
    assert!(
        found[1..]
            .iter()
            .all(|row| row[1] == "-" && row[2] == "yes"),
        "{written}"
    );
}

#[test]
fn a_dash_between_a_name_and_a_number_needs_no_header() {
    assert_cells_of(
        &DASHES,
        &[
            &["Tax", "@", "20"],
            &["Fee", "@", "30"],
            &["Due", "@", "40"],
        ],
        &[72, 130, 160],
    );
}

#[test]
fn two_dashes_in_a_row_stay_two_cells() {
    assert_cells(
        &[
            &["Item", "Net", "Tax", "Sum"],
            &["Pen", "@", "@", "3"],
            &["Ink", "yes", "no", "25"],
        ],
        &[72, 200, 236, 272],
    );
    assert_cells(
        &[&["Pen", "@", "@", "3"], &["Ink", "@", "@", "25"]],
        &[72, 200, 228, 256],
    );
}

#[test]
fn a_dash_in_a_ruled_table_of_two_columns_stays_its_own_cell() {
    for glyph in GLYPHS {
        for columns in [[72, 100], [72, 130], [72, 220]] {
            for rows in [
                vec![["No", "Item"], [glyph, "Pen"], ["7", "Ink"], [glyph, "Pad"]],
                vec![[glyph, "Pen"], [glyph, "12"]],
            ] {
                let rows: Vec<&[&str]> = rows.iter().map(<[&str; 2]>::as_slice).collect();
                let written = read(&placed(&rows, &columns), &grid(&rows, &columns));
                let found = cells(&written);
                assert_eq!(found.len(), rows.len(), "{glyph} {columns:?}: {written}");
                for (found, row) in found.iter().zip(&rows) {
                    assert_eq!(found.len(), 2, "{glyph} {columns:?}: {written}");
                    assert_eq!(found[1], row[1], "{glyph} {columns:?}: {written}");
                }
            }
        }
    }
}

#[test]
fn a_dash_and_a_word_a_little_off_their_columns_stay_two_cells() {
    for off in 0..=6 {
        let rows = [
            ["Ink", "no", "yes"],
            ["Pen", "-", "yes"],
            ["Pad", "no", "yes"],
        ];
        let mut pieces: Vec<(u32, u32, &str)> = Vec::new();
        for (row, y) in rows.iter().zip([700, 680, 660]) {
            let shift = if row[1] == "-" { off } else { 0 };
            pieces.extend(
                [72, 160, 200 + shift]
                    .iter()
                    .zip(row)
                    .map(|(x, cell)| (*x, y, *cell)),
            );
        }
        let written = read(&pieces, "");
        assert_eq!(
            cells(&written),
            rows.map(|row| row.to_vec()),
            "{off}: {written}"
        );
    }
}

#[test]
fn a_list_below_numbered_references_keeps_its_markers() {
    let written = read(
        &[
            (72, 700, "[1]"),
            (90, 700, "Smith, on things"),
            (72, 680, "[2]"),
            (90, 680, "Jones, on more"),
            (72, 640, "\\225"),
            (90, 640, "write report"),
            (72, 620, "\\225"),
            (90, 620, "send invoice"),
        ],
        "",
    );

    assert!(
        written.contains("- write report\n\n- send invoice"),
        "{written}"
    );
}

#[test]
fn a_list_with_a_wide_indent_keeps_its_markers() {
    let written = read(
        &[
            (72, 700, "Intro"),
            (72, 680, "\\225"),
            (130, 680, "write report"),
            (72, 660, "\\225"),
            (130, 660, "send invoice"),
        ],
        "",
    );

    assert_eq!(written.trim(), "Intro\n\n- write report\n\n- send invoice");
}

const LIST: [(u32, u32, &str); 6] = [
    (72, 600, "\\225"),
    (90, 600, "review the plan"),
    (72, 582, "\\225"),
    (90, 582, "send invoice"),
    (72, 564, "\\225"),
    (90, 564, "book a room for the team"),
];

const LIST_TEXT: &str = "- review the plan\n\n- send invoice\n\n- book a room for the team";

#[test]
fn a_list_above_a_table_that_starts_at_the_same_edge_keeps_its_markers() {
    let rows = [
        ["Name", "Role", "Office"],
        ["Ann", "Lead", "Oslo"],
        ["Bo", "Engineer", "Rome"],
        ["Cy", "Manager", "Kyiv"],
    ];
    let mut pieces = LIST.to_vec();
    for (row, y) in rows.iter().zip([500, 482, 464, 446]) {
        pieces.extend(
            [72, 160, 300]
                .iter()
                .zip(row)
                .map(|(x, cell)| (*x, y, *cell)),
        );
    }

    let written = read(&pieces, "");

    assert!(written.contains(LIST_TEXT), "{written}");
    assert_eq!(cells(&written), rows.map(|row| row.to_vec()), "{written}");
}

#[test]
fn a_list_whose_text_is_drawn_in_boxes_keeps_its_markers() {
    let boxes = "86 595 164 16 re S\n86 577 164 16 re S\n86 559 164 16 re S\n";

    for strokes in [boxes, "84 540 m 84 640 l S\n"] {
        let written = read(&LIST, strokes);
        assert!(written.contains(LIST_TEXT), "{strokes}: {written}");
    }
}

#[test]
fn a_list_beside_thousands_of_short_strokes_converts() {
    let strokes: String = (0..3000)
        .map(|index| {
            format!(
                "{:.2} 100 m {:.2} 104 l S\n",
                78.0 + index as f64 / 300.0,
                78.0 + index as f64 / 300.0
            )
        })
        .collect();

    let written = read(&LIST, &strokes);

    assert!(written.contains(LIST_TEXT), "{written}");
}

#[test]
fn a_dash_below_a_year_or_a_letter_stays_its_own_cell() {
    for header in [["Name", "2023", "2024"], ["Name", "A", "B"]] {
        assert_cells(
            &[&header, &["Pen", "@", "yes"], &["Ink", "3", "yes"]],
            &[72, 160, 200],
        );
    }
}

#[test]
fn bullets_below_a_numbered_list_beside_text_keep_their_markers() {
    let left = [
        "The first column holds plain text",
        "that runs on for several lines and",
        "is set beside a list of tasks that",
        "stands in the second column here",
    ];
    let right = [
        ("1.", "write report"),
        ("2.", "send invoice"),
        ("\\225", "call the bank"),
        ("\\225", "book a room"),
    ];
    let pieces: Vec<(u32, u32, &str)> = left
        .iter()
        .zip(right)
        .zip([700, 686, 672, 658])
        .flat_map(|((text, (label, item)), y)| [(72, y, *text), (330, y, label), (348, y, item)])
        .collect();

    let written = read(&pieces, "");

    for task in ["call the bank", "book a room"] {
        assert!(written.contains(&format!("\u{2022} {task}")), "{written}");
    }
}

#[test]
fn a_list_between_the_lines_of_two_boxes_keeps_its_markers() {
    let boxes = "36 40 540 700 re S\n86 550 200 70 re S\n";

    let written = read(&LIST, boxes);

    assert!(written.contains(LIST_TEXT), "{written}");
}

#[test]
fn a_dash_below_a_header_that_ends_with_a_dot_stays_its_own_cell() {
    for header in ["Max.", "No."] {
        assert_cells(
            &[
                &["Item", header, "Used"],
                &["Pen", "@", "yes"],
                &["Ink", "@", "no"],
            ],
            &[72, 160, 200],
        );
    }
}

#[test]
fn a_dash_beside_a_divider_below_a_joined_header_is_not_a_list_marker() {
    let strokes =
        "66 714 200 -60 re S\n66 694 m 266 694 l S\n66 674 m 266 674 l S\n94 654 m 94 694 l S\n";

    let source = page(
        &[
            (72, 700, "Stock"),
            (72, 680, "-"),
            (100, 680, "Pen"),
            (72, 660, "-"),
            (100, 660, "Ink"),
        ],
        strokes,
    );

    let directory = tempfile::tempdir().unwrap();
    assert!(read_pdf(&write(&directory, "page.pdf", &source)).is_err());
}
