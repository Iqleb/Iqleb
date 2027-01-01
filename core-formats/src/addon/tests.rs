use std::path::Path;

use crate::{addon_format, InputFormat, MissingAddon, UnsupportedInput};

const COMMAND_LINE: &str = "iqleb addons";
const NONE_ON_MACOS: &str = "Add-ons are not available on macOS.";
const PREVIEW: &str =
    "Open the photo in Preview, choose File > Export, pick JPEG, then convert that file.";

fn read(path: &str) -> MissingAddon {
    match InputFormat::from_path(Path::new(path)) {
        Err(UnsupportedInput::Addon(missing)) => missing,
        other => panic!("{path}: {other:?}"),
    }
}

fn written(path: &str, token: &str) -> MissingAddon {
    MissingAddon {
        path: path.into(),
        format: addon_format(token).unwrap(),
    }
}

#[test]
fn on_macos_the_message_offers_no_add_on_and_no_command_line() {
    for missing in [read("a.heic"), read("c.aac"), written("a.wav", "aac")] {
        let message = missing.sentence(true);
        assert!(message.contains(NONE_ON_MACOS), "{message}");
        assert!(
            !message.contains(COMMAND_LINE) && !message.contains("Linux"),
            "{message}"
        );
    }
}

#[test]
fn on_macos_only_a_heic_photo_is_sent_to_preview() {
    assert!(read("a.heic").sentence(true).ends_with(PREVIEW));
    for missing in [read("c.aac"), written("a.wav", "aac")] {
        assert!(missing.sentence(true).ends_with(NONE_ON_MACOS));
    }
}

#[test]
fn elsewhere_the_message_names_the_command_line() {
    for missing in [read("a.heic"), written("a.wav", "aac")] {
        assert!(missing.sentence(false).contains(COMMAND_LINE));
    }
}
