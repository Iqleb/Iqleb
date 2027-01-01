use iqleb_formats::{
    menu_label_for, shell_input_extensions, InputFormat, OutputFormat, INPUT_EXTENSIONS,
};
use iqleb_shell_ext::menu::offers;

const DOC: &str = include_str!(
    "../../docs/platform/windows-context-menu/1-registered-extensions-and-their-targets.md"
);

fn rendered_table() -> String {
    let mut rows: Vec<(String, Vec<&str>)> = Vec::new();
    for extension in shell_input_extensions() {
        let input = InputFormat::from_extension(extension).unwrap();
        let targets: Vec<String> = OutputFormat::ALL
            .into_iter()
            .filter(|&output| offers(input, output))
            .map(|output| {
                let label = menu_label_for(&[input], output).into_owned();
                label.strip_prefix("to ").unwrap_or(&label).to_owned()
            })
            .collect();
        if targets.is_empty() {
            continue;
        }
        let targets = targets.join(", ");
        match rows.iter_mut().find(|(row, _)| *row == targets) {
            Some((_, extensions)) => extensions.push(extension),
            None => rows.push((targets, vec![extension])),
        }
    }
    rows.iter()
        .map(|(targets, extensions)| {
            let extensions: Vec<String> = extensions.iter().map(|e| format!("`.{e}`")).collect();
            format!("| {} | {targets} |\n", extensions.join(", "))
        })
        .collect()
}

#[test]
fn windows_table_matches_registry() {
    let documented: String = DOC
        .lines()
        .filter(|line| line.starts_with("| `."))
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(
        documented,
        rendered_table(),
        "table rows must be replaced with the registry rows"
    );
}

#[test]
fn ts_is_an_input_with_no_menu_entry_and_the_other_transport_streams_keep_theirs() {
    assert!(INPUT_EXTENSIONS.contains(&"ts"));
    let table = rendered_table();
    assert!(!table.contains("`.ts`"));
    for extension in ["mts", "m2ts", "mpg", "mpeg", "vob"] {
        assert!(table.contains(&format!("`.{extension}`")), ".{extension}");
    }
}
