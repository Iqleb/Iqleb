use iqleb_image::decode_frames;

fn covering_frames(side: u16, count: usize) -> (tempfile::TempDir, std::path::PathBuf) {
    let mut out = Vec::new();
    {
        let mut encoder =
            gif::Encoder::new(&mut out, side, side, &[0, 0, 0, 255, 255, 255]).unwrap();
        for index in 0..count {
            let pixels = vec![(index % 2) as u8; usize::from(side) * usize::from(side)];
            encoder
                .write_frame(&gif::Frame::from_indexed_pixels(side, side, pixels, None))
                .unwrap();
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("frames.gif");
    std::fs::write(&path, out).unwrap();
    (dir, path)
}

#[test]
fn the_frame_charge_is_per_frame_not_summed_over_the_frames() {
    let (_dir, path) = covering_frames(1000, 150);
    let mut decoded = 0;
    decode_frames(&path, |frame| {
        assert!(frame.is_ok(), "{:?}", frame.err());
        decoded += 1;
        true
    })
    .unwrap();
    assert_eq!(decoded, 150);
}
