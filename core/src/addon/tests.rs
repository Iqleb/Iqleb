mod hidden;

use std::path::{Path, PathBuf};

use super::check::check;
use crate::format::{AddonValidator, InputFormat, ADDON_ROUTES};
use crate::{convert, ConvertOptions, OutputFormat};

const READERS: [InputFormat; 9] = [
    InputFormat::Png,
    InputFormat::Jpeg,
    InputFormat::Bmp,
    InputFormat::Tiff,
    InputFormat::Webp,
    InputFormat::Wav,
    InputFormat::Aiff,
    InputFormat::Flac,
    InputFormat::Mp3,
];

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn sources(folder: &Path) -> (PathBuf, PathBuf) {
    let picture = folder.join("source.pnm");
    let pixels: Vec<u8> = (0..32 * 24 * 3).map(|n| (n * 7 % 251) as u8).collect();
    std::fs::write(&picture, [b"P6\n32 24\n255\n".as_slice(), &pixels].concat()).unwrap();
    (picture, fixture("m4a/stereo16.m4a"))
}

fn sample(folder: &Path, reader: InputFormat) -> Vec<u8> {
    let (picture, sound) = sources(folder);
    let (source, to) = match reader {
        InputFormat::Mp3 => return std::fs::read(fixture("mp3/cbr_stereo.mp3")).unwrap(),
        InputFormat::Png => (picture, OutputFormat::Png),
        InputFormat::Jpeg => (picture, OutputFormat::Jpeg),
        InputFormat::Bmp => (picture, OutputFormat::Bmp),
        InputFormat::Tiff => (picture, OutputFormat::Tiff),
        InputFormat::Webp => (picture, OutputFormat::Webp),
        InputFormat::Wav => (sound, OutputFormat::Wav),
        InputFormat::Aiff => (sound, OutputFormat::Aiff),
        _ => (sound, OutputFormat::Flac),
    };
    let output = folder.join("sample").with_extension(to.extension());
    convert(
        &source,
        &output,
        &ConvertOptions {
            to,
            ..Default::default()
        },
        |_| {},
    )
    .unwrap();
    std::fs::read(output).unwrap()
}

fn judge(folder: &Path, bytes: &[u8], validator: AddonValidator) -> Result<(), String> {
    let staged = folder.join("staged");
    std::fs::write(&staged, bytes).unwrap();
    check(&staged, validator, &|| false)
}

fn all(folder: &Path) -> Vec<(AddonValidator, Vec<u8>)> {
    let mut all: Vec<_> = READERS
        .into_iter()
        .map(|reader| (AddonValidator::Reader(reader), sample(folder, reader)))
        .collect();
    let aac = std::fs::read(fixture("m4a/aac-lc.m4a")).unwrap();
    all.push((AddonValidator::AacInMp4, aac));
    all
}

#[test]
fn every_route_has_a_tested_validator() {
    for route in ADDON_ROUTES {
        let tested = match route.validator {
            AddonValidator::Reader(reader) => READERS.contains(&reader),
            AddonValidator::AacInMp4 => true,
        };
        assert!(tested, "{route:?}");
    }
}

#[test]
fn only_the_declared_format_is_accepted() {
    let folder = tempfile::tempdir().unwrap();
    let all = all(folder.path());
    for (validator, _) in &all {
        for (made_for, bytes) in &all {
            let accepted = judge(folder.path(), bytes, *validator);
            assert_eq!(
                accepted.is_ok(),
                validator == made_for,
                "{made_for:?} as {validator:?}: {accepted:?}"
            );
        }
        for bytes in [&b""[..], b"x", &[0; 4096], b"<html><script>"] {
            assert!(
                judge(folder.path(), bytes, *validator).is_err(),
                "{validator:?}"
            );
        }
    }
}

#[test]
fn a_file_that_ends_early_is_rejected() {
    let folder = tempfile::tempdir().unwrap();
    for (validator, bytes) in all(folder.path()) {
        for part in 1..16 {
            let cut = bytes.len() * part / 16;
            let result = judge(folder.path(), &bytes[..cut], validator);
            assert!(result.is_err(), "{validator:?} cut at {cut}");
        }
    }
}

#[test]
fn no_damage_makes_a_check_panic() {
    let folder = tempfile::tempdir().unwrap();
    let all = all(folder.path());
    for (_, bytes) in &all {
        for (validator, _) in &all {
            for n in 0..200usize {
                let mut damaged = bytes.clone();
                let at = if n < 100 { n } else { n * 7919 } % damaged.len();
                damaged[at] ^= [0xff, 0x80, 0x01][n % 3];
                let _ = judge(folder.path(), &damaged, *validator);
            }
        }
    }
}

