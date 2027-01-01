use std::collections::BTreeMap;

use super::{jpeg, orientation, png, remove_photo_details, turned, webp, EXIF_HEADER};
use crate::rich_content::{EmbeddedMedia, MediaId};

const PLACE: &[u8] = b"51.5007 N 0.1246 W";

fn exif(little: bool, turn: Option<u16>) -> Vec<u8> {
    let short = |value: u16| {
        if little {
            value.to_le_bytes()
        } else {
            value.to_be_bytes()
        }
    };
    let long = |value: u32| {
        if little {
            value.to_le_bytes()
        } else {
            value.to_be_bytes()
        }
    };
    let mut out = if little { b"II" } else { b"MM" }.to_vec();
    out.extend(short(42));
    out.extend(long(8));
    out.extend(short(1 + u16::from(turn.is_some())));
    out.extend(short(0x010F));
    out.extend(short(2));
    out.extend(long(PLACE.len() as u32));
    out.extend(long(38));
    if let Some(turn) = turn {
        out.extend(short(0x0112));
        out.extend(short(3));
        out.extend(long(1));
        out.extend(short(turn));
        out.extend([0, 0]);
    }
    out.extend([0; 4]);
    out.extend(PLACE);
    out
}

fn segment(marker: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![0xFF, marker];
    out.extend(((body.len() + 2) as u16).to_be_bytes());
    out.extend(body);
    out
}

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut crc = flate2::Crc::new();
    crc.update(kind);
    crc.update(data);
    let mut out = (data.len() as u32).to_be_bytes().to_vec();
    out.extend(kind);
    out.extend(data);
    out.extend(crc.sum().to_be_bytes());
    out
}

fn riff(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    let mut body = b"WEBP".to_vec();
    for (kind, data) in chunks {
        body.extend(*kind);
        body.extend((data.len() as u32).to_le_bytes());
        body.extend(*data);
        body.extend(vec![0; data.len() % 2]);
    }
    let mut out = b"RIFF".to_vec();
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body);
    out
}

fn holds(bytes: &[u8], part: &[u8]) -> bool {
    bytes.windows(part.len()).any(|window| window == part)
}

