use crate::common;

use common::{iqleb, run_in, stderr_of, write_file};
use rusqlite::Connection;

#[test]
fn sheets_that_sanitize_to_one_file_name_the_sheets_and_the_remedy() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("clash.db");
    Connection::open(&db)
        .unwrap()
        .execute_batch(
            "CREATE TABLE \"a/b\" (x); INSERT INTO \"a/b\" VALUES (1); \
             CREATE TABLE \"a:b\" (x); INSERT INTO \"a:b\" VALUES (2);",
        )
        .unwrap();

    let result = iqleb()
        .args(["convert", "--table", "all", "--to", "csv"])
        .arg(&db)
        .output()
        .unwrap();

    assert!(!result.status.success());
    let message = stderr_of(&result);
    assert!(message.contains("'a/b' and 'a:b' in '"), "{message}");
    assert!(
        message.contains("would both write '") && message.contains("clash-a_b.csv"),
        "{message}"
    );
    assert!(
        message.contains("Convert them one at a time with --table and -o."),
        "{message}"
    );
}

#[test]
fn an_all_selector_with_output_names_every_spelling() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "data.csv", "a\n1\n");
    for flag in ["--sheet", "--table", "--page"] {
        let result = iqleb()
            .args(["convert", flag, "all", "--to", "json", "-o"])
            .arg(dir.path().join("out.json"))
            .arg(&input)
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(
            stderr_of(&result).contains(
                "'all' writes one file per frame, page, sheet or table, \
                 so it can't be combined with -o/--output."
            ),
            "{flag}: {}",
            stderr_of(&result)
        );
    }
}

#[test]
fn an_all_selector_with_piping_names_every_spelling() {
    let result = iqleb()
        .args([
            "convert", "--page", "all", "--from", "xlsx", "--to", "json", "-",
        ])
        .output()
        .unwrap();

    assert!(!result.status.success());
    assert!(
        stderr_of(&result).contains(
            "'all' for --sheet, --table or --page can't be combined with stdin/stdout piping."
        ),
        "{}",
        stderr_of(&result)
    );
}

#[test]
fn a_directory_input_says_it_is_a_directory() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("exports");
    std::fs::create_dir(&folder).unwrap();

    let result = iqleb()
        .args(["convert", "--to", "csv"])
        .arg(&folder)
        .output()
        .unwrap();

    assert!(!result.status.success());
    let message = stderr_of(&result);
    assert!(
        message.contains(&format!(
            "'{}' is a directory; pass its files or a glob such as '{}/*.csv'.",
            folder.display(),
            folder.display()
        )),
        "{message}"
    );
}

#[test]
fn convert_help_names_one_selector_under_five_spellings() {
    let result = iqleb().args(["convert", "--help"]).output().unwrap();
    assert!(result.status.success());
    let help = String::from_utf8_lossy(&result.stdout).into_owned();
    assert!(
        help.contains("--sheet, --table, --record, --page and --message are one option"),
        "{help}"
    );
    assert!(
        help.contains("[aliases: --table, --record, --page, --message]"),
        "{help}"
    );
}

#[test]
fn convert_help_lists_every_input_extension_including_images() {
    let result = iqleb().args(["convert", "--help"]).output().unwrap();
    let help = String::from_utf8_lossy(&result.stdout).into_owned();
    for extension in iqleb_core::INPUT_EXTENSIONS {
        assert!(
            help.contains(&format!(".{extension}")),
            "convert --help doesn't list .{extension}: {help}"
        );
    }
}

#[test]
fn an_unsupported_target_with_an_existing_output_is_refused_not_skipped_or_verified() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "notes.md", "# Title\n");
    let existing = write_file(dir.path(), "checked.xlsx", "x");

    for flag in ["--skip-existing", "--verify"] {
        let result = iqleb()
            .args(["convert", "--to", "xlsx", flag])
            .arg(&input)
            .arg("-o")
            .arg(&existing)
            .output()
            .unwrap();

        assert!(!result.status.success(), "{flag}");
        let message = stderr_of(&result);
        assert!(message.contains("isn't supported"), "{flag}: {message}");
        assert!(!message.contains("skipped"), "{flag}: {message}");
    }
}

