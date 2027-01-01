use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::exec_ready::write_executable;
use crate::macos_actions::{write_all, WORKFLOW_DIR_NAME};

const BSD_ARGUMENT_ORDER: (&str, &str) = ("POSIXLY_CORRECT", "1");
const MOVED_ALERT: &str = "ALERT\tConvert with Iqleb\tIqleb was moved or deleted. Quit Iqleb and open it again to repair this menu, or delete ~/Library/Services/Convert with Iqleb.workflow.";
const FOLDER_STEP: &str = "To convert a folder, open Iqleb and choose Open a folder.";
const PHOTO_STEP: &str =
    "Open the photo in Preview, choose File > Export, pick JPEG, then convert that file.";
const NO_COMMON_TARGET: &str =
    "These files cannot all be converted to the same format. Select one kind of file at a time.";

fn repo_script(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../scripts/macos")
        .join(name)
}

fn staged_workflow() -> (tempfile::TempDir, PathBuf) {
    let staged = tempfile::tempdir().expect("tempdir");
    let script_source = repo_script("iqleb-quick-action.sh");
    write_all(staged.path(), &script_source).expect("generate macOS workflow");
    let workflow = staged.path().join(WORKFLOW_DIR_NAME);
    (staged, workflow)
}

fn write_recording_stubs(
    bin: &Path,
    log: &Path,
    choice: &str,
    fail_substring: Option<&str>,
    stdout_override: Option<&str>,
) {
    fs::create_dir_all(bin).expect("create bin");
    let osascript_body = format!(
        "#!/usr/bin/env bash\n\
         script=\"$(cat)\"\n\
         if printf '%s' \"$script\" | grep -q 'choose from list'; then\n\
             printf 'CHOOSE\\t' >> '{}'\n\
             for a in \"$@\"; do printf '[%s]' \"$a\" >> '{}'; done\n\
             printf '\\n' >> '{}'\n\
             printf '%s' '{}'\n\
         elif printf '%s' \"$script\" | grep -q 'display alert'; then\n\
             printf 'ALERT\\t%s\\t%s\\n' \"$2\" \"$3\" >> '{}'\n\
         elif printf '%s' \"$script\" | grep -q 'display notification'; then\n\
             printf 'NOTIFY\\t%s\\t%s\\n' \"$2\" \"$3\" >> '{}'\n\
         fi\n",
        log.display(),
        log.display(),
        log.display(),
        choice,
        log.display(),
        log.display()
    );
    write_executable(&bin.join("osascript"), &osascript_body);

    let fail_clause = match fail_substring {
        Some(needle) => format!(
            "if printf '%s' \"$input\" | grep -qF '{needle}'; then echo 'synthetic failure' >&2; exit 1; fi\n"
        ),
        None => String::new(),
    };
    let out_line = stdout_override.unwrap_or("ok");
    let iqleb_body = format!(
        "#!/usr/bin/env bash\n\
         printf 'IQLEB\\t' >> '{}'\n\
         for a in \"$@\"; do printf '[%s]' \"$a\" >> '{}'; done\n\
         printf '\\n' >> '{}'\n\
         input=\"\"\n\
         after_sep=0\n\
         for a in \"$@\"; do\n\
             if [ \"$after_sep\" -eq 1 ]; then input=\"$a\"; break; fi\n\
             if [ \"$a\" = '--' ]; then after_sep=1; fi\n\
         done\n\
         {fail_clause}\
         printf '{out_line}\\n'\n",
        log.display(),
        log.display(),
        log.display()
    );
    write_executable(&bin.join("iqleb"), &iqleb_body);
    let _ = fs::remove_file(log);
}

fn run_quick_action(workflow: &Path, bin: &Path, args: &[&Path]) -> std::process::Output {
    quick_action(workflow, bin, args)
        .output()
        .expect("run iqleb-quick-action.sh")
}

fn quick_action(workflow: &Path, bin: &Path, args: &[&Path]) -> Command {
    let mut cmd = Command::new("bash");
    cmd.arg(workflow.join("Contents/Resources/iqleb-quick-action.sh"))
        .args(args)
        .env_clear()
        .env("HOME", bin)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("IQLEB_CLI", bin.join("iqleb"));
    cmd
}

