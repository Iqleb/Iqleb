use std::path::Path;

pub(crate) fn reported(folder: &Path) -> String {
    let shown = folder.display().to_string();
    if cfg!(windows) {
        format!("{shown}\\")
    } else {
        shown
    }
}

pub(crate) fn cause(folder: &Path) -> String {
    std::fs::File::create(folder.join("probe"))
        .unwrap_err()
        .to_string()
}
