use std::time::Duration;

use super::stage_preview_tests::ONE_PIXEL_PNG;
use super::*;

static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn hold<T>(count: usize, work: impl FnOnce() -> T) -> T {
    match count {
        0 => work(),
        _ => THUMBNAILS.run(|| hold(count - 1, work)),
    }
}

fn finishes_within(held_count: usize, wait: Duration) -> bool {
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = tempfile::tempdir().expect("temp dir");
    let png = dir.path().join("one.png");
    std::fs::write(&png, ONE_PIXEL_PNG).expect("write input");
    let path = png.display().to_string();
    let (worker, in_time) = hold(held_count, || {
        let (done, finished) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let result = tauri::async_runtime::block_on(image_thumbnail(path, None));
            let _ = done.send(result.is_ok());
        });
        let in_time = finished.recv_timeout(wait) == Ok(true);
        (worker, in_time)
    });
    worker.join().expect("worker");
    in_time
}

#[test]
fn image_thumbnail_runs_while_one_thumbnail_permit_is_free() {
    assert!(finishes_within(3, Duration::from_secs(10)));
}

#[test]
fn image_thumbnail_waits_while_every_thumbnail_permit_is_held() {
    assert!(!finishes_within(4, Duration::from_millis(300)));
}
