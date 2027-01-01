use crate::matrix::matrix_row;

matrix_row!(PPTX_ROW, [Pptx], [Png: Beta, Jpeg: Beta, Pdf: Beta]);
matrix_row!(
    ODP_ROW,
    [Odp],
    [Png: Beta, Jpeg: Beta, Pdf: Beta, Pptx: Beta]
);
