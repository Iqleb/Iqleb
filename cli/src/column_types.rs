use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

use iqleb_core::{ColumnType, CsvOptions, InputFormat, Inspection, NoteDetail, NoteKind};
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

pub type Mapping = (String, ColumnType);

const SCHEMA_FILE_VERSION: u64 = 1;
const MAX_SCHEMA_FILE_BYTES: u64 = 1024 * 1024;

const TYPE_NAMES: [(&str, ColumnType); 6] = [
    ("text", ColumnType::Text),
    ("int64", ColumnType::Int64),
    ("float64", ColumnType::Float64),
    ("boolean", ColumnType::Boolean),
    ("date32", ColumnType::Date32),
    ("timestamp", ColumnType::Timestamp),
];

fn parse_type(raw: &str) -> Result<ColumnType, String> {
    TYPE_NAMES
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(raw))
        .map(|(_, column_type)| *column_type)
        .ok_or_else(|| {
            format!(
                "unknown column type '{raw}'; use one of: {}",
                TYPE_NAMES.map(|(name, _)| name).join(", ")
            )
        })
}

fn type_name(column_type: ColumnType) -> &'static str {
    TYPE_NAMES
        .iter()
        .find(|(_, candidate)| *candidate == column_type)
        .map(|(name, _)| *name)
        .expect("every column type is named")
}

fn declaration(name: &str, raw_type: &str) -> Result<Mapping, String> {
    if name.is_empty() {
        return Err("a column name must not be empty".to_string());
    }
    Ok((name.to_string(), parse_type(raw_type)?))
}

pub fn parse_mapping(raw: &str) -> Result<Mapping, String> {
    let (name, raw_type) = raw
        .rsplit_once('=')
        .ok_or_else(|| format!("expected NAME=TYPE, got '{raw}'"))?;
    declaration(name, raw_type)
}

struct SchemaColumns(Vec<(String, String)>);

impl<'de> Deserialize<'de> for SchemaColumns {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Columns;
        impl<'de> Visitor<'de> for Columns {
            type Value = SchemaColumns;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("an object mapping column names to type names")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut columns: Vec<(String, String)> = Vec::new();
                let mut seen: HashSet<String> = HashSet::new();
                while let Some((name, raw_type)) = map.next_entry::<String, String>()? {
                    if !seen.insert(name.clone()) {
                        return Err(de::Error::custom(format!(
                            "column '{name}' is declared more than once"
                        )));
                    }
                    columns.push((name, raw_type));
                }
                Ok(SchemaColumns(columns))
            }
        }
        deserializer.deserialize_map(Columns)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SchemaFile {
    version: u64,
    columns: SchemaColumns,
}