#[test]
fn a_directory_refusal_suggests_a_glob_without_a_doubled_slash() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("loop")).unwrap();

    for (typed, suggested) in [
        ("loop", "loop/*.csv"),
        ("loop/", "loop/*.csv"),
        ("loop//", "loop/*.csv"),
        (".", "./*.csv"),
        ("./", "./*.csv"),
    ] {
        let result = iqleb()
            .current_dir(dir.path())
            .args(["convert", typed, "--to", "json"])
            .output()
            .unwrap();

        assert!(!result.status.success(), "{typed}");
        assert!(
            stderr_of(&result).contains(&format!(
                "'{typed}' is a directory; pass its files or a glob such as '{suggested}'."
            )),
            "{typed}: {}",
            stderr_of(&result)
        );
    }
}

#[test]
fn an_absolute_directory_with_a_trailing_slash_suggests_a_single_separator() {
    let dir = tempfile::tempdir().unwrap();
    let typed = format!("{}/", dir.path().display());

    let result = iqleb()
        .args(["convert", &typed, "--to", "json"])
        .output()
        .unwrap();

    assert!(!result.status.success());
    assert!(
        stderr_of(&result).contains(&format!("a glob such as '{}*.csv'.", typed)),
        "{}",
        stderr_of(&result)
    );
}

#[test]
fn an_all_selector_on_a_csv_prints_the_selector_message_alone() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", "a,b\n1,2\n");
    let expected = stderr_of(&run_in(dir.path(), &["convert", "a.csv", "--sheet", "1"]));
    assert!(expected.contains("a --sheet, --table or --page selector"));
    for flag in ["--sheet", "--table", "--page"] {
        let output = run_in(dir.path(), &["convert", "a.csv", flag, "all"]);
        assert_eq!(output.status.code(), Some(1), "{flag}");
        assert_eq!(stderr_of(&output), expected, "{flag}");
    }
}

#[test]
fn a_trailing_separator_output_says_it_names_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", "a,b\n1,2\n");
    let output = run_in(dir.path(), &["convert", "a.csv", "-o", "out/"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr_of(&output).trim_end(),
        "-o 'out/' ends in a path separator, so it names a folder, but -o takes a file. Use --output-dir 'out' to choose a folder for converted files."
    );
    assert!(!dir.path().join("out").exists());
}

#[test]
fn inspect_dash_says_inspect_reads_files_only() {
    let dir = tempfile::tempdir().unwrap();
    let output = run_in(dir.path(), &["inspect", "-"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stderr_of(&output).trim_end(),
        "inspect reads a file path and has no stdin mode; pass a file, or use 'iqleb convert - --from <FORMAT>' to read standard input."
    );
}

#[test]
fn an_output_dir_that_is_not_a_folder_says_so() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", "a,b\n1,2\n");
    #[cfg(unix)]
    std::os::unix::fs::symlink("nowhere", dir.path().join("dangling")).unwrap();
    let mut targets = vec!["a.csv"];
    if cfg!(unix) {
        targets.push("dangling");
    }
    for target in targets {
        let output = run_in(dir.path(), &["convert", "a.csv", "--output-dir", target]);
        assert_eq!(output.status.code(), Some(1), "{target}");
        assert_eq!(
            stderr_of(&output).trim_end(),
            format!("--output-dir '{target}' exists but is not a folder. Choose a folder, or a path that does not exist yet."),
            "{target}"
        );
    }
}

