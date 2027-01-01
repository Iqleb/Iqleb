use super::*;
use std::cell::Cell;
use std::io::ErrorKind;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

const ALL_PAUSES: Duration = Duration::from_millis(1 + 4 + 16 + 64);

fn denied_then(mut denials: u32, kind: Option<ErrorKind>) -> impl FnMut() -> std::io::Result<()> {
    move || {
        if denials > 0 {
            denials -= 1;
            return Err(ErrorKind::PermissionDenied.into());
        }
        kind.map_or(Ok(()), |kind| Err(kind.into()))
    }
}

#[test]
fn a_folder_another_run_is_still_removing_is_probed_again_until_it_is_gone() {
    let mut pauses = Vec::new();
    let error = outlast_removal(denied_then(2, Some(ErrorKind::NotFound)), |pause| {
        pauses.push(pause)
    })
    .unwrap_err();
    assert_eq!(error.kind(), ErrorKind::NotFound);
    assert_eq!(pauses, [1, 4]);
}

#[test]
fn a_folder_that_stays_denied_is_reported_as_denied_after_four_pauses() {
    let mut pauses = Vec::new();
    let error =
        outlast_removal(denied_then(u32::MAX, None), |pause| pauses.push(pause)).unwrap_err();
    assert_eq!(error.kind(), ErrorKind::PermissionDenied);
    assert_eq!(pauses, [1, 4, 16, 64]);
}

#[test]
fn a_removal_that_ends_during_the_last_pause_is_noticed() {
    let waited = Cell::new(Duration::ZERO);
    outlast_removal(
        || match waited.get() {
            ALL_PAUSES => Ok(()),
            _ => Err(ErrorKind::PermissionDenied.into()),
        },
        |pause| waited.set(waited.get() + Duration::from_millis(pause)),
    )
    .unwrap();
}

#[test]
fn a_probe_that_is_not_denied_is_never_repeated() {
    let mut pauses = 0;
    outlast_removal(denied_then(0, None), |_| pauses += 1).unwrap();
    let error =
        outlast_removal(denied_then(0, Some(ErrorKind::NotFound)), |_| pauses += 1).unwrap_err();
    assert_eq!((error.kind(), pauses), (ErrorKind::NotFound, 0));
}

fn first_failure_during_a_removal(
    out: &Path,
    rounds: u32,
    attempt: impl Fn(u32) -> Result<(), String>,
) -> Option<String> {
    let busy = AtomicBool::new(true);
    let go = AtomicU32::new(0);
    let done = AtomicU32::new(0);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let mut seen = 0;
            while busy.load(Ordering::Relaxed) {
                if go.load(Ordering::Acquire) != seen {
                    seen += 1;
                    let _ = std::fs::remove_dir(out);
                    done.store(seen, Ordering::Release);
                }
            }
        });
        let failure = (1..=rounds).find_map(|round| {
            let _ = std::fs::create_dir_all(out);
            let started = Instant::now();
            go.store(round, Ordering::Release);
            let mut outcome = attempt(round);
            let outlasted = started.elapsed() >= ALL_PAUSES
                && matches!(&outcome, Err(error) if error.ends_with("(os error 5)"));
            while done.load(Ordering::Acquire) != round {
                std::hint::spin_loop();
            }
            if outlasted {
                outcome = attempt(round);
            }
            let _ = std::fs::remove_dir(out.join("sub"));
            let _ = std::fs::remove_dir(out);
            outcome.err().map(|error| format!("round {round}: {error}"))
        });
        busy.store(false, Ordering::Relaxed);
        failure
    })
}

#[test]
fn a_requested_folder_removed_by_another_thread_is_never_reported_as_a_link_escape() {
    let root = tempfile::tempdir().unwrap();
    let out = root.path().join("out");
    let output = out.join("sub").join("a.csv");
    iqleb_core::allow_recreate(&out);
    let failure = first_failure_during_a_removal(&out, 5000, |round| {
        for _ in 0..round % 64 {
            std::hint::spin_loop();
        }
        contained_output_dir(&output, &out)
    });
    assert_eq!(failure, None);
}

#[test]
fn a_folder_inside_a_parent_another_thread_is_still_removing_is_created_once_the_removal_ends() {
    let root = tempfile::tempdir().unwrap();
    let out = root.path().join("out");
    let sub = out.join("sub");
    let failure = first_failure_during_a_removal(&out, 10000, |_| create_output_dir(&sub));
    assert_eq!(failure, None);
}

#[test]
fn a_parent_recreated_after_its_removal_is_recorded_for_cleanup() {
    let root = tempfile::tempdir().unwrap();
    let out = root.path().join("out");
    let mut created = Vec::new();
    recreate_parent(&out.join("sub"), &mut created);
    assert!(out.is_dir());
    assert_eq!(created, [out]);
}

#[test]
fn a_parent_that_still_exists_is_not_recorded_for_cleanup() {
    let root = tempfile::tempdir().unwrap();
    let mut created = Vec::new();
    recreate_parent(&root.path().join("sub"), &mut created);
    recreate_parent(Path::new("sub"), &mut created);
    assert!(created.is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn an_invalid_argument_answer_is_probed_again_while_a_removal_ends() {
    let mut pauses = Vec::new();
    let mut answers = [ErrorKind::InvalidInput, ErrorKind::NotFound].into_iter();
    let error = outlast_removal(
        || Err::<(), _>(std::io::Error::from(answers.next().unwrap())),
        |pause| pauses.push(pause),
    )
    .unwrap_err();
    assert_eq!((error.kind(), pauses), (ErrorKind::NotFound, vec![1]));
}
