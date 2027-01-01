use iqleb_core::OutputFormat;

use super::support::{character, convert_file, refusal, single, text, write, Variable};

const ROW_CEILING: usize = 16 * 1024 * 1024;
const WIDEST: usize = u16::MAX as usize;

fn filling(names: &[String], row_len: usize) -> Vec<Variable<'_>> {
    names
        .iter()
        .enumerate()
        .map(|(at, name)| character(name, WIDEST.min(row_len - at * WIDEST)))
        .collect()
}

fn names(count: usize) -> Vec<String> {
    (1..=count).map(|number| format!("V{number}")).collect()
}

#[test]
fn a_member_of_exactly_9_999_variables_converts() {
    let dir = tempfile::tempdir().unwrap();
    let names = names(9_999);
    let variables = names.iter().map(|name| character(name, 1)).collect();
    let row = vec![text("a", 1); names.len()];
    let input = write(dir.path(), "wide.xpt", &single(variables, vec![row]));
    let (output, report) = convert_file(&input, OutputFormat::Csv).unwrap();
    assert_eq!(report.rows, 1);
    let csv = std::fs::read_to_string(output).unwrap();
    let mut lines = csv.lines();
    assert_eq!(lines.next().unwrap(), names.join(","));
    assert_eq!(lines.next().unwrap(), vec!["a"; names.len()].join(","));
}

#[test]
fn an_observation_of_exactly_16_mib_converts() {
    let dir = tempfile::tempdir().unwrap();
    let names = names(ROW_CEILING.div_ceil(WIDEST));
    let variables = filling(&names, ROW_CEILING);
    assert_eq!(
        variables.iter().map(|v| v.width).sum::<usize>(),
        ROW_CEILING
    );
    let row = variables.iter().map(|v| text("a", v.width)).collect();
    let input = write(dir.path(), "long.xpt", &single(variables, vec![row]));
    let (output, report) = convert_file(&input, OutputFormat::Csv).unwrap();
    assert_eq!(report.rows, 1);
    let csv = std::fs::read_to_string(output).unwrap();
    assert_eq!(
        csv.lines().nth(1).unwrap(),
        vec!["a"; names.len()].join(",")
    );
}

#[test]
fn an_observation_one_byte_over_16_mib_is_refused_as_too_large() {
    let dir = tempfile::tempdir().unwrap();
    let names = names(ROW_CEILING.div_ceil(WIDEST));
    let variables = filling(&names, ROW_CEILING + 1);
    assert_eq!(
        variables.iter().map(|v| v.width).sum::<usize>(),
        ROW_CEILING + 1
    );
    let input = write(dir.path(), "over.xpt", &single(variables, vec![]));
    let message = refusal(&input);
    assert!(
        message.contains("a SAS transport observation requires 17 MiB; limit is 16 MiB"),
        "{message}"
    );
}
