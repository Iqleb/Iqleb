use std::fmt::Write;

use iqleb_core::IqlebError;

use super::support::{pdf_bytes, read_sheets, to_xlsx};

struct Case {
    name: &'static str,
    ruled: bool,
    page_attributes: &'static str,
    items: Vec<(i32, i32, &'static str)>,
    expected: Expected,
}

#[derive(Debug, PartialEq, Eq)]
enum Expected {
    Detected(&'static [&'static str]),
    Refused(&'static str),
}

fn drawn(logical: &'static str) -> &'static str {
    if logical.chars().any(char::is_alphabetic) {
        Box::leak(logical.chars().rev().collect::<String>().into_boxed_str())
    } else {
        logical
    }
}

fn grid(top: i32, columns: &[i32], rows: &[&[&'static str]]) -> Vec<(i32, i32, &'static str)> {
    rows.iter()
        .enumerate()
        .flat_map(|(row, cells)| {
            cells
                .iter()
                .enumerate()
                .map(move |(column, text)| (columns[column], top - 18 * row as i32, *text))
        })
        .collect()
}

fn rule_lines(top: i32, columns: &[i32], rows: usize, width: i32) -> String {
    let mut lines = String::new();
    for row in 0..=rows {
        let y = top + 12 - 18 * row as i32;
        write!(
            lines,
            "0.5 w {} {y} m {} {y} l S ",
            columns[0] - 6,
            columns[0] + width
        )
        .unwrap();
    }
    for column in columns {
        write!(
            lines,
            "0.5 w {} {} m {} {} l S ",
            column - 6,
            top + 12,
            column - 6,
            top + 12 - 18 * rows as i32
        )
        .unwrap();
    }
    lines
}

fn content(case: &Case) -> String {
    let mut content = String::new();
    if case.ruled {
        content.push_str(&rule_lines(700, &[72, 192, 312, 432], 4, 160));
    }
    content.push_str("BT /F1 10 Tf ");
    for (x, y, text) in &case.items {
        write!(content, "1 0 0 1 {x} {y} Tm ({text}) Tj ").unwrap();
    }
    content.push_str("ET");
    content
}

const COLUMNS: [i32; 4] = [72, 192, 312, 432];

fn cases() -> Vec<Case> {
    let statement: &[&[&'static str]] = &[
        &["Item", "2024", "2023", "Change"],
        &["Revenue", "1,204.50", "1,100.00", "9.5%"],
        &["Costs", "(80.25)", "(75.00)", "7.0%"],
        &["Profit", "1,124.25", "1,025.00", "9.7%"],
    ];
    let mut cases = vec![
        Case {
            name: "unruled statement grid",
            ruled: false,
            page_attributes: "",
            items: grid(700, &COLUMNS, statement),
            expected: Expected::Detected(&["p1-t1"]),
        },
        Case {
            name: "ruled statement grid",
            ruled: true,
            page_attributes: "",
            items: grid(700, &COLUMNS, statement),
            expected: Expected::Detected(&["p1-t1"]),
        },
        Case {
            name: "statement under a title line",
            ruled: false,
            page_attributes: "",
            items: [
                vec![(72, 740, "Income statement")],
                grid(700, &COLUMNS, statement),
            ]
            .concat(),
            expected: Expected::Detected(&["p1-t1"]),
        },
        Case {
            name: "invoice with address block and line items",
            ruled: true,
            page_attributes: "",
            items: [
                vec![(72, 760, "Invoice 1042"), (432, 760, "Date 2026-10-01")],
                grid(
                    700,
                    &COLUMNS,
                    &[
                        &["Description", "Qty", "Price", "Total"],
                        &["Widget", "2", "5.00", "10.00"],
                        &["Gadget", "1", "7.50", "7.50"],
                        &["Total", "", "", "17.50"],
                    ],
                ),
            ]
            .concat(),
            expected: Expected::Detected(&["p1-t1"]),
        },
        Case {
            name: "grid with an empty cell",
            ruled: true,
            page_attributes: "",
            items: grid(
                700,
                &COLUMNS,
                &[
                    &["A", "B", "C", "D"],
                    &["1", "2", "3", "4"],
                    &["5", "6", "7"],
                    &["8", "9", "10", "11"],
                ],
            ),
            expected: Expected::Detected(&["p1-t1"]),
        },
        Case {
            name: "two grids on one page, read as two sheets",
            ruled: false,
            page_attributes: "",
            items: [
                grid(
                    700,
                    &COLUMNS,
                    &[
                        &["A", "B", "C", "D"],
                        &["1", "2", "3", "4"],
                        &["5", "6", "7", "8"],
                    ],
                ),
                grid(
                    500,
                    &COLUMNS,
                    &[
                        &["E", "F", "G", "H"],
                        &["9", "0", "1", "2"],
                        &["3", "4", "5", "6"],
                    ],
                ),
            ]
            .concat(),
            expected: Expected::Detected(&["p1-t1", "p1-t2"]),
        },
        Case {
            name: "grid on a rotated page",
            ruled: false,
            page_attributes: "/Rotate 90",
            items: grid(700, &COLUMNS, statement),
            expected: Expected::Detected(&["p1-t1"]),
        },
        Case {
            name: "merged header over two columns",
            ruled: true,
            page_attributes: "",
            items: [
                vec![(192, 718, "2024 to 2023")],
                grid(700, &COLUMNS, statement),
            ]
            .concat(),
            expected: Expected::Refused("unsupported-feature"),
        },
        Case {
            name: "nested table inside a cell",
            ruled: true,
            page_attributes: "",
            items: [
                grid(700, &COLUMNS, statement),
                vec![
                    (200, 640, "x"),
                    (228, 640, "y"),
                    (200, 628, "z"),
                    (228, 628, "w"),
                ],
            ]
            .concat(),
            expected: Expected::Refused("unsupported-feature"),
        },
    ];
    let arabic: &[&[&'static str]] = &[
        &["البند", "٢٠٢٤", "٢٠٢٣", "التغيير"],
        &["الإيرادات", "١٢٠٤", "١١٠٠", "٩٫٥"],
        &["التكاليف", "٨٠", "٧٥", "٧٫٠"],
        &["الربح", "١١٢٤", "١٠٢٥", "٩٫٧"],
    ];
    let hebrew: &[&[&'static str]] = &[
        &["פריט", "2024", "2023", "שינוי"],
        &["הכנסות", "1204", "1100", "9.5"],
        &["עלויות", "80", "75", "7.0"],
        &["רווח", "1124", "1025", "9.7"],
    ];
    for (name, rows, ruled) in [
        ("arabic statement", arabic, false),
        ("ruled arabic statement", arabic, true),
        ("hebrew statement", hebrew, false),
    ] {
        let items = rows
            .iter()
            .enumerate()
            .flat_map(|(row, cells)| {
                cells.iter().enumerate().map(move |(column, text)| {
                    (COLUMNS[3 - column], 700 - 18 * row as i32, drawn(text))
                })
            })
            .collect();
        cases.push(Case {
            name,
            ruled,
            page_attributes: "",
            items,
            expected: Expected::Detected(&["p1-t1"]),
        });
    }
    cases
}

#[test]
fn the_corpus_outcomes_are_the_ones_the_docs_report() {
    let directory = tempfile::tempdir().unwrap();
    let mut detected = 0;
    let all = cases();
    for case in &all {
        let input = directory
            .path()
            .join(format!("{}.pdf", case.name.replace(' ', "-")));
        std::fs::write(&input, pdf_bytes(case.page_attributes, &[content(case)])).unwrap();
        let (result, output) = to_xlsx(&input);
        let outcome = match result {
            Ok(_) => Expected::Detected(
                read_sheets(&output)
                    .into_iter()
                    .map(|sheet| &*Box::leak(sheet.name.into_boxed_str()))
                    .collect::<Vec<&'static str>>()
                    .leak(),
            ),
            Err(IqlebError::DocumentRefused { code, .. }) => Expected::Refused(code),
            Err(other) => panic!("{}: {other:?}", case.name),
        };
        assert_eq!(outcome, case.expected, "{}", case.name);
        detected += usize::from(matches!(outcome, Expected::Detected(_)));
    }
    assert_eq!((detected, all.len()), (10, 12));
}
