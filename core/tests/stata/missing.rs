use iqleb_core::OutputFormat;

use super::support::{column, convert_file, old_file, write, OldFile};

fn row(file: &OldFile, cells: [(i64, usize); 3], float: u32, double: u64) -> Vec<u8> {
    let mut row = Vec::new();
    for (value, width) in cells {
        row.extend(file.int(value, width));
    }
    row.extend(file.int(i64::from(float), 4));
    row.extend(file.int(double as i64, 8));
    row
}

fn file(big_endian: bool) -> OldFile<'static> {
    let mut file = OldFile {
        big_endian,
        ..old_file(
            vec![
                column(251, "byte", "%9.0g", ""),
                column(252, "int", "%9.0g", ""),
                column(253, "long", "%9.0g", ""),
                column(254, "float", "%9.0g", ""),
                column(255, "double", "%9.0g", ""),
            ],
            Vec::new(),
        )
    };
    let rows = [
        row(
            &file,
            [(101, 1), (32741, 2), (2_147_483_621, 4)],
            0x7f00_0000,
            0x7fe0_0000_0000_0000,
        ),
        row(
            &file,
            [(102, 1), (32742, 2), (100, 4)],
            0x7f00_0800,
            0x7fe0_0100_0000_0000,
        ),
        row(
            &file,
            [(127, 1), (32740, 2), (2_147_483_647, 4)],
            1.5f32.to_bits(),
            2.5f64.to_bits(),
        ),
        row(
            &file,
            [(100, 1), (-32767, 2), (-2_147_483_647, 4)],
            (-1.5f32).to_bits(),
            (-2.5f64).to_bits(),
        ),
    ];
    file.rows = rows.to_vec();
    file
}

#[test]
fn every_kind_of_missing_value_reads_as_null_and_is_counted_by_kind() {
    let dir = tempfile::tempdir().unwrap();
    for (name, big_endian) in [("little.dta", false), ("big.dta", true)] {
        let input = write(dir.path(), name, &file(big_endian).bytes());
        let (output, report) = convert_file(&input, OutputFormat::Csv).unwrap();
        assert_eq!(
            std::fs::read_to_string(output).unwrap(),
            "byte,int,long,float,double\n,,,,\n,,100,,\n,32740,,1.5,2.5\n100,-32767,-2147483647,-1.5,-2.5\n",
            "{name}"
        );
        let text = report.notes.join("\n");
        assert!(
            text.contains("missing values read as null: . 5, .a 4, .z 2"),
            "{text}"
        );
    }
}

#[test]
fn a_file_without_missing_values_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut file = file(false);
    file.rows.clear();
    let last = row(
        &file,
        [(100, 1), (-32767, 2), (-2_147_483_647, 4)],
        (-1.5f32).to_bits(),
        (-2.5f64).to_bits(),
    );
    file.rows.push(last);
    let input = write(dir.path(), "none.dta", &file.bytes());
    let (_, report) = convert_file(&input, OutputFormat::Csv).unwrap();
    assert!(report.notes.join("\n").contains("no missing values"));
}
