use std::time::Duration;

use iqleb_addon_runner::{Failure, Finished};
use serde_json::json;

use crate::common::{after, greeted, Fake, Unprotected};

const DONE: &str = r#"say 1 {"type":"done"}"#;
pub const INVALID: &str = r#"say 1 {"type":"error","code":"invalid-data"}"#;

pub fn run(steps: &[&str]) -> String {
    format!("say 1 {}", json!({ "type": "run", "args": steps }))
}

fn failure(fake: &Fake) -> Failure {
    let result = fake.run_in(&Unprotected::default(), &|| false).0;
    assert_eq!(fake.left_behind(), 0);
    result.err().unwrap()
}

#[test]
fn an_addon_converts_with_the_program_it_may_use() {
    let first = run(&["print working", "write part 4"]);
    let script = greeted(&format!(
        "{first}\nhear ran\n{}\nhear ran\n{DONE}",
        run(&["write out.png 5"])
    ));
    let fake = Fake::with_program(&script);
    let Ok(Finished::Converted(staging)) = fake.run() else {
        panic!();
    };
    assert_eq!(std::fs::read(staging.output()).unwrap(), b"xxxxx");
}

#[test]
fn the_answer_has_the_exit_status_and_the_end_of_what_the_program_said() {
    let steps = run(&["print one\u{7}two", "warn 2000", "exit 7"]);
    let fake = Fake::with_program(&greeted(&format!("{steps}\ntell\n{INVALID}")));
    let Failure::Addon { errors, .. } = failure(&fake) else {
        panic!();
    };
    let answer: serde_json::Value = serde_json::from_str(errors.trim()).unwrap();
    assert_eq!(answer["type"], "ran");
    assert_eq!(answer["run"], 1);
    assert_eq!(answer["exit"], 7);
    assert_eq!(answer["output"], "one two\n");
    let told = answer["errors"].as_str().unwrap();
    assert_eq!(told.len(), 8192);
    assert!(told.ends_with("line 1999 \n"));
}

