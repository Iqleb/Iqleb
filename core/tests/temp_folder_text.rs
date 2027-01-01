use std::path::Path;

pub(crate) fn reported(folder: &Path) -> String {
    let shown = folder.display().to_string();
    if cfg!(windows) {
        format!("{shown}\\")
    } else {
        shown
    }
}
