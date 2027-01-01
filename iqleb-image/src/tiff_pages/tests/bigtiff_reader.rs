use super::support::*;
use super::*;

#[test]
fn reader_patches_classic_and_bigtiff_headers_across_partial_reads_and_seeks() {
    let mut classic = b"II\x2a\0\x08\0\0\0abcdefghijkl".to_vec();
    let mut reader = TiffPageReader::new(Cursor::new(classic.clone()), 0x1122_3344, false).unwrap();
    let mut chunk = [0u8; 3];
    reader.seek(SeekFrom::Start(3)).unwrap();
    reader.read_exact(&mut chunk).unwrap();
    classic[4..8].copy_from_slice(&0x1122_3344u32.to_le_bytes());
    assert_eq!(&chunk, &classic[3..6]);
    reader.seek(SeekFrom::Start(6)).unwrap();
    let mut tail = [0u8; 4];
    reader.read_exact(&mut tail).unwrap();
    assert_eq!(&tail, &classic[6..10]);

    let mut big = b"MM\0\x2b\0\x08\0\0\0\0\0\0\0\0\0\x10payload".to_vec();
    let offset = 0x0102_0304_0506_0708u64;
    let mut reader = TiffPageReader::new(Cursor::new(big.clone()), offset, false).unwrap();
    reader.seek(SeekFrom::Start(7)).unwrap();
    let mut across = [0u8; 10];
    reader.read_exact(&mut across).unwrap();
    big[8..16].copy_from_slice(&offset.to_be_bytes());
    assert_eq!(&across, &big[7..17]);
}

#[test]
fn reader_presents_a_palette_page_as_grey_in_either_byte_order_and_in_bigtiff() {
    let mut classic = b"MM\0\x2a\0\0\0\x08\0\x03".to_vec();
    classic.extend_from_slice(&[1, 0, 0, 3, 0, 0, 0, 1, 0, 2, 0, 0]);
    classic.extend_from_slice(&[1, 6, 0, 3, 0, 0, 0, 1, 0, 2, 0, 0]);
    classic.extend_from_slice(&[1, 6, 0, 3, 0, 0, 0, 1, 0, 3, 0, 0]);
    classic.extend_from_slice(&[0; 4]);
    let mut read = Vec::new();
    TiffPageReader::new(Cursor::new(classic.clone()), 8, true)
        .unwrap()
        .read_to_end(&mut read)
        .unwrap();
    classic[42..44].copy_from_slice(&[0, 1]);
    assert_eq!(read, classic);

    let mut big = b"II\x2b\0\x08\0\0\0\x10\0\0\0\0\0\0\0".to_vec();
    big.extend_from_slice(&1u64.to_le_bytes());
    big.extend_from_slice(&[6, 1, 3, 0]);
    big.extend_from_slice(&1u64.to_le_bytes());
    big.extend_from_slice(&3u64.to_le_bytes());
    big.extend_from_slice(&[0; 8]);
    let mut read = Vec::new();
    TiffPageReader::new(Cursor::new(big.clone()), 16, true)
        .unwrap()
        .read_to_end(&mut read)
        .unwrap();
    big[36..38].copy_from_slice(&[1, 0]);
    assert_eq!(read, big);
}

#[test]
fn streamed_pages_match_pages_decoded_one_at_a_time() {
    let unknown = || fixture::Page::new(1, 1, vec![0], &[(258, &[8]), (262, &[32844])]);
    let grey = |level| fixture::Page::new(1, 1, vec![level], &[(258, &[8]), (262, &[1])]);
    let outcome = |page: Result<DecodedImage, ImageError>| {
        page.map(|image| image.to_rgba8())
            .map_err(|error| error.to_string())
    };
    for (name, bytes) in [
        ("scan.tiff", fixture::multipage_tiff()),
        ("variants.tiff", fixture::variant_pages()),
        ("oversized.tiff", fixture::oversized_later_page_tiff()),
        ("truncated.tiff", fixture::truncated_later_ifd_tiff()),
        (
            "mixed.tiff",
            fixture::build(&[unknown(), grey(7), unknown(), grey(9)]).0,
        ),
    ] {
        let (_dir, path) = write_fixture(&bytes, name);
        let mut streamed = Vec::new();
        let finished = decode_pages(&path, |page| {
            streamed.push(outcome(page));
            true
        });
        let replayed: Vec<_> = (0..streamed.len())
            .map(|index| outcome(decode_page(&path, index)))
            .collect();
        assert_eq!(streamed, replayed, "{name}");
        let stopped = decode_page(&path, streamed.len()).unwrap_err();
        match finished {
            Ok(()) => assert!(
                matches!(stopped, ImageError::FrameOutOfRange { count, .. } if count == streamed.len()),
                "{name}: {stopped}"
            ),
            Err(error) => assert_eq!(error.to_string(), stopped.to_string(), "{name}"),
        }

        let mut calls = 0;
        decode_pages(&path, |_| {
            calls += 1;
            calls < 2
        })
        .unwrap_or_default();
        assert_eq!(calls, streamed.len().min(2), "{name}");
    }
}

#[test]
fn multipage_bigtiff_uses_the_same_page_path() {
    use tiff::encoder::{colortype, TiffEncoder};

    let mut bytes = Cursor::new(Vec::new());
    {
        let mut encoder = TiffEncoder::new_big(&mut bytes).unwrap();
        encoder
            .write_image::<colortype::RGB8>(1, 1, &[200, 10, 10])
            .unwrap();
        encoder
            .write_image::<colortype::RGB8>(1, 1, &[10, 200, 10])
            .unwrap();
    }
    let (_dir, path) = write_fixture(bytes.get_ref(), "scan-bigtiff.tiff");
    assert_eq!(page_count(&path).unwrap(), 2);
    assert_eq!(
        decode_page(&path, 1).unwrap().to_rgba8(),
        (1, 1, vec![10, 200, 10, 255])
    );
}
