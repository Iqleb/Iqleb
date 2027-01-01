use super::support::*;

#[test]
fn arabic_and_hebrew_paragraphs_are_right_to_left() {
    let text = "مرحبا بالعالم\n\nשלום עולם\n\nHello world\n";
    let (html, _) = convert_to_html("mixed.md", text.as_bytes());
    assert!(html.contains("<p dir=\"rtl\">مرحبا بالعالم</p>"), "{html}");
    assert!(html.contains("<p dir=\"rtl\">שלום עולם</p>"), "{html}");
    assert!(html.contains("<p dir=\"ltr\">Hello world</p>"), "{html}");
    assert_well_formed(&html);
}

#[test]
fn plain_text_keeps_the_direction_of_each_line() {
    let (html, _) = convert_to_html("lines.txt", "مرحبا\n\nשלום\n\nhello\n".as_bytes());
    assert!(html.contains("dir=\"rtl\">مرحبا</p>"), "{html}");
    assert!(html.contains("dir=\"rtl\">שלום</p>"), "{html}");
    assert!(html.contains("dir=\"ltr\">hello</p>"), "{html}");
}

#[test]
fn right_to_left_headings_and_list_items_carry_their_direction() {
    let (html, _) = convert_to_html("rtl.md", "# عنوان\n\n- بند\n".as_bytes());
    assert!(html.contains("<h1 dir=\"rtl\">عنوان</h1>"), "{html}");
    assert!(html.contains("<li dir=\"rtl\">بند</li>"), "{html}");
}

#[test]
fn the_stylesheet_aligns_with_the_text_direction() {
    let (html, _) = convert_to_html("any.md", b"text\n");
    assert!(html.contains(".end{text-align:end}"));
    assert!(!html.contains("text-align:left"));
    assert!(!html.contains("text-align:right"));
}