fn link_tools_without_osascript(bin: &Path) {
    fs::create_dir_all(bin).expect("create bin");
    for tool in ["awk", "dirname", "mktemp", "rm"] {
        let system = ["/usr/bin", "/bin"]
            .map(|dir| Path::new(dir).join(tool))
            .into_iter()
            .find(|path| path.is_file())
            .expect("system tool");
        std::os::unix::fs::symlink(system, bin.join(tool)).expect("link system tool");
    }
}

fn cli_installed_at_a_fixed_path() -> bool {
    [
        "/usr/local/bin/iqleb",
        "/opt/homebrew/bin/iqleb",
        "/Applications/Iqleb.app/Contents/MacOS/iqleb",
    ]
    .iter()
    .any(|cli| Path::new(cli).exists())
}

#[test]
fn install_reinstall_self_reinstall_and_uninstall_round_trip() {
    let root = tempfile::tempdir().expect("tempdir");
    let checkout = root.path().join("checkout");
    let scripts = checkout.join("scripts/macos");
    let services = root.path().join("services");
    let bin = root.path().join("bin");
    fs::create_dir_all(&scripts).expect("create scripts");
    fs::create_dir_all(checkout.join("xtask")).expect("create xtask");
    fs::create_dir_all(&bin).expect("create bin");
    fs::write(checkout.join("xtask/Cargo.toml"), "").expect("write marker");
    for name in ["install.sh", "uninstall.sh", "iqleb-quick-action.sh"] {
        fs::copy(repo_script(name), scripts.join(name)).expect("copy script");
    }

    let cargo_stub = r#"#!/usr/bin/env bash
[ "$*" = "xtask gen-macos-actions" ] || exit 1
dest="scripts/macos/Convert with Iqleb.workflow/Contents/Resources"
mkdir -p "$dest"
touch "scripts/macos/Convert with Iqleb.workflow/Contents/Info.plist"
touch "scripts/macos/Convert with Iqleb.workflow/Contents/document.wflow"
touch "$dest/formats.tsv"
cp "scripts/macos/iqleb-quick-action.sh" "$dest/iqleb-quick-action.sh"
"#;
    write_executable(&bin.join("cargo"), cargo_stub);

    let run = |script: &str, extra: &[&str]| {
        Command::new("bash")
            .arg(scripts.join(script))
            .arg("--services-dir")
            .arg(&services)
            .args(extra)
            .env_clear()
            .env("HOME", root.path())
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
            .envs([BSD_ARGUMENT_ORDER])
            .output()
            .unwrap_or_else(|e| panic!("run {script}: {e}"))
    };
    let first = run("install.sh", &[]);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let installed = services.join(WORKFLOW_DIR_NAME);
    assert!(installed.join("Contents/Info.plist").is_file());
    assert!(installed.join("Contents/document.wflow").is_file());
    assert!(installed.join("Contents/Resources/formats.tsv").is_file());
    let stale_marker = installed.join("Contents/stale.txt");
    fs::write(&stale_marker, "old").expect("write stale marker");

    let second = run("install.sh", &[]);
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    assert!(!stale_marker.exists());
    assert!(installed.join("Contents/Info.plist").is_file());

    let self_install = run(
        "install.sh",
        &["--workflow-dir", &format!("{}/", installed.display())],
    );
    assert!(
        self_install.status.success(),
        "{}",
        String::from_utf8_lossy(&self_install.stderr)
    );
    assert!(installed.join("Contents/Info.plist").is_file());

    let uninstall = run("uninstall.sh", &[]);
    assert!(
        uninstall.status.success(),
        "{}",
        String::from_utf8_lossy(&uninstall.stderr)
    );
    assert!(!installed.exists());

    std::os::unix::fs::symlink(root.path().join("missing-target"), &installed)
        .expect("create broken symlink");
    let uninstall_link = run("uninstall.sh", &[]);
    assert!(uninstall_link.status.success());
    assert!(fs::symlink_metadata(&installed).is_err());

    let uninstall_again = run("uninstall.sh", &[]);
    assert!(uninstall_again.status.success());
}

