use std::borrow::Cow;

use crate::{route_maturity, InputFormat, OutputFormat};

pub const BETA_MENU_SUFFIX: &str = " (beta)";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "lowercase"))]
pub enum Maturity {
    Stable,
    Beta,
}

impl Maturity {
    pub const ALL: [Self; 2] = [Self::Stable, Self::Beta];

    pub const fn token(self) -> &'static str {
        match self {
            Maturity::Stable => "stable",
            Maturity::Beta => "beta",
        }
    }

    pub const fn is_beta(self) -> bool {
        matches!(self, Maturity::Beta)
    }
}

pub fn selection_maturity(inputs: &[InputFormat], output: OutputFormat) -> Maturity {
    if inputs
        .iter()
        .any(|&input| route_maturity(input, output) == Some(Maturity::Beta))
    {
        Maturity::Beta
    } else {
        Maturity::Stable
    }
}

pub fn menu_label_for(inputs: &[InputFormat], output: OutputFormat) -> Cow<'static, str> {
    match selection_maturity(inputs, output) {
        Maturity::Beta => Cow::Owned(format!("{}{BETA_MENU_SUFFIX}", output.menu_label())),
        Maturity::Stable => Cow::Borrowed(output.menu_label()),
    }
}
