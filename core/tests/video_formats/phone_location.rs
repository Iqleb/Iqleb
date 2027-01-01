use std::path::{Path, PathBuf};

use iqleb_core::video::VideoLimits;
use iqleb_core::{convert, ConvertOptions, OutputFormat};

use super::open_ended_edits::boxed as mp4_box;
use super::support::{fixture, read_all};

fn loci(place: &[u8], longitude: f64, latitude: f64, altitude: f64) -> Vec<u8> {
    let mut body = vec![0, 0, 0, 0, 0x15, 0xC7];
    body.extend_from_slice(place);
    body.extend_from_slice(&[0, 0]);
    for value in [longitude, latitude, altitude] {
        body.extend_from_slice(&((value * 65536.0).round() as i32).to_be_bytes());
    }
    body.extend_from_slice(b"earth\0\0");
    mp4_box(b"loci", &body)
}

fn recording(dir: &Path, tag: &[u8]) -> PathBuf {
    tagged(dir, "phone-h263-amr.3gp", tag)
}

fn tagged(dir: &Path, source: &str, tag: &[u8]) -> PathBuf {
    let mut bytes = std::fs::read(fixture(source)).unwrap();
    let moov = bytes.windows(4).position(|kind| kind == b"moov").unwrap() - 4;
    bytes.extend(mp4_box(b"udta", tag));
    let size = (bytes.len() - moov) as u32;
    bytes[moov..moov + 4].copy_from_slice(&size.to_be_bytes());
    let path = dir.join(source);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn locations(path: &Path) -> Vec<String> {
    let (info, _) = read_all(path, &VideoLimits::default()).unwrap();
    info.metadata
        .into_iter()
        .filter(|(name, _)| name == "location")
        .map(|(_, value)| value)
        .collect()
}

fn read(tag: &[u8]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    locations(&recording(dir.path(), tag))
}

#[test]
fn a_3gpp_location_is_read_as_the_location_tag() {
    for (tag, expected) in [
        (
            loci(b"Wien", 16.3738, 48.2082, 182.5),
            "+48.20821+016.37379+182.5/Wien",
        ),
        (loci(b"", -122.009, -37.3349, 0.0), "-37.33490-122.00900/"),
        (
            loci(b"\xFE\xFF\x67\x71\x4E\xAC\0", 139.75, 35.5, -3.25),
            "+35.50000+139.75000-3.25/\u{6771}\u{4EAC}",
        ),
    ] {
        assert_eq!(read(&tag), [expected]);
    }
}

#[test]
fn a_quicktime_location_atom_is_read_as_the_location_tag() {
    let value = b"+48.2082+016.3738/";
    let mut body = (value.len() as u16).to_be_bytes().to_vec();
    body.extend_from_slice(&[0x15, 0xC7]);
    body.extend_from_slice(value);
    assert_eq!(read(&mp4_box(b"\xA9xyz", &body)), ["+48.2082+016.3738/"]);
}

#[test]
fn a_cut_location_is_refused_as_damaged() {
    let dir = tempfile::tempdir().unwrap();
    let whole = loci(b"Wien", 16.0, 48.0, 0.0);
    let cut = recording(dir.path(), &mp4_box(b"loci", &whole[8..24]));
    let error = read_all(&cut, &VideoLimits::default()).unwrap_err();
    assert!(error.to_string().contains("a box ends early"), "{error}");
}

pub(super) fn converted(
    input: &Path,
    to: OutputFormat,
    strip: bool,
    fail_on_loss: bool,
) -> Result<(PathBuf, Vec<String>), String> {
    let output = input.with_file_name(format!("{strip}.{}", to.extension()));
    let mut options = ConvertOptions {
        to,
        fail_on_loss,
        ..ConvertOptions::default()
    };
    options.image = options.image.with_strip_metadata(strip);
    convert(input, &output, &options, |_| {})
        .map(|report| (output, report.notes))
        .map_err(|error| error.to_string())
}

#[test]
fn a_location_is_carried_and_strip_metadata_leaves_it_out() {
    let dir = tempfile::tempdir().unwrap();
    let input = recording(dir.path(), &loci(b"Wien", 16.0, 48.0, 0.0));
    let (kept, _) = converted(&input, OutputFormat::Mov, false, true).unwrap();
    assert_eq!(locations(&kept), ["+48.00000+016.00000/Wien"]);
    let (stripped, _) = converted(&input, OutputFormat::Mov, true, true).unwrap();
    assert!(locations(&stripped).is_empty());
}

#[test]
fn a_location_that_audio_output_cannot_hold_is_counted() {
    let dir = tempfile::tempdir().unwrap();
    let tag = loci(b"Wien", 16.0, 48.0, 0.0);
    let input = tagged(dir.path(), "mov-mpeg4-alac.mov", &tag);
    let counted = |strip| {
        let (_, notes) = converted(&input, OutputFormat::Wav, strip, false).unwrap();
        notes.iter().any(|note| note.contains("1 metadata field"))
    };
    assert!(counted(false));
    assert!(!counted(true));
    let refusal = converted(&input, OutputFormat::Wav, false, true).unwrap_err();
    assert!(refusal.contains("videoMetadataDropped"), "{refusal}");
}