#[test]
fn more_than_one_picture_is_rejected() {
    let folder = tempfile::tempdir().unwrap();
    let reader = AddonValidator::Reader(InputFormat::Png);
    let png = sample(folder.path(), InputFormat::Png);
    let start = place(&png, b"IDAT") - 4;
    let end = place(&png, b"IEND") - 4;
    let size = u32::from_be_bytes(png[start..start + 4].try_into().unwrap()) as usize;
    let pixels = &png[start + 8..start + 8 + size];
    let frame = |number: u32| {
        let place = [0, 0, 0x0001_000a, 0].map(u32::to_be_bytes).concat();
        chunk(
            b"fcTL",
            &[&number.to_be_bytes(), &png[16..24], &place[..14]].concat(),
        )
    };
    let animated = [
        &png[..start],
        &chunk(b"acTL", &[2u32, 0].map(u32::to_be_bytes).concat()),
        &frame(0),
        &png[start..end],
        &frame(1),
        &chunk(b"fdAT", &[&2u32.to_be_bytes(), pixels].concat()),
        &png[end..],
    ]
    .concat();
    let error = judge(folder.path(), &animated, reader).unwrap_err();
    assert!(error.contains("animation"), "{error}");
}

#[test]
fn a_tiff_with_two_pages_is_rejected() {
    let folder = tempfile::tempdir().unwrap();
    let reader = AddonValidator::Reader(InputFormat::Tiff);
    let mut tiff = sample(folder.path(), InputFormat::Tiff);
    assert!(tiff.starts_with(b"II"));
    tiff.resize(tiff.len().next_multiple_of(2), 0);
    let page = u32::from_le_bytes(tiff[4..8].try_into().unwrap()) as usize;
    let entries = u16::from_le_bytes(tiff[page..page + 2].try_into().unwrap());
    let next = page + 2 + 12 * usize::from(entries);
    assert_eq!(tiff[next..next + 4], [0; 4]);
    let second = tiff[page..next + 4].to_vec();
    let at = (tiff.len() as u32).to_le_bytes();
    tiff[next..next + 4].copy_from_slice(&at);
    tiff.extend(second);
    let error = judge(folder.path(), &tiff, reader).unwrap_err();
    assert!(error.contains("second picture"), "{error}");
}

fn chunk(kind: &[u8], body: &[u8]) -> Vec<u8> {
    let named = [kind, body].concat();
    let size = (body.len() as u32).to_be_bytes();
    let mut crc = flate2::Crc::new();
    crc.update(&named);
    [&size[..], &named, &crc.sum().to_be_bytes()].concat()
}

fn place(bytes: &[u8], kind: &[u8]) -> usize {
    bytes
        .windows(kind.len())
        .position(|part| part == kind)
        .unwrap_or_else(|| panic!("no {}", kind.escape_ascii()))
}

fn replaced(bytes: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let at = place(bytes, from);
    let mut changed = bytes.to_vec();
    changed[at..at + to.len()].copy_from_slice(to);
    changed
}

#[test]
fn an_m4a_file_that_hides_something_is_rejected() {
    let folder = tempfile::tempdir().unwrap();
    let aac = std::fs::read(fixture("m4a/aac-lc.m4a")).unwrap();
    let extra = [&aac[..], b"\0\0\0\x0cuuidhide"].concat();
    let twice = [&aac[..], b"\0\0\0\x08moov"].concat();
    let elsewhere = replaced(&aac, b"url \0\0\0\x01", b"url \0\0\0\0");
    let other_codec = replaced(&aac, b"mp4a", b"alac");
    for (name, bytes, reason) in [
        ("an unknown box", extra, "unexpected 'uuid'"),
        ("a second header", twice, "unexpected 'moov'"),
        ("data in another file", elsewhere, "another file"),
        ("another codec", other_codec, "unexpected 'alac'"),
        ("two tracks", second_track(&aac), "unexpected 'trak'"),
    ] {
        let error = judge(folder.path(), &bytes, AddonValidator::AacInMp4).expect_err(name);
        assert!(error.contains(reason), "{name}: {error}");
    }
}

fn second_track(aac: &[u8]) -> Vec<u8> {
    let moov = place(aac, b"moov") - 4;
    let size = u32::from_be_bytes(aac[moov..moov + 4].try_into().unwrap());
    let end = moov + size as usize;
    [
        &aac[..moov],
        &(size + 8).to_be_bytes(),
        &aac[moov + 4..end],
        b"\0\0\0\x08trak",
        &aac[end..],
    ]
    .concat()
}

#[test]
fn a_stopped_check_does_not_accept() {
    let folder = tempfile::tempdir().unwrap();
    let staged = folder.path().join("staged");
    for (validator, bytes) in all(folder.path()) {
        std::fs::write(&staged, bytes).unwrap();
        assert!(
            check(&staged, validator, &|| true).is_err(),
            "{validator:?}"
        );
    }
}

#[test]
fn a_rejection_names_no_hidden_file_and_carries_no_control_character() {
    let file = Path::new("out/.1-2.iqleb-tmp");
    let told = super::convert::about_output("'out/.1-2.iqleb-tmp' has '\u{9b}2J\u{202e}'", file);
    assert!(told.starts_with("its output has"), "{told}");
    assert!(!told.contains(['\u{9b}', '\u{202e}']), "{told:?}");
}
