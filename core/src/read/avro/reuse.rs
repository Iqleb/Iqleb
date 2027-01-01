use super::errors::invalid;
use crate::IqlebError;
use apache_avro::schema::{NamesRef, Schema as AvroSchema};
use std::collections::HashMap;
use std::path::Path;

pub(super) const MAX_REUSED_SCHEMA_NODES: u64 = 1 << 18;

#[derive(Default)]
struct Tally {
    memo: HashMap<String, (u64, u64)>,
    active: Vec<String>,
}

pub(super) fn ensure_reuse_within_limit(
    schema: &AvroSchema,
    names: &NamesRef<'_>,
    path: &Path,
) -> Result<(), IqlebError> {
    let (_, reused) = Tally::default().visit(schema, names);
    if reused > MAX_REUSED_SCHEMA_NODES {
        return Err(invalid(
            path,
            format!(
                "its schema reuses named types so that the reused parts, counted once per use, come to {reused} schema nodes, above Iqleb's limit of {MAX_REUSED_SCHEMA_NODES}"
            ),
        ));
    }
    Ok(())
}

impl Tally {
    fn visit(&mut self, schema: &AvroSchema, names: &NamesRef<'_>) -> (u64, u64) {
        match schema {
            AvroSchema::Record(record) => {
                let key = record.name.fullname(None);
                #[cfg(test)]
                super::schema::charge(key.len());
                if let Some(&known) = self.memo.get(&key) {
                    return known;
                }
                self.active.push(key.clone());
                let result = self.sum(record.fields.iter().map(|field| &field.schema), names);
                self.active.pop();
                self.memo.insert(key, result);
                result
            }
            AvroSchema::Array(array) => self.sum(std::iter::once(&*array.items), names),
            AvroSchema::Map(map) => self.sum(std::iter::once(&*map.types), names),
            AvroSchema::Union(union) => self.sum(union.variants().iter(), names),
            AvroSchema::Ref { name } => {
                let key = name.fullname(None);
                #[cfg(test)]
                super::schema::charge(key.len());
                match names.get(name) {
                    Some(resolved) if !self.active.contains(&key) => {
                        let (total, _) = self.visit(resolved, names);
                        (total, total)
                    }
                    _ => (1, 0),
                }
            }
            _ => (1, 0),
        }
    }

    fn sum<'a>(
        &mut self,
        children: impl Iterator<Item = &'a AvroSchema>,
        names: &NamesRef<'_>,
    ) -> (u64, u64) {
        children.fold((1, 0), |(total, reused), child| {
            let (child_total, child_reused) = self.visit(child, names);
            (
                total.saturating_add(child_total),
                reused.saturating_add(child_reused),
            )
        })
    }
}

#[cfg(test)]
mod tests;
