#![cfg(target_os = "linux")]

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use crate::addon_conversion::Home;

pub fn wait_for(mut found: impl FnMut() -> bool) {
    for _ in 0..12_000 {
        if found() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("it did not happen");
}

fn is_working(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|mut entries| {
        entries.any(|entry| {
            let name = entry.unwrap().file_name();
            name.to_string_lossy().starts_with(".iqleb-addon-")
        })
    })
}

pub fn interrupt(running: &Child) {
    let sent = Command::new("kill")
        .args(["-INT", &running.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
}

#[test]
fn a_second_interrupt_leaves_no_working_folder() {
    let home = Home::new("hang");
    let out = home.at("out");
    let mut running = home
        .command(&[
            "convert",
            "photo.heic",
            "--to",
            "png",
            "--output-dir",
            "out",
        ])
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    wait_for(|| is_working(&out));
    interrupt(&running);
    std::thread::sleep(Duration::from_millis(300));
    interrupt(&running);
    assert_eq!(running.wait().unwrap().code(), Some(130));
    assert!(!out.exists());
}

#[test]
fn an_interrupted_inspection_is_cancelled_and_leaves_nothing() {
    let home = Home::new("hang");
    let temporary = home.at("tmp");
    std::fs::create_dir(&temporary).unwrap();
    let mut running = home
        .command(&["inspect", "photo.heic"])
        .env("TMPDIR", &temporary)
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    wait_for(|| is_working(&temporary));
    interrupt(&running);
    assert_eq!(running.wait().unwrap().code(), Some(130));
    assert_eq!(std::fs::read_dir(&temporary).unwrap().count(), 0);
}
