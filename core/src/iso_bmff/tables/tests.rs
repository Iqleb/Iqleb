use super::{edit_list, EditRow, TableFault};

fn entries(body: &[u8]) -> Vec<EditRow> {
    edit_list(body).unwrap().1.collect()
}

#[test]
fn version_zero_rows_widen_and_keep_negative_media_time() {
    let mut body = vec![0, 0, 0, 0, 0, 0, 0, 2];
    body.extend([0, 0, 3, 232, 0, 0, 0, 5, 0, 1, 0, 0]);
    body.extend([0, 0, 0, 7, 255, 255, 255, 255, 0, 2, 0, 3]);
    assert_eq!(entries(&body), [(1000, 5, 1, 0), (7, -1, 2, 3)]);
}

#[test]
fn version_one_rows_use_sixty_four_bit_fields() {
    let mut body = vec![1, 0, 0, 0, 0, 0, 0, 1];
    body.extend(1_u64.to_be_bytes());
    body.extend((-1_i64).to_be_bytes());
    body.extend([0, 1, 0, 0]);
    assert_eq!(entries(&body), [(1, -1, 1, 0)]);
}

#[test]
fn short_and_overcounted_bodies_are_refused() {
    assert_eq!(edit_list(&[0, 0, 0]).err(), Some(TableFault::NoVersion));
    assert_eq!(edit_list(&[0, 0, 0, 0, 0]).err(), Some(TableFault::NoCount));
    assert_eq!(
        edit_list(&[1, 0, 0, 0, 0, 0, 0, 1, 0]).err(),
        Some(TableFault::Overcount)
    );
}
