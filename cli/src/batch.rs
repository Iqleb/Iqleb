use crate::output::JobResult;
use iqleb_core::IqlebError;
use iqleb_core::{ConvertOptions, InputFormat};
use std::path::{Path, PathBuf};

mod collisions;
mod convert_many;
mod execute;
mod job;
mod log;
mod planning;
mod rollback;
#[cfg(test)]
pub(crate) mod tests;

pub(crate) use collisions::{check_output_collisions, ASSUMED_MERGES_CASE};
pub(crate) use convert_many::convert_many;
pub(crate) use execute::execute_batch;
pub(crate) use planning::plan_batch;
pub(crate) use rollback::blocked_slide_sets;

pub(crate) enum PlanError {
    Message(String),
    Core(IqlebError),
    NeedsAddon(Box<crate::addon::AddonPlan>),
}

impl PlanError {
    pub(crate) fn failed(&self, input: &Path, output: Option<&Path>) -> JobResult {
        match self {
            Self::Core(error) => JobResult::failed_core(input, output, error),
            _ => JobResult::failed(input, output, self.to_string()),
        }
    }
}

impl std::fmt::Display for PlanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Message(message) => f.write_str(message),
            Self::Core(error) => error.fmt(f),
            Self::NeedsAddon(plan) => f.write_str(&plan.label()),
        }
    }
}

impl From<String> for PlanError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

fn named_message(input: &Path, error: &IqlebError) -> String {
    match error {
        IqlebError::UnsupportedConversion { .. } => format!("{}: {error}", input.display()),
        _ => error.to_string(),
    }
}

fn message_naming(input: &Path, message: &str) -> String {
    let name = input.display();
    if message.starts_with(&format!("{name}: ")) || message.contains(&format!("'{name}'")) {
        message.to_owned()
    } else {
        format!("{name}: {message}")
    }
}

pub(crate) struct BatchJob {
    pub(crate) input: PathBuf,
    pub(crate) output: PathBuf,
    pub(crate) options: ConvertOptions,
    pub(crate) format: InputFormat,
    pub(crate) skip_empty_sheet: bool,
    pub(crate) fanout: bool,
    pub(crate) mirror_root: Option<PathBuf>,
}