#[test]
fn quick_action_preserves_tricky_unicode_quoted_and_relative_leading_dash_names() {
    let (_staged, workflow) = staged_workflow();
    let root = tempfile::tempdir().expect("tempdir");
    let bin = root.path().join("bin");
    let log = root.path().join("calls.log");
    write_recording_stubs(&bin, &log, "JSON", None, None);

    let f1 = root.path().join("my file 'one' \"two\".csv");
    let f2 = root.path().join("بيانات_日本語_🚀.csv");
    let f3 = root.path().join("-weird.csv");
    for f in [&f1, &f2, &f3] {
        fs::write(f, "a,b\n1,2\n").expect("write fixture");
    }

    let output = Command::new("bash")
        .arg(workflow.join("Contents/Resources/iqleb-quick-action.sh"))
        .args([
            "my file 'one' \"two\".csv",
            "بيانات_日本語_🚀.csv",
            "-weird.csv",
        ])
        .current_dir(root.path())
        .env_clear()
        .env("HOME", &bin)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("IQLEB_CLI", bin.join("iqleb"))
        .output()
        .expect("run iqleb-quick-action.sh");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let recorded = fs::read_to_string(&log).expect("read log");
    assert!(
        recorded.contains("[convert][--to][json][--skip-existing][--][my file 'one' \"two\".csv]"),
        "{recorded}"
    );
    assert!(
        recorded.contains("[convert][--to][json][--skip-existing][--][بيانات_日本語_🚀.csv]"),
        "{recorded}"
    );
    assert!(
        recorded.contains("[convert][--to][json][--skip-existing][--][-weird.csv]"),
        "{recorded}"
    );
    assert!(
        recorded.contains("NOTIFY\tConvert with Iqleb\tConverted 3 file(s) to JSON."),
        "{recorded}"
    );
}

#[test]
fn quick_action_blocks_newline_tab_and_command_injection_in_filenames() {
    let (_staged, workflow) = staged_workflow();
    let root = tempfile::tempdir().expect("tempdir");
    let bin = root.path().join("bin");
    let log = root.path().join("calls.log");
    let marker = root.path().join("pwned");
    write_recording_stubs(&bin, &log, "JSON", None, None);

    let evil_name =
        "bad\nCOUNTS\t1\t0\nSUPPORTED_IDX\targs[$(touch pwned)]\nTARGET\tjson\tJSON\n.unknown";
    let evil = root.path().join(evil_name);
    fs::write(&evil, "x").expect("write evil file");

    let output = Command::new("bash")
        .arg(workflow.join("Contents/Resources/iqleb-quick-action.sh"))
        .arg(evil_name)
        .current_dir(root.path())
        .env_clear()
        .env("HOME", &bin)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("IQLEB_CLI", bin.join("iqleb"))
        .output()
        .expect("run injection test");
    assert!(output.status.success());
    assert!(!marker.exists(), "command injection executed");
    let recorded = fs::read_to_string(&log).expect("read log");
    assert!(!recorded.contains("IQLEB\t"), "{recorded}");
}

