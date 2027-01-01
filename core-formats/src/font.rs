crate::matrix::matrix_row!(TTF_ROW, [Ttf], [Woff: Beta, Woff2: Beta]);
crate::matrix::matrix_row!(OTF_ROW, [Otf], [Woff: Beta, Woff2: Beta]);
crate::matrix::matrix_row!(WOFF_ROW, [Woff], [Ttf: Beta, Otf: Beta, Woff2: Beta]);
crate::matrix::matrix_row!(WOFF2_ROW, [Woff2], [Ttf: Beta, Otf: Beta, Woff: Beta]);
crate::matrix::matrix_row!(
    EOT_ROW,
    [Eot],
    [Ttf: Beta, Otf: Beta, Woff: Beta, Woff2: Beta]
);
crate::matrix::matrix_row!(
    TTC_ROW,
    [Ttc],
    [Ttf: Beta, Otf: Beta, Woff: Beta, Woff2: Beta]
);
crate::matrix::matrix_row!(
    OTC_ROW,
    [Otc],
    [Ttf: Beta, Otf: Beta, Woff: Beta, Woff2: Beta]
);
