use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::Path;

use super::sevenz_support::{blob, program, readme, series, unicode};

fn put(root: &Path, name: &str, body: &[u8], mode: u32) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, body).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
#[ignore = "writes the source tree the 7-Zip fixtures were packed from; set IQLEB_7Z_SOURCE_DIR"]
fn write_the_source_tree_of_the_sevenz_fixtures() {
    let root = std::env::var("IQLEB_7Z_SOURCE_DIR").expect("IQLEB_7Z_SOURCE_DIR");
    let root = Path::new(&root);
    put(root, "docs/readme.txt", &readme(), 0o640);
    put(root, "docs/empty.txt", b"", 0o644);
    put(root, "bin/blob.bin", &blob(), 0o600);
    put(root, "bin/prog.exe", &program(), 0o755);
    put(root, "bin/series.dat", &series(), 0o644);
    put(
        root,
        "\u{fc}n\u{ef}/\u{65e5}\u{672c}.txt",
        &unicode(),
        0o644,
    );
    fs::create_dir_all(root.join("empty-dir")).unwrap();
    symlink("docs/readme.txt", root.join("link")).unwrap();
}