fn read_schema_file(path: &Path) -> Result<String, String> {
    let metadata =
        std::fs::metadata(path).map_err(|error| format!("could not read it: {error}"))?;
    if !metadata.is_file() {
        return Err("it is not a regular file".to_string());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(MAX_SCHEMA_FILE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|error| format!("could not read it: {error}"))?;
    if bytes.len() as u64 > MAX_SCHEMA_FILE_BYTES {
        return Err(format!("it is larger than {MAX_SCHEMA_FILE_BYTES} bytes"));
    }
    if bytes.starts_with("\u{feff}".as_bytes()) {
        bytes.drain(..3);
    }
    String::from_utf8(bytes).map_err(|_| "it is not valid UTF-8".to_string())
}

fn load_schema_file(path: &Path) -> Result<Vec<Mapping>, String> {
    let refuse = |reason: String| format!("--schema-file {}: {reason}", path.display());
    let text = read_schema_file(path).map_err(refuse)?;
    let file: SchemaFile =
        serde_json::from_str(&text).map_err(|error| refuse(error.to_string()))?;
    if file.version != SCHEMA_FILE_VERSION {
        return Err(refuse(format!(
            "unsupported version {}; this iqleb reads version {SCHEMA_FILE_VERSION}",
            file.version
        )));
    }
    file.columns
        .0
        .iter()
        .map(|(name, raw_type)| {
            declaration(name, raw_type)
                .map_err(|reason| refuse(format!("column '{name}': {reason}")))
        })
        .collect()
}

pub fn resolve(
    command_line: Vec<Mapping>,
    schema_file: Option<&Path>,
) -> Result<Vec<Mapping>, String> {
    let mut named: HashSet<&str> = HashSet::new();
    for (name, _) in &command_line {
        if !named.insert(name.as_str()) {
            return Err(format!(
                "--column-type names column '{name}' more than once; give each column one type"
            ));
        }
    }
    let mut resolved = schema_file
        .map(load_schema_file)
        .transpose()?
        .unwrap_or_default();
    let mut at: HashMap<String, usize> = HashMap::new();
    for (index, (name, _)) in resolved.iter().enumerate() {
        at.entry(name.clone()).or_insert(index);
    }
    for (name, column_type) in command_line {
        match at.get(&name) {
            Some(&index) => resolved[index].1 = column_type,
            None => {
                at.insert(name.clone(), resolved.len());
                resolved.push((name, column_type));
            }
        }
    }
    Ok(resolved)
}

pub fn is_delimited_text(format: InputFormat) -> bool {
    matches!(
        format,
        InputFormat::Csv | InputFormat::Tsv | InputFormat::Psv | InputFormat::Txt
    )
}

pub fn refuse_unless_delimited(
    input: &Path,
    format: InputFormat,
    csv: &CsvOptions,
) -> Result<(), String> {
    if format == InputFormat::Fwf {
        return if csv.fixed_widths.is_some() {
            Ok(())
        } else {
            Err(format!(
                "'{}' is fixed-width text — it needs --fixed-widths with its column layout, such as 10,5,8 or 1-10,11-15.",
                input.display()
            ))
        };
    }
    if is_delimited_text(format) {
        return if csv.fixed_widths.is_some() && format != InputFormat::Txt {
            Err(format!(
                "'{}' is {format} — --fixed-widths only applies to .txt, .dat and .fwf inputs.",
                input.display()
            ))
        } else {
            Ok(())
        };
    }
    let mut flags = Vec::new();
    if !csv.column_types.is_empty() {
        flags.push("--column-type and --schema-file");
    }
    for (flag, used) in [
        ("--all-strings", csv.all_strings),
        ("--delimiter", csv.delimiter.is_some()),
        ("--quote", csv.quote.is_some()),
        ("--escape", csv.escape.is_some()),
        ("--comment", csv.comment.is_some()),
        ("--no-header", !csv.has_header),
        (
            "--input-encoding",
            csv.encoding.is_some()
                && !matches!(
                    format,
                    InputFormat::PlainText
                        | InputFormat::Dbf
                        | InputFormat::Shapefile
                        | InputFormat::Xpt
                        | InputFormat::Srt
                        | InputFormat::Vtt
                        | InputFormat::Ass
                        | InputFormat::Ssa
                        | InputFormat::Ttml
                        | InputFormat::Sbv
                        | InputFormat::MicroDvd
                        | InputFormat::Lrc
                ),
        ),
        ("--fixed-widths", csv.fixed_widths.is_some()),
    ] {
        if used {
            flags.push(flag);
        }
    }
    if flags.is_empty() {
        return Ok(());
    }
    let (last, rest) = flags.split_last().expect("flags is not empty");
    let named = if rest.is_empty() {
        last.to_string()
    } else {
        format!("{} and {last}", rest.join(", "))
    };
    let verb = if flags.len() == 1 && flags[0] != "--column-type and --schema-file" {
        "only applies"
    } else {
        "only apply"
    };
    let applies_to = if format == InputFormat::PlainText {
        "delimited text (CSV, TSV, PSV and TXT tables) inputs, not to a TXT read as a plain text document"
    } else {
        "delimited text (CSV, TSV, PSV and TXT) inputs"
    };
    Err(format!(
        "'{}' is {format} — {named} {verb} to {applies_to}.",
        input.display()
    ))
}

#[derive(Clone, Serialize)]
struct RequestedColumn {
    column: String,
    #[serde(rename = "type")]
    column_type: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ColumnTypesReport {
    requested: Vec<RequestedColumn>,
    fallbacks: Vec<NoteDetail>,
}

impl ColumnTypesReport {
    pub fn new(requested: &[Mapping], details: &[NoteDetail]) -> Option<Self> {
        (!requested.is_empty()).then(|| Self {
            requested: requested
                .iter()
                .map(|(column, column_type)| RequestedColumn {
                    column: column.clone(),
                    column_type: type_name(*column_type),
                })
                .collect(),
            fallbacks: details
                .iter()
                .filter(|detail| detail.kind == NoteKind::DeclaredTypeFallback)
                .cloned()
                .collect(),
        })
    }
}

#[derive(Serialize)]
pub struct RequestedColumnTypes {
    requested: Vec<RequestedColumn>,
}

impl RequestedColumnTypes {
    pub fn new(format: InputFormat, requested: &[Mapping]) -> Option<Self> {
        (!requested.is_empty() && (is_delimited_text(format) || format == InputFormat::Fwf)).then(
            || Self {
                requested: ColumnTypesReport::new(requested, &[])
                    .map(|report| report.requested)
                    .unwrap_or_default(),
            },
        )
    }

    pub fn summary(&self) -> String {
        self.requested
            .iter()
            .map(|column| format!("{}={}", column.column, column.column_type))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeclaredInspection<'a> {
    #[serde(flatten)]
    inspection: &'a Inspection,
    column_types: ColumnTypesReport,
}

pub fn inspection_json(
    inspection: &Inspection,
    requested: &[Mapping],
) -> Result<String, serde_json::Error> {
    match ColumnTypesReport::new(requested, &inspection.note_details) {
        Some(column_types) => serde_json::to_string_pretty(&DeclaredInspection {
            inspection,
            column_types,
        }),
        None => serde_json::to_string_pretty(inspection),
    }
}
