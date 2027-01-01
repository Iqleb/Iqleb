use super::super::markdown_support::{code_run, markdown_of, paragraph_document, styled_run};
use super::support::*;
use iqleb_core::rich_content::{write_markdown, Run};

fn commonmark_styled_code_chars(markdown: &str) -> Vec<(char, bool, bool, bool)> {
    use pulldown_cmark::{Event, Parser, Tag, TagEnd};
    let (mut bold, mut italic) = (0usize, 0usize);
    let mut chars = Vec::new();
    for event in Parser::new(markdown) {
        match event {
            Event::Start(Tag::Strong) => bold += 1,
            Event::End(TagEnd::Strong) => bold -= 1,
            Event::Start(Tag::Emphasis) => italic += 1,
            Event::End(TagEnd::Emphasis) => italic -= 1,
            Event::Text(text) => chars.extend(
                text.chars()
                    .map(|character| (character, bold > 0, italic > 0, false)),
            ),
            Event::Code(text) => chars.extend(
                text.chars()
                    .map(|character| (character, bold > 0, italic > 0, true)),
            ),
            _ => {}
        }
    }
    chars
}

const EMPHASIS_AND_CODE_STYLES: [(bool, bool, bool); 8] = [
    (false, false, false),
    (true, false, false),
    (false, true, false),
    (true, true, false),
    (false, false, true),
    (true, false, true),
    (false, true, true),
    (true, true, true),
];

fn emphasis_or_code_run(text: &str, (bold, italic, code): (bool, bool, bool)) -> Run {
    if code {
        code_run(text, bold, italic)
    } else {
        styled_run(text, bold, italic)
    }
}

fn assert_runs_keep_text_and_styles(runs: Vec<Run>, alphanumeric_only: bool, label: &str) {
    let keep = |character: &char| {
        !character.is_whitespace() && (!alphanumeric_only || character.is_alphanumeric())
    };
    let wanted = runs
        .iter()
        .flat_map(|run| {
            let code = run.style.name.is_some();
            run.text
                .chars()
                .map(move |character| (character, run.style.bold, run.style.italic, code))
        })
        .filter(|(character, ..)| keep(character))
        .collect::<Vec<_>>();
    let words = runs.iter().map(|run| run.text.as_str()).collect::<String>();
    let document = paragraph_document(runs);
    let markdown = write_markdown(&document).expect("write").markdown;
    let actual = commonmark_styled_code_chars(&markdown)
        .into_iter()
        .filter(|(character, ..)| keep(character))
        .collect::<Vec<_>>();
    assert_eq!(actual, wanted, "{label} as {markdown:?}");
    let reread = reread_words(&document)
        .iter()
        .map(|(text, _, _)| text.as_str())
        .collect::<String>();
    assert_eq!(reread, words, "{label} as {markdown:?}");
}

fn assert_combinations_keep_text_and_styles(words: [&str; 3], alphanumeric_only: bool) {
    for first in EMPHASIS_AND_CODE_STYLES {
        for second in EMPHASIS_AND_CODE_STYLES {
            for third in EMPHASIS_AND_CODE_STYLES {
                for separators in [["", ""], [" ", ""], ["", " "], [" ", " "]] {
                    let texts = [
                        format!("{}{}", words[0], separators[0]),
                        format!("{}{}", words[1], separators[1]),
                        words[2].to_string(),
                    ];
                    let runs = [first, second, third]
                        .into_iter()
                        .zip(&texts)
                        .map(|(style, text)| emphasis_or_code_run(text, style))
                        .collect::<Vec<_>>();
                    assert_runs_keep_text_and_styles(
                        runs,
                        alphanumeric_only,
                        &format!("{first:?} {second:?} {third:?} {separators:?}"),
                    );
                }
            }
        }
    }
}

