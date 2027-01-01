use super::*;

fn composited_count(path: &Path) -> usize {
    with_frames(path, |frames, _| {
        Ok(frames.collect::<Result<Vec<_>, _>>()?.len())
    })
    .unwrap()
    .unwrap()
}

fn assert_counted_without_compositing(path: &Path, expected: usize) {
    COMPOSITED_FRAMES.set(0);
    assert_eq!(frame_count(path).unwrap(), expected);
    assert_eq!(COMPOSITED_FRAMES.get(), 0);
}

#[test]
fn a_gif_with_many_tiny_frames_on_a_large_canvas_is_counted_without_compositing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bomb.gif");
    let bytes = gif_with_tiny_frames(6500, 200);
    assert!(bytes.len() < 8 * 1024);
    std::fs::write(&path, bytes).unwrap();
    assert_counted_without_compositing(&path, 200);
}

#[test]
fn a_webp_with_many_tiny_frames_on_a_large_canvas_is_counted_without_compositing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bomb.webp");
    let frames = vec![(0, 0, 1, [200, 40, 40, 255], 0); 200];
    std::fs::write(&path, fixture::webp(6500, true, &frames)).unwrap();
    assert_counted_without_compositing(&path, 200);
}

#[test]
fn descriptor_counts_match_the_composited_counts_of_every_fixture() {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = vec![animated_gif(dir.path())];
    for (name, bytes) in [
        ("disposal.gif", fixture::disposal_gif()),
        ("small.gif", gif_with_tiny_frames(8, 5)),
        ("anim.webp", fixture::animated_webp()),
        (
            "squares.webp",
            fixture::webp(64, false, &moving_squares([3, 1, 1, 0])),
        ),
    ] {
        paths.push(write_named(dir.path(), name, &bytes));
    }
    for path in paths {
        assert_eq!(
            frame_count(&path).unwrap(),
            composited_count(&path),
            "{path:?}"
        );
    }
}