fn joined(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

#[test]
fn a_jpeg_keeps_its_picture_and_colours_and_loses_the_rest() {
    let jfif = segment(0xE0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    let icc = segment(0xE2, b"ICC_PROFILE\0\x01\x01profile");
    let adobe = segment(0xEE, b"Adobe\0\x64\0\0\0\0\x01");
    let table = segment(0xDB, &[1; 65]);
    let scan = joined(&[&segment(0xDA, &[1, 2, 3]), b"ab\xFF\0cd\xFF\xD0ef"]);
    let photo = joined(&[
        b"\xFF\xD8",
        &jfif,
        &segment(0xE1, &joined(&[EXIF_HEADER, &exif(true, None)])),
        &segment(0xE1, b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta/>"),
        &icc,
        &segment(0xE2, b"MPF\0list"),
        &segment(0xED, b"Photoshop 3.0\0city"),
        &adobe,
        &segment(0xFE, b"a comment"),
        &table,
        &scan,
        &table,
        &scan,
        b"\xFF\xD9",
        b"a second picture",
    ]);

    let expected = joined(&[
        b"\xFF\xD8",
        &jfif,
        &icc,
        &adobe,
        &table,
        &scan,
        &table,
        &scan,
        b"\xFF\xD9",
    ]);
    assert_eq!(jpeg(&photo), expected);
    assert_eq!(jpeg(&expected), expected);
}

#[test]
fn a_turned_jpeg_keeps_only_the_turn() {
    for little in [true, false] {
        let photo = joined(&[
            b"\xFF\xD8",
            &segment(0xE1, &joined(&[EXIF_HEADER, &exif(little, Some(6))])),
            b"\xFF\xD9",
        ]);
        let kept = jpeg(&photo);
        assert!(!holds(&kept, PLACE));
        assert_eq!(&kept[2..6], b"\xFF\xE1\0\x22");
        assert_eq!(&kept[6..12], EXIF_HEADER);
        assert_eq!(orientation(&kept[12..38]), Some(6));
        assert_eq!(&kept[38..], b"\xFF\xD9");
    }
}

#[test]
fn stray_bytes_and_a_cut_do_not_let_the_place_through() {
    let camera = segment(0xE1, &joined(&[EXIF_HEADER, &exif(true, None)]));
    let photo = joined(&[
        b"\xFF\xD8",
        &segment(0xE0, b"JFIF\0\x01"),
        b"\0\0junk\xFF\xFF\xFF",
        &camera[1..],
        b"\xFF\xD9",
    ]);
    assert!(!holds(&jpeg(&photo), PLACE));
    for cut in 3..photo.len() {
        assert!(!holds(&jpeg(&photo[..cut]), &PLACE[..4]), "cut at {cut}");
    }
}

#[test]
fn a_png_loses_its_exif_and_text_chunks() {
    let head = joined(&[b"\x89PNG\r\n\x1a\n", &chunk(b"IHDR", &[0; 13])]);
    let tail = joined(&[&chunk(b"iCCP", b"p\0\0x"), &chunk(b"IDAT", b"pixels")]);
    let end = chunk(b"IEND", b"");
    let photo = joined(&[
        &head,
        &chunk(b"eXIf", &exif(false, None)),
        &chunk(b"tEXt", b"Author\0someone"),
        &chunk(b"iTXt", b"XML:com.adobe.xmp\0\0\0\0\0<x/>"),
        &chunk(b"zTXt", b"Raw profile type exif\0\0x"),
        &chunk(b"tIME", &[7; 7]),
        &chunk(b"caBX", PLACE),
        &tail,
        &end,
        PLACE,
    ]);
    assert_eq!(png(&photo), joined(&[&head, &tail, &end]));

    let turned_photo = joined(&[&head, &chunk(b"eXIf", &exif(true, Some(3))), &tail, &end]);
    let small = turned(&exif(true, Some(3))).expect("turned");
    assert_eq!(
        png(&turned_photo),
        joined(&[&head, &chunk(b"eXIf", &small), &tail, &end])
    );
    for cut in 8..photo.len() {
        assert!(!holds(&png(&photo[..cut]), &PLACE[..4]), "cut at {cut}");
    }
}

#[test]
fn a_webp_loses_its_exif_and_xmp_chunks_and_their_flags() {
    let header = |flags: u8| [flags, 0, 0, 0, 1, 0, 0, 1, 0, 0];
    let plain = exif(true, None);
    let photo = riff(&[
        (b"VP8X", &header(0x2C)),
        (b"ICCP", b"profile"),
        (b"VP8 ", b"pixels"),
        (b"EXIF", &plain),
        (b"XMP ", b"<x:xmpmeta/>"),
        (b"C2PA", PLACE),
    ]);
    let expected = riff(&[
        (b"VP8X", &header(0x20)),
        (b"ICCP", b"profile"),
        (b"VP8 ", b"pixels"),
    ]);
    assert_eq!(webp(&photo), Some(expected.clone()));
    assert_eq!(webp(&joined(&[&photo, PLACE])), Some(expected));
    assert_eq!(
        webp(b"RIFF\0\0\0\0WEBP"),
        Some(b"RIFF\x04\0\0\0WEBP".to_vec())
    );

    let photo = riff(&[
        (b"VP8X", &header(0x0C)),
        (b"VP8 ", b"pixels"),
        (b"EXIF", &joined(&[EXIF_HEADER, &exif(true, Some(8))])),
    ]);
    let small = turned(&exif(true, Some(8))).expect("turned");
    let expected = riff(&[
        (b"VP8X", &header(0x08)),
        (b"VP8 ", b"pixels"),
        (b"EXIF", &small),
    ]);
    assert_eq!(webp(&photo), Some(expected));
    for cut in 12..photo.len() {
        let kept = webp(&photo[..cut]).expect("webp");
        assert!(!holds(&kept, &PLACE[..4]), "cut at {cut}");
    }
}

#[test]
fn an_upright_or_unreadable_turn_is_not_kept() {
    for turn in [0, 1, 9, 600] {
        assert_eq!(turned(&exif(true, Some(turn))), None, "{turn}");
    }
    assert_eq!(turned(b""), None);
    assert_eq!(turned(b"II*\0\xFF\xFF\xFF\xFF"), None);
    for cut in 0..exif(true, None).len() {
        assert_eq!(turned(&exif(true, None)[..cut]), None, "{cut}");
    }
}

#[test]
fn a_picture_of_another_kind_stays_as_it_is() {
    let bytes = b"GIF89a and more".to_vec();
    let mut media = BTreeMap::from([(
        MediaId("one".into()),
        EmbeddedMedia {
            media_type: "image/gif".into(),
            bytes: bytes.clone(),
        },
    )]);
    remove_photo_details(&mut media);
    assert_eq!(media[&MediaId("one".into())].bytes, bytes);
}
