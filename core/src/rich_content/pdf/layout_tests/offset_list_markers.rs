use super::super::test_support::*;
use super::super::*;

fn numbered_list(count: i32) -> String {
    let mut content = String::new();
    for number in 1..=count {
        let y = 752 - 12 * (number - 1);
        content += &format!("BT /F1 12 Tf 78 {y} Td ({number}) Tj ET ");
        content += &format!(
            "BT /F1 10 Tf 96 {} Td (Item number {number} with some text) Tj ET ",
            y + 2
        );
    }
    content
}

#[test]
fn a_numbered_list_whose_text_sits_two_points_above_its_markers_converts() {
    let pdf = font_pdf(&numbered_list(5), &[HELVETICA]);
    let report = parse_pdf(&pdf, &ProcessingLimits::default(), &WorkControl::default())
        .expect("page converts");
    assert_eq!(
        page_order(&report, 0),
        [
            "1 Item number 1 with some text",
            "2 Item number 2 with some text",
            "3 Item number 3 with some text",
            "4 Item number 4 with some text",
            "5 Item number 5 with some text",
        ]
    );
}
