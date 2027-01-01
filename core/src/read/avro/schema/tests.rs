use super::{validate_schema_resources, STEPS};
use crate::test_support::Lcg;
use apache_avro::schema::ResolvedSchema;
use apache_avro::Schema;
use std::path::Path;

fn reader_family(seed: u64, count: usize) -> String {
    let mut state = Lcg(seed);
    let tag = state.next() % 1000;
    let symbols = (0..count)
        .map(|index| format!(r#""s{tag}x{index}""#))
        .collect::<Vec<_>>()
        .join(",");
    let mut fields = vec![format!(
        r#"{{"name":"f0","type":{{"type":"enum","name":"E{tag}","symbols":[{symbols}]}}}}"#
    )];
    fields.extend((1..count).map(|index| format!(r#"{{"name":"f{index}","type":"E{tag}"}}"#)));
    format!(
        r#"{{"type":"record","name":"Row","fields":[{}]}}"#,
        fields.join(",")
    )
}

fn steps_for(seed: u64, count: usize) -> u64 {
    let schema = Schema::parse_str(&reader_family(seed, count)).unwrap();
    let resolved = ResolvedSchema::try_from(&schema).unwrap();
    STEPS.with(|total| total.set(0));
    validate_schema_resources(
        &schema,
        resolved.get_names(),
        "Avro record",
        0,
        &mut Vec::new(),
        Path::new("family.avro"),
    )
    .unwrap();
    STEPS.with(|total| total.get())
}

#[test]
fn seeded_reader_family_steps_stay_linear() {
    for seed in [1, 7, 42] {
        let small = steps_for(seed, 200);
        let large = steps_for(seed, 1600);
        assert!(large <= 8 * small + 64, "steps grew faster than linearly");
    }
}
