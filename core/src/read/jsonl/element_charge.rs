use memchr::memchr2;

use arrow::datatypes::Schema;
use std::sync::Arc;

use super::super::guard::Charge;
use super::super::json::{member_slots, ListPlan, NestedLedger, STREAM_ELEMENT_BYTES};
use crate::IqlebError;

pub(super) struct ElementCharge {
    ledger: NestedLedger,
    in_string: bool,
    escaped: bool,
    lists: u32,
    elements: u64,
    row_slots: u64,
    record: Option<Arc<ListPlan>>,
    open: Vec<Open>,
    key: Option<Vec<u8>>,
    member: Option<Arc<ListPlan>>,
    items: u64,
}

struct Open {
    plan: Option<Arc<ListPlan>>,
    list: bool,
    unstarted: bool,
    awaits_key: bool,
}

impl ElementCharge {
    pub(super) fn new(ledger: NestedLedger, schema: &Schema) -> Self {
        Self {
            ledger,
            in_string: false,
            escaped: false,
            lists: 0,
            elements: 0,
            row_slots: schema
                .fields()
                .iter()
                .map(|field| member_slots(field.data_type()))
                .sum(),
            record: ListPlan::of_fields(schema.fields()),
            open: Vec::new(),
            key: None,
            member: None,
            items: 0,
        }
    }

    pub(super) fn feed(&mut self, bytes: &[u8]) -> Result<(), IqlebError> {
        let mut at = 0;
        while at < bytes.len() {
            if self.in_string {
                if self.escaped {
                    self.escaped = false;
                    self.keep(&bytes[at..=at]);
                    at += 1;
                    continue;
                }
                let Some(offset) = memchr2(b'"', b'\\', &bytes[at..]) else {
                    self.keep(&bytes[at..]);
                    break;
                };
                self.keep(&bytes[at..at + offset]);
                at += offset;
                if bytes[at] == b'"' {
                    self.in_string = false;
                    self.close_key();
                } else {
                    self.escaped = true;
                    self.keep(b"\\");
                }
            } else {
                self.start(bytes[at]);
                match bytes[at] {
                    b'"' => {
                        self.in_string = true;
                        self.open_key();
                    }
                    b'[' => {
                        self.lists = self.lists.saturating_add(1);
                        self.enter(true);
                    }
                    b'{' => self.enter(false),
                    b']' => {
                        self.lists = self.lists.saturating_sub(1);
                        self.open.pop();
                    }
                    b'}' => {
                        self.open.pop();
                    }
                    b':' => {
                        if let Some(open) = self.open.last_mut() {
                            open.awaits_key = false;
                        }
                    }
                    b',' => {
                        if self.lists > 0 {
                            self.elements += 1;
                        }
                        self.next_entry();
                    }
                    b'\n' => {
                        self.settle()?;
                        self.lists = 0;
                        self.open.clear();
                    }
                    _ => {}
                }
            }
            at += 1;
        }
        self.check()
    }

    fn enter(&mut self, list: bool) {
        if self.record.is_none() {
            return;
        }
        let plan = match self.open.last() {
            None => self.record.clone(),
            Some(open) if open.list => open.plan.as_ref().and_then(|plan| plan.item.clone()),
            Some(_) => self.member.take(),
        };
        self.open.push(Open {
            plan,
            list,
            unstarted: list,
            awaits_key: !list,
        });
    }

    fn start(&mut self, byte: u8) {
        let Some(open) = self.open.last_mut() else {
            return;
        };
        if !open.unstarted || byte.is_ascii_whitespace() {
            return;
        }
        open.unstarted = false;
        if byte != b']' {
            self.count_item();
        }
    }

    fn next_entry(&mut self) {
        match self.open.last_mut() {
            Some(open) if open.list => self.count_item(),
            Some(open) => open.awaits_key = true,
            None => {}
        }
    }

    fn count_item(&mut self) {
        let item = self
            .open
            .last()
            .and_then(|open| open.plan.as_ref()?.item.as_ref());
        self.items = self.items.saturating_add(item.map_or(0, |item| item.slots));
    }

    fn open_key(&mut self) {
        let wanted = self.open.last().is_some_and(|open| {
            open.awaits_key
                && open
                    .plan
                    .as_ref()
                    .is_some_and(|plan| !plan.fields.is_empty())
        });
        self.key = wanted.then(|| vec![b'"']);
        self.member = None;
    }

    fn keep(&mut self, bytes: &[u8]) {
        if let Some(key) = &mut self.key {
            key.extend_from_slice(bytes);
        }
    }

    fn close_key(&mut self) {
        let Some(mut key) = self.key.take() else {
            return;
        };
        key.push(b'"');
        let plan = self.open.last().and_then(|open| open.plan.as_ref());
        self.member = serde_json::from_slice::<String>(&key)
            .ok()
            .and_then(|key| plan?.fields.get(&key).cloned());
    }

    pub(super) fn grid(&mut self, rows: usize) -> Result<Charge, IqlebError> {
        let items = std::mem::take(&mut self.items);
        self.ledger.grid(
            (rows as u64)
                .saturating_mul(self.row_slots)
                .saturating_add(items),
        )
    }

    pub(super) fn settle(&mut self) -> Result<(), IqlebError> {
        let lits = self.ledger.literals(&[]);
        lits.charge(self.elements.saturating_mul(STREAM_ELEMENT_BYTES));
        self.elements = 0;
        self.ledger.settle(&lits)
    }

    pub(super) fn release(&mut self) {
        self.ledger.release();
    }

    fn check(&mut self) -> Result<(), IqlebError> {
        let lits = self.ledger.literals(&[]);
        if lits.charge(self.elements.saturating_mul(STREAM_ELEMENT_BYTES)) {
            Ok(())
        } else {
            self.settle()
        }
    }
}
