use super::*;

#[test]
fn a_stopped_consumer_is_tagged_as_ours() {
    let error = downstream_gone();
    assert!(
        error.to_string().contains("downstream consumer stopped"),
        "{error}"
    );
    assert!(
        error
            .fields()
            .contains(&("detailTag", "read-interrupted".to_string())),
        "{error}"
    );
}
