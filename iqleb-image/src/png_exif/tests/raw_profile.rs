use super::fixture_helpers::*;
use super::*;

#[test]
fn a_raw_profile_text_chunk_orients_like_an_exif_chunk() {
    for (name, png) in variants() {
        for orientation in 1..=8u16 {
            let expected = with_chunk(&png, &exif_chunk(orientation), false);
            for form in FORMS {
                for keyword in KEYWORDS {
                    let chunk = text_chunk(form, keyword, &good_text(orientation));
                    for after in [false, true] {
                        let got = with_chunk(&png, &chunk, after);
                        let label = format!("{name} {orientation} {form} {keyword} {after}");
                        assert_eq!(pixels(&got), pixels(&expected), "{label}");
                        assert_eq!(
                            read_header_from_memory(&got).unwrap(),
                            read_header_from_memory(&expected).unwrap(),
                            "{label}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn a_real_deflate_stream_and_a_sloppy_hex_layout_are_read() {
    let png = interlaced_gray_png(7, 5);
    let expected = pixels(&with_chunk(&png, &exif_chunk(6), false));
    let dynamic = zlib_text_chunk(&unhex(DYNAMIC_ZLIB_HEX));
    assert_eq!(pixels(&with_chunk(&png, &dynamic, true)), expected);
    let payload = exif_payload(6);
    let wrapped = hex(&payload)
        .to_uppercase()
        .as_bytes()
        .chunks(10)
        .map(|c| String::from_utf8(c.to_vec()).unwrap())
        .collect::<Vec<_>>()
        .join("\r\n  ");
    let text = format!("\r\nexif\r\n  {}\r\n{wrapped}\r\n", payload.len());
    let chunk = text_chunk("zTXt", KEYWORDS[0], text.as_bytes());
    assert_eq!(pixels(&with_chunk(&png, &chunk, true)), expected);
}

#[test]
fn a_raw_profile_payload_follows_the_exif_rules() {
    let png = interlaced_gray_png(7, 5);
    let expected = pixels(&with_chunk(&png, &exif_chunk(6), false));
    for long in [false, true] {
        for big in [false, true] {
            let tiff = crate::fixtures::orientation_tiff(6, long, big);
            for payload in [tiff.clone(), [b"Exif\0\0".to_vec(), tiff].concat()] {
                let chunk = text_chunk("zTXt", KEYWORDS[0], &profile_text(&payload));
                assert_eq!(
                    pixels(&with_chunk(&png, &chunk, true)),
                    expected,
                    "long={long} big={big}"
                );
            }
        }
    }
}

#[test]
fn a_raw_profile_follows_other_text_and_an_unusable_exif_chunk() {
    let png = interlaced_gray_png(7, 5);
    let expected = pixels(&with_chunk(&png, &exif_chunk(6), false));
    let mut big = vec![b'c'; 10_000_000];
    big[..8].copy_from_slice(b"Comment\0");
    let raw = text_chunk("zTXt", KEYWORDS[0], &good_text(6));
    let padded = with_chunk(
        &png,
        &[png_chunk(b"tEXt", &big), raw.clone()].concat(),
        true,
    );
    assert_eq!(pixels(&padded), expected);
    let no_entries = png_chunk(b"eXIf", b"II*\0\x08\0\0\0\0\0\0\0\0\0");
    let with_empty = with_chunk(&png, &[no_entries, raw.clone()].concat(), true);
    assert_eq!(pixels(&with_empty), expected);
    let mut bad = exif_chunk(3);
    let last = bad.len() - 1;
    bad[last] ^= 0xff;
    let with_bad = with_chunk(&png, &[bad, raw].concat(), true);
    assert_eq!(pixels(&with_bad), expected);
}

#[test]
fn an_exif_chunk_wins_over_a_raw_profile() {
    for (name, png) in variants() {
        for form in FORMS {
            let raw = text_chunk(form, KEYWORDS[0], &good_text(6));
            for orientation in [1u16, 3] {
                let expected = pixels(&with_chunk(&png, &exif_chunk(orientation), false));
                for raw_after in [false, true] {
                    for exif_after in [false, true] {
                        let both = with_chunk(&png, &raw, raw_after);
                        let both = with_chunk(&both, &exif_chunk(orientation), exif_after);
                        assert_eq!(
                            pixels(&both),
                            expected,
                            "{name} {form} {orientation} {raw_after} {exif_after}"
                        );
                    }
                }
            }
        }
    }
}
