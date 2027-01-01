use std::path::{Path, PathBuf};

use icu_normalizer::DecomposingNormalizerBorrowed;

pub fn output_identity(path: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        decomposed(path)
    } else {
        path.to_path_buf()
    }
}

pub(super) fn decomposed(path: &Path) -> PathBuf {
    path.to_str().map_or_else(
        || path.to_path_buf(),
        |text| {
            DecomposingNormalizerBorrowed::new_nfd()
                .normalize(text)
                .into_owned()
                .into()
        },
    )
}
