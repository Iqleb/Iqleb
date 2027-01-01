use clap::{CommandFactory, Parser, ValueEnum};
use iqleb_cli::{Cli, Command};
use serde_json::Value;
use std::path::{Path, PathBuf};

fn fixture_file() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/testing/commandLines.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("read commandLines.json"))
        .expect("parse commandLines.json")
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

fn path(value: Option<PathBuf>) -> Option<String> {
    value.map(|path| path.to_string_lossy().into_owned())
}

#[test]
fn the_desktop_long_options_are_exactly_those_of_iqleb_convert() {
    let fixtures = fixture_file();
    let listed: Vec<String> = fixtures["convertOptions"]
        .as_array()
        .expect("convertOptions")
        .iter()
        .filter_map(text)
        .collect();
    let mut actual: Vec<String> = Cli::command()
        .find_subcommand("convert")
        .expect("convert")
        .get_arguments()
        .flat_map(|arg| arg.get_long_and_visible_aliases().unwrap_or_default())
        .filter(|long| !["help", "version"].contains(long))
        .map(|long| format!("--{long}"))
        .collect();
    actual.sort();
    assert_eq!(listed, actual);
}

#[test]
fn every_desktop_command_line_parses_as_the_conversion_it_names() {
    let fixtures = fixture_file();
    for fixture in fixtures["fixtures"].as_array().expect("fixtures") {
        let name = fixture["name"].as_str().unwrap_or_default();
        let args: Vec<String> = fixture["args"]
            .as_array()
            .expect("args")
            .iter()
            .filter_map(text)
            .collect();
        let expect = &fixture["expect"];
        let cli = Cli::try_parse_from(&args).unwrap_or_else(|error| panic!("{name}: {error}"));
        let Command::Convert {
            to,
            output,
            output_dir,
            source_root,
            sheet,
            verify,
            overwrite,
            split_sheets,
            split_rows,
            split_by,
            combine,
            no_header,
            all_strings,
            no_repeat_header,
            output_no_header,
            lossless,
            keep_partial,
            fail_on_loss,
            strip_metadata,
            ..
        } = cli.command
        else {
            panic!("{name}: not a conversion");
        };
        let target = to
            .and_then(|to| to.built_in()?.to_possible_value())
            .map(|value| value.get_name().to_owned());
        assert_eq!(target, text(&expect["to"]), "{name}: target");
        assert_eq!(path(output), text(&expect["output"]), "{name}: output");
        assert_eq!(
            path(output_dir),
            text(&expect["outputDir"]),
            "{name}: output folder"
        );
        assert_eq!(
            path(source_root),
            text(&expect["sourceRoot"]),
            "{name}: source root"
        );
        assert_eq!(sheet, text(&expect["sheet"]), "{name}: sheet");
        assert_eq!(
            verify.map(|level| format!("{level:?}").to_lowercase()),
            text(&expect["verify"]),
            "{name}: verify"
        );
        assert_eq!(
            split_rows.map(|rows| u64::from(rows.get())),
            expect["splitRows"].as_u64(),
            "{name}: split rows"
        );
        assert_eq!(split_by, text(&expect["splitBy"]), "{name}: split column");
        let switches: Vec<String> = expect["switches"]
            .as_array()
            .expect("switches")
            .iter()
            .filter_map(text)
            .collect();
        for (flag, on) in [
            ("overwrite", overwrite),
            ("split-sheets", split_sheets),
            ("combine", combine),
            ("no-header", no_header),
            ("all-strings", all_strings),
            ("no-repeat-header", no_repeat_header),
            ("output-no-header", output_no_header),
            ("lossless", lossless),
            ("keep-partial", keep_partial),
            ("fail-on-loss", fail_on_loss),
            ("strip-metadata", strip_metadata),
        ] {
            assert_eq!(
                on,
                switches.iter().any(|switch| switch == flag),
                "{name}: --{flag}"
            );
        }
    }
}