#[cfg(unix)]
#[test]
fn an_output_dir_under_a_file_names_the_file() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", "a,b\n1,2\n");
    write_file(dir.path(), "b.csv", "a,b\n3,4\n");
    write_file(dir.path(), "plain", "");
    std::os::unix::fs::symlink("plain", dir.path().join("link")).unwrap();
    std::os::unix::fs::symlink("nowhere", dir.path().join("dangling")).unwrap();
    let before = common::listing(dir.path());
    let cases = [
        ("plain/", "'plain/' exists"),
        ("link/", "'link/' exists"),
        (
            "plain/sub",
            "'plain/sub' goes through 'plain', which exists",
        ),
        (
            "plain/a/b",
            "'plain/a/b' goes through 'plain', which exists",
        ),
        ("link/sub", "'link/sub' goes through 'link', which exists"),
        (
            "dangling/sub",
            "'dangling/sub' goes through 'dangling', which exists",
        ),
    ];
    let shapes: [&[&str]; 5] = [
        &["convert", "a.csv"],
        &["convert", "a.csv", "b.csv"],
        &["convert", "a.csv", "--table", "all"],
        &["convert", "a.csv", "--json"],
        &["convert", "a.csv", "--verify"],
    ];
    for (target, subject) in cases {
        for shape in shapes {
            let mut args = shape.to_vec();
            args.extend(["--output-dir", target]);
            let output = run_in(dir.path(), &args);
            assert_eq!(output.status.code(), Some(1), "{target} {shape:?}");
            assert_eq!(
                stderr_of(&output).trim_end(),
                format!("--output-dir {subject} but is not a folder. Choose a folder, or a path that does not exist yet."),
                "{target} {shape:?}"
            );
            assert_eq!(common::listing(dir.path()), before, "{target} {shape:?}");
        }
    }
}

