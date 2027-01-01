#![cfg(unix)]

use iqleb_core::{remove_live_claims, ClaimedFile};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn leftovers(folders: &[tempfile::TempDir]) -> Vec<String> {
    folders
        .iter()
        .flat_map(|folder| {
            std::fs::read_dir(folder.path())
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        })
        .filter(|name| name.ends_with(".iqleb-tmp"))
        .collect()
}

fn publish(folder: &Path, name: &str) -> std::io::Result<()> {
    let claim = ClaimedFile::create(&folder.join(format!(".{name}.iqleb-tmp")))?;
    claim.rename(&folder.join(name))
}

#[test]
fn a_sweep_during_mode_probes_leaves_no_probe_behind() {
    let folders: Arc<Vec<tempfile::TempDir>> =
        Arc::new((0..4000).map(|_| tempfile::tempdir().unwrap()).collect());
    let next = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let workers: Vec<_> = (0..4)
        .map(|_| {
            let (folders, next, stop) = (folders.clone(), next.clone(), stop.clone());
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(folder) = folders.get(index) else {
                        break;
                    };
                    if publish(folder.path(), "out").is_err() {
                        break;
                    }
                }
            })
        })
        .collect();
    let deadline = Instant::now() + Duration::from_secs(10);
    while next.load(Ordering::Relaxed) < 200 {
        assert!(Instant::now() < deadline, "workers made no progress");
        std::thread::yield_now();
    }
    remove_live_claims();
    let at_sweep = leftovers(&folders);
    stop.store(true, Ordering::Relaxed);
    for worker in workers {
        worker.join().unwrap();
    }
    remove_live_claims();
    assert_eq!(at_sweep, Vec::<String>::new());
    assert_eq!(leftovers(&folders), Vec::<String>::new());
}
