use iqleb_core::OutputFormat;

use super::shapefile_support::*;

fn refusal(bundle: &Bundle) -> String {
    convert_text(&bundle.shp, OutputFormat::Csv)
        .expect_err("the bundle should be refused")
        .to_string()
}

fn good() -> Bundle {
    Bundle::new(&files(1, &[point(1.0, 2.0)]), &simple_dbf(1))
}

#[test]
fn a_missing_dbf_or_shx_refuses_with_the_expected_name() {
    let message = refusal(&good().without("dbf"));
    assert!(message.contains("layer.dbf"), "{message}");
    let message = refusal(&good().without("shx"));
    assert!(message.contains("layer.shx"), "{message}");
}

#[test]
fn upper_case_siblings_beside_the_shp_are_found() {
    let dir = tempfile::tempdir().unwrap();
    let parts = files(1, &[point(1.0, 2.0)]);
    std::fs::write(dir.path().join("LAYER.shp"), &parts.shp).unwrap();
    std::fs::write(dir.path().join("LAYER.SHX"), &parts.shx).unwrap();
    std::fs::write(dir.path().join("LAYER.DBF"), simple_dbf(1)).unwrap();
    let text = convert_text(&dir.path().join("LAYER.shp"), OutputFormat::Csv).unwrap();
    assert!(text.starts_with("geometry,NAME,ID\nPOINT (1 2)"), "{text}");
}

#[test]
fn a_multipatch_file_refuses_by_name() {
    let bundle = Bundle::new(&files(31, &[raw(31, vec![0; 44])]), &simple_dbf(1));
    let message = refusal(&bundle);
    assert!(message.contains("MultiPatch"), "{message}");
}

#[test]
fn an_unknown_shape_type_or_a_bad_file_code_refuses() {
    let message = refusal(&Bundle::new(&files(99, &[]), &simple_dbf(0)));
    assert!(message.contains("99"), "{message}");
    let mut parts = files(1, &[point(1.0, 2.0)]);
    parts.shp[3] = 0;
    let message = refusal(&Bundle::new(&parts, &simple_dbf(1)));
    assert!(message.contains("9994"), "{message}");
}

#[test]
fn a_header_length_that_disagrees_with_the_file_refuses_before_reading() {
    let mut parts = files(1, &[point(1.0, 2.0)]);
    parts.shp[24..28].copy_from_slice(&0x7fff_0000i32.to_be_bytes());
    let message = refusal(&Bundle::new(&parts, &simple_dbf(1)));
    assert!(message.contains("declares"), "{message}");
    let mut short = files(1, &[point(1.0, 2.0)]);
    short.shp.truncate(110);
    let message = refusal(&Bundle::new(&short, &simple_dbf(1)));
    assert!(message.contains("declares"), "{message}");
}

#[test]
fn a_shp_cut_at_any_place_is_refused() {
    let whole = files(1, &[point(1.0, 2.0), point(3.0, 4.0)]).shp;
    for cut in 0..whole.len() {
        let mut parts = files(1, &[point(1.0, 2.0), point(3.0, 4.0)]);
        parts.shp.truncate(cut);
        refusal(&Bundle::new(&parts, &simple_dbf(2)));
    }
}

#[test]
fn an_index_and_a_table_that_disagree_on_the_record_count_refuse() {
    let message = refusal(&Bundle::new(
        &files(1, &[point(1.0, 2.0), point(3.0, 4.0)]),
        &simple_dbf(1),
    ));
    assert!(message.contains("2") && message.contains("1"), "{message}");
}

#[test]
fn an_index_entry_beyond_the_shp_refuses() {
    let mut parts = files(1, &[point(1.0, 2.0)]);
    parts.shx[100..104].copy_from_slice(&0x0fff_ffffi32.to_be_bytes());
    let message = refusal(&Bundle::new(&parts, &simple_dbf(1)));
    assert!(message.contains("beyond"), "{message}");
}

#[test]
fn hostile_counts_refuse_by_the_record_length_not_by_allocating() {
    let mut body = vec![0u8; 32];
    body.extend(1i32.to_le_bytes());
    body.extend(i32::MAX.to_le_bytes());
    body.extend(0i32.to_le_bytes());
    body.extend([0u8; 16]);
    let hostile = raw(3, body);
    let message = refusal(&Bundle::new(&files(3, &[hostile]), &simple_dbf(1)));
    assert!(message.contains("record 1"), "{message}");
    let mut multipoint = vec![0u8; 32];
    multipoint.extend(i32::MAX.to_le_bytes());
    let message = refusal(&Bundle::new(
        &files(8, &[raw(8, multipoint)]),
        &simple_dbf(1),
    ));
    assert!(message.contains("record 1"), "{message}");
}

#[test]
fn part_starts_out_of_range_or_out_of_order_refuse() {
    let mut body = vec![0u8; 32];
    body.extend(2i32.to_le_bytes());
    body.extend(2i32.to_le_bytes());
    body.extend(1i32.to_le_bytes());
    body.extend(0i32.to_le_bytes());
    body.extend([0u8; 32]);
    let message = refusal(&Bundle::new(&files(3, &[raw(3, body)]), &simple_dbf(1)));
    assert!(message.contains("part"), "{message}");
}

#[test]
fn a_record_of_another_type_than_the_file_refuses() {
    let message = refusal(&Bundle::new(
        &files(1, &[multipoint(&[(1.0, 2.0)])]),
        &simple_dbf(1),
    ));
    assert!(message.contains("record 1"), "{message}");
}

#[test]
fn a_non_finite_coordinate_refuses() {
    let message = refusal(&Bundle::new(
        &files(1, &[point(f64::NAN, 2.0)]),
        &simple_dbf(1),
    ));
    assert!(message.contains("record 1"), "{message}");
}

#[test]
fn an_attribute_named_geometry_refuses_by_name() {
    let table = dbf(0x03, &[text_column("geometry", 4)], &[live(&[b"x"])]);
    let message = refusal(&Bundle::new(&files(1, &[point(1.0, 2.0)]), &table));
    assert!(message.contains("geometry"), "{message}");
}

#[test]
fn an_unknown_cpg_value_refuses_naming_it() {
    let message = refusal(&good().with("cpg", b"KLINGON-7"));
    assert!(message.contains("KLINGON-7"), "{message}");
    assert!(message.contains("--input-encoding"), "{message}");
}

#[test]
fn an_oversized_prj_refuses() {
    let message = refusal(&good().with("prj", &vec![b'A'; 200_000]));
    assert!(message.contains(".prj"), "{message}");
}
