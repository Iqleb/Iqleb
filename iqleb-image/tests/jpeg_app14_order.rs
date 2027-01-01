#[path = "support/jpeg_colour.rs"]
mod jpeg_colour;

use iqleb_image::read_header_from_memory;
use jpeg_colour::{
    adobe, assert_different, assert_same, pixels, JFIF, RAW_SAMPLES, RAW_SAMPLES_FOUR,
};

const PROGRESSIVE: &[u8] = include_bytes!("support/progressive.jpg");
const RESTARTS: &[u8] = include_bytes!("support/restart_markers.jpg");

fn short_adobe() -> Vec<u8> {
    vec![0xFF, 0xEE, 0, 9, b'A', b'd', b'o', b'b', b'e', 0, 100]
}

fn after_soi(base: &[u8], segments: &[Vec<u8>]) -> Vec<u8> {
    [&base[..2], &segments.concat(), &base[2..]].concat()
}

fn before_eoi(base: &[u8], segments: &[Vec<u8>]) -> Vec<u8> {
    let end = base.len() - 2;
    [&base[..end], &segments.concat(), &base[end..]].concat()
}

fn between_scans(base: &[u8], segments: &[Vec<u8>]) -> Vec<u8> {
    let scans: Vec<usize> = base
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| *pair == [0xFF, 0xDA])
        .map(|(at, _)| at)
        .collect();
    let at = scans[1];
    [&base[..at], &segments.concat(), &base[at..]].concat()
}

fn after_first_scan_data(base: &[u8], segments: &[Vec<u8>]) -> Vec<u8> {
    let scan = base
        .windows(2)
        .position(|pair| pair == [0xFF, 0xDA])
        .unwrap();
    let next = base[scan + 2..]
        .windows(2)
        .position(|pair| pair == [0xFF, 0xC4])
        .unwrap();
    let at = scan + 2 + next;
    [&base[..at], &segments.concat(), &base[at..]].concat()
}

fn without_jfif(base: &[u8]) -> Vec<u8> {
    [&base[..2], &base[20..]].concat()
}

#[test]
fn the_last_of_several_adobe_segments_decides_whatever_comes_before() {
    let rgb = pixels(&after_soi(RAW_SAMPLES, &[adobe(0)]));
    let ycbcr = pixels(&after_soi(RAW_SAMPLES, &[adobe(1)]));
    assert_different(&rgb, &ycbcr);
    for (segments, expected) in [
        (vec![adobe(255), adobe(0)], &rgb),
        (vec![adobe(3), adobe(0)], &rgb),
        (vec![adobe(0), adobe(255)], &ycbcr),
        (vec![adobe(1), adobe(0)], &rgb),
        (vec![adobe(0), adobe(1)], &ycbcr),
    ] {
        let bytes = after_soi(RAW_SAMPLES, &segments);
        assert_same(&pixels(&bytes), expected, "three components");
    }
}

#[test]
fn several_adobe_segments_decide_a_four_component_file_the_same_way() {
    let cmyk = pixels(&after_soi(RAW_SAMPLES_FOUR, &[adobe(0)]));
    let ycck = pixels(&after_soi(RAW_SAMPLES_FOUR, &[adobe(2)]));
    assert_different(&cmyk, &ycck);
    for (segments, expected) in [
        (vec![adobe(255), adobe(0)], &cmyk),
        (vec![adobe(0), adobe(255)], &ycck),
        (vec![adobe(3), adobe(2)], &ycck),
    ] {
        let bytes = after_soi(RAW_SAMPLES_FOUR, &segments);
        assert_same(&pixels(&bytes), expected, "four components");
    }
}

#[test]
fn an_adobe_segment_shorter_than_fourteen_bytes_is_ignored() {
    let rgb = pixels(&after_soi(RAW_SAMPLES, &[adobe(0)]));
    let ycbcr = pixels(&after_soi(RAW_SAMPLES, &[]));
    for (segments, expected) in [
        (vec![short_adobe()], &ycbcr),
        (vec![short_adobe(), adobe(0)], &rgb),
        (vec![adobe(0), short_adobe()], &rgb),
    ] {
        let bytes = after_soi(RAW_SAMPLES, &segments);
        assert_same(&pixels(&bytes), expected, "short segment");
        assert_eq!(read_header_from_memory(&bytes).unwrap().width, 24);
    }
}

