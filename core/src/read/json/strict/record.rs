use serde::de::{DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};

use super::super::nested_charge::{element_bytes, member_bytes, STOP};
use super::super::tree::{first_duplicate, Json, Literals, Record};

#[cfg(test)]
thread_local! {
    pub(super) static STRICT_MAP_STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn count_steps(n: usize) {
    STRICT_MAP_STEPS.with(|steps| steps.set(steps.get() + n as u64));
}

pub(super) struct StrictRecord<'a>(pub(super) &'a Literals<'a>);

impl<'de> DeserializeSeed<'de> for StrictRecord<'_> {
    type Value = Record;

    fn deserialize<D>(self, deserializer: D) -> Result<Record, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for StrictRecord<'_> {
    type Value = Record;

    fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str("a JSON object without duplicate keys")
    }

    fn visit_map<M>(self, access: M) -> Result<Record, M::Error>
    where
        M: MapAccess<'de>,
    {
        strict_map("", self.0, access)
    }
}

fn strict_map<'de, M>(path: &str, lits: &Literals<'_>, mut access: M) -> Result<Record, M::Error>
where
    M: MapAccess<'de>,
{
    let mut record = Record::new();
    while let Some(key) = access.next_key::<String>()? {
        #[cfg(test)]
        count_steps(key.len() + 1);
        lits.push_key(&key);
        let value = access.next_value_seed(StrictValueSeed { path, lits })?;
        lits.pop_key();
        if !lits.charge(member_bytes(lits.lists(), &value)) {
            return Err(serde::de::Error::custom(STOP));
        }
        record.push((key, value));
    }
    match first_duplicate(&record) {
        Some(key) => {
            lits.mark_duplicate();
            Err(serde::de::Error::custom(format!(
                "duplicate key '{}' in record",
                lits.key_path(path, key)
            )))
        }
        None => Ok(record),
    }
}

pub(crate) struct StrictValueSeed<'a> {
    pub(crate) path: &'a str,
    pub(crate) lits: &'a Literals<'a>,
}

impl<'de> DeserializeSeed<'de> for StrictValueSeed<'_> {
    type Value = Json;

    fn deserialize<D>(self, deserializer: D) -> Result<Json, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_any(StrictValueVisitor {
            path: self.path,
            lits: self.lits,
        })
    }
}

pub(in crate::read::json) struct StrictValueVisitor<'a> {
    pub(in crate::read::json) path: &'a str,
    pub(in crate::read::json) lits: &'a Literals<'a>,
}

impl<'de> Visitor<'de> for StrictValueVisitor<'_> {
    type Value = Json;

    fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str("a JSON value without duplicate object keys")
    }

    fn visit_bool<E>(self, v: bool) -> Result<Json, E> {
        Ok(Json::Bool(v))
    }

    fn visit_i64<E>(self, v: i64) -> Result<Json, E> {
        self.lits.skip();
        Ok(Json::Int(v))
    }

    fn visit_u64<E>(self, v: u64) -> Result<Json, E> {
        match i64::try_from(v) {
            Ok(v) => {
                self.lits.skip();
                Ok(Json::Int(v))
            }
            Err(_) => Ok(Json::Num(self.lits.next().into())),
        }
    }

    fn visit_f64<E>(self, _: f64) -> Result<Json, E> {
        Ok(Json::Num(self.lits.next().into()))
    }

    fn visit_str<E>(self, v: &str) -> Result<Json, E> {
        Ok(Json::Str(v.to_string()))
    }

    fn visit_unit<E>(self) -> Result<Json, E> {
        Ok(Json::Null)
    }

    fn visit_seq<A>(self, mut access: A) -> Result<Json, A::Error>
    where
        A: SeqAccess<'de>,
    {
        let mut vec = Vec::new();
        self.lits.enter_list();
        while let Some(value) = access.next_element_seed(StrictValueSeed {
            path: self.path,
            lits: self.lits,
        })? {
            if !self.lits.charge(element_bytes(self.lits.lists(), &value)) {
                return Err(serde::de::Error::custom(STOP));
            }
            vec.push(value);
        }
        self.lits.leave_list();
        Ok(Json::Array(vec))
    }

    fn visit_map<M>(self, access: M) -> Result<Json, M::Error>
    where
        M: MapAccess<'de>,
    {
        strict_map(self.path, self.lits, access).map(Json::Object)
    }
}
