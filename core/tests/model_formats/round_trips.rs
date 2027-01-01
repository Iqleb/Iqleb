use iqleb_core::model::ModelFormat::{self, Obj, Ply, Stl};

use super::support::{corners, fixture, read, write};

#[test]
fn geometry_survives_every_pair_of_formats_in_every_order() {
    let sources = [
        (Stl, "cube.binary.stl"),
        (Stl, "cube.ascii.stl"),
        (Obj, "cube.obj"),
        (Ply, "cube.ascii.ply"),
        (Ply, "cube.le.ply"),
        (Ply, "cube.be.ply"),
    ];
    let formats: [ModelFormat; 3] = [Stl, Obj, Ply];
    for (format, name) in sources {
        let source = read(format, &fixture(name));
        let expected = corners(&source);
        for middle in formats {
            for last in formats {
                let through = read(middle, &write(&source, middle));
                let finished = read(last, &write(&through, last));
                assert_eq!(
                    corners(&finished),
                    expected,
                    "{name} via {middle:?} to {last:?}"
                );
                assert_eq!(finished.triangles.len(), source.triangles.len());
            }
        }
    }
}

#[test]
fn obj_and_ply_keep_vertex_order_and_shared_vertices() {
    let ply = read(Ply, &fixture("cube.le.ply"));
    let obj = read(Obj, &write(&ply, Obj));
    assert_eq!(obj.positions, ply.positions);
    assert_eq!(obj.triangles, ply.triangles);
    assert_eq!(obj.positions.len(), 8);
    let back = read(Ply, &write(&obj, Ply));
    assert_eq!(back.positions, ply.positions);
    assert_eq!(back.triangles, ply.triangles);
}

#[test]
fn stl_stores_one_vertex_per_triangle_corner() {
    let ply = read(Ply, &fixture("cube.le.ply"));
    let stl = read(Stl, &write(&ply, Stl));
    assert_eq!(stl.positions.len(), 36);
    assert_eq!(stl.triangles.len(), 12);
}

#[test]
fn computed_facet_normals_follow_the_winding() {
    let obj = read(Obj, b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\nf 1 3 2\n");
    let stl = read(Stl, &write(&obj, Stl));
    assert_eq!(
        stl.facet_normals.unwrap(),
        [[0.0, 0.0, 1.0], [0.0, 0.0, -1.0]]
    );
}

#[test]
fn a_degenerate_triangle_gets_a_zero_normal() {
    let obj = read(Obj, b"v 0 0 0\nv 1 0 0\nv 2 0 0\nf 1 2 3\n");
    let bytes = write(&obj, Stl);
    assert_eq!(&bytes[84..96], &[0u8; 12]);
}

#[test]
fn a_long_header_is_cut_at_a_character_boundary_into_eighty_bytes() {
    let mut model = read(Obj, b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n");
    model.header = vec![format!("a{}", "é".repeat(60))];
    let bytes = write(&model, Stl);
    let text = bytes[..80].split(|&byte| byte == 0).next().unwrap();
    assert_eq!(text.len(), 79);
    assert!(std::str::from_utf8(text).is_ok());
}
