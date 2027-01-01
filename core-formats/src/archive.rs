use crate::OutputFormat;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevelRange {
    pub min: u32,
    pub max: u32,
    pub default: u32,
}

pub fn archive_level_range(target: OutputFormat) -> Option<LevelRange> {
    let (min, max, default) = match target {
        OutputFormat::Zip
        | OutputFormat::TarGz
        | OutputFormat::Gz
        | OutputFormat::TarXz
        | OutputFormat::Xz => (0, 9, 6),
        OutputFormat::SevenZ => (0, 9, 5),
        OutputFormat::TarZst | OutputFormat::Zst => (1, 19, 3),
        OutputFormat::TarBz2 | OutputFormat::Bz2 => (1, 9, 9),
        _ => return None,
    };
    Some(LevelRange { min, max, default })
}

crate::matrix::matrix_row!(
    ZIP_ROW,
    [Zip],
    [Zip: Stable, Tar: Stable, TarGz: Stable, TarZst: Stable, TarXz: Stable, TarBz2: Stable, Gz: Stable, Zst: Stable, Xz: Stable, Bz2: Stable, Lz4: Stable, SevenZ: Stable]
);
crate::matrix::matrix_row!(
    TAR_ROW,
    [Tar],
    [Zip: Stable, TarGz: Stable, TarZst: Stable, TarXz: Stable, TarBz2: Stable, Gz: Stable, Zst: Stable, Xz: Stable, Bz2: Stable, Lz4: Stable, SevenZ: Stable]
);
crate::matrix::matrix_row!(
    TAR_GZ_ROW,
    [TarGz],
    [Zip: Stable, Tar: Stable, TarGz: Stable, TarZst: Stable, TarXz: Stable, TarBz2: Stable, SevenZ: Stable]
);
crate::matrix::matrix_row!(
    TAR_ZST_ROW,
    [TarZst],
    [Zip: Stable, Tar: Stable, TarGz: Stable, TarZst: Stable, TarXz: Stable, TarBz2: Stable, SevenZ: Stable]
);
crate::matrix::matrix_row!(
    TAR_XZ_ROW,
    [TarXz],
    [Zip: Stable, Tar: Stable, TarGz: Stable, TarZst: Stable, TarXz: Stable, TarBz2: Stable, SevenZ: Stable]
);
crate::matrix::matrix_row!(
    TAR_BZ2_ROW,
    [TarBz2],
    [Zip: Stable, Tar: Stable, TarGz: Stable, TarZst: Stable, TarXz: Stable, TarBz2: Stable, SevenZ: Stable]
);
crate::matrix::matrix_row!(GZIP_ROW, [Gzip], [Zip: Stable, Tar: Stable, SevenZ: Stable]);
crate::matrix::matrix_row!(ZSTD_ROW, [Zstd], [Zip: Stable, Tar: Stable, SevenZ: Stable]);
crate::matrix::matrix_row!(XZ_ROW, [Xz], [Zip: Stable, Tar: Stable, SevenZ: Stable]);
crate::matrix::matrix_row!(BZIP2_ROW, [Bzip2], [Zip: Stable, Tar: Stable, SevenZ: Stable]);
crate::matrix::matrix_row!(LZ4_ROW, [Lz4], [Zip: Stable, Tar: Stable, SevenZ: Stable]);
crate::matrix::matrix_row!(
    CAB_ROW,
    [Cab],
    [Zip: Beta, Tar: Beta, TarGz: Beta, SevenZ: Beta]
);
crate::matrix::matrix_row!(
    ISO_ROW,
    [Iso],
    [Zip: Beta, Tar: Beta, TarGz: Beta, SevenZ: Beta]
);
crate::matrix::matrix_row!(
    SEVEN_Z_ROW,
    [SevenZ],
    [Zip: Stable, Tar: Stable, TarGz: Stable, TarZst: Stable, TarXz: Stable, TarBz2: Stable, Gz: Stable, Zst: Stable, Xz: Stable, Bz2: Stable, Lz4: Stable, SevenZ: Stable]
);

crate::matrix::matrix_row!(CBZ_ROW, [Cbz], [Pdf: Stable]);
crate::matrix::matrix_row!(CB7_ROW, [Cb7], [Pdf: Stable]);
