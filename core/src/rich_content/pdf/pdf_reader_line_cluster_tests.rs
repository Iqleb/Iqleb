use super::interleave::merge_interleaved;
use super::layout::BULLET_JOIN_STEPS;
use super::test_support::*;
use super::*;

fn item(text: &str, x_emu: i64, y_emu: i64, width_emu: i64, height_emu: i64) -> TextItem {
    TextItem {
        text: text.to_string(),
        x_emu,
        y_emu,
        width_emu,
        height_emu,
        faces: Vec::new(),
        extents: vec![Extent {
            bytes: text.len(),
            from_emu: x_emu,
            to_emu: x_emu + width_emu,
        }],
        links: Vec::new(),
        mcid: None,
    }
}

#[test]
fn a_baseline_exactly_at_the_line_tolerance_joins_the_line() {
    let merged = merge_interleaved(vec![
        item("x", 0, 0, 1000, 1000),
        item(" ", 500, 50, 100, 1000),
    ]);
    assert_eq!(merged.len(), 1);
}

#[test]
fn a_short_item_joins_the_line_by_the_taller_height() {
    let merged = merge_interleaved(vec![
        item("x", 0, 0, 1000, 1000),
        item(" ", 500, 950, 100, 100),
    ]);
    assert_eq!(merged.len(), 1);
}

#[test]
fn a_line_keeps_the_height_of_its_tallest_item() {
    let merged = merge_interleaved(vec![
        item("x", 0, 0, 1000, 1000),
        item(" ", 100, 900, 100, 100),
        item(" ", 200, 940, 100, 100),
    ]);
    assert_eq!(merged.len(), 1);
}

#[test]
fn marker_joining_that_uses_exactly_its_step_allowance_is_not_refused() {
    const MARKERS: usize = 528;
    const WORDS: usize = 512;
    let mut content = String::new();
    for index in 0..MARKERS {
        content.push_str(&format!(
            "BT /F1 0.01 Tf {:.2} 700 Td (-) Tj ET ",
            0.03 * index as f64
        ));
    }
    for index in 0..WORDS {
        content.push_str(&format!(
            "BT /F1 0.01 Tf {:.2} 700 Td (a) Tj ET ",
            0.03 * (MARKERS + index + 1) as f64
        ));
    }
    let data = font_pdf(&content, &[HELVETICA_WIN_ANSI]);
    BULLET_JOIN_STEPS.set(0);
    let refused = refusal(&data);
    assert_eq!(
        BULLET_JOIN_STEPS.get(),
        (MARKERS + WORDS) * 256 + 4096,
        "{refused}"
    );
    assert!(!refused.contains("marker joining steps"), "{refused}");
}
