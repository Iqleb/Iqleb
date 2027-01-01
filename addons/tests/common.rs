use std::path::Path;

use iqleb_addons::{current_platform, Store};
use iqleb_formats::{hex, Sha256};
use serde_json::{json, Value};
use tempfile::TempDir;

pub fn hash(bytes: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(bytes);
    hex(&hash.finish())
}

pub const PROGRAM: &[u8] = b"the program";

pub fn manifest(id: &str) -> Value {
    json!({
        "manifest": 1, "id": id, "name": "Example", "publisher": "Nobody", "version": "1.0.0",
        "protocol": [1], "executable": { current_platform(): "run" },
        "files": { "run": hash(PROGRAM), "LICENSE": hash(b"free") },
        "routes": [{ "input": "heic", "output": "png" }, { "input": "aac", "output": "wav" }],
        "licence": "MIT", "licenceFile": "LICENSE", "patentNote": "None known.",
        "permissions": { "network": false }, "deterministic": true
    })
}

pub fn install(store: &Store, id: &str, manifest: &Value) {
    let folder = store.folder().join(id);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("addon.json"), manifest.to_string()).unwrap();
    std::fs::write(folder.join("run"), PROGRAM).unwrap();
    std::fs::write(folder.join("LICENSE"), "free").unwrap();
}

pub fn store() -> (TempDir, Store) {
    let home = tempfile::tempdir().unwrap();
    let store = Store::at(home.path().join("iqleb"));
    store.set_on(true).unwrap();
    (home, store)
}

pub fn enabled(store: &Store, id: &str) {
    install(store, id, &manifest(id));
    store.enable(&store.show(id).unwrap(), None).unwrap();
}

pub fn lock_text(home: &Path) -> String {
    std::fs::read_to_string(home.join("iqleb/addons.lock.json")).unwrap()
}