#[test]
fn a_trailing_separator_output_under_json_carries_the_same_message_and_keeps_its_fields() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", "a,b\n1,2\n");
    let output = run_in(
        dir.path(),
        &[
            "convert", "a.csv", "-o", "out/", "--to", "parquet", "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    let summary: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let result = &summary["results"][0];
    assert_eq!(
        result["error"],
        "-o 'out/' ends in a path separator, so it names a folder, but -o takes a file. Use --output-dir 'out' to choose a folder for converted files."
    );
    assert_eq!(result["errorKind"], "write-failed");
    assert_eq!(
        result["errorFields"]["detailTag"],
        "output-not-regular-file"
    );
    assert_eq!(result["errorFields"]["path"], "out/");
}

#[test]
fn an_existing_folder_named_without_a_trailing_separator_keeps_the_regular_file_message() {
    let dir = tempfile::tempdir().unwrap();
    write_file(dir.path(), "a.csv", "a,b\n1,2\n");
    std::fs::create_dir(dir.path().join("existing")).unwrap();
    let output = run_in(dir.path(), &["convert", "a.csv", "-o", "existing"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = stderr_of(&output);
    assert!(
        stderr.contains("Iqleb replaces only regular files"),
        "{stderr}"
    );
    assert!(!stderr.contains("ends in a path separator"), "{stderr}");
}

#[test]
fn a_damaged_arrow_file_prints_plain_words_and_the_same_text_in_json() {
    for (name, plain) in [
        (
            "arrow-damaged-footer/version_field_bit.arrow",
            "the footer or schema of the Arrow IPC file is damaged",
        ),
        (
            "arrow-damaged-body/m1.arrow",
            "a compressed buffer in the Arrow IPC file is damaged",
        ),
    ] {
        let fixture = common::core_fixture(name);
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out.csv");
        for args in [["convert", "--to", "csv"], ["inspect", "--json", ""]] {
            let mut command = iqleb();
            command.args(args.iter().filter(|a| !a.is_empty()));
            command.arg(&fixture);
            if args[0] == "convert" {
                command.arg("-o").arg(&out);
            }
            let result = command.output().unwrap();
            let message = stderr_of(&result);
            assert_eq!(result.status.code(), Some(1), "{message}");
            assert!(message.trim_end().ends_with(plain), "{message}");
            assert!(!message.contains("Io error"), "{message}");
            let words = message.replace(&fixture.display().to_string(), "");
            assert!(
                !words.contains("\\n") && !words.contains("\\t"),
                "{message}"
            );
        }
        let result = iqleb()
            .args(["convert", "--json", "--to", "csv"])
            .arg(&fixture)
            .arg("-o")
            .arg(&out)
            .output()
            .unwrap();
        let summary: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(summary["results"][0]["errorFields"]["detail"], plain);
        assert!(summary["results"][0]["error"]
            .as_str()
            .unwrap()
            .ends_with(plain));
        assert!(!out.exists());
    }
}

const FOLDER_CASES: [(&str, &str); 11] = [
    ("d[1]", "d[[]1[]]/*.csv"),
    ("d]", "d[]]/*.csv"),
    ("d*", "d[*]/*.csv"),
    ("d?", "d[?]/*.csv"),
    ("d[", "d[[]/*.csv"),
    ("[]", "[[][]]/*.csv"),
    ("a[b]c*d?e", "a[[]b[]]c[*]d[?]e/*.csv"),
    ("[[**??]]", "[[][[][*][*][?][?][]][]]/*.csv"),
    ("plain", "plain/*.csv"),
    ("with space", "with space/*.csv"),
    ("p[1]/q*/r", "p[[]1[]]/q[*]/r/*.csv"),
];

fn folder_with_csv(root: &std::path::Path, name: &str) {
    let folder = root.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("z.csv"), "a,b\n1,2\n").unwrap();
}

#[test]
fn a_directory_refusal_escapes_glob_characters_in_the_suggested_glob() {
    for (name, suggested) in FOLDER_CASES
        .into_iter()
        .filter(|(name, _)| cfg!(unix) || !name.contains(['*', '?']))
    {
        let dir = tempfile::tempdir().unwrap();
        folder_with_csv(dir.path(), name);

        let result = run_in(dir.path(), &["convert", name, "--to", "jsonl"]);

        assert!(!result.status.success(), "{name}");
        assert_eq!(
            stderr_of(&result),
            format!("'{name}' is a directory; pass its files or a glob such as '{suggested}'.\n"),
            "{name}"
        );
    }
}

#[cfg(unix)]
#[test]
fn the_suggested_glob_pasted_into_a_shell_converts_the_folders_files() {
    for (name, _) in FOLDER_CASES {
        let dir = tempfile::tempdir().unwrap();
        folder_with_csv(dir.path(), name);
        let refusal = stderr_of(&run_in(dir.path(), &["convert", name, "--to", "jsonl"]));
        let start = refusal.find("a glob such as ").unwrap() + "a glob such as ".len();
        let printed = refusal[start..].trim_end().trim_end_matches('.');

        let result = std::process::Command::new("sh")
            .current_dir(dir.path())
            .arg("-c")
            .arg(format!(
                "\"$IQLEB\" convert {printed} --to jsonl < /dev/null"
            ))
            .env("IQLEB", env!("CARGO_BIN_EXE_iqleb"))
            .output()
            .unwrap();

        assert!(result.status.success(), "{name}: {}", stderr_of(&result));
        assert!(dir.path().join(name).join("z.jsonl").is_file(), "{name}");
    }
}

#[test]
fn a_known_unsupported_extension_is_refused_with_its_format_and_reason() {
    let dir = tempfile::tempdir().unwrap();
    let heic = if cfg!(target_os = "macos") {
        "'photo.heic' is a file in HEIC format. Iqleb does not convert HEIC itself, because HEIC isn't confirmed free of patent claims. Add-ons are not available on macOS. Open the photo in Preview, choose File > Export, pick JPEG, then convert that file."
    } else {
        "'photo.heic' is a file in HEIC format. Iqleb does not convert HEIC itself, because HEIC isn't confirmed free of patent claims. An add-on that you install yourself can convert it on Linux (see 'iqleb addons' on the command line)."
    };
    for (name, refusal) in [
        ("photo.heic", heic),
        ("photo.avif", "'photo.avif': Iqleb doesn't convert AVIF. It isn't built in because AVIF isn't confirmed free of patent claims."),
        ("survey.sav", "'survey.sav': Iqleb doesn't convert SPSS. It isn't built in because no reader for SPSS meets Iqleb's rules."),
        ("letter.doc", "'letter.doc': Iqleb doesn't convert DOC. It isn't built in because no reader for DOC meets Iqleb's rules."),
        ("mail.msg", "'mail.msg': Iqleb doesn't convert Outlook MSG. It isn't built in because no reader for Outlook MSG meets Iqleb's rules."),
    ] {
        std::fs::write(dir.path().join(name), "x").unwrap();
        for command in ["convert", "inspect"] {
            let output = crate::common::iqleb()
                .current_dir(dir.path())
                .args([command, name])
                .output()
                .expect("run iqleb");
            assert_eq!(output.status.code(), Some(1), "{command} {name}");
            assert_eq!(
                crate::common::stderr_of(&output).trim_end(),
                refusal,
                "{command} {name}"
            );
        }
    }
}
