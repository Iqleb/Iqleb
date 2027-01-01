#[path = "common/peak_alloc.rs"]
mod peak_alloc;

use peak_alloc::{peak_of, ReallocTrackingAllocator};

use iqleb_core::model::ModelFormat::Obj;
use iqleb_core::model::{read_model, Cancel, ModelLimits, MAX_LINE_BYTES};

#[global_allocator]
static ALLOCATOR: ReallocTrackingAllocator = ReallocTrackingAllocator;

const MIB: usize = 1 << 20;
const RANGES: usize = 2_000;

#[test]
fn alternating_materials_after_long_names_do_not_copy_the_names_per_range() {
    let name = "n".repeat(MAX_LINE_BYTES - 4);
    let mut text = format!("o {name}\ng {name}\nv 0 0 0\nv 1 0 0\nv 0 1 0\n");
    for _ in 0..RANGES / 2 {
        text += "usemtl A\nf 1 2 3\nusemtl B\nf 1 2 3\n";
    }
    let (model, peak) = peak_of(|| {
        read_model(
            Obj,
            text.as_bytes(),
            &ModelLimits::default(),
            &Cancel::never(),
        )
        .unwrap()
    });
    assert_eq!(model.ranges.len(), RANGES);
    assert!(peak < 4 * MIB, "{} MiB", peak / MIB);
}
