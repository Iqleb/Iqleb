use super::errors::read_error;
use super::open_reader;
use super::MAX_AVRO_ALLOCATION_BYTES;
use crate::{Detail, IqlebError};
use apache_avro::types::Value;
use serde::de::{EnumAccess, Error as _, MapAccess, SeqAccess, VariantAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::fmt;
use std::fs::File;
use std::path::Path;

pub(super) const MIN_AVRO_RECORD_BYTES: usize = 256;
const MAX_STRICT_ARRAY_ITEMS: usize = MAX_AVRO_ALLOCATION_BYTES / std::mem::size_of::<Value>();
const MAX_STRICT_MAP_ITEMS: usize =
    MAX_AVRO_ALLOCATION_BYTES / std::mem::size_of::<(String, Value)>();

struct StrictIgnored {
    estimated_bytes: usize,
}

impl StrictIgnored {
    fn scalar(actual_bytes: usize) -> Self {
        Self {
            estimated_bytes: actual_bytes,
        }
    }
}

impl<'de> Deserialize<'de> for StrictIgnored {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_any(StrictIgnoredVisitor)
    }
}

struct StrictIgnoredVisitor;

impl<'de> Visitor<'de> for StrictIgnoredVisitor {
    type Value = StrictIgnored;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a valid Avro value")
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(StrictIgnored::scalar(1))
    }

    fn visit_bool<E>(self, _value: bool) -> Result<Self::Value, E> {
        Ok(StrictIgnored::scalar(1))
    }

    fn visit_i64<E>(self, _value: i64) -> Result<Self::Value, E> {
        Ok(StrictIgnored::scalar(32))
    }

    fn visit_f64<E>(self, _value: f64) -> Result<Self::Value, E> {
        Ok(StrictIgnored::scalar(32))
    }

    fn visit_str<E>(self, value: &str) -> Result<Self::Value, E> {
        Ok(StrictIgnored::scalar(value.len()))
    }

    fn visit_bytes<E>(self, value: &[u8]) -> Result<Self::Value, E> {
        Ok(StrictIgnored::scalar(value.len()))
    }

    fn visit_seq<A>(self, mut values: A) -> Result<Self::Value, A::Error>
    where
        A: SeqAccess<'de>,
    {
        if values
            .size_hint()
            .is_some_and(|count| count > MAX_STRICT_ARRAY_ITEMS)
        {
            return Err(A::Error::custom(
                "Avro collection exceeds Iqleb's strict validation limit",
            ));
        }
        let mut count = 0usize;
        let mut estimated_bytes = 0usize;
        while let Some(value) = values.next_element::<StrictIgnored>()? {
            count = count.saturating_add(1);
            estimated_bytes = estimated_bytes.saturating_add(value.estimated_bytes);
            if count > MAX_STRICT_ARRAY_ITEMS || estimated_bytes > MAX_AVRO_ALLOCATION_BYTES {
                return Err(A::Error::custom(
                    "Avro collection exceeds Iqleb's strict validation limit",
                ));
            }
        }
        Ok(StrictIgnored { estimated_bytes })
    }

    fn visit_map<A>(self, mut values: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        if values
            .size_hint()
            .is_some_and(|count| count > MAX_STRICT_MAP_ITEMS)
        {
            return Err(A::Error::custom(
                "Avro collection exceeds Iqleb's strict validation limit",
            ));
        }
        let mut count = 0usize;
        let mut estimated_bytes = 0usize;
        while let Some(key) = values.next_key::<StrictIgnored>()? {
            let value = values.next_value::<StrictIgnored>()?;
            count = count.saturating_add(1);
            estimated_bytes = estimated_bytes
                .saturating_add(key.estimated_bytes)
                .saturating_add(value.estimated_bytes);
            if count > MAX_STRICT_MAP_ITEMS || estimated_bytes > MAX_AVRO_ALLOCATION_BYTES {
                return Err(A::Error::custom(
                    "Avro collection exceeds Iqleb's strict validation limit",
                ));
            }
        }
        Ok(StrictIgnored { estimated_bytes })
    }

    fn visit_enum<A>(self, value: A) -> Result<Self::Value, A::Error>
    where
        A: EnumAccess<'de>,
    {
        let (variant, access) = value.variant::<StrictIgnored>()?;
        access.unit_variant()?;
        Ok(StrictIgnored::scalar(variant.estimated_bytes))
    }
}

pub(super) fn validate_leading_null_unions(
    path: &Path,
    decoded_value_limit: u64,
) -> Result<(), IqlebError> {
    let file = File::open(path).map_err(|e| IqlebError::io(path, e))?;
    let (reader, _) = open_reader(path, file)?;
    let mut decoded_value_bytes = 0u64;
    for value in reader.into_deser_iter::<StrictIgnored>() {
        let value = value.map_err(|e| read_error(path, e))?;
        decoded_value_bytes = decoded_value_bytes
            .saturating_add(value.estimated_bytes.max(MIN_AVRO_RECORD_BYTES) as u64);
        if decoded_value_bytes > decoded_value_limit {
            return Err(IqlebError::NeedsMemory {
                path: path.display().to_string(),
                detail: Detail::avro_refused(format!(
                    "strict Avro validation exceeds the {decoded_value_limit}-byte expansion limit for this input"
                )),
            });
        }
    }
    Ok(())
}
