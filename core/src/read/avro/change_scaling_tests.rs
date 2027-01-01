use super::plan::{column_change, CHANGE_STEPS};
use crate::test_support::Xorshift;
use apache_avro::schema::ResolvedSchema;
use apache_avro::Schema;

const FIELDS: usize = 512;
const SLACK: usize = 64;

fn family(fields: usize, seed: u64) -> String {
    let mut seed = Xorshift(seed);
    let members = (0..fields)
        .map(|index| {
            let precision = index + 1;
            let scale = seed.next() as usize % precision;
            format!(
                r#"{{"name":"f{index}","type":{{"type":"bytes","logicalType":"decimal","precision":{precision},"scale":{scale}}}}}"#
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(r#"{{"type":"record","name":"Row","fields":[{members}]}}"#)
}

fn steps_for(fields: usize) -> usize {
    let schema = Schema::parse_str(&family(fields, 0x9e37_79b9_7f4a_7c15)).unwrap();
    let resolved = ResolvedSchema::try_from(&schema).unwrap();
    CHANGE_STEPS.with(|steps| steps.set(0));
    let changes = column_change("row", &schema, resolved.get_names());
    let [change] = changes.as_slice() else {
        panic!("one change per class")
    };
    assert!(change.text.starts_with("nested leaves decimal("));
    assert_eq!(change.text.matches(" -> text").count(), fields);
    CHANGE_STEPS.with(|steps| steps.get())
}

#[test]
fn change_collection_steps_grow_linearly_from_n_to_8n() {
    let small = steps_for(FIELDS / 8);
    let large = steps_for(FIELDS);
    assert!(small > 0);
    assert!(
        large <= 8 * small + SLACK,
        "{FIELDS} leaves took {large} steps, {} leaves took {small}",
        FIELDS / 8
    );
}
