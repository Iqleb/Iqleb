use crate::*;
use std::path::{Path, PathBuf};

#[test]
fn is_input_only_matches_the_output_registry() {
    for ext in INPUT_EXTENSIONS {
        let format = InputFormat::from_extension(ext).unwrap();
        let producible = OutputFormat::ALL
            .iter()
            .any(|o| InputFormat::from_extension(o.extension()) == Some(format));
        assert_eq!(format.is_input_only(), !producible, ".{ext}");
    }
}

#[test]
fn from_extension_rejects_unknown_extensions() {
    for ext in ["yaml", "csv2", "", "ppt", "xlt", "xla", "xltb", "xlsx.bak"] {
        assert_eq!(InputFormat::from_extension(ext), None, ".{ext}");
        assert_eq!(OutputFormat::from_extension(ext), None, ".{ext}");
    }
}

#[test]
fn from_path_reports_the_path_it_cannot_resolve() {
    let err = InputFormat::from_path(&PathBuf::from("notes.ppt")).unwrap_err();
    assert_eq!(err.path(), "notes.ppt");
    assert!(InputFormat::from_path(&PathBuf::from("README")).is_err());
}

#[test]
fn a_directory_says_it_is_a_directory_not_an_unrecognized_extension() {
    let folder = env!("CARGO_MANIFEST_DIR");
    let message = InputFormat::from_path(Path::new(folder))
        .unwrap_err()
        .to_string();
    assert_eq!(
        message,
        format!("'{folder}' is a directory; pass the files inside it, not the folder.")
    );
}

#[test]
fn output_tokens_accept_mixed_case_aliases_without_widening_extensions() {
    for output in OutputFormat::ALL {
        let token = output.token().to_ascii_uppercase();
        assert_eq!(OutputFormat::from_token(&token), Some(output), "{token}");
    }
    for (alias, output) in [
        ("FeAtHeR", OutputFormat::Arrow),
        ("TaR.Gz", OutputFormat::TarGz),
    ] {
        assert_eq!(OutputFormat::from_token(alias), Some(output));
        assert_eq!(OutputFormat::from_extension(alias), Some(output));
    }
    for token in ["DeLiMiTeD-TeXt", "PLAIN-TEXT", "MicroDVD", "GZ"] {
        assert!(OutputFormat::from_token(token).is_some());
        assert_eq!(OutputFormat::from_extension(token), None);
    }
}
