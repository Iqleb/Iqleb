use crate::*;

#[test]
fn the_unrecognized_extension_message_lists_every_input_extension_and_compressed_suffix() {
    let message = UnsupportedInputFormat {
        path: "data.nope".into(),
    }
    .to_string();
    let listed = INPUT_EXTENSIONS
        .iter()
        .map(|extension| format!(".{extension}"))
        .collect::<Vec<_>>();
    let (last, rest) = listed.split_last().unwrap();
    assert!(
        message.contains(&format!(
            "Iqleb reads {} and {last} files.",
            rest.join(", ")
        )),
        "{message}"
    );
    for ext in COMPRESSION_EXTENSIONS {
        assert!(
            message.contains(&format!(".{ext}")),
            "error message doesn't mention compressed suffix .{ext}: {message}"
        );
    }
}