#[test]
fn quick_action_isolates_per_file_failures_and_reports_skipped_outputs() {
    let (_staged, workflow) = staged_workflow();
    let root = tempfile::tempdir().expect("tempdir");
    let bin = root.path().join("bin");
    let log = root.path().join("calls.log");
    write_recording_stubs(&bin, &log, "JSON", Some("first.csv"), None);

    let f1 = root.path().join("first.csv");
    let f2 = root.path().join("second.csv");
    fs::write(&f1, "a\n1\n").unwrap();
    fs::write(&f2, "a\n2\n").unwrap();

    let output = run_quick_action(&workflow, &bin, &[&f1, &f2]);
    assert!(!output.status.success());
    let recorded = fs::read_to_string(&log).expect("read log");
    assert!(recorded.contains(&f1.display().to_string()), "{recorded}");
    assert!(recorded.contains(&f2.display().to_string()), "{recorded}");
    assert!(
        recorded.contains("ALERT\tConvert with Iqleb\t1 failed, 1 converted, 0 skipped"),
        "{recorded}"
    );

    let skip_log = root.path().join("skip.log");
    write_recording_stubs(
        &bin,
        &skip_log,
        "JSON",
        None,
        Some("skipped: already exists"),
    );
    let skip_out = run_quick_action(&workflow, &bin, &[&f2]);
    assert!(skip_out.status.success());
    let skip_recorded = fs::read_to_string(&skip_log).unwrap();
    assert!(
        skip_recorded.contains(
            "ALERT\tConvert with Iqleb\tNothing was converted, because the JSON output already exists. Move or rename it, then try again."
        ),
        "{skip_recorded}"
    );
    assert!(!skip_recorded.contains("NOTIFY\t"), "{skip_recorded}");

    let other_log = root.path().join("other.log");
    let letter = root.path().join("letter.pages");
    fs::write(&letter, "x").unwrap();
    write_recording_stubs(
        &bin,
        &other_log,
        "JSON",
        None,
        Some("skipped: already exists"),
    );
    assert!(run_quick_action(&workflow, &bin, &[&f2, &letter])
        .status
        .success());
    let other_recorded = fs::read_to_string(&other_log).unwrap();
    assert!(
        other_recorded.contains("Move or rename it, then try again. 1 unsupported skipped.\n"),
        "{other_recorded}"
    );

    let mixed_log = root.path().join("partly.log");
    write_recording_stubs(&bin, &mixed_log, "JSON", None, None);
    write_executable(
        &bin.join("iqleb"),
        "#!/usr/bin/env bash\ncase \"$*\" in *first.csv*) echo 'skipped: already exists' ;; esac\n",
    );
    let mixed_out = run_quick_action(&workflow, &bin, &[&f1, &f2]);
    assert!(mixed_out.status.success());
    let mixed_recorded = fs::read_to_string(&mixed_log).unwrap();
    assert!(
        mixed_recorded.contains(
            "ALERT\tConvert with Iqleb\tConverted 1 file(s) to JSON, 1 skipped (already exists)."
        ),
        "{mixed_recorded}"
    );
    assert!(!mixed_recorded.contains("NOTIFY\t"), "{mixed_recorded}");
}

#[test]
fn quick_action_keeps_the_beta_route_line_out_of_notifications_and_alerts() {
    let (_staged, workflow) = staged_workflow();
    let root = tempfile::tempdir().expect("tempdir");
    let bin = root.path().join("bin");
    let log = root.path().join("calls.log");
    write_recording_stubs(&bin, &log, "JSON", None, None);
    write_executable(
        &bin.join("iqleb"),
        "#!/usr/bin/env bash\n\
         echo 'beta route: csv to json runs normally but is still maturing; its limits are in docs/reference/beta-routes.md#csv-to-json' >&2\n\
         case \"$*\" in\n\
         *warned.csv) echo 'one warning' >&2 ;;\n\
         *broken.csv) echo 'synthetic failure' >&2; exit 1 ;;\n\
         *silent.csv) exit 1 ;;\n\
         esac\n",
    );
    let [a, b, c, warned, broken, silent] =
        ["a", "b", "c", "warned", "broken", "silent"].map(|stem| {
            let file = root.path().join(format!("{stem}.csv"));
            fs::write(&file, "a\n1\n").expect("write fixture");
            file
        });

    let converted = run_quick_action(&workflow, &bin, &[&a, &b, &c, &warned]);
    assert!(converted.status.success());
    let recorded = fs::read_to_string(&log).expect("read log");
    assert!(
        recorded.contains(
            "NOTIFY\tConvert with Iqleb\tConverted 4 file(s) to JSON. warned.csv: one warning"
        ),
        "{recorded}"
    );
    assert!(!recorded.contains("beta route"), "{recorded}");

    fs::remove_file(&log).unwrap();
    let failed = run_quick_action(&workflow, &bin, &[&broken, &silent]);
    assert!(!failed.status.success());
    let recorded = fs::read_to_string(&log).expect("read log");
    assert!(
        recorded.contains("broken.csv: synthetic failure"),
        "{recorded}"
    );
    assert!(
        recorded.contains("silent.csv: conversion failed"),
        "{recorded}"
    );
    assert!(!recorded.contains("beta route"), "{recorded}");
}

