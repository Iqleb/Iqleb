use std::io::Cursor;
use std::path::Path;

use super::super::lines::Property;
use super::{Components, Shape, MAX_COMPONENT_BYTES, MAX_HELD_BYTES, MAX_LEFT_OUT_NAME_BYTES};

const SHAPE: Shape = Shape {
    root: "VCALENDAR",
    target_depth: 2,
    wanted: &["VEVENT"],
    reference: &[],
    binary: &[],
    keeps_nested: false,
};

fn read(body: &str) -> Result<usize, String> {
    let source = format!("BEGIN:VCALENDAR\n{body}END:VCALENDAR\n");
    let mut components = Components::new(Cursor::new(source), Path::new("a.ics"), SHAPE);
    let mut properties = 0;
    loop {
        match components.next_component(None) {
            Ok(Some(component)) => properties += component.props.len(),
            Ok(None) => return Ok(properties),
            Err(error) => return Err(error.to_string()),
        }
    }
}

fn event(body: &str) -> String {
    format!("BEGIN:VEVENT\n{body}END:VEVENT\n")
}

fn holding(held: usize) -> String {
    let fixed = size_of::<Property>()
        + "A".len()
        + "A;B".len()
        + size_of::<(String, String)>()
        + "TYPE".len()
        + "B".len();
    let short = held / fixed - 1;
    let padding = "x".repeat(held - (short + 1) * fixed);
    event(&format!("{}A;B:{padding}\n", "A;B:\n".repeat(short)))
}

#[test]
fn a_component_may_hold_exactly_the_limit() {
    assert!(read(&holding(MAX_HELD_BYTES)).is_ok());
    let error = read(&holding(MAX_HELD_BYTES + 1)).unwrap_err();
    assert!(error.contains("holds more properties"), "{error}");
}

#[test]
fn a_component_may_be_exactly_as_large_as_the_limit() {
    let sized = |bytes: usize| {
        let each = MAX_COMPONENT_BYTES / 16;
        let line = format!("A:{}\n", "x".repeat(each - 1));
        let last = format!("A:{}\n", "x".repeat(bytes - 15 * each - 1));
        event(&format!("{}{last}", line.repeat(15)))
    };
    assert_eq!(read(&sized(MAX_COMPONENT_BYTES)), Ok(16));
    let error = read(&sized(MAX_COMPONENT_BYTES + 1)).unwrap_err();
    assert!(error.contains("is larger than 8 MiB"), "{error}");
}

#[test]
fn left_out_names_may_take_exactly_the_limit() {
    let parts = |bytes: usize| {
        let each = size_of::<String>() + 1000;
        let count = bytes / each - 1;
        let last = bytes - count * each - size_of::<String>();
        (0..count)
            .map(|at| format!("X{at:0999}"))
            .chain([format!("Y{:0width$}", 0, width = last - 1)])
            .map(|kind| format!("BEGIN:{kind}\nEND:{kind}\n"))
            .collect::<String>()
    };
    assert!(read(&parts(MAX_LEFT_OUT_NAME_BYTES)).is_ok());
    let error = read(&parts(MAX_LEFT_OUT_NAME_BYTES + 1)).unwrap_err();
    assert!(error.contains("names of the parts"), "{error}");
}
