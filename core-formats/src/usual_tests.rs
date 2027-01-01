use crate::*;

fn usual(input: InputFormat) -> Option<(OutputFormat, Maturity)> {
    usual_target(input).map(|route| (route.output, route.maturity))
}

#[test]
fn the_usual_target_is_an_offered_route_with_its_declared_maturity() {
    for input in InputFormat::ALL {
        if let Some(route) = usual_target(input) {
            assert_eq!(
                route_maturity(input, route.output),
                Some(route.maturity),
                "{input:?}"
            );
        }
    }
}

#[test]
fn a_format_with_no_picked_target_proposes_the_first_stable_route_that_leaves_it() {
    for input in InputFormat::ALL {
        let first_stable = routes(input).iter().find(|route| {
            route.maturity == Maturity::Stable
                && InputFormat::from_extension(route.output.extension()) != Some(input)
        });
        if let Some(expected) = first_stable.filter(|_| {
            input.family() != Family::Tabular && PICKED.iter().all(|(picked, ..)| *picked != input)
        }) {
            assert_eq!(usual_target(input), Some(*expected), "{input:?}");
        }
    }
}

#[test]
fn a_workbook_proposes_csv_and_other_tabular_data_with_a_stable_excel_route_proposes_excel() {
    let excel = |input| route_maturity(input, OutputFormat::Xlsx) == Some(Maturity::Stable);
    for input in InputFormat::ALL {
        if input.is_workbook() {
            let expected = Some((OutputFormat::Csv, Maturity::Stable));
            assert_eq!(usual(input), expected, "{input:?}");
        } else if input.family() == Family::Tabular && excel(input) {
            let expected = Some((OutputFormat::Xlsx, Maturity::Stable));
            assert_eq!(usual(input), expected, "{input:?}");
        }
    }
}

const PICKED: [(InputFormat, OutputFormat, Maturity); 4] = [
    (InputFormat::Srt, OutputFormat::Vtt, Maturity::Stable),
    (InputFormat::Vtt, OutputFormat::Srt, Maturity::Stable),
    (InputFormat::Mp4, OutputFormat::Mkv, Maturity::Beta),
    (InputFormat::Mov, OutputFormat::Mkv, Maturity::Beta),
];

#[test]
fn captions_keep_their_times_and_phone_videos_stay_videos() {
    for (input, output, maturity) in PICKED {
        assert_eq!(usual(input), Some((output, maturity)), "{input:?}");
    }
}

#[test]
fn a_beta_usual_target_means_no_stable_route_leaves_the_format() {
    for input in InputFormat::ALL {
        if usual_target(input).is_some_and(|route| route.maturity.is_beta()) {
            assert!(
                routes(input).iter().all(|route| route.maturity.is_beta()
                    || InputFormat::from_extension(route.output.extension()) == Some(input)),
                "{input:?}"
            );
        }
    }
}

#[test]
fn the_usual_target_never_writes_the_format_it_reads() {
    for input in InputFormat::ALL {
        if let Some(route) = usual_target(input) {
            assert_ne!(
                InputFormat::from_extension(route.output.extension()),
                Some(input),
                "{input:?}"
            );
        }
    }
}

#[test]
fn known_rows_name_their_usual_target() {
    for (input, output, maturity) in [
        (InputFormat::Xlsx, OutputFormat::Csv, Maturity::Stable),
        (InputFormat::Parquet, OutputFormat::Xlsx, Maturity::Stable),
        (InputFormat::Sqlite, OutputFormat::Xlsx, Maturity::Stable),
        (InputFormat::Stata, OutputFormat::Xlsx, Maturity::Stable),
        (InputFormat::Jsonl, OutputFormat::Xlsx, Maturity::Stable),
        (InputFormat::Csv, OutputFormat::Xlsx, Maturity::Stable),
        (InputFormat::Xpt, OutputFormat::Parquet, Maturity::Beta),
        (InputFormat::Markdown, OutputFormat::Docx, Maturity::Stable),
        (InputFormat::Pdf, OutputFormat::Docx, Maturity::Stable),
        (InputFormat::Png, OutputFormat::Jpeg, Maturity::Stable),
        (InputFormat::Wav, OutputFormat::Aiff, Maturity::Stable),
        (InputFormat::Pptx, OutputFormat::Png, Maturity::Beta),
        (InputFormat::Flac, OutputFormat::Wav, Maturity::Beta),
    ] {
        assert_eq!(usual(input), Some((output, maturity)), "{input:?}");
    }
}

#[test]
fn beta_fallback_keeps_the_first_eligible_route_in_registry_order() {
    for input in InputFormat::ALL {
        if PICKED.iter().any(|(picked, ..)| input == *picked) {
            continue;
        }
        let mut eligible = routes(input)
            .iter()
            .filter(|route| InputFormat::from_extension(route.output.extension()) != Some(input));
        if eligible.clone().all(|route| route.maturity.is_beta()) {
            assert_eq!(usual_target(input), eligible.next().copied(), "{input:?}");
        }
    }
}
