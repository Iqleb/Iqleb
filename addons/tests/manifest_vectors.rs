use iqleb_addons::{Manifest, ManifestError};
use serde_json::{json, Value};

const VECTORS: &str = include_str!("../../docs/reference/add-ons/vectors/manifests.json");

fn split<'a>(value: &'a mut Value, pointer: &str) -> (&'a mut Value, String) {
    let (parent, key) = pointer.rsplit_once('/').unwrap();
    let key = key.replace("~1", "/").replace("~0", "~");
    (value.pointer_mut(parent).unwrap(), key)
}

fn document(base: &Value, case: &Value) -> Vec<u8> {
    if let Some(hex) = case["hex"].as_str() {
        return (0..hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
            .collect();
    }
    if let Some(text) = case["text"].as_str() {
        let mut bytes = text.as_bytes().to_vec();
        if let Some(size) = case["padTo"].as_u64() {
            bytes.resize(size as usize, b' ');
        }
        return bytes;
    }
    let mut value = base.clone();
    for pointer in case["remove"].as_array().into_iter().flatten() {
        let (parent, key) = split(&mut value, pointer.as_str().unwrap());
        parent.as_object_mut().unwrap().remove(&key).unwrap();
    }
    for (pointer, new) in case["set"].as_object().into_iter().flatten() {
        let (parent, key) = split(&mut value, pointer);
        match parent {
            Value::Array(items) => {
                let at: usize = key.parse().unwrap();
                if at == items.len() {
                    items.push(new.clone());
                } else {
                    items[at] = new.clone();
                }
            }
            other => other[key] = new.clone(),
        }
    }
    value.to_string().into_bytes()
}

#[test]
fn the_reader_agrees_with_every_manifest_vector() {
    let vectors: Value = serde_json::from_str(VECTORS).unwrap();
    let base = &vectors["base"];
    let mut wrong = Vec::new();
    let cases = vectors["cases"].as_array().unwrap();
    assert!(cases.len() > 200);
    for case in cases {
        let folder = case["folder"]
            .as_str()
            .unwrap_or_else(|| base["id"].as_str().unwrap());
        let found = match Manifest::read(&document(base, case), folder) {
            Ok(_) => ("valid", None),
            Err(ManifestError::Unreadable(_)) => ("invalid", None),
            Err(ManifestError::Invalid { key, .. }) => ("invalid", Some(key)),
            Err(ManifestError::NeedsNewerIqleb) => ("needs-newer-iqleb", None),
            Err(ManifestError::NeedsNewerAddon) => ("needs-newer-addon", None),
        };
        let expected = (
            case["expect"].as_str().unwrap(),
            case["key"].as_str().map(str::to_string),
        );
        if found != expected {
            wrong.push(format!("{}: {found:?}, not {expected:?}", case["name"]));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn text_is_cleaned_before_anything_shows_it() {
    let vectors: Value = serde_json::from_str(VECTORS).unwrap();
    let mut value = vectors["base"].clone();
    value["name"] = "\u{1b}[31mred\u{202e}gnp\u{200b}.exe\u{7}".into();
    let manifest = Manifest::read(value.to_string().as_bytes(), "example-photo").unwrap();
    assert_eq!(manifest.name, " [31mred gnp .exe ");
}

#[test]
fn only_routes_iqleb_allows_are_used() {
    let vectors: Value = serde_json::from_str(VECTORS).unwrap();
    let mut value = vectors["base"].clone();
    for (input, output) in [("csv", "parquet"), ("heic", "csv"), ("future", "png")] {
        let route = json!({ "input": input, "output": output });
        value["routes"].as_array_mut().unwrap().push(route);
    }
    let manifest = Manifest::read(value.to_string().as_bytes(), "example-photo").unwrap();
    assert_eq!(manifest.routes.len(), 4);
    let used: Vec<_> = manifest
        .used_routes()
        .map(|(_, route)| (route.input, route.output))
        .collect();
    assert_eq!(used, [("heic", "png")]);
}
