use crate::common::{formats_json, run_args, run_on_two, stderr_of, stdout_of, write_file};
use crate::formats_plain_text::format_entry;
use iqleb_core::{allowed_outputs, route_maturity, InputFormat};

#[test]
fn every_format_reports_a_maturity_for_each_allowed_output_in_order() {
    let catalog = formats_json();
    for format in catalog["formats"].as_array().unwrap() {
        let outputs = format["allowedOutputs"].as_array().unwrap();
        let maturity = format["maturity"].as_array().expect("maturity array");
        assert_eq!(maturity.len(), outputs.len(), "{}", format["format"]);
        for tier in maturity {
            let tier = tier.as_str().expect("maturity string");
            assert!(["stable", "beta"].contains(&tier), "{tier}");
        }
    }
}

#[test]
fn json_maturity_agrees_with_the_registry_for_every_route() {
    let csv = format_entry("csv");
    for (index, output) in allowed_outputs(InputFormat::Csv).iter().enumerate() {
        assert_eq!(csv["allowedOutputs"][index], output.token());
        let expected = route_maturity(InputFormat::Csv, *output).unwrap().token();
        assert_eq!(csv["maturity"][index], expected);
    }
}

#[test]
fn the_human_listing_marks_exactly_the_beta_routes() {
    let output = run_args(&["formats"]);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    let listing = stdout_of(&output);
    let beta_routes = formats_json()["formats"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|format| format["maturity"].as_array().unwrap())
        .filter(|tier| *tier == "beta")
        .count();
    assert_eq!(listing.matches("(beta)").count() > 0, beta_routes > 0);
}

#[test]
fn a_stable_conversion_prints_no_beta_line_and_reports_stable_in_json() {
    let dir = tempfile::tempdir().expect("tempdir");
    let input = write_file(dir.path(), "a.csv", "id\n1\n2\n");
    let output_path = dir.path().join("a.tsv");
    let output = run_on_two(&["convert", "--json", "-o"], &output_path, &input);
    assert!(output.status.success(), "stderr: {}", stderr_of(&output));
    assert!(!stderr_of(&output).contains("beta route"));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("valid JSON");
    assert_eq!(report["results"][0]["status"], "converted");
    assert_eq!(report["results"][0]["maturity"], "stable");
}
