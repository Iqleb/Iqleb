use super::markdown_list_continuations::through_docx as xml_and_markdown;

fn through_docx(markdown: &str) -> String {
    xml_and_markdown(markdown).1
}

#[test]
fn a_heading_inside_an_item_keeps_its_item() {
    let source = "- a\n\n  ## head\n\n- b\n";
    assert_eq!(through_docx(source), source);
}

#[test]
fn an_html_block_inside_an_item_keeps_its_item() {
    assert_eq!(
        through_docx("- a\n\n  <div>x</div>\n\n- b\n"),
        "- a\n\n  x\n\n- b\n"
    );
}

#[test]
fn a_block_quote_alert_title_inside_an_item_keeps_its_item() {
    assert_eq!(
        through_docx("- a\n\n  > [!NOTE]\n  > text\n\n- b\n"),
        "- a\n\n  Note:\n\n  text\n\n- b\n"
    );
}

#[test]
fn a_heading_after_the_list_stays_flush() {
    let source = "- a\n\n## head\n\n- b\n";
    assert_eq!(through_docx(source), source);
}
