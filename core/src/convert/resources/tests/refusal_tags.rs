use super::*;

#[test]
fn a_nested_conversion_is_tagged_as_ours() {
    let resources = ResourceArbiter::new(2, 4 * FILE_FLOOR);
    let _first = acquire(&resources, "first.csv", OutputFormat::Json).unwrap();
    let error = acquire(&resources, "second.csv", OutputFormat::Json)
        .map(|_| ())
        .unwrap_err();
    let tag = error
        .fields()
        .into_iter()
        .find(|(key, _)| *key == "detailTag")
        .map(|(_, value)| value);
    assert_eq!(tag.as_deref(), Some("resources-held"), "{error}");
}
