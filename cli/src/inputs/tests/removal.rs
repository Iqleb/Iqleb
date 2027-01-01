use super::super::created_dirs::remove_registered_dirs;
use std::sync::{Barrier, Mutex};

#[test]
fn every_caller_returns_only_after_the_registered_folders_are_gone() {
    for round in 0..300 {
        let root = tempfile::tempdir().unwrap();
        let outer = root.path().join("nested");
        let inner = outer.join("out");
        std::fs::create_dir_all(&inner).unwrap();
        let registry = Mutex::new(vec![outer.clone(), inner]);
        let barrier = Barrier::new(2);
        std::thread::scope(|scope| {
            for _ in 0..2 {
                scope.spawn(|| {
                    barrier.wait();
                    remove_registered_dirs(&registry);
                    assert!(!outer.exists(), "round {round}");
                });
            }
        });
    }
}
