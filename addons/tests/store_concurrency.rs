use iqleb_addons::{Status, Store};
use iqleb_formats::addon_route;

use crate::common::{install, manifest, store};

#[test]
fn stores_that_change_the_lock_file_at_once_lose_nothing() {
    let (home, store) = store();
    let ids: Vec<String> = (0..8).map(|n| format!("addon-{n}")).collect();
    for id in &ids {
        install(&store, id, &manifest(id));
    }
    std::thread::scope(|scope| {
        for id in &ids {
            let root = home.path().join("iqleb");
            scope.spawn(move || {
                let store = Store::at(root);
                for _ in 0..10 {
                    store.enable(&store.show(id).unwrap(), None).unwrap();
                    store.prefer(id, "heic", "png").unwrap();
                    store.disable(id).unwrap();
                }
                store.enable(&store.show(id).unwrap(), None).unwrap();
            });
        }
        scope.spawn(|| {
            let reader = Store::at(home.path().join("iqleb"));
            for _ in 0..200 {
                assert!(reader.is_on().unwrap());
                let _ = reader.resolve(addon_route("heic", "png").unwrap());
            }
        });
    });
    let sheets = store.list().unwrap();
    assert_eq!(sheets.len(), ids.len());
    assert!(sheets.iter().all(|sheet| sheet.status == Status::Enabled));
}

#[test]
fn a_reader_never_fails_because_the_lock_file_is_replaced() {
    let (home, store) = store();
    std::thread::scope(|scope| {
        let writer = scope.spawn(|| {
            for turn in 0..400 {
                store.set_on(turn % 2 == 0).unwrap();
            }
        });
        let reader = Store::at(home.path().join("iqleb"));
        while !writer.is_finished() {
            reader.is_on().unwrap();
        }
    });
}
