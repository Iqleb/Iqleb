use crate::{InputFormat, OutputFormat};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts-export", ts(rename_all = "lowercase"))]
pub enum Family {
    Tabular,
    Image,
    Document,
    Presentation,
    Audio,
    Video,
    Subtitle,
    Archive,
    Font,
    Model,
}

impl Family {
    pub const ALL: [Self; 10] = [
        Self::Tabular,
        Self::Image,
        Self::Document,
        Self::Presentation,
        Self::Audio,
        Self::Video,
        Self::Subtitle,
        Self::Archive,
        Self::Font,
        Self::Model,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Family::Tabular => "tabular data",
            Family::Image => "image data",
            Family::Document => "document content",
            Family::Presentation => "presentation content",
            Family::Audio => "audio data",
            Family::Video => "video data",
            Family::Subtitle => "subtitle content",
            Family::Archive => "archive data",
            Family::Font => "font data",
            Family::Model => "3D model data",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FamilyAvailability {
    pub family: Family,
    pub registered_input: bool,
    pub registered_output: bool,
}

pub const FAMILY_AVAILABILITY: [FamilyAvailability; 10] = [
    family_availability(Family::Tabular),
    family_availability(Family::Image),
    family_availability(Family::Document),
    family_availability(Family::Presentation),
    family_availability(Family::Audio),
    family_availability(Family::Video),
    family_availability(Family::Subtitle),
    family_availability(Family::Archive),
    family_availability(Family::Font),
    family_availability(Family::Model),
];

const fn family_availability(family: Family) -> FamilyAvailability {
    let mut availability = FamilyAvailability {
        family,
        registered_input: false,
        registered_output: false,
    };
    let mut i = 0;
    while i < InputFormat::ALL.len() {
        availability.registered_input |= same_family(InputFormat::ALL[i].family(), family);
        i += 1;
    }
    let mut j = 0;
    while j < OutputFormat::ALL.len() {
        availability.registered_output |= same_family(OutputFormat::ALL[j].family(), family);
        j += 1;
    }
    availability
}

pub(crate) const fn same_family(a: Family, b: Family) -> bool {
    a as u8 == b as u8
}

const FAMILY_BRIDGES: &[(Family, OutputFormat)] = &[
    (Family::Image, OutputFormat::Pdf),
    (Family::Document, OutputFormat::Csv),
    (Family::Document, OutputFormat::Tsv),
    (Family::Document, OutputFormat::Psv),
    (Family::Document, OutputFormat::Json),
    (Family::Document, OutputFormat::Jsonl),
    (Family::Document, OutputFormat::Parquet),
    (Family::Document, OutputFormat::Arrow),
    (Family::Document, OutputFormat::Xlsx),
    (Family::Document, OutputFormat::Ods),
    (Family::Document, OutputFormat::Pptx),
    (Family::Tabular, OutputFormat::Markdown),
    (Family::Tabular, OutputFormat::Pdf),
    (Family::Presentation, OutputFormat::Pdf),
    (Family::Presentation, OutputFormat::Png),
    (Family::Presentation, OutputFormat::Jpeg),
    (Family::Archive, OutputFormat::Pdf),
    (Family::Subtitle, OutputFormat::PlainText),
    (Family::Video, OutputFormat::Wav),
    (Family::Video, OutputFormat::Aiff),
    (Family::Video, OutputFormat::Flac),
    (Family::Video, OutputFormat::M4a),
    (Family::Video, OutputFormat::Caf),
    (Family::Video, OutputFormat::Au),
];

pub const fn is_family_bridge(from: Family, to: OutputFormat) -> bool {
    let mut i = 0;
    while i < FAMILY_BRIDGES.len() {
        if same_family(FAMILY_BRIDGES[i].0, from) && to as u8 == FAMILY_BRIDGES[i].1 as u8 {
            return true;
        }
        i += 1;
    }
    false
}

pub(crate) const fn family_closed(
    inputs: &'static [InputFormat],
    outputs: &'static [OutputFormat],
) -> &'static [OutputFormat] {
    let mut i = 0;
    while i < inputs.len() {
        let mut j = 0;
        while j < outputs.len() {
            assert!(
                same_family(inputs[i].family(), outputs[j].family())
                    || is_family_bridge(inputs[i].family(), outputs[j]),
                "a row of the conversion matrix crosses format families outside a declared bridge"
            );
            j += 1;
        }
        i += 1;
    }
    outputs
}
