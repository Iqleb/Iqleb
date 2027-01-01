use super::super::test_support::*;

fn line(second_x: &str, second: &str) -> Vec<u8> {
    font_pdf(
        &format!(
            "BT /F1 11 Tf 1 0 0 1 72 700 Tm [(Plain) -1700 ( )] TJ 1 0 0 1 {second_x} 700 Tm ({second}) Tj ET"
        ),
        &[HELVETICA],
    )
}

#[test]
fn a_run_drawn_into_the_gap_of_a_line_reads_in_place() {
    let text = converts(&line("96.6", "mm"));
    assert!(text.contains("Plainmm"), "{text}");
}

#[test]
fn a_run_drawn_far_from_the_line_still_refuses() {
    let data = line("300", "mm");
    assert!(refusal(&data).contains("text sits side by side"));
}

#[test]
fn a_run_of_another_size_on_the_same_baseline_reads_in_place() {
    let data = font_pdf(
        "BT /F1 11 Tf 1 0 0 1 72 700 Tm [(Plain) -1700 ( )] TJ /F1 9 Tf 1 0 0 1 96.6 700 Tm (mm) Tj ET",
        &[HELVETICA],
    );
    let text = converts(&data);
    assert!(text.contains("Plainmm"), "{text}");
}

#[test]
fn a_space_drawn_over_the_space_of_the_line_is_kept_once() {
    let data = font_pdf(
        "BT /F1 11 Tf 1 0 0 1 72 700 Tm [(Plain) -1700 ( )] TJ 1 0 0 1 96.6 700 Tm [(mm) -1000 (nn)] TJ ET",
        &[HELVETICA],
    );
    let text = converts(&data);
    assert!(text.contains("Plainmm nn"), "{text}");
}
