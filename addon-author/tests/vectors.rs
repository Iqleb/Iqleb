use iqleb_addon_author::{FromCore, ToCore};
use iqleb_addon_runner::{Session, Task};
use serde_json::Value;

const VECTORS: &str = include_str!("../../docs/reference/add-ons/vectors/sessions.json");
const CORE_VECTORS: &str = include_str!("../../docs/reference/add-ons/vectors/core-messages.json");

fn cases() -> Vec<Value> {
    let vectors: Value = serde_json::from_str(VECTORS).unwrap();
    vectors["cases"].as_array().unwrap().clone()
}

#[test]
fn every_valid_message_of_the_vectors_is_written_the_way_the_core_reads_it() {
    let mut read = 0;
    for case in cases() {
        if case["expect"].as_str().unwrap().starts_with("addon-") {
            continue;
        }
        let task = match case["job"].as_str() {
            Some("inspect") => Task::Inspect,
            _ => Task::Convert,
        };
        let input = (case["program"] == true).then_some("/proc/self/fd/3");
        let mut session = Session::new("example-photo", "1.0.0", task, input);
        for step in case["steps"].as_array().unwrap() {
            if step["core"] == "ran" {
                session.program_ended();
            }
            let Some(message) = step.get("addon") else {
                continue;
            };
            let message: ToCore = serde_json::from_value(message.clone())
                .unwrap_or_else(|error| panic!("{}: {error}", case["name"]));
            let line = serde_json::to_vec(&message).unwrap();
            for _ in 0..step["times"].as_u64().unwrap_or(1) {
                session
                    .read(&line)
                    .unwrap_or_else(|_| panic!("{}: {message:?}", case["name"]));
            }
            read += 1;
        }
    }
    assert!(read > 50, "{read}");
}

fn line(vectors: &Value, case: &Value) -> Vec<u8> {
    if let Some(text) = case["text"].as_str() {
        return text.as_bytes().to_vec();
    }
    let mut message = vectors["base"][case["message"].as_str().unwrap()].clone();
    let remove = case["remove"].as_array().into_iter().flatten();
    for pointer in remove.map(|pointer| pointer.as_str().unwrap()) {
        let (parent, key) = pointer.rsplit_once('/').unwrap();
        let parent = message.pointer_mut(parent).unwrap();
        parent.as_object_mut().unwrap().remove(key).unwrap();
    }
    for (pointer, value) in case["set"].as_object().into_iter().flatten() {
        let (parent, key) = pointer.rsplit_once('/').unwrap();
        message.pointer_mut(parent).unwrap()[key] = value.clone();
    }
    serde_json::to_vec(&message).unwrap()
}

#[test]
fn the_messages_of_the_core_are_read_like_every_vector() {
    let vectors: Value = serde_json::from_str(CORE_VECTORS).unwrap();
    let cases = vectors["cases"].as_array().unwrap();
    assert!(cases.len() > 180);
    for case in cases {
        let read = FromCore::read(&line(&vectors, case));
        assert_eq!(read.is_ok(), case["expect"] == "valid", "{case}: {read:?}");
    }
}
