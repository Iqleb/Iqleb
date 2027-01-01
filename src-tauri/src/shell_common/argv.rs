use std::ffi::OsString;
use std::path::PathBuf;

use iqleb_core::OutputFormat;
use iqleb_shell_ext::identity::CONVERT_TO_FLAG;

pub(crate) fn parse_to(args: &[OsString]) -> Option<OutputFormat> {
    let n = args.len();
    if n >= 2 && args[n - 2].to_str() == Some(CONVERT_TO_FLAG) {
        let val = args[n - 1].to_str()?;
        OutputFormat::from_token(val).or_else(|| OutputFormat::from_extension(val))
    } else {
        None
    }
}

pub(crate) fn parse_inputs(args: &[OsString]) -> Vec<PathBuf> {
    let pair = if parse_to(args).is_some() { 2 } else { 0 };
    args[..args.len() - pair]
        .iter()
        .map(PathBuf::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }

    #[test]
    fn parse_to_missing_flag_is_none() {
        assert_eq!(parse_to(&args(&["input.csv"])), None);
    }

    #[test]
    fn parse_to_unknown_format_is_none() {
        assert_eq!(parse_to(&args(&["input.csv", "--to", "yaml"])), None);
    }

    #[test]
    fn parse_to_flag_as_final_argument_with_no_value_is_none() {
        assert_eq!(parse_to(&args(&["input.csv", "--to"])), None);
    }

    #[test]
    fn parse_to_recognizes_every_output_format() {
        assert_eq!(OutputFormat::ALL.len(), 76);
        for format in OutputFormat::ALL {
            let mut flags = vec![format.token()];
            if format != OutputFormat::DelimitedText && format != OutputFormat::PlainText {
                flags.push(format.extension());
            }
            for flag in flags {
                assert_eq!(
                    parse_to(&args(&["input.csv", "--to", flag])),
                    Some(format),
                    "--to {flag}"
                );
            }
        }
    }

    #[test]
    fn parse_to_requires_the_pair_to_be_trailing() {
        assert_eq!(parse_to(&args(&["--to", "csv", "input.csv"])), None);
        assert_eq!(
            parse_to(&args(&["input.csv", "--to", "csv"])),
            Some(OutputFormat::Csv)
        );
    }

    fn paths(values: &[&str]) -> Vec<PathBuf> {
        values.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn parse_inputs_single_file_before_to_flag() {
        assert_eq!(
            parse_inputs(&args(&["input.csv", "--to", "parquet"])),
            paths(&["input.csv"])
        );
    }

    #[test]
    fn parse_inputs_multiple_files_before_to_flag() {
        assert_eq!(
            parse_inputs(&args(&["a.csv", "b.csv", "c.csv", "--to", "parquet"])),
            paths(&["a.csv", "b.csv", "c.csv"])
        );
    }

    #[test]
    fn parse_inputs_keeps_a_mid_list_to_flag_and_its_neighbor_as_inputs() {
        assert_eq!(
            parse_inputs(&args(&["a.csv", "--to", "parquet", "b.csv", "c.csv"])),
            paths(&["a.csv", "--to", "parquet", "b.csv", "c.csv"])
        );
    }

    #[test]
    fn parse_inputs_no_to_flag_treats_every_token_as_a_file() {
        assert_eq!(
            parse_inputs(&args(&["a.csv", "b.csv"])),
            paths(&["a.csv", "b.csv"])
        );
    }

    #[test]
    fn parse_inputs_empty_args_is_empty() {
        assert_eq!(parse_inputs(&args(&[])), Vec::<PathBuf>::new());
    }

    #[test]
    fn parse_file_named_to_alongside_a_real_format_pair() {
        let argv = args(&["--to", "parquet", "x.csv", "--to", "json"]);
        assert_eq!(parse_to(&argv), Some(OutputFormat::Json));
        assert_eq!(parse_inputs(&argv), paths(&["--to", "parquet", "x.csv"]));
    }

    #[test]
    fn parse_only_selection_named_to() {
        let argv = args(&["--to", "--to", "parquet"]);
        assert_eq!(parse_to(&argv), Some(OutputFormat::Parquet));
        assert_eq!(parse_inputs(&argv), paths(&["--to"]));
    }

    #[test]
    fn parse_to_pair_with_no_inputs_yields_empty_input_list() {
        let argv = args(&["--to", "parquet"]);
        assert_eq!(parse_to(&argv), Some(OutputFormat::Parquet));
        assert_eq!(parse_inputs(&argv), Vec::<PathBuf>::new());
    }

    #[test]
    fn non_unicode_paths_parse_untouched_and_display_lossily() {
        use crate::shell_common::file_name_or_path;
        use std::path::Path;
        let odd = crate::test_support::non_unicode_name("bad", ".csv");
        assert!(odd.to_str().is_none(), "fixture must be non-Unicode");

        let argv = vec![
            odd.clone(),
            OsString::from("--to"),
            OsString::from("parquet"),
        ];
        assert_eq!(parse_inputs(&argv), vec![PathBuf::from(&odd)]);
        assert_eq!(parse_to(&argv), Some(OutputFormat::Parquet));
        assert_eq!(file_name_or_path(Path::new(&odd)), "bad\u{FFFD}.csv");
    }
}
