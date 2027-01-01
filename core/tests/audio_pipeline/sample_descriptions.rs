use iqleb_core::audio::{ChannelLayout, SampleFormat};

#[test]
fn every_sample_format_reports_its_significant_bits() {
    let expected = [
        (SampleFormat::U8, 8),
        (SampleFormat::S16, 16),
        (SampleFormat::S24, 24),
        (SampleFormat::S32, 32),
        (SampleFormat::F32, 24),
        (SampleFormat::F64, 53),
    ];
    for (format, bits) in expected {
        assert_eq!(format.precision(), bits, "{format}");
    }
}

#[test]
fn every_sample_format_is_named_for_its_width_and_kind() {
    let expected = [
        (SampleFormat::U8, "8-bit"),
        (SampleFormat::S16, "16-bit"),
        (SampleFormat::S24, "24-bit"),
        (SampleFormat::S32, "32-bit"),
        (SampleFormat::F32, "32-bit float"),
        (SampleFormat::F64, "64-bit float"),
    ];
    for (format, name) in expected {
        assert_eq!(format.to_string(), name);
    }
}

#[test]
fn channel_layouts_are_named_by_speaker_arrangement_or_count() {
    let expected = [
        (1, "mono"),
        (2, "stereo"),
        (3, "3 channels"),
        (6, "5.1"),
        (7, "7 channels"),
        (8, "7.1"),
        (12, "12 channels"),
    ];
    for (channels, name) in expected {
        assert_eq!(ChannelLayout::new(channels).unwrap().to_string(), name);
    }
}
