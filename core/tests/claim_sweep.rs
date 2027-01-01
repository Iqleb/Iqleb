use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use iqleb_core::{create_staged, remove_live_claims, ClaimedFile};

fn names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn no_claim_survives_a_sweep_and_none_can_be_created_after_it() {
    let dir = tempfile::tempdir().unwrap();
    std::mem::forget(ClaimedFile::reserve(&dir.path().join(".held-reserve.iqleb-tmp")).unwrap());
    let stop = Arc::new(AtomicBool::new(false));
    let workers: Vec<_> = (0..32)
        .map(|worker| {
            let root = dir.path().to_path_buf();
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                let mut created = 0u32;
                while !stop.load(Ordering::Relaxed) || created < 50 {
                    created += 1;
                    let path = root.join(format!(".{worker}-{created}.iqleb-tmp"));
                    match ClaimedFile::create(&path) {
                        Ok(claim) if worker % 8 == 0 => std::mem::forget(claim),
                        Ok(claim) => drop(claim),
                        Err(_) => break,
                    }
                }
            })
        })
        .collect();

    let deadline = Instant::now() + Duration::from_secs(10);
    while names(dir.path()).len() < 20 {
        assert!(Instant::now() < deadline, "workers created nothing");
        std::thread::yield_now();
    }
    remove_live_claims();
    let at_sweep = names(dir.path());
    stop.store(true, Ordering::Relaxed);
    for worker in workers {
        worker.join().unwrap();
    }

    assert_eq!(at_sweep, Vec::<String>::new());
    assert_eq!(names(dir.path()), Vec::<String>::new());
    for (index, attempt) in [
        ClaimedFile::create(&dir.path().join(".late-create.iqleb-tmp")).map(drop),
        ClaimedFile::reserve(&dir.path().join(".late-reserve.iqleb-tmp")).map(drop),
        create_staged(&dir.path().join(".late-staged.iqleb-tmp")).map(drop),
    ]
    .into_iter()
    .enumerate()
    {
        let error = attempt.expect_err(&format!("attempt {index} created a file after the sweep"));
        assert!(error.to_string().contains("interrupted"), "{error}");
    }
    assert_eq!(names(dir.path()), Vec::<String>::new());
}

#[test]
fn every_staged_writer_creates_its_file_through_the_gate() {
    for writer in ["parquet", "text", "xlsx", "arrow_ipc"] {
        let source = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src/write")
                .join(format!("{writer}.rs")),
        )
        .unwrap();
        assert!(source.contains("create_staged(dest.path)"), "{writer}");
        assert!(!source.contains("File::create(dest.path)"), "{writer}");
    }
}

#[test]
fn the_archive_pipeline_stages_its_output_through_the_claim_gate() {
    let source = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/archive/pipeline.rs"),
    )
    .unwrap();
    assert!(source.contains("TempOutput::reserve(output)"));
    assert!(!source.contains("File::create(output)"));
}
