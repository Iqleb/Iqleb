use std::sync::atomic::Ordering;
use std::time::Duration;

use iqleb_addon_runner::{Event, Failure, Finished, Note, Task};

use crate::common::{after, greeted, is_running, Fake, Unprotected, HELLO};

const DONE: &str = "write out.png 10\nsay 1 {\"type\":\"done\"}";

fn refused(script: &str, code: &str) {
    refused_with(Fake::new(script), code);
}

fn refused_with(fake: Fake, code: &str) {
    let sandbox = Unprotected::default();
    let (result, _) = fake.run_in(&sandbox, &|| false);
    let Err(failure) = result else {
        panic!("it finished instead of {code}");
    };
    assert_eq!(failure.code(), code, "{failure:?}");
    assert_eq!(fake.left_behind(), 0);
    assert!(!is_running(sandbox.started.load(Ordering::Relaxed)));
}

fn quick(script: &str, change: impl FnOnce(&mut iqleb_addon_runner::Limits)) -> Fake {
    let mut fake = Fake::new(script);
    change(&mut fake.limits);
    fake
}

#[test]
fn a_good_addon_leaves_one_file_in_a_folder_that_goes_with_the_result() {
    let steps = [
        r#"say 1 {"type":"progress","fraction":0.5}"#,
        r#"say 1 {"type":"note","code":"metadata-dropped","text":"GPS"}"#,
        "write out.png 10",
        DONE,
    ];
    let fake = Fake::new(&greeted(&steps.join("\n")));
    let (result, events) = fake.run_in(&Unprotected::default(), &|| false);
    let Ok(Finished::Converted(staging)) = result else {
        panic!();
    };
    assert_eq!(std::fs::read(staging.output()).unwrap(), b"xxxxxxxxxx");
    let note = Note {
        code: "metadata-dropped",
        text: Some("GPS".to_string()),
    };
    assert_eq!(
        events,
        [Event::Ready, Event::Progress(0.5), Event::Note(note)]
    );
    drop(staging);
    assert_eq!(fake.left_behind(), 0);
}

#[test]
fn an_addon_that_never_answers_hello_is_ended() {
    let hello = Duration::from_millis(300);
    refused_with(
        quick("hang", |limits| limits.hello = hello),
        "addon-timeout",
    );
}

#[test]
fn an_addon_that_hangs_is_ended_by_the_stall_limit() {
    let stall = Duration::from_millis(300);
    let script = greeted("hang");
    refused_with(
        quick(&script, |limits| limits.stall = stall),
        "addon-timeout",
    );
}

#[test]
fn messages_do_not_extend_the_time_of_the_whole_job() {
    let progress = "say 1 {\"type\":\"progress\",\"fraction\":0}\nsleep 50\n".repeat(200);
    let fake = quick(&greeted(&progress), |limits| {
        limits.job = Duration::from_millis(500);
    });
    refused_with(fake, "addon-timeout");
}

#[test]
fn a_growing_output_is_progress() {
    let writes: String = (1..8)
        .map(|n| format!("write out.png {}\nsleep 200\n", n * 9000))
        .collect();
    let fake = quick(&greeted(&format!("{writes}{DONE}")), |limits| {
        limits.stall = Duration::from_millis(900);
    });
    assert_eq!(fake.code(), "done");
}

#[test]
fn an_addon_that_does_not_exit_after_done_is_ended() {
    let exit = Duration::from_millis(300);
    let script = greeted(&format!("{DONE}\nhang"));
    refused_with(quick(&script, |limits| limits.exit = exit), "addon-timeout");
}

#[test]
fn a_crash_and_a_failure_status_are_named() {
    refused(&greeted("abort"), "addon-crashed");
    refused(&greeted("exit 0"), "addon-crashed");
    refused(&greeted(&format!("{DONE}\nexit 3")), "addon-crashed");
}

#[test]
fn a_wrong_hello_is_refused() {
    for hello in [
        r#"{"type":"hello","protocol":1,"id":"other","version":"1.0.0"}"#,
        r#"{"type":"hello","protocol":2,"id":"example-photo","version":"1.0.0"}"#,
        r#"{"type":"done"}"#,
    ] {
        refused(&format!("say 1 {hello}\nhang"), "addon-protocol");
    }
}

