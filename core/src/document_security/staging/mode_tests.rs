use super::PrivateStaging;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;

fn mode_of(path: &std::path::Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn the_document_staging_directory_and_its_output_are_owner_only() {
    let staging = PrivateStaging::new().unwrap();
    let mut output = staging.create_output("document.docx").unwrap();
    output.write_all(b"data").unwrap();
    assert_eq!(mode_of(staging.path()), 0o700);
    assert_eq!(
        mode_of(&staging.output_path("document.docx").unwrap()),
        0o600
    );
}
