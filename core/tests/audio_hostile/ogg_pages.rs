use crate::common::cut_file::assert_cut_is_seen;
use iqleb_core::audio::{
    convert_audio, open_ogg_vorbis, AudioLimits, AudioOptions, AudioRequest, PcmDecoder, WavEncoder,
};
use iqleb_core::{ConversionCancellation, OnExisting, OutputFormat};

use super::ogg_support::*;
use super::support::*;

const STEREO: &str = "stereo-tagged.ogg";

fn refused_with(bytes: &[u8], extension: &str, wording: &str) {
    for to in [OutputFormat::Wav, OutputFormat::Aiff, OutputFormat::Flac] {
        let outcome = convert_bytes(bytes, extension, to);
        assert_refused(&outcome, extension);
        let error = outcome.result.unwrap_err();
        assert!(error.to_string().contains(wording), "{to:?}: {error}");
    }
}

#[test]
fn a_flipped_byte_without_a_new_checksum_is_refused() {
    let mut bytes = fixture(STEREO);
    let page = pages(&bytes)[2].clone();
    bytes[page.start + 200] ^= 0x40;
    refused_with(&bytes, "ogg", "checksum");
}

#[test]
fn every_flipped_audio_byte_with_a_valid_checksum_converts_or_refuses_cleanly() {
    let original = fixture(STEREO);
    let page = pages(&original)[2].clone();
    for offset in (80..page.len()).step_by(97) {
        let bytes = edit_page(original.clone(), 2, |page| page[offset] ^= 0x5A);
        let outcome = convert_bytes(&bytes, "ogg", OutputFormat::Wav);
        assert_converted_or_refused(&outcome, "ogg", OutputFormat::Wav);
    }
}

#[test]
fn every_truncation_converts_a_shorter_stream_or_refuses_cleanly() {
    let original = fixture(STEREO);
    for cut in (1..original.len()).step_by(211) {
        let outcome = convert_bytes(&original[..cut], "ogg", OutputFormat::Wav);
        assert_converted_or_refused(&outcome, "ogg", OutputFormat::Wav);
        assert_cut_is_seen("ogg", &original, cut, outcome.result.is_err());
    }
}

#[test]
fn a_stream_cut_after_a_whole_audio_page_converts_up_to_its_granule() {
    let original = fixture(STEREO);
    let third = pages(&original)[2].end;
    let outcome = convert_bytes(&original[..third], "ogg", OutputFormat::Wav);
    let wav = parse_wav(&outcome.output.expect("converted"));
    assert_eq!(wav.data.len(), 44_608 * 2 * 4);
}

#[test]
fn a_missing_page_is_refused() {
    let original = fixture(STEREO);
    let pages = pages(&original);
    let bytes = [&original[..pages[2].start], &original[pages[3].clone()]].concat();
    refused_with(&bytes, "ogg", "missing or out of order");
}

#[test]
fn an_unknown_header_flag_or_version_is_refused() {
    let flagged = edit_page(fixture(STEREO), 2, |page| page[5] |= 0x08);
    refused_with(&flagged, "ogg", "unknown header flag");
    let versioned = edit_page(fixture(STEREO), 2, |page| page[4] = 1);
    refused_with(&versioned, "ogg", "unknown stream structure version");
}

#[test]
fn a_granule_position_that_goes_back_is_refused() {
    let bytes = edit_page(fixture(STEREO), 3, |page| {
        page[6..14].copy_from_slice(&100_u64.to_le_bytes())
    });
    refused_with(&bytes, "ogg", "earlier granule position");
}

#[test]
fn a_page_that_ends_packets_without_a_granule_is_refused() {
    let bytes = edit_page(fixture(STEREO), 2, |page| {
        page[6..14].copy_from_slice(&u64::MAX.to_le_bytes())
    });
    refused_with(&bytes, "ogg", "no granule position");
}

#[test]
fn a_header_packet_among_the_audio_packets_is_refused() {
    let original = fixture(STEREO);
    let first_audio = 27 + usize::from(original[pages(&original)[2].start + 26]);
    let bytes = edit_page(original, 2, |page| page[first_audio] |= 1);
    refused_with(
        &bytes,
        "ogg",
        "header packet appears among the audio packets",
    );
}

#[test]
fn an_audio_packet_larger_than_one_mebibyte_is_refused() {
    let original = fixture(STEREO);
    let pages = pages(&original);
    let serial = serial(&original);
    let mut bytes = original[..pages[1].end].to_vec();
    let body = vec![0; 255 * 255];
    for sequence in 2..22 {
        let flags = if sequence == 2 { 0 } else { 1 };
        bytes.extend(page(serial, sequence, flags, u64::MAX, &[255; 255], &body));
    }
    bytes.extend(packet_page(serial, 22, 5, 1_000, &[&[0]]));
    refused_with(&bytes, "ogg", "larger than the 1048576 bytes");
}

#[test]
fn a_continued_page_with_nothing_to_continue_is_refused() {
    let bytes = edit_page(fixture(STEREO), 2, |page| page[5] |= 1);
    refused_with(&bytes, "ogg", "does not continue the packet");
}

