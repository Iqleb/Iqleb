use super::super::markdown_support::{formatted_run, markdown_of, styled_run};
use iqleb_core::rich_content::TextStyle;

#[test]
fn adjacent_runs_with_equal_style_share_one_emphasis_span() {
    assert_eq!(
        markdown_of(vec![
            styled_run("An ", false, false),
            styled_run("import", true, false),
            styled_run("ant", true, false),
            styled_run(" notice.", false, false),
        ]),
        "An **important** notice.\n"
    );
    assert_eq!(
        markdown_of(vec![
            styled_run("An ", false, false),
            styled_run("emph", false, true),
            styled_run("asis", false, true),
            styled_run(" word.", false, false),
        ]),
        "An *emphasis* word.\n"
    );
    assert_eq!(
        markdown_of(vec![
            styled_run("bold", true, true),
            styled_run("it", true, true),
        ]),
        "***boldit***\n"
    );
}

#[test]
fn adjacent_emphasis_runs_differing_only_in_unwritten_formatting_share_one_span() {
    let coloured: fn(&mut TextStyle) = |style| {
        style.color = Some(iqleb_core::rich_content::RgbColor {
            red: 255,
            green: 0,
            blue: 0,
        })
    };
    let underlined: fn(&mut TextStyle) = |style| style.underline = true;
    let sized: fn(&mut TextStyle) = |style| style.font_size_half_points = Some(40);
    let plain: fn(&mut TextStyle) = |_| {};
    assert_eq!(
        markdown_of(vec![
            formatted_run("Hel", true, false, coloured),
            formatted_run("lo", true, false, plain),
        ]),
        "**Hello**\n"
    );
    assert_eq!(
        markdown_of(vec![
            formatted_run("Important", true, false, underlined),
            formatted_run("Notice", true, false, plain),
        ]),
        "**ImportantNotice**\n"
    );
    assert_eq!(
        markdown_of(vec![
            formatted_run("big", false, true, sized),
            formatted_run("small", false, true, plain),
        ]),
        "*bigsmall*\n"
    );
    assert_eq!(
        markdown_of(vec![
            formatted_run("a", true, true, coloured),
            formatted_run("b", true, true, underlined),
            formatted_run("c", true, true, sized),
        ]),
        "***abc***\n"
    );
}
