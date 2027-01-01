use super::{Lines, HEADER_STEPS};
use std::path::Path;

fn header_steps(continuations: usize) -> usize {
    let input = format!("NOTE\n{}{}:x\n", " a\n".repeat(continuations), " a");
    let mut lines = Lines::new(input.as_bytes(), Path::new("input.vcf"), &[]);
    HEADER_STEPS.set(0);
    let property = lines.next_property().unwrap().unwrap();
    assert_eq!(property.value, "x");
    assert_eq!(property.name.len(), 4 + continuations + 1);
    HEADER_STEPS.get()
}

#[test]
fn header_end_steps_grow_linearly() {
    let small = header_steps(500);
    let large = header_steps(4_000);
    assert!(large <= small * 9, "{small} steps, then {large}");
}

#[test]
fn quoted_parameters_keep_their_colons() {
    let input = "X;P=\"a:b\n c:d\":value\n";
    let mut lines = Lines::new(input.as_bytes(), Path::new("input.vcf"), &[]);
    let property = lines.next_property().unwrap().unwrap();
    assert_eq!(property.header, "X;P=\"a:bc:d\"");
    assert_eq!(property.value, "value");
}

#[test]
fn delimiters_at_every_physical_line_edge_are_read_once() {
    for (input, header, value) in [
        (":value\n", "", "value"),
        ("NAME\n :value\n", "NAME", "value"),
        ("X;P=\n \"a:b\":value\n", "X;P=\"a:b\"", "value"),
        ("X;P=\"\n a:b\":value\n", "X;P=\"a:b\"", "value"),
        ("X;P=\"a:b\n \":value\n", "X;P=\"a:b\"", "value"),
    ] {
        let mut lines = Lines::new(input.as_bytes(), Path::new("input.vcf"), &[]);
        let property = lines.next_property().unwrap().unwrap();
        assert_eq!(
            (property.header.as_str(), property.value.as_str()),
            (header, value),
            "{input:?}"
        );
    }
}
