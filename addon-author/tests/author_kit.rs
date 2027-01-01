use iqleb_core::{check_addon, ConversionCancellation, KitResult};
use iqleb_formats::{hex, Sha256};

fn hash(bytes: &[u8]) -> String {
    let mut sum = Sha256::new();
    sum.update(bytes);
    hex(&sum.finish())
}

#[test]
fn an_addon_made_with_this_crate_passes_the_author_kit() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("example-photo");
    let samples = home.path().join("samples");
    std::fs::create_dir(&folder).unwrap();
    std::fs::create_dir(&samples).unwrap();
    std::fs::write(samples.join("photo.heic"), "input").unwrap();
    let program = std::fs::read(env!("CARGO_BIN_EXE_iqleb-well-behaved-addon")).unwrap();
    std::fs::copy(
        env!("CARGO_BIN_EXE_iqleb-well-behaved-addon"),
        folder.join("addon"),
    )
    .unwrap();
    let picture = include_bytes!("../../core/fuzz/corpus/image_decode/png_4x4");
    std::fs::write(folder.join("good.png"), picture).unwrap();
    let manifest = serde_json::json!({
        "manifest": 1, "id": "example-photo", "name": "Example", "publisher": "Nobody",
        "version": "1.0.0", "protocol": [1], "executable": { "linux-x86_64": "addon" },
        "files": { "addon": hash(&program), "good.png": hash(picture) },
        "routes": [{ "input": "heic", "output": "png", "inspect": true }],
        "licence": "MIT", "licenceFile": "addon", "patentNote": "None known.",
        "permissions": { "network": false }, "deterministic": true
    });
    std::fs::write(folder.join("addon.json"), manifest.to_string()).unwrap();
    let mut checks = Vec::new();
    check_addon(
        &folder,
        None,
        &samples,
        &ConversionCancellation::new(),
        &mut |check| checks.push(check),
    );
    let failed: Vec<_> = checks
        .iter()
        .filter(|check| check.result != KitResult::Pass)
        .collect();
    assert!(failed.is_empty(), "{failed:#?}");
    assert!(checks.len() > 10);
}
