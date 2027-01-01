use crate::common;

use common::{iqleb, write_file};
use std::path::Path;

fn convert(dir: &Path, geometry: &str, temp: &Path) -> std::process::Output {
    let feature = format!(r#"{{"type":"Feature","geometry":{geometry},"properties":{{}}}}"#);
    let input = write_file(dir, "a.geojson", feature);
    iqleb()
        .args(["convert", "--to", "gpx"])
        .arg(input)
        .env("TMPDIR", temp)
        .env("TMP", temp)
        .env("TEMP", temp)
        .stdin(std::process::Stdio::null())
        .output()
        .expect("run iqleb")
}

#[test]
fn waypoints_need_no_temporary_folder() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing");
    let output = convert(
        dir.path(),
        r#"{"type":"Point","coordinates":[1,2]}"#,
        &missing,
    );
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{message}");
}

#[test]
fn a_route_that_cannot_be_staged_names_the_temporary_folder() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing");
    let output = convert(
        dir.path(),
        r#"{"type":"LineString","coordinates":[[1,2],[3,4]]}"#,
        &missing,
    );
    let message = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{message}");
    assert!(
        message.contains(&missing.display().to_string()),
        "{message}"
    );
    assert!(
        message.contains("the routes and tracks of the GPX file"),
        "{message}"
    );
    assert!(message.contains("TMPDIR"), "{message}");
    assert!(!dir.path().join("a.gpx").exists());
}
