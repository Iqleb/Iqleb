use super::super::test_support::*;
use super::super::*;
use super::fixtures::*;

fn placement_pdf(content: &str) -> Vec<u8> {
    let jpeg = tiny_jpeg();
    let mut pdf = String::from("%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 7 0 R >> /XObject << /Im1 5 0 R /Im2 6 0 R /Im3 8 0 R >> >> /Contents 4 0 R >>\nendobj\n");
    pdf.push_str(&format!(
        "4 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\n",
        content.len()
    ));
    let mut bytes = pdf.into_bytes();
    for id in [5, 6, 8] {
        bytes.extend_from_slice(
            format!("{id} 0 obj\n<< /Type /XObject /Subtype /Image /Width 16 /Height 16 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n", jpeg.len()).as_bytes(),
        );
        bytes.extend_from_slice(&jpeg);
        bytes.extend_from_slice(b"\nendstream\nendobj\n");
    }
    bytes.extend_from_slice(b"7 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\ntrailer << /Root 1 0 R >>\n%%EOF\n");
    bytes
}

fn placed_order(content: &str) -> Vec<String> {
    let pdf = placement_pdf(content);
    let report = parse_pdf(&pdf, &ProcessingLimits::default(), &WorkControl::default())
        .expect("placement page converts");
    page_order(&report, 0)
}

#[test]
fn a_figure_between_a_caption_and_a_paragraph_stays_between_them() {
    let content =
        line(72, 740, "Caption") + &picture("Im1", 72, 560, 200, 150) + &line(72, 540, "Below");
    assert_eq!(placed_order(&content), ["Caption", "image@72,82", "Below"]);
}

#[test]
fn a_letterhead_picture_above_all_text_comes_first() {
    let content =
        line(72, 600, "Body one") + &picture("Im1", 72, 700, 100, 50) + &line(72, 500, "Body two");
    assert_eq!(
        placed_order(&content),
        ["image@72,42", "Body one", "Body two"]
    );
}

#[test]
fn a_picture_below_all_text_comes_last() {
    let content =
        picture("Im1", 72, 100, 100, 50) + &line(72, 700, "Top") + &line(72, 600, "Middle");
    assert_eq!(placed_order(&content), ["Top", "Middle", "image@72,642"]);
}

#[test]
fn stacked_pictures_read_top_to_bottom_whatever_the_paint_order() {
    let content = picture("Im1", 50, 20, 100, 100) + &picture("Im2", 50, 140, 100, 100);
    assert_eq!(placed_order(&content), ["image@50,552", "image@50,672"]);
}

#[test]
fn pictures_at_the_same_height_read_left_to_right_whatever_the_paint_order() {
    let content = picture("Im1", 300, 500, 100, 100) + &picture("Im2", 72, 500, 100, 100);
    assert_eq!(placed_order(&content), ["image@72,192", "image@300,192"]);
}

#[test]
fn a_picture_beside_a_text_line_goes_before_the_line_whose_top_is_below_its_own() {
    let content = line(72, 740, "Top")
        + &picture("Im1", 300, 600, 100, 100)
        + &line(72, 650, "Beside the picture")
        + &line(72, 500, "Last");
    assert_eq!(
        placed_order(&content),
        ["Top", "image@300,92", "Beside the picture", "Last"]
    );
}

#[test]
fn a_picture_within_a_line_height_of_a_line_goes_before_it_only_when_to_its_left() {
    let left = picture("Im1", 50, 700, 20, 20) + &line(72, 700, "Line");
    assert_eq!(placed_order(&left), ["image@50,72", "Line"]);
    let right = picture("Im1", 300, 700, 20, 20) + &line(72, 700, "Line");
    assert_eq!(placed_order(&right), ["Line", "image@300,72"]);
    let far = picture("Im1", 50, 740, 20, 20) + &line(72, 700, "Line");
    assert_eq!(placed_order(&far), ["image@50,32", "Line"]);
    let below = picture("Im1", 50, 660, 20, 20) + &line(72, 700, "Line");
    assert_eq!(placed_order(&below), ["Line", "image@50,112"]);
}

