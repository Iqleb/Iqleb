use super::*;
use std::sync::atomic::AtomicU64;

struct Volume(AtomicU64);

impl Volume {
    fn with(free: u64) -> Self {
        Self(AtomicU64::new(free))
    }

    fn free(&self) -> Option<u64> {
        Some(self.0.load(Ordering::SeqCst))
    }

    fn write(&self, bytes: u64) {
        self.0.fetch_sub(bytes, Ordering::SeqCst);
    }
}

type Outcome = Result<(Option<u64>, bool), &'static str>;

fn reserve(
    resources: &ResourceArbiter,
    volume: &Volume,
    needed: u64,
    cancellation: &ConversionCancellation,
) -> Outcome {
    resources
        .reserve_disk(Path::new("queued.zip"), needed, cancellation, || {
            volume.free()
        })
        .map(|(free, hold)| (free, hold.is_some()))
        .map_err(|error| error.kind())
}

fn hold<'a>(resources: &'a ResourceArbiter, volume: &Volume, needed: u64) -> DiskHold<'a> {
    resources
        .reserve_disk(
            Path::new("running.zip"),
            needed,
            &ConversionCancellation::new(),
            || volume.free(),
        )
        .unwrap()
        .1
        .unwrap()
}

fn queued_behind(free: u64, held: u64, needed: u64, release: impl FnOnce(&Volume)) -> Outcome {
    let resources = ResourceArbiter::new(2, FILE_FLOOR);
    let volume = Volume::with(free);
    let running = hold(&resources, &volume, held);
    let cancellation = ConversionCancellation::new();
    let (started_tx, started_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let outcome = std::thread::scope(|scope| {
        scope.spawn(|| {
            started_tx.send(()).unwrap();
            done_tx
                .send(reserve(&resources, &volume, needed, &cancellation))
                .unwrap();
        });
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(done_rx.recv_timeout(Duration::from_millis(100)).is_err());
        release(&volume);
        drop(running);
        done_rx.recv_timeout(Duration::from_secs(5)).unwrap()
    });
    assert_eq!(resources.state.lock().unwrap().disk_bytes, 0);
    outcome
}

#[test]
fn plans_that_do_not_fit_together_run_one_after_the_other() {
    assert_eq!(
        queued_behind(16, 12, 12, |volume| volume.write(3)),
        Ok((Some(13), true))
    );
}

#[test]
fn a_plan_that_no_longer_fits_gets_the_new_reading_and_no_reservation() {
    assert_eq!(
        queued_behind(16, 12, 12, |volume| volume.write(12)),
        Ok((Some(4), false))
    );
}

#[test]
fn a_plan_above_the_free_space_waits_while_another_conversion_holds_some() {
    assert_eq!(queued_behind(16, 12, 20, |_| {}), Ok((Some(16), false)));
}

#[test]
fn a_reading_that_another_conversion_overtook_is_taken_again() {
    let resources = ResourceArbiter::new(2, FILE_FLOOR);
    let running = Cell::new(Some(hold(&resources, &Volume::with(30), 12)));
    let readings = Cell::new(0);
    let (free, held) = resources
        .reserve_disk(
            Path::new("queued.zip"),
            18,
            &ConversionCancellation::new(),
            || {
                readings.set(readings.get() + 1);
                drop(running.take());
                if readings.get() == 1 {
                    running.set(Some(hold(&resources, &Volume::with(18), 12)));
                }
                Some(if readings.get() == 1 { 30 } else { 18 })
            },
        )
        .unwrap();
    assert_eq!((free, held.is_some(), readings.get()), (Some(18), true, 3));
}

#[test]
fn plans_that_fit_together_run_together() {
    let resources = ResourceArbiter::new(2, FILE_FLOOR);
    let volume = Volume::with(16);
    let _running = hold(&resources, &volume, 8);
    assert_eq!(
        reserve(&resources, &volume, 8, &ConversionCancellation::new()),
        Ok((Some(16), true))
    );
}

#[test]
fn an_unknown_free_space_neither_waits_nor_reserves() {
    let resources = ResourceArbiter::new(2, FILE_FLOOR);
    let _running = hold(&resources, &Volume::with(16), 16);
    let (free, held) = resources
        .reserve_disk(
            Path::new("a.zip"),
            8,
            &ConversionCancellation::new(),
            || None,
        )
        .unwrap();
    assert!(free.is_none() && held.is_none());
}

#[test]
fn a_cancelled_waiter_stops_instead_of_taking_the_released_space() {
    let resources = ResourceArbiter::new(2, FILE_FLOOR);
    let volume = Volume::with(16);
    let running = hold(&resources, &volume, 12);
    let cancellation = ConversionCancellation::new();
    let (done_tx, done_rx) = mpsc::channel();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            done_tx
                .send(reserve(&resources, &volume, 12, &cancellation))
                .unwrap();
        });
        assert!(done_rx.recv_timeout(Duration::from_millis(100)).is_err());
        cancellation.cancel();
        drop(running);
        assert_eq!(
            done_rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            Err("cancelled")
        );
    });
}

