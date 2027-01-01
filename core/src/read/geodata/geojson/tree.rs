use std::fmt;

use serde::de::{DeserializeSeed, Deserializer, Error, MapAccess, SeqAccess, Visitor};

use crate::read::json::tree::{
    first_duplicate, retry_with_placeholder_overflow, Json, Literals, Record,
};

pub(super) fn parse(bytes: &[u8]) -> serde_json::Result<Json> {
    let parse = |literals: &Literals, bytes: &[u8]| {
        let mut json = serde_json::Deserializer::from_slice(bytes);
        let value = Seed(literals).deserialize(&mut json)?;
        json.end().map(|()| value)
    };
    let literals = Literals::new(bytes);
    parse(&literals, bytes)
        .or_else(|error| retry_with_placeholder_overflow(bytes, error, &literals, parse))
}

#[derive(Clone, Copy)]
struct Seed<'a>(&'a Literals<'a>);

impl<'de> DeserializeSeed<'de> for Seed<'_> {
    type Value = Json;

    fn deserialize<D: Deserializer<'de>>(self, json: D) -> Result<Json, D::Error> {
        json.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Seed<'_> {
    type Value = Json;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_unit<E>(self) -> Result<Json, E> {
        Ok(Json::Null)
    }

    fn visit_bool<E>(self, value: bool) -> Result<Json, E> {
        Ok(Json::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Json, E> {
        self.0.skip();
        Ok(Json::Int(value))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Json, E> {
        match i64::try_from(value) {
            Ok(value) => {
                self.0.skip();
                Ok(Json::Int(value))
            }
            Err(_) => Ok(Json::Num(self.0.next().into())),
        }
    }

    fn visit_f64<E>(self, _: f64) -> Result<Json, E> {
        Ok(Json::Num(self.0.next().into()))
    }

    fn visit_str<E>(self, value: &str) -> Result<Json, E> {
        Ok(Json::Str(value.to_owned()))
    }

    fn visit_string<E>(self, value: String) -> Result<Json, E> {
        Ok(Json::Str(value))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut access: A) -> Result<Json, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = access.next_element_seed(self)? {
            items.push(item);
        }
        Ok(Json::Array(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Json, A::Error> {
        let mut members = Record::new();
        while let Some(member) = access.next_entry_seed(std::marker::PhantomData, self)? {
            members.push(member);
        }
        match first_duplicate(&members) {
            Some(key) => {
                self.0.mark_duplicate();
                Err(Error::custom(format!("duplicate key '{key}' in an object")))
            }
            None => Ok(Json::Object(members)),
        }
    }
}
