use super::fixture_helpers::*;
use super::*;

#[test]
fn a_malformed_raw_profile_is_ignored() {
    let payload = exif_payload(6);
    let digits = hex(&payload);
    let mut texts: Vec<(&str, Vec<u8>)> = vec![
        ("empty", Vec::new()),
        ("name only", b"\nexif\n".to_vec()),
        (
            "no hex",
            format!("\nexif\n{:8}\n", payload.len()).into_bytes(),
        ),
        ("garbage", b"not a profile at all".to_vec()),
        (
            "truncated",
            format!(
                "\nexif\n{:8}\n{}\n",
                payload.len(),
                &digits[..digits.len() - 10]
            )
            .into_bytes(),
        ),
        (
            "odd digits",
            format!(
                "\nexif\n{:8}\n{}\n",
                payload.len(),
                &digits[..digits.len() - 1]
            )
            .into_bytes(),
        ),
        (
            "length too small",
            format!("\nexif\n{:8}\n{digits}\n", payload.len() - 1).into_bytes(),
        ),
        (
            "length too large",
            format!("\nexif\n{:8}\n{digits}\n", payload.len() + 1).into_bytes(),
        ),
        (
            "length huge",
            format!("\nexif\n99999999999999999999999\n{digits}\n").into_bytes(),
        ),
        (
            "length negative",
            format!("\nexif\n-{}\n{digits}\n", payload.len()).into_bytes(),
        ),
        (
            "not hex",
            format!(
                "\nexif\n{:8}\n{}\n",
                payload.len(),
                digits.replace('4', "g")
            )
            .into_bytes(),
        ),
        (
            "no orientation entry",
            profile_text(b"Exif\0\0II*\0\x08\0\0\0\0\0\0\0\0\0"),
        ),
        ("not tiff", profile_text(b"Exif\0\0not exif data")),
        ("empty payload", profile_text(b"")),
    ];
    let mut high = good_text(6);
    high[12] = 0xff;
    texts.push(("non-ascii byte", high));
    for (name, png) in variants() {
        for form in FORMS {
            for (label, text) in &texts {
                unchanged(
                    &png,
                    &text_chunk(form, KEYWORDS[0], text),
                    &format!("{name} {form} {label}"),
                );
            }
        }
    }
}

#[test]
fn a_damaged_raw_profile_chunk_is_ignored() {
    let png = interlaced_gray_png(7, 5);
    let good = good_text(6);
    let mut bad_crc = text_chunk("zTXt", KEYWORDS[0], &good);
    let last = bad_crc.len() - 1;
    bad_crc[last] ^= 0xff;
    let key = b"Raw profile type exif\0";
    let chunks = vec![
        ("bad crc", bad_crc),
        (
            "method 1",
            png_chunk(
                b"zTXt",
                &[key.to_vec(), vec![1], stored_zlib(&good)].concat(),
            ),
        ),
        (
            "garbage zlib",
            png_chunk(
                b"zTXt",
                &[key.to_vec(), vec![0], vec![0x78, 0x9c, 7, 7, 7]].concat(),
            ),
        ),
        (
            "empty ztxt",
            png_chunk(b"zTXt", &[key.to_vec(), vec![0]].concat()),
        ),
        ("empty itxt", png_chunk(b"iTXt", key)),
        (
            "itxt method 1",
            png_chunk(
                b"iTXt",
                &[key.to_vec(), vec![1, 1, 0, 0], stored_zlib(&good)].concat(),
            ),
        ),
        ("no nul", png_chunk(b"tEXt", b"Raw profile type exif")),
        (
            "keyword case",
            text_chunk("tEXt", "raw profile type exif", &good),
        ),
        (
            "keyword suffix",
            text_chunk("tEXt", "Raw profile type exif2", &good),
        ),
        (
            "keyword prefix",
            text_chunk("tEXt", "Raw profile type", &good),
        ),
        ("other keyword", text_chunk("tEXt", "Comment", &good)),
    ];
    for (label, chunk) in chunks {
        unchanged(&png, &chunk, label);
    }
}

#[test]
fn mutated_raw_profile_chunks_never_panic() {
    let png = interlaced_gray_png(7, 5);
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let digits = hex(&exif_payload(6));
    let seeds: Vec<Vec<u8>> = FORMS
        .iter()
        .map(|form| text_chunk(form, KEYWORDS[0], &good_text(6)))
        .chain([
            zlib_text_chunk(&unhex(DYNAMIC_ZLIB_HEX)),
            zlib_text_chunk(&repeated_zlib(&good_text(6), b' ', 5000)),
            png_chunk(
                b"tEXt",
                &[
                    b"Raw profile type exif\0\nexif\n99999999\n".to_vec(),
                    digits.into_bytes(),
                ]
                .concat(),
            ),
        ])
        .collect();
    for round in 0..1500 {
        let mut chunk = seeds[round % seeds.len()].clone();
        for _ in 0..=next() % 4 {
            let at = (next() as usize) % chunk.len();
            match next() % 4 {
                0 => chunk[at] ^= 1 << (next() % 8),
                1 => chunk.truncate(at.max(1)),
                2 => chunk[at] = (next() & 0xff) as u8,
                _ => chunk.insert(at, b"0123456789abcdefxyz \n"[(next() % 21) as usize]),
            }
        }
        let fixed = if next() % 2 == 0 && chunk.len() >= 12 {
            let kind: [u8; 4] = chunk[4..8].try_into().unwrap();
            png_chunk(&kind, &chunk[8..chunk.len() - 4])
        } else {
            chunk
        };
        let hostile = with_chunk(&png, &fixed, next() % 2 == 0);
        let _ = decode_from_memory(&hostile);
        let _ = read_header_from_memory(&hostile);
    }
}
