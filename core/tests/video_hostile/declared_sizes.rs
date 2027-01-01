use iqleb_core::video::Container;

use super::support::*;

fn refused_cleanly_everywhere(bytes: &[u8], extension: &str, what: &str) {
    for target in [Container::Mp4, Container::Mkv] {
        let outcome = convert_bytes(bytes, extension, target);
        let error = outcome
            .result
            .as_ref()
            .expect_err(&format!("{what}: the file converted"));
        assert!(is_clean(error), "{what}: {} / {error}", error.kind());
        assert_eq!(outcome.left().len(), 1, "{what}");
    }
}

fn with_top_box(mut file: Vec<u8>, kind: &[u8; 4], size_field: &[u8], body: &[u8]) -> Vec<u8> {
    file.extend(size_field);
    file.extend(kind);
    file.extend(body);
    file
}

#[test]
fn a_top_level_box_declaring_more_than_the_file_holds_is_refused() {
    let base = Mp4::samples(4, 50).build();
    for size in [u32::MAX, 0x7FFF_FFFF, base.len() as u32 + 1, 9, 12] {
        let bytes = with_top_box(Vec::new(), b"ftyp", &size.to_be_bytes(), &base[8..]);
        refused_cleanly_everywhere(&bytes, "mp4", &format!("ftyp size {size}"));
    }
}

#[test]
fn a_large_size_field_that_cannot_be_right_is_refused() {
    let base = Mp4::samples(4, 50).build();
    for large in [0_u64, 15, 16, u64::MAX, u64::MAX - 8, 1 << 40] {
        let mut body = large.to_be_bytes().to_vec();
        body.extend(&base[8..]);
        let bytes = with_top_box(Vec::new(), b"ftyp", &1_u32.to_be_bytes(), &body);
        refused_cleanly_everywhere(&bytes, "mp4", &format!("large size {large}"));
    }
}

#[test]
fn a_movie_header_that_runs_past_the_end_is_refused_and_a_zero_size_one_reads_to_the_end() {
    let mp4 = Mp4::samples(4, 50);
    let mut file = bx(b"ftyp", b"isom\0\0\0\0isomiso2");
    file.extend(bx(b"mdat", &mp4.payload));
    let moov = mp4.moov();
    let mut declared = moov.clone();
    declared[..4].copy_from_slice(&u32::MAX.to_be_bytes());
    let mut bytes = file.clone();
    bytes.extend(declared);
    refused_cleanly_everywhere(&bytes, "mp4", "moov size u32::MAX");
    let mut open_ended = moov;
    open_ended[..4].copy_from_slice(&0_u32.to_be_bytes());
    let mut bytes = file;
    bytes.extend(open_ended);
    let outcome = convert_bytes(&bytes, "mp4", Container::Mkv);
    assert_eq!(outcome.result.unwrap().packets_copied, 4);
}

#[test]
fn a_child_box_that_runs_past_its_parent_is_refused() {
    let mut file = Mp4::samples(4, 50).build();
    let at = file
        .windows(4)
        .position(|window| window == b"stbl")
        .unwrap()
        - 4;
    file[at..at + 4].copy_from_slice(&u32::MAX.to_be_bytes());
    refused_cleanly_everywhere(&file, "mp4", "stbl larger than its parent");
    let mut file = Mp4::samples(4, 50).build();
    let at = file
        .windows(4)
        .position(|window| window == b"stts")
        .unwrap()
        - 4;
    file[at..at + 4].copy_from_slice(&4_u32.to_be_bytes());
    refused_cleanly_everywhere(&file, "mp4", "stts smaller than its header");
}

#[test]
fn a_table_entry_count_beyond_the_box_is_refused() {
    for kind in [b"stts", b"stsc", b"stco", b"stsz"] {
        let mut file = Mp4::samples(4, 50).build();
        let at = file.windows(4).position(|window| window == kind).unwrap() + 4;
        let count_at = if kind == b"stsz" { at + 8 } else { at + 4 };
        file[count_at..count_at + 4].copy_from_slice(&u32::MAX.to_be_bytes());
        refused_cleanly_everywhere(&file, "mp4", &format!("{kind:?} count u32::MAX"));
    }
}

