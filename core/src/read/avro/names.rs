use apache_avro::Schema;
use serde_json::Value;

pub(super) fn parse(text: &str) -> Option<Schema> {
    Schema::parse_str(text).ok().or_else(|| {
        let json = serde_json::from_str(text.contains('$').then_some(text)?).ok()?;
        Schema::parse_str(&serde_json::to_string(&escape(json)).ok()?).ok()
    })
}

pub(super) fn escape(value: Value) -> Value {
    match value {
        Value::String(name) => Value::String(escape_name(&name)),
        Value::Array(variants) => Value::Array(variants.into_iter().map(escape).collect()),
        Value::Object(mut map) => {
            let kind = match map.get("type") {
                Some(Value::String(kind)) => kind.clone(),
                _ => String::new(),
            };
            if let Some(inner) = map.get_mut("type") {
                *inner = escape(inner.take());
            }
            match kind.as_str() {
                "record" | "enum" | "fixed" => {
                    for key in ["name", "namespace"] {
                        if let Some(Value::String(name)) = map.get_mut(key) {
                            *name = escape_name(name);
                        }
                    }
                    if let Some(Value::Array(aliases)) = map.get_mut("aliases") {
                        for alias in aliases.iter_mut() {
                            if let Value::String(alias) = alias {
                                *alias = escape_name(alias);
                            }
                        }
                    }
                    if let Some(Value::Array(fields)) = map.get_mut("fields") {
                        for field in fields.iter_mut() {
                            if let Some(inner) = field.get_mut("type") {
                                *inner = escape(inner.take());
                            }
                        }
                    }
                }
                "array" => escape_member(&mut map, "items"),
                "map" => escape_member(&mut map, "values"),
                _ => {}
            }
            Value::Object(map)
        }
        other => other,
    }
}

fn escape_member(map: &mut serde_json::Map<String, Value>, key: &str) {
    if let Some(inner) = map.get_mut(key) {
        *inner = escape(inner.take());
    }
}

fn escape_name(name: &str) -> String {
    name.replace('_', "__").replace('$', "_d")
}
