use super::support::*;

fn numbers(body: &str) -> Vec<u32> {
    paragraphs(&read_book(&[body]))
        .into_iter()
        .map(|paragraph| paragraph.list.as_ref().unwrap().number.unwrap())
        .collect()
}

#[test]
fn letter_and_roman_list_types_keep_their_markers() {
    let document = read_book(&[
        "<ol type=\"a\" start=\"26\"><li>x</li><li>x<ol type=\"I\"><li>x</li></ol></li></ol>\
         <ol type=\"A\"><li>x</li></ol><ol type=\"i\"><li>x</li><li type=\"1\">x</li><li>x</li></ol>\
         <ol type=\"disc\" start=\"0\"><li>x</li></ol><ul type=\"a\"><li>x</li></ul>",
    ]);
    let markers: Vec<_> = paragraphs(&document)
        .into_iter()
        .map(|paragraph| paragraph.list.as_ref().unwrap().marker.as_str())
        .collect();
    assert_eq!(
        markers,
        ["z.", "aa.", "I.", "A.", "i.", "2.", "iii.", "0.", "•"]
    );
}

#[test]
fn an_item_value_restarts_only_its_own_ordered_list() {
    let document = read_book(&[r#"<ol start="4"><li>a</li><li value=" 9 " type="I">b<ol>
            <li value="26" type="a">c</li><li>d</li></ol></li><li>e</li>
            <li value="bad">f</li><li value="0">g</li><li>h</li></ol>
            <ul><li value="8">i</li></ul>"#]);
    let markers: Vec<_> = paragraphs(&document)
        .into_iter()
        .map(|paragraph| {
            let item = paragraph.list.as_ref().unwrap();
            (item.number, item.marker.as_str())
        })
        .collect();
    assert_eq!(
        markers,
        [
            (Some(4), "4."),
            (Some(9), "IX."),
            (Some(26), "z."),
            (Some(27), "27."),
            (Some(10), "10."),
            (Some(11), "11."),
            (Some(0), "0."),
            (Some(1), "1."),
            (None, "•"),
        ]
    );
}

#[test]
fn signed_item_values_count_on_before_the_display_number_is_clamped() {
    assert_eq!(
        numbers(
            r#"<ol><li value="-1">a</li><li>b</li><li>c</li>
            <li value="9223372036854775807">d</li><li>e</li></ol>"#
        ),
        [0, 0, 1, u32::MAX, u32::MAX]
    );
}

#[test]
fn reversed_lists_count_direct_items_and_continue_down_from_explicit_values() {
    assert_eq!(
        numbers(
            r#"<div></div>
        <ol reversed="reversed"><li>a<ol reversed="">
            <li>b</li><li>c</li></ol></li><li/><li value="8">d</li><li>e</li></ol>
            <ol reversed="" start=" 6 "><li>f</li><li>g</li></ol>"#
        ),
        [4, 2, 1, 8, 7, 6, 5]
    );
}

#[test]
fn negative_list_start_counts_on_before_the_display_number_is_clamped() {
    assert_eq!(
        numbers(r#"<ol start="-2"><li>a</li><li>b</li><li>c</li><li>d</li></ol>"#),
        [0, 0, 0, 1]
    );
}
