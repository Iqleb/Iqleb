use iqleb_addon_runner::{Failure, Task};
use serde_json::{json, Value};

use crate::common::{Fake, HELLO};

const VECTORS: &str = include_str!("../../docs/reference/add-ons/vectors/core-messages.json");

fn heard(fake: &Fake) -> Vec<Value> {
    let Err(Failure::Core { errors, .. }) = fake.run() else {
        panic!();
    };
    let lines = errors.lines().map(serde_json::from_str);
    lines.collect::<Result<_, _>>().unwrap()
}

fn has_the_shape_of(sent: &Value, vector: &Value) -> bool {
    match (sent, vector) {
        (Value::Object(sent), Value::Object(vector)) => {
            sent.len() == vector.len()
                && sent.iter().all(|(key, value)| {
                    vector
                        .get(key)
                        .is_some_and(|vector| has_the_shape_of(value, vector))
                })
        }
        _ => std::mem::discriminant(sent) == std::mem::discriminant(vector),
    }
}

fn agree(sent: &[Value], names: &[&str], change: impl Fn(&mut Value)) {
    let vectors: Value = serde_json::from_str(VECTORS).unwrap();
    assert_eq!(sent.len(), names.len());
    for (sent, name) in sent.iter().zip(names) {
        let mut vector = vectors["base"][name].clone();
        change(&mut vector);
        assert_eq!(sent["type"], vector["type"]);
        assert!(has_the_shape_of(sent, &vector), "{sent} is not {vector}");
    }
}

#[test]
fn iqleb_sends_the_messages_of_the_vectors() {
    let without_program = |vector: &mut Value| {
        if let Some(Value::Object(input)) = vector.get_mut("input") {
            input.remove("path");
        }
        if vector["options"].is_object() {
            vector["options"] = json!({});
        }
    };
    let script = format!("tell\n{HELLO}\ntell\nexit 1");
    let mut fake = Fake::new(&script);
    agree(&heard(&fake), &["hello", "convert"], without_program);
    fake.task = Task::Inspect;
    agree(&heard(&fake), &["hello", "inspect"], without_program);
}

#[test]
fn iqleb_sends_the_messages_of_the_vectors_to_an_addon_with_a_program() {
    let run = r#"say 1 {"type":"run","args":["print done"]}"#;
    let script = format!("tell\n{HELLO}\ntell\n{run}\ntell\nexit 1");
    let with_program = |vector: &mut Value| {
        if vector["options"].is_object() {
            vector["options"] = json!({});
        }
    };
    let sent = heard(&Fake::with_program(&script));
    agree(&sent, &["hello", "convert", "ran"], with_program);
}
