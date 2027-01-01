use super::super::check_footer_metadata;
use super::support::{schema_element, uleb};
use crate::IqlebError;
use std::fs::File;

fn file_of(declarations: &[i32], leaves: usize) -> Vec<u8> {
    let count = declarations.len() + leaves;
    let mut body = vec![0x29, 0xF0 | 0x0C];
    uleb(count as u64, &mut body);
    for (index, declared) in declarations.iter().enumerate() {
        body.extend(schema_element(&format!("g{index}"), *declared));
    }
    for index in 0..leaves {
        body.extend(schema_element(&format!("c{index}"), 0));
    }
    body.push(0);
    let mut out = b"PAR1".to_vec();
    out.extend_from_slice(&body);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(b"PAR1");
    out
}

fn footer_check(declarations: &[i32], leaves: usize) -> Result<(), IqlebError> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.parquet");
    std::fs::write(&path, file_of(declarations, leaves)).unwrap();
    check_footer_metadata(&path, &mut File::open(&path).unwrap())
}

fn checked(declarations: &[i32], leaves: usize) -> Result<(), String> {
    footer_check(declarations, leaves).map_err(|e| format!("{}: {e}", e.kind()))
}

fn assert_damaged(declarations: &[i32], leaves: usize) {
    let message = checked(declarations, leaves).expect_err("refused");
    assert!(
        message.starts_with("invalid-data:")
            && message.contains("expected Parquet: the footer is damaged"),
        "{message}"
    );
}

#[test]
fn a_root_matching_the_elements_after_it_passes() {
    assert_eq!(checked(&[3], 3), Ok(()));
}

#[test]
fn a_root_one_past_the_elements_after_it_is_refused() {
    assert_damaged(&[4], 3);
}

#[test]
fn a_nested_group_matching_the_elements_after_it_passes() {
    assert_eq!(checked(&[1, 3], 3), Ok(()));
}

#[test]
fn a_nested_group_one_past_the_elements_after_it_is_refused() {
    assert_damaged(&[1, 4], 3);
}

#[test]
fn the_elements_already_passed_do_not_count_as_after_it() {
    assert_damaged(&[1, 5], 3);
    assert_damaged(&[1, 1, 4], 3);
}

#[test]
fn a_last_element_with_nothing_after_it_is_refused() {
    assert_damaged(&[1, 1], 0);
}

#[test]
fn a_declaration_far_past_the_elements_is_refused() {
    assert_damaged(&[i32::MAX], 3);
    assert_damaged(&[1, i32::MAX], 3);
}

#[test]
fn the_refusal_carries_the_damaged_footer_tag() {
    let error = footer_check(&[4], 3).unwrap_err();
    assert!(error
        .fields()
        .contains(&("detailTag", "parquet-footer-damaged".to_string())));
}

#[test]
fn a_negative_declaration_is_left_to_the_reader() {
    assert_eq!(checked(&[-1], 3), Ok(()));
    assert_eq!(checked(&[1, -5], 3), Ok(()));
}

#[test]
fn nesting_past_the_limit_is_reported_before_an_inconsistency_on_the_same_element() {
    let message = checked(&[1; 66], 0).expect_err("refused");
    assert!(message.starts_with("schema-too-deep:"), "{message}");
}

#[test]
fn an_inconsistency_before_the_deep_part_is_reported_as_damaged() {
    let mut declarations = vec![1000];
    declarations.extend([1; 70]);
    assert_damaged(&declarations, 0);
}
