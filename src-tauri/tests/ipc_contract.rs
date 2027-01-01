#![cfg(feature = "ts-export")]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use iqleb_app_lib::ipc_contract::{check_stale, render};

fn manifest_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)
}

fn source(relative: &str) -> String {
    std::fs::read_to_string(manifest_path(relative)).unwrap()
}

fn constants<'a>(rendered: &'a str, prefix: &str) -> Vec<(&'a str, &'a str)> {
    rendered
        .lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("export const ")?.strip_prefix(prefix)?;
            let (name, value) = rest.split_once(" = \"")?;
            Some((name, value.strip_suffix("\";")?))
        })
        .collect()
}

fn error_kinds(rendered: &str) -> Vec<&str> {
    let (_, after) = rendered
        .split_once("export const ERROR_KINDS = [\n")
        .unwrap();
    let (list, _) = after.split_once("] as const;").unwrap();
    list.lines()
        .map(|line| {
            line.trim()
                .strip_prefix('"')
                .and_then(|kind| kind.strip_suffix("\","))
                .unwrap()
        })
        .collect()
}

fn registered_commands() -> BTreeSet<String> {
    let lib = source("src/lib.rs");
    let (_, after) = lib.split_once("tauri::generate_handler![").unwrap();
    let (list, _) = after.split_once(']').unwrap();
    list.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

fn is_test_source(path: &Path) -> bool {
    let name = path.file_name().unwrap().to_string_lossy();
    name == "tests.rs" || name.ends_with("_tests.rs") || name == "tests"
}

fn emitted_events(dir: &Path, found: &mut BTreeSet<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if is_test_source(&path) || path.ends_with("src/ipc_contract.rs") {
            continue;
        }
        if path.is_dir() {
            emitted_events(&path, found);
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for call in text.split(".emit(").skip(1) {
            let argument = call.trim_start().strip_prefix('"').unwrap_or_else(|| {
                panic!("{} emits an event without a literal name", path.display())
            });
            found.insert(argument.split('"').next().unwrap().to_owned());
        }
    }
}

#[test]
fn the_command_constants_are_exactly_the_registered_handlers() {
    let rendered = render();
    let commands = constants(&rendered, "COMMAND_");
    let wire: BTreeSet<String> = commands
        .iter()
        .map(|(_, value)| value.to_string())
        .collect();
    assert_eq!(wire.len(), commands.len(), "a command is listed twice");
    assert_eq!(wire, registered_commands());
}

#[test]
fn the_event_constants_are_exactly_the_emitted_events() {
    let rendered = render();
    let events = constants(&rendered, "EVENT_");
    let wire: BTreeSet<String> = events.iter().map(|(_, value)| value.to_string()).collect();
    assert_eq!(wire.len(), events.len(), "an event is listed twice");
    let mut emitted = BTreeSet::new();
    emitted_events(&manifest_path("src"), &mut emitted);
    assert_eq!(wire, emitted);
}

#[test]
fn every_constant_name_is_the_screaming_snake_form_of_its_wire_name() {
    let rendered = render();
    for prefix in ["COMMAND_", "EVENT_"] {
        let found = constants(&rendered, prefix);
        assert!(!found.is_empty(), "no {prefix} constants");
        for (name, value) in found {
            assert_eq!(name, value.replace('-', "_").to_uppercase());
        }
    }
}

#[test]
fn the_error_kinds_are_sorted_unique_kebab_case() {
    let rendered = render();
    let kinds = error_kinds(&rendered);
    assert!(kinds.windows(2).all(|pair| pair[0] < pair[1]), "{kinds:?}");
    for kind in &kinds {
        assert!(
            !kind.starts_with('-')
                && !kind.ends_with('-')
                && kind.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'),
            "{kind}"
        );
    }
    for desktop_kind in ["internal", "forbidden", "output-missing", "source-missing"] {
        assert!(kinds.contains(&desktop_kind), "{desktop_kind}");
    }
}

#[test]
fn no_exported_name_is_declared_twice() {
    let rendered = render();
    let mut seen = BTreeSet::new();
    for line in rendered.lines() {
        let Some(rest) = line
            .strip_prefix("export type ")
            .or_else(|| line.strip_prefix("export const "))
        else {
            continue;
        };
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        assert!(seen.insert(name.clone()), "{name} is exported twice");
    }
}

#[test]
fn large_integers_cross_the_boundary_as_numbers() {
    let rendered = render();
    assert!(!rendered.contains("bigint"));
}

#[test]
fn a_crlf_checkout_of_the_contract_is_not_stale() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ipc.generated.ts");
    let rendered = render();
    let crlf = rendered.replace("\r\n", "\n").replace('\n', "\r\n");
    std::fs::write(&path, &crlf).unwrap();
    assert_eq!(check_stale(&path, &rendered), Ok(()));
    assert_eq!(std::fs::read(&path).unwrap(), crlf.as_bytes());
}

#[test]
fn one_changed_byte_is_reported_as_drift_and_left_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ipc.generated.ts");
    let rendered = render();
    let truncated = &rendered[..rendered.len() - 1];
    std::fs::write(&path, truncated).unwrap();
    let error = check_stale(&path, &rendered).unwrap_err();
    assert!(error.contains("drifted"), "{error}");
    assert!(error.contains("gen-ipc-contract"), "{error}");
    assert!(error.contains(&path.display().to_string()), "{error}");
    assert_eq!(std::fs::read(&path).unwrap(), truncated.as_bytes());
}

#[test]
fn an_unreadable_contract_is_reported_as_missing_and_not_created() {
    let dir = tempfile::tempdir().unwrap();
    let absent = dir.path().join("absent").join("ipc.generated.ts");
    let not_text = dir.path().join("binary.ts");
    std::fs::write(&not_text, [0xff, 0xfe, 0x00]).unwrap();
    for path in [absent.as_path(), dir.path(), not_text.as_path()] {
        let error = check_stale(path, "x").unwrap_err();
        assert!(error.contains("is missing"), "{error}");
        assert!(error.contains("gen-ipc-contract"), "{error}");
    }
    assert!(!absent.parent().unwrap().exists());
}
