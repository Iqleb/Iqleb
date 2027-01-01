use super::super::test_support::*;

fn matrix_pdf(matrix: &str) -> Vec<u8> {
    font_pdf(
        &format!("BT /F1 12 Tf {matrix} 72 700 Tm (Hello) Tj 1 0 0 1 72 650 Tm (Below) Tj ET"),
        &[HELVETICA],
    )
}

#[test]
fn a_horizontal_shear_reads_as_upright_text_in_the_same_order() {
    let sheared = converts(&matrix_pdf("1 0 0.3462535606 1"));
    let upright = converts(&matrix_pdf("1 0 0 1"));
    assert_eq!(sheared, upright);
    assert!(sheared.find("Hello").unwrap() < sheared.find("Below").unwrap());
}

#[test]
fn rotated_and_mirrored_matrices_still_refuse() {
    for matrix in ["0 1 -1 0", "1 0.3 0 1", "1 0.3 0.3 1", "0 1 0.3 1"] {
        assert!(
            refusal(&matrix_pdf(matrix)).contains("rotated or skewed text matrix"),
            "{matrix}"
        );
    }
    for matrix in ["-1 0 0 1", "1 0 0 0"] {
        assert!(
            refusal(&matrix_pdf(matrix)).contains("mirrored or degenerate"),
            "{matrix}"
        );
    }
}
