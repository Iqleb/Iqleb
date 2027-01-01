use super::Tally;
use apache_avro::schema::ResolvedSchema;
use apache_avro::Schema;

fn chained_reuse(fan: usize, depth: usize) -> String {
    let mut fields = vec![
        r#"{"name":"a0","type":{"type":"record","name":"T0","fields":[{"name":"x","type":"long"}]}}"#
            .to_string(),
    ];
    for level in 1..=depth {
        let members = (0..fan)
            .map(|index| format!(r#"{{"name":"m{index}","type":"T{}"}}"#, level - 1))
            .collect::<Vec<_>>()
            .join(",");
        fields.push(format!(
            r#"{{"name":"a{level}","type":{{"type":"record","name":"T{level}","fields":[{members}]}}}}"#
        ));
    }
    format!(
        r#"{{"type":"record","name":"Row","fields":[{}]}}"#,
        fields.join(",")
    )
}

#[test]
fn node_and_reused_totals_saturate_instead_of_wrapping() {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let schema = Schema::parse_str(&chained_reuse(3, 45)).unwrap();
        let resolved = ResolvedSchema::try_from(&schema).unwrap();
        let _ = sender.send(Tally::default().visit(&schema, resolved.get_names()));
    });
    let totals = receiver
        .recv_timeout(std::time::Duration::from_secs(30))
        .expect("the count finishes in bounded time");
    assert_eq!(totals, (u64::MAX, u64::MAX));
}

#[test]
fn a_small_schema_counts_its_nodes_and_its_reused_nodes_exactly() {
    let schema = Schema::parse_str(&chained_reuse(2, 2)).unwrap();
    let resolved = ResolvedSchema::try_from(&schema).unwrap();
    let totals = Tally::default().visit(&schema, resolved.get_names());
    assert_eq!(totals, (1 + 2 + 5 + 11, 2 * 2 + 2 * 5));
}
