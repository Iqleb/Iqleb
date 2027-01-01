use std::collections::HashSet;
use std::path::Path;

use iqleb_formats::{
    addon_format, addon_input, addon_route, known_unsupported, route_maturity, AddonRoute,
    AddonValidator, Family, InputFormat, OutputFormat, UnsupportedInput, UnsupportedReason,
    ADDON_FORMATS, ADDON_ROUTES,
};

fn output_extension(route: &AddonRoute) -> &'static str {
    match addon_format(route.output) {
        Some(format) => format.output_extension.expect("the format is an output"),
        None => OutputFormat::from_token(route.output)
            .expect("the output is known")
            .extension(),
    }
}

fn checks_its_output(route: &AddonRoute) -> bool {
    match route.validator {
        AddonValidator::Reader(reader) => {
            reader.family() == route.family
                && InputFormat::from_extension(output_extension(route)) == Some(reader)
        }
        AddonValidator::AacInMp4 => route.output == "aac",
    }
}

#[test]
fn every_route_names_a_validator_that_reads_its_output() {
    for route in ADDON_ROUTES {
        assert!(checks_its_output(route), "{route:?}");
    }
    let mut wrong = *addon_route("heic", "png").unwrap();
    wrong.validator = AddonValidator::Reader(InputFormat::Wav);
    assert!(!checks_its_output(&wrong));
    wrong.validator = AddonValidator::AacInMp4;
    assert!(!checks_its_output(&wrong));
}

#[test]
fn no_route_replaces_one_iqleb_converts_itself() {
    let mut seen = HashSet::new();
    for route in ADDON_ROUTES {
        assert!(seen.insert((route.input, route.output)), "{route:?} twice");
        let native = InputFormat::from_token(route.input)
            .zip(OutputFormat::from_token(route.output))
            .and_then(|(input, output)| route_maturity(input, output));
        assert_eq!(native, None, "{route:?}");
        assert!(
            addon_format(route.input).is_some() || addon_format(route.output).is_some(),
            "{route:?} needs no add-on format"
        );
    }
}

#[test]
fn every_route_uses_known_formats_of_its_family_and_known_options() {
    for route in ADDON_ROUTES {
        assert!(matches!(route.family, Family::Image | Family::Audio));
        let input = InputFormat::from_token(route.input).map_or_else(
            || {
                let format = addon_format(route.input).expect("known");
                assert!(!format.input_extensions.is_empty(), "{route:?}");
                format.family
            },
            InputFormat::family,
        );
        assert_eq!(input, route.family, "{route:?}");
        let lossy = matches!(route.output, "jpg" | "webp");
        assert_eq!(route.options, if lossy { &["quality"][..] } else { &[] });
    }
}

#[test]
fn the_routes_are_exactly_these() {
    let listed: Vec<String> = ADDON_ROUTES
        .iter()
        .map(|route| format!("{}>{}", route.input, route.output))
        .collect();
    assert_eq!(
        listed.join(" "),
        "heic>png heic>jpg heic>bmp heic>tiff heic>webp aac>wav aac>aiff aac>flac aac>mp3 \
         wav>aac aiff>aac flac>aac m4a>aac mp3>aac ogg>aac wav>mp3 aiff>mp3 flac>mp3 m4a>mp3 ogg>mp3"
    );
}

#[test]
fn an_input_only_an_addon_reads_is_refused_by_name() {
    for (path, name) in [("a.heic", "HEIC"), ("b.HEIF", "HEIC"), ("c.aac", "AAC")] {
        let error = InputFormat::from_path(Path::new(path)).unwrap_err();
        let UnsupportedInput::Addon(missing) = &error else {
            panic!("{path}: {error:?}");
        };
        assert_eq!(missing.format.name, name);
        assert_eq!(error.path(), path);
        let remedy = match (cfg!(target_os = "macos"), name) {
            (false, _) => "An add-on that you install yourself can convert it on Linux (see 'iqleb addons' on the command line).",
            (true, "HEIC") => "Add-ons are not available on macOS. Open the photo in Preview, choose File > Export, pick JPEG, then convert that file.",
            (true, _) => "Add-ons are not available on macOS.",
        };
        assert_eq!(
            error.to_string(),
            format!(
                "'{path}' is a file in {name} format. Iqleb does not convert {name} itself, because {name} isn't confirmed free of patent claims. {remedy}"
            )
        );
    }
    let folder = std::env::temp_dir().join(format!("iqleb-{}.heic", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let error = InputFormat::from_path(&folder).unwrap_err().to_string();
    std::fs::remove_dir(&folder).unwrap();
    assert!(error.contains("is a directory"), "{error}");
    for path in ["a.avif", "a.opus", "a.csv", "a", "heic"] {
        assert!(
            !matches!(
                InputFormat::from_path(Path::new(path)),
                Err(UnsupportedInput::Addon(_))
            ),
            "{path}"
        );
    }
}

#[test]
fn addon_formats_take_no_extension_from_a_registered_input() {
    for format in ADDON_FORMATS {
        assert_eq!(addon_format(format.token), Some(format));
        for extension in format.input_extensions {
            assert_eq!(InputFormat::from_extension(extension), None);
            assert_eq!(addon_input(extension), Some(format));
            let known = known_unsupported(extension).unwrap();
            assert_eq!(known.name, format.name);
            assert_eq!(known.reason, UnsupportedReason::Patent);
        }
    }
}
