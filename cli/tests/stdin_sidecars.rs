use std::path::Path;

use crate::common::{run_with_stdin, stderr_of};

fn refusal(extension: &str, bytes: Vec<u8>) -> String {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.csv");
    let run = run_with_stdin(
        &[
            "convert",
            "-",
            "--from",
            extension,
            "-o",
            output.to_str().unwrap(),
        ],
        bytes,
    );
    assert!(!run.status.success());
    assert!(!output.exists());
    stderr_of(&run)
}

fn dbase_three_with_a_memo() -> Vec<u8> {
    let mut table = vec![0x83, 124, 1, 1, 1, 0, 0, 0, 65, 0, 11, 0];
    table.resize(29, 0);
    table.extend([3, 0, 0]);
    let mut field = b"NOTE".to_vec();
    field.resize(11, 0);
    field.push(b'M');
    field.resize(16, 0);
    field.push(10);
    field.resize(32, 0);
    table.extend(field);
    table.push(0x0D);
    table.extend(b"          1");
    table.push(0x1A);
    table
}

#[test]
fn a_file_that_needs_another_one_beside_it_is_refused_with_the_way_out() {
    let shapes = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../core/tests/fixtures/geodata/gdal/places.shp");
    let cases = [
        ("shp", std::fs::read(shapes).unwrap(), "'<name>.shx'"),
        ("dbf", dbase_three_with_a_memo(), "'<name>.dbt'"),
    ];
    for (extension, bytes, needed) in cases {
        let message = refusal(extension, bytes);
        assert!(message.contains(needed), "{message}");
        assert!(!message.contains("iqleb-stdin-"), "{message}");
        assert!(
            message.contains("pass the file as a path instead of standard input"),
            "{message}"
        );
    }
}
