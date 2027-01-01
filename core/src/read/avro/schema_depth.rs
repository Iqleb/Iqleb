use std::path::Path;

use super::width::declared_schema;
use crate::read::json::recursion_limit_exceeded;
use crate::IqlebError;

pub(super) fn too_deep(path: &Path) -> Option<IqlebError> {
    let schema = declared_schema(path)?;
    let error = serde_json::from_slice::<serde_json::Value>(&schema).err()?;
    if !recursion_limit_exceeded(&error) {
        return None;
    }
    Some(IqlebError::SchemaTooDeep {
        column: deepest_field(&schema)?,
        limit: crate::nested::MAX_NESTED_DEPTH,
    })
}

struct Frame {
    fields: bool,
    field: bool,
    enclosing: Option<usize>,
}

fn string_end(bytes: &[u8], open: usize) -> Option<usize> {
    let mut at = open + 1;
    loop {
        match bytes.get(at)? {
            b'\\' => at += 2,
            b'"' => return Some(at),
            _ => at += 1,
        }
    }
}

fn deepest_field(schema: &[u8]) -> Option<String> {
    let (mut at, mut depth, mut deepest) = (0usize, 0usize, None);
    let mut key: Option<String> = None;
    let mut stack: Vec<Frame> = Vec::new();
    let mut names: Vec<Option<String>> = Vec::new();
    while let Some(&byte) = schema.get(at) {
        match byte {
            b'"' => {
                let end = string_end(schema, at)?;
                let text = serde_json::from_slice::<String>(&schema[at..=end]).ok()?;
                let next = schema[end + 1..].iter().find(|b| !b.is_ascii_whitespace());
                match stack.last() {
                    _ if next == Some(&b':') => key = Some(text),
                    Some(Frame {
                        field: true,
                        enclosing: Some(field),
                        ..
                    }) if key.as_deref() == Some("name") => names[*field] = Some(text),
                    _ => {}
                }
                at = end;
            }
            b'{' | b'[' => {
                let parent = stack.last();
                let field = byte == b'{' && parent.is_some_and(|frame| frame.fields);
                let enclosing = if field {
                    names.push(None);
                    Some(names.len() - 1)
                } else {
                    parent.and_then(|frame| frame.enclosing)
                };
                stack.push(Frame {
                    fields: byte == b'[' && key.as_deref() == Some("fields"),
                    field,
                    enclosing,
                });
                if stack.len() > depth {
                    (depth, deepest) = (stack.len(), enclosing);
                }
                if stack.len().max(names.len()) == SCAN_LIMIT {
                    break;
                }
            }
            b'}' | b']' => {
                stack.pop()?;
            }
            _ => {}
        }
        at += 1;
    }
    names.get(deepest?)?.clone()
}

const SCAN_LIMIT: usize = 1 << 20;
