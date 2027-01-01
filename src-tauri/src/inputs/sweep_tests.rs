use super::*;

pub(super) fn age(path: &Path) {
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(60))
        .unwrap();
}

#[test]
fn eight_conversions_racing_into_one_folder_all_keep_their_staging_file() {
    const WORKERS: usize = 8;
    const CONVERSIONS: usize = 2;
    for _ in 0..10 {
        let dir = tempfile::tempdir().unwrap();
        let inputs: Vec<PathBuf> = (0..WORKERS)
            .map(|worker| {
                let input = dir.path().join(format!("data{worker}.csv"));
                std::fs::write(&input, "value\n17\n").unwrap();
                input
            })
            .collect();
        let barrier = std::sync::Barrier::new(WORKERS);
        std::thread::scope(|scope| {
            for input in &inputs {
                let barrier = &barrier;
                scope.spawn(move || {
                    barrier.wait();
                    for _ in 0..CONVERSIONS {
                        let output = unique_output_path(input, OutputFormat::Parquet).unwrap();
                        iqleb_core::convert(input, output.path(), &Default::default(), |_| {})
                            .unwrap();
                    }
                });
            }
        });
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            WORKERS * (1 + CONVERSIONS)
        );
    }
}

#[test]
fn a_plan_keeps_a_staging_file_another_process_wrote_moments_ago() {
    let dir = tempfile::tempdir().unwrap();
    let staged = dir.path().join(".1f-0-2a.iqleb-tmp");
    std::fs::write(&staged, b"in flight").unwrap();
    drop(unique_output_path(&dir.path().join("data.csv"), OutputFormat::Parquet).unwrap());
    assert!(staged.is_file());
}

#[test]
fn a_plan_keeps_a_staging_file_a_live_claim_of_this_process_released() {
    let dir = tempfile::tempdir().unwrap();
    let staged = ClaimedFile::create(&dir.path().join(".1f-0-2b.iqleb-tmp")).unwrap();
    staged.unhold();
    age(staged.path());
    drop(unique_output_path(&dir.path().join("data.csv"), OutputFormat::Parquet).unwrap());
    assert!(staged.path().is_file());
}