#[test]
fn a_flipped_picture_is_placed_by_its_top_edge() {
    let content =
        line(72, 740, "Cap") + "q -100 0 0 -100 272 600 cm /Im1 Do Q " + &line(72, 480, "After");
    assert_eq!(placed_order(&content), ["Cap", "image@172,192", "After"]);
}

#[test]
fn three_pictures_and_four_lines_interleave_by_position() {
    let content = picture("Im1", 72, 300, 50, 50)
        + &line(72, 700, "L1")
        + &picture("Im2", 72, 600, 50, 50)
        + &line(72, 500, "L2")
        + &picture("Im3", 72, 420, 50, 50)
        + &line(72, 380, "L3")
        + &line(72, 360, "L4");
    assert_eq!(
        placed_order(&content),
        [
            "L1",
            "image@72,142",
            "L2",
            "image@72,322",
            "L3",
            "L4",
            "image@72,442"
        ]
    );
}

#[test]
fn pictures_above_and_below_a_table_surround_it() {
    let content = picture("Im1", 72, 720, 50, 50) + &grid(&picture("Im2", 72, 400, 50, 50));
    assert_eq!(
        placed_order(&content),
        ["image@72,22", "table", "image@72,342"]
    );
}

#[test]
fn a_page_with_one_picture_and_no_text_keeps_it() {
    let content = picture("Im1", 72, 500, 100, 100);
    assert_eq!(placed_order(&content), ["image@72,192"]);
}

#[test]
fn a_tall_picture_is_ordered_by_its_top_edge_not_its_bottom_edge() {
    let content = picture("Im2", 300, 600, 50, 50) + &picture("Im1", 72, 300, 100, 400);
    assert_eq!(placed_order(&content), ["image@72,92", "image@300,142"]);
}

#[test]
fn pictures_without_text_read_top_to_bottom_whatever_their_columns_or_paint_order() {
    let left_lower = [
        picture("Im1", 72, 100, 50, 50) + &picture("Im2", 300, 500, 50, 50),
        picture("Im2", 300, 500, 50, 50) + &picture("Im1", 72, 100, 50, 50),
    ];
    for content in left_lower {
        assert_eq!(placed_order(&content), ["image@300,242", "image@72,642"]);
    }
    let left_higher = [
        picture("Im1", 72, 500, 50, 50) + &picture("Im2", 300, 100, 50, 50),
        picture("Im2", 300, 100, 50, 50) + &picture("Im1", 72, 500, 50, 50),
    ];
    for content in left_higher {
        assert_eq!(placed_order(&content), ["image@72,242", "image@300,642"]);
    }
}

#[test]
fn three_pictures_in_an_l_layout_read_top_to_bottom_then_left_to_right() {
    let content = picture("Im3", 300, 300, 50, 50)
        + &picture("Im1", 300, 600, 50, 50)
        + &picture("Im2", 72, 300, 50, 50);
    assert_eq!(
        placed_order(&content),
        ["image@300,142", "image@72,442", "image@300,442"]
    );
}

#[test]
fn a_picture_well_above_a_line_comes_first_even_when_to_its_right() {
    let content = picture("Im1", 300, 706, 50, 30) + &line(72, 700, "Line");
    assert_eq!(placed_order(&content), ["image@300,56", "Line"]);
}

#[test]
fn a_picture_well_below_a_line_comes_after_even_when_to_its_left() {
    let content = picture("Im1", 40, 658, 50, 30) + &line(72, 700, "Line");
    assert_eq!(placed_order(&content), ["Line", "image@40,104"]);
}

fn grid(extra: &str) -> String {
    line(72, 650, "A1")
        + &line(250, 650, "B1")
        + &line(72, 630, "A2")
        + &line(250, 630, "B2")
        + &line(72, 610, "A3")
        + &line(250, 610, "B3")
        + extra
}

#[test]
fn a_picture_well_above_a_table_comes_first_even_when_to_its_right() {
    let content = grid(&picture("Im1", 300, 656, 50, 30));
    assert_eq!(placed_order(&content), ["image@300,106", "table"]);
}

#[test]
fn a_picture_well_below_a_table_top_comes_after_even_when_to_its_left() {
    let content = grid(&picture("Im1", 40, 608, 50, 30));
    assert_eq!(placed_order(&content), ["table", "image@40,154"]);
}
