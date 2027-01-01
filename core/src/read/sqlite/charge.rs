use std::time::Duration;

use crate::cancel::{self, ConversionCancellation};
use crate::read::guard::{Budget, Charge};
use crate::IqlebError;

const STAGE: &str = "SQLite rows";
const STEP_BYTES: u64 = 1 << 20;
const STEPS_PER_BUDGET: u64 = 64;
const WAIT: Duration = Duration::from_millis(1);

pub(super) struct BatchCharge<'a> {
    budget: &'a Budget,
    cancellation: &'a ConversionCancellation,
    charges: Vec<Charge>,
    reserved: u64,
    used: u64,
}

impl<'a> BatchCharge<'a> {
    pub(super) fn new(budget: &'a Budget, cancellation: &'a ConversionCancellation) -> Self {
        Self {
            budget,
            cancellation,
            charges: Vec::new(),
            reserved: 0,
            used: 0,
        }
    }

    pub(super) fn add(&mut self, bytes: u64) -> Result<(), IqlebError> {
        self.used += bytes;
        while self.used > self.reserved {
            let step = STEP_BYTES.min(self.budget.limit() / STEPS_PER_BUDGET);
            let wanted = (self.used - self.reserved).max(step.min(self.budget.remaining()));
            let earlier_batches_hold_memory = self.budget.used() > self.reserved;
            match self.budget.reserve(STAGE, wanted) {
                Ok(charge) => {
                    self.charges.push(charge);
                    self.reserved += wanted;
                }
                Err(_) if earlier_batches_hold_memory => {
                    self.cancellation
                        .checkpoint(self.budget.path(), cancel::SQLITE_STEP)?;
                    std::thread::sleep(WAIT);
                }
                Err(refusal) => return Err(refusal),
            }
        }
        Ok(())
    }

    pub(super) fn is_half_the_budget_with(&self, bytes: u64) -> bool {
        self.used + bytes > self.budget.limit() / 2
    }

    pub(super) fn into_charges(self) -> Vec<Charge> {
        self.charges
    }
}