#[test]
fn issue_1715_inline_code_inside_emphasis_shares_one_delimiter_pair() {
    for (runs, expected) in [
        (
            vec![
                styled_run("a ", true, false),
                code_run("b", true, false),
                styled_run(", c", true, false),
            ],
            "**a `b`, c**\n",
        ),
        (
            vec![
                styled_run("a ", false, true),
                code_run("b", false, true),
                styled_run("?", false, true),
                styled_run(" x", false, false),
            ],
            "*a `b`?* x\n",
        ),
        (
            vec![
                styled_run("Installed the ", true, false),
                code_run(".deb", true, false),
                styled_run("?", true, false),
                styled_run(" next", false, false),
            ],
            "**Installed the `.deb`?** next\n",
        ),
    ] {
        let words = runs.iter().map(|run| run.text.as_str()).collect::<String>();
        let markdown = markdown_of(runs.clone());
        assert_eq!(markdown, expected);
        assert!(!markdown.contains("****"));
        let reread = reread_words(&paragraph_document(runs))
            .iter()
            .map(|(text, _, _)| text.as_str())
            .collect::<String>();
        assert_eq!(reread, words);
    }
}

#[test]
fn issue_1715_bold_code_next_to_letters_keeps_text_and_style() {
    for (runs, expected) in [
        (
            vec![
                styled_run("word", false, false),
                code_run("code", true, false),
            ],
            "word<!---->**`code`**\n",
        ),
        (
            vec![code_run("code", true, false), styled_run("s", false, false)],
            "**`code`**<!---->s\n",
        ),
        (
            vec![
                styled_run("x", false, false),
                code_run("c", false, true),
                styled_run("y", false, false),
            ],
            "x<!---->*`c`*<!---->y\n",
        ),
    ] {
        assert_eq!(markdown_of(runs.clone()), expected);
        assert_runs_keep_text_and_styles(runs, false, expected);
    }
}

#[test]
fn issue_1715_three_runs_with_code_keep_text_and_every_style() {
    assert_combinations_keep_text_and_styles(["foo", "bar", "baz"], false);
    assert_combinations_keep_text_and_styles(["fo.", "(b)", "!z"], true);
    assert_combinations_keep_text_and_styles(["foo!", "?bar,", ";baz"], true);
    assert_combinations_keep_text_and_styles(["注意", "字体", "日本"], false);
    assert_combinations_keep_text_and_styles(["注意：", "（字）", "本。"], true);
}

#[test]
fn issue_1715_four_runs_with_code_keep_text_and_every_style() {
    for first in EMPHASIS_AND_CODE_STYLES {
        for second in EMPHASIS_AND_CODE_STYLES {
            for third in EMPHASIS_AND_CODE_STYLES {
                for fourth in EMPHASIS_AND_CODE_STYLES {
                    let runs = [first, second, third, fourth]
                        .into_iter()
                        .zip(["ab", "cd", "ef", "gh"])
                        .map(|(style, text)| emphasis_or_code_run(text, style))
                        .collect::<Vec<_>>();
                    assert_runs_keep_text_and_styles(
                        runs,
                        false,
                        &format!("{first:?} {second:?} {third:?} {fourth:?}"),
                    );
                }
            }
        }
    }
}

#[test]
fn issue_1715_documents_without_code_inside_emphasis_are_written_as_before() {
    for (runs, expected) in [
        (
            vec![
                styled_run("a", true, false),
                styled_run(" b ", false, false),
                code_run("c", false, false),
                styled_run(" d", false, true),
            ],
            "**a** b `c` *d*\n",
        ),
        (
            vec![code_run("c", true, false), styled_run(" d", false, false)],
            "**`c`** d\n",
        ),
        (
            vec![
                styled_run("a ", true, false),
                code_run("b", false, false),
                styled_run(" c", true, false),
            ],
            "**a** `b` **c**\n",
        ),
        (
            vec![code_run("a", true, false), code_run("b", false, true)],
            "**`a`***`b`*\n",
        ),
        (
            vec![
                styled_run("foo", true, false),
                styled_run("bar", true, true),
                styled_run("baz", false, true),
            ],
            "**foo*****bar***<!---->*baz*\n",
        ),
        (
            vec![
                styled_run("foo", false, true),
                styled_run("bar", true, true),
                styled_run("baz", true, false),
            ],
            "*foo****bar***<!---->**baz**\n",
        ),
    ] {
        assert_eq!(markdown_of(runs), expected);
    }
}
