use super::charge_tests::record;
use super::*;

const FORMAT_INFO: u16 = 0x01E5;

struct FailingOnce(bool);

impl Read for FailingOnce {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        if std::mem::replace(&mut self.0, true) {
            return Ok(0);
        }
        Err(io::Error::other("stopped"))
    }
}

fn part() -> Vec<u8> {
    [
        record(BEGIN_SHEET_DATA, &[]),
        record(ROW_HEADER, &[0; 4]),
        record(0x05, &[0; 16]),
        record(END_SHEET_DATA, &[]),
        record(FORMAT_INFO, &record(BEGIN_SHEET_DATA, &[7; 12])),
    ]
    .concat()
}

fn scanned(mut input: impl Read) -> io::Result<Vec<u8>> {
    let mut output = Vec::new();
    rewrite_cells(
        &mut input,
        &mut output,
        &mut Extent::default(),
        &mut TextCharge::new(&SharedItems::default()),
        &[],
    )?;
    Ok(output)
}

#[test]
fn records_after_the_sheet_data_are_copied_unchanged() {
    let part = part();
    assert_eq!(scanned(&part[..]).unwrap(), part);
}

#[test]
fn a_part_cut_inside_a_trailing_record_header_is_copied_unchanged() {
    let mut part = part();
    part.push(record(FORMAT_INFO, &[])[0]);
    assert_eq!(scanned(&part[..]).unwrap(), part);
}

#[test]
fn a_read_failure_after_the_sheet_data_is_reported() {
    let part = part();
    let error = scanned(part.chain(FailingOnce(false))).unwrap_err();
    assert_eq!(error.to_string(), "stopped");
}
