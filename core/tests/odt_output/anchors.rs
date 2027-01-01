use iqleb_core::rich_content::{DocumentBlock, Paragraph, Run};

use super::support::{document, linked, run, written};

fn warnings(runs: Vec<Run>) -> Vec<String> {
    written(&document(vec![DocumentBlock::Paragraph(Paragraph {
        runs,
        ..Paragraph::default()
    })]))
    .diagnostics
    .into_iter()
    .filter(|diagnostic| diagnostic.construct == "link bookmark")
    .map(|diagnostic| diagnostic.message)
    .collect()
}

fn count(links: usize) -> Vec<String> {
    vec![format!("{links} in-document link(s) were written but lead nowhere because ODT output writes no bookmarks.")]
}

#[test]
fn a_link_to_a_bookmark_is_reported() {
    assert_eq!(warnings(vec![linked("Intro", "#_Toc1")]), count(1));
}

#[test]
fn one_link_split_over_several_runs_counts_once() {
    let runs = vec![
        linked("Intro", "#_Toc1"),
        linked(" 2", "#_Toc1"),
        run(" and "),
        linked("Intro", "#_Toc1"),
        linked("Figure", "#_Ref1"),
    ];
    assert_eq!(warnings(runs), count(3));
}

#[test]
fn web_links_and_dropped_links_are_not_reported() {
    let runs = vec![
        linked("web", "https://example.com/#part"),
        linked("dropped", "#Intro|outline"),
    ];
    assert_eq!(warnings(runs), Vec::<String>::new());
}
