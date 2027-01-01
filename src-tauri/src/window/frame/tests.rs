use super::logical_size;

#[test]
fn a_saved_size_comes_back_to_the_same_pixels_at_every_scale() {
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
        for (width, height) in [(900, 600), (901, 601), (1_023, 767), (1_537, 865)] {
            let start = tauri::PhysicalSize::new(width, height);
            let mut size = start;
            for _ in 0..10 {
                let (width, height) = logical_size(size, scale);
                size = tauri::LogicalSize::new(width, height).to_physical(scale);
            }
            assert_eq!(size, start, "scale {scale}");
        }
    }
}
