use super::*;

fn run_args(args: ConvertArgs) -> Result<(), String> {
    run(ConvertArgs {
        inputs: if args.inputs.is_empty() {
            vec![PathBuf::from("a.csv")]
        } else {
            args.inputs
        },
        ..args
    })
}

#[test]
fn dash_mixed_with_other_inputs_is_rejected() {
    let error = run_args(ConvertArgs {
        inputs: vec!["-".into(), "a.csv".into()],
        ..Default::default()
    })
    .expect_err("stdin must be the sole input");
    assert!(error.contains("stdin ('-') must be the only input"));
}

#[test]
fn stdin_without_from_is_rejected() {
    let error = run_args(ConvertArgs {
        inputs: vec!["-".into()],
        ..Default::default()
    })
    .expect_err("stdin has no extension to sniff a format from");
    assert!(error.contains("needs --from to name the input format"));
}

#[test]
fn from_without_stdin_is_rejected() {
    let error = run_args(ConvertArgs {
        from: Some("csv".into()),
        ..Default::default()
    })
    .expect_err("--from only means something for stdin");
    assert!(error.contains("--from only applies when reading from stdin"));
}

#[test]
fn sheet_all_cannot_combine_with_stdin_or_stdout() {
    let error = run_args(ConvertArgs {
        inputs: vec!["book.xlsx".into()],
        sheet: Some("all".into()),
        output: Some("-".into()),
        ..Default::default()
    })
    .expect_err("'-o -' streams to stdout, which --sheet all can't fan out into");
    assert!(error.contains("can't be combined with stdin/stdout piping"));
}

#[test]
fn json_cannot_combine_with_stdin_or_stdout() {
    let error = run_args(ConvertArgs {
        json: true,
        output: Some("-".into()),
        ..Default::default()
    })
    .expect_err("machine-readable JSON and a raw stdout stream don't mix");
    assert!(error.contains("--json can't be combined with stdin/stdout piping"));
}

#[test]
fn output_dir_cannot_combine_with_stdin_or_stdout() {
    let error = run_args(ConvertArgs {
        output_dir: Some("out".into()),
        output: Some("-".into()),
        ..Default::default()
    })
    .expect_err("a stdout stream has no directory to place a file in");
    assert!(error.contains("--output-dir can't be combined with stdin/stdout piping"));
}

#[test]
fn overwrite_or_skip_existing_cannot_combine_with_stdout() {
    let overwrite = run_args(ConvertArgs {
        overwrite: true,
        output: Some("-".into()),
        ..Default::default()
    })
    .expect_err("a stdout stream has no existing file to check");
    assert!(overwrite.contains("can't be combined with writing to stdout"));

    let skip_existing = run_args(ConvertArgs {
        skip_existing: true,
        output: Some("-".into()),
        ..Default::default()
    })
    .expect_err("a stdout stream has no existing file to check");
    assert!(skip_existing.contains("can't be combined with writing to stdout"));
}

#[test]
fn sheet_all_rejects_explicit_output_flag() {
    let error = run_args(ConvertArgs {
        sheet: Some("all".into()),
        output: Some("out.parquet".into()),
        ..Default::default()
    })
    .expect_err("--sheet all writes one file per sheet, not to a single -o");
    assert!(error.contains("'all' writes one file per frame, page, sheet or table"));
    assert!(!error.starts_with("'all' for --sheet"));

    let cases = [
        (
            "anim.gif",
            "'all' for --page writes one file per frame/page,",
        ),
        ("book.xlsx", "'all' for --sheet writes one file per sheet,"),
        ("app.sqlite", "'all' for --table writes one file per table,"),
    ];
    for (input, expected) in cases {
        let error = run_args(ConvertArgs {
            inputs: vec![input.into()],
            sheet: Some("all".into()),
            output: Some("out.parquet".into()),
            ..Default::default()
        })
        .expect_err("'all' cannot target a single -o");
        assert!(error.contains(expected), "{input}: {error}");
    }

    let mixed = run_args(ConvertArgs {
        inputs: vec!["anim.gif".into(), "book.xlsx".into()],
        sheet: Some("all".into()),
        output: Some("out.parquet".into()),
        ..Default::default()
    })
    .expect_err("mixed families cannot target a single -o");
    assert!(mixed.starts_with("'all' writes one file per frame, page, sheet or table"));
}

#[test]
fn output_flag_needs_a_single_input() {
    let error = run_args(ConvertArgs {
        inputs: vec!["a.csv".into(), "b.csv".into()],
        output: Some("out.parquet".into()),
        ..Default::default()
    })
    .expect_err("-o names one file; several inputs need several outputs");
    assert!(error.contains("-o/--output needs a single input"));
}

#[test]
fn a_verify_mismatch_is_not_a_loss_refusal() {
    let mismatch = iqleb_core::IqlebError::VerifyMismatch {
        output: "out.parquet".into(),
        expected_rows: 2,
        actual_rows: 1,
        expected_columns: 1,
        actual_columns: 1,
    };
    assert!(!is_loss_refusal(mismatch.kind()));
    let refusal = iqleb_core::IqlebError::FidelityLoss {
        output: "out.xlsx".into(),
        kinds: "integerPrecision".into(),
        advice: String::new(),
    };
    assert!(is_loss_refusal(refusal.kind()));
}