#[test]
fn quick_action_refusals_and_skips_say_what_to_do_next() {
    let (_staged, workflow) = staged_workflow();
    let root = tempfile::tempdir().expect("tempdir");
    let bin = root.path().join("bin");
    let log = root.path().join("calls.log");
    let folder = root.path().join("exports");
    let second_folder = root.path().join("reports");
    fs::create_dir(&folder).unwrap();
    fs::create_dir(&second_folder).unwrap();
    let [heic, heif, csv, font] =
        ["photo.HEIC", "scan.heif", "table.csv", "font.ttf"].map(|name| {
            let file = root.path().join(name);
            fs::write(&file, "a\n1\n").expect("write fixture");
            file
        });

    let cases: [(&[&Path], String); 7] = [
        (
            &[&folder],
            format!("Unsupported file type: exports. {FOLDER_STEP}"),
        ),
        (
            &[&folder, &second_folder],
            format!("None of the 2 selected files are supported formats. {FOLDER_STEP}"),
        ),
        (
            &[&heic],
            format!("Unsupported file type: photo.HEIC. {PHOTO_STEP}"),
        ),
        (
            &[&heif, &folder],
            format!(
                "None of the 2 selected files are supported formats. {FOLDER_STEP} {PHOTO_STEP}"
            ),
        ),
        (
            &[&csv, &folder],
            format!("Converted 1 file(s) to JSON, 1 unsupported skipped. {FOLDER_STEP}"),
        ),
        (
            &[&csv, &heic, &heif],
            format!("Converted 1 file(s) to JSON, 2 unsupported skipped. {PHOTO_STEP}"),
        ),
        (&[&csv, &font], NO_COMMON_TARGET.to_owned()),
    ];
    for (selected, message) in cases {
        write_recording_stubs(&bin, &log, "JSON", None, None);
        assert!(run_quick_action(&workflow, &bin, selected).status.success());
        let recorded = fs::read_to_string(&log).expect("read log");
        assert!(
            recorded.contains(&format!("ALERT\tConvert with Iqleb\t{message}\n")),
            "{recorded}"
        );
        assert!(!recorded.contains("NOTIFY\t"), "{recorded}");
    }
}

#[test]
fn quick_action_alerts_when_it_cannot_create_a_temporary_file() {
    let (_staged, workflow) = staged_workflow();
    let root = tempfile::tempdir().expect("tempdir");
    let bin = root.path().join("bin");
    let log = root.path().join("calls.log");
    let csv = root.path().join("table.csv");
    fs::write(&csv, "a\n1\n").unwrap();

    for refused in ["iqleb-qa-plan.", "iqleb-qa."] {
        write_recording_stubs(&bin, &log, "JSON", None, None);
        write_executable(
            &bin.join("mktemp"),
            &format!(
                "#!/usr/bin/env bash\ncase \"$1\" in *{refused}*) exit 1 ;; esac\nexec /usr/bin/mktemp \"$@\"\n"
            ),
        );
        let output = run_quick_action(&workflow, &bin, &[&csv]);
        assert_eq!(output.status.code(), Some(1));
        let recorded = fs::read_to_string(&log).expect("read log");
        assert!(
            recorded.contains("ALERT\tConvert with Iqleb\tCould not create a temporary file. Free some disk space, then try again."),
            "{recorded}"
        );
    }
}

#[test]
fn quick_action_alerts_when_the_disk_cannot_take_any_temporary_file() {
    let (_staged, workflow) = staged_workflow();
    let root = tempfile::tempdir().expect("tempdir");
    let bin = root.path().join("bin");
    let log = root.path().join("calls.log");
    let csv = root.path().join("table.csv");
    fs::write(&csv, "a\n1\n").unwrap();
    write_recording_stubs(&bin, &log, "JSON", None, None);
    write_executable(&bin.join("mktemp"), "#!/usr/bin/env bash\nexit 1\n");

    let output = quick_action(&workflow, &bin, &[&csv])
        .envs([("BASH_COMPAT", "50"), ("TMPDIR", "/proc")])
        .output()
        .expect("run iqleb-quick-action.sh");

    assert_eq!(output.status.code(), Some(1));
    let recorded = fs::read_to_string(&log).unwrap_or_default();
    assert!(
        recorded.contains("ALERT\tConvert with Iqleb\tCould not create a temporary file."),
        "{recorded}"
    );
}

