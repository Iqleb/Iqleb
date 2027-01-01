use super::*;

#[test]
fn the_shared_script_never_contains_a_single_quote() {
    for target in offered_targets() {
        assert!(
            !convert_script(target).contains('\''),
            "{target:?}: script contains a single quote, which Thunar's \
             single-quoted <command> cannot represent"
        );
    }
}

#[test]
fn the_shared_script_shows_notes_and_warnings_when_the_batch_succeeds() {
    for target in offered_targets() {
        let script = convert_script(target);
        assert!(
            script.contains(&format!(
                "iqleb convert \"$@\" --skip-existing --to {} >\"$outf\" 2>\"$err\"; rc=$?;",
                target.token()
            )),
            "{target:?}: {script}"
        );
        for expected in [
            format!(
                "notify-send \"Iqleb\" \"Converted to {}${{notes:+. $notes}}\"",
                target.label_word()
            ),
            format!(
                "\"Converted to {}. $skipped skipped: output already exists",
                target.label_word()
            ),
            format!(
                "\"Nothing converted to {}: $skipped skipped, output already exists",
                target.label_word()
            ),
        ] {
            assert!(script.contains(&expected), "{target:?} lacks {expected}");
        }
    }
}

#[test]
fn nautilus_scripts_show_each_converted_files_notes_and_warnings() {
    for target in offered_targets() {
        let script = nautilus_script(target);
        for expected in [
            "if out=$(iqleb convert \"$file\" --skip-existing --to \"$to\" 2>\"$errfile\"); then",
            "[ -n \"$messages\" ] && notes=\"$notes\n$(basename -- \"$file\"): $messages\"",
            "$(basename -- \"$file\"): output already exists, skipped",
            "summary=\"$summary, $skipped skipped: output already exists\"",
            "notify-send \"Iqleb\" \"$summary${notes:+:$notes}\"",
            "failed converting to $label:$failures$notes\"",
        ] {
            assert!(script.contains(expected), "{target:?} lacks {expected}");
        }
    }
}

#[test]
fn nautilus_scripts_target_the_right_format_and_are_named_after_it() {
    for target in offered_targets() {
        let script = nautilus_script(target);
        let to = target.token();
        assert!(script.contains(&format!(r#"to="{to}""#)));
        assert!(script.starts_with("#!/usr/bin/env bash"));
    }
}

#[cfg(target_os = "linux")]
#[test]
fn nautilus_scripts_skip_a_file_already_in_their_format() {
    let bin = stub_programs();
    crate::exec_ready::write_executable(&bin.path().join("iqleb"), "#!/bin/sh\nexit 1\n");
    let run = |target, file: &str| run_nautilus_script(bin.path(), target, file);

    for target in offered_targets() {
        let label = target.label_word();
        for ext in extensions_in_the_target_format(target) {
            let offered = InputFormat::from_extension(ext)
                .is_some_and(|input| allowed_outputs(input).contains(&target));
            if !offered {
                continue;
            }
            for name in [format!("in.{ext}"), format!("IN.{}", ext.to_uppercase())] {
                let (succeeded, notification) = run(target, &format!("/nowhere/{name}"));
                assert!(succeeded, "{target:?} on {name}: {notification}");
                assert!(
                    notification.contains(&format!("{name}: already {label}, skipped")),
                    "{target:?} on {name}: {notification}"
                );
            }
        }
        let (succeeded, notification) = run(target, "/nowhere/in.unconverted");
        assert!(
            !succeeded,
            "{target:?} did not reach the iqleb stub: {notification}"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn nautilus_scripts_never_replace_an_existing_output() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let build = std::process::Command::new(std::env::var("CARGO").unwrap_or("cargo".into()))
        .args(["build", "-p", "iqleb-cli", "--locked"])
        .current_dir(&workspace)
        .stdin(std::process::Stdio::null())
        .status()
        .expect("run cargo build");
    assert!(build.success());
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| workspace.join("target"));
    let iqleb = target_dir.join("debug/iqleb");

    let bin = stub_programs();
    std::os::unix::fs::symlink(&iqleb, bin.path().join("iqleb")).unwrap();

    let work = tempfile::tempdir().unwrap();
    let csv = work.path().join("data.csv");
    let parquet = work.path().join("data.parquet");
    std::fs::write(
        &csv, "a,b
1,2
",
    )
    .unwrap();
    std::fs::write(
        &parquet,
        "precious placeholder
",
    )
    .unwrap();

    let (succeeded, notification) =
        run_nautilus_script(bin.path(), OutputFormat::Parquet, csv.to_str().unwrap());
    assert!(succeeded, "{notification}");
    assert_eq!(
        std::fs::read_to_string(&parquet).unwrap(),
        "precious placeholder
"
    );
    assert!(
        notification.contains("data.csv: output already exists, skipped")
            && notification.contains("1 skipped"),
        "{notification}"
    );
    assert!(!notification.contains("Converted 1 file"), "{notification}");
}
