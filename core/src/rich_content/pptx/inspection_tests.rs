use super::*;
use crate::rich_content::{Paragraph, Run};

fn paragraph(runs: impl Iterator<Item = String>) -> Paragraph {
    Paragraph {
        runs: runs
            .map(|text| Run {
                text,
                ..Run::default()
            })
            .collect(),
        ..Paragraph::default()
    }
}

fn seeded_words(count: usize) -> impl Iterator<Item = String> {
    (0..count).map(|index| match index * 7 % 5 {
        0 => format!("w\u{f6}rd{index:04} "),
        1 => " \t".to_owned(),
        2 => format!("two  {index:04}"),
        3 => String::new(),
        _ => format!("{index:04}"),
    })
}

fn preview(runs: Vec<String>) -> String {
    let mut tally = Tally::default();
    tally.text(&paragraph(runs.into_iter()));
    tally.preview.chars().take(MAX_PREVIEW_CHARS).collect()
}

#[test]
fn the_preview_joins_the_words_of_every_run() {
    for count in [0, 1, 7, 90, 900] {
        let runs: Vec<String> = seeded_words(count).collect();
        let words = runs
            .iter()
            .flat_map(|run| run.split_whitespace())
            .collect::<Vec<_>>()
            .join(" ");
        let expected: String = words.chars().take(MAX_PREVIEW_CHARS).collect();
        assert_eq!(preview(runs), expected, "{count}");
    }
}