#[cfg(unix)]
#[test]
fn a_program_that_is_killed_has_no_exit_status() {
    let fake = Fake::with_program(&greeted(&format!("{}\ntell\n{INVALID}", run(&["abort"]))));
    let Failure::Addon { errors, .. } = failure(&fake) else {
        panic!();
    };
    assert!(errors.contains(r#""exit":null"#), "{errors}");
}

#[test]
fn an_argument_outside_the_working_folder_ends_the_job() {
    for argument in ["/etc/passwd", "../x", "..", "a\\b", "-i/etc/passwd", "a\0b"] {
        let fake = Fake::with_program(&greeted(&format!("{}\nhang", run(&[argument]))));
        assert_eq!(failure(&fake).code(), "addon-protocol", "{argument}");
    }
}

#[test]
fn a_ninth_run_ends_the_job() {
    let once = format!("{}\nhear ran\n", run(&["print x"]));
    let fake = Fake::with_program(&greeted(&format!("{}{INVALID}", once.repeat(8))));
    assert_eq!(failure(&fake).code(), "invalid-data");
    let fake = Fake::with_program(&greeted(&format!("{}{INVALID}", once.repeat(9))));
    assert_eq!(failure(&fake).code(), "addon-protocol");
}

#[test]
fn a_second_run_before_the_answer_ends_the_job() {
    let step = run(&["hang"]);
    let fake = Fake::with_program(&greeted(&format!("{step}\n{step}\nhang")));
    assert_eq!(failure(&fake).code(), "addon-protocol");
}

#[test]
fn an_addon_that_does_not_wait_for_its_program_ends_the_job() {
    let fake = Fake::with_program(&greeted(&format!("{}\n{DONE}", run(&["print x"]))));
    assert_eq!(failure(&fake).code(), "addon-protocol");
}

#[test]
fn an_input_that_is_gone_is_not_blamed_on_the_program() {
    let step = run(&["print x"]);
    let fake = Fake::with_program(&greeted(&format!("remove ../../in.heic\n{step}\nhang")));
    assert_eq!(failure(&fake).code(), "read-failed");
}

#[test]
fn a_silent_program_runs_into_the_time_without_progress_and_a_busy_one_does_not() {
    let step = |program: &str| greeted(&format!("{}\nhear ran\n{INVALID}", run(&[program])));
    let mut fake = Fake::with_program(&step("hang"));
    fake.limits.stall = Duration::from_millis(1500);
    assert_eq!(failure(&fake).code(), "addon-timeout");
    let mut fake = Fake::with_program(&step("chatter 3000"));
    fake.limits.stall = Duration::from_millis(1500);
    assert_eq!(failure(&fake).code(), "invalid-data");
}

#[test]
fn the_time_for_the_job_includes_the_program() {
    let script = format!("{}\nhear ran\n{INVALID}", run(&["chatter 60000"]));
    let mut fake = Fake::with_program(&greeted(&script));
    fake.limits.job = Duration::from_secs(1);
    assert_eq!(failure(&fake).code(), "addon-timeout");
}

#[test]
fn a_program_ends_with_its_addon_and_on_cancel() {
    let fake = Fake::with_program(&greeted(&format!("{}\nexit 0", run(&["hang"]))));
    let sandbox = Unprotected::default();
    let result = fake.run_in(&sandbox, &|| false).0;
    assert_eq!(result.err().unwrap().code(), "addon-crashed");
    let started = sandbox.started.into_inner();
    assert!(!crate::common::is_running(started));

    let fake = Fake::with_program(&greeted(&format!("{}\nhang", run(&["hang"]))));
    let sandbox = Unprotected::default();
    let result = fake.run_in(&sandbox, &after(25)).0;
    assert!(matches!(result, Err(Failure::Cancelled)));
    assert!(!crate::common::is_running(sandbox.started.into_inner()));
}

#[test]
fn what_the_program_writes_counts() {
    let big = format!("{}\nhear ran\n{INVALID}", run(&["write big 2000000"]));
    let fake = Fake::with_program(&greeted(&big));
    assert_eq!(failure(&fake).code(), "addon-output-rejected");
}

#[test]
fn a_program_is_confirmed_by_its_version_and_its_hash() {
    let fake = Fake::with_program("");
    let found = fake.confirm(&Unprotected::default()).unwrap().unwrap();
    assert_eq!(found.version, "tool version 2.5.1 (built with cc 9.1)");
    assert_eq!(found.fingerprint.len(), 64);
    assert_eq!(fake.left_behind(), 0);
    let none = Fake::new("").confirm(&Unprotected::default()).unwrap();
    assert_eq!(none, None);
}

#[test]
fn the_version_is_the_first_line_however_much_follows() {
    let mut fake = Fake::with_program("");
    fake.enabled.manifest.program.as_mut().unwrap().version_args =
        vec!["print tool 2.5.1".into(), "say 3000 and more text".into()];
    let found = fake.confirm(&Unprotected::default()).unwrap().unwrap();
    assert_eq!(found.version, "tool 2.5.1");
}

#[test]
fn a_program_with_another_version_or_without_one_is_missing() {
    for said in [
        "print tool 1.9.9",
        "print tool 3.0",
        "print tool 3.0.0",
        "print tool N-118 (c) 2024\nprint built with 2.5",
        "exit 0",
        "hang",
        "print tool 2.5\nwrite note 5",
        "print tool 2.5\nexit 1",
    ] {
        let mut fake = Fake::with_program("");
        fake.enabled.manifest.program.as_mut().unwrap().version_args =
            said.lines().map(str::to_owned).collect();
        let failure = fake.confirm(&Unprotected::default()).unwrap_err();
        assert_eq!(failure.code(), "program-missing", "{said}");
        assert_eq!(fake.left_behind(), 0);
    }
}

#[test]
fn a_program_that_is_gone_is_missing() {
    let fake = Fake::with_program("");
    std::fs::remove_file(fake.enabled.program.as_ref().unwrap()).unwrap();
    let failure = fake.confirm(&Unprotected::default()).unwrap_err();
    assert_eq!(failure.code(), "program-missing");
}
