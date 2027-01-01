use super::*;

fn lowered_ceiling(frames: u64, side: u64) {
    guard::LOWERED_ANIMATION_CEILING.set(Some(frames * side * side));
}

fn assert_ceiling_refusal(err: ImageError, index: usize) {
    let message = err.to_string();
    assert!(matches!(err, ImageError::NeedsMemory { .. }), "{message}");
    assert!(message.contains("bomb"), "{message}");
    assert!(message.contains(&format!("frame {index}")), "{message}");
    assert!(message.contains("100×100"), "{message}");
    assert!(message.contains("ceiling"), "{message}");
}

fn ceiling_fixtures(dir: &Path) -> Vec<std::path::PathBuf> {
    let webp_frames = vec![(0, 0, 1, [200, 40, 40, 255], 0); 20];
    let apng_frames: Vec<fixture::ApngFrame> = (0..20)
        .map(|i| {
            let rect = if i == 0 {
                [0, 0, 100, 100]
            } else {
                [i, 0, 1, 1]
            };
            (rect, 0, 0, [200, 40, 40, 255])
        })
        .collect();
    vec![
        write_named(dir, "bomb.gif", &gif_with_tiny_frames(100, 20)),
        write_named(dir, "bomb.webp", &fixture::webp(100, true, &webp_frames)),
        write_png(
            dir,
            "bomb.png",
            &fixture::apng_with_disposals(100, 100, &apng_frames),
        ),
    ]
}

#[test]
fn a_frame_past_the_animation_ceiling_is_refused_and_earlier_frames_are_not() {
    let dir = tempfile::tempdir().unwrap();
    for path in ceiling_fixtures(dir.path()) {
        lowered_ceiling(5, 100);
        assert!(decode_frame(&path, 0).is_ok(), "{path:?}");
        assert!(decode_frame(&path, 4).is_ok(), "{path:?}");
        assert_ceiling_refusal(decode_frame(&path, 5).unwrap_err(), 5);
        assert_ceiling_refusal(decode_frame(&path, 19).unwrap_err(), 19);
    }
}

#[test]
fn the_animation_ceiling_is_one_billion_pixel_copies() {
    assert!(guard::check_animation_reach("bomb.gif", 999, 1000, 1000).is_ok());
    let err = guard::check_animation_reach("bomb.gif", 1000, 1000, 1000).unwrap_err();
    assert!(matches!(err, ImageError::NeedsMemory { .. }), "{err}");
    assert!(err.to_string().contains("1000000000 ceiling"), "{err}");
}

#[test]
fn streaming_an_animation_stops_at_the_ceiling_in_total() {
    let dir = tempfile::tempdir().unwrap();
    for path in ceiling_fixtures(dir.path()) {
        lowered_ceiling(5, 100);
        let mut delivered = 0;
        let mut refusal = None;
        let result = decode_frames(&path, |frame| {
            match frame {
                Ok(_) => delivered += 1,
                Err(err) => refusal = Some(err),
            }
            true
        });
        refusal = refusal.or(result.err());
        assert_eq!(delivered, 5, "{path:?}");
        assert_ceiling_refusal(refusal.unwrap(), 5);
    }
}

#[test]
fn an_animated_png_is_counted_only_below_the_ceiling() {
    let dir = tempfile::tempdir().unwrap();
    let path = ceiling_fixtures(dir.path()).remove(2);
    lowered_ceiling(20, 100);
    assert_eq!(frame_count(&path).unwrap(), 20);
    lowered_ceiling(19, 100);
    assert_ceiling_refusal(frame_count(&path).unwrap_err(), 19);
}

#[test]
fn a_late_frame_past_the_ceiling_is_refused_without_decoding_the_ones_before_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bomb.gif");
    std::fs::write(&path, gif_with_tiny_frames(5000, 500)).unwrap();
    COMPOSITED_FRAMES.set(0);
    let err = decode_frame(&path, 499).unwrap_err();
    assert!(matches!(err, ImageError::NeedsMemory { .. }), "{err}");
    assert_eq!(COMPOSITED_FRAMES.get(), 0);
}

#[test]
fn an_index_past_the_end_stays_out_of_range_whatever_the_ceiling() {
    let dir = tempfile::tempdir().unwrap();
    for path in ceiling_fixtures(dir.path()) {
        for index in [20, usize::MAX] {
            assert!(
                matches!(
                    decode_frame(&path, index).unwrap_err(),
                    ImageError::FrameOutOfRange { count: 20, .. }
                ),
                "{path:?} {index}"
            );
        }
    }
}

#[test]
fn the_fan_out_plan_refuses_exactly_when_the_last_frame_would_be_refused() {
    let dir = tempfile::tempdir().unwrap();
    for path in ceiling_fixtures(dir.path()) {
        lowered_ceiling(20, 100);
        assert_eq!(frame_layouts(&path).unwrap()[0].frames, 20, "{path:?}");
        guard::LOWERED_ANIMATION_CEILING.set(Some(20 * 100 * 100 - 1));
        assert_ceiling_refusal(frame_layouts(&path).unwrap_err(), 19);
    }
}

#[test]
fn the_fan_out_plan_never_refuses_a_single_frame_for_its_canvas() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_named(dir.path(), "one.gif", &gif_with_tiny_frames(100, 1));
    guard::LOWERED_ANIMATION_CEILING.set(Some(1));
    assert_eq!(frame_layouts(&path).unwrap()[0].frames, 1);
}

#[test]
fn the_fan_out_plan_refuses_a_two_frame_animation_over_the_ceiling() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_named(dir.path(), "bomb.gif", &gif_with_tiny_frames(100, 2));
    lowered_ceiling(1, 100);
    assert_ceiling_refusal(frame_layouts(&path).unwrap_err(), 1);
}