#[test]
fn a_blocked_progress_callback_ends_the_wait() {
    let resources = ResourceArbiter::new(2, FILE_FLOOR);
    let volume = Volume::with(16);
    let _running = hold(&resources, &volume, 12);
    let mut outcome = None;
    resources.progress(|()| {
        outcome = Some(std::thread::scope(|scope| {
            scope
                .spawn(|| reserve(&resources, &volume, 12, &ConversionCancellation::new()))
                .join()
                .unwrap()
        }));
    })(());
    assert_eq!(outcome, Some(Ok((Some(16), false))));
}

#[test]
fn a_failing_conversion_returns_its_reservation() {
    let resources = ResourceArbiter::new(2, FILE_FLOOR);
    let volume = Volume::with(16);
    let failed = std::panic::catch_unwind(|| {
        let _running = hold(&resources, &volume, 12);
        panic!("per-file failure");
    });
    assert!(failed.is_err());
    assert_eq!(resources.state.lock().unwrap().disk_bytes, 0);
}

fn reserves(needed: u64, available: u64) -> bool {
    reserve_disk(
        Path::new("second.zip"),
        needed,
        &ConversionCancellation::new(),
        || Some(available),
    )
    .unwrap()
    .1
    .is_some()
}

#[test]
fn a_conversion_without_process_resources_reserves_nothing() {
    assert!(!reserves(1, u64::MAX));
    let resources = ResourceArbiter::new(1, FILE_FLOOR);
    let _permit = acquire(&resources, "a.zip", OutputFormat::Tar).unwrap();
    assert!(!reserves(1, u64::MAX));
}

#[test]
fn archive_and_video_conversions_hold_their_plan_while_they_write() {
    let dir = tempfile::tempdir().unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for (fixture, to, extension, planned) in [
        (
            "../cli/tests/fixtures/book.fb2.zip",
            OutputFormat::Tar,
            "tar",
            222,
        ),
        (
            "tests/fixtures/video/mp4-h264-aac-renamed.m4v",
            OutputFormat::Mkv,
            "mkv",
            crate::video::planned_output_bytes(8_751),
        ),
    ] {
        let input = dir
            .path()
            .join("in")
            .with_extension(Path::new(fixture).extension().unwrap());
        std::fs::copy(root.join(fixture), &input).unwrap();
        let mut second = None;
        crate::convert(
            &input,
            &dir.path().join(format!("out.{extension}")),
            &crate::ConvertOptions {
                to,
                ..crate::ConvertOptions::default()
            },
            |_| {
                second.get_or_insert_with(|| (reserves(1, planned), reserves(1, u64::MAX)));
            },
        )
        .unwrap();
        assert_eq!(second, Some((false, true)), "{fixture}");
        assert!(!reserves(1, u64::MAX));
    }
}