#[test]
fn an_adobe_segment_after_the_first_scan_is_ignored() {
    let rgb = pixels(&after_soi(RAW_SAMPLES, &[adobe(0)]));
    let ycbcr = pixels(&after_soi(RAW_SAMPLES, &[]));
    assert_different(&rgb, &ycbcr);
    for (segments, expected) in [
        (vec![adobe(0)], &ycbcr),
        (vec![adobe(255)], &ycbcr),
        (vec![short_adobe()], &ycbcr),
    ] {
        let bytes = before_eoi(RAW_SAMPLES, &segments);
        assert_same(&pixels(&bytes), expected, "trailing segment");
    }
    let leading = [adobe(0)];
    let bytes = before_eoi(&after_soi(RAW_SAMPLES, &leading), &[adobe(1)]);
    assert_same(&pixels(&bytes), &rgb, "leading then trailing");
}

#[test]
fn an_adobe_segment_between_progressive_scans_is_ignored() {
    let base = without_jfif(PROGRESSIVE);
    let plain = pixels(&base);
    let rgb = pixels(&after_soi(&base, &[adobe(0)]));
    assert_different(&plain, &rgb);
    for transform in [0, 1, 255] {
        let bytes = between_scans(&base, &[adobe(transform)]);
        assert_same(&pixels(&bytes), &plain, "between scans");
    }
}

#[test]
fn the_pdf_route_reads_the_metadata_of_a_file_libjpeg_reads() {
    use iqleb_image::jpeg_stream;
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in [
        ("adobe3.jpg", after_soi(RAW_SAMPLES, &[adobe(3)])),
        ("last.jpg", after_soi(RAW_SAMPLES, &[adobe(255), adobe(0)])),
        ("short.jpg", after_soi(RAW_SAMPLES, &[short_adobe()])),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        let stream = jpeg_stream(&path).unwrap();
        assert!(stream.is_some_and(|stream| stream.width == 24), "{name}");
    }
}

#[test]
fn a_jfif_segment_after_the_first_scan_does_not_change_the_colour_space() {
    let jfif = JFIF.to_vec();
    let leading = after_soi(RAW_SAMPLES, &[adobe(0)]);
    let rgb = pixels(&leading);
    let ycbcr = pixels(&after_soi(RAW_SAMPLES, std::slice::from_ref(&jfif)));
    assert_different(&rgb, &ycbcr);
    assert_same(
        &pixels(&before_eoi(&leading, &[jfif])),
        &rgb,
        "trailing JFIF",
    );
}

#[test]
fn fill_bytes_before_a_marker_after_the_first_scan_do_not_hide_it() {
    let base = without_jfif(PROGRESSIVE);
    let plain = pixels(&base);
    let mut padded = vec![0xFF, 0xFF];
    padded.extend(&adobe(0)[1..]);
    let bytes = after_first_scan_data(&base, &[padded]);
    assert_same(&pixels(&bytes), &plain, "padded segment between scans");
}

#[test]
fn an_empty_app14_segment_is_skipped() {
    let rgb = pixels(&after_soi(RAW_SAMPLES, &[adobe(0)]));
    let plain = pixels(&after_soi(RAW_SAMPLES, &[]));
    let empty = vec![0xFF, 0xEE, 0, 2];
    assert_same(
        &pixels(&after_soi(RAW_SAMPLES, std::slice::from_ref(&empty))),
        &plain,
        "empty segment",
    );
    assert_same(
        &pixels(&after_soi(RAW_SAMPLES, &[empty.clone(), adobe(0)])),
        &rgb,
        "empty segment then Adobe",
    );
    let ycbcr = pixels(&after_soi(RAW_SAMPLES, &[adobe(1)]));
    assert_same(
        &pixels(&after_soi(RAW_SAMPLES, &[empty, adobe(3)])),
        &ycbcr,
        "empty segment then Adobe 3",
    );
}

#[test]
fn restart_markers_inside_the_scan_do_not_hide_a_later_adobe_segment() {
    let base = without_jfif(RESTARTS);
    assert_eq!(
        base.windows(2)
            .filter(|pair| pair[0] == 0xFF && (0xD0..=0xD7).contains(&pair[1]))
            .count(),
        5
    );
    let plain = pixels(&base);
    assert_different(&plain, &pixels(&after_soi(&base, &[adobe(0)])));
    for transform in [0, 255] {
        let bytes = before_eoi(&base, &[adobe(transform)]);
        assert_same(&pixels(&bytes), &plain, "after restart markers");
    }
}
