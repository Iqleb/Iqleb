use super::*;

pub(super) fn matrix_refusal(drawn: impl std::fmt::Display) -> SafetyError {
    unsupported(format!(
        "{drawn} drawn with a rotated, skewed, or degenerate matrix is not supported"
    ))
}

pub(super) fn compose_transform(values: &[f64], ctm: [f64; 6]) -> Option<[f64; 6]> {
    (values[1] == 0.0 && values[2] == 0.0 && values[0] != 0.0 && values[3] != 0.0).then(|| {
        [
            values[0] * ctm[0],
            0.0,
            0.0,
            values[3] * ctm[3],
            values[4] * ctm[0] + ctm[4],
            values[5] * ctm[3] + ctm[5],
        ]
    })
}

pub(super) fn image_bounds(
    matrix: [f64; 6],
    canvas: CanvasSize,
) -> Result<CanvasRect, SafetyError> {
    let width = points_to_emu(matrix[0].abs())?;
    let height = points_to_emu(matrix[3].abs())?;
    let x = points_to_emu(matrix[4].min(matrix[4] + matrix[0]))?;
    let y = canvas
        .height_emu
        .checked_sub(points_to_emu(matrix[5].max(matrix[5] + matrix[3]))?)
        .ok_or_else(|| malformed("image transform exceeds page canvas"))?;
    Ok(CanvasRect {
        x_emu: x,
        y_emu: y,
        width_emu: width,
        height_emu: height,
    })
}
