use super::*;

pub(crate) fn fan_out_refusal(typed: &str, names: &[String]) -> String {
    let mut message = format!(
        "'{typed}' for --sheet, --table or --page can't be combined with stdin/stdout piping. Fanning out needs a file name for the outputs: save the workbook to a file, or select the sheet by index."
    );
    if typed != "all" && !names.is_empty() {
        message.push_str(&format!(
            " No sheet or table is named '{typed}'; the names are: {}.",
            iqleb_core::bounded_names(names.iter().map(String::as_str))
        ));
    }
    message
}

pub(crate) fn nothing_to_select(inputs: &[PathBuf], from_ext: Option<&str>) -> Option<String> {
    let [input] = inputs else {
        return None;
    };
    let stdin_input = input.as_os_str() == "-";
    let probe = match (stdin_input, from_ext) {
        (true, Some(extension)) => PathBuf::from(format!("standard-input.{extension}")),
        (true, None) => return None,
        (false, _) => input.clone(),
    };
    let format = InputFormat::from_path(&probe).ok()?;
    crate::fanout::check_selector(&probe, (format, None), crate::fanout::SELECTOR_FLAGS)
        .err()
        .map(|message| relabel_staged(&message, stdin_input.then_some(probe.as_path())))
}
