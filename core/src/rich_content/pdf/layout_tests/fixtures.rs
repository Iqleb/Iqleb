use super::super::test_support::refusal;

pub(super) const HELVETICA_BOLD: &str =
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>";

pub(super) const ARIAL_BOLD: &str = "<< /Type /Font /Subtype /TrueType /BaseFont /Arial,Bold >>";

pub(super) const COURIER: &str = "<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>";

pub(super) const TIMES_BOLD_ITALIC: &str =
    "<< /Type /Font /Subtype /Type1 /BaseFont /Times-BoldItalic >>";

pub(super) fn wide_font(widths: &str, extra: &str) -> String {
    format!(
        "<< /Type /Font /Subtype /TrueType /BaseFont /Foo /FirstChar 32 /LastChar 126 /Widths {widths} {extra} >>"
    )
}

pub(super) fn thousand_widths() -> String {
    format!("[{}]", vec!["1000"; 95].join(" "))
}

pub(super) fn pieces(first: &str, gap_pt: f64, second: &str) -> String {
    format!("BT /F1 12 Tf 1 0 0 1 72 700 Tm ({first}) Tj ET BT /F2 12 Tf 1 0 0 1 {x:.3} 700 Tm ({second}) Tj ET", x = gap_pt)
}

pub(super) fn picture(name: &str, x: i32, y: i32, width: i32, height: i32) -> String {
    format!("q {width} 0 0 {height} {x} {y} cm /{name} Do Q ")
}

pub(super) fn assert_side_by_side(data: &[u8]) {
    assert!(refusal(data).contains("text sits side by side"));
}