#[test]
fn a_flood_of_messages_or_one_endless_line_is_refused() {
    let flood = r#"say 100000 {"type":"progress","fraction":0}"#;
    refused(&greeted(flood), "addon-protocol");
    let line = format!("say 1 {}", "x".repeat(200_000));
    refused(&greeted(&line), "addon-protocol");
}

#[test]
fn too_many_bytes_or_files_are_refused_while_the_addon_runs() {
    refused(
        &greeted("write out.png 2000000\nhang"),
        "addon-output-rejected",
    );
    refused(&greeted("files 65\nhang"), "addon-output-rejected");
    refused(
        &greeted(&format!("files 65\n{DONE}")),
        "addon-output-rejected",
    );
}

#[test]
fn a_flood_of_error_text_is_cut_and_cleaned() {
    let error = r#"say 1 {"type":"error","code":"invalid-data","text":"bad"}"#;
    let fake = Fake::new(&greeted(&format!("warn 100000\n{error}")));
    let Err(Failure::Addon { note, errors }) = fake.run() else {
        panic!();
    };
    assert_eq!(note.code, "invalid-data");
    assert!(errors.len() <= 65_536 && errors.ends_with("line 99999 "));
    assert!(!errors.contains('\u{7}'));
}

#[test]
fn cancelling_ends_a_polite_and_a_stubborn_addon() {
    let polite = greeted("hear cancel\nsleep 300\nwrite ../../left 1\nexit 0");
    for (script, left) in [
        (polite, true),
        (greeted("hang"), false),
        ("hang".to_string(), false),
    ] {
        let fake = quick(&script, |limits| limits.exit = Duration::from_millis(1500));
        let sandbox = Unprotected::default();
        let (result, _) = fake.run_in(&sandbox, &after(15));
        assert!(matches!(result, Err(Failure::Cancelled)));
        assert_eq!(fake.home.path().join("left").exists(), left);
        assert_eq!(fake.left_behind(), 0);
        assert!(!is_running(sandbox.started.load(Ordering::Relaxed)));
    }
}

#[test]
fn a_job_that_is_cancelled_before_it_starts_starts_nothing() {
    let sandbox = Unprotected::default();
    let fake = Fake::new("hang");
    let (result, _) = fake.run_in(&sandbox, &|| true);
    assert!(matches!(result, Err(Failure::Cancelled)));
    assert_eq!(sandbox.started.load(Ordering::Relaxed), 0);
}

#[test]
fn an_inspection_gives_its_streams() {
    let inspected =
        r#"{"type":"inspected","container":"HEIF","streams":[{"kind":"image","width":4}]}"#;
    let mut fake = Fake::new(&format!(
        "hear hello\n{HELLO}\nhear inspect\nsay 1 {inspected}"
    ));
    fake.task = Task::Inspect;
    let Ok(Finished::Inspected { container, streams }) = fake.run() else {
        panic!();
    };
    assert_eq!((container.as_str(), streams[0].width), ("HEIF", Some(4)));
}

#[test]
fn a_folder_in_the_working_folder_is_refused() {
    refused(&greeted("folder hidden\nhang"), "addon-output-rejected");
}

