use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

const PACKAGING_FILES: [&str; 8] = [
    "scripts/windows/build-and-package.ps1",
    "scripts/windows/installer-lifecycle.ps1",
    "scripts/windows/register.ps1",
    "scripts/windows/unregister.ps1",
    ".github/workflows/release.yml",
    "xtask/src/dev/all.rs",
    "xtask/src/dev/clean.rs",
    "xtask/src/dev/explorer.rs",
];

fn read(file: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    std::fs::read_to_string(root.join(file)).unwrap()
}

fn embedded_folder() -> PathBuf {
    let config: serde_json::Value =
        serde_json::from_str(&read("src-tauri/tauri.conf.json")).unwrap();
    Path::new(config["build"]["frontendDist"].as_str().unwrap())
        .components()
        .filter(|part| *part != Component::ParentDir)
        .collect()
}

fn packaging_folders() -> BTreeSet<PathBuf> {
    PACKAGING_FILES
        .iter()
        .flat_map(|file| {
            let text = read(file).replace('\\', "/").replace("\").join(\"", "/");
            text.split("dist/")
                .skip(1)
                .map(|rest| {
                    rest.chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                        .collect::<String>()
                })
                .filter(|name| !name.is_empty())
                .map(|name| Path::new("dist").join(name))
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn no_packaging_output_is_written_to_the_folder_the_app_embeds() {
    let embedded = embedded_folder();
    let packaging = packaging_folders();
    for expected in ["iqleb-win11-dev", "iqleb-windows", "release", "upgrade"] {
        assert!(
            packaging.contains(&Path::new("dist").join(expected)),
            "{expected} is not among {packaging:?}"
        );
    }
    let inside: Vec<_> = packaging
        .iter()
        .filter(|folder| folder.starts_with(&embedded))
        .collect();
    assert!(inside.is_empty(), "{} holds {inside:?}", embedded.display());
}

#[test]
fn vite_writes_the_folder_the_app_embeds() {
    let folder = embedded_folder().to_str().unwrap().replace('\\', "/");
    let config = read("vite.config.ts");
    assert!(config.contains(&format!("outDir: \"{folder}\"")));
    assert!(config.contains(&format!("\"{folder}/assets\"")));
}

#[test]
fn a_built_frontend_folder_holds_only_the_vite_output() {
    let built = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(embedded_folder());
    let unexpected: Vec<_> = std::fs::read_dir(built)
        .into_iter()
        .flatten()
        .map(|entry| entry.unwrap().file_name())
        .filter(|name| {
            !["assets", "index.html", "licenses"]
                .iter()
                .any(|kept| name == kept)
        })
        .collect();
    assert!(unexpected.is_empty(), "{unexpected:?}");
}
