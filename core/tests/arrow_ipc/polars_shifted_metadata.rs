use super::legacy_messages::{assemble, Counts, Layout, Part};
use crate::common::write_file;
use arrow::datatypes::{DataType, Field, Schema};
use arrow::ipc::MetadataVersion;
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use std::collections::HashMap;
use std::path::PathBuf;

const DAMAGED: &str = "the metadata of a record batch in the Arrow IPC file is damaged";

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/arrow-polars-shifted-metadata")
        .join(name);
    std::fs::read(path).unwrap()
}

fn outcome(data: &[u8]) -> Result<String, String> {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "polars.arrow", data);
    let output = dir.path().join("out.jsonl");
    let options = ConvertOptions {
        to: OutputFormat::Jsonl,
        ..Default::default()
    };
    let scrub = |e: iqleb_core::IqlebError| {
        e.to_string()
            .replace(&dir.path().display().to_string(), "<dir>")
    };
    let converted = convert(&input, &output, &options, |_| {}).map_err(scrub);
    let inspected = iqleb_core::inspect(&input, None).map_err(scrub);
    match (converted, inspected) {
        (Ok(_), Ok(_)) => Ok(std::fs::read_to_string(output).unwrap()),
        (Err(error), Err(other)) => {
            assert_eq!(error, other);
            Err(error)
        }
        (convert, inspect) => panic!("convert {convert:?} but inspect {inspect:?}"),
    }
}

fn inline_view(text: &str) -> Vec<u8> {
    let mut view = (text.len() as u32).to_le_bytes().to_vec();
    view.extend_from_slice(text.as_bytes());
    view.resize(16, 0);
    view
}

fn views(texts: &[&str]) -> Vec<u8> {
    texts.iter().flat_map(|text| inline_view(text)).collect()
}

fn part(
    views: usize,
    dictionary: Option<i64>,
    nodes: Vec<(i64, i64)>,
    buffers: Vec<Vec<u8>>,
) -> Part {
    Part {
        views,
        dictionary,
        delta: false,
        rows: nodes[0].0,
        nodes,
        buffers,
        compression: None,
        metadata: HashMap::new(),
    }
}

fn view_layout(counts: Counts) -> Layout {
    Layout {
        version: MetadataVersion::V5,
        schema: Schema::new(vec![Field::new("s", DataType::Utf8View, true)]),
        schema_message_metadata: HashMap::new(),
        parts: vec![part(
            1,
            None,
            vec![(3, 1)],
            vec![vec![0b101], views(&["a", "", "bcd"])],
        )],
        counts,
    }
}

fn dictionary_layout(counts: Counts) -> Layout {
    #[allow(deprecated)]
    let field = Field::new_dict(
        "c",
        DataType::Dictionary(Box::new(DataType::Int8), Box::new(DataType::Utf8View)),
        false,
        0,
        false,
    );
    Layout {
        version: MetadataVersion::V5,
        schema: Schema::new(vec![field]),
        schema_message_metadata: HashMap::new(),
        parts: vec![
            part(
                1,
                Some(0),
                vec![(2, 0)],
                vec![Vec::new(), views(&["x", "yz"])],
            ),
            part(0, None, vec![(3, 0)], vec![Vec::new(), vec![1, 0, 1]]),
        ],
        counts,
    }
}

#[test]
fn a_hand_built_string_view_column_with_the_polars_variadic_counts_layout_converts() {
    let aligned = outcome(&assemble(&view_layout(Counts::Aligned))).unwrap();
    assert_eq!(aligned, "{\"s\":\"a\"}\n{\"s\":null}\n{\"s\":\"bcd\"}\n");
    assert_eq!(
        outcome(&assemble(&view_layout(Counts::Polars))),
        Ok(aligned)
    );
}

#[test]
fn a_hand_built_categorical_column_with_the_polars_variadic_counts_layout_converts() {
    let aligned = outcome(&assemble(&dictionary_layout(Counts::Aligned))).unwrap();
    assert_eq!(aligned, "{\"c\":\"yz\"}\n{\"c\":\"x\"}\n{\"c\":\"yz\"}\n");
    assert_eq!(
        outcome(&assemble(&dictionary_layout(Counts::Polars))),
        Ok(aligned)
    );
}

#[test]
fn the_polars_1_27_file_of_the_issue_converts_to_one_row() {
    assert_eq!(
        outcome(&fixture("polars_1_27_one_string.arrow")),
        Ok("{\"s\":\"a\"}\n".to_string())
    );
}

#[test]
fn polars_view_files_convert_to_the_cells_of_the_compat_oldest_twin() {
    for version in ["1_10", "1_27"] {
        let twin = outcome(&fixture(&format!("polars_{version}_mixed_oldest.arrow"))).unwrap();
        assert_eq!(twin.lines().count(), 3);
        for name in ["mixed", "mixed_lz4"] {
            assert_eq!(
                outcome(&fixture(&format!("polars_{version}_{name}.arrow"))),
                Ok(twin.clone()),
                "{version} {name}"
            );
        }
    }
}

#[test]
fn polars_view_files_without_rows_convert_to_no_rows() {
    for version in ["1_10", "1_27"] {
        assert_eq!(
            outcome(&fixture(&format!("polars_{version}_zero_rows.arrow"))),
            Ok(String::new()),
            "{version}"
        );
    }
}

