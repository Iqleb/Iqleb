use super::*;
use std::collections::BTreeMap;

#[test]
fn generated_cli_docs_are_up_to_date() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let tmp = tempfile::tempdir().unwrap();
    write_all(tmp.path()).expect("regenerate cli docs");

    for rel in ["completions", "man"] {
        assert_dirs_match(&repo_root.join(rel), &tmp.path().join(rel), rel);
    }
}

fn assert_dirs_match(committed: &Path, fresh: &Path, label: &str) {
    let committed_files = collect_files(committed);
    let fresh_files = collect_files(fresh);
    assert_eq!(
        committed_files.keys().collect::<Vec<_>>(),
        fresh_files.keys().collect::<Vec<_>>(),
        "{label}/ has a different set of files than a fresh `cargo xtask gen-cli-docs` \
         produces — regenerate and commit the result"
    );
    for (rel, fresh_bytes) in &fresh_files {
        let committed_bytes = &committed_files[rel];
        assert_eq!(
            committed_bytes,
            fresh_bytes,
            "{label}/{} is stale — run `cargo xtask gen-cli-docs` and commit the result",
            rel.display()
        );
    }
}

fn collect_files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    collect_files_into(root, root, &mut out);
    out
}

fn collect_files_into(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files_into(root, &path, out);
        } else if let Ok(bytes) = std::fs::read(&path) {
            out.insert(path.strip_prefix(root).unwrap().to_path_buf(), bytes);
        }
    }
}

#[test]
fn the_deb_bundle_ships_the_generated_cli_docs() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let tauri_dir = repo_root.join("src-tauri");
    let conf = std::fs::read_to_string(tauri_dir.join("tauri.conf.json"))
        .expect("read src-tauri/tauri.conf.json");
    let files = deb_files(&conf);

    assert!(
        files.iter().any(|(dest, _)| dest == "/usr/bin/iqleb"),
        "bundle.linux.deb.files must install the `iqleb` CLI at /usr/bin/iqleb — every \
         action in scripts/linux/ invokes it by that name"
    );

    for (dest, source) in &files {
        if source == "../target/release/iqleb" {
            continue;
        }
        assert!(
            tauri_dir.join(source).exists(),
            "bundle.linux.deb.files maps {dest} from {source}, which does not exist \
             relative to src-tauri/. Tauri's bundler treats a missing source as a hard \
             error, so this would fail the release build on Linux and nowhere else."
        );
    }

    for shell in ["bash", "zsh", "fish"] {
        let dir = repo_root.join("completions").join(shell);
        let generated = collect_files(&dir);
        assert_eq!(
            generated.len(),
            1,
            "completions/{shell}/ holds {} files; this test assumes one per shell",
            generated.len()
        );
        let name = generated.keys().next().unwrap().display();
        let expected = format!("../completions/{shell}/{name}");
        assert!(
            files.iter().any(|(_, source)| *source == expected),
            "bundle.linux.deb.files does not install {expected}, so the .deb ships no \
             {shell} completion. Regenerate with `cargo xtask gen-cli-docs` and update \
             src-tauri/tauri.conf.json to match."
        );
    }

    for page in collect_files(&repo_root.join("man/man1")).keys() {
        let dest = format!("/usr/share/man/man1/{}", page.display());
        let source = format!("../man/man1/{}", page.display());
        assert!(
            files
                .iter()
                .any(|(to, from)| *to == dest && *from == source),
            "bundle.linux.deb.files does not install {source} at {dest}, so the .deb \
             ships without that man page. Regenerate with `cargo xtask gen-cli-docs` and \
             update src-tauri/tauri.conf.json to match."
        );
    }
}

fn deb_files(conf: &str) -> Vec<(String, String)> {
    let conf: serde_json::Value = serde_json::from_str(conf).expect("parse tauri.conf.json");
    conf.pointer("/bundle/linux/deb/files")
        .and_then(serde_json::Value::as_object)
        .expect("tauri.conf.json has no bundle.linux.deb.files block")
        .iter()
        .map(|(dest, source)| (dest.clone(), source.as_str().unwrap().to_string()))
        .collect()
}
