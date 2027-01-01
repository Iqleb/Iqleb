use orc_rust::proto;
use prost::Message;
use std::collections::BTreeSet;
use std::fs::File;
use std::path::Path;

use super::admission::admit_types;
use super::compression::decompress_footer;
use super::errors::{invalid, undecodable};
use super::tail::{read_at, OrcTail, MAX_ORC_METADATA_BYTES};
use super::wire_counts::{count_footer, count_metadata, Refusal, MAX_ORC_LIST_ENTRIES};
use crate::nested::MAX_NESTED_DEPTH;
use crate::read::guard::{Budget, Charge};
use crate::{Detail, IqlebError, Ours};

const MAX_NAMED_ENCRYPTED_COLUMNS: usize = 5;

pub(super) fn validate_schema_tree(
    path: &Path,
    file: &File,
    tail: &OrcTail,
    budget: &Budget,
) -> Result<(bool, Charge), IqlebError> {
    let footer_bytes = decompress_footer(
        path,
        &read_section(path, file, tail.footer_start, tail.footer_len)?,
        tail.compression,
        MAX_ORC_METADATA_BYTES,
    )?;
    let counts = count_footer(&footer_bytes).map_err(|r| count_refusal(path, r))?;
    let charge = admit_types(path, budget, counts.types)?;
    let metadata = decompress_footer(
        path,
        &read_section(path, file, tail.metadata_start, tail.metadata_len)?,
        tail.compression,
        MAX_ORC_METADATA_BYTES,
    )
    .map_err(|_| undecodable(path))?;
    count_metadata(&metadata, &counts).map_err(|r| count_refusal(path, r))?;
    let footer = proto::Footer::decode(footer_bytes.as_slice()).map_err(|_| undecodable(path))?;

    let root = footer
        .types
        .first()
        .ok_or_else(|| undecodable(path))?
        .kind();
    if root != proto::r#type::Kind::Struct {
        return Err(IqlebError::ReadFailed {
            path: path.display().to_string(),
            detail: Detail::ours(Ours::OrcTopLevelNotStruct {
                root: type_name(root),
            }),
        });
    }

    if let Some(encryption) = footer
        .encryption
        .as_ref()
        .filter(|e| !e.variants.is_empty())
    {
        return Err(encrypted_refusal(path, &footer, encryption));
    }

    if let Some(declared) = footer.number_of_rows {
        let held = footer.stripes.iter().fold(0u64, |sum, stripe| {
            sum.saturating_add(stripe.number_of_rows.unwrap_or_default())
        });
        if declared != held {
            return Err(invalid(
                path,
                format!("the row counts in the footer disagree: it declares {declared} rows but its stripes hold {held}"),
            ));
        }
    }

    walk_types(path, &footer.types)?;
    let timestamps = footer
        .types
        .iter()
        .any(|ty| ty.kind() == proto::r#type::Kind::Timestamp);
    Ok((timestamps, charge))
}

fn read_section(path: &Path, file: &File, start: u64, len: u64) -> Result<Vec<u8>, IqlebError> {
    let mut section = vec![0u8; len as usize];
    read_at(file, start, &mut section).map_err(|e| IqlebError::io(path, e))?;
    Ok(section)
}

fn count_refusal(path: &Path, refusal: Refusal) -> IqlebError {
    if let Refusal::Over { what, count } = refusal {
        return invalid(
            path,
            format!(
                "the ORC footer or metadata lists {count} {what}, above Iqleb's {MAX_ORC_LIST_ENTRIES}-entry limit"
            ),
        );
    }
    undecodable(path)
}

const MAX_UNION_VARIANTS: usize = 127;

fn has_valid_arity(ty: &proto::Type) -> bool {
    use proto::r#type::Kind;
    match ty.kind() {
        Kind::Struct => ty.field_names.len() == ty.subtypes.len(),
        Kind::List => ty.subtypes.len() == 1,
        Kind::Map => ty.subtypes.len() == 2,
        Kind::Union => ty.subtypes.len() <= MAX_UNION_VARIANTS,
        _ => true,
    }
}

fn walk_types(path: &Path, types: &[proto::Type]) -> Result<(), IqlebError> {
    let mut depth = vec![0u8; types.len()];
    depth[0] = 1;
    let mut deepest = 1u8;
    for (index, ty) in types.iter().enumerate() {
        if !has_valid_arity(ty) {
            return Err(undecodable(path));
        }
        let child_depth = depth[index].saturating_add(1);
        for &child in &ty.subtypes {
            let child = child as usize;
            if child <= index || child >= types.len() || depth[child] != 0 {
                return Err(undecodable(path));
            }
            depth[child] = child_depth;
            deepest = deepest.max(child_depth);
        }
    }
    if deepest > MAX_NESTED_DEPTH as u8 {
        return Err(IqlebError::SchemaTooDeep {
            column: "ORC schema".to_string(),
            limit: MAX_NESTED_DEPTH,
        });
    }
    Ok(())
}

fn encrypted_refusal(
    path: &Path,
    footer: &proto::Footer,
    encryption: &proto::Encryption,
) -> IqlebError {
    let root = &footer.types[0];
    let mut firsts: Vec<(u32, usize)> = root.subtypes.iter().copied().zip(0..).collect();
    firsts.sort_unstable();
    let mut last_index = 0;
    let latest: Vec<usize> = firsts
        .iter()
        .map(|&(_, index)| {
            last_index = last_index.max(index);
            last_index
        })
        .collect();
    let columns: BTreeSet<usize> = encryption
        .variants
        .iter()
        .filter_map(|variant| {
            let id = variant.root.unwrap_or_default();
            if id as usize >= footer.types.len() {
                return None;
            }
            latest
                .get(
                    firsts
                        .partition_point(|&(first, _)| first <= id)
                        .checked_sub(1)?,
                )
                .copied()
        })
        .collect();
    let mut named: Vec<String> = columns
        .iter()
        .take(MAX_NAMED_ENCRYPTED_COLUMNS)
        .filter_map(|&index| root.field_names.get(index))
        .map(|name| format!("'{name}'"))
        .collect();
    if columns.len() > MAX_NAMED_ENCRYPTED_COLUMNS {
        named.push(format!(
            "and {} more",
            columns.len() - MAX_NAMED_ENCRYPTED_COLUMNS
        ));
    }
    let encrypted = if named.is_empty() {
        "some of its columns".to_string()
    } else {
        format!("the columns {}", named.join(", "))
    };
    IqlebError::DocumentRefused {
        path: path.display().to_string(),
        code: "encrypted",
        stage: "orc-footer",
        message: format!(
            "the ORC file encrypts {encrypted}; without their keys it holds only the writer's masks, not the data, and Iqleb does not read encrypted ORC, so export an unencrypted copy from the program that wrote it"
        ),
    }
}

fn type_name(kind: proto::r#type::Kind) -> String {
    use proto::r#type::Kind;
    match kind {
        Kind::Byte => "tinyint".to_owned(),
        Kind::Short => "smallint".to_owned(),
        Kind::Long => "bigint".to_owned(),
        Kind::List => "array".to_owned(),
        Kind::Union => "uniontype".to_owned(),
        Kind::TimestampInstant => "timestamp with local time zone".to_owned(),
        other => other.as_str_name().to_lowercase(),
    }
}