#[test]
fn a_polars_file_without_view_columns_converts() {
    assert_eq!(
        outcome(&fixture("polars_1_27_without_views.arrow")),
        Ok("{\"i\":1,\"f\":0.5,\"b\":true}\n{\"i\":2,\"f\":1.5,\"b\":false}\n{\"i\":3,\"f\":null,\"b\":null}\n".to_string())
    );
}

const CAT_STR_ROWS: &str = "{\"c\":\"a\",\"s\":\"xxxxxxxxxxxxxxxxxxxx\"}\n{\"c\":\"b\",\"s\":\"y\"}\n{\"c\":\"a\",\"s\":null}\n";

#[test]
fn polars_1_0_categorical_files_convert_to_the_rows_polars_wrote() {
    for name in ["cat_str", "cat_str_lz4", "cat_str_zstd"] {
        assert_eq!(
            outcome(&fixture(&format!("polars_1_0_{name}.arrow"))),
            Ok(CAT_STR_ROWS.to_string()),
            "{name}"
        );
    }
    assert_eq!(
        outcome(&fixture("polars_1_0_cat_str_multi.arrow")),
        Ok(CAT_STR_ROWS.repeat(2))
    );
    assert_eq!(
        outcome(&fixture("polars_1_0_cat_str_empty.arrow")),
        Ok(String::new())
    );
}

#[test]
fn polars_1_0_enum_and_nested_categorical_files_convert() {
    assert_eq!(
        outcome(&fixture("polars_1_0_enum.arrow")),
        Ok("{\"e\":\"x\"}\n{\"e\":\"y\"}\n{\"e\":\"x\"}\n".to_string())
    );
    assert_eq!(
        outcome(&fixture("polars_1_0_struct_cat.arrow")),
        Ok("{\"sc\":\"{\\\"a\\\":\\\"q\\\",\\\"b\\\":\\\"r\\\"}\"}\n".repeat(3))
    );
    assert_eq!(
        outcome(&fixture("polars_1_0_list_cat.arrow")),
        Ok("{\"lc\":\"[\\\"a\\\"]\"}\n{\"lc\":\"[\\\"b\\\"]\"}\n{\"lc\":\"[]\"}\n".to_string())
    );
}

fn dictionary_and_view_layout(counts: Counts) -> Layout {
    #[allow(deprecated)]
    let field = Field::new_dict(
        "c",
        DataType::Dictionary(Box::new(DataType::Int8), Box::new(DataType::Utf8View)),
        false,
        0,
        false,
    );
    Layout {
        version: MetadataVersion::V5,
        schema: Schema::new(vec![field, Field::new("s", DataType::Utf8View, true)]),
        schema_message_metadata: HashMap::new(),
        parts: vec![
            part(
                1,
                Some(0),
                vec![(2, 0)],
                vec![Vec::new(), views(&["x", "yz"])],
            ),
            part(
                2,
                None,
                vec![(3, 0), (3, 0)],
                vec![
                    Vec::new(),
                    vec![1, 0, 1],
                    Vec::new(),
                    views(&["p", "q", "r"]),
                ],
            ),
        ],
        counts,
    }
}

#[test]
fn aligned_counts_with_a_dictionary_entry_are_read_through_the_footer_preflight() {
    let rows =
        "{\"c\":\"yz\",\"s\":\"p\"}\n{\"c\":\"x\",\"s\":\"q\"}\n{\"c\":\"yz\",\"s\":\"r\"}\n";
    assert_eq!(
        outcome(&assemble(&dictionary_and_view_layout(Counts::Aligned))),
        Ok(rows.to_string())
    );
    assert_eq!(
        outcome(&assemble(&dictionary_and_view_layout(Counts::Polars))),
        Ok(rows.to_string())
    );
}

fn second_message(data: &[u8]) -> usize {
    (8..data.len() - 8)
        .step_by(8)
        .filter(|&at| data[at..at + 4] == [0xff; 4])
        .nth(1)
        .unwrap()
}

#[test]
fn a_shifted_message_whose_root_offset_points_outside_it_is_still_damaged() {
    for mut data in [
        fixture("polars_1_27_one_string.arrow"),
        assemble(&view_layout(Counts::Polars)),
    ] {
        let at = second_message(&data) + 8;
        data[at..at + 4].copy_from_slice(&0x7fff_fff0u32.to_le_bytes());
        let error = outcome(&data).unwrap_err();
        assert!(error.ends_with(DAMAGED), "{error}");
    }
}

#[test]
fn a_polars_message_with_a_variadic_counts_vector_that_does_not_fit_is_still_damaged() {
    for (at, value) in [
        (192usize, 0x7fff_fff0u32),
        (192, 0),
        (216, 0x00ff_ffff),
        (216, u32::MAX),
    ] {
        let mut data = fixture("polars_1_27_one_string.arrow");
        data[at..at + 4].copy_from_slice(&value.to_le_bytes());
        let error = outcome(&data).unwrap_err();
        assert!(error.ends_with(DAMAGED), "{at} {value}: {error}");
    }
}