#[test]
fn a_file_that_vanishes_while_it_is_measured_is_no_failure() {
    assert_eq!(
        Fake::new(&greeted(&format!("churn 1500\n{DONE}"))).code(),
        "done"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_full_disk_ends_the_job_and_leaves_nothing() {
    refused(&greeted("write /dev/full 10"), "addon-crashed");
}

#[test]
fn a_missing_input_or_working_folder_is_named_before_anything_runs() {
    for (gone, code) in [("in.heic", "read-failed"), ("work", "write-failed")] {
        let fake = Fake::new("hang");
        let kept = fake.home.path().join("kept");
        std::fs::rename(fake.home.path().join(gone), kept).unwrap();
        let sandbox = Unprotected::default();
        let (result, _) = fake.run_in(&sandbox, &|| false);
        assert!(matches!(&result, Err(failure) if failure.code() == code));
        assert_eq!(sandbox.started.load(Ordering::Relaxed), 0);
    }
}

#[cfg(unix)]
#[test]
fn an_input_that_cannot_be_opened_is_not_blamed_on_the_addon() {
    let fake = Fake::new("hang");
    let input = fake.home.path().join("in.heic");
    std::fs::remove_file(&input).unwrap();
    let _socket = std::os::unix::net::UnixListener::bind(&input).unwrap();
    let sandbox = Unprotected::default();
    let (result, _) = fake.run_in(&sandbox, &|| false);
    assert!(matches!(&result, Err(failure) if failure.code() == "read-failed"));
    assert_eq!(sandbox.started.load(Ordering::Relaxed), 0);
}

#[test]
fn messages_are_progress() {
    let progress = "say 1 {\"type\":\"progress\",\"fraction\":0}\nsleep 200\n".repeat(8);
    let fake = quick(&greeted(&format!("{progress}{DONE}")), |limits| {
        limits.stall = Duration::from_millis(900);
    });
    assert_eq!(fake.code(), "done");
}

#[test]
fn the_end_of_its_input_tells_an_addon_to_leave() {
    assert_eq!(
        Fake::new(&greeted(&format!("{DONE}\nlisten"))).code(),
        "done"
    );
}

#[test]
fn a_cancel_after_the_last_message_still_counts() {
    let fake = Fake::new(&greeted(&format!("{DONE}\nsleep 1500")));
    let (result, _) = fake.run_in(&Unprotected::default(), &after(30));
    assert!(matches!(result, Err(Failure::Cancelled)));
    assert_eq!(fake.left_behind(), 0);
}

#[test]
fn the_output_is_judged_before_the_way_an_addon_ended() {
    refused(&greeted("files 65\nabort"), "addon-output-rejected");
    refused(
        &greeted("files 65\nsay 1 nonsense\nhang"),
        "addon-output-rejected",
    );
}

#[test]
fn a_large_empty_file_counts_with_its_length() {
    refused(&greeted("reserve 2000000\nhang"), "addon-output-rejected");
}

#[cfg(unix)]
#[test]
fn only_the_user_can_look_into_the_working_folder() {
    let fake = Fake::new(&greeted(&format!("write out.png 1\n{DONE}")));
    let Ok(Finished::Converted(staging)) = fake.run() else {
        panic!();
    };
    let mode = std::fs::metadata(staging.path()).unwrap().permissions();
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&mode) & 0o777,
        0o700
    );
}

#[cfg(target_os = "linux")]
#[test]
fn the_space_a_file_takes_counts_when_it_is_more_than_its_length() {
    let fake = quick(&greeted(&format!("write out.png 1\n{DONE}")), |limits| {
        limits.output = 2000;
    });
    refused_with(fake, "addon-output-rejected");
}

#[test]
fn a_locked_working_folder_is_still_removed() {
    for end in [r#"say 1 {"type":"done"}"#, "abort"] {
        let fake = Fake::new(&greeted(&format!("write out.png 1\nlock\n{end}")));
        drop(fake.run());
        assert_eq!(fake.left_behind(), 0);
    }
}

#[test]
fn an_inspection_creates_no_file() {
    let inspected = r#"{"type":"inspected","container":"HEIF","streams":[]}"#;
    let mut fake = Fake::new(&format!(
        "hear hello\n{HELLO}\nhear inspect\nwrite extra 1\nsay 1 {inspected}"
    ));
    fake.task = Task::Inspect;
    refused_with(fake, "addon-output-rejected");
}

#[test]
fn done_without_an_output_file_or_with_a_second_name_for_it_is_refused() {
    let done = r#"say 1 {"type":"done"}"#;
    refused(&greeted(done), "addon-output-rejected");
    refused(
        &greeted(&format!("write other.png 1\n{done}")),
        "addon-output-rejected",
    );
    #[cfg(unix)]
    {
        let script = format!("write out.png 1\nsecond-name other.png\n{done}");
        refused(&greeted(&script), "addon-output-rejected");
    }
}

#[test]
fn error_text_that_is_not_text_stays_within_its_bound() {
    let fake = Fake::new(&greeted("garbage 200000\nabort"));
    let Err(Failure::Core { errors, .. }) = fake.run() else {
        panic!();
    };
    assert!(
        (65_530..=65_536).contains(&errors.len()),
        "{}",
        errors.len()
    );
}

#[test]
fn cancelling_ends_at_once_when_the_output_is_too_large() {
    let fake = quick(
        &greeted("files 60\nhear cancel\nwrite more 2000000\nsleep 3000\nwrite ../../late 1\nhang"),
        |limits| {
            limits.exit = Duration::from_secs(20);
        },
    );
    let (result, _) = fake.run_in(&Unprotected::default(), &after(15));
    assert!(matches!(result, Err(Failure::Cancelled)));
    assert!(!fake.home.path().join("late").exists());
}
