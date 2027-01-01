use crate::{InputFormat, UnsupportedInput};
use std::path::Path;

fn message(name: &str) -> String {
    match InputFormat::from_path(Path::new(name)).unwrap_err() {
        UnsupportedInput::Format(error) => error.to_string(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_unregistered_raw_extension_is_named_as_a_camera_raw_container() {
    for name in ["a.ARW", "a.rw2", "a.raf", "a.orf", "a.crw"] {
        let text = message(name);
        assert!(
            text.contains("is a camera RAW container whose preview Iqleb does not read; export a JPEG or TIFF from your RAW tool."),
            "{name}: {text}"
        );
    }
}

#[test]
fn other_unknown_extensions_get_no_raw_sentence() {
    assert!(!message("a.xyz").contains("camera RAW"));
}

#[test]
fn no_unregistered_extension_is_also_registered() {
    for extension in crate::input_files::UNREGISTERED_RAW_EXTENSIONS {
        assert!(
            InputFormat::from_extension(extension).is_none(),
            "{extension}"
        );
    }
}
