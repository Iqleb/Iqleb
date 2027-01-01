use std::path::PathBuf;

fn tauri_conf() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../src-tauri/tauri.conf.json")
        .canonicalize()
        .expect("src-tauri/tauri.conf.json should sit beside core-formats in the workspace");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn csp() -> String {
    let conf = tauri_conf();
    let key = "\"csp\"";
    conf.find(key)
        .and_then(|start| {
            let after = &conf[start + key.len()..];
            let colon = after.find(':')?;
            let quoted = &after[colon + 1..];
            let open = quoted.find('"')?;
            let rest = &quoted[open + 1..];
            let close = rest.find('"')?;
            Some(rest[..close].to_string())
        })
        .unwrap_or_else(|| {
            panic!(
                "src-tauri/tauri.conf.json has no `\"csp\"` key. If the policy was moved, update \
                 this test deliberately — do not delete the check."
            )
        })
}

#[test]
fn csp_is_the_pinned_policy() {
    assert_eq!(
        csp(),
        "default-src 'self'; style-src 'self'; connect-src 'self' ipc: http://ipc.localhost"
    );
}
