use crate::support::{ensure, with_conversions, Rng};
use iqleb_core::OutputFormat;
use std::io::Write;
use std::path::{Path, PathBuf};

const GRID: u32 = 100;

pub fn model_obj() -> PathBuf {
    ensure("model.obj", write_obj)
}

pub fn model_fixtures() -> Vec<(&'static str, PathBuf)> {
    with_conversions("obj", model_obj(), "model", &model_targets())
}

pub fn model_targets() -> [OutputFormat; 3] {
    [OutputFormat::Stl, OutputFormat::Obj, OutputFormat::Ply]
}

fn write_obj(path: &Path) {
    let mut out = crate::support::create(path);
    let mut rng = Rng::new(23);
    let side = GRID + 1;
    for y in 0..side {
        for x in 0..side {
            writeln!(out, "v {x} {y} {}.{:03}", rng.below(4), rng.below(1_000))
                .expect("write vertex");
        }
    }
    for y in 0..GRID {
        for x in 0..GRID {
            let corner = y * side + x + 1;
            writeln!(
                out,
                "f {corner} {} {}\nf {} {} {}",
                corner + 1,
                corner + side,
                corner + 1,
                corner + side + 1,
                corner + side,
            )
            .expect("write faces");
        }
    }
    out.flush().expect("flush obj");
}
