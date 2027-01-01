use super::{human_bytes, human_bytes_ceil};

const MIB: u64 = 1024 * 1024;

#[test]
fn a_size_below_one_kibibyte_is_exact() {
    assert_eq!(human_bytes_ceil(0), "0 B");
    assert_eq!(human_bytes_ceil(1023), "1023 B");
}

#[test]
fn an_exact_size_is_not_rounded_up() {
    assert_eq!(human_bytes_ceil(1024), "1.0 KiB");
    assert_eq!(human_bytes_ceil(192 * MIB), "192.0 MiB");
    assert_eq!(human_bytes_ceil(3 * 1024 * MIB), "3.0 GiB");
}

#[test]
fn a_size_a_byte_above_a_tenth_rounds_up_to_the_next_tenth() {
    assert_eq!(human_bytes_ceil(64 * MIB + 1), "64.1 MiB");
    assert_eq!(human_bytes(64 * MIB + 1), "64.0 MiB");
    assert_eq!(human_bytes_ceil(64 * MIB + MIB / 10 + 1), "64.2 MiB");
}

#[test]
fn a_size_just_under_the_next_unit_carries_into_it() {
    assert_eq!(human_bytes_ceil(1024 * MIB - 1), "1.0 GiB");
    assert_eq!(human_bytes_ceil(1024 * 1024 - 1), "1.0 MiB");
}

#[test]
fn the_figure_is_never_below_the_size() {
    for bytes in [
        1_025u64,
        700_000,
        5 * MIB + 12_345,
        163 * MIB + 41_000,
        3_999_999_999,
    ] {
        let shown = human_bytes_ceil(bytes);
        let (number, unit) = shown.split_once(' ').unwrap();
        let scale = match unit {
            "KiB" => 1024.0,
            "MiB" => MIB as f64,
            "GiB" => 1024.0 * MIB as f64,
            other => panic!("{other}"),
        };
        assert!(
            number.parse::<f64>().unwrap() * scale >= bytes as f64,
            "{shown}"
        );
    }
}