#[test]
fn a_final_granule_beyond_the_duration_limit_is_refused_before_decoding() {
    let hours = 44_100_u64 * 60 * 60 * 25;
    let bytes = edit_page(fixture(STEREO), 3, |page| {
        page[6..14].copy_from_slice(&hours.to_le_bytes())
    });
    for to in [OutputFormat::Wav, OutputFormat::Flac] {
        let outcome = convert_bytes(&bytes, "ogg", to);
        assert_refused(&outcome, "ogg");
        assert_eq!(
            refusal(outcome.result.as_ref().unwrap_err()),
            "audio-duration-limit"
        );
    }
}

#[test]
fn a_stream_concatenated_with_itself_is_refused_as_chained() {
    let original = fixture(STEREO);
    let bytes = [original.clone(), original].concat();
    refused_with(&bytes, "ogg", "chains several Ogg streams");
}

#[test]
fn trailing_bytes_that_are_not_an_ogg_page_are_refused() {
    let mut bytes = fixture(STEREO);
    let last = pages(&bytes).len() - 1;
    bytes = edit_page(bytes, last, |page| page[5] &= !4);
    bytes.extend(b"TAG not an ogg page at all, just trailing bytes");
    refused_with(&bytes, "ogg", "OggS capture pattern");
}

#[test]
fn headers_without_audio_are_an_empty_input() {
    let original = fixture(STEREO);
    let pages = pages(&original);
    let bytes = edit_page(original[..pages[1].end].to_vec(), 1, |page| page[5] |= 4);
    let outcome = convert_bytes(&bytes, "ogg", OutputFormat::Wav);
    assert_refused(&outcome, "ogg");
    assert_eq!(outcome.result.unwrap_err().kind(), "empty-input");
}

#[test]
fn identification_headers_with_impossible_values_are_refused() {
    let setup = setup_with_codebooks(1, 2, 1);
    for ident in [ident(0, 44_100), ident(2, 0), {
        let mut wrong = ident(2, 44_100);
        wrong[28] = 0x45;
        wrong
    }] {
        let bytes = stream_of(&[ident, comment(&[]), setup.clone()], &[&[0]], 100);
        refused_with(&bytes, "ogg", "impossible values");
    }
}

#[test]
fn a_codebook_with_more_entries_than_the_decoder_holds_is_refused_by_name() {
    let headers = [
        ident(2, 44_100),
        comment(&[]),
        setup_with_codebooks(1, 200_000, 1),
    ];
    let bytes = stream_of(&headers, &[&[0]], 100);
    refused_with(&bytes, "ogg", "200000 entries");
}

#[test]
fn a_setup_header_that_ends_inside_a_codebook_is_refused() {
    let mut setup = setup_with_codebooks(4, 2, 1);
    setup.truncate(setup.len() - 10);
    let bytes = stream_of(&[ident(2, 44_100), comment(&[]), setup], &[&[0]], 100);
    refused_with(&bytes, "ogg", "ends inside a codebook");
}

#[test]
fn a_setup_header_declaring_gigabytes_of_tables_is_refused_before_they_are_built() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("in.ogg");
    let headers = [
        ident(2, 44_100),
        comment(&[]),
        setup_with_codebooks(256, 131_072, 32),
    ];
    std::fs::write(&input, stream_of(&headers, &[&[0]], 44_100)).unwrap();
    let mut decoder = open_ogg_vorbis(&input).unwrap();
    assert!(decoder.working_set_bytes() > 4_000_000_000);
    let output = dir.path().join("out.wav");
    let error = convert_audio(
        &AudioRequest {
            input: &input,
            output: &output,
            options: &AudioOptions::default(),
            limits: &AudioLimits {
                memory_bytes: Some(256 << 20),
                ..AudioLimits::default()
            },
            on_existing: OnExisting::Replace,
            cancellation: &ConversionCancellation::default(),
        },
        &mut decoder,
        &mut WavEncoder::default(),
        |_| {},
    )
    .unwrap_err();
    assert_eq!(error.kind(), "audio-needs-memory");
    assert_eq!(names(dir.path()), ["in.ogg"]);
}

#[test]
fn a_vorbis_stream_with_more_channels_than_the_decoder_maps_is_refused_by_name() {
    let headers = [
        ident(12, 44_100),
        comment(&[]),
        setup_with_codebooks(1, 2, 1),
    ];
    let bytes = stream_of(&headers, &[&[0]], 100);
    refused_with(&bytes, "ogg", "12 channels");
}

#[test]
fn a_damaged_setup_after_valid_codebooks_is_refused() {
    let headers = [
        ident(2, 44_100),
        comment(&[]),
        setup_with_codebooks(2, 2, 1),
    ];
    let bytes = stream_of(&headers, &[&[0]], 100);
    refused_with(&bytes, "ogg", "Vorbis setup header is damaged");
}

#[test]
fn an_identification_header_with_trailing_bytes_converts_as_without_them() {
    let original = fixture(STEREO);
    let first = pages(&original)[0].clone();
    let mut padded =
        original[first.start + 27 + usize::from(original[first.start + 26])..first.end].to_vec();
    padded.extend([0x55; 40]);
    let mut long = packet_page(serial(&original), 0, 2, 0, &[&padded]);
    long.extend(&original[first.end..]);
    let [plain, trailing] = [original, long].map(|bytes| {
        let outcome = convert_bytes(&bytes, "ogg", OutputFormat::Wav);
        outcome.result.unwrap();
        outcome.output.unwrap()
    });
    assert_eq!(plain, trailing);
}
