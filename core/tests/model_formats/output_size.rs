use std::fmt::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};

use iqleb_core::model::ModelFormat::{Obj, Ply, Stl};
use iqleb_core::model::{estimated_output_bytes, Material, Model, ModelLimits, Range};

use super::support::{fixture, read, triangle, write};
use crate::common::parallel;

#[test]
fn the_estimate_is_never_below_what_is_written() {
    for (name, from) in [
        ("cube.obj", Obj),
        ("cube.ascii.ply", Ply),
        ("cube.le.ply", Ply),
        ("cube.binary.stl", Stl),
        ("cube.ascii.stl", Stl),
    ] {
        let model = read(from, &fixture(name));
        for to in [Stl, Obj, Ply] {
            let written = write(&model, to).len() as u64;
            let estimate = estimated_output_bytes(&model, to);
            assert!(
                estimate >= written,
                "{name} to {to:?}: {estimate} < {written}"
            );
        }
    }
}

#[test]
fn the_binary_sizes_are_exact_apart_from_the_header() {
    let model = read(Stl, &fixture("cube.binary.stl"));
    assert_eq!(estimated_output_bytes(&model, Stl), 84 + 50 * 12);
    let ply = estimated_output_bytes(&model, Ply);
    assert!((36 * 12 + 12 * 13..36 * 12 + 12 * 13 + 1024).contains(&ply));
}

#[test]
fn an_output_at_the_limit_is_written_and_one_byte_more_is_refused() {
    let limits = ModelLimits {
        output_bytes: 1_000,
        ..ModelLimits::default()
    };
    assert!(limits.check_output(1_000).is_ok());
    let error = limits.check_output(1_001).unwrap_err();
    assert_eq!(error.refusal_code(), Some("model-output-bytes"));
    assert!(error.to_string().contains("above"));
}

#[test]
fn a_small_budget_lowers_the_output_limit() {
    let small = ModelLimits::for_budget(1 << 20);
    assert_eq!(small.output_bytes, (1 << 20) / 4);
    assert_eq!(
        ModelLimits::for_budget(usize::MAX).output_bytes,
        ModelLimits::default().output_bytes
    );
}

#[test]
fn the_estimates_for_a_single_triangle_are_pinned() {
    let plain = triangle();
    assert_eq!(estimated_output_bytes(&plain, Stl), 134);
    assert_eq!(estimated_output_bytes(&plain, Obj), 512 + 3 * 149 + 36);
    assert_eq!(estimated_output_bytes(&plain, Ply), 512 + 3 * 12 + 13);
    let headed = Model {
        header: vec!["ab".to_owned()],
        normals: Some(vec![[0.0; 3]; 3]),
        colors: Some(vec![[0; 4]; 3]),
        ..triangle()
    };
    assert_eq!(estimated_output_bytes(&headed, Ply), 512 + 11 + 3 * 28 + 13);
}

#[test]
fn the_obj_estimate_counts_attributes_names_and_materials() {
    let model = Model {
        uvs: Some(vec![[0.0; 2]; 3]),
        normals: Some(vec![[0.0; 3]; 3]),
        ranges: vec![Range {
            object: Some("o".into()),
            group: Some("gg".into()),
            material: Some(0),
            first: 0,
            count: 1,
        }],
        materials: vec![Material {
            name: "m".to_owned(),
            color: None,
            texture: Some("t.png".to_owned()),
        }],
        ..triangle()
    };
    assert_eq!(
        estimated_output_bytes(&model, Obj),
        512 + 3 * 149 + 3 * 101 + 3 * 149 + 102 + 34 + 100
    );
}

fn longest_text_of(bits: impl Iterator<Item = u32>) -> usize {
    let mut text = String::new();
    let mut longest = 0;
    for bits in bits {
        text.clear();
        write!(text, "{}", -f32::from_bits(bits)).unwrap();
        longest = longest.max(text.len());
    }
    longest
}

fn longest_float_text() -> usize {
    let longest = AtomicUsize::new(0);
    let pieces: Vec<_> = (0u32..0x0400_0000).step_by(0x10_0000).collect();
    parallel::for_each(&pieces, |&first| {
        longest.fetch_max(longest_text_of(first..first + 0x10_0000), Ordering::Relaxed);
    });
    let sampled = (0x0400_0000u32..=0x7F7F_FFFF).step_by(997);
    longest
        .into_inner()
        .max(longest_text_of(sampled.chain([f32::MAX.to_bits()])))
}

fn vertex_line_charge() -> u64 {
    let with = |vertices: usize| Model {
        positions: vec![[0.0; 3]; vertices],
        triangles: vec![[0, 1, 2]],
        ..Model::default()
    };
    estimated_output_bytes(&with(4), Obj) - estimated_output_bytes(&with(3), Obj)
}

#[test]
fn the_obj_vertex_charge_covers_the_longest_float_text() {
    let longest = longest_float_text() as u64;
    assert_eq!(longest, 48);
    assert!(vertex_line_charge() > 2 + 3 * longest + 2);
}

#[test]
fn extreme_coordinates_never_exceed_the_obj_estimate() {
    let tiny = -f32::MIN_POSITIVE;
    let model = Model {
        positions: vec![[tiny; 3]; 3],
        uvs: Some(vec![[tiny; 2]; 3]),
        normals: Some(vec![[tiny; 3]; 3]),
        triangles: vec![[0, 1, 2]],
        ..Model::default()
    };
    let written = write(&model, Obj).len() as u64;
    assert!(written > 3 * 48 + 3 * 34 + 3 * 48);
    assert!(estimated_output_bytes(&model, Obj) >= written);
}

#[test]
fn a_material_name_repeated_by_ranges_is_charged_for_every_range() {
    let name = "m".repeat(1_000);
    let ranges = (0..1_000)
        .map(|at| Range {
            object: None,
            group: None,
            material: (at % 2 == 0).then_some(0),
            first: at,
            count: 1,
        })
        .collect();
    let model = Model {
        positions: vec![[0.0; 3]; 3],
        triangles: vec![[0, 1, 2]; 1_000],
        ranges,
        materials: vec![Material {
            name,
            color: None,
            texture: None,
        }],
        ..Model::default()
    };
    let written = write(&model, Obj).len() as u64;
    assert!(written > 500_000);
    assert!(estimated_output_bytes(&model, Obj) >= written);
}
