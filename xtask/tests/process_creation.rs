use std::path::Path;

const ROOTS: [&str; 9] = [
    "addon-author/src",
    "addon-runner/src",
    "addons/src",
    "cli/src",
    "core/src",
    "core-formats/src",
    "iqleb-image/src",
    "src-tauri/shell-ext/src",
    "src-tauri/src",
];
const WAYS: [&str; 11] = [
    "Command as ",
    "libc::system",
    "libc::popen",
    "libc::clone",
    "Command::new(",
    "CreateProcess",
    "ShellExecute",
    "posix_spawn",
    "libc::exec",
    "libc::fork",
    "libc::vfork",
];
const ALLOWED: [&str; 4] = [
    "src-tauri/shell-ext/src/command.rs",
    "src-tauri/src/commands/open.rs",
    "src-tauri/src/finder_menu.rs",
    "src-tauri/src/shell/shell_open.rs",
];

fn sources(folder: &Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

fn creates_a_process(text: &str) -> bool {
    let text = text.replace("\r\n", "\n");
    let shipped = text.split("#[cfg(test)]\nmod tests {").next().unwrap();
    shipped.lines().any(|line| {
        WAYS.iter().any(|way| {
            line.match_indices(way).any(|(at, _)| {
                !line[..at].ends_with(|before: char| before.is_alphanumeric() || before == '_')
            })
        })
    })
}

#[test]
fn only_the_runner_and_the_existing_launches_create_a_process() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for folder in ROOTS {
        sources(&root.join(folder), &mut files);
    }
    assert!(files.len() > 500);
    let mut found: Vec<String> = files
        .iter()
        .filter(|path| creates_a_process(&std::fs::read_to_string(path).unwrap()))
        .filter(|path| !is_test_module(path))
        .map(|path| {
            let path = path.strip_prefix(root).unwrap().to_str().unwrap();
            path.replace('\\', "/")
        })
        .filter(|path| !path.starts_with("addon-runner/"))
        .collect();
    found.sort();
    assert_eq!(found, ALLOWED);
}

fn is_test_module(path: &Path) -> bool {
    let folder = path.parent().unwrap();
    let name = path.file_stem().unwrap().to_str().unwrap();
    let declared = format!("mod {name};");
    let parents = [
        folder.join("mod.rs"),
        folder.join("lib.rs"),
        folder.with_extension("rs"),
    ];
    parents
        .iter()
        .filter_map(|parent| std::fs::read_to_string(parent).ok())
        .any(|text| {
            let lines: Vec<&str> = text.lines().collect();
            lines.windows(2).any(|pair| {
                pair[1]
                    .trim_start_matches("pub(crate) ")
                    .trim_start_matches("pub(super) ")
                    == declared
                    && (pair[0] == "#[cfg(test)]" || pair[0].starts_with("#[cfg(all(test, "))
            })
        })
}

#[test]
fn the_search_knows_the_ways_to_start_a_program() {
    assert!(creates_a_process("let child = Command::new(program);"));
    assert!(creates_a_process("std::process::Command::new(program)"));
    assert!(creates_a_process(
        "use std::process::{Command as Hidden, Stdio};"
    ));
    assert!(!creates_a_process("ConvertCommand::new()"));
}
