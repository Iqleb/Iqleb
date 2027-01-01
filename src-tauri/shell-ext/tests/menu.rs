use std::ffi::OsString;
use std::path::PathBuf;

use iqleb_formats::{
    allowed_outputs, menu_label_for, routes, InputFormat, Maturity, OutputFormat, BETA_MENU_SUFFIX,
    INPUT_EXTENSIONS,
};
use iqleb_shell_ext::menu::{convert_args, every_input_allows, has_common_target, spawn_groups};

fn every_input_format() -> Vec<InputFormat> {
    let mut formats = Vec::new();
    for extension in INPUT_EXTENSIONS {
        let input = InputFormat::from_extension(extension).unwrap();
        if !formats.contains(&input) {
            formats.push(input);
        }
    }
    formats
}

fn routed(input: InputFormat, to: OutputFormat) -> bool {
    let txt_as_document = input == InputFormat::Txt
        && [OutputFormat::Markdown, OutputFormat::Docx].contains(&to)
        && allowed_outputs(InputFormat::PlainText).contains(&to);
    to.offered_in_menus()
        && (txt_as_document || routes(input).iter().any(|route| route.output == to))
}

#[test]
fn every_registry_route_is_offered_and_nothing_else() {
    for input in every_input_format() {
        for to in OutputFormat::ALL {
            assert_eq!(
                every_input_allows(&[input], to),
                routed(input, to),
                "{input:?} {to:?}"
            );
        }
        assert_eq!(
            has_common_target(&[input]),
            !routes(input).is_empty(),
            "{input:?}"
        );
        assert_eq!(
            allowed_outputs(input),
            routes(input)
                .iter()
                .map(|route| route.output)
                .collect::<Vec<_>>(),
            "{input:?}"
        );
    }
}

#[test]
fn a_selection_offers_exactly_the_targets_every_input_routes_to() {
    let formats = every_input_format();
    for &a in &formats {
        for &b in &formats {
            let offered = OutputFormat::ALL
                .iter()
                .filter(|&&to| routed(a, to) && routed(b, to))
                .count();
            assert_eq!(has_common_target(&[a, b]), offered > 0, "{a:?} + {b:?}");
            for to in OutputFormat::ALL {
                assert_eq!(
                    every_input_allows(&[a, b], to),
                    routed(a, to) && routed(b, to),
                    "{a:?} + {b:?} {to:?}"
                );
            }
        }
    }
}

#[test]
fn the_beta_suffix_follows_the_route_maturity() {
    for input in every_input_format() {
        for route in routes(input) {
            let label = menu_label_for(&[input], route.output);
            assert_eq!(
                label.ends_with(BETA_MENU_SUFFIX),
                route.maturity == Maturity::Beta,
                "{input:?} {:?}",
                route.output
            );
        }
    }
}

#[test]
fn an_empty_selection_is_vacuously_served() {
    assert!(has_common_target(&[]));
    assert!(every_input_allows(&[], OutputFormat::Parquet));
}

#[test]
fn convert_args_batch_every_path_before_the_target_flag() {
    let paths = vec![PathBuf::from("a.csv"), PathBuf::from("b.csv")];
    for to in OutputFormat::ALL {
        let mut expected = vec![OsString::from("convert-silent")];
        expected.extend(paths.iter().map(|path| path.clone().into_os_string()));
        expected.extend([OsString::from("--to"), OsString::from(to.token())]);
        assert_eq!(convert_args(&paths, to), expected, "{to:?}");
        assert_eq!(OutputFormat::from_token(to.token()), Some(to));
    }
}

#[test]
fn a_failed_group_does_not_stop_the_groups_after_it() {
    let groups: Vec<Vec<OsString>> = ["a", "b", "c"]
        .iter()
        .map(|name| vec![OsString::from(name)])
        .collect();
    let mut started = Vec::new();
    let failure = spawn_groups(&groups, |group| {
        started.push(group[0].clone());
        if group[0] == "a" {
            Err(std::io::Error::other("no"))
        } else {
            Ok(())
        }
    });
    assert_eq!(started, ["a", "b", "c"]);
    assert_eq!(failure.unwrap().to_string(), "no");
}