#[test]
fn quick_action_converts_an_rtfd_document_although_it_is_a_folder() {
    let (_staged, workflow) = staged_workflow();
    let root = tempfile::tempdir().expect("tempdir");
    let bin = root.path().join("bin");
    let log = root.path().join("calls.log");
    write_recording_stubs(&bin, &log, "Word (DOCX) (beta)", None, None);

    let notes = root.path().join("notes.RTFD");
    fs::create_dir(&notes).unwrap();
    fs::write(notes.join("TXT.rtf"), "{\\rtf1 hi}").unwrap();
    let slashed = PathBuf::from(format!("{}/", notes.display()));

    for selected in [&notes, &slashed] {
        let _ = fs::remove_file(&log);
        let output = run_quick_action(&workflow, &bin, &[selected]);
        assert!(output.status.success());
        let recorded = fs::read_to_string(&log).expect("read log");
        assert!(
            recorded.contains(&format!(
                "[convert][--to][docx][--skip-existing][--][{}]",
                selected.display()
            )),
            "{recorded}"
        );
    }
}

fn bundled_cli(workflow: &Path, root: &Path, log: &Path) -> PathBuf {
    let dir = root.join("My Apps/Iqleb.app/Contents/MacOS");
    fs::create_dir_all(&dir).unwrap();
    let cli = dir.join("iqleb");
    write_executable(
        &cli,
        &format!(
            "#!/usr/bin/env bash\nif [ \"$1\" = convert ]; then printf 'BUNDLED\\n' >> '{}'; fi\n",
            log.display()
        ),
    );
    fs::write(
        workflow.join("Contents/Resources/iqleb-cli-path"),
        format!("{}\n", cli.display()),
    )
    .unwrap();
    cli
}

fn run_installed_menu(workflow: &Path, bin: &Path, selected: &Path) -> std::process::Output {
    Command::new("bash")
        .arg(workflow.join("Contents/Resources/iqleb-quick-action.sh"))
        .arg(selected)
        .env_clear()
        .env("HOME", bin)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .output()
        .expect("run iqleb-quick-action.sh")
}

#[test]
fn quick_action_prefers_the_recorded_cli_over_path_but_not_over_iqleb_cli() {
    let (_staged, workflow) = staged_workflow();
    let root = tempfile::tempdir().expect("tempdir");
    let bin = root.path().join("bin");
    let log = root.path().join("calls.log");
    write_recording_stubs(&bin, &log, "JSON", None, None);
    bundled_cli(&workflow, root.path(), &log);
    let csv = root.path().join("table.csv");
    fs::write(&csv, "a\n1\n").unwrap();

    assert!(run_installed_menu(&workflow, &bin, &csv).status.success());
    let recorded = fs::read_to_string(&log).expect("read log");
    assert!(recorded.contains("BUNDLED"), "{recorded}");
    assert!(!recorded.contains("IQLEB\t"), "{recorded}");

    fs::remove_file(&log).unwrap();
    assert!(run_quick_action(&workflow, &bin, &[&csv]).status.success());
    let overridden = fs::read_to_string(&log).expect("read log");
    assert!(overridden.contains("IQLEB\t"), "{overridden}");
    assert!(!overridden.contains("BUNDLED"), "{overridden}");
}

#[test]
fn quick_action_says_iqleb_moved_when_the_recorded_cli_is_gone_and_no_other_is_left() {
    let (_staged, workflow) = staged_workflow();
    let root = tempfile::tempdir().expect("tempdir");
    let bin = root.path().join("bin");
    let log = root.path().join("calls.log");
    write_recording_stubs(&bin, &log, "JSON", None, None);
    fs::remove_file(bundled_cli(&workflow, root.path(), &log)).unwrap();
    let csv = root.path().join("table.csv");
    fs::write(&csv, "a\n1\n").unwrap();

    assert!(run_installed_menu(&workflow, &bin, &csv).status.success());
    let fallback = fs::read_to_string(&log).expect("read log");
    assert!(fallback.contains("IQLEB\t"), "{fallback}");

    fs::remove_file(&log).unwrap();
    fs::remove_file(bin.join("iqleb")).unwrap();
    if Path::new("/usr/bin/iqleb").exists() || cli_installed_at_a_fixed_path() {
        return;
    }
    assert!(!run_installed_menu(&workflow, &bin, &csv).status.success());
    let gone = fs::read_to_string(&log).expect("read log");
    assert!(gone.contains(MOVED_ALERT), "{gone}");
}

