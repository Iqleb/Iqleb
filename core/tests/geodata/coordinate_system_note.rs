use iqleb_core::OutputFormat;

use super::support::{convert_file, stage};

#[test]
fn the_note_does_not_say_that_every_output_keeps_the_coordinate_system() {
    for to in [OutputFormat::Jsonl, OutputFormat::Parquet] {
        let staged = stage("earth.kml");
        let (_, report) = convert_file(&staged.input, to).unwrap();
        let notes = report.notes.join("\n");
        assert!(
            notes.contains(
                "the coordinate system is OGC:CRS84, which is never applied; of the table outputs only Arrow IPC and Parquet keep it, as the 'crs' metadata of the geometry column"
            ),
            "{notes}"
        );
    }
}
