use std::path::Path;

use iqleb_formats::{
    Compression, InputFormat, OutputFormat, COMPOUND_INPUT_EXTENSIONS, COMPRESSION_EXTENSIONS,
    INPUT_EXTENSIONS,
};

#[test]
fn deferred_document_extensions_remain_unadvertised() {
    for extension in [
        "ppt", "doc", "pages", "msg", "emlx", "mbx", "ott", "fodt", "mobi", "azw3", "azw", "prc",
    ] {
        assert_eq!(InputFormat::from_extension(extension), None, ".{extension}");
        assert!(
            InputFormat::from_path(Path::new(&format!("sample.{extension}"))).is_err(),
            ".{extension} must use the normal unsupported-input path"
        );
        assert_eq!(
            OutputFormat::from_extension(extension),
            None,
            ".{extension}"
        );
        assert!(!INPUT_EXTENSIONS.contains(&extension), ".{extension}");
    }
}

#[test]
fn fb2_zip_is_one_two_part_extension_of_the_fb2_token() {
    assert_eq!(COMPOUND_INPUT_EXTENSIONS, &["fb2.zip"]);
    assert!(!INPUT_EXTENSIONS.contains(&"fb2.zip"));
    for extension in ["fb2.zip", "FB2.ZIP", "Fb2.Zip"] {
        assert_eq!(
            InputFormat::from_extension(extension),
            Some(InputFormat::Fb2),
            "{extension}"
        );
    }
    for name in [
        "book.fb2.zip",
        "BOOK.FB2.ZIP",
        "dir.v2/book.Fb2.zip",
        "a.b.fb2.zip",
    ] {
        assert_eq!(
            InputFormat::from_path(Path::new(name)),
            Ok(InputFormat::Fb2),
            "{name}"
        );
    }
}

#[test]
fn bare_zip_still_resolves_to_the_archive_input_and_is_never_a_compression() {
    for name in [
        "book.zip",
        "fb2.zip",
        "book.fb2x.zip",
        "book.zip.fb2.zip.zip",
        "book.fb2.zip.zip",
    ] {
        assert_eq!(
            InputFormat::from_path(Path::new(name)),
            Ok(InputFormat::Zip),
            "{name}"
        );
    }
    assert_eq!(InputFormat::from_extension("zip"), Some(InputFormat::Zip));
    assert!(!COMPRESSION_EXTENSIONS.contains(&"zip"));
    assert_eq!(
        Compression::from_path(Path::new("book.fb2.zip")),
        Compression::None
    );
}

#[test]
fn only_the_two_part_name_is_fictionbook() {
    for name in ["book.fb2.zip.gz", "book.fb2.gz", "book.fb2.zipx"] {
        assert!(InputFormat::from_path(Path::new(name)).is_err(), "{name}");
    }
    assert_eq!(InputFormat::from_extension("fb2.gz"), None);
    assert_eq!(OutputFormat::from_extension("fb2.zip"), None);
    assert_eq!(OutputFormat::from_token("fb2.zip"), None);
}

#[test]
fn rtfd_and_text_clipping_names_resolve() {
    for (extensions, tokens, input, is_bundle) in [
        (
            &["rtfd", "RTFD"][..],
            &["rtfd", "RTFD"][..],
            InputFormat::Rtfd,
            true,
        ),
        (
            &["textclipping", "textClipping"][..],
            &["text-clipping", "textclipping", "textClipping"][..],
            InputFormat::TextClipping,
            false,
        ),
    ] {
        for extension in extensions {
            assert_eq!(InputFormat::from_extension(extension), Some(input));
            assert_eq!(
                InputFormat::from_path(Path::new(&format!("note.{extension}"))),
                Ok(input)
            );
        }
        for token in tokens {
            assert_eq!(InputFormat::from_token(token), Some(input));
        }
        assert_eq!(input.is_bundle_directory(), is_bundle);
    }
    for name in ["note.rtfd.gz", "clip.textClipping.zst"] {
        assert!(InputFormat::from_path(Path::new(name)).is_err(), "{name}");
    }
}