#[test]
fn quick_action_handles_directories_dotfiles_unsupported_mixed_disjoint_and_cancel() {
    let (_staged, workflow) = staged_workflow();
    let root = tempfile::tempdir().expect("tempdir");
    let bin = root.path().join("bin");

    let unsupported = root.path().join("note.xyzunknown");
    let dotfile = root.path().join(".csv");
    let folder = root.path().join("exports.csv");
    let csv = root.path().join("table.csv");
    let font = root.path().join("font.ttf");
    fs::write(&unsupported, "x").unwrap();
    fs::write(&dotfile, "a\n1\n").unwrap();
    fs::create_dir(&folder).unwrap();
    fs::write(&csv, "a\n1\n").unwrap();
    fs::write(&font, "t").unwrap();

    let log_dir = root.path().join("dir.log");
    write_recording_stubs(&bin, &log_dir, "JSON", None, None);
    let out_dir = run_quick_action(&workflow, &bin, &[&folder]);
    assert!(out_dir.status.success());
    let r_dir = fs::read_to_string(&log_dir).unwrap();
    assert!(!r_dir.contains("IQLEB\t"), "{r_dir}");
    assert!(
        r_dir.contains("Unsupported file type: exports.csv"),
        "{r_dir}"
    );

    let log_dot = root.path().join("dot.log");
    write_recording_stubs(&bin, &log_dot, "JSON", None, None);
    let out_dot = run_quick_action(&workflow, &bin, &[&dotfile]);
    assert!(out_dot.status.success());
    let r_dot = fs::read_to_string(&log_dot).unwrap();
    assert!(!r_dot.contains("IQLEB\t"), "{r_dot}");
    assert!(r_dot.contains("Unsupported file type: .csv"), "{r_dot}");

    let log1 = root.path().join("unsupported.log");
    write_recording_stubs(&bin, &log1, "JSON", None, None);
    let out1 = run_quick_action(&workflow, &bin, &[&unsupported]);
    assert!(out1.status.success());
    let r1 = fs::read_to_string(&log1).unwrap();
    assert!(!r1.contains("IQLEB\t"), "{r1}");
    assert!(
        r1.contains("ALERT\tConvert with Iqleb\tUnsupported file type"),
        "{r1}"
    );

    let log2 = root.path().join("mixed.log");
    write_recording_stubs(&bin, &log2, "JSON", None, None);
    let out2 = run_quick_action(&workflow, &bin, &[&csv, &unsupported, &folder]);
    assert!(out2.status.success());
    let r2 = fs::read_to_string(&log2).unwrap();
    assert!(r2.contains(&format!("[--][{}]", csv.display())), "{r2}");
    assert!(r2.contains("2 unsupported skipped"), "{r2}");
    assert!(!r2.contains("NOTIFY\t"), "{r2}");

    let log3 = root.path().join("disjoint.log");
    write_recording_stubs(&bin, &log3, "JSON", None, None);
    let out3 = run_quick_action(&workflow, &bin, &[&csv, &font]);
    assert!(out3.status.success());
    let r3 = fs::read_to_string(&log3).unwrap();
    assert!(!r3.contains("IQLEB\t"), "{r3}");
    assert!(r3.contains(NO_COMMON_TARGET), "{r3}");

    let log4 = root.path().join("cancel.log");
    write_recording_stubs(&bin, &log4, "", None, None);
    let out4 = run_quick_action(&workflow, &bin, &[&csv]);
    assert!(out4.status.success());
    let r4 = fs::read_to_string(&log4).unwrap();
    assert!(!r4.contains("IQLEB\t"), "{r4}");
    assert!(!r4.contains("ALERT\t"), "{r4}");
}

