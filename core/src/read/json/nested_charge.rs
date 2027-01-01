use super::tree::{Json, Literals};
use crate::read::guard::{Budget, Charge};
use crate::IqlebError;
use arrow::datatypes::{DataType, Fields, Schema};
use std::collections::HashMap;
use std::sync::Arc;

pub(super) const STOP: &str = "nested list memory exhausted";
pub(crate) const STAGE: &str = "JSON nested-list state";
const GRID_STAGE: &str = "JSON nested-object batch";
const GRID_CELL_BYTES: u64 = 16;
pub(super) const FLAT_ELEMENT_BYTES: u64 = 112;
pub(crate) const STREAM_ELEMENT_BYTES: u64 = 40;
pub(super) const LIST_IN_LIST_BYTES: u64 = 64;
pub(super) const OBJECT_IN_LIST_BYTES: u64 = 224;
pub(super) const NESTED_LIST_BYTES: u64 = 168;
pub(super) const NESTED_OBJECT_BYTES: u64 = 296;
pub(super) const NESTED_SCALAR_BYTES: u64 = 152;

pub(super) fn element_bytes(lists: u32, item: &Json) -> u64 {
    match (lists, item) {
        (..=1, Json::Array(_)) => LIST_IN_LIST_BYTES,
        (..=1, Json::Object(members)) if members.is_empty() => LIST_IN_LIST_BYTES,
        (..=1, Json::Object(_)) => OBJECT_IN_LIST_BYTES,
        (..=1, _) => FLAT_ELEMENT_BYTES,
        _ => nested_bytes(item),
    }
}

pub(super) fn member_bytes(lists: u32, item: &Json) -> u64 {
    if lists >= 1 {
        nested_bytes(item)
    } else {
        0
    }
}

fn nested_bytes(item: &Json) -> u64 {
    match item {
        Json::Array(_) => NESTED_LIST_BYTES,
        Json::Object(members) if members.is_empty() => NESTED_LIST_BYTES,
        Json::Object(_) => NESTED_OBJECT_BYTES,
        _ => NESTED_SCALAR_BYTES,
    }
}

pub(crate) fn member_slots(dt: &DataType) -> u64 {
    match dt {
        DataType::Struct(fields) => fields
            .iter()
            .map(|field| 1 + member_slots(field.data_type()))
            .sum(),
        _ => 0,
    }
}

#[derive(Default)]
pub(crate) struct ListPlan {
    pub(crate) slots: u64,
    pub(crate) item: Option<Arc<ListPlan>>,
    pub(crate) fields: HashMap<String, Arc<ListPlan>>,
}

impl ListPlan {
    pub(crate) fn of(dt: &DataType) -> Option<Arc<Self>> {
        match dt {
            DataType::List(field) => {
                let slots = member_slots(field.data_type());
                let below = Self::of(field.data_type());
                (slots > 0 || below.is_some()).then(|| {
                    let mut item = below.unwrap_or_default();
                    Arc::get_mut(&mut item).expect("a new plan").slots = slots;
                    Arc::new(Self {
                        item: Some(item),
                        ..Self::default()
                    })
                })
            }
            DataType::Struct(fields) => Self::of_fields(fields),
            _ => None,
        }
    }

    pub(crate) fn of_fields(fields: &Fields) -> Option<Arc<Self>> {
        let fields: HashMap<_, _> = fields
            .iter()
            .filter_map(|field| Some((field.name().clone(), Self::of(field.data_type())?)))
            .collect();
        (!fields.is_empty()).then(|| {
            Arc::new(Self {
                fields,
                ..Self::default()
            })
        })
    }

    fn cells(&self, value: &Json) -> u64 {
        match (value, &self.item) {
            (Json::Array(items), Some(item)) => {
                item.slots.saturating_mul(items.len() as u64)
                    + items.iter().map(|value| item.cells(value)).sum::<u64>()
            }
            (Json::Object(members), _) => members
                .iter()
                .filter_map(|(key, member)| Some(self.fields.get(key.as_str())?.cells(member)))
                .sum(),
            _ => 0,
        }
    }
}

pub(crate) struct NestedLedger {
    budget: Budget,
    held: Vec<Charge>,
    record_limit: Option<u64>,
}

impl NestedLedger {
    pub(crate) fn new(budget: Budget) -> Self {
        Self {
            budget,
            held: Vec::new(),
            record_limit: None,
        }
    }

    pub(crate) fn bounded_to(mut self, schema: &Schema) -> Self {
        self.record_limit = crate::write::parquet::record_bound(schema);
        self
    }

    pub(crate) fn literals<'a>(&self, bytes: &'a [u8]) -> Literals<'a> {
        Literals::bounded(
            bytes,
            self.budget
                .limit()
                .saturating_sub(self.budget.used())
                .min(self.record_limit.unwrap_or(u64::MAX)),
        )
    }

    pub(crate) fn settle(&mut self, literals: &Literals) -> Result<(), IqlebError> {
        if let Some(limit) = self
            .record_limit
            .filter(|limit| literals.charged() > *limit)
        {
            return Err(crate::write::parquet::record_refusal(
                self.budget.path(),
                STAGE,
                literals.charged(),
                limit,
            ));
        }
        match literals.charged() {
            0 => Ok(()),
            bytes => {
                self.held.push(self.budget.reserve(STAGE, bytes)?);
                Ok(())
            }
        }
    }

    pub(crate) fn grid(&self, cells: u64) -> Result<Charge, IqlebError> {
        self.budget
            .reserve(GRID_STAGE, cells.saturating_mul(GRID_CELL_BYTES))
    }

    pub(super) fn column_grid(&self, dt: &DataType, values: &[Json]) -> Result<Charge, IqlebError> {
        let items: u64 =
            ListPlan::of(dt).map_or(0, |plan| values.iter().map(|value| plan.cells(value)).sum());
        self.grid(
            (values.len() as u64)
                .saturating_mul(member_slots(dt))
                .saturating_add(items),
        )
    }

    pub(crate) fn holding(&self) -> usize {
        self.held.len()
    }

    pub(crate) fn release_since(&mut self, held: usize) {
        self.held.truncate(held);
    }

    pub(crate) fn release(&mut self) {
        self.held.clear();
    }
}

#[cfg(test)]
mod tests;
