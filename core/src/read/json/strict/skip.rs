use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};

pub(in crate::read::json) struct Skip;

impl<'de> Deserialize<'de> for Skip {
    fn deserialize<D>(deserializer: D) -> Result<Skip, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_any(Skip)
    }
}

impl<'de> Visitor<'de> for Skip {
    type Value = Skip;

    fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_bool<E>(self, _: bool) -> Result<Skip, E> {
        Ok(Skip)
    }

    fn visit_i64<E>(self, _: i64) -> Result<Skip, E> {
        Ok(Skip)
    }

    fn visit_u64<E>(self, _: u64) -> Result<Skip, E> {
        Ok(Skip)
    }

    fn visit_f64<E>(self, _: f64) -> Result<Skip, E> {
        Ok(Skip)
    }

    fn visit_str<E>(self, _: &str) -> Result<Skip, E> {
        Ok(Skip)
    }

    fn visit_unit<E>(self) -> Result<Skip, E> {
        Ok(Skip)
    }

    fn visit_seq<A>(self, mut access: A) -> Result<Skip, A::Error>
    where
        A: SeqAccess<'de>,
    {
        while access.next_element::<Skip>()?.is_some() {}
        Ok(Skip)
    }

    fn visit_map<M>(self, mut access: M) -> Result<Skip, M::Error>
    where
        M: MapAccess<'de>,
    {
        while access.next_entry::<Skip, Skip>()?.is_some() {}
        Ok(Skip)
    }
}
