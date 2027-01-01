use super::messages::{bounded_name, family_tag, unsupported_conversion_reason, ImageIndexUnit};
use super::os_failure::input_detail;
use super::DialectProblem;
use super::{AddonCode, IqlebError};
use crate::detail::Detail;

impl IqlebError {
    pub fn fields(&self) -> Vec<(&'static str, String)> {
        match self {
            IqlebError::Io { path, source } => {
                let mut fields = vec![("path", path.clone())];
                push_fragment(&mut fields, "detail", "detailTag", &input_detail(source));
                fields
            }
            IqlebError::UnsupportedInputFormat(e) => vec![("name", e.path.clone())],
            IqlebError::UnsupportedCompressedInput(e) => vec![("path", e.path.clone())],
            IqlebError::MissingAddon(e) => vec![
                ("path", e.path.clone()),
                ("format", e.format.name.to_string()),
            ],
            IqlebError::Addon {
                code,
                path,
                addon,
                reason,
            } => {
                let mut fields = vec![
                    ("path", path.clone()),
                    ("addon", addon.clone()),
                    ("reason", reason.clone()),
                ];
                if let AddonCode::Refused(code) = code {
                    fields.push(("code", code.to_string()));
                }
                fields
            }
            IqlebError::UnsupportedConversion { from, to } => vec![
                ("from", from.to_string()),
                ("to", to.to_string()),
                (
                    "reason",
                    unsupported_conversion_reason(*from, *to).0.to_string(),
                ),
                ("fromFamily", family_tag(from.family()).to_string()),
                ("toFamily", family_tag(to.family()).to_string()),
            ],
            IqlebError::DuplicateColumn { name, format } => {
                let mut fields = vec![("name", bounded_name(name))];
                if let Some(format) = format {
                    fields.push(("format", format.to_string()));
                }
                fields
            }
            IqlebError::OutputIsInput { path } => vec![("path", path.clone())],
            IqlebError::UnsupportedCompressedOutput { path, to } => {
                vec![("path", path.clone()), ("to", to.to_string())]
            }
            IqlebError::EmptyInput { path, detail }
            | IqlebError::NeedsMemory { path, detail }
            | IqlebError::ReadFailed { path, detail }
            | IqlebError::WriteFailed { path, detail } => {
                let mut fields = vec![("path", path.clone())];
                push_fragment(&mut fields, "detail", "detailTag", detail);
                fields
            }
            IqlebError::InvalidData {
                path,
                expected,
                detail,
            } => {
                let mut fields = vec![("path", path.clone())];
                push_fragment(&mut fields, "expected", "expectedTag", expected);
                push_fragment(&mut fields, "detail", "detailTag", detail);
                fields
            }
            IqlebError::SheetNotFound { name, available }
            | IqlebError::TableNotFound { name, available } => {
                vec![("name", name.clone()), ("available", available.clone())]
            }
            IqlebError::SheetIndexOutOfRange { index, count }
            | IqlebError::TableIndexOutOfRange { index, count } => {
                vec![("index", index.to_string()), ("count", count.to_string())]
            }
            IqlebError::FrameIndexOutOfRange { path, index, count } => vec![
                ("path", path.clone()),
                ("index", index.to_string()),
                ("count", count.to_string()),
                ("unit", ImageIndexUnit::for_path(path).tag().to_string()),
            ],
            IqlebError::InvalidPageSelector { given } => vec![("given", given.clone())],
            IqlebError::NoLosslessMode { format, detail } => {
                let mut fields = vec![("format", format.clone())];
                push_fragment(&mut fields, "detail", "detailTag", detail);
                fields
            }
            IqlebError::ExcelRowLimit { rows, at_least } => vec![
                ("rows", rows.to_string()),
                ("atLeast", at_least.to_string()),
            ],
            IqlebError::ExcelDateOutOfRange {
                path,
                column,
                value,
            } => vec![
                ("path", path.clone()),
                ("column", column.clone()),
                ("value", value.clone()),
            ],
            IqlebError::ExcelColumnLimit { columns } => vec![("columns", columns.to_string())],
            IqlebError::JsonFieldLimit { columns } => vec![("columns", columns.to_string())],
            IqlebError::JsonSchemaLimit { size } => vec![
                ("size", size.to_string()),
                (
                    "limit",
                    crate::read::json::MAX_JSON_SCHEMA_BYTES.to_string(),
                ),
            ],
            IqlebError::JsonRecordLimit { row, size } => vec![
                ("row", row.to_string()),
                ("size", size.to_string()),
                (
                    "limit",
                    crate::read::json::MAX_JSON_RECORD_BYTES.to_string(),
                ),
            ],
            IqlebError::ExcelCellLength {
                path,
                column,
                position,
                row,
                line,
                length,
            } => [
                ("path", path.clone()),
                ("column", column.clone()),
                ("position", position.to_string()),
                ("row", row.to_string()),
                ("length", length.to_string()),
            ]
            .into_iter()
            .chain(line.map(|line| ("line", line.to_string())))
            .collect(),
            IqlebError::DecompressionBomb {
                path,
                expanded,
                limit,
            } => vec![
                ("path", path.clone()),
                ("expanded", expanded.clone()),
                ("limit", limit.clone()),
            ],
            IqlebError::UnsupportedParquetColumn { column, datatype }
            | IqlebError::UnsupportedArrowColumn { column, datatype } => {
                vec![("column", column.clone()), ("datatype", datatype.clone())]
            }
            IqlebError::SchemaTooDeep { column, limit } => {
                vec![("column", column.clone()), ("limit", limit.to_string())]
            }
            IqlebError::ValueOutOfRange { column, detail, .. } => {
                let mut fields = vec![("column", column.clone())];
                push_fragment(&mut fields, "detail", "detailTag", detail);
                fields
            }
            IqlebError::TemporalOutOfRange {
                path,
                column,
                datatype,
                value,
            } => vec![
                ("path", path.clone()),
                ("column", column.clone()),
                ("datatype", (*datatype).to_owned()),
                ("value", value.clone()),
            ],
            IqlebError::MapKeyCollision { column, key, entry } => vec![
                ("column", column.clone()),
                ("key", key.clone()),
                ("entry", entry.to_string()),
            ],
            IqlebError::DocumentRefused {
                path,
                code,
                stage,
                message,
            } => {
                let tag = match *code {
                    "encrypted" => crate::detail::TAG_DOCUMENT_ENCRYPTED,
                    "io" => io_refusal_tag(stage, message),
                    _ => crate::detail::TAG_DOCUMENT_REFUSED,
                };
                let mut fields = vec![
                    ("path", path.clone()),
                    ("code", (*code).to_owned()),
                    ("stage", (*stage).to_owned()),
                    ("detail", message.clone()),
                    ("detailTag", tag.to_string()),
                ];
                if tag == crate::detail::TAG_OUTPUT_REPLACE_REFUSED {
                    let system = message
                        .strip_suffix(crate::detail::OUTPUT_REPLACE_REFUSED_ADVICE)
                        .and_then(|written| written.split_once(&format!("'{path}': ")));
                    fields.extend(system.map(|(_, text)| ("innerMessage", text.to_owned())));
                }
                fields
            }
            IqlebError::Cancelled { path, stage } => {
                vec![("path", path.clone()), ("stage", (*stage).to_owned())]
            }
            IqlebError::VerifyMismatch {
                output,
                expected_rows,
                actual_rows,
                expected_columns,
                actual_columns,
            } => vec![
                ("output", output.clone()),
                ("expectedRows", expected_rows.to_string()),
                ("actualRows", actual_rows.to_string()),
                ("expectedColumns", expected_columns.to_string()),
                ("actualColumns", actual_columns.to_string()),
            ],
            IqlebError::VerifyReadFailed { output, detail } => {
                let mut fields = vec![("output", output.clone())];
                push_fragment(&mut fields, "detail", "detailTag", detail);
                fields
            }
            IqlebError::VerifyImageMismatch {
                output,
                level,
                detail,
            } => {
                let mut fields = vec![("output", output.clone()), ("level", level.clone())];
                push_fragment(&mut fields, "detail", "detailTag", detail);
                fields
            }
            IqlebError::InvalidRowGroupSize { given } => vec![("given", given.to_string())],
            IqlebError::InvalidZstdLevel { given } => vec![("given", given.clone())],
            IqlebError::UnknownCodec { given } => vec![("given", given.clone())],
            IqlebError::UnsupportedStreamingOutput { to } => vec![("to", to.to_string())],
            IqlebError::UnsupportedOutputDelimiter { to } => vec![("to", to.to_string())],
            IqlebError::InvalidOutputDelimiter { delimiter, .. } => {
                vec![("delimiter", delimiter.clone())]
            }
            IqlebError::InvalidCsvDialect { problem } => match problem {
                DialectProblem::ControlCharacter { marker } => vec![
                    ("reason", "control-character".to_owned()),
                    ("marker", (*marker).to_owned()),
                ],
                DialectProblem::SameMarker { marker, other, .. } => vec![
                    ("reason", "same-marker".to_owned()),
                    ("marker", (*marker).to_owned()),
                    ("otherMarker", (*other).to_owned()),
                ],
            },
            IqlebError::InvalidLineEnding { given } => vec![("given", given.clone())],
            IqlebError::FidelityLoss { output, kinds, .. } => {
                vec![("output", output.clone()), ("kinds", kinds.clone())]
            }
            IqlebError::AudioRefused {
                refusal,
                message,
                params,
            }
            | IqlebError::ArchiveRefused {
                refusal,
                message,
                params,
            } => {
                let mut fields = vec![
                    ("refusal", (*refusal).to_owned()),
                    ("message", message.clone()),
                ];
                fields.extend(params.iter().cloned());
                fields
            }
            IqlebError::VideoRefused { refusal, message }
            | IqlebError::FontRefused { refusal, message }
            | IqlebError::ModelRefused { refusal, message } => vec![
                ("refusal", (*refusal).to_owned()),
                ("message", message.clone()),
            ],
        }
    }
}

fn push_fragment(
    fields: &mut Vec<(&'static str, String)>,
    text_name: &'static str,
    tag_name: &'static str,
    detail: &Detail,
) {
    fields.push((text_name, detail.to_string()));
    if let Some(tag) = detail.tag() {
        fields.push((tag_name, tag.to_string()));
    }
    fields.extend(detail.params());
}

fn io_refusal_tag(stage: &str, message: &str) -> &'static str {
    match stage {
        "epub-write" | "odt-write" => crate::detail::TAG_DOCUMENT_REFUSED,
        "atomic-output" if message.ends_with(crate::detail::OUTPUT_REPLACE_REFUSED_ADVICE) => {
            crate::detail::TAG_OUTPUT_REPLACE_REFUSED
        }
        _ => crate::detail::TAG_FOREIGN,
    }
}
