use std::ffi::OsStr;

use clap::builder::{EnumValueParser, PossibleValue, TypedValueParser};
use clap::{Arg, Command, Error};
use iqleb_core::{addon_format, AddonFormat};

use crate::TargetFormat;

#[derive(Clone, Copy)]
pub enum Target {
    BuiltIn(TargetFormat),
    Addon(&'static AddonFormat),
}

impl Target {
    pub fn built_in(self) -> Option<TargetFormat> {
        match self {
            Target::BuiltIn(format) => Some(format),
            Target::Addon(_) => None,
        }
    }
}

#[derive(Clone)]
pub struct TargetParser;

impl TypedValueParser for TargetParser {
    type Value = Target;

    fn parse_ref(&self, cmd: &Command, arg: Option<&Arg>, value: &OsStr) -> Result<Target, Error> {
        let addon = value
            .to_str()
            .and_then(|value| addon_format(&value.to_ascii_lowercase()))
            .filter(|format| format.output_extension.is_some());
        match addon {
            Some(format) => Ok(Target::Addon(format)),
            None => EnumValueParser::<TargetFormat>::new()
                .parse_ref(cmd, arg, value)
                .map(Target::BuiltIn),
        }
    }

    fn possible_values(&self) -> Option<Box<dyn Iterator<Item = PossibleValue> + '_>> {
        let values: Vec<_> = EnumValueParser::<TargetFormat>::new()
            .possible_values()?
            .collect();
        Some(Box::new(values.into_iter()))
    }
}
