use super::support::{csv_of, numeric, single};

fn read(width: usize, cells: &[&[u8]]) -> Vec<Option<f64>> {
    let rows = cells.iter().map(|cell| vec![cell.to_vec()]).collect();
    let csv = csv_of(&single(vec![numeric("x", width)], rows));
    csv.lines()
        .skip(1)
        .map(|line| (!line.is_empty()).then(|| line.parse().unwrap()))
        .collect()
}

fn words(bits: &[u64]) -> Vec<[u8; 8]> {
    bits.iter().map(|word| word.to_be_bytes()).collect()
}

fn read_words(bits: &[u64]) -> Vec<Option<f64>> {
    let cells = words(bits);
    let refs: Vec<&[u8]> = cells.iter().map(|cell| &cell[..]).collect();
    read(8, &refs)
}

#[test]
fn ibm_floats_convert_to_the_exact_doubles() {
    let values = read_words(&[
        0x4110_0000_0000_0000,
        0x4118_0000_0000_0000,
        0xc276_a000_0000_0000,
        0x4110_0000_0000_0001,
        0x4000_0000_0000_0001,
        0x0010_0000_0000_0000,
        0x7f00_0000_0000_0001,
        0x4000_0000_0000_0000,
        0x8000_0000_0000_0000,
    ]);
    assert_eq!(
        values,
        [
            Some(1.0),
            Some(1.5),
            Some(-118.625),
            Some(1.0 + f64::EPSILON),
            Some(2f64.powi(-56)),
            Some(2f64.powi(-260)),
            Some(2f64.powi(196)),
            Some(0.0),
            Some(0.0),
        ]
    );
}

#[test]
fn a_fraction_wider_than_a_double_rounds_to_the_nearest_double() {
    assert_eq!(
        read_words(&[0x41ff_ffff_ffff_ffff, 0x7fff_ffff_ffff_ffff]),
        [Some(16.0), Some(2f64.powi(252))]
    );
}

#[test]
fn truncated_floats_are_zero_extended() {
    for width in 2..=8 {
        let cell = &0x4118_0000_0000_0000u64.to_be_bytes()[..width];
        assert_eq!(read(width, &[cell]), [Some(1.5)], "width {width}");
    }
    let cell = &0x4119_9999_0000_0000u64.to_be_bytes()[..4];
    let expected = 0x19_9999_0000_0000u64 as f64 / 2f64.powi(52);
    assert_eq!(read(4, &[cell]), [Some(expected)]);
}

#[test]
fn a_negative_zero_is_written_as_plain_zero() {
    let rows = vec![vec![0x8000_0000_0000_0000u64.to_be_bytes().to_vec()]];
    let csv = csv_of(&single(vec![numeric("x", 8)], rows));
    assert_eq!(csv, "x\n0.0\n");
}