fn mkv_with(edit: impl FnOnce(&mut Mkv)) -> Vec<u8> {
    let mut mkv = Mkv::with_blocks(&frames(4, 50));
    edit(&mut mkv);
    mkv.build()
}

#[test]
fn a_cluster_or_segment_declaring_more_than_the_file_holds_is_refused() {
    let bytes = mkv_with(|mkv| mkv.segment_size = Some(1 << 50));
    let outcome = convert_bytes(&bytes, "mkv", Container::Mp4);
    assert_clean_outcome(&outcome, "segment size 2^50");
    let mut oversized = el(0x1F43_B675, &[]);
    oversized[1] = 0x01;
    oversized.splice(2..2, [0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF]);
    oversized.truncate(9);
    let bytes = mkv_with(|mkv| mkv.clusters = vec![oversized.clone()]);
    refused_cleanly_everywhere(&bytes, "mkv", "cluster size 2^32");
}

#[test]
fn malformed_element_headers_are_refused() {
    let header_ids: [&[u8]; 4] = [
        &[0x00, 0x81, 0x00],
        &[0x08, 0x81, 0x00, 0x00, 0x00],
        &[0x1F, 0xFF, 0xFF, 0xFF, 0x81, 0x00],
        &[0xFF, 0x00],
    ];
    for junk in header_ids {
        let bytes = mkv_with(|mkv| mkv.clusters.push(junk.to_vec()));
        let outcome = convert_bytes(&bytes, "mkv", Container::Mp4);
        assert_clean_outcome(&outcome, &format!("{junk:?}"));
    }
}

#[test]
fn an_oversized_header_element_is_refused() {
    let mut header = el(0x4282, b"matroska");
    header.resize(5000, 0);
    let mut bytes = el(0x1A45_DFA3, &header);
    bytes.extend(Mkv::with_blocks(&frames(4, 50)).build());
    refused_cleanly_everywhere(&bytes, "mkv", "EBML header over 4096 bytes");
    let mut bytes = Mkv::with_blocks(&frames(4, 50)).build();
    let tracks = bytes
        .windows(4)
        .position(|window| window == [0x16, 0x54, 0xAE, 0x6B])
        .unwrap();
    bytes.splice(
        tracks + 4..tracks + 5,
        [0x01, 0x00, 0x00, 0x00, 0x10, 0x00, 0x00, 0x00],
    );
    refused_cleanly_everywhere(&bytes, "mkv", "Tracks of 64 MiB in a short file");
}

#[test]
fn durations_and_scales_at_the_extremes_are_refused_or_converted_cleanly() {
    for (scale, duration) in [
        (0_u64, 1e300_f64),
        (1, f64::NAN),
        (1, -1.0),
        (1, f64::INFINITY),
        (u64::MAX, 1e18),
        (1_000_000, 1e18),
        (1_000_000, 1e300),
    ] {
        let mut info = el_uint(0x2A_D7B1, scale);
        info.extend(el(0x4489, &duration.to_be_bytes()));
        let mut bytes = Mkv::with_blocks(&frames(4, 50)).build();
        let at = bytes
            .windows(4)
            .position(|window| window == [0x15, 0x49, 0xA9, 0x66])
            .unwrap();
        let old = bytes[at + 4] as usize & 0x7F;
        bytes.splice(at + 5..at + 5 + old, info.clone());
        bytes[at + 4] = 0x80 | info.len() as u8;
        for target in [Container::Mp4, Container::Mkv] {
            assert_clean_outcome(
                &convert_bytes(&bytes, "mkv", target),
                &format!("scale {scale} duration {duration}"),
            );
        }
    }
}

#[test]
fn a_picture_of_u32_max_by_u32_max_is_refused_by_the_resolution_limit() {
    let mut mkv = Mkv::with_blocks(&frames(4, 50));
    let mut video = el_uint(0xB0, u64::from(u32::MAX));
    video.extend(el_uint(0xBA, u64::from(u32::MAX)));
    mkv.track_extra = el(0xE0, &video);
    let bytes = mkv.build();
    let outcome = convert_bytes(&bytes, "mkv", Container::Mp4);
    assert_refused_with(&outcome, "video-resolution-limit", "u32::MAX picture");
}