#[test]
fn quick_action_orders_targets_canonically_and_surfaces_osascript_or_cli_errors() {
    let (_staged, workflow) = staged_workflow();
    let root = tempfile::tempdir().expect("tempdir");
    let bin = root.path().join("bin");
    let tsv = root.path().join("table.tsv");
    fs::write(&tsv, "a\tb\n1\t2\n").unwrap();

    let order_log = root.path().join("order.log");
    write_recording_stubs(&bin, &order_log, "CSV", None, None);
    let out_order = run_quick_action(&workflow, &bin, &[&tsv]);
    assert!(out_order.status.success());
    let r_order = fs::read_to_string(&order_log).unwrap();
    let csv_pos = r_order.find("[CSV]").expect("CSV choice");
    let pdf_pos = r_order.find("[PDF (beta)]").expect("PDF (beta) choice");
    assert!(csv_pos < pdf_pos, "{r_order}");

    let err_bin = root.path().join("err_bin");
    let err_log = root.path().join("err.log");
    fs::create_dir_all(&err_bin).unwrap();
    write_executable(
        &err_bin.join("osascript"),
        &format!(
            "#!/usr/bin/env bash\nscript=\"$(cat)\"\nif printf '%s' \"$script\" | grep -q 'choose from list'; then echo 'TCC denied' >&2; exit 1; fi\nprintf 'ALERT\\t%s\\t%s\\n' \"$2\" \"$3\" >> '{}'\n",
            err_log.display()
        ),
    );
    write_executable(&err_bin.join("iqleb"), "#!/usr/bin/env bash\necho ok\n");
    let out_err = run_quick_action(&workflow, &err_bin, &[&tsv]);
    assert!(!out_err.status.success());
    let alert_text = fs::read_to_string(&err_log).unwrap();
    assert!(alert_text.contains("TCC denied"), "{alert_text}");

    let no_cli_bin = root.path().join("no_cli_bin");
    link_tools_without_osascript(&no_cli_bin);
    if !cli_installed_at_a_fixed_path() {
        let out_no_cli = Command::new("/bin/bash")
            .arg(workflow.join("Contents/Resources/iqleb-quick-action.sh"))
            .arg(&tsv)
            .env_clear()
            .env("HOME", &no_cli_bin)
            .env("PATH", &no_cli_bin)
            .output()
            .expect("run without cli");
        assert!(!out_no_cli.status.success());
        let said = String::from_utf8_lossy(&out_no_cli.stderr);
        assert!(said.contains("Could not find the iqleb CLI"), "{said}");
    }

    let no_osa_bin = root.path().join("no_osa_bin");
    link_tools_without_osascript(&no_osa_bin);
    write_executable(&no_osa_bin.join("iqleb"), "#!/usr/bin/env bash\necho ok\n");
    let out_no_osa = Command::new("/bin/bash")
        .arg(workflow.join("Contents/Resources/iqleb-quick-action.sh"))
        .arg(&tsv)
        .env_clear()
        .env("HOME", &no_osa_bin)
        .env("PATH", &no_osa_bin)
        .env("IQLEB_CLI", no_osa_bin.join("iqleb"))
        .output()
        .expect("run without osascript");
    assert!(!out_no_osa.status.success());
    let said = String::from_utf8_lossy(&out_no_osa.stderr);
    assert!(said.contains("osascript is unavailable"), "{said}");
}

#[test]
fn quick_action_maps_beta_label_and_matches_compound_extensions() {
    let (_staged, workflow) = staged_workflow();
    let root = tempfile::tempdir().expect("tempdir");
    let bin = root.path().join("bin");

    let csv = root.path().join("data.csv.gz");
    let tar = root.path().join("bundle.tar.gz");
    fs::write(&csv, "gz").unwrap();
    fs::write(&tar, "tz").unwrap();

    let log1 = root.path().join("beta.log");
    write_recording_stubs(&bin, &log1, "PDF (beta)", None, None);
    let out1 = run_quick_action(&workflow, &bin, &[&csv]);
    assert!(
        out1.status.success(),
        "{}",
        String::from_utf8_lossy(&out1.stderr)
    );
    let r1 = fs::read_to_string(&log1).unwrap();
    assert!(r1.contains("[PDF (beta)]"), "{r1}");
    assert!(
        r1.contains(&format!(
            "[convert][--to][pdf][--skip-existing][--][{}]",
            csv.display()
        )),
        "{r1}"
    );

    let log2 = root.path().join("compound.log");
    write_recording_stubs(&bin, &log2, "ZIP", None, None);
    let out2 = run_quick_action(&workflow, &bin, &[&tar]);
    assert!(
        out2.status.success(),
        "{}",
        String::from_utf8_lossy(&out2.stderr)
    );
    let r2 = fs::read_to_string(&log2).unwrap();
    assert!(
        r2.contains(&format!(
            "[convert][--to][zip][--skip-existing][--][{}]",
            tar.display()
        )),
        "{r2}"
    );
}
