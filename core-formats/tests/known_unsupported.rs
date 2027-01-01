use iqleb_formats::{
    known_unsupported, InputFormat, UnsupportedInput, UnsupportedReason, COMPRESSION_EXTENSIONS,
    KNOWN_UNSUPPORTED,
};
use std::path::Path;

#[test]
fn no_known_unsupported_extension_is_a_registered_input() {
    for entry in KNOWN_UNSUPPORTED {
        for extension in entry.extensions {
            assert_eq!(
                InputFormat::from_extension(extension),
                None,
                "{extension} is registered"
            );
            assert!(
                !COMPRESSION_EXTENSIONS.contains(extension),
                "{extension} is a compression wrapper"
            );
        }
    }
}

#[test]
fn every_extension_is_lower_case_and_listed_once() {
    let mut seen = Vec::new();
    for entry in KNOWN_UNSUPPORTED {
        assert!(!entry.name.is_empty());
        assert!(!entry.extensions.is_empty(), "{}", entry.name);
        for extension in entry.extensions {
            assert_eq!(*extension, extension.to_ascii_lowercase());
            assert!(!seen.contains(extension), "{extension} is listed twice");
            seen.push(extension);
        }
    }
}

#[test]
fn every_reason_category_has_its_documented_id_and_is_used() {
    let ids = [
        (UnsupportedReason::Patent, "patent"),
        (UnsupportedReason::NoSpecification, "no-specification"),
        (
            UnsupportedReason::NoQualifyingEngine,
            "no-qualifying-engine",
        ),
        (UnsupportedReason::WouldEditContent, "would-edit-content"),
    ];
    for (reason, id) in ids {
        assert_eq!(reason.id(), id);
        assert!(
            KNOWN_UNSUPPORTED.iter().any(|entry| entry.reason == reason),
            "{id} is unused"
        );
    }
}

#[test]
fn lookup_ignores_case_and_names_the_format_and_reason() {
    let heic = known_unsupported("HEIC").expect("HEIC is known");
    assert_eq!(heic.name, "HEIC");
    assert_eq!(heic.reason, UnsupportedReason::Patent);
    assert_eq!(known_unsupported("heif"), Some(heic));
    assert_eq!(
        known_unsupported("arw").map(|entry| entry.reason),
        Some(UnsupportedReason::WouldEditContent)
    );
    assert_eq!(known_unsupported("csv"), None);
    assert_eq!(known_unsupported("nonsense"), None);
}

#[test]
fn the_table_names_exactly_these_formats_and_reasons() {
    let expected: &[(&[&str], &str, &str)] = &[
        (&["heic", "heif"], "HEIC", "patent"),
        (&["avif"], "AVIF", "patent"),
        (&["jxl"], "JPEG XL", "patent"),
        (&["jp2", "j2k", "jpf", "jpx"], "JPEG 2000", "patent"),
        (
            &["arw", "rw2", "raf", "orf"],
            "Camera RAW",
            "would-edit-content",
        ),
        (&["aac"], "AAC", "patent"),
        (&["opus"], "Opus", "patent"),
        (&["amr"], "AMR", "no-qualifying-engine"),
        (&["wma"], "WMA", "no-qualifying-engine"),
        (&["wmv"], "WMV", "no-qualifying-engine"),
        (&["asf"], "ASF", "no-qualifying-engine"),
        (&["avi"], "AVI", "no-qualifying-engine"),
        (&["flv"], "FLV", "no-qualifying-engine"),
        (&["ogv"], "OGV", "no-qualifying-engine"),
        (&["wv"], "WavPack", "no-qualifying-engine"),
        (&["ape"], "Monkey's Audio", "no-qualifying-engine"),
        (&["pages"], "Pages", "no-specification"),
        (&["numbers"], "Numbers", "no-specification"),
        (&["key"], "Keynote", "no-specification"),
        (&["ppt"], "PPT", "no-qualifying-engine"),
        (&["doc"], "DOC", "no-qualifying-engine"),
        (&["msg"], "Outlook MSG", "no-qualifying-engine"),
        (&["rar"], "RAR", "no-qualifying-engine"),
        (&["djvu", "djv"], "DjVu", "patent"),
        (&["xps", "oxps"], "XPS", "patent"),
        (&["mdb", "accdb"], "Access", "no-specification"),
        (&["sav", "zsav"], "SPSS", "no-qualifying-engine"),
        (&["mobi", "azw3", "prc"], "Kindle", "no-specification"),
        (&["sas7bdat"], "SAS", "no-specification"),
    ];
    let actual: Vec<(&[&str], &str, &str)> = KNOWN_UNSUPPORTED
        .iter()
        .map(|entry| (entry.extensions, entry.name, entry.reason.id()))
        .collect();
    assert_eq!(actual, expected);
}

#[test]
fn lookup_finds_one_format_of_each_reason_by_any_of_its_extensions() {
    let found =
        |extension: &str| known_unsupported(extension).map(|entry| (entry.name, entry.reason));
    assert_eq!(found("jpx"), Some(("JPEG 2000", UnsupportedReason::Patent)));
    assert_eq!(
        found("KEY"),
        Some(("Keynote", UnsupportedReason::NoSpecification))
    );
    assert_eq!(
        found("sas7bdat"),
        Some(("SAS", UnsupportedReason::NoSpecification))
    );
    assert_eq!(
        found("ppt"),
        Some(("PPT", UnsupportedReason::NoQualifyingEngine))
    );
    assert_eq!(
        found("wv"),
        Some(("WavPack", UnsupportedReason::NoQualifyingEngine))
    );
    assert_eq!(
        found("orf"),
        Some(("Camera RAW", UnsupportedReason::WouldEditContent))
    );
}

fn refusal(name: &str) -> String {
    match InputFormat::from_path(Path::new(name)).unwrap_err() {
        UnsupportedInput::Format(error) => error.to_string(),
        UnsupportedInput::Addon(error) => error.to_string(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_known_extension_is_refused_with_its_format_and_reason_and_without_the_list() {
    for entry in KNOWN_UNSUPPORTED {
        let why = match entry.reason {
            UnsupportedReason::Patent => "isn't confirmed free of patent claims",
            UnsupportedReason::NoSpecification => "has no published specification",
            UnsupportedReason::NoQualifyingEngine => "meets Iqleb's rules",
            UnsupportedReason::WouldEditContent => "which Iqleb never does",
        };
        for extension in entry.extensions {
            let name = format!("a.{}", extension.to_ascii_uppercase());
            let text = refusal(&name);
            let start = if iqleb_formats::addon_input(extension).is_some() {
                format!(
                    "'{name}' is a file in {} format. Iqleb does not convert {} itself,",
                    entry.name, entry.name
                )
            } else {
                format!("'{name}': Iqleb doesn't convert {}. ", entry.name)
            };
            assert!(text.starts_with(&start), "{text}");
            assert!(text.contains(why), "{text}");
            assert!(!text.contains(".csv"), "{text}");
        }
    }
}

#[test]
fn an_unknown_extension_keeps_the_list_of_extensions() {
    let text = refusal("a.xyz");
    assert!(
        text.starts_with("'a.xyz' has an unrecognized extension. Iqleb reads .csv, "),
        "{text}"
    );
}
